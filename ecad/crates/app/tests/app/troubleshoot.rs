//! A real board that doesn't work: one measurement after the other.

use crate::person::Person;
use crate::switch_on::board;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::input::Key;

fn waits(p: &mut Person) {
    for _ in 0..20_000 {
        p.wait(0.01);
        if !p.app.troubleshoot.is_busy() {
            return p.wait(0.5);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("it never ends");
}

fn person() -> Person {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.app.run(Command::Troubleshoot);
    waits(&mut p);
    p
}

fn title(p: &Person) -> String {
    let t = &p.app.troubleshoot;
    t.hunt().unwrap().places[t.asks().expect("something to measure")].title.clone()
}

/// Measures as if this part were missing, until it is found.
#[test]
fn a_missing_resistor_is_found() {
    let mut p = person();
    assert!(p.app.troubleshoot.asks().is_none(), "first it wants to know what doesn't work");
    p.clicks_button("I don't know");
    for _ in 0..8 {
        p.wait(0.3);
        let now = title(&p);
        // R1 is missing, so nothing comes from +5V to HALF.
        let shows = match &*now {
            "Volts on HALF" => "0",
            "Volts on +5V" => "5,02",
            "Ohms from +5V to ground" => "OL",
            "Ohms from HALF to ground" => "1k",
            "Ohms between +5V and HALF" | "Ohms between HALF and +5V" => "OL",
            other if other.contains("leg") => "0.3",
            other => panic!("{other}"),
        };
        p.types(shows);
        p.presses(Key::Enter);
        p.wait(0.2);
        let t = &p.app.troubleshoot;
        if t.outcome().unwrap().is_found {
            break;
        }
    }
    let t = &p.app.troubleshoot;
    let first = &t.hunt().unwrap().entries[t.outcome().unwrap().lines[0].entries[0]];
    assert!(first.says.contains("R1"), "{}", first.says);
    // A click on it shows where it is.
    p.clicks_button("Show it");
    p.wait(0.3);
    let at = p.doc().board.footprints.iter().position(|f| f.reference() == "R1").unwrap();
    assert_eq!(p.doc().selection, [Target::Part(at as u32)]);
}

#[test]
fn what_makes_no_sense_is_not_taken() {
    let mut p = person();
    p.clicks_button("Nothing works at all");
    p.wait(0.3);
    let was = title(&p);
    p.types("abc");
    p.presses(Key::Enter);
    p.wait(0.2);
    assert_eq!(title(&p), was);
    assert!(p.app.troubleshoot.outcome().is_some());
    // Somebody can't get at it: another place is asked for.
    p.clicks_button("can't get at it");
    p.wait(0.2);
    assert!(p.app.troubleshoot.asks().is_none() || title(&p) != was);
}

#[test]
fn practice_plays_the_meter() {
    let mut p = person();
    p.clicks_button("practise");
    waits(&mut p);
    assert!(p.app.troubleshoot.hidden().is_some());
    let before = p.app.troubleshoot.asks();
    assert!(before.is_some());
    p.presses(Key::Enter);
    p.wait(0.3);
    let t = &p.app.troubleshoot;
    assert_eq!(t.readings_count(), 1, "the meter was read");
    // It never asks for ever.
    for _ in 0..40 {
        if p.app.troubleshoot.asks().is_none() {
            break;
        }
        p.presses(Key::Enter);
        p.wait(0.1);
    }
    assert!(p.app.troubleshoot.asks().is_none(), "{} readings and still no end", p.app.troubleshoot.readings_count());
    p.clicks_button("troubleshoot anew");
    p.wait(0.2);
    assert!(p.app.troubleshoot.hidden().is_none() && p.app.troubleshoot.asks().is_none());
}
