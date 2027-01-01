//! Tracks along a line that is drawn by hand.

use crate::person::Person;
use ecad_app::document::{Document, Target};
use ecad_app::input::{Button, Event, Key};
use ecad_board::{Board, Layer};
use ecad_scene::Source;
use std::fmt::Write;

/// Two chips with eight pads each and a wall between them that is open at the top. The first pad is
/// ground.
fn board() -> Board {
    let (mut left, mut right) = (String::new(), String::new());
    for n in 0..8 {
        let net = if n == 0 { "GND".to_owned() } else { format!("D{n}") };
        for (out, name) in [(&mut left, 'a'), (&mut right, 'b')] {
            let _ = write!(
                out,
                r#"(pad "{n}" smd rect (at 0 {}) (size 1.5 0.5) (layers "F.Cu") (net "{net}") (uuid "{name}{n}"))"#,
                f64::from(n) - 3.5
            );
        }
    }
    let part = |name: &str, x: i32, pads: &str| {
        format!(
            r#"(footprint "SO" (layer "F.Cu") (uuid "{name}") (at {x} 20) (property "Reference" "{name}" (at 0 -6) (layer "F.SilkS"))
            (fp_rect (start -2 -5) (end 2 5) (stroke (width 0.1)) (fill no) (layer "F.CrtYd") (uuid "c{name}")) {pads})"#
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260710) (generator "test")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (31 "F.CrtYd" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1)) (fill no) (layer "Edge.Cuts") (uuid "edge"))
        {} {})"#,
        part("U1", 10, &left),
        part("U2", 50, &right)
    );
    Board::parse(&text).unwrap()
}

fn person() -> Person {
    Person::at(Document::new("board.kicad_pcb".into(), board()))
}

fn part(p: &Person, name: &str) -> u32 {
    p.doc().board.footprints.iter().position(|f| f.reference() == name).unwrap() as u32
}

/// Holds the button and goes along these places.
fn draws(p: &mut Person, way: &[[f64; 2]]) {
    p.points(way[0][0], way[0][1]);
    p.does(Event::Press(Button::Left));
    for w in way.windows(2) {
        for i in 1..=10 {
            let part = f64::from(i) / 10.0;
            let wobble = if i % 2 == 0 { 0.2 } else { -0.2 };
            let at = |k: usize| w[0][k] + (w[1][k] - w[0][k]) * part;
            p.points(at(0), at(1) + if i < 10 { wobble } else { 0.0 });
        }
    }
    p.does(Event::Release(Button::Left));
    p.waits_for_the_router();
}

/// The nets that have tracks.
fn laid(p: &Person) -> Vec<String> {
    let board = &p.doc().board;
    let mut nets: Vec<String> =
        board.tracks.iter().map(|t| board.nets[t.net.0 as usize].clone()).collect();
    nets.sort();
    nets.dedup();
    nets
}

#[test]
fn a_line_from_chip_to_chip_lays_the_whole_bus() {
    let mut p = person();
    p.presses(Key::Letter('q'));
    assert!(p.app.stroke_note().contains("draw from one part to another"));
    draws(&mut p, &[[10.0, 20.0], [20.0, 8.0], [40.0, 8.0], [50.0, 20.0]]);
    // The ground is left out.
    assert_eq!(laid(&p), ["D1", "D2", "D3", "D4", "D5", "D6", "D7"]);
    let words = p.app.notice.as_ref().unwrap().text.clone();
    assert_eq!(words, "7 tracks laid along your line");
    // Up where the line was, not straight.
    let tops = p.doc().board.tracks.iter().map(|t| t.start.y.min(t.end.y)).min().unwrap();
    assert!(tops < 9_000_000, "{tops}");
    assert!(p.doc().board.vias.is_empty());
    // One step back takes all of them.
    p.command('z');
    assert!(p.doc().board.tracks.is_empty());
    // The tool is still there for the next one.
    assert!(p.app.stroke_note().contains("draw from one part to another"));
}

#[test]
fn clicks_do_the_same_as_a_held_button() {
    let mut p = person();
    p.presses(Key::Letter('q'));
    p.clicks(10.0, 20.0);
    p.clicks(20.0, 32.0);
    assert!(p.doc().board.tracks.is_empty());
    p.points(50.0, 20.0);
    p.waits_for_the_router();
    assert!(p.app.stroke_note().starts_with("7 tracks if you end it here"), "{:?}", p.app.stroke_note());
    p.clicks(40.0, 32.0);
    p.clicks(50.0, 20.0);
    p.waits_for_the_router();
    assert_eq!(laid(&p).len(), 7);
    let low = p.doc().board.tracks.iter().map(|t| t.start.y.max(t.end.y)).max().unwrap();
    assert!(low > 31_000_000, "{low}");
}

