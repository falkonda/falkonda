//! Memory timing: a line that comes too late is red, and a click gives it the time that it lacks.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key, Mods};
use ecad_board::Board;

#[path = "../../../memory/tests/board/mod.rs"]
mod board;

fn at(longer: &[(&str, usize)]) -> Person {
    Person::at(Document::new("a.kicad_pcb".into(), Board::parse(board::board(longer)).unwrap()))
}

impl Person {
    fn asks_for_timing(&mut self) {
        self.does(Event::Mods(Mods { alt: true, ..Mods::default() }));
        self.presses(Key::F9);
        self.does(Event::Mods(Mods::default()));
        self.waits_until("the time of each line", |p| p.app.timing_shown().is_some());
    }

    fn sees_timing(&mut self) -> (usize, usize, String, f64) {
        self.waits_until("the time of each line", |p| p.app.timing_shown().is_some());
        let (bad, all, net, spare) = self.app.timing_shown().unwrap();
        (bad, all, net.to_owned(), spare)
    }
}

#[test]
fn a_late_line_is_red_until_it_is_repaired() {
    let mut p = at(&[("DQ5", 13)]);
    p.wait(0.2);
    assert!(p.app.timing_shown().is_none(), "nothing is worked out before one asks");
    p.asks_for_timing();
    assert_eq!(p.app.beside(), [Command::MemoryTiming]);
    let (bad, all, net, spare) = p.sees_timing();
    assert_eq!((bad, all, net.as_str()), (1, 9 + 24, "/DQ5"));
    assert!(spare < -3.0, "{spare}");
    let tracks = p.doc().board.tracks.len();
    p.clicks_button("Repair the red lines");
    p.waits_until("the repair", |p| p.app.timing_said().is_some());
    p.wait(0.2);
    println!("{:?}", p.app.timing_said());
    let (bad, _, _, spare) = p.sees_timing();
    assert!(bad == 0 && spare > 0.0, "{spare}");
    assert!(p.app.timing_said().is_some_and(|s| s.starts_with("DQ5 is") && s.contains("shorter")));
    // It is one step to take back.
    p.command('z');
    p.wait(0.2);
    assert_eq!(p.doc().board.tracks.len(), tracks);
    assert_eq!(p.sees_timing().0, 1);
}

#[test]
fn a_pasted_list_tells_the_ways_inside_of_the_processor() {
    let mut p = at(&[]);
    p.asks_for_timing();
    assert_eq!(p.sees_timing().0, 0);
    // It lies below the list.
    p.wait(0.1);
    let list = p.app.place_of_button("timing speed Found").unwrap();
    p.does(Event::Pointer(list));
    p.does(Event::Wheel(-20.0));
    p.wait(0.5);
    p.clicks_button("paste case");
    let list: String = (0..38).map(|i| format!("{i}\t{}\n", if i == 7 { 195 } else { 35 })).collect();
    p.does(Event::Paste(format!("Ball\tDelay (ps)\n{list}")));
    p.wait(0.2);
    assert_eq!(p.app.timing_said(), Some("38 pads of U1 tell their way to the chip now"));
    let (bad, _, net, spare) = p.sees_timing();
    assert_eq!((bad, net.as_str()), (1, "/DQ5"), "{spare}");
    p.command('z');
    p.wait(0.2);
    assert_eq!(p.sees_timing().0, 0);
    // What is pasted later is no list.
    p.does(Event::Paste("A1 5 mm".to_owned()));
    assert_eq!(p.app.timing_said(), Some("38 pads of U1 tell their way to the chip now"));
}

#[test]
fn another_speed_gives_another_answer() {
    let mut p = at(&[]);
    p.asks_for_timing();
    let (bad, _, _, spare) = p.sees_timing();
    assert!(bad == 0 && spare > 0.0);
    p.clicks_button("timing speed 1600");
    p.wait(0.2);
    assert!(p.sees_timing().3 < spare - 50.0);
    p.clicks_button("timing speed Found");
    p.wait(0.2);
    assert!((p.sees_timing().3 - spare).abs() < 1e-9);
}

#[test]
fn a_board_without_a_memory_says_so() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), Board::parse(crate::pairs::board()).unwrap()));
    p.does(Event::Mods(Mods { alt: true, ..Mods::default() }));
    p.presses(Key::F9);
    p.does(Event::Mods(Mods::default()));
    p.wait(0.5);
    assert_eq!(p.app.beside(), [Command::MemoryTiming]);
    assert!(p.app.timing_shown().is_none());
}
