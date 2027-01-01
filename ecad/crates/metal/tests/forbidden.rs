//! Everything that a sheet of aluminium forbids is found, and a board that keeps to it is left alone.

use ecad_board::Board;
use ecad_metal::{Kind, Metal, check, make, unmake, warnings};

const RESISTOR: &str = r#"(footprint "R_0805" (layer "F.Cu") (at 10 10) (property "Reference" "R1" (at 0 -2) (layer "F.SilkS")) (property "Value" "1k" (at 0 2) (layer "F.Fab"))
    (pad "1" smd rect (at -1 0) (size 1 1.4) (layers "F.Cu" "F.Mask" "F.Paste") (net "A")) (pad "2" smd rect (at 1 0) (size 1 1.4) (layers "F.Cu" "F.Mask" "F.Paste") (net "B")))"#;

fn board(more: &str) -> Board {
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user) (25 "Edge.Cuts" user) (35 "F.Fab" user))
        (gr_rect (start 0 0) (end 30 20) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts")) {RESISTOR} {more})"#
    );
    make(&Board::parse(text).unwrap(), &Metal::default(), None).unwrap()
}

fn kinds(more: &str) -> Vec<Kind> {
    check(&board(more)).into_iter().map(|f| f.kind).collect()
}

#[test]
fn a_board_with_parts_on_the_front_only_is_fine() {
    let own = board(r#"(segment (start 3 5) (end 20 5) (width 0.3) (layer "F.Cu") (net "A"))"#);
    assert_eq!(check(&own), []);
    assert_eq!(Metal::of(&own).unwrap().thickness, 1.6);
    assert!(ecad_board::is_on_metal(&own.doc));
}

#[test]
fn plated_holes_are_found() {
    assert_eq!(kinds(r#"(via (at 5 5) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (net "A"))"#), [Kind::Plated, Kind::Bare]);
    let hole = |kind: &str| format!(
        r#"(footprint "MountingHole" (layer "F.Cu") (at 24 14) (property "Reference" "H1" (at 0 -4) (layer "F.SilkS")) (property "Value" "M3" (at 0 4) (layer "F.Fab"))
        (pad "" {kind} circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Mask")))"#
    );
    assert_eq!(kinds(&hole("np_thru_hole")), []);
    assert_eq!(kinds(&hole("thru_hole").replace("\"*.Mask\"", "\"*.Cu\" \"*.Mask\"")).first(), Some(&Kind::Plated));
}

#[test]
fn legs_are_found() {
    let part = r#"(footprint "PinHeader" (layer "F.Cu") (at 20 10) (property "Reference" "J1" (at 0 -4) (layer "F.SilkS")) (property "Value" "2" (at 0 4) (layer "F.Fab"))
        (pad "1" thru_hole circle (at 0 0) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask") (net "A")) (pad "2" thru_hole circle (at 0 2.54) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask") (net "B")))"#;
    let all = check(&board(part));
    let legs: Vec<_> = all.iter().filter(|f| f.kind == Kind::Legs).collect();
    assert!(legs.len() == 1 && legs[0].text.contains("J1"), "{all:?}");
}

#[test]
fn copper_and_parts_on_the_back_are_found() {
    assert_eq!(kinds(r#"(segment (start 3 5) (end 20 5) (width 0.3) (layer "B.Cu") (net "A"))"#).first(), Some(&Kind::Back));
    let part = RESISTOR.replace("F.", "B.").replace("R1", "R2").replace("(at 10 10)", "(at 20 10)");
    assert!(check(&board(&part)).iter().any(|f| f.kind == Kind::Back && f.text.contains("R2")));
}

#[test]
fn copper_at_bare_metal_and_small_holes_are_found() {
    let text = |more: &str| check(&board(more)).into_iter().filter(|f| f.kind == Kind::Bare).map(|f| f.text).collect::<Vec<_>>().join("; ");
    let edge = text(r#"(segment (start 0.4 5) (end 0.4 15) (width 0.3) (layer "F.Cu") (net "A"))"#);
    assert!(edge.contains("edge"), "{edge}");
    let hole = |size: f64, at: f64| format!(
        r#"(segment (start 20 5) (end 20 15) (width 0.3) (layer "F.Cu") (net "A")) (footprint "Hole" (layer "F.Cu") (at {at} 10) (property "Reference" "H1" (at 0 -4) (layer "F.SilkS")) (property "Value" "x" (at 0 4) (layer "F.Fab"))
        (pad "" np_thru_hole circle (at 0 0) (size {size} {size}) (drill {size}) (layers "*.Mask")))"#
    );
    assert!(text(&hole(3.0, 22.0)).contains("hole"), "{}", text(&hole(3.0, 22.0)));
    assert_eq!(text(&hole(3.0, 24.0)), "");
    // The head of a screw is larger than its hole, and presses on the mask.
    assert!(text(&hole(3.2, 23.5)).contains("screw"), "{}", text(&hole(3.2, 23.5)));
    assert_eq!(text(&hole(3.2, 23.8)), "");
    assert!(text(&hole(0.4, 25.0)).contains("smaller"), "{}", text(&hole(0.4, 25.0)));
}

#[test]
fn the_mains_get_a_warning_and_no_board_is_called_safe() {
    let own = board("");
    let mains = Board::parse(own.doc.write(Default::default()).replace("\"A\"", "\"/L_230VAC\"").replace("\"B\"", "\"/N_230VAC\"")).unwrap();
    let said = warnings(&mains).join(" ");
    assert!(said.contains("insulation") || said.contains(" V"), "{said}");
    assert!(!said.to_lowercase().contains("is safe"), "{said}");
}

#[test]
fn a_board_comes_back_from_aluminium_as_it_was() {
    let own = board("");
    let back = unmake(&own).unwrap();
    assert!(Metal::of(&back).is_none() && !ecad_board::is_on_metal(&back.doc));
    assert_eq!(back.zones.len(), 0);
    // Twice is the same as once.
    let again = make(&own, &Metal::default(), None).unwrap();
    assert_eq!(again.zones.len(), own.zones.len());
}
