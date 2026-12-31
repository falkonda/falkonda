//! `ecad conducted`: a converter on a cable, its filter in the schematic, and that filter on the board.

use std::process::Command;

fn part(lib: &str, name: &str, value: &str, x: f64, pads: &[(&str, &str, &str)]) -> String {
    let pads: String = pads.iter().map(|(n, net, does)| {
        let y = row(net);
        format!(r#"(pad "{n}" smd rect (at 0 {y}) (size 1 1) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{does}") (pintype "bidirectional"))"#)
    }).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

/// Each net lies on a line of its own.
fn row(net: &str) -> f64 {
    ["GND", "VIN_IN", "VIN", "/SW", "/BST", "+5V"].iter().position(|n| *n == net).unwrap() as f64 * 1.5 - 4.0
}

/// A supply of 5 V from 12 V at 50 mm, and its plug at 5 mm. A filter stands at `filter` millimetres.
fn board(filter: Option<f64>) -> String {
    let front = if filter.is_some() { "VIN_IN" } else { "VIN" };
    let mut parts = vec![
        part("Connector_PinHeader_2.54mm:PinHeader_1x02", "J1", "12V", 5.0, &[("1", front, "Pin_1"), ("2", "GND", "Pin_2")]),
        part("Capacitor_SMD:C_1206", "C1", "10uF 25V", 48.0, &[("1", "VIN", ""), ("2", "GND", "")]),
        part("Package_TO_SOT_SMD:TSOT-23-6", "U1", "AP63205WU", 50.0, &[
            ("1", "+5V", "FB"), ("2", "VIN", "EN"), ("3", "VIN", "IN"), ("4", "GND", "GND"), ("5", "/SW", "SW"), ("6", "/BST", "BST"),
        ]),
        part("Capacitor_SMD:C_0603", "C2", "100nF", 52.0, &[("1", "/BST", ""), ("2", "/SW", "")]),
        part("Inductor_SMD:L_7.3x7.3_H4.5", "L1", "4.7uH", 56.0, &[("1", "/SW", ""), ("2", "+5V", "")]),
        part("Capacitor_SMD:C_1206", "C3", "22uF 10V", 60.0, &[("1", "+5V", ""), ("2", "GND", "")]),
        part("Resistor_SMD:R_2512", "R1", "2.7", 64.0, &[("1", "+5V", ""), ("2", "GND", "")]),
    ];
    let mut ways = vec![("GND", 5.0, 64.0), ("/SW", 50.0, 56.0), ("/BST", 50.0, 52.0), ("+5V", 50.0, 64.0)];
    match filter {
        Some(x) => {
            parts.push(part("Capacitor_SMD:C_0805", "C4", "22uF 25V X7R", x, &[("1", "VIN_IN", ""), ("2", "GND", "")]));
            parts.push(part("Inductor_SMD:L_1008_2520Metric", "L2", "0.47uH", x + 2.0, &[("1", "VIN_IN", ""), ("2", "VIN", "")]));
            ways.extend([("VIN_IN", 5.0, x + 2.0), ("VIN", x + 2.0, 50.0)]);
        }
        None => ways.push(("VIN", 5.0, 50.0)),
    }
    let ways: String = ways.iter().map(|&(net, from, to)| {
        let y = 10.0 + row(net);
        format!(r#"(segment (start {from} {y}) (end {to} {y}) (width 0.8) (layer "F.Cu") (net "{net}"))"#)
    }).collect();
    format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 70 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        (zone (net "GND") (layer "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2) (fill yes (thermal_gap 0.2) (thermal_bridge_width 0.3))
        (polygon (pts (xy 1 1) (xy 69 1) (xy 69 19) (xy 1 19))) (filled_polygon (layer "B.Cu") (pts (xy 1 1) (xy 69 1) (xy 69 19) (xy 1 19))))
        {} {ways})"#,
        parts.concat()
    )
}

/// The plug and what it feeds, wired.
fn schematic() -> String {
    let font = "(effects (font (size 1.27 1.27)))";
    let lib = |name: &str, x: f64, turn: u32| {
        format!(
            r#"(symbol "T:{name}" (symbol "{name}_1_1"
            (pin passive line (at {x} 0 {turn}) (length 2.54) (name "VIN" {font}) (number "1" {font}))
            (pin passive line (at {x} -2.54 {turn}) (length 2.54) (name "GND" {font}) (number "2" {font}))))"#
        )
    };
    let put = |lib: &str, name: &str, x: f64| {
        format!(
            r#"(symbol (lib_id "T:{lib}") (at {x} 88.9 0) (unit 1) (in_bom yes) (on_board yes) (dnp no) (uuid "30000000-0000-0000-0000-0000000000{name}")
            (property "Reference" "{name}" (at {x} 83.82 0) {font}) (property "Value" "{lib}" (at {x} 99.06 0) {font})
            (instances (project "" (path "/10000000-0000-0000-0000-000000000000" (reference "{name}") (unit 1)))))"#
        )
    };
    let wire = |y: f64| format!(r#"(wire (pts (xy 101.6 {y}) (xy 152.4 {y})) (stroke (width 0) (type default)) (uuid "5{y}"))"#);
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "10000000-0000-0000-0000-000000000000") (paper "A4")
        (lib_symbols {} {}) {} {} {} {} (label "VIN" (at 111.76 88.9 0) {font} (uuid "61")) (label "GND" (at 111.76 91.44 0) {font} (uuid "62")))"#,
        lib("PLUG", 7.62, 180), lib("CHIP", -7.62, 0), put("PLUG", "J1", 93.98), put("CHIP", "U1", 160.02), wire(88.9), wire(91.44),
    )
}

