//! Small parts on boards that are easy to work out by hand.

use ecad_board::Board;
use ecad_solder::{Bed, Kind, Look, Memory, Oven, Size, Small};

/// A board of 40 by 40 mm and 1.6 mm, with one part in its middle and what is given besides.
fn board(part: &str, items: &str) -> Board {
    let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user)
        (25 "Edge.Cuts" user))"#;
    let edge = r#"(gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "edge"))"#;
    let text = format!(r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) {layers} {edge} {part} {items})"#);
    Board::parse(text).unwrap()
}

/// A capacitor whose pads, `wide` by `tall`, lie `apart` from each other.
fn capacitor(name: &str, apart: f64, [wide, tall]: [f64; 2]) -> String {
    let pad = |n: usize, x: f64, net: &str| {
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size {wide} {tall}) (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}") (uuid "p{n}"))"#)
    };
    let pads = pad(1, -apart / 2.0, "A") + &pad(2, apart / 2.0, "GND");
    format!(r#"(footprint "Capacitor_SMD:{name}" (layer "F.Cu") (at 20 20) (attr smd) (uuid "C1")
        (property "Reference" "C1" (at 0 -2) (layer "F.Cu") (hide yes)) {pads})"#)
}

fn c0402() -> String {
    capacitor("C_0402_1005Metric", 0.96, [0.56, 0.62])
}

/// Copper of a net on the front, over a rectangle.
fn area(net: &str, [x0, y0, x1, y1]: [f64; 4]) -> String {
    let points = format!("(pts (xy {x0} {y0}) (xy {x1} {y0}) (xy {x1} {y1}) (xy {x0} {y1}))");
    format!(r#"(zone (net "{net}") (layer "F.Cu") (uuid "z{net}{x0}") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.2)
        (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon {points}) (filled_polygon (layer "F.Cu") {points}))"#)
}

