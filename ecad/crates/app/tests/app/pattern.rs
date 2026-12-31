//! Equal parts that are spread evenly: by a click, by numbers and by the hand.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use ecad_board::Board;

/// Six lights in two strings, in a heap on a round board, a track between two of them, and a capacitor in the middle.
pub fn person() -> Person {
    let light = |i: usize| {
        let net = |n: usize| if n == 0 { "+12V".to_owned() } else { format!("S{}_{n}", i / 3) };
        format!(
            r#"(footprint "LED_2835" (layer "F.Cu") (uuid "d{i}") (at {} 20) (property "Reference" "D{}" (at 0 -2) (layer "F.SilkS")) (property "Value" "white" (at 0 2) (layer "F.Fab"))
            (pad "1" smd rect (at -1.2 0) (size 1 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "K") (uuid "a{i}")) (pad "2" smd rect (at 1.2 0) (size 1 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "A") (uuid "b{i}")))"#,
            4.0 + 5.0 * i as f64, i + 1, net(i % 3 + 1), net(i % 3)
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user) (25 "Edge.Cuts" user) (31 "F.CrtYd" user) (35 "F.Fab" user))
        (gr_circle (center 20 20) (end 45 20) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "edge"))
        (footprint "C_0805" (layer "F.Cu") (uuid "c1") (at 20 30) (property "Reference" "C1" (at 0 -2) (layer "F.SilkS")) (property "Value" "1u" (at 0 2) (layer "F.Fab"))
          (fp_rect (start -1.7 -1) (end 1.7 1) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd") (uuid "cy"))
          (pad "1" smd rect (at -1 0) (size 1 1.4) (layers "F.Cu" "F.Mask") (net "+12V") (uuid "c1a")) (pad "2" smd rect (at 1 0) (size 1 1.4) (layers "F.Cu" "F.Mask") (net "GND") (uuid "c1b")))
        (segment (start 7.8 20) (end 5.2 20) (width 0.3) (layer "F.Cu") (net "S0_1") (uuid "t1")) {})"#,
        (0..6).map(light).collect::<String>()
    );
    Person::at(Document::new("lamp.kicad_pcb".into(), Board::parse(text).unwrap()))
}

/// How far each light is from the middle of the board, and the angle of the first, in millimetres and degrees.
fn ring(p: &Person) -> (Vec<f64>, f64) {
    let lights = p.doc().board.footprints.iter().filter(|f| f.reference().starts_with('D'));
    let at: Vec<[f64; 2]> = lights.map(|f| [f64::from(f.transform.translate.x) / 1e6 - 20.0, f64::from(f.transform.translate.y) / 1e6 - 20.0]).collect();
    (at.iter().map(|v| v[0].hypot(v[1])).collect(), (-at[0][1]).atan2(at[0][0]).to_degrees())
}

fn all_at(p: &Person, radius: f64) {
    let (all, _) = ring(p);
    assert!(all.iter().all(|r| (r - radius).abs() < 0.01), "{all:?}");
}

#[test]
fn a_lamp_is_found_and_put_into_a_ring() {
    let mut p = person();
    p.app.run(Command::Pattern);
    p.waits_for_the_router();
    // It is a lamp, so nobody has to say which parts.
    assert_eq!(p.app.pattern_shown().map(|s| s.moves.len()), Some(6));
    let before = ring(&p).0;
    p.clicks_button("pattern 0 Rings");
    p.waits_for_the_router();
    // A number typed.
    p.clicks_button("Across more");
    p.waits_for_the_router();
    for _ in 0..80 {
        if p.app.pattern_wish().unwrap().ends_with("across 30") {
            break;
        }
        p.clicks_button("Across less");
        p.waits_for_the_router();
    }
    assert!(p.app.pattern_wish().unwrap().ends_with("across 30"), "{:?}", p.app.pattern_wish());
    assert_eq!(ring(&p).0, before, "it is only shown yet");
    p.presses(Key::Enter);
    p.waits_for_the_router();
    all_at(&p, 15.0);
    assert!(p.doc().board.tracks.is_empty(), "the track between two of them no longer fits");
    assert!(p.doc().board.footprints.iter().filter(|f| f.reference().starts_with('D')).all(|f| f.field("Pattern").is_some_and(|w| w.contains("across 30"))));
    // One step brings all of it back.
    p.command('z');
    assert_eq!(ring(&p).0, before);
    assert_eq!(p.doc().board.tracks.len(), 1);
}

#[test]
fn the_ring_follows_the_hand() {
    let mut p = person();
    p.app.run(Command::Pattern);
    p.waits_for_the_router();
    p.clicks_button("pattern 0 Rings");
    p.waits_for_the_router();
    let at = |p: &Person| {
        let v = p.app.pattern_shown().unwrap().spreads[0].spots[0].at;
        [v.x, v.y]
    };
    let from = at(&p);
    let (dx, dy) = (from[0] - 20.0, from[1] - 20.0);
    let to = |by: f64| [20.0 + dx * by, 20.0 + dy * by];
    let radius = dx.hypot(dy);
    let goal = 12.0 / radius;
    p.drags(from, to(goal));
    p.waits_for_the_router();
    let new = at(&p);
    assert!((new[0] - to(goal)[0]).hypot(new[1] - to(goal)[1]) < 0.6, "{new:?} is not under the hand at {:?}", to(goal));
    p.presses(Key::Enter);
    p.waits_for_the_router();
    let (all, _) = ring(&p);
    assert!(all.iter().all(|r| (r - 12.0).abs() < 0.6 && (r - all[0]).abs() < 0.01), "{all:?}");
}

