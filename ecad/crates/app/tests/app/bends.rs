//! Flexible parts, bends and stiffeners, on their page and with their pens.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Key};
use ecad_board::Board;
use ecad_flex::Flex;
use ecad_geom::{Pt, pt};

/// Four layers of 60 × 20 mm, and a plug at each end.
const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "test")
  (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user) (35 "F.Fab" user))
  (net 0 "") (net 1 "A")
  (footprint "Plug" (layer "F.Cu") (at 8 10)
    (property "Reference" "J1" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1))))
    (fp_rect (start -3 -3) (end 3 3) (stroke (width 0.1) (type solid)) (layer "F.Fab"))
    (pad "1" smd rect (at -2 0) (size 1 1) (layers "F.Cu") (net 1 "A"))
    (pad "2" smd rect (at -2 2) (size 1 1) (layers "F.Cu")))
  (footprint "Plug" (layer "F.Cu") (at 52 10)
    (property "Reference" "J2" (at 0 -4) (layer "F.SilkS") (effects (font (size 1 1))))
    (fp_rect (start -3 -3) (end 3 3) (stroke (width 0.1) (type solid)) (layer "F.Fab"))
    (pad "1" smd rect (at 2 0) (size 1 1) (layers "F.Cu") (net 1 "A"))
    (pad "2" smd rect (at 2 2) (size 1 1) (layers "F.Cu")))
  (gr_rect (start 0 0) (end 60 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
)"#;

fn person() -> Person {
    let mut p = Person::at(Document::new("board.kicad_pcb".into(), Board::parse(BOARD).unwrap()));
    p.app.run(Command::Flex);
    p.wait(1.0);
    p
}

fn mm(x: f64, y: f64) -> Pt {
    pt((x * 1e6) as i32, (y * 1e6) as i32)
}

fn screen(p: &Person, at: Pt) -> [f64; 2] {
    p.app.camera.to_screen([f64::from(at.x), f64::from(at.y)])
}

fn flex(p: &Person) -> Flex {
    Flex::of(&p.app.doc.as_ref().unwrap().board)
}

/// Pulls from one corner to the other.
fn pulls(p: &mut Person, from: Pt, to: Pt) {
    let [a, b] = [from, to].map(|q| screen(p, q));
    p.does(Event::Pointer(a));
    p.does(Event::Press(Button::Left));
    p.does(Event::Pointer([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]));
    p.does(Event::Pointer(b));
    p.does(Event::Release(Button::Left));
    p.wait(0.3);
}

fn clicks(p: &mut Person, at: Pt) {
    let at = screen(p, at);
    p.does(Event::Pointer(at));
    p.does(Event::Press(Button::Left));
    p.does(Event::Release(Button::Left));
    p.wait(0.3);
}

#[test]
fn a_board_gets_a_part_that_bends() {
    let mut p = person();
    p.clicks_button("Draw a flexible part");
    pulls(&mut p, mm(20.0, -2.0), mm(40.0, 22.0));
    let f = flex(&p);
    assert_eq!((f.areas.len(), f.bends.len()), (1, 0));
    p.clicks_button("pen Bend");
    clicks(&mut p, mm(30.0, 10.0));
    let f = flex(&p);
    assert_eq!(f.bends.len(), 1);
    assert_eq!(f.bends[0].line.map(|q| q.x), [30_000_000; 2]);
    // All of it can be taken back.
    p.presses(Key::Escape);
    p.app.run(Command::Undo);
    p.app.run(Command::Undo);
    assert!(flex(&p).is_none());
}

#[test]
fn what_is_chosen_can_be_changed() {
    let mut p = person();
    p.clicks_button("Draw a flexible part");
    pulls(&mut p, mm(20.0, -2.0), mm(40.0, 22.0));
    p.clicks_button("pen Bend");
    clicks(&mut p, mm(30.0, 10.0));
    // The new bend is chosen, so what it is like is open.
    let radius = flex(&p).bends[0].radius;
    p.clicks_button("Radius inside more");
    let more = flex(&p).bends[0].radius;
    assert!(more > radius, "{radius} {more}");
    p.clicks_button("Radius inside auto");
    assert_eq!(flex(&p).bends[0].radius, radius);
    p.clicks_button("bend to To the back");
    assert_eq!(flex(&p).bends[0].way.angle, -90.0);
    p.clicks_button("Angle more");
    assert!(flex(&p).bends[0].way.angle < -90.0);
    // A bend that is used again and again has to be much wider.
    p.clicks_button("moves");
    let f = flex(&p);
    assert!(f.bends[0].way.moves && f.bends[0].radius > 3 * radius, "{}", f.bends[0].radius);
    p.clicks_button("take it out");
    assert_eq!(flex(&p).bends.len(), 0);
}

#[test]
fn a_board_of_film_gets_its_plates() {
    let mut p = person();
    p.clicks_button("all flexible");
    p.wait(0.3);
    assert!(flex(&p).is_whole);
    p.clicks_button("pen Stiffener");
    clicks(&mut p, mm(8.0, 10.0));
    let f = flex(&p);
    assert_eq!(f.stiffeners.len(), 1);
    assert!(f.stiffeners[0].area.contains(mm(8.0, 10.0)));
    // The other plug is told to need one, and one press gives it.
    let faults = ecad_flex::check(&p.doc().board);
    let i = faults.iter().position(|f| f.text.contains("J2")).unwrap_or_else(|| panic!("{:?}", faults.iter().map(|f| &f.text).collect::<Vec<_>>()));
    p.clicks_button(&format!("repair {i}"));
    assert_eq!(flex(&p).stiffeners.len(), 2);
}

#[test]
fn folds_in_space_and_comes_back_flat() {
    let mut p = person();
    p.clicks_button("Draw a flexible part");
    pulls(&mut p, mm(20.0, -2.0), mm(40.0, 22.0));
    p.clicks_button("pen Bend");
    clicks(&mut p, mm(30.0, 10.0));
    p.presses(Key::Escape);
    assert!(!p.app.in_space());
    p.clicks_button("See it folded");
    p.wait(3.0);
    assert!(p.app.in_space() && p.app.depth.bends());
    assert_eq!(p.app.depth.folded(), 1.0);
    // The page stays, and the slider in it folds the board.
    p.app.fold_to(0.5);
    p.wait(1.0);
    assert!((p.app.depth.folded() - 0.5).abs() < 1e-6);
    p.app.run(Command::Space);
    p.wait(3.0);
    assert!(!p.app.in_space());
}

#[test]
fn a_bend_that_is_selected_leads_to_its_page() {
    let mut p = person();
    p.clicks_button("Draw a flexible part");
    pulls(&mut p, mm(20.0, -2.0), mm(40.0, 22.0));
    p.clicks_button("pen Bend");
    clicks(&mut p, mm(30.0, 10.0));
    assert_eq!(p.has(), ["Bend of the board  Bend 1"]);
    // On its page there is no need for the button.
    assert!(p.app.place_of_button("change how it bends").is_none());
    p.app.run(Command::Flex);
    p.wait(0.3);
    p.clicks_button("change how it bends");
    p.clicks_button("Angle more");
    assert!(flex(&p).bends[0].way.angle.abs() > 90.0);
}

#[test]
fn solid_copper_can_be_hatched() {
    let ground = "(zone (net 1) (net_name \"A\") (layers \"In1.Cu\" \"In2.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2) \
                  (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts (xy 0 0) (xy 60 0) (xy 60 20) (xy 0 20)))) )";
    let text = format!("{}{ground}", BOARD.trim_end().strip_suffix(')').unwrap());
    let mut p = Person::at(Document::new("board.kicad_pcb".into(), Board::parse(text).unwrap()));
    p.app.run(Command::Flex);
    p.wait(1.0);
    p.clicks_button("Draw a flexible part");
    pulls(&mut p, mm(20.0, -2.0), mm(40.0, 22.0));
    p.clicks_button("pen Bend");
    clicks(&mut p, mm(30.0, 10.0));
    let lines = |p: &Person| p.doc().board.zones.iter().filter(|z| ecad_flex::is_hatched(&z.name)).count();
    p.clicks_button("hatched copper");
    assert!(flex(&p).bends[0].way.is_hatched);
    assert_eq!(lines(&p), 1);
    p.clicks_button("hatched copper");
    assert_eq!(lines(&p), 0);
    // A bend that moves is told to need it, with a button.
    p.clicks_button("moves");
    let i = ecad_flex::check(&p.doc().board).iter().position(|f| f.kind == ecad_flex::Kind::Solid).unwrap();
    p.clicks_button(&format!("repair {i}"));
    assert_eq!(lines(&p), 1);
    p.clicks_button("flexible Flex 1");
    p.clicks_button("hatched copper");
    assert!(flex(&p).areas[0].is_hatched);
    assert_eq!(lines(&p), 1);
}

#[test]
fn tracks_over_a_bend_are_laid_well() {
    let track = |net: u32, y: f64| {
        let line = |a: [f64; 2], b: [f64; 2]| format!("(segment (start {} {}) (end {} {}) (width 0.2) (layer \"In1.Cu\") (net {net}))", a[0], a[1], b[0], b[1]);
        line([10.0, y], [28.0, y]) + &line([28.0, y], [32.0, y + 4.0]) + &line([32.0, y + 4.0], [50.0, y + 4.0])
    };
    let text = format!("{}{}{})", BOARD.trim_end().strip_suffix(')').unwrap(), track(0, 6.0), track(1, 8.0));
    let mut p = Person::at(Document::new("board.kicad_pcb".into(), Board::parse(text).unwrap()));
    p.app.run(Command::Flex);
    p.wait(1.0);
    p.clicks_button("Draw a flexible part");
    pulls(&mut p, mm(20.0, -2.0), mm(40.0, 22.0));
    p.clicks_button("pen Bend");
    clicks(&mut p, mm(30.0, 10.0));
    let is_slanted = |p: &Person| ecad_flex::check(&p.doc().board).iter().any(|f| f.kind == ecad_flex::Kind::Slant);
    assert!(is_slanted(&p));
    // The warning has a button, and so has the bend itself.
    p.clicks_button("repair 0");
    assert!(!is_slanted(&p));
    p.app.run(Command::Undo);
    assert!(is_slanted(&p));
    p.clicks_button("flexible Bend 1");
    p.clicks_button("lay tracks well");
    assert!(!is_slanted(&p));
    assert!(p.doc().board.tracks.iter().any(|t| t.mid.is_some()), "corners are round");
}
