//! What is different since another state is told in words and shown on the design.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::Event;
use ecad_earlier::Store;
use std::path::PathBuf;

const PAIR: &str = r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 100 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
    (footprint "R:R" (layer "F.Cu") (uuid "a") (at 10 30) (property "Reference" "R1" (at 0 0) (layer "F.SilkS")) (property "Value" "10k" (at 0 0) (layer "F.SilkS"))
        (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu") (net "A")) (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu") (net "B")))
    (footprint "R:R" (layer "F.Cu") (uuid "b") (at 90 30) (property "Reference" "R2" (at 0 0) (layer "F.SilkS")) (property "Value" "10k" (at 0 0) (layer "F.SilkS"))
        (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu") (net "A")) (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu") (net "B"))))"#;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-differs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

impl Person {
    fn said(&self) -> Vec<String> {
        let all = self.app.differences().unwrap_or_default();
        all.iter().map(|c| format!("{}: {}", c.name.english(), c.words.english())).collect()
    }
}

#[test]
fn the_list_follows_each_change_since_the_last_save() {
    let folder = folder("follows");
    let path = folder.join("pair.kicad_pcb");
    std::fs::write(&path, PAIR).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.store = Some(Store::at(folder.join("kept")));
    p.app.run(Command::Differs);
    // Nothing is kept yet, so there is only another file to take.
    p.waits_until("one can choose", |p| p.app.place_of_button("compare with a file").is_some());
    assert!(p.app.differences().is_none());
    p.clicks_button("compare with a file");
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseOther)));
    let other = folder.join("other.kicad_pcb");
    std::fs::write(&other, PAIR.replacen("10k", "4k7", 1)).unwrap();
    p.does(Event::File(other));
    p.waits_until("it is compared", |p| p.app.differences().is_some());
    assert_eq!(p.said(), ["R1: Value 4k7 → 10k"]);
    assert_eq!(p.doc().path, path);

    // A change of now is in the list at once, and gone again with undo.
    let part = p.app.doc.as_ref().unwrap().board.footprints.iter().position(|f| f.reference() == "R2").unwrap();
    p.app.select(vec![ecad_app::document::Target::Part(part as u32)]);
    p.app.run(Command::Turn);
    p.waits_until("the change is seen", |p| p.said().len() == 2);
    p.command('z');
    p.waits_until("it is gone again", |p| p.said().len() == 1);

    // Click one, and the view goes there.
    let before = p.app.camera.pose();
    p.app.show_difference(0);
    p.wait(1.0);
    assert!(p.app.camera.pose() != before);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn it_starts_with_the_last_save() {
    let folder = folder("saved");
    let path = folder.join("pair.kicad_pcb");
    std::fs::write(&path, PAIR).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.store = Some(Store::at(folder.join("kept")));
    p.app.select(vec![ecad_app::document::Target::Part(0)]);
    p.app.run(Command::Turn);
    p.app.run(Command::Differs);
    p.waits_until("it is compared", |p| p.app.differences().is_some());
    assert_eq!(p.said(), ["R1: Turned by 90° counter-clockwise"]);
    // Saved, so that it now is the version from before that one starts with.
    p.command('s');
    p.app.run(Command::Differs);
    p.app.run(Command::Differs);
    p.waits_until("it is compared", |p| p.app.differences().is_some());
    assert_eq!(p.said().len(), 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn one_change_is_brought_back_alone() {
    let folder = folder("back");
    let path = folder.join("pair.kicad_pcb");
    std::fs::write(&path, PAIR).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.select(vec![ecad_app::document::Target::Part(0)]);
    p.app.run(Command::Delete);
    p.app.select(vec![ecad_app::document::Target::Part(0)]);
    p.app.run(Command::Turn);
    p.app.run(Command::Differs);
    p.waits_until("both are there", |p| p.said().len() == 2);
    let gone = p.said().iter().position(|s| s.starts_with("R1")).unwrap();
    p.app.show_difference(gone);
    p.clicks_button("bring back");
    p.waits_until("one is left", |p| p.said().len() == 1);
    assert!(p.said()[0].starts_with("R2: Turned"));
    assert_eq!(p.doc().board.footprints.len(), 2);
    p.command('z');
    assert_eq!(p.doc().board.footprints.len(), 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_part_of_a_schematic_comes_back_with_its_symbol() {
    let folder = folder("page");
    let path = folder.join("a.kicad_sch");
    let page = r#"(kicad_sch (version 20250114) (generator "x") (uuid "00000000-0000-0000-0000-000000000001") (paper "A4")
        (lib_symbols (symbol "D:R" (property "Reference" "R" (at 0 0 0)) (property "Value" "R" (at 0 0 0))
            (symbol "R_1_1" (pin passive line (at 0 3.81 270) (length 1.27) (name "" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27))))))))
        (symbol (lib_id "D:R") (at 50 50 0) (unit 1) (uuid "00000000-0000-0000-0000-0000000000aa")
            (property "Reference" "R1" (at 52 50 0)) (property "Value" "10k" (at 52 52 0))
            (instances (project "a" (path "/00000000-0000-0000-0000-000000000001" (reference "R1") (unit 1)))))
        (sheet_instances (path "/" (page "1"))))"#;
    std::fs::write(&path, page).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.select(vec![ecad_app::document::Target::Part(0)]);
    p.app.run(Command::Delete);
    p.app.run(Command::Differs);
    p.waits_until("it is missed", |p| p.said() == ["R1: 10k"]);
    p.app.take_back(0);
    p.waits_until("it is back", |p| p.app.differences().is_some_and(|d| d.is_empty()));
    let design = &p.doc().pages.as_ref().unwrap().design;
    assert_eq!((design.parts.len(), design.parts[0].reference.as_str()), (1, "R1"));
    assert!(design.symbol(&design.parts[0]).lib.is_some());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_file_of_a_colleague_is_put_together_with_mine() {
    let folder = folder("both");
    let path = folder.join("pair.kicad_pcb");
    std::fs::write(&path, PAIR).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.store = Some(Store::at(folder.join("kept")));
    // They got the file as it was, gave R2 another value and turned R1.
    let theirs = folder.join("theirs.kicad_pcb");
    let second = PAIR.rfind("10k").unwrap();
    let mut text = PAIR.to_owned();
    text.replace_range(second..second + 3, "22k");
    std::fs::write(&theirs, text.replace("(at 10 30)", "(at 10 35)")).unwrap();
    // I turned R2 and gave R1 another place.
    let of = |p: &Person, name: &str| p.doc().board.footprints.iter().position(|f| f.reference() == name).unwrap() as u32;
    p.app.select(vec![ecad_app::document::Target::Part(of(&p, "R2"))]);
    p.app.run(Command::Turn);
    p.app.select(vec![ecad_app::document::Target::Part(of(&p, "R1"))]);
    p.presses(ecad_app::input::Key::Right);
    p.wait(0.5);
    p.command('s');

    p.app.run(Command::Differs);
    p.waits_until("it is compared", |p| p.app.differences().is_some());
    p.clicks_button("choose a state");
    p.clicks_button("compare with a file");
    p.does(Event::File(theirs));
    p.waits_until("theirs is compared", |p| p.said().iter().any(|s| s.contains("22k")));
    p.clicks_button("put together");
    p.waits_until("both are in it", |p| !p.app.both_changed().is_empty());
    let r2 = &p.doc().board.footprints[of(&p, "R2") as usize];
    assert_eq!((r2.value(), r2.transform.rotate.0), ("22k", 90.0));
    let clashes = p.app.both_changed();
    assert!(clashes.len() == 1 && clashes[0].starts_with("R1: place"), "{clashes:?}");
    // What I have and they don't is still listed, and one click takes theirs.
    p.waits_until("it is compared again", |p| p.said().len() == 2 && p.said()[1].starts_with("R2: Turned"));
    p.app.take_back(0);
    p.waits_until("R1 is like theirs", |p| p.said().len() == 1);
    assert!(p.app.both_changed().is_empty(), "it is settled now");
    p.command('z');
    p.command('z');
    assert_eq!(p.doc().board.footprints[of(&p, "R2") as usize].value(), "10k");
    let _ = std::fs::remove_dir_all(folder);
}

/// 5 V from a plug, a regulator for 3.3 V, and a resistor in place of a circuit.
fn supplied(load: &str) -> String {
    let part = |lib: &str, name: &str, value: &str, x: usize, pads: &[(&str, &str, &str)]| {
        let pads = pads.iter().zip(1..).map(|((net, function, kind), i)| {
            format!(
                r#"(pad "{i}" smd rect (at {} 0) (size 1 1) (layers "F.Cu") (net "{net}") (pinfunction "{function}") (pintype "{kind}"))"#,
                2 * i
            )
        });
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (uuid "{name}") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {})"#,
            pads.collect::<String>()
        )
    };
    let two = |a| [(a, "1", "passive"), ("GND", "2", "passive")];
    let pins = [("GND", "GND", "power_in"), ("+3V3", "VO", "power_out"), ("+5V", "VI", "power_in")];
    format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e")) {}{}{})"#,
        part("Connector_BarrelJack:BarrelJack", "J1", "5V", 5, &two("+5V")),
        part("Package_TO_SOT_SMD:SOT-223-3", "U1", "AMS1117-3.3", 20, &pins),
        part("Resistor_SMD:R_2512", "R1", load, 45, &two("+3V3")),
    )
}