#[test]
fn v_leads_the_line_to_the_other_side() {
    let mut p = person();
    p.presses(Key::Letter('q'));
    p.clicks(10.0, 20.0);
    p.clicks(22.0, 20.0);
    p.presses(Key::Letter('v'));
    p.clicks(38.0, 20.0);
    p.presses(Key::Letter('v'));
    p.clicks(50.0, 20.0);
    p.waits_for_the_router();
    assert_eq!(laid(&p).len(), 7, "{:?}", p.app.notice.as_ref().map(|n| &n.text));
    assert_eq!(p.doc().board.vias.len(), 14);
    assert!(p.doc().board.tracks.iter().any(|t| t.layer == Layer::B_CU));
}

#[test]
fn from_a_pad_it_is_one_track_until_all_are_asked_for() {
    let mut p = person();
    p.presses(Key::Letter('q'));
    // Close to the third pad of the left chip, and with the whole board in view to its end.
    p.app.camera.zoom_now(4.0, p.app.camera.to_screen([1e7, 1.85e7]));
    p.clicks(10.0, 18.5);
    p.presses(Key::Home);
    p.wait(1.0);
    p.clicks(50.0, 20.0);
    p.waits_for_the_router();
    assert_eq!(laid(&p), ["D2"]);
    p.clicks_button("All between them");
    p.waits_for_the_router();
    assert_eq!(laid(&p).len(), 7);
    // It is still one step.
    p.command('z');
    assert!(p.doc().board.tracks.is_empty());
}

#[test]
fn pads_that_were_selected_are_what_the_line_is_for() {
    let mut p = person();
    let doc = p.doc();
    let u1 = part(&p, "U1");
    let is_one = |s: Source| matches!(s, Source::Pad { footprint, pad: 2 | 3 } if footprint == u1);
    let items = (0..).zip(&doc.scene.items).filter(|(_, i)| is_one(i.source));
    let pads: Vec<Target> = items.map(|(i, _)| Target::Item(i)).collect();
    assert_eq!(pads.len(), 2);
    p.app.select(pads);
    p.presses(Key::Letter('q'));
    draws(&mut p, &[[10.0, 20.0], [50.0, 20.0]]);
    assert_eq!(laid(&p), ["D2", "D3"]);
}

#[test]
fn a_line_to_nowhere_says_what_to_do_and_escape_forgets_it() {
    let mut p = person();
    p.presses(Key::Letter('q'));
    draws(&mut p, &[[10.0, 20.0], [30.0, 8.0]]);
    let words = p.app.notice.as_ref().unwrap().text.clone();
    assert!(words.starts_with("End the line on another part"), "{words}");
    assert!(p.doc().board.tracks.is_empty());
    p.clicks(10.0, 20.0);
    p.presses(Key::Escape);
    assert!(p.app.stroke_note().contains("draw from one part to another"));
    p.presses(Key::Escape);
    assert_eq!(p.app.stroke_note(), "");
}

#[test]
fn a_bus_with_round_corners() {
    let mut p = person();
    p.presses(Key::Letter('q'));
    p.clicks_button("Round");
    draws(&mut p, &[[10.0, 20.0], [20.0, 8.0], [40.0, 8.0], [50.0, 20.0]]);
    let arcs = |p: &Person| p.doc().board.tracks.iter().filter(|t| t.arc().is_some()).count();
    assert_eq!(laid(&p).len(), 7);
    assert!(arcs(&p) >= 14, "{}", arcs(&p));
    // The same line once more, as it is chosen now.
    p.clicks_button("Sharp, 45°");
    p.waits_for_the_router();
    assert_eq!((laid(&p).len(), arcs(&p)), (7, 0));
}

#[test]
fn a_thinner_width_is_offered_where_there_is_no_room() {
    // Between two walls is room for seven tracks of 0.2 mm, but not of 0.5 mm.
    let mut board = board();
    let wall = |a: f64, b: f64| {
        format!(r#"(segment (start 30 {a}) (end 30 {b}) (width 0.5) (layer "F.Cu") (net "W") (locked yes))"#)
    };
    let text = board.doc.write(Default::default());
    let text = format!("{}{}{})", text.trim_end().trim_end_matches(')'), wall(1.0, 17.9), wall(22.1, 39.0));
    board = Board::parse(&text).unwrap();
    let mut p = Person::at(Document::new("board.kicad_pcb".into(), board));
    p.presses(Key::Letter('q'));
    p.clicks_button("Leave it open");
    draws(&mut p, &[[10.0, 20.0], [30.0, 20.0], [50.0, 20.0]]);
    // The usual width fits, a wide one does not.
    while p.app.place_of_button("thinner").is_none() {
        assert_eq!(laid(&p).len(), 8);
        p.clicks_button("line more");
        p.waits_for_the_router();
        p.wait(0.05);
    }
    let words = p.app.notice.as_ref().unwrap().text.clone();
    assert!(laid(&p).len() < 8, "{words} {:?}", laid(&p));
    p.clicks_button("thinner");
    p.waits_for_the_router();
    assert_eq!(p.app.notice.as_ref().unwrap().text, "7 tracks laid along your line");
    p.wait(0.05);
    assert!(p.app.place_of_button("thinner").is_none());
}
