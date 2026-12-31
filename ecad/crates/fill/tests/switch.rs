//! Switching teardrops on and off on a small board, and filling only some zones.

use ecad_board::{Board, Zone};
use ecad_fill::{refill, refill_only};
use ecad_rules::{Settings, TeardropStyle};
use ecad_sexpr::NodeId;
use ecad_teardrop::switch::{Kinds, Refused, Shape, Switch, counts, switch};
use std::collections::HashSet;

const LABEL: &str = "Teardrops";
const VIA: &str = r#"(via (at 10 10) (size 1) (drill 0.4) (layers "F.Cu" "B.Cu") (net "A"))"#;
const TRACK: &str = r#"(segment (start 10 10) (end 15 10) (width 0.25) (layer "F.Cu") (net "A"))"#;
const WIDE: &str = r#"(segment (start 15 10) (end 18 10) (width 0.8) (layer "F.Cu") (net "A"))"#;
const PART: &str = r#"(footprint "x" (layer "F.Cu") (at 10 5) (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
    (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "B")))
    (segment (start 10 5) (end 15 5) (width 0.2) (layer "F.Cu") (net "B"))"#;

fn board_of(version: u32, general: &str, items: &[&str]) -> Board {
    let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))"#;
    let edge = r#"(gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))"#;
    let text = format!("(kicad_pcb (version {version}) {general} {layers} {edge} {})", items.concat());
    Board::parse(text).unwrap()
}

fn board() -> Board {
    board_of(20260710, "", &[VIA, TRACK, WIDE, PART])
}

fn fill(b: &mut Board) {
    let new = refill(b.clone());
    b.edit_along("Fill", |e| new.store(e)).unwrap();
}

fn teardrops(b: &Board) -> usize {
    b.zones.iter().filter(|z| z.teardrop.is_some()).count()
}

#[test]
fn a_whole_board_is_switched_on_and_off() {
    let mut b = board();
    let before = b.doc.write(Default::default());
    let done = switch(&mut b, &Switch::board(true), LABEL).unwrap();
    assert_eq!((done.pads, done.vias), (1, 1));
    fill(&mut b);
    // At the via, at the pad, and where the track gets wider.
    assert_eq!(teardrops(&b), 3);
    assert!(Settings::of(&b).teardrops.track_ends.enabled);
    // All of it is one change.
    assert_eq!(b.labels(), [LABEL]);
    b.undo().unwrap();
    assert_eq!((b.doc.write(Default::default()), teardrops(&b)), (before, 0));
    assert!(!Settings::of(&b).teardrops.track_ends.enabled);
    b.redo().unwrap();
    assert_eq!(teardrops(&b), 3);

    switch(&mut b, &Switch::board(false), LABEL).unwrap();
    fill(&mut b);
    assert_eq!(teardrops(&b), 0);
    assert_eq!(counts(&b).pads, [0, 1]);
}

#[test]
fn only_what_is_chosen_changes() {
    let mut b = board();
    let part = b.footprints[0].node;
    let only = |on, node: NodeId| Switch { only: Some(HashSet::from([node])), ..Switch::board(on) };
    let done = switch(&mut b, &only(true, part), LABEL).unwrap();
    assert_eq!((done.pads, done.vias), (1, 0));
    fill(&mut b);
    assert_eq!(teardrops(&b), 1);

    // On for all, and then off for one. It stays off with each new fill.
    switch(&mut b, &Switch::board(true), LABEL).unwrap();
    fill(&mut b);
    assert_eq!(teardrops(&b), 3);
    let via = b.vias[0].node;
    switch(&mut b, &only(false, via), LABEL).unwrap();
    fill(&mut b);
    fill(&mut b);
    assert_eq!(teardrops(&b), 2);
}

#[test]
fn new_things_get_them_too() {
    let mut b = board();
    let only_vias = Kinds { pads: false, vias: true, track_ends: false };
    switch(&mut b, &Switch { kinds: only_vias, ..Switch::board(true) }, LABEL).unwrap();
    fill(&mut b);
    assert_eq!(teardrops(&b), 1);
    let track = TRACK.replace("10 10", "10 15").replace("15 10", "15 15");
    b.edit("New via", |e| {
        e.add(&VIA.replace("10 10", "10 15"))?;
        e.add(&track)?;
        e.add(&PART.split("(segment").next().unwrap().replace("at 10 5", "at 15 15").replace("\"B\"", "\"A\""))
    }).unwrap();
    fill(&mut b);
    // The new part has a pad at the end of the track, but only vias were asked for.
    assert_eq!((teardrops(&b), counts(&b).vias, counts(&b).pads), (2, [2, 2], [0, 2]));
    assert!(refill(b.clone()).is_empty());
}