#[test]
fn a_filter_is_offered_drawn_and_counted() {
    let at = std::env::temp_dir().join(format!("ecad-conducted-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    for (name, text) in [("a.kicad_pcb", board(None)), ("far.kicad_pcb", board(Some(10.0))), ("near.kicad_pcb", board(Some(44.0))), ("a.kicad_sch", schematic())] {
        std::fs::write(at.join(name), text).unwrap();
    }
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).current_dir(&at).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let (is_well, said) = ecad(&["conducted", "a.kicad_pcb", "--table", "noise.csv"]);
    assert!(is_well, "{said}");
    for words in ["J1 (VIN):", "dB over the limit", "The supply keeps still", "at least", "away from U1", "1. 22 µF ceramic, 0.47 µH", "never a pass"] {
        assert!(said.contains(words), "{words} is missing in {said}");
    }
    let table = std::fs::read_to_string(at.join("noise.csv")).unwrap();
    assert!(table.starts_with("MHz,") && table.lines().count() > 10);
    // Cars are stricter, and offices less so.
    let over = |limit: &str| {
        let said = ecad(&["conducted", "a.kicad_pcb", "--limit", limit]).1;
        let number = said.split(" dB over the limit").next().unwrap().rsplit(' ').next().unwrap().parse::<f64>();
        number.unwrap_or_else(|_| panic!("{said}"))
    };
    assert!(over("a") < over("b") && over("b") < over("25-5"));
    // Drawn into the schematic, where the plug gets a net of its own.
    let (is_well, said) = ecad(&["conducted", "a.kicad_pcb", "--draw"]);
    assert!(is_well && said.contains("Its supply pin is on the net VIN_IN now"), "{said}");
    let page = std::fs::read_to_string(at.join("a.kicad_sch")).unwrap();
    assert!(page.contains("VIN_IN") && page.contains("Device:L"));
    // On the board it does its work and keeps still, as was said, unless the converter is right beside it.
    let said = ecad(&["conducted", "far.kicad_pcb"]).1;
    assert!(said.contains("J1 (VIN_IN)") && said.contains("dB under the limit") && said.contains("No filter is needed") && !said.contains("may swing"), "{said}");
    let said = ecad(&["conducted", "near.kicad_pcb"]).1;
    assert!(said.contains("goes past") && !said.contains("Filters at the plug"), "{said}");
    // What it can't do is said.
    for (words, why) in [
        (&["conducted", "a.kicad_pcb", "--limit", "z"][..], "write b for homes"),
        (&["conducted", "a.kicad_pcb", "--at", "C1"][..], "C1 brings in no supply"),
        (&["conducted", "a.kicad_pcb", "--draw", "9", "--into", "a.kicad_sch"][..], "no filter 9"),
    ] {
        let (is_well, said) = ecad(words);
        assert!(!is_well && said.contains(why), "{said}");
    }
    std::fs::remove_dir_all(&at).unwrap();
}
