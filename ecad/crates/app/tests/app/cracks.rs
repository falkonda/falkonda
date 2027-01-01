//! Which solder joints crack first, in the window: where the board is used is picked, or typed in numbers.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use ecad_app::ui::id;
use ecad_bench::cracks::{Cause, What};
use ecad_board::Board;

/// Two pads with a body between them.
fn chip(lib: &str, name: &str, value: &str, [x, y]: [f64; 2], [long, wide]: [f64; 2]) -> String {
    let half = long / 2.0;
    let pad = |n: u32, x: f64| format!(r#"(pad "{n}" smd rect (at {x} 0) (size 1 {wide}) (layers "F.Cu" "F.Mask") (net "N{n}") (pintype "passive"))"#);
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {} {})"#,
        pad(1, -half), pad(2, half)
    )
}

fn hole(name: &str, x: f64, y: f64) -> String {
    format!(
        r#"(footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "MountingHole" (at 0 0) (layer "F.Fab")) (pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask")))"#
    )
}

fn board() -> Board {
    let parts = [
        hole("H1", 5.0, 5.0),
        hole("H2", 95.0, 5.0),
        hole("H3", 5.0, 75.0),
        hole("H4", 95.0, 75.0),
        chip("Resistor_SMD:R_2512_6332Metric", "R1", "1", [50.0, 40.0], [6.3, 3.2]),
        chip("Resistor_SMD:R_0402_1005Metric", "R2", "1k", [30.0, 20.0], [1.0, 0.5]),
        chip("Resistor_SMD:R_0402_1005Metric", "R3", "1k", [40.0, 20.0], [1.0, 0.5]),
        chip("Resistor_SMD:R_0402_1005Metric", "R4", "1k", [60.0, 20.0], [1.0, 0.5]),
        chip("Capacitor_SMD:C_1812_4532Metric", "C1", "10uF", [13.0, 9.0], [4.5, 3.2]),
    ];
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 100 80) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    );
    Board::parse(text).unwrap()
}

impl Person {
    fn waits_for_cracks(&mut self) {
        for _ in 0..20_000 {
            self.wait(0.01);
            if !self.app.cracks.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the list is never worked out");
    }

    /// The use that is picked, and after how many years the first joint cracks and which one that is.
    fn first(&self) -> (&str, Option<(&str, f64)>) {
        let (joints, how, rows) = self.app.cracks.now().expect("a list");
        let first = rows.iter().find_map(|r| Some((joints.name(joints.all[r.joint].part), r.years?[0])));
        (how.key, first)
    }

    /// Clicks a row or a field, which may have to be brought into view first.
    fn finds_crack(&mut self, name: impl std::hash::Hash) {
        let name = id(name);
        self.app.ui.scroll_by("cracks", -5000.0);
        self.wait(1.0);
        for _ in 0..20 {
            if self.app.ui.place(name).is_some() {
                break;
            }
            self.app.ui.scroll_by("cracks", 100.0);
            self.wait(1.0);
        }
        let at = self.app.ui.place(name).expect("its place");
        self.clicks_at(f64::from(at.x) + 90.0, f64::from(at.y + at.h / 2.0));
    }

    /// Types over what stands in a field. Nothing takes it away.
    fn tells_cracks(&mut self, field: &str, words: &str) {
        self.finds_crack(("crack field", field));
        self.command('a');
        match words.is_empty() {
            true => self.presses(Key::Backspace),
            false => self.types(words),
        }
        self.presses(Key::Enter);
        self.waits_for_cracks();
    }
}

fn person() -> Person {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::Letter('j'));
    p.does(Event::Mods(Default::default()));
    p.waits_for_cracks();
    p
}

#[test]
fn where_it_is_used_is_picked_and_says_what_cracks_first() {
    let mut p = person();
    assert_eq!(p.app.beside(), [Command::Cracks]);
    let (at, desk) = p.first();
    let (_, desk) = desk.expect("a joint");
    assert_eq!(at, "desk");
    p.finds_crack(("use", "bonnet"));
    let (at, hot) = p.first();
    let (name, hot) = hot.expect("a joint");
    assert_eq!((at, name), ("bonnet", "R1"), "the largest of the chips");
    assert!(hot < desk / 2.0, "{hot} {desk}");
}

#[test]
fn a_joint_opens_with_what_helps_and_shows_the_part() {
    let mut p = person();
    p.finds_crack(("use", "bonnet"));
    p.finds_crack(("crack", "years", "R1"));
    p.waits_for_cracks();
    let part = p.doc().board.footprints.iter().position(|f| f.reference() == "R1").unwrap() as u32;
    assert_eq!(p.doc().selection, [Target::Part(part)]);
    let helps = p.app.cracks.helps().expect("what helps");
    let smaller = helps.iter().find(|h| matches!(h.what, What::Smaller(_))).expect("a smaller one");
    assert!(smaller.gain.is_some_and(|g| g > 1.5), "{helps:?}");
    // In another use, something else may help.
    p.finds_crack(("use", "pocket"));
    assert!(p.app.cracks.helps().is_none());
}

#[test]
fn own_numbers_are_typed_and_what_cannot_be_read_changes_nothing() {
    let mut p = person();
    p.finds_crack(("use", "own"));
    assert_eq!(p.first(), ("own", None), "nothing is known yet");
    p.tells_cracks("warm", "60 °C, 2 a day");
    let warm = p.first().1.expect("a joint").1;
    p.tells_cracks("warm", "a lot");
    assert_eq!(p.first().1.expect("a joint").1, warm);
    assert!(p.app.beside() == [Command::Cracks], "letters are no commands while one types");
    p.tells_cracks("warm", "60 °C, 4 a day");
    let twice = p.first().1.expect("a joint").1;
    // Not quite half, as solder that stays warm for a shorter time creeps less.
    assert!((1.4..2.0).contains(&(warm / twice)), "{warm} {twice}");
    p.tells_cracks("falls", "1.5 m");
    let (_, how, rows) = p.app.cracks.now().unwrap();
    assert_eq!(how.fall, Some(1.5));
    assert!(rows.iter().all(|r| r.falls.is_some()));
    // An empty field takes the number back.
    p.tells_cracks("falls", "");
    assert_eq!(p.app.cracks.now().unwrap().1.fall, None);
    p.tells_cracks("shaken", "3 g, 120 Hz, 20 hours");
    assert!(p.app.cracks.now().unwrap().2.iter().any(|r| r.shaking.is_some() && matches!(r.cause, Cause::Warmth | Cause::Shaking)));
}

#[test]
fn lead_is_a_tick_and_the_list_goes_into_a_file() {
    let mut p = person();
    p.finds_crack(("use", "bonnet"));
    let before = p.first().1.unwrap().1;
    p.clicks_button("leaded");
    p.waits_for_cracks();
    assert_ne!(p.first().1.unwrap().1, before);
    p.clicks_button("save cracks");
    p.wait(0.2);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::NameCracks(name) if name == "a")));
    let file = std::env::temp_dir().join(format!("cracks-{}", std::process::id()));
    p.does(Event::SaveCracks(file.clone()));
    let file = file.with_extension("csv");
    let words = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(words.contains("\"R1\"") && words.contains("\"C1\""), "{words}");
    // Another page takes its place.
    p.app.run(Command::Ages);
    p.wait(0.5);
    assert_eq!(p.app.beside(), [Command::Ages]);
}
