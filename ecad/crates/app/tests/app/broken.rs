//! Each part broken once, in the window.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::{Document, Target};
use ecad_app::input::{Event, Key, Mods};
use ecad_bench::{How, Level, Tested};
use ecad_board::Board;

/// 5 V, and two resistors of 1 kΩ to ground: 2.5 V in between.
fn board() -> Board {
    let part = |lib: &str, name: &str, value: &str, x: f64, nets: [&str; 2]| {
        let pad = |n: usize, y: f64| {
            let net = nets[n - 1];
            format!(r#"(pad "{n}" smd rect (at 0 {y}) (size 2 2) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{n}") (pintype "passive"))"#)
        };
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {}{})"#,
            pad(1, -1.5),
            pad(2, 1.5)
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {}{}{}{})"#,
        part("Connector_JST:JST_XH_1x02", "J1", "Power", 5.0, ["+5V", "GND"]),
        part("Capacitor_SMD:C_0805", "C1", "10uF 16V", 15.0, ["+5V", "GND"]),
        part("Resistor_SMD:R_0805", "R1", "1k", 25.0, ["+5V", "HALF"]),
        part("Resistor_SMD:R_0805", "R2", "1k", 35.0, ["HALF", "GND"]),
    );
    Board::parse(&text).unwrap()
}

/// Clicks a row, which may have to be brought into view first.
fn clicks(p: &mut Person, name: impl std::hash::Hash) {
    let name = ecad_app::ui::id(name);
    p.wait(0.05);
    let at = p.app.ui.place(name).expect("its row");
    p.app.ui.scroll_by("broken parts", at.y - 300.0);
    p.wait(1.0);
    let at = p.app.ui.place(name).expect("its row");
    p.clicks_at(f64::from(at.x) + 30.0, f64::from(at.y + at.h / 2.0));
}

fn waits(p: &mut Person) {
    for _ in crate::person::patience() {
        p.wait(0.01);
        if !p.app.broken.is_busy() {
            return p.wait(0.5);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the list is never worked out");
}

fn person() -> Person {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::F(12));
    p.does(Event::Mods(Default::default()));
    waits(&mut p);
    p
}

/// How many faults the test finds, and how many there are.
fn found(p: &Person) -> (usize, usize) {
    p.app.broken.trials().expect("a list").found(false)
}

#[test]
fn a_fault_opens_and_shows_its_part() {
    let mut p = person();
    let trials = p.app.broken.trials().expect("a list");
    assert!(trials.cautions[0].contains("doesn't make a board safe"));
    let r2 = p.doc().board.footprints.iter().position(|f| f.reference() == "R2").unwrap() as u32;
    let open = trials.all.iter().find(|t| t.part == r2 && t.how == How::Open).expect("R2 lets go");
    // Without R2 nothing flows through R1, so the middle is at 5 V.
    let (_, was, now) = open.nets[0];
    assert!(open.level == Level::Wrong && (was - 2.5).abs() < 0.01 && (now - 5.0).abs() < 0.01, "{open:#?}");
    let row = (open.part, open.what.clone());
    clicks(&mut p, ("broken", row.0, row.1.as_str()));
    p.wait(1.0);
    assert_eq!(p.app.broken.picked().map(|t| (t.part, t.how)), Some((r2, How::Open)));
    assert_eq!(p.doc().selection, [Target::Part(r2)]);
    // Once more closes it.
    clicks(&mut p, ("broken", row.0, row.1.as_str()));
    p.wait(0.5);
    assert!(p.app.broken.picked().is_none());
}

#[test]
fn a_place_less_to_measure_finds_less() {
    let mut p = person();
    let before = found(&p);
    let half = ecad_board::NetId(p.doc().board.nets.iter().position(|n| n == "HALF").unwrap() as u32);
    let trials = p.app.broken.trials().unwrap();
    assert!(trials.tested == Tested::SwitchOn && trials.test.contains(&half), "{:?}", trials.test);
    let name = format!("test {}", half.0);
    clicks(&mut p, ("check", name.as_str()));
    p.wait(0.5);
    let without = found(&p);
    assert!(without.0 < before.0 && without.1 == before.1, "{before:?} and {without:?}");
    let more = p.app.broken.trials().unwrap().more.clone();
    assert_eq!(more, [(half, before.0 - without.0)], "it says where to measure");
    // It is still there to be ticked again.
    clicks(&mut p, ("check", name.as_str()));
    p.wait(0.5);
    assert_eq!(found(&p), before);
    p.clicks_button("usual test");
    p.wait(0.5);
    assert_eq!(p.app.broken.trials().unwrap().tested, Tested::SwitchOn);
}

#[test]
fn the_list_goes_into_a_file() {
    let mut p = person();
    p.clicks_button("save broken parts");
    p.wait(0.2);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::NameFaults(name) if name == "a")));
    let file = std::env::temp_dir().join(format!("broken-{}", std::process::id()));
    p.does(Event::SaveFaults(file.clone()));
    let file = file.with_extension("csv");
    let words = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(words.contains("\"R2\"") && words.contains("Checked by") && words.contains("doesn't make a board safe"), "{words}");
}

#[test]
fn a_changed_board_is_tried_again_when_one_asks() {
    let mut p = person();
    let r2 = p.app.broken.trials().unwrap().parts.iter().position(|n| n == "R2").unwrap() as u32;
    let what = p.app.broken.trials().unwrap().all.iter().find(|t| t.part == r2 && t.how == How::Open).unwrap().what.clone();
    clicks(&mut p, ("broken", r2, what.as_str()));
    let r1 = p.doc().board.footprints.iter().position(|f| f.reference() == "R1").unwrap() as u32;
    p.app.select(vec![Target::Part(r1)]);
    p.app.run(Command::Delete);
    p.wait(0.5);
    assert!(!p.app.broken.is_busy(), "nobody asked");
    assert_eq!(p.app.broken.picked().map(|t| t.how), Some(How::Open), "the old list still names its parts");
    p.clicks_button("break again");
    waits(&mut p);
    assert!(p.app.broken.trials().unwrap().all.iter().all(|t| p.doc().board.footprints[t.part as usize].reference() != "R1"));
}
