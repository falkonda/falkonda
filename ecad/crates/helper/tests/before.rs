//! Puts filters between a plug and what it feeds, on pages made here, and looks at what is connected afterwards.

use ecad_helper::before::{Piece, Spot, before};
use ecad_schematic::{Design, Nets, Page};
use std::collections::BTreeSet;
use std::path::Path;

const F: &str = "(effects (font (size 1.27 1.27)))";

/// A plug with VIN on pin 1 and ground on pin 2, a chip that lives from its pin 1 with ground on pin 2, and what else
/// is on the page. The pins of the plug end at (101.6, 88.9) and (101.6, 91.44) to the right of it, those of the chip at
/// (152.4, 88.9) and (152.4, 91.44) to its left.
fn page(more: &str) -> Design {
    let lib = |name: &str, x: f64, turn: u32, kind: &str| {
        format!(
            "(symbol \"T:{name}\" (symbol \"{name}_1_1\" (rectangle (start {} 2.54) (end {} -5.08) (stroke (width 0.254) (type default)) (fill (type background)))
              (pin {kind} line (at {x} 0 {turn}) (length 2.54) (name \"VIN\" {F}) (number \"1\" {F}))
              (pin {kind} line (at {x} -2.54 {turn}) (length 2.54) (name \"GND\" {F}) (number \"2\" {F}))))",
            0.0, x - x.signum() * 2.54
        )
    };
    let put = |lib: &str, name: &str, x: f64, id: u32| {
        format!(
            "(symbol (lib_id \"T:{lib}\") (at {x} 88.9 0) (unit 1) (in_bom yes) (on_board yes) (dnp no) (uuid \"30000000-0000-0000-0000-00000000000{id}\")
              (property \"Reference\" \"{name}\" (at {x} 83.82 0) {F}) (property \"Value\" \"{lib}\" (at {x} 99.06 0) {F})
              (instances (project \"\" (path \"/10000000-0000-0000-0000-000000000000\" (reference \"{name}\") (unit 1)))))"
        )
    };
    let text = format!(
        "(kicad_sch (version 20250114) (generator \"eeschema\") (uuid \"10000000-0000-0000-0000-000000000000\") (paper \"A4\") (lib_symbols {} {}) {} {} {more})",
        lib("PLUG", 7.62, 180, "passive"),
        lib("CHIP", -7.62, 0, "power_in"),
        put("PLUG", "J1", 93.98, 1),
        put("CHIP", "U1", 160.02, 2),
    );
    Design::new(Path::new("t.kicad_sch"), Page::parse(text).unwrap())
}

fn wire(x1: f64, y1: f64, x2: f64, y2: f64) -> String {
    format!("(wire (pts (xy {x1} {y1}) (xy {x2} {y2})) (stroke (width 0) (type default)) (uuid \"5{x1:.0}{y1:.0}{x2:.0}{y2:.0}\"))")
}

fn label(name: &str, x: f64, y: f64) -> String {
    format!("(label \"{name}\" (at {x} {y} 0) (effects (font (size 1.27 1.27)) (justify left bottom)) (uuid \"6{x:.0}{y:.0}\"))")
}

fn piece(spot: Spot, symbol: &str) -> Piece {
    Piece { spot, symbol: symbol.to_owned(), value: "10uF 25V X7R".to_owned(), footprint: String::new() }
}

fn whole() -> Vec<Piece> {
    vec![
        piece(Spot::First, "Device:C"),
        piece(Spot::First, "Device:C"),
        piece(Spot::Coil, "Device:L"),
        piece(Spot::Behind, "Device:C"),
        piece(Spot::Resistor, "Device:R"),
    ]
}

fn put(design: &mut Design, pieces: &[Piece]) -> ecad_helper::before::Put {
    before(design, "J1", &["1".to_owned()], &["2".to_owned()], pieces).unwrap()
}

/// What is on the net of a pin.
fn on(design: &Design, pin: &str) -> BTreeSet<String> {
    let name = |n: &ecad_schematic::Node| format!("{}.{}", n.reference, n.pin);
    let nets = Nets::new(design);
    let net = nets.all.iter().find(|n| n.nodes.iter().any(|n| name(n) == pin)).unwrap();
    net.nodes.iter().map(name).filter(|n| !n.starts_with('#')).collect()
}

fn set(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|s| (*s).to_owned()).collect()
}

fn text(design: &Design) -> String {
    design.pages[0].1.doc.write(Default::default()).to_string()
}

/// Straight wires from the plug to the chip, and no name anywhere.
#[test]
fn a_filter_goes_between_a_plug_and_its_chip() {
    let mut d = page(&(wire(101.6, 88.9, 152.4, 88.9) + &wire(101.6, 91.44, 152.4, 91.44)));
    let was = text(&d);
    assert_eq!(on(&d, "J1.1"), set(&["J1.1", "U1.1"]));
    let done = put(&mut d, &whole());
    assert_eq!((done.left, done.parts.len(), done.name.as_str()), (None, 5, "VIN_IN"));
    assert_eq!(on(&d, "J1.1"), set(&["J1.1", "C1.1", "C2.1", "L1.1"]));
    assert_eq!(on(&d, "U1.1"), set(&["U1.1", "L1.2", "C3.1"]));
    assert_eq!(on(&d, "C3.2"), set(&["C3.2", "R1.1"]));
    // Nothing of the old wire hangs in the air.
    assert!(!text(&d).contains("(xy 101.6 88.9)"), "{}", text(&d));
    assert_eq!(d.undo().unwrap().1, "Add an EMI filter");
    assert_eq!(text(&d), was);
}

/// The supply goes by a name, which the plug gets by a wire around a corner, and a capacitor hangs on the way.
#[test]
fn what_hangs_on_the_supply_stays_there() {
    let more = wire(101.6, 88.9, 111.76, 88.9) + &wire(111.76, 88.9, 111.76, 81.28) + &label("+9V", 111.76, 81.28)
        + &label("+9V", 152.4, 88.9) + &label("GND", 101.6, 91.44) + &label("GND", 152.4, 91.44);
    let mut d = page(&more);
    let done = put(&mut d, &whole());
    assert_eq!((done.left, done.name.as_str()), (None, "+9V_IN"));
    assert_eq!(on(&d, "J1.1"), set(&["J1.1", "C1.1", "C2.1", "L1.1"]));
    assert_eq!(on(&d, "U1.1"), set(&["U1.1", "L1.2", "C3.1"]));
    // Ground is one, by its name.
    assert_eq!(on(&d, "J1.2"), set(&["J1.2", "U1.2", "C1.2", "C2.2", "R1.2"]));
    // The name at the end of the old wire led to nothing else, so it went as well.
    assert_eq!(text(&d).matches("\"+9V\"").count(), 2, "{}", text(&d));
}

/// A choke parts ground too.
#[test]
fn a_choke_goes_into_both_wires() {
    let mut d = page(&(label("VIN", 101.6, 88.9) + &label("VIN", 152.4, 88.9) + &label("GND", 101.6, 91.44) + &label("GND", 152.4, 91.44)));
    let choke = [piece(Spot::Choke, "Device:Filter_EMI_LL"), piece(Spot::First, "Device:C")];
    let done = put(&mut d, &choke);
    assert_eq!((done.left, done.parts.len()), (None, 2));
    let coil = done.parts.iter().find(|p| !p.starts_with('C')).unwrap();
    let pin = |n: u32| format!("{coil}.{n}");
    assert_eq!(on(&d, "J1.1"), set(&["J1.1", &pin(1)]));
    assert_eq!(on(&d, "J1.2"), set(&["J1.2", &pin(3)]));
    assert_eq!(on(&d, "U1.1"), set(&["U1.1", &pin(2), "C1.1"]));
    assert_eq!(on(&d, "U1.2"), set(&["U1.2", &pin(4), "C1.2"]));
}

/// Where it can't be done, nothing changes, and it says why.
#[test]
fn nothing_is_drawn_that_would_be_wrong() {
    // Not connected at all, and not there.
    let mut d = page("");
    let was = text(&d);
    assert!(put(&mut d, &whole()).left.is_some());
    assert!(before(&mut d, "J7", &["1".to_owned()], &["2".to_owned()], &whole()).unwrap().left.unwrap().contains("J7"));
    assert_eq!(text(&d), was);
    // Supply and ground are one here, so this isn't what the board says.
    let mut d = page(&(wire(101.6, 88.9, 101.6, 91.44) + &label("GND", 101.6, 91.44)));
    assert!(put(&mut d, &whole()).left.unwrap().contains("another way"));
}
