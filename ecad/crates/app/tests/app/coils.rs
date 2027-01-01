//! The coil designer: words in, coils side by side, a side pulled, one of them on the board.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Key};
use ecad_board::Board;

/// A board of 100 x 80 mm with an inductor on it.
const BOARD: &str = r#"(kicad_pcb (version 20250114) (generator "pcbnew")
  (general (thickness 1.6)) (paper "A4") (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user) (31 "F.CrtYd" user) (35 "F.Fab" user))
  (setup) (net 0 "") (net 1 "IN") (net 2 "OUT")
  (gr_rect (start 50 50) (end 150 130) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts") (uuid "10000000-0000-0000-0000-000000000001"))
  (footprint "Own:L" (layer "F.Cu") (uuid "10000000-0000-0000-0000-000000000002") (at 100 90)
    (property "Reference" "L1" (at 0 -3 0) (layer "F.SilkS") (uuid "10000000-0000-0000-0000-000000000003"))
    (property "Value" "4.7uH" (at 0 3 0) (layer "F.Fab") (uuid "10000000-0000-0000-0000-000000000004"))
    (pad "1" smd rect (at -2 0) (size 1 1) (layers "F.Cu") (net 1 "IN") (uuid "10000000-0000-0000-0000-000000000005"))
    (pad "2" smd rect (at 2 0) (size 1 1) (layers "F.Cu") (net 2 "OUT") (uuid "10000000-0000-0000-0000-000000000006"))))"#;

fn start() -> Person {
    Person::at(Document::new("coils.kicad_pcb".into(), Board::parse(BOARD).unwrap()))
}

fn waits(p: &mut Person) {
    p.wait(0.02);
    while p.app.searches_coils() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        p.wait(0.01);
    }
    p.wait(0.02);
}

/// The value of the chosen one, in µH.
fn value(p: &Person, i: usize) -> f64 {
    let all = p.app.offered_coils();
    let text = all[i].split("Inductance ").nth(1).unwrap_or_else(|| panic!("{all:?}"));
    text.split_whitespace().next().unwrap().trim_end_matches(';').parse().unwrap()
}

#[test]
fn words_give_coils_and_one_goes_on_the_board() {
    let mut p = start();
    p.app.run(Command::Coils);
    waits(&mut p);
    assert!(!p.app.offered_coils().is_empty(), "the example shows what it does: {:?}", p.app.no_coil());
    p.types("2.2 uH, 0.5 A, at most 20 mm wide");
    waits(&mut p);
    let l = value(&p, 0);
    assert!((l / 2.2 - 1.0).abs() < 0.05, "{l}");
    p.clicks_button("Put it on the board");
    p.clicks(75.0, 75.0);
    let parts = &p.doc().board.footprints;
    assert_eq!(parts.len(), 2);
    let made = parts.iter().find(|f| f.reference() == "L2").expect("a name of its own");
    assert!((made.transform.translate.x - 75_000_000).abs() < 3_000_000, "{:?}", made.transform.translate);
    assert!(p.app.offered_coils().is_empty());
}

#[test]
fn a_side_is_pulled_and_the_values_follow() {
    let mut p = start();
    p.clicks(100.0, 90.0);
    p.app.run(Command::Coils);
    waits(&mut p);
    // The value of the part was asked for.
    let before = value(&p, 0);
    assert!((before / 4.7 - 1.0).abs() < 0.05, "{before}");
    let side = p.app.side_of_coil(1).unwrap().map(f64::from);
    p.does(Event::Pointer(side));
    p.does(Event::Press(Button::Left));
    p.does(Event::Pointer([side[0] + 30.0, side[1]]));
    p.wait(0.02);
    let during = value(&p, 0);
    assert!(during > before * 1.03, "{before} and {during}");
    p.does(Event::Release(Button::Left));
    p.wait(0.05);
    let after = value(&p, 0);
    assert!((after / during - 1.0).abs() < 0.02, "{during} and {after}");
    // It takes the place of the part, with its nets.
    p.clicks_button("Put it at L1");
    let d = p.doc();
    assert_eq!(d.board.footprints.len(), 1);
    let f = &d.board.footprints[0];
    assert_eq!(f.reference(), "L1");
    let nets = ["1", "2"].map(|name| f.pads.iter().find(|n| n.number == name).map(|n| d.board.nets[n.net.0 as usize].clone()).unwrap());
    assert_eq!(nets, ["IN", "OUT"]);
    // Opened again, it is the coil as it was left.
    p.clicks(100.0, 90.0);
    p.app.run(Command::Coils);
    waits(&mut p);
    assert!((value(&p, 0) / after - 1.0).abs() < 0.01);
    p.presses(Key::Escape);
    p.wait(0.02);
    assert!(p.app.offered_coils().is_empty());
    p.command('z');
    assert!(p.doc().board.footprints[0].lib_id.starts_with("Own"));
}

#[test]
fn what_cannot_be_made_says_why() {
    let mut p = start();
    p.app.run(Command::Coils);
    waits(&mut p);
    p.types("10 mH, 10 A, at most 5 mm wide");
    waits(&mut p);
    let why = p.app.no_coil().unwrap().to_owned();
    assert!(!why.is_empty(), "{why}");
}

#[test]
fn a_designer_that_is_opened_again_and_again_looks_for_coils_one_at_a_time() {
    let mut p = start();
    let from = std::time::Instant::now();
    p.app.run(Command::Coils);
    waits(&mut p);
    let once = from.elapsed();
    for _ in 0..40 {
        p.app.run(Command::Coils);
        p.wait(0.01);
        p.does(Event::Key(Key::Escape));
    }
    let from = std::time::Instant::now();
    p.app.run(Command::Coils);
    waits(&mut p);
    // The last one that was closed, then its own.
    assert!(from.elapsed() < once * 6, "{:?}, and once {once:?}", from.elapsed());
}
