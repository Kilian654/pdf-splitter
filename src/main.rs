//! PDF Splitter: PDF ins Fenster ziehen -> jede Seite wird eine eigene PDF.
//!
//! Ausgabe liegt im selben Ordner wie die Original-PDF:
//!     Rechnung.pdf  ->  Rechnung_1.pdf, Rechnung_2.pdf, ...
//!
//! PDFs koennen auch als Argumente uebergeben werden (z.B. unter Windows
//! direkt auf die .exe ziehen oder "Oeffnen mit").

// Unter Windows kein Konsolenfenster mit aufmachen
#![cfg_attr(windows, windows_subsystem = "windows")]

mod source;
mod split;

use fltk::{app, enums::Event, frame::Frame, prelude::*, window::Window};
use source::{Source, parse_drop, process};
use std::path::PathBuf;

enum Msg {
    Done(Vec<String>, Vec<String>),
}

/// `pdf_splitter --cli a.pdf b.pdf`: ohne Fenster, Ausgabe auf der Konsole.
fn run_cli(files: &[String]) -> i32 {
    let mut code = 0;
    for f in files {
        let src = Source::Local(PathBuf::from(f));
        match process(&src) {
            Ok(n) => println!("{f}: {n} Seiten"),
            Err(e) => {
                eprintln!("{f}: Fehler: {e:#}");
                code = 1;
            }
        }
    }
    code
}

/// Text setzen und neu zeichnen (FLTK zeichnet bei set_label nicht von selbst neu).
fn set_text(label: &mut Frame, text: &str) {
    label.set_label(text);
    label.redraw();
    app::awake();
}

fn shorten(text: &str) -> String {
    let t: String = text.chars().take(200).collect();
    if t.len() < text.len() { format!("{t}...") } else { t }
}

/// Mit PDF_SPLITTER_DEBUG=1 gestartet: Drag-&-Drop-Ereignisse auf stderr ausgeben.
fn debug(msg: &str) {
    if std::env::var_os("PDF_SPLITTER_DEBUG").is_some() {
        eprintln!("[debug] {msg}");
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().is_some_and(|a| a == "--cli") {
        std::process::exit(run_cli(&argv[1..]));
    }

    let app = app::App::default().with_scheme(app::Scheme::Gtk);
    let (tx, rx) = app::channel::<Msg>();

    let mut win = Window::default().with_size(320, 200).with_label("PDF Splitter");
    let mut label = Frame::default_fill().with_label("PDF hier reinziehen");
    label.set_frame(fltk::enums::FrameType::FlatBox);
    label.set_align(fltk::enums::Align::Center | fltk::enums::Align::Inside | fltk::enums::Align::Wrap);
    label.set_label_size(14);
    label.set_label_color(fltk::enums::Color::from_rgb(110, 110, 110));
    win.make_resizable(true);
    win.end();
    win.show();

    let start = move |label: &mut Frame, sources: Vec<Source>| {
        if sources.is_empty() {
            return;
        }
        set_text(label, "Arbeite ...");
        // Im Hintergrund arbeiten, damit das Fenster nicht einfriert
        std::thread::spawn(move || {
            let (mut ok, mut errors) = (Vec::new(), Vec::new());
            for src in &sources {
                let name = src.display_name();
                match process(src) {
                    Ok(n) => ok.push(format!("{name}: {n} Seiten")),
                    Err(e) => errors.push(format!("{name}:\n{e:#}")),
                }
            }
            tx.send(Msg::Done(ok, errors));
        });
    };

    // Kommandozeilen-Argumente direkt verarbeiten
    let args: Vec<Source> = std::env::args_os()
        .skip(1)
        .map(|a| Source::Local(PathBuf::from(a)))
        .filter(|s| matches!(s, Source::Local(p) if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))))
        .collect();
    start(&mut label, args);

    // Der Handler muss am Element unter der Maus haengen, nicht am Fenster:
    // FLTK schickt das Paste-Ereignis mit den Pfaden an dieses Element.
    label.handle(move |frame, ev| match ev {
        Event::DndEnter | Event::DndDrag | Event::DndRelease | Event::DndLeave => {
            debug(&format!("{ev:?}"));
            true
        }
        Event::Paste => {
            let text = app::event_text();
            debug(&format!("Drop-Text: {text:?}"));
            let sources = parse_drop(&text);
            if sources.is_empty() {
                set_text(frame, &format!("Keine PDF erkannt:\n{}", shorten(&text)));
            } else {
                start(frame, sources);
            }
            true
        }
        _ => false,
    });

    while app.wait() {
        if let Some(Msg::Done(ok, errors)) = rx.recv() {
            if !ok.is_empty() {
                set_text(&mut label, &format!("Fertig\n{}", ok.join("\n")));
            } else {
                set_text(&mut label, "PDF hier reinziehen");
            }
            if !errors.is_empty() {
                fltk::dialog::alert_default(&format!("Fehler\n\n{}", errors.join("\n\n")));
            }
        }
    }
}
