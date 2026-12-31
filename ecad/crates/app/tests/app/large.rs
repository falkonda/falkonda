//! What is done to a large board is worked out beside the window, and must come out as on a small one.

use crate::large_board::large_board;
use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::input::{Button, Event};
use ecad_board::Board;
use std::time::Duration;

fn person() -> Person {
    let board = Board::parse(&large_board(3000)).unwrap();
    let p = Person::at(Document::new("large.kicad_pcb".into(), board));
    assert!(p.doc().scene.items.len() > 20_000, "it counts as a large one");
    p
}

impl Person {
    /// Pictures go on until it is on the board. Gives how many there were before that.
    fn sees_it_come(&mut self) -> usize {
        let mut pictures = 0;
        while self.app.is_landing() {
            std::thread::sleep(Duration::from_millis(1));
            self.now += 0.01;
            self.app.update([], self.now);
            pictures += 1;
        }
        pictures
    }

    fn sends(&mut self, events: impl IntoIterator<Item = Event>) {
        self.now += 0.01;
        self.app.update(events, self.now);
    }

    fn file(&self) -> String {
        self.doc().board.doc.to_string()
    }

    /// Takes a part by its name and moves it by so many pixels, but does not put it down.
    fn takes(&mut self, name: &str) {
        let part = self.doc().board.footprints.iter().position(|f| f.reference() == name).unwrap();
        self.app.select(vec![Target::Part(part as u32)]);
        self.app.run(Command::ZoomToSelection);
        self.wait(1.0);
        self.sends([Event::Pointer([600.0, 400.0])]);
        self.app.run(Command::Move);
        for i in 1..=5 {
            self.sends([Event::Pointer([600.0 + 8.0 * f64::from(i), 400.0 + 4.0 * f64::from(i)])]);
        }
    }
}

#[test]
fn a_part_is_put_down_and_taken_back_beside_the_window() {
    let mut p = person();
    let (before, file) = (p.doc().board.clone(), p.file());
    p.takes("R1010");
    p.sends([Event::Press(Button::Left)]);
    p.sends([Event::Release(Button::Left)]);
    assert!(p.app.is_landing(), "it is not on the board yet");
    assert!(std::sync::Arc::ptr_eq(&before, &p.doc().board));
    p.sees_it_come();
    let place = |b: &Board| b.footprints.iter().find(|f| f.reference() == "R1010").unwrap().transform.translate;
    assert_ne!(place(&before), place(&p.doc().board));
    assert!(p.app.in_motion().is_none());
    assert!(p.doc().is_unsaved());
    assert_eq!(p.has(), ["R1010  R"], "it stays selected");

    // What is shown is what the board says, as if it was read anew.
    let moved = p.file();
    let fresh = Document::new("fresh.kicad_pcb".into(), Board::parse(&moved).unwrap());
    let shapes = |d: &Document| (d.scene.items.len(), d.scene.counts(), d.scene.bounds);
    assert_eq!(shapes(p.doc()), shapes(&fresh));

    p.app.run(Command::Undo);
    p.sees_it_come();
    assert!(p.file() == file, "all is as before");
    assert!(!p.doc().is_unsaved());
    p.app.run(Command::Redo);
    p.sees_it_come();
    assert!(p.file() == moved);
    assert!(p.doc().is_unsaved());
}

/// Whoever goes on at once meets the changed board, not the one from before.
#[test]
fn nothing_overtakes_a_change_that_is_on_its_way() {
    let mut p = person();
    let count = p.doc().board.footprints.len();
    let file = p.file();
    for name in ["R20", "R21", "R22"] {
        let part = p.doc().board.footprints.iter().position(|f| f.reference() == name).unwrap();
        p.app.select(vec![Target::Part(part as u32)]);
        p.app.run(Command::Delete);
    }
    assert_eq!(p.doc().board.footprints.len(), count - 3);
    // Three in a row, without a picture between them.
    for _ in 0..3 {
        p.app.run(Command::Undo);
    }
    p.sees_it_come();
    assert!(p.file() == file);
    p.app.run(Command::Redo);
    let part = p.doc().board.footprints.iter().position(|f| f.reference() == "R30").unwrap();
    p.app.select(vec![Target::Part(part as u32)]);
    p.app.run(Command::Delete);
    p.sees_it_come();
    let names: Vec<&str> = p.doc().board.footprints.iter().map(|f| f.reference()).collect();
    assert!(!names.contains(&"R20") && names.contains(&"R21"), "the redo came first");
    assert_eq!(names.len(), count - 2);
    // Nothing is left to make again after a new change.
    p.app.run(Command::Redo);
    p.sees_it_come();
    assert_eq!(p.doc().board.footprints.len(), count - 2);
}

#[test]
fn copper_and_the_board_in_3d_come_from_beside_the_window() {
    let mut p = person();
    p.app.run(Command::Fill);
    p.waits_until("the area is filled", |p| !p.doc().board.zones[0].fills.is_empty());
    assert_eq!(p.doc().board.next_undo(), Some("Fill the copper areas"));
    let fresh = Document::new("fresh.kicad_pcb".into(), Board::parse(&p.file()).unwrap());
    assert_eq!(p.doc().scene.counts(), fresh.scene.counts());

    p.app.run(Command::Space);
    assert!(!p.app.in_space(), "the flat board stays until there is something to see");
    // Who changes their mind stays there.
    p.app.run(Command::Space);
    p.wait(1.0);
    assert!(!p.app.in_space());
    p.app.run(Command::Space);
    p.waits_until("the board is there", |p| p.app.in_space());
}
