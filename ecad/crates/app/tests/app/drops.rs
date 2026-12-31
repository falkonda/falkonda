//! Teardrops on and off, for all and for one, and only some areas filled.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::{Document, Target};
use ecad_app::input::Key;
use ecad_board::Board;
use ecad_scene::Source;

const BOARD: &str = r#"(kicad_pcb (version 20260710) (generator "test") (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
  (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "d"))
  (footprint "R" (layer "F.Cu") (at 30 10) (property "Reference" "R1" (at 0 -2) (layer "F.SilkS"))
    (pad "1" smd rect (at 0 0) (size 1.5 1.5) (layers "F.Cu") (net "/A")))
  (via (at 10 10) (size 2) (drill 1) (layers "F.Cu" "B.Cu") (net "/A") (uuid "v"))
  (segment (start 10 10) (end 30 10) (width 0.3) (layer "F.Cu") (net "/A") (uuid "t")) MORE)"#;

fn person(more: &str) -> Person {
    Person::at(Document::new("a.kicad_pcb".into(), Board::parse(BOARD.replace("MORE", more)).unwrap()))
}

fn drops(p: &Person) -> usize {
    p.doc().board.zones.iter().filter(|z| z.teardrop.is_some()).count()
}

fn picks(p: &mut Person, is_it: impl Fn(Source) -> bool) {
    let i = p.doc().scene.items.iter().position(|i| is_it(i.source)).unwrap();
    p.app.select(vec![Target::Item(i as u32)]);
    p.wait(0.1);
}

fn opens(p: &mut Person) {
    p.app.run(Command::Teardrops);
    p.wait(0.1);
}

fn presses_switch(p: &mut Person, name: &str) {
    p.clicks_button(name);
    p.waits_until("the teardrops are there", |p| !p.app.is_making_drops());
    p.wait(0.1);
}

#[test]
fn a_whole_board_gets_teardrops() {
    let mut p = person("");
    opens(&mut p);
    presses_switch(&mut p, "Switch on");
    assert_eq!(drops(&p), 2);
    // One step back takes all of it away, and nothing makes them again.
    p.app.run(Command::Undo);
    p.wait(0.3);
    assert_eq!(drops(&p), 0);
    p.app.run(Command::Redo);
    assert_eq!(drops(&p), 2);

    opens(&mut p);
    presses_switch(&mut p, "Switch off teardrops");
    assert_eq!(drops(&p), 0);
    opens(&mut p);
    p.presses(Key::Escape);
    p.wait(0.1);
    assert!(p.app.place_of_button("Switch on").is_none());
}

#[test]
fn only_what_is_selected() {
    let mut p = person("");
    picks(&mut p, |s| matches!(s, Source::Via(_)));
    opens(&mut p);
    presses_switch(&mut p, "Switch on");
    assert_eq!(drops(&p), 1);
}

#[test]
fn a_tick_at_one_via_and_pad() {
    let mut p = person("");
    for (n, is_via) in [(1, true), (2, false)] {
        picks(&mut p, |s| if is_via { matches!(s, Source::Via(_)) } else { matches!(s, Source::Pad { .. }) });
        p.clicks_button("Teardrops");
        p.waits_until("there is one more", |p| drops(p) == n);
    }
    // They follow what is moved, on a board without any area.
    p.presses(Key::Escape);
    let before = format!("{:?}", p.doc().board.zones.iter().map(|z| &z.outline).collect::<Vec<_>>());
    picks(&mut p, |s| matches!(s, Source::Via(_)));
    p.app.run(Command::Move);
    p.clicks(10.0, 14.0);
    p.waits_until("they moved along", |p| {
        before != format!("{:?}", p.doc().board.zones.iter().map(|z| &z.outline).collect::<Vec<_>>())
    });
    picks(&mut p, |s| matches!(s, Source::Pad { .. }));
    p.clicks_button("Teardrops");
    p.waits_until("one is gone", |p| drops(p) == 1);
}

#[test]
fn only_the_selected_area_is_filled() {
    let area = |net: &str, layer: &str, from: u32| {
        format!(
            r#"(zone (net "{net}") (layer "{layer}") (uuid "z{from}") (connect_pads yes (clearance 0.5)) (min_thickness 0.25)
            (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5) (island_removal_mode 1))
            (polygon (pts (xy {from} 1) (xy 39 1) (xy 39 19) (xy {from} 19))))"#
        )
    };
    let mut p = person(&(area("GND", "F.Cu", 1) + &area("GND", "B.Cu", 2)));
    let filled = |p: &Person| p.doc().board.zones.iter().map(|z| !z.fills.is_empty()).collect::<Vec<_>>();
    assert_eq!(filled(&p), [false, false]);
    p.app.run(Command::FillSome);
    p.wait(0.1);
    assert!(p.app.notice.as_ref().unwrap().text.starts_with("Select a copper area first"));
    picks(&mut p, |s| matches!(s, Source::Zone(1)));
    p.clicks_button("fill only this");
    p.waits_until("it is filled", |p| filled(p) != [false, false]);
    assert_eq!(filled(&p), [false, true]);
}
