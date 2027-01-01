//! Drawings of schematics and boards for paper.

use crate::person::Person;
use crate::project::board;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::Key;
use std::path::{Path, PathBuf};

impl Person {
    /// Prints with what is chosen, and gives what is shown then.
    fn prints(&mut self) -> Option<PathBuf> {
        self.command('p');
        self.wait(0.05);
        self.app.requests.clear();
        self.presses(Key::Enter);
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.wait(0.02);
            let shown = self.app.requests.iter().find_map(|r| match r {
                Request::Show(path) => Some(path.clone()),
                _ => None,
            });
            if shown.is_some() {
                return shown;
            }
        }
        None
    }
}

fn pages(file: &Path) -> usize {
    let bytes = std::fs::read(file).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let word = b"/Type /Page ";
    let tight = b"/Type/Page/";
    bytes.windows(word.len()).filter(|w| *w == word || w.starts_with(tight)).count()
}

#[test]
fn a_schematic_is_printed_with_all_its_sheets() {
    let (mut p, dir) = Person::with_schematic("print");
    let file = p.prints().expect("it is shown");
    assert_eq!(file, dir.join("test schematic.pdf"));
    assert_eq!(pages(&file), p.doc().pages.as_ref().unwrap().design.sheets.len());
    assert!(!p.app.is_unsaved());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_board_is_printed_layer_by_layer() {
    let dir = std::env::temp_dir().join(format!("ecad-print-board-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    std::fs::write(&path, board()).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    let file = p.prints().expect("it is shown");
    assert_eq!(file, dir.join("a board.pdf"));
    assert!(pages(&file) > 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_board_is_saved_for_its_case() {
    let dir = std::env::temp_dir().join(format!("ecad-for-case-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    std::fs::write(&path, board()).unwrap();
    // This one is from another program.
    std::fs::write(dir.join("a.step"), "ISO-10303-21;").unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    for _ in 0..2 {
        let shown = saved(&mut p, Command::ForCase);
        assert_eq!(shown, Some(dir.join("a 2.step")));
    }
    let text = std::fs::read_to_string(dir.join("a 2.step")).unwrap();
    assert!(text.contains("MANIFOLD_SOLID_BREP('Board'") && text.ends_with("END-ISO-10303-21;\n"));
    assert_eq!(std::fs::read(dir.join("a.step")).unwrap(), b"ISO-10303-21;");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Runs a command that writes a file, and waits until it is shown.
fn saved(p: &mut Person, command: Command) -> Option<std::path::PathBuf> {
    p.app.requests.clear();
    p.app.run(command);
    for _ in 0..1000 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        p.wait(0.02);
        let is_shown = |r: &Request| if let Request::Show(p) = r { Some(p.clone()) } else { None };
        if let Some(shown) = p.app.requests.iter().find_map(is_shown) {
            return Some(shown);
        }
    }
    None
}

#[test]
fn a_board_gets_a_page_for_the_soldering_iron() {
    let dir = std::env::temp_dir().join(format!("ecad-soldering-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    std::fs::write(&path, board()).unwrap();
    std::fs::write(dir.join("a soldering.html"), "of somebody else").unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    // The second time it writes over its own.
    for _ in 0..2 {
        assert_eq!(saved(&mut p, Command::Soldering), Some(dir.join("a soldering 2.html")));
    }
    assert!(std::fs::read_to_string(dir.join("a soldering 2.html")).unwrap().contains(ecad_hand::MARK));
    assert_eq!(std::fs::read_to_string(dir.join("a soldering.html")).unwrap(), "of somebody else");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_board_is_saved_to_be_turned() {
    let dir = std::env::temp_dir().join(format!("ecad-turning-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    std::fs::write(&path, board()).unwrap();
    std::fs::write(dir.join("a 3D.pdf"), "%PDF-1.7 of somebody else").unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    // The second time it writes over its own.
    for _ in 0..2 {
        assert_eq!(saved(&mut p, Command::Turning), Some(dir.join("a 3D 2.pdf")));
    }
    assert_eq!(pages(&dir.join("a 3D 2.pdf")), 1);
    assert_eq!(std::fs::read(dir.join("a 3D.pdf")).unwrap(), b"%PDF-1.7 of somebody else");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_board_is_saved_for_blender_as_pictures_and_as_a_page() {
    let dir = std::env::temp_dir().join(format!("ecad-shown-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    std::fs::write(&path, board()).unwrap();
    std::fs::write(dir.join("a picture back.png"), "of somebody else").unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    for _ in 0..2 {
        assert_eq!(saved(&mut p, Command::Gltf), Some(dir.join("a.glb")));
        assert_eq!(saved(&mut p, Command::Photo), Some(dir.join("a picture.png")));
        assert_eq!(saved(&mut p, Command::Share), Some(dir.join("a design.html")));
    }
    assert!(std::fs::read(dir.join("a.glb")).unwrap().starts_with(b"glTF"));
    for name in ["a picture.png", "a picture front.png", "a picture back 2.png"] {
        assert!(std::fs::read(dir.join(name)).unwrap().starts_with(b"\x89PNG"), "{name}");
    }
    assert_eq!(std::fs::read(dir.join("a picture back.png")).unwrap(), b"of somebody else");
    assert!(std::fs::read_to_string(dir.join("a design.html")).unwrap().contains(ecad_show::MARK));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_pinout_shows_what_each_pin_is_called() {
    let dir = std::env::temp_dir().join(format!("ecad-pinout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    std::fs::write(&path, board()).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.run(Command::Pinout);
    assert!(p.app.notice.as_ref().unwrap().text.contains("no plug on this board"));
    let pad = |n: usize, net: &str| format!("(pad \"{n}\" thru_hole circle (at 0 {n}) (size 0.8 0.8) (drill 0.5) (layers \"*.Cu\") (net \"{net}\"))");
    let plug = format!(
        "(footprint \"Connector:Header\" (layer \"F.Cu\") (at 5 5) (property \"Reference\" \"J1\" (at 0 0) (layer \"F.Cu\")) {} {})",
        pad(1, "GND"),
        pad(2, "+5V")
    );
    let board = "(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1)) (layer \"Edge.Cuts\")) PLUG)";
    std::fs::write(&path, board.replace("PLUG", &plug)).unwrap();
    std::fs::write(dir.join("a pinout.svg"), "of somebody else").unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    assert_eq!(saved(&mut p, Command::Pinout), Some(dir.join("a pinout.png")));
    assert!(p.app.notice.as_ref().unwrap().text.contains("2 pins of J1"));
    assert_eq!(std::fs::read(dir.join("a pinout.svg")).unwrap(), b"of somebody else");
    let drawing = std::fs::read_to_string(dir.join("a pinout 2.svg")).unwrap();
    assert!(drawing.contains("J1; 1: GND; 2: +5V"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_stencil_for_each_side_with_paste() {
    let dir = std::env::temp_dir().join(format!("ecad-stencil-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    let part = |side: &str| format!("(footprint \"R\" (layer \"{side}.Cu\") (at 5 5) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"{side}.Cu\" \"{side}.Paste\") (net \"\")))");
    let board = "(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) (35 \"F.Paste\" user) (34 \"B.Paste\" user)) (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1)) (layer \"Edge.Cuts\")) PARTS)";
    std::fs::write(&path, board.replace("PARTS", "")).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.run(Command::Stencil);
    assert!(p.app.notice.as_ref().unwrap().text.contains("needs no stencil"));
    std::fs::write(&path, board.replace("PARTS", &format!("{} {}", part("F"), part("B")))).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    assert_eq!(saved(&mut p, Command::Stencil), Some(dir.join("a stencil front.stl")));
    let said = &p.app.notice.as_ref().unwrap().text;
    assert!(said.contains("next to the board. One for the front"), "{said}");
    assert!(std::fs::read(dir.join("a stencil back.stl")).unwrap().starts_with(b"Falkonda stencil"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn another_router_gets_the_board_and_gives_its_tracks_back() {
    let dir = std::env::temp_dir().join(format!("ecad-router-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    let part = |name: &str, x: u8| format!("(footprint \"R\" (layer \"F.Cu\") (at {x} 5) (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.Cu\")) (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net 1 \"A\")))");
    let board = format!("(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\") (net 1 \"A\") (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1)) (layer \"Edge.Cuts\")) {} {})", part("R1", 5), part("R2", 15));
    std::fs::write(&path, board).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    assert_eq!(saved(&mut p, Command::Dsn), Some(dir.join("a.dsn")));
    assert!(std::fs::read_to_string(dir.join("a.dsn")).unwrap().contains("(net \"A\" (pins R1-1 R2-1))"));
    let session = dir.join("a.ses");
    std::fs::write(&session, "(session a (routes (resolution um 10) (network_out (net A (wire (path F.Cu 2000 50000 -50000 150000 -50000))))))").unwrap();
    p.does(ecad_app::input::Event::File(session.clone()));
    p.wait(0.1);
    assert_eq!(p.doc().board.tracks.len(), 1);
    assert!(p.app.notice.as_ref().unwrap().text.contains("1 tracks and 0 vias"), "{}", p.app.notice.as_ref().unwrap().text);
    p.app.run(Command::Undo);
    assert!(p.doc().board.tracks.is_empty());
    std::fs::write(&session, "(session a)").unwrap();
    p.does(ecad_app::input::Event::File(session));
    assert!(p.app.notice.as_ref().unwrap().text.contains("no tracks in it"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_copper_is_printed_for_etching() {
    let dir = std::env::temp_dir().join(format!("ecad-etch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.kicad_pcb");
    let layers = |inner: &str| format!("(kicad_pcb (version 20250901) (generator \"t\") (layers (0 \"F.Cu\" signal) {inner} (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\") (net 1 \"A\") (gr_rect (start 10 10) (end 50 40) (stroke (width 0.1)) (layer \"Edge.Cuts\")) (segment (start 20 20) (end 40 20) (width 1) (layer \"F.Cu\") (net 1)) (via (at 40 20) (size 2) (drill 1) (layers \"F.Cu\" \"B.Cu\") (net 1)))");
    std::fs::write(&path, layers("")).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.run(Command::Etch);
    p.wait(0.3);
    assert!(p.app.place_of_button("Black only").is_none(), "what lies on the copper is black anyway");
    p.clicks_button("Ink Around them, for film");
    p.wait(0.1);
    p.clicks_button("Make the PDF");
    let file = dir.join("a etching.pdf");
    for _ in 0..200 {
        p.wait(0.05);
        if p.app.notice.is_some() {
            break;
        }
    }
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    // Inner layers can't be done at home, and it says so.
    std::fs::write(&path, layers("(4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal)")).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.run(Command::Etch);
    assert!(p.app.notice.as_ref().unwrap().text.contains("2 inner layers"));
    std::fs::remove_dir_all(dir).unwrap();
}
