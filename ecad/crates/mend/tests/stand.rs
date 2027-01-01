//! Small parts that would stand up in the oven, and what is done about them.

use ecad_board::Board;
use ecad_compute::Watch;
use ecad_mend::{Mender, Refusal};
use ecad_sexpr::Style;
use ecad_solder::{Fault, Kind, Look, Memory, Oven};

/// A capacitor on a board of 40 by 40 mm, one pad in a ground area and the other on a thin track. `solid` is how the
/// area holds the pad, and `more` what the file says about pad 1.
fn board(solid: &str, more: &str) -> Board {
    let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user)
        (25 "Edge.Cuts" user) (35 "F.Fab" user))"#;
    let edge = r#"(gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "edge"))"#;
    let pad = |n: usize, x: f64, net: &str, more: &str| {
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 0.56 0.62) (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}") {more} (uuid "p{n}"))"#)
    };
    let part = |name: &str, x: f64, pads: String| {
        format!(r#"(footprint "Capacitor_SMD:C_0402_1005Metric" (layer "F.Cu") (at {x} 20) (uuid "{name}") (attr smd)
            (property "Reference" "{name}" (at 0 -2) (layer "F.Fab")) {pads})"#)
    };
    let c1 = part("C1", 20.0, pad(1, -0.48, "A", more) + &pad(2, 0.48, "GND", ""));
    let other = |n: usize, x: f64, net: &str| {
        format!(r#"(footprint "x:J{n}" (layer "F.Cu") (at {x} 20) (uuid "J{n}") (property "Reference" "J{n}" (at 0 -2) (layer "F.Fab"))
            (pad "1" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.8) (layers "*.Cu" "*.Mask") (net "{net}") (uuid "j{n}")))"#)
    };
    let points = "(pts (xy 1 1) (xy 39 1) (xy 39 39) (xy 1 39))";
    let area = format!(r#"(zone (net "GND") (layer "F.Cu") (uuid "area") (hatch edge 0.5) (connect_pads {solid} (clearance 0.2)) (min_thickness 0.2)
        (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.4)) (polygon {points}))"#);
    let track = r#"(segment (start 3 20) (end 19.52 20) (width 0.2) (layer "F.Cu") (net "A") (uuid "track"))"#;
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) {layers} {edge} {c1} {} {} {track} {area})"#,
        other(1, 3.0, "A"),
        other(2, 37.0, "GND"),
    );
    let mut board = Board::parse(text).unwrap();
    let poured = ecad_fill::refill(board.clone());
    board.edit("Fill", |e| poured.store(e)).unwrap();
    board
}

fn faults(board: &Board) -> Vec<Fault> {
    Look::of(board, &Oven::default(), &Memory::default()).faults
}

#[test]
fn a_pad_in_solid_copper_gets_bridges() {
    let board = board("yes", "");
    let found = faults(&board);
    let [f] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((f.kind, f.pad), (Kind::Stands, 1));
    let mender = Mender::new(board.clone());
    let mend = mender.level(f, &Oven::default(), &Watch::default()).unwrap();
    assert!(mend.words.contains("pad 2 to the copper area by bridges"), "{}", mend.words.english());
    assert!(faults(&mend.board).is_empty());
    // What is wrong besides is what was wrong before.
    let count = |m: &Mender| m.findings().count();
    assert!(count(&Mender::new(mend.board.clone())) <= count(&mender));
    // It is one step.
    let mut after = mend.board;
    assert_eq!(after.undo().as_deref(), Some("Repair"));
    assert_eq!(after.doc.write(Style::Normal), board.doc.write(Style::Normal));
}

#[test]
fn a_part_that_holds_is_left_alone() {
    assert!(faults(&board("", "")).is_empty(), "{:?}", faults(&board("", "")));
}

#[test]
fn paste_is_made_equal() {
    let board = board("", "(solder_paste_margin -0.08)");
    let found = faults(&board);
    let [f] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(f.kind, Kind::Paste);
    let mend = Mender::new(board).level(f, &Oven::default(), &Watch::default()).unwrap();
    assert!(faults(&mend.board).is_empty());
}

#[test]
fn it_says_why_nothing_is_done() {
    // So hot and quick that no copper is thin enough.
    let oven = Oven { ramp: 10.0, ..Oven::default() };
    let board = board("yes", "");
    let found = Look::of(&board, &oven, &Memory::default()).faults;
    let (after, done, left) = Mender::new(board.clone()).level_all(&found, &oven, &Watch::default());
    assert!(done.is_empty(), "{done:?}");
    assert_eq!(left.len(), found.len());
    assert!(matches!(left[0].1, Refusal::Heat | Refusal::NoWay));
    assert_eq!(after.board().doc.write(Style::Normal), board.doc.write(Style::Normal));
    // Whoever has stopped it gets the board as it was.
    let watch = Watch::default();
    watch.stop();
    assert!(Mender::new(board.clone()).level(&found[0], &oven, &watch).is_err());
}