#[test]
fn what_a_board_does_differently_stands_above_the_list() {
    let folder = folder("behaviour");
    let (path, other) = (folder.join("new.kicad_pcb"), folder.join("old.kicad_pcb"));
    std::fs::write(&path, supplied("66")).unwrap();
    std::fs::write(&other, supplied("33")).unwrap();
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.store = Some(Store::at(folder.join("kept")));
    p.app.run(Command::Differs);
    p.waits_until("one can choose", |p| p.app.place_of_button("compare with a file").is_some());
    p.clicks_button("compare with a file");
    p.does(Event::File(other));
    p.waits_until("it is powered up", |p| p.app.behaves().is_some());
    // 3.3 V at 33 and at 66 ohms.
    let does = |p: &Person| -> Vec<String> {
        p.app.behaves().unwrap().iter().map(|s| format!("{}: {}", s.name.english(), s.words().english())).collect()
    };
    let half = "+3V3: gives 50 mA less: 50 mA in normal use, was 100 mA; 50 mA at most, was 100 mA";
    assert!(does(&p).iter().any(|s| s == half), "{:#?}", does(&p));
    let place = |p: &Person, name: &str| p.app.behaves().unwrap().iter().position(|s| s.name.starts_with(name)).unwrap();

    // A click shows the part or the net on the board, and another one lets go of it.
    let regulator = p.doc().board.footprints.iter().position(|f| f.reference() == "U1").unwrap() as u32;
    let i = place(&p, "U1");
    p.app.show_behaviour(i);
    assert_eq!(p.doc().selection, [ecad_app::document::Target::Part(regulator)]);
    p.app.show_behaviour(i);
    assert!(p.doc().selection.is_empty());

    // It follows the board: with the resistor of before, nothing is different any more.
    p.app.show_difference(0);
    p.clicks_button("bring back");
    p.waits_until("nothing is left", |p| p.said().is_empty() && p.app.behaves().is_none());
    p.command('z');
    p.waits_until("it is powered up again", |p| p.app.behaves().is_some());
    assert!(does(&p).iter().any(|s| s == half), "{:#?}", does(&p));
    let _ = std::fs::remove_dir_all(folder);
}

