//! Small parts that would stand up in the oven, in the list of mistakes.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::checks::{Decision, Finding, Kind};
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_board::Board;
use std::path::Path;

/// A capacitor with one pad in the middle of a ground area, and the other on a thin track.
fn board() -> Board {
    let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user)
        (25 "Edge.Cuts" user) (35 "F.Fab" user))"#;
    let edge = r#"(gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "edge"))"#;
    let pad = |n: usize, x: f64, net: &str| {
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 0.56 0.62) (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}") (uuid "p{n}"))"#)
    };
    let part = format!(
        r#"(footprint "Capacitor_SMD:C_0402_1005Metric" (layer "F.Cu") (at 20 20) (uuid "C1") (attr smd)
            (property "Reference" "C1" (at 0 -2) (layer "F.Fab")) {}{})"#,
        pad(1, -0.48, "A"),
        pad(2, 0.48, "GND")
    );
    let pin = |n: usize, x: f64, net: &str| {
        format!(r#"(footprint "x:J{n}" (layer "F.Cu") (at {x} 20) (uuid "J{n}") (property "Reference" "J{n}" (at 0 -2) (layer "F.Fab"))
            (pad "1" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu" "*.Mask") (net "{net}") (uuid "j{n}")))"#)
    };
    let area = r#"(zone (net "GND") (layer "F.Cu") (uuid "area") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.2)
        (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.4)) (polygon (pts (xy 1 1) (xy 39 1) (xy 39 39) (xy 1 39))))"#;
    let track = r#"(segment (start 3 20) (end 19.52 20) (width 0.2) (layer "F.Cu") (net "A") (uuid "track"))"#;
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) {layers} {edge} {part} {} {} {track} {area})"#,
        pin(1, 3.0, "A"),
        pin(2, 37.0, "GND")
    );
    let mut board = Board::parse(text).unwrap();
    let poured = ecad_fill::refill(board.clone());
    board.edit("Fill", |e| poured.store(e)).unwrap();
    board
}

fn is_warm(f: &Finding) -> bool {
    matches!(f.kind, Kind::Solder(_))
}

impl Person {
    /// The place in the list of the part that would stand up.
    fn finds_it(&mut self) -> Option<usize> {
        // The copper areas are filled first.
        self.wait(0.05);
        self.waits_until("the list is up to date", |p| !p.app.is_behind());
        self.app.checks.found().unwrap().iter().position(is_warm)
    }
}

#[test]
fn a_part_that_would_stand_up_is_repaired_with_one_click() {
    let mut p = Person::at(Document::new("/none/oven.kicad_pcb".into(), board()));
    let old = p.file();
    p.presses(Key::F(7));
    let at = p.finds_it().expect("it is in the list");
    let f = &p.app.checks.found().unwrap()[at];
    assert_eq!((f.kind.title().english(), f.items[0].name.as_str()), ("Part may stand up in the oven", "C1"));
    p.app.show_finding(at);
    assert!(!p.doc().selection.is_empty());
    p.waits_until("a repair is shown", |p| p.app.repaired().is_some());
    assert_eq!(p.file(), old);
    p.app.repair();
    assert_ne!(p.file(), old);
    assert_eq!(p.finds_it(), None);
    p.app.run(Command::Undo);
    assert_eq!(p.file(), old);
    assert_eq!(p.finds_it(), Some(at));

    // Together with all else that can be repaired, in one step, too.
    p.app.run(Command::Repair);
    p.waits_until("all is repaired", |p| p.file() != old);
    assert_eq!(p.finds_it(), None);
    p.app.run(Command::Undo);
    assert_eq!(p.file(), old);
}

#[test]
fn it_can_be_left_as_it_is() {
    let dir = std::env::temp_dir().join(format!("ecad-oven-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("oven.kicad_pcb");
    std::fs::write(&file, board().doc.write(ecad_sexpr::Style::Normal)).unwrap();
    let open = |file: &Path| Person::at(Document::open(file).unwrap());
    let mut p = open(&file);
    let at = p.finds_it().expect("it is in the list");
    p.app.decide(Decision::Leave(at));
    assert_eq!(p.finds_it(), None);
    // The project keeps it.
    let mut p = open(&file);
    assert_eq!(p.finds_it(), None);
    let left = p.app.checks.left_out()[0];
    p.app.decide(Decision::Mind(left - 1));
    assert_eq!(p.finds_it(), Some(at));
    p.app.decide(Decision::Hide(at));
    assert_eq!((p.finds_it(), p.app.checks.left_out()[1]), (None, 1));
    std::fs::remove_dir_all(dir).unwrap();
}
