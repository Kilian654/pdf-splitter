//! Was beim Reinziehen ankommt (Pfad, file://-URL, smb://-URL, ...) in etwas
//! Splitbares uebersetzen.

use crate::split::split_pdf;
use anyhow::Result;
use percent_encoding::percent_decode_str;
use std::path::PathBuf;

pub enum Source {
    Local(PathBuf),
    /// Netzwerk-URL wie smb://, sftp://, ... (nur unter Linux/KDE ueber KIO)
    Remote(String),
}

impl Source {
    pub fn display_name(&self) -> String {
        match self {
            Source::Local(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            Source::Remote(url) => url_file_name(url),
        }
    }
}

/// Zerlegt den Drop-Text (eine Zeile pro Datei) und behaelt nur PDFs.
pub fn parse_drop(text: &str) -> Vec<Source> {
    text.lines()
        .map(|l| l.trim_matches(|c: char| c == '\r' || c == '\0' || c.is_whitespace()))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(parse_one)
        .filter(|s| match s {
            Source::Local(p) => p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")),
            Source::Remote(u) => url_file_name(u).to_lowercase().ends_with(".pdf"),
        })
        .collect()
}

fn parse_one(item: &str) -> Source {
    if let Some(rest) = item.strip_prefix("file://") {
        // file:///home/x  bzw.  file://localhost/home/x
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = percent_decode_str(rest).decode_utf8_lossy().into_owned();
        // Windows: file:///C:/x -> C:/x
        #[cfg(windows)]
        let decoded = decoded.strip_prefix('/').map(str::to_owned).unwrap_or(decoded);
        return Source::Local(PathBuf::from(decoded));
    }
    // "C:\..." hat auch einen Doppelpunkt, aber kein "://"
    if item.contains("://") {
        return Source::Remote(item.to_owned());
    }
    Source::Local(PathBuf::from(item))
}

fn url_file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or(path);
    percent_decode_str(last).decode_utf8_lossy().into_owned()
}

pub fn process(src: &Source) -> Result<usize> {
    match src {
        Source::Local(p) => split_pdf(p),
        Source::Remote(url) => remote::process(url),
    }
}

#[cfg(target_os = "linux")]
mod remote {
    use super::*;
    use anyhow::{Context, bail};
    use std::process::Command;

    pub fn process(url: &str) -> Result<usize> {
        if let Some(path) = kio_fuse_path(url)
            && path.exists()
        {
            return split_pdf(&path);
        }
        if let Some(kio) = kioclient() {
            return via_kioclient(&kio, url);
        }
        bail!("Kann nicht auf {url} zugreifen.")
    }

    /// Netzwerk-URL ueber kio-fuse als lokalen Pfad einhaengen (D-Bus via busctl).
    fn kio_fuse_path(url: &str) -> Option<PathBuf> {
        let out = Command::new("busctl")
            .args(["--user", "--json=short", "call", "org.kde.KIOFuse", "/org/kde/KIOFuse"])
            .args(["org.kde.KIOFuse.VFS", "mountUrl", "s", url])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        // {"type":"s","data":["/run/user/1000/kio-fuse-xyz/smb/..."]}
        let json = String::from_utf8_lossy(&out.stdout);
        let start = json.find("\"data\":[\"")? + 9;
        json_unescape(&json[start..]).map(PathBuf::from)
    }

    /// Liest einen JSON-String bis zum schliessenden Anfuehrungszeichen.
    fn json_unescape(s: &str) -> Option<String> {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => out.push(other), // \" \\ \/
                },
                c => out.push(c),
            }
        }
        None
    }

    fn kioclient() -> Option<&'static str> {
        ["kioclient", "kioclient6", "kioclient5"]
            .into_iter()
            .find(|c| Command::new(c).arg("--version").output().is_ok())
    }

    /// Ausweichweg: herunterladen, lokal splitten, Ergebnisse zuruecklegen.
    fn via_kioclient(kio: &str, url: &str) -> Result<usize> {
        let tmp = TempDir::new()?;
        let local = tmp.0.join(url_file_name(url));
        run(Command::new(kio).args(["--noninteractive", "copy", url]).arg(&local))?;
        let n = split_pdf(&local)?;

        let target_dir = &url[..url.rfind('/').context("URL ohne Pfad")? + 1];
        let mut cmd = Command::new(kio);
        cmd.args(["--noninteractive", "copy"]);
        for entry in std::fs::read_dir(&tmp.0)? {
            let p = entry?.path();
            if p != local {
                cmd.arg(p);
            }
        }
        run(cmd.arg(target_dir)).context("Zurückkopieren fehlgeschlagen. Gibt es die Dateien dort schon?")?;
        Ok(n)
    }

    fn run(cmd: &mut Command) -> Result<()> {
        let status = cmd.status().context("kioclient konnte nicht gestartet werden")?;
        if !status.success() {
            bail!("kioclient ist fehlgeschlagen ({status})");
        }
        Ok(())
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Result<Self> {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
            let dir = std::env::temp_dir().join(format!("pdf_splitter_{}_{nanos}", std::process::id()));
            std::fs::create_dir(&dir)?;
            Ok(Self(dir))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod remote {
    use super::*;

    pub fn process(url: &str) -> Result<usize> {
        anyhow::bail!("Netzwerk-URLs werden hier nicht unterstützt: {url}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_text_wird_zerlegt() {
        let text = "file:///home/user/Rechnung%20M%C3%A4rz.pdf\r\n/tmp/plain.PDF\nsmb://nas/share/Scan%201.pdf\n/tmp/bild.png\n\n";
        let s = parse_drop(text);
        assert_eq!(s.len(), 3);
        assert!(matches!(&s[0], Source::Local(p) if p == &PathBuf::from("/home/user/Rechnung März.pdf")));
        assert!(matches!(&s[1], Source::Local(p) if p == &PathBuf::from("/tmp/plain.PDF")));
        assert!(matches!(&s[2], Source::Remote(u) if u == "smb://nas/share/Scan%201.pdf"));
        assert_eq!(s[2].display_name(), "Scan 1.pdf");
    }
}
