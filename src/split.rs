//! Das eigentliche Aufteilen: eine PDF -> eine Datei pro Seite.

use anyhow::{Context, Result, bail};
use lopdf::{Document, Object, ObjectId, dictionary};
use std::collections::HashSet;
use std::fmt;
use std::fs::{File, remove_file};
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Eine Zieldatei gibt es schon. Eigener Typ, damit dann nicht noch der
/// Ausweichweg ueber qpdf versucht wird.
#[derive(Debug)]
struct AlreadyExists(String);

impl fmt::Display for AlreadyExists {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} gibt es schon. Es wurde nichts überschrieben.", self.0)
    }
}

impl std::error::Error for AlreadyExists {}

fn already_exists(path: &Path) -> anyhow::Error {
    AlreadyExists(path.file_name().unwrap_or_default().to_string_lossy().into_owned()).into()
}

/// Bricht ab, bevor irgendetwas geschrieben wird, wenn ein Zielname belegt ist.
fn check_targets(path: &Path, count: usize) -> Result<()> {
    match (1..=count).map(|n| output_path(path, n, count)).find(|p| p.symlink_metadata().is_ok()) {
        Some(p) => Err(already_exists(&p)),
        None => Ok(()),
    }
}

/// Teilt `path` auf und legt `Name_1.pdf`, `Name_2.pdf`, ... daneben.
/// Vorhandene Dateien werden nie ueberschrieben. Gibt die Seitenzahl zurueck.
pub fn split_pdf(path: &Path) -> Result<usize> {
    match split_with_lopdf(path) {
        Ok(n) => Ok(n),
        Err(err) if err.is::<AlreadyExists>() => Err(err),
        Err(err) => {
            // Ausweichweg: qpdf kommt mit exotischen/kaputten PDFs besser klar.
            if qpdf_available() {
                split_with_qpdf(path).with_context(|| format!("lopdf: {err:#}"))
            } else {
                Err(err)
            }
        }
    }
}

/// Ausgabename: gleiche Stellenzahl fuer alle (1..9, 01..99, 001..999), damit sortiert korrekt.
fn output_path(path: &Path, page: usize, count: usize) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let width = count.to_string().len();
    path.with_file_name(format!("{stem}_{page:0width$}.pdf"))
}

fn split_with_lopdf(path: &Path) -> Result<usize> {
    let mut doc = Document::load(path).context("PDF konnte nicht gelesen werden")?;
    if doc.is_encrypted() {
        doc.decrypt("").context("PDF ist mit Passwort geschützt")?;
    }

    let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let count = page_ids.len();
    if count == 0 {
        bail!("PDF enthält keine Seiten");
    }

    check_targets(path, count)?;

    // Seiten und Knoten des Seitenbaums: Verweise darauf werden in der
    // Einzelseite gekappt, sonst haengt wieder das ganze Dokument dran.
    let mut tree: HashSet<ObjectId> = HashSet::new();
    for &id in &page_ids {
        let mut cur = Some(id);
        while let Some(node) = cur.filter(|n| tree.insert(*n)) {
            cur = doc.get_dictionary(node).ok().and_then(|d| d.get(b"Parent").ok()).and_then(|o| o.as_reference().ok());
        }
    }

    let written: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let write_page = |i: usize| -> Result<()> {
        let mut single = extract_page(&doc, page_ids[i], &tree)?;
        single.compress();
        let out = output_path(path, i + 1, count);
        // create_new: schlaegt fehl, statt eine vorhandene Datei zu ersetzen
        let file = File::create_new(&out).map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => already_exists(&out),
            _ => anyhow::Error::new(e).context(format!("{} konnte nicht geschrieben werden", out.display())),
        })?;
        written.lock().unwrap().push(out.clone());
        let mut file = BufWriter::new(file);
        single
            .save_to(&mut file)
            .map_err(anyhow::Error::from)
            .and_then(|_| Ok(file.flush()?))
            .with_context(|| format!("{} konnte nicht geschrieben werden", out.display()))
    };

    // Seiten auf mehrere Kerne verteilen; alle lesen dasselbe Dokument.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(count);
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let result = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| -> Result<()> {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= count || failed.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        if let Err(e) = write_page(i) {
                            failed.store(true, Ordering::Relaxed);
                            return Err(e);
                        }
                    }
                })
            })
            .collect();
        workers.into_iter().try_for_each(|w| w.join().expect("Worker-Thread abgestuerzt"))
    });
    if let Err(err) = result {
        // Halbe Ergebnisse wieder entfernen (nur selbst angelegte Dateien)
        for p in written.lock().unwrap().iter() {
            let _ = remove_file(p);
        }
        return Err(err);
    }
    Ok(count)
}