fn track(from: [f64; 2], to: [f64; 2], width: f64) -> String {
    format!(r#"(segment (start {} {}) (end {} {}) (width {width}) (layer "F.Cu") (net "A") (uuid "t{}"))"#, from[0], from[1], to[0], to[1], to[0])
}

fn leads(board: &Board) -> [f64; 2] {
    let small = Small::all(board)[0];
    let bed = Bed::new(board).unwrap();
    ecad_solder::ends(&bed, &small, &Oven::default()).lead
}

/// The same worked out by hand, for a 0402 capacitor on this board at 3 °C a second. Heat goes from the air into the
/// two ends of the part, through the paste into the pads, and from there through `ways` into the board, in degrees for
/// each watt. The body joins the ends.
fn by_hand(ways: [f64; 2], copper: f64) -> f64 {
    // How much hotter the air is: what a square millimetre of board holds, times the ramp, over what both sides take.
    let holds = (1.6 - 0.07) * 2.3e-3 + copper * 0.035 * 3.5e-3 / 1600.0;
    let hotter = 3.0 * holds / (2.0 * 50e-6);
    // An end has 1 mm² in the air. A body of 2.5 mm² is like a ball of 0.89 mm, which wind of 2 m/s gives 249 W/m²K.
    let takes = 1.0 * 249e-6;
    let watts = takes * hotter - 3.0 * 0.125 * 3.0e-3;
    let paste = 0.12 / (3e-3 * 0.5 * 0.25);
    let body = 0.75 / (4e-3 * 0.5 * 0.5);
    let on = ways.map(|w| 1.0 / (w + paste) + 1.0 / body + takes);
    let both = on[0] * on[1] - 1.0 / (body * body);
    let ends = [1, 0].map(|other: usize| watts * (on[other] + 1.0 / body) / both);
    let sides = [0, 1].map(|i| ends[i] * (1.0 + ways[i] / (ways[i] + paste)) / 2.0);
    sides[0] - sides[1]
}

/// The usual formulas for how heat leaves a pad, in degrees for each watt.
mod way {
    use std::f64::consts::PI;
    /// How well the board passes heat, along and through it taken together.
    const BOARD: f64 = 0.49e-3;
    /// A disc as large as the pad.
    pub const WIDE: f64 = 0.332;

    /// A disc on a thick block.
    pub fn bare() -> f64 {
        1.0 / (4.0 * BOARD * WIDE)
    }

    /// At the edge of a copper area that goes on to one side, from half a disc of this radius. From about 6.5 mm on it
    /// is as warm as the board.
    pub fn area(from: f64) -> f64 {
        ((2.0 * 6.5 / from).ln() - 0.577) / (PI * (0.39 * 0.035 + 0.8e-3 * 1.6))
    }

    /// A long track, like a cooling fin on the board, beside the pad itself.
    pub fn track(wide: f64) -> f64 {
        let to_board = PI * BOARD / (4.0 * 1.6 / wide).ln();
        let fin = 1.0 / (0.39 * 0.035 * wide * to_board).sqrt();
        1.0 / (1.0 / fin + 1.0 / bare())
    }

    /// A bridge over a gap.
    pub fn bridge(wide: f64, gap: f64) -> f64 {
        gap / (0.39 * 0.035 * wide)
    }
}

const RIGHT: [f64; 4] = [20.2, 1.0, 39.0, 39.0];

fn apart(items: &str) -> f64 {
    let [a, b] = leads(&board(&c0402(), items));
    a - b
}

#[test]
fn it_is_as_worked_out_by_hand() {
    let copper = 18.8 * 38.0;
    let solid = area("GND", RIGHT);
    let near = |name: &str, is: f64, hand: f64| {
        println!("{name}: {is:.1} °C, by hand {hand:.1}");
        assert!((is / hand - 1.0).abs() < 0.25, "{name}: {is} and by hand {hand}");
    };
    near("nothing and an area", apart(&solid), by_hand([way::bare(), way::area(way::WIDE)], copper));
    for wide in [0.15, 0.2, 0.3] {
        let items = solid.clone() + &track([19.52, 20.0], [3.0, 20.0], wide);
        near(&format!("a track of {wide} and an area"), apart(&items), by_hand([way::track(wide), way::area(way::WIDE)], copper));
    }
    // The area with a gap around the pad, and one bridge to the right.
    for wide in [0.1, 0.2, 0.4] {
        let far = area("GND", [21.06, 1.0, 39.0, 39.0]);
        let far = far + &track([20.48, 20.0], [21.2, 20.0], wide).replace("\"A\"", "\"GND\"");
        let bridge = way::bridge(wide, 0.3) + way::area(wide / 2.0);
        let alone = 1.0 / (1.0 / bridge + 1.0 / way::bare());
        near(&format!("nothing and a bridge of {wide}"), apart(&far), by_hand([way::bare(), alone], copper));
    }
}

#[test]
fn equal_pads_melt_together() {
    let both = track([19.52, 20.0], [3.0, 20.0], 0.2) + &track([20.48, 20.0], [37.0, 20.0], 0.2).replace("\"A\"", "\"GND\"");
    assert!(apart(&both).abs() < 0.5, "{}", apart(&both));
    assert!(apart("").abs() < 0.5);
}

#[test]
fn a_part_that_would_stand_up_is_told_with_numbers() {
    let items = area("GND", RIGHT) + &track([19.52, 20.0], [3.0, 20.0], 0.2);
    let b = board(&c0402(), &items);
    let memory = Memory::default();
    let look = Look::of(&b, &Oven::default(), &memory);
    let [f] = look.faults.as_slice() else { panic!("{:?}", look.faults) };
    assert_eq!((f.kind, f.pad), (Kind::Stands, 1));
    assert!(f.text.english().starts_with("Pad 2 (GND) warms up last: it lies solid in a copper area. Pad 1 (A) has only a track of 0.2 mm."), "{:?}", f.text);
    // The speed that it says does hold.
    let slow = Oven { ramp: f.fastest * 0.99, ..Oven::default() };
    assert!(Look::of(&b, &slow, &memory).faults.is_empty());
    // What is remembered is what would be worked out.
    assert_eq!(Look::of(&b, &Oven::default(), &memory), look);
}

/// FCT Assembly and BlueRing put 0805 parts on boards with 70 µm of copper, one pad in a ground area and the other
/// alone, and not one stood up where the pads had the right size ("What do you want on your tombstone?", SMTAI 2021).
#[test]
fn large_parts_stay_down_as_they_did_in_a_trial() {
    let part = capacitor("C_0805_2012Metric", 1.9, [1.0, 1.45]);
    let look = Look::of(&board(&part, &area("GND", RIGHT)), &Oven::default(), &Memory::default());
    assert_eq!((look.parts.len(), look.parts[0].small.size), (1, Size::I0805));
    assert!(look.faults.is_empty(), "{:?}", look.faults);
    assert!(look.all_well().is_some_and(|w| w.english().starts_with("The 1 small part should stay where it is")));
}

#[test]
fn sizes_come_from_the_name_or_else_from_the_pads() {
    let size = |name: &str, apart: f64| Small::all(&board(&capacitor(name, apart, [0.3, 0.5]), "")).first().map(|s| s.size);
    assert_eq!(size("R0603", 0.96), Some(Size::I0603));
    assert_eq!(size("C_0201_0603Metric", 0.64), Some(Size::I0201));
    assert_eq!(size("own", 0.96), Some(Size::I0402));
    assert_eq!(size("C_1206_3216Metric", 2.95), None);
    // One that is not put on the board can't stand up.
    let left_out = c0402().replace("(attr smd)", "(attr smd dnp)");
    assert!(Small::all(&board(&left_out, "")).is_empty());
}

#[test]
fn uneven_paste_is_told() {
    let far = |more: &str| {
        let part = c0402().replacen(r#"(net "A")"#, &format!(r#"(net "A") {more}"#), 1);
        Look::of(&board(&part, ""), &Oven::default(), &Memory::default()).faults
    };
    assert!(far("").is_empty());
    let faults = far("(solder_paste_margin -0.08)");
    let [f] = faults.as_slice() else { panic!("{faults:?}") };
    // 0.56 by 0.62 against 0.4 by 0.46.
    assert_eq!((f.kind, f.pad), (Kind::Paste, 1));
    assert!(f.text.english().contains("89 % more") && f.text.english().contains("0.35 instead of 0.18 mm²"), "{:?}", f.text);
}

#[test]
fn a_hole_in_one_pad_is_something_to_order() {
    let via = |more: &str| {
        let via = format!(r#"(via (at 20.48 20) (size 0.5) (drill 0.3) {more} (layers "F.Cu" "B.Cu") (net "GND") (uuid "v"))"#);
        let b = board(&c0402(), &via);
        let look = Look::of(&b, &Oven::default(), &Memory::default());
        assert!(look.faults.iter().all(|f| f.kind != Kind::Hole));
        look.order(&b)
    };
    assert!(via("").is_some_and(|w| w.english().starts_with("C1 has a via in only one of its pads.")));
    assert_eq!(via("(filling yes)"), None);
}
