use ecad_board::Board;
use ecad_fab::{Job, Stamp, jlcpcb};
use ecad_library::Libraries;

/// A board with these footprints: name, library name, side, angle and more fields.
fn board(parts: &[(&str, &str, bool, f64, &str)]) -> Board {
    let head = "(kicad_pcb (version 20241229) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal))";
    let all = parts.iter().enumerate().map(|(i, (name, id, back, angle, more))| {
        let doc = Libraries::for_project(".".as_ref()).footprint(id).unwrap_or_else(|_| panic!("{id}")).doc;
        let text = doc.write(ecad_sexpr::Style::Normal);
        let rest = text.split_once('\n').unwrap().1;
        // On the back everything is upside down, as KiCad writes it.
        let rest = if *back { flipped(rest) } else { rest.to_owned() };
        let rest = rest.replacen("\"REF**\"", &format!("\"{name}\""), 1);
        let side = if *back { "B.Cu" } else { "F.Cu" };
        let rest = rest.lines().filter(|l| *l != "\t(layer \"F.Cu\")").collect::<Vec<_>>().join("\n");
        let rest = rest.trim_end().strip_suffix(')').unwrap().to_owned();
        format!("(footprint \"{id}\" (layer \"{side}\") (uuid \"{i}\") (at {} 20 {angle})\n{rest} {more})", 10 * i + 10)
    });
    Board::parse(format!("{head} {})", all.collect::<Vec<_>>().join("\n"))).unwrap()
}

fn flipped(text: &str) -> String {
    let turn = |line: &str| {
        let Some(rest) = line.strip_prefix("\t\t(at ") else { return line.to_owned() };
        let mut all: Vec<String> = rest.trim_end_matches(')').split(' ').map(str::to_owned).collect();
        all[1] = format!("{}", -all[1].parse::<f64>().unwrap());
        format!("\t\t(at {})", all.join(" "))
    };
    text.lines().map(turn).collect::<Vec<_>>().join("\n")
}

fn angles(b: &Board) -> Vec<(String, String)> {
    let stamp = Stamp::at(0);
    let made = jlcpcb(&Job { board: b, name: "b", stamp: &stamp }, Default::default()).unwrap();
    let rows = made.places.text.lines().skip(1).map(|l| {
        let cells: Vec<&str> = l.split(',').collect();
        (cells[0].trim_matches('"').to_owned(), cells[4].to_owned())
    });
    rows.collect()
}

