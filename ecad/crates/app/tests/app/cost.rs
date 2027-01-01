//! What makes a board dear: the same value written in two ways becomes one, and a step back brings it back.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_thrift::{Hint, Kind};
use std::time::Duration;

fn board() -> String {
    let part = |name: &str, value: &str, x: u32| {
        format!(
            r#"(footprint "x:R_0603_1608Metric" (layer "F.Cu") (at {x} 5) (attr smd)
            (property "Reference" "{name}" (at 0 -2) (layer "F.Fab")) (property "Value" "{value}" (at 0 2) (layer "F.Fab"))
            (pad "1" smd rect (at -0.8 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask") (net "A"))
            (pad "2" smd rect (at 0.8 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask") (net "B")))"#
        )
    };
    format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (25 "Edge.Cuts" user) (35 "F.Fab" user))
        (gr_rect (start 0 0) (end 30 10) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")) {}{}{})"#,
        part("R1", "4.7k", 5),
        part("R2", "4k7", 12),
        part("R3", "4.7k", 19)
    )
}

fn waits(p: &mut Person, is_it: impl Fn(&[Hint]) -> bool) {
    for _ in 0..20_000 {
        if p.app.cost().is_some_and(&is_it) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

fn value(p: &Person) -> String {
    let doc = p.doc();
    doc.board.footprints.iter().find(|f| f.reference() == "R2").unwrap().field("Value").unwrap().to_owned()
}

#[test]
fn one_click_makes_one_value_of_two() {
    let file = std::env::temp_dir().join(format!("ecad-cost-{}.kicad_pcb", std::process::id()));
    std::fs::write(&file, board()).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.run(Command::Cost);
    waits(&mut p, |h| h.iter().any(|h| h.kind == Kind::Names));
    p.clicks_button("1 value is on two lines of the parts list");
    // What is not ticked stays as it is, and then there is nothing to change.
    p.clicks_button("join R2");
    p.clicks_button("join R2");
    p.clicks_button("Change it if it does no harm");
    waits(&mut p, |h| h.iter().all(|h| h.kind != Kind::Names));
    assert_eq!(value(&p), "4.7k");
    assert!(p.app.cost_said().unwrap().starts_with("R2 is 4.7k now, not 4k7"), "{:?}", p.app.cost_said());
    p.presses(Key::Escape);
    assert!(p.app.cost().is_none());
    p.command('z');
    assert_eq!(value(&p), "4k7");
    std::fs::remove_file(&file).unwrap();
}