#[test]
fn what_is_in_the_way_gets_another_place_in_the_same_step() {
    let mut p = person();
    p.app.run(Command::Pattern);
    p.waits_for_the_router();
    p.clicks_button("pattern 0 Rings");
    p.waits_for_the_router();
    // One light goes right onto the capacitor, 10 mm below the middle.
    p.clicks_button("First at more");
    for _ in 0..200 {
        p.waits_for_the_router();
        let s = p.app.pattern_shown().unwrap();
        if s.spreads[0].spots[0].at.y - 20.0 < 10.5 && (s.spreads[0].spots[0].at - ecad_geom::Vec2::new(20.0, 20.0)).length() < 10.6 {
            break;
        }
        p.clicks_button("Across less");
    }
    p.waits_for_the_router();
    for _ in 0..24 {
        if !p.app.pattern_shown().unwrap().in_way.is_empty() {
            break;
        }
        p.clicks_button("First at more");
        p.waits_for_the_router();
    }
    assert_eq!(p.app.pattern_shown().unwrap().in_way.len(), 1);
    let place = |p: &Person| p.doc().board.footprints.iter().find(|f| f.reference() == "C1").unwrap().transform.translate;
    let was = place(&p);
    p.presses(Key::Enter);
    p.waits_for_the_router();
    assert_ne!(place(&p), was);
    p.command('z');
    assert_eq!(place(&p), was);
}

#[test]
fn a_click_says_which_parts_and_escape_leaves_all_as_it_was() {
    let mut p = person();
    let before = p.doc().board.doc.write(Default::default());
    // The only capacitor makes no pattern, and it is said.
    p.clicks(19.0, 30.0);
    p.app.run(Command::Pattern);
    p.wait(0.1);
    assert!(p.app.pattern_shown().is_none());
    p.clicks(5.2, 20.0);
    p.waits_for_the_router();
    assert_eq!(p.app.pattern_shown().map(|s| s.moves.len()), Some(6));
    p.clicks_button("pattern 0 Grid");
    p.waits_for_the_router();
    p.clicks_button("Columns less");
    p.waits_for_the_router();
    p.presses(Key::Escape);
    assert!(p.app.pattern_shown().is_none());
    assert_eq!(p.doc().board.doc.write(Default::default()), before);
}

#[test]
fn what_made_way_loses_its_own_tracks_too() {
    let mut p = person();
    // The capacitor hangs on the same supply as the lights, so that its track goes with theirs already.
    let text = p.doc().board.doc.write(Default::default());
    let end = text.trim_end().len() - 1;
    let track = r#"(segment (start 19 30) (end 19 34) (width 0.3) (layer "F.Cu") (net "+12V") (uuid "t2")) (segment (start 21 30) (end 21 34) (width 0.3) (layer "F.Cu") (net "GND") (uuid "t3")))"#;
    p = Person::at(Document::new("lamp.kicad_pcb".into(), Board::parse(format!("{} {track}", &text[..end])).unwrap()));
    p.app.run(Command::Pattern);
    p.waits_for_the_router();
    p.clicks_button("pattern 0 Rings");
    for _ in 0..200 {
        p.waits_for_the_router();
        if !p.app.pattern_shown().unwrap().in_way.is_empty() {
            break;
        }
        let radius = (p.app.pattern_shown().unwrap().spreads[0].spots[0].at - ecad_geom::Vec2::new(20.0, 20.0)).length();
        p.clicks_button(if radius > 10.5 { "Across less" } else { "First at more" });
    }
    p.presses(Key::Enter);
    p.waits_for_the_router();
    assert!(p.doc().board.tracks.is_empty(), "{:?}", p.doc().board.tracks);
    assert!(p.doc().board.footprints.iter().any(|f| f.field("Pattern").is_some()));
}

#[test]
fn new_lights_from_the_schematic_join_the_ring() {
    let mut p = person();
    p.app.run(Command::Pattern);
    p.waits_for_the_router();
    p.clicks_button("pattern 0 Rings");
    p.waits_for_the_router();
    p.presses(Key::Enter);
    p.waits_for_the_router();
    let six = ring(&p).0;
    // Two more come over, as F8 leaves them: beside the others and selected.
    let mut board = Board::parse(p.doc().board.doc.write(Default::default())).unwrap();
    let count = board.footprints.len() as u32;
    let light = |i: u32| {
        format!(
            r#"(footprint "LED_2835" (layer "F.Cu") (at {} 60) (property "Reference" "D{i}" (at 0 -2) (layer "F.SilkS")) (property "Value" "white" (at 0 2) (layer "F.Fab"))
            (pad "1" smd rect (at -1.2 0) (size 1 2) (layers "F.Cu" "F.Mask")) (pad "2" smd rect (at 1.2 0) (size 1 2) (layers "F.Cu" "F.Mask")))"#,
            10 * i
        )
    };
    board.edit("Update", |e| e.add(&light(7)).and_then(|_| e.add(&light(8))).map(|_| ())).unwrap();
    let mut p = Person::at(Document::new("lamp.kicad_pcb".into(), board));
    p.app.select(vec![ecad_app::document::Target::Part(count), ecad_app::document::Target::Part(count + 1)]);
    assert_eq!(p.app.join_pattern(), Some((2, 8)));
    p.waits_for_the_router();
    p.presses(Key::Enter);
    p.waits_for_the_router();
    let (eight, _) = ring(&p);
    assert_eq!(eight.len(), 8);
    assert!(eight.iter().all(|r| (r - eight[0]).abs() < 0.01), "{six:?} {eight:?}");
}