#[test]
fn turns_packages_as_jlcpcb_counts_them() {
    let b = board(&[
        ("U1", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", false, 0.0, ""),
        ("U2", "Package_TO_SOT_SMD:SOT-23", false, 90.0, ""),
        ("U3", "Package_TO_SOT_SMD:SOT-223-3_TabPin2", false, 0.0, ""),
        ("U4", "Package_QFP:LQFP-48_7x7mm_P0.5mm", false, 180.0, ""),
        ("U5", "Package_DFN_QFN:QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm", false, 0.0, ""),
        ("R1", "Resistor_SMD:R_0603_1608Metric", false, 90.0, ""),
        ("C1", "Capacitor_SMD:CP_Elec_6.3x5.4", false, 0.0, ""),
        ("D1", "Diode_SMD:D_SOD-123", false, 270.0, ""),
        ("U6", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", true, 0.0, ""),
        ("U7", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", true, 90.0, ""),
        ("J1", "Connector_USB:USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal", false, 0.0, ""),
        ("J2", "Connector_USB:USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal", false, 0.0,
            "(property \"FT Rotation Offset\" \"180\" (at 0 0 0) (layer \"F.Fab\"))"),
    ]);
    let said = angles(&b);
    let of = |n: &str| said.iter().find(|a| a.0 == n).unwrap_or_else(|| panic!("{n} {said:?}")).1.clone();
    let all = [("U1", "270.00"), ("U2", "270.00"), ("U3", "180.00"), ("U4", "90.00"), ("U5", "270.00"), ("R1", "90.00"), ("C1", "180.00"), ("D1", "270.00")];
    for (name, angle) in all {
        assert_eq!(of(name), angle, "{name}");
    }
    // On the back: 180 less its own angle, and then what the package needs, seen from the back.
    assert_eq!((of("U6"), of("U7")), ("90.00".to_owned(), "0.00".to_owned()));
    assert_eq!((of("J1"), of("J2")), ("0.00".to_owned(), "180.00".to_owned()));
    let stamp = Stamp::at(0);
    let made = jlcpcb(&Job { board: &b, name: "b", stamp: &stamp }, Default::default()).unwrap();
    assert_eq!(made.unsure, ["J1"], "only what nobody told, and what looks different when turned");
}

#[test]
fn a_footprint_drawn_another_way_is_turned_by_as_much() {
    // The same chip as EasyEDA draws it: the first pin at the lower left, and on from there to the right.
    let pads = |turn: fn(f64, f64) -> (f64, f64)| {
        let of = |i: i32| if i < 4 { (-2.5, -1.905 + 1.27 * f64::from(i)) } else { (2.5, 1.905 - 1.27 * f64::from(i - 4)) };
        let one = |i: i32| {
            let (x, y) = turn(of(i).0, of(i).1);
            format!("(pad \"{}\" smd rect (at {x} {y}) (size 1 1) (layers \"F.Cu\"))", i + 1)
        };
        (0..8).map(one).collect::<String>()
    };
    let part = |name: &str, id: &str, pads: String| {
        format!("(footprint \"{id}\" (layer \"F.Cu\") (uuid \"{name}\") (at 10 10) (property \"Reference\" \"{name}\" (at 0 0 0) (layer \"F.SilkS\")) {pads})")
    };
    let text = format!(
        "(kicad_pcb (version 20241229) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) {} {} {} {})",
        part("U1", "own:SOIC-8", pads(|x, y| (x, y))),
        part("U2", "own:SOIC-8", pads(|x, y| (y, -x))),
        part("U3", "own:SOIC-8", pads(|x, y| (-x, -y))),
        part("U4", "lcsc:SOIC-8_L5.0-W4.0-P1.27-LS6.0-BL", pads(|x, y| (y, -x))),
    );
    let said = angles(&Board::parse(text).unwrap());
    let all: Vec<&str> = said.iter().map(|a| a.1.as_str()).collect();
    assert_eq!(all, ["270.00", "0.00", "90.00", "0.00"]);
}

#[test]
fn both_lists_name_the_same_parts() {
    let number = |f: &str, n: &str| format!("(property \"{f}\" \"{n}\" (at 0 0 0) (layer \"F.Fab\"))");
    let id = "Resistor_SMD:R_0603_1608Metric";
    let (a, b, c) = (number("LCSC Part #", "C1525"), number("JLCPCB Part", " c1525 "), number("LCSC", "RC0603"));
    let out = "(attr smd dnp)";
    let board = board(&[("R10", id, false, 0.0, &a), ("R2", id, false, 0.0, &b), ("R3", id, false, 0.0, &c), ("R4", id, false, 0.0, out)]);
    let stamp = Stamp::at(0);
    let made = jlcpcb(&Job { board: &board, name: "b", stamp: &stamp }, Default::default()).unwrap();
    assert_eq!((&*made.parts.name, &*made.places.name), ("b-jlcpcb-bom.csv", "b-jlcpcb-cpl.csv"));
    let lines: Vec<&str> = made.parts.text.lines().collect();
    assert_eq!(lines[0], "Comment,Designator,Footprint,JLCPCB Part #");
    assert_eq!(lines[1], "\"R_0603_1608Metric\",\"R2,R10\",\"R_0603_1608Metric\",\"C1525\"");
    assert!(lines[2].contains("\"R3\"") && lines[2].ends_with("\"\"") && lines.len() == 3, "{lines:?}");
    assert_eq!(made.nameless, ["R3"]);
    assert_eq!(made.places.text.lines().nth(1), Some("\"R2\",20.0000,-20.0000,Top,0.00"));
    assert_eq!(made.places.text.lines().count(), 4);
}
