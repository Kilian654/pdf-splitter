[Deutsche Version unten / German version below](#deutsch)

# PDF Splitter

Drag a PDF into the small window, and every page is saved as its own PDF in the same folder. That's all it does. It works offline and is a single file for Linux or Windows.

```
Invoice.pdf  ->  Invoice_1.pdf, Invoice_2.pdf, ...
```

With ten or more pages, the numbers are zero-padded (`_01`, `_02`, ...) so that the files sort correctly. The interface is in German only.

## Usage

- Drag one or more PDFs into the window
- or open PDFs with the program, on Windows by dropping them onto the `.exe`
- or without a window: `pdf_splitter --cli a.pdf b.pdf`

On KDE, files from network folders (`smb://`, `sftp://`) work too.

## Good to know

- The original is never changed, and existing files are never overwritten. If a target file already exists, the program stops with a message.
- Bookmarks, links to other pages and form functions are lost.
- PDFs that need a password to open can't be split. If a PDF opens without a password but has restrictions, for example on printing, the pages are saved without them.
- If a damaged PDF can't be read, the program tries [qpdf](https://qpdf.sourceforge.io), if installed.

## Building

You need [Rust](https://rustup.rs) 1.88 or newer and an internet connection: the build downloads a prebuilt FLTK library.

```bash
git clone https://github.com/Kilian654/pdf-splitter.git
cd pdf-splitter
./build.sh
```

The result is in `dist/`. If MinGW is installed, the script also builds the Windows version. Run the tests with `cargo test`.

For a menu entry on Linux:

```bash
install -Dm755 dist/pdf_splitter ~/.local/bin/pdf_splitter
install -Dm644 pdf-splitter.desktop ~/.local/share/applications/pdf-splitter.desktop
```

`~/.local/bin` must be in your `PATH`.

## License

[MIT](LICENSE). The program uses [lopdf](https://github.com/J-F-Liu/lopdf) and [fltk-rs](https://github.com/fltk-rs/fltk-rs) (both MIT) and is based in part on the work of the FLTK project (<https://www.fltk.org>).

---

# Deutsch

[English](#pdf-splitter) · **Deutsch**

PDF in das kleine Fenster ziehen, und jede Seite wird als eigene PDF im selben Ordner gespeichert. Mehr macht das Programm nicht. Es arbeitet offline und besteht aus einer einzigen Datei für Linux oder Windows.

```
Rechnung.pdf  ->  Rechnung_1.pdf, Rechnung_2.pdf, ...
```

Ab zehn Seiten werden die Nummern mit Nullen aufgefüllt (`_01`, `_02`, ...), damit die Sortierung stimmt. Die Oberfläche gibt es nur auf Deutsch.

## Benutzung

- Eine oder mehrere PDFs ins Fenster ziehen
- oder PDFs mit dem Programm öffnen, unter Windows durch Ziehen auf die `.exe`
- oder ohne Fenster: `pdf_splitter --cli a.pdf b.pdf`

Unter KDE klappt das auch mit Dateien aus Netzwerkordnern (`smb://`, `sftp://`).

## Gut zu wissen

- Das Original wird nie verändert, vorhandene Dateien werden nie überschrieben. Gibt es eine Zieldatei schon, bricht das Programm mit einer Meldung ab.
- Lesezeichen, Links auf andere Seiten und Formularfunktionen gehen verloren.
- PDFs, die zum Öffnen ein Passwort brauchen, lassen sich nicht aufteilen. Öffnet sich eine PDF ohne Passwort, hat aber Einschränkungen, etwa beim Drucken, werden die Seiten ohne diese gespeichert.
- Lässt sich eine beschädigte PDF nicht lesen, versucht das Programm es mit [qpdf](https://qpdf.sourceforge.io), falls installiert.

## Selbst bauen

Nötig sind [Rust](https://rustup.rs) ab 1.88 und eine Internetverbindung: Beim Bauen wird eine fertige FLTK-Bibliothek heruntergeladen.

```bash
git clone https://github.com/Kilian654/pdf-splitter.git
cd pdf-splitter
./build.sh
```

Das Ergebnis liegt in `dist/`. Ist MinGW installiert, baut das Skript auch die Windows-Version. Die Tests laufen mit `cargo test`.

Für einen Menüeintrag unter Linux:

```bash
install -Dm755 dist/pdf_splitter ~/.local/bin/pdf_splitter
install -Dm644 pdf-splitter.desktop ~/.local/share/applications/pdf-splitter.desktop
```

`~/.local/bin` muss dafür im `PATH` stehen.

## Lizenz

[MIT](LICENSE). Das Programm nutzt [lopdf](https://github.com/J-F-Liu/lopdf) und [fltk-rs](https://github.com/fltk-rs/fltk-rs) (beide MIT) und basiert in Teilen auf der Arbeit des FLTK-Projekts (<https://www.fltk.org>).