/// The files for a factory of a board, as they lie in a folder.
fn made(board: &str, folder: &std::path::Path) {
    let board = ecad_board::Board::parse(board.to_owned()).unwrap();
    let stamp = ecad_fab::Stamp::at(0);
    let job = ecad_fab::Job { board: &board, name: "pair", stamp: &stamp };
    std::fs::create_dir_all(folder).unwrap();
    for file in ecad_fab::gerbers(&job, &ecad_fab::GerberOptions::to_make()) {
        std::fs::write(folder.join(file.name), file.text).unwrap();
    }
}

#[test]
fn a_board_is_compared_with_what_a_factory_got() {
    let folder = folder("factory");
    let path = folder.join("pair.kicad_pcb");
    std::fs::write(&path, PAIR).unwrap();
    // They were made when one pad was larger.
    made(&PAIR.replacen("(size 1 1)", "(size 1 1.5)", 1), &folder.join("sent"));
    let mut p = Person::at(Document::open(&path).unwrap());
    p.app.store = Some(Store::at(folder.join("kept")));
    p.app.run(Command::Differs);
    p.waits_until("one can choose", |p| p.app.place_of_button("compare with a file").is_some());
    p.clicks_button("compare with a file");
    p.does(Event::File(folder.join("sent")));
    p.waits_until("it is compared", |p| p.app.differences().is_some());
    let strip = |y| format!("F.Cu at 9.00, {y} mm: 0.250 mm² only in the files");
    assert_eq!(p.said(), [strip("29.38"), strip("30.62")]);
    let before = p.app.camera.pose();
    p.app.show_difference(0);
    p.wait(1.0);
    assert!(p.app.camera.pose() != before);
    assert!(p.app.place_of_button("bring back").is_none() && p.app.place_of_button("put together").is_none());

    // One of the files brings the others along. Without the larger pad there is nothing to say.
    made(PAIR, &folder.join("same"));
    p.clicks_button("choose a state");
    p.clicks_button("compare with a file");
    p.does(Event::File(folder.join("same").join("pair-F_Cu.gtl")));
    p.waits_until("it is the same", |p| p.app.differences().is_some_and(|d| d.is_empty()));
    let _ = std::fs::remove_dir_all(folder);
}