/// Seiteneintraege, die von uebergeordneten Knoten im Seitenbaum geerbt werden.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Baut ein neues Dokument, das nur `page_id` und die Objekte enthaelt, die
/// diese Seite tatsaechlich braucht (Inhalt, Schriften, Bilder, Anmerkungen).
fn extract_page(doc: &Document, page_id: ObjectId, tree: &HashSet<ObjectId>) -> Result<Document> {
    let mut page = doc.get_dictionary(page_id)?.clone();

    // Geerbte Eintraege direkt an die Seite schreiben
    let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
    while let Some(pid) = parent {
        let Ok(node) = doc.get_dictionary(pid) else { break };
        for key in INHERITED {
            if !page.has(key)
                && let Ok(v) = node.get(key)
            {
                page.set(key.to_vec(), v.clone());
            }
        }
        parent = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    // /B: Artikel-Verkettungen, die ueber den Thread alle Seiten verbinden
    page.remove(b"B");
    page.remove(b"Parent");

    let mut out = Document::with_version(doc.version.clone());
    let mut queue: Vec<ObjectId> = Vec::new();
    let mut page_obj = Object::Dictionary(page);
    cut_refs(&mut page_obj, page_id, tree, &mut queue);
    out.objects.insert(page_id, page_obj);

    // Alle von der Seite aus erreichbaren Objekte uebernehmen (gleiche Nummern)
    while let Some(id) = queue.pop() {
        if out.objects.contains_key(&id) {
            continue;
        }
        let Ok(obj) = doc.get_object(id) else { continue }; // fehlendes Objekt = null
        let mut obj = obj.clone();
        cut_refs(&mut obj, page_id, tree, &mut queue);
        out.objects.insert(id, obj);
    }

    out.max_id = doc.max_id;
    let pages_id = out.add_object(dictionary! {
        "Type" => "Pages",
        "Kids" => vec![Object::Reference(page_id)],
        "Count" => 1,
    });
    out.get_dictionary_mut(page_id)?.set("Parent", pages_id);
    let catalog_id = out.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    out.trailer.set("Root", catalog_id);
    out.renumber_objects();
    Ok(out)
}

/// Sammelt alle Verweise in `obj` ein; Verweise auf andere Seiten oder den
/// Seitenbaum werden durch null ersetzt.
fn cut_refs(obj: &mut Object, page_id: ObjectId, tree: &HashSet<ObjectId>, queue: &mut Vec<ObjectId>) {
    match obj {
        Object::Reference(id) => {
            if *id == page_id {
            } else if tree.contains(id) {
                *obj = Object::Null;
            } else {
                queue.push(*id);
            }
        }
        Object::Array(items) => items.iter_mut().for_each(|o| cut_refs(o, page_id, tree, queue)),
        Object::Dictionary(dict) => dict.iter_mut().for_each(|(_, o)| cut_refs(o, page_id, tree, queue)),
        Object::Stream(stream) => stream.dict.iter_mut().for_each(|(_, o)| cut_refs(o, page_id, tree, queue)),
        _ => {}
    }
}

fn qpdf_available() -> bool {
    Command::new("qpdf").arg("--version").output().is_ok_and(|o| o.status.success())
}

fn split_with_qpdf(path: &Path) -> Result<usize> {
    let out = Command::new("qpdf").arg("--show-npages").arg(path).output()?;
    let count: usize = String::from_utf8_lossy(&out.stdout).trim().parse().context("qpdf: Seitenzahl unbekannt")?;
    check_targets(path, count)?;
    // qpdf ersetzt %d durch die Seitennummer, mit Nullen auf gleiche Breite aufgefuellt.
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let pattern = path.with_file_name(format!("{stem}_%d.pdf"));
    let status = Command::new("qpdf").arg("--split-pages").arg(path).arg(&pattern).status()?;
    // Exit-Code 3 = Warnungen, Ergebnis aber brauchbar
    if !matches!(status.code(), Some(0 | 3)) {
        bail!("qpdf ist fehlgeschlagen ({status})");
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::Stream;
    use std::fs;

    /// Leerer Ordner mit einer PDF mit `pages` Seiten darin.
    fn sample(name: &str, pages: usize) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pdf_splitter_test_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        let mut doc = Document::with_version("1.5");
        let root = doc.new_object_id();
        let kids: Vec<Object> = (0..pages)
            .map(|_| {
                let content = doc.add_object(Stream::new(dictionary! {}, b"q Q".to_vec()));
                doc.add_object(dictionary! { "Type" => "Page", "Parent" => root, "Contents" => content }).into()
            })
            .collect();
        let media: Vec<Object> = vec![0.into(), 0.into(), 300.into(), 400.into()];
        doc.objects.insert(
            root,
            dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => pages as i64, "MediaBox" => media }.into(),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
        doc.trailer.set("Root", catalog);
        let path = dir.join("Test.pdf");
        doc.save(&path).unwrap();
        path
    }

    #[test]
    fn jede_seite_wird_eine_datei() {
        let path = sample("seiten", 11);
        assert_eq!(split_pdf(&path).unwrap(), 11);
        for n in 1..=11 {
            let doc = Document::load(path.with_file_name(format!("Test_{n:02}.pdf"))).unwrap();
            assert_eq!(doc.get_pages().len(), 1);
            let id = doc.get_pages()[&1];
            assert!(doc.get_dictionary(id).unwrap().has(b"MediaBox")); // geerbt
        }
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn vorhandene_dateien_bleiben_unveraendert() {
        let path = sample("vorhanden", 3);
        let existing = path.with_file_name("Test_2.pdf");
        fs::write(&existing, "wichtig").unwrap();
        let err = split_pdf(&path).unwrap_err().to_string();
        assert!(err.starts_with("Test_2.pdf gibt es schon"), "{err}");
        assert_eq!(fs::read_to_string(&existing).unwrap(), "wichtig");
        assert!(!path.with_file_name("Test_1.pdf").exists());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