#[test]
fn shapes_change_and_stay() {
    let mut b = board();
    let with = |shape| Switch { shape, ..Switch::board(true) };
    switch(&mut b, &with(Shape { curved: Some(true), length: Some(0.8), ..Shape::default() }), LABEL).unwrap();
    switch(&mut b, &with(Shape { width: Some(0.7), ..Shape::default() }), LABEL).unwrap();
    let style = TeardropStyle::of(&b.doc, b.vias[0].node).unwrap();
    assert_eq!((style.curved, style.length_ratio, style.width_ratio), (true, 0.8, 0.7));
    assert_eq!(Settings::of(&b).teardrops.round, style);
    let before = b.labels().len();
    switch(&mut b, &with(Shape::default()), LABEL).unwrap();
    assert_eq!(b.labels().len(), before);
}

#[test]
fn old_boards_say_what_is_missing() {
    let mut b = board_of(20221018, "", &[VIA, TRACK]);
    assert!(matches!(switch(&mut b, &Switch::board(true), LABEL), Err(Refused::Old)));

    // Drawn ones make place for new ones, but only all at once.
    let drawn = r#"(zone (net "A") (layer "F.Cu") (attr (teardrop (type padvia))) (min_thickness 0.1)
        (fill yes) (polygon (pts (xy 10 10) (xy 11 10) (xy 11 11))))"#;
    let mut b = board_of(20240108, "(general (thickness 1.6) (legacy_teardrops yes))", &[VIA, TRACK, drawn]);
    let one = Switch { only: Some(HashSet::from([b.vias[0].node])), ..Switch::board(true) };
    assert!(matches!(switch(&mut b, &one, LABEL), Err(Refused::Drawn)));
    assert_eq!(switch(&mut b, &Switch::board(true), LABEL).unwrap().replaced, 1);
    fill(&mut b);
    assert_eq!(teardrops(&b), 1);
    let text = b.doc.write(Default::default());
    assert!(text.contains("(curve_points 0)") && !text.contains("legacy_teardrops"), "{text}");
}

fn zone(net: &str, priority: u32, (from, to): (f64, f64)) -> String {
    format!(
        r#"(zone (net "{net}") (layer "F.Cu") (priority {priority}) (connect_pads yes (clearance 0.5)) (min_thickness 0.25)
        (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5) (island_removal_mode 1))
        (polygon (pts (xy {from} {from}) (xy {to} {from}) (xy {to} {to}) (xy {from} {to}))))"#
    )
}

fn sizes(b: &Board) -> Vec<f64> {
    let area = |z: &Zone| z.fills.iter().map(|f| f.outline.signed_area().abs() / 1e12).sum();
    b.zones.iter().map(area).collect()
}

#[test]
fn one_area_is_filled_and_the_other_makes_room() {
    let mut b = board_of(20260710, "", &[&zone("A", 0, (1.0, 19.0)), &zone("B", 1, (5.0, 15.0))]);
    let [low, high] = [b.zones[0].node, b.zones[1].node];
    let only = |b: &mut Board, node| {
        let new = refill_only(b.clone(), &HashSet::from([node]));
        b.edit("Fill", |e| new.store(e)).unwrap();
        new.made_room
    };
    // Nothing else is there, so the lower one takes all.
    assert!(only(&mut b, low).is_empty());
    let all = sizes(&b);
    assert!(all[0] > 320.0 && all[1] == 0.0, "{all:?}");
    // The other one goes before it.
    assert_eq!(only(&mut b, high), [low]);
    let new = sizes(&b);
    assert!(new[0] < all[0] - 100.0 && new[1] > 99.0, "{new:?}");
    // Now nothing is left to do for either.
    assert!(only(&mut b, high).is_empty() && refill(b.clone()).is_empty());
}
