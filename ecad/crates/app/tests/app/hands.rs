//! What hands at random have broken once (`examples/hands`), each with the shortest way to it.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use std::path::PathBuf;

/// The schematic of two sheets, with its board shown.
fn with_both(name: &str) -> (Person, PathBuf) {
    let (mut p, dir) = Person::with_schematic(name);
    let path = dir.join("test.kicad_pcb");
    std::fs::write(&path, crate::project::board()).unwrap();
    p.app.meet(Document::open(&path).unwrap());
    p.app.run(Command::Switch);
    assert!(p.sees_board());
    (p, dir)
}

fn part(p: &Person, name: &str) -> Target {
    let i = p.doc().board.footprints.iter().position(|f| f.reference() == name).unwrap();
    Target::Part(i as u32)
}

/// The change goes to a sheet nobody looks at. It counted as saved, but was in no file.
#[test]
fn a_change_from_the_board_is_saved_on_a_sheet_that_is_not_shown() {
    let (mut p, dir) = with_both("hands-sheet");
    let r3 = part(&p, "R3");
    p.app.select(vec![r3]);
    p.does(Event::Mods(Mods { shift: true, ..Mods::default() }));
    p.presses(Key::Letter('k'));
    p.does(Event::Mods(Mods::default()));
    p.wait(0.2);
    p.command('s');
    p.wait(0.5);
    let below = std::fs::read_to_string(dir.join("power.kicad_sch")).unwrap();
    assert!(below.contains("\"Placement\""), "{below}");
    assert!(!p.doc().is_unsaved());
}

/// Nothing was changed, so one step back takes the change before it.
#[test]
fn a_change_that_changes_nothing_is_no_step() {
    let (mut p, _) = with_both("hands-nothing");
    let r1 = part(&p, "R1");
    p.app.select(vec![r1]);
    p.app.run(Command::Turn);
    p.command('s');
    p.wait(0.5);
    assert!(!p.doc().is_unsaved());
    p.app.doc.as_mut().unwrap().change("Nothing", |_| Ok(None)).unwrap();
    assert!(!p.doc().is_unsaved());
    p.command('z');
    assert!(p.doc().is_unsaved());
    p.command('y');
    assert!(!p.doc().is_unsaved(), "it is as in the file");
}

/// Five thousand letters are wider than the numbers of the picture go.
#[test]
fn a_very_long_value_is_drawn() {
    let (mut p, _) = Person::with_schematic("hands-long");
    p.clicks(50.8, 50.8);
    p.presses(Key::Letter('v'));
    p.wait(0.05);
    p.command('a');
    p.types(&"W".repeat(5000));
    p.presses(Key::Enter);
    p.wait(0.2);
    p.app.run(Command::Fit);
    p.wait(0.2);
    assert_eq!(p.has(), ["Part  R1"]);
}

/// What is new was tried by hands at random and in small windows, before it stands in the note.
#[test]
fn everything_was_tried_hard() {
    let note = std::fs::read_to_string("../../docs/notes/hard-tests.md").unwrap();
    let list = note.split("### In the window").nth(1).unwrap().split("###").next().unwrap();
    let new: Vec<_> = Command::ALL.iter().filter(|c| !list.contains(&format!("`{c:?}`"))).collect();
    assert!(new.is_empty(), "try {new:?} as docs/notes/hard-tests.md says, then add them there");
}
