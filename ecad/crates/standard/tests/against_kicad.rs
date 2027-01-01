//! Our footprints beside KiCad's of the same name: pads with the same numbers at the same places, and
//! holes of the same size, or a design would change that takes ours.
//!
//! ```sh
//! ECAD_KICAD_FOOTPRINTS=../kicad-footprints cargo test -p ecad-standard -- --ignored --nocapture
//! ```

use ecad_sexpr::{Doc, NodeId};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
struct Pad {
    number: String,
    kind: String,
    at: [f64; 2],
    size: [f64; 2],
    drill: Vec<f64>,
    layers: BTreeSet<String>,
}

fn pads(doc: &Doc) -> Vec<Pad> {
    let numbers = |node: Option<NodeId>| -> Vec<f64> {
        let node = node.into_iter().flat_map(|n| doc.children(n).collect::<Vec<_>>());
        node.filter(|&c| doc.head(c).is_none()).filter_map(|c| doc.text(c).parse().ok()).collect()
    };
    let read = |pad: NodeId| {
        let word = |i| doc.text(doc.arg(pad, i).unwrap()).into_owned();
        let two = |name| <[f64; 2]>::try_from(&numbers(doc.find(pad, name))[..2]).unwrap();
        let layers = doc.find(pad, "layers").unwrap();
        let layers = doc.children(layers).skip(1).map(|c| doc.text(c).into_owned()).collect();
        let drill = numbers(doc.find(pad, "drill"));
        let (mut size, turn) = (two("size"), numbers(doc.find(pad, "at")).get(2).copied());
        if turn.is_some_and(|t| t.abs() % 180.0 == 90.0) {
            size.reverse();
        }
        Pad { number: word(0), kind: word(1), at: two("at"), size, drill, layers }
    };
    let mut all: Vec<Pad> = doc.find_all(doc.root(), "pad").map(read).collect();
    all.sort_by(|a, b| {
        (&a.number, a.at, &a.layers).partial_cmp(&(&b.number, b.at, &b.layers)).unwrap()
    });
    all
}

/// Small vias are ours to place. Everything else has to be where it was.
fn is_via(p: &Pad) -> bool {
    p.kind == "thru_hole" && p.drill.len() == 1 && p.at != [0.0, 0.0] && p.number == "1"
}

/// Of these, what only KiCad has is still KiCad's.
const PARTLY: [&str; 64] = [
    "OptoDevice",
    "Connector_JAE",
    "Connector_Hirose",
    "Package_LCC",
    "Package_CSP",
    "Buzzer_Beeper",
    "Connector_USB",
    "Battery",
    "Potentiometer_THT",
    "Relay_THT",
    "Oscillator",
    "Converter_DCDC",
    "Connector_Phoenix_SPT",
    "Connector_Dsub",
    "Connector_FFC-FPC",
    "Connector_Hirose_DF40",
    "Connector_Samtec_EdgeRate",
    "Connector_Samtec_FSI",
    "Connector_Samtec_HSEC8",
    "Button_Switch_THT",
    "Connector_PinSocket_1.00mm",
    "Connector_PinSocket_2.00mm",
    "Connector_PinHeader_1.00mm",
    "Button_Switch_SMD",
    "Mounting_Wuerth",
    "TerminalBlock_Phoenix",
    "Connector_Phoenix_GMSTB",
    "Connector_Phoenix_MC",
    "Connector_Phoenix_MC_HighVoltage",
    "Connector_Phoenix_MSTB",
    "Connector_Samtec_HLE_SMD",
    "Varistor",
    "Panelization",
    "Jumper",
    "Inductor_THT",
    "LED_THT",
    "Connector_IDC",
    "Connector_Molex",
    "Connector_JST",
    "Package_BGA",
    "Crystal",
    "Package_TO_SOT_THT",
    "Resistor_THT",
    "Capacitor_THT",
    "Diode_THT",
    "Capacitor_Tantalum_SMD",
    "Connector_PinHeader_1.27mm",
    "Connector_PinHeader_2.00mm",
    "Connector_PinSocket_1.27mm",
    "Package_SON",
    "LED_SMD",
    "Package_DFN_QFN",
    "Package_QFP",
    "Fuse",
    "Inductor_SMD",
    "Diode_SMD",
    "Package_TO_SOT_SMD",
    "Package_SO",
    "Package_DIP",
    "Connector_PinHeader_2.54mm",
    "Connector_PinSocket_2.54mm",
    "TestPoint",
    "Capacitor_SMD",
    "Resistor_SMD",
];

#[test]
#[ignore = "needs KiCad's footprints"]
fn pads_are_where_kicad_has_them() {
    let folder = std::env::var("ECAD_KICAD_FOOTPRINTS").expect("a clone of kicad-footprints");
    let (mut same, mut more, mut wrong) = (0, 0, Vec::new());
    for library in ecad_standard::libraries() {
        let folder = Path::new(&folder).join(format!("{}.pretty", library.name));
        let read = |f: std::io::Result<std::fs::DirEntry>| f.unwrap().path();
        let mut theirs: BTreeSet<String> = folder
            .read_dir()
            .unwrap()
            .map(read)
            .filter(|p| p.extension().is_some_and(|e| e == "kicad_mod"))
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        for (name, text) in &library.footprints {
            if !theirs.remove(name) {
                more += 1;
                continue;
            }
            let file = std::fs::read_to_string(folder.join(format!("{name}.kicad_mod"))).unwrap();
            let [ours, kicads] = [text.clone(), file].map(|t| {
                let mut all = pads(&Doc::parse(t).unwrap());
                // Openings for paste alone, in a large pad.
                all.retain(|p| !(p.number.is_empty() && p.layers.iter().eq(["F.Paste"])));
                // Dots in the ring for tracks to end on. The ring itself is one pad that covers them.
                let is_dot = |p: &Pad| p.kind == "smd" && p.layers.iter().eq(["F.Cu"]);
                all.retain(|p| !(library.name == "Mounting_Wuerth" && is_dot(p)));
                // One of KiCad's has a single opening as large as the metal, ours are always divided.
                for p in all.iter_mut().filter(|p| name.contains("-1EP") && p.at == [0.0; 2]) {
                    p.layers.remove("F.Paste");
                }
                // Solder comes from above into the slots of all, at KiCad only of some.
                let is_foot = |p: &Pad| p.number == "SH" && p.kind == "thru_hole";
                for p in all.iter_mut().filter(|p| library.name == "Connector_USB" && is_foot(p)) {
                    p.layers.remove("F.Paste");
                }
                if name.ends_with("_ThermalVias") {
                    // Ours to place, like the copper at the back that they lead to.
                    let has = |p: &Pad| {
                        p.kind == "thru_hole" || p.layers.iter().all(|l| l.starts_with("B."))
                    };
                    let count = all.len();
                    all.retain(|p| !has(p));
                    assert!(all.len() < count, "{name}");
                }
                if library.name == "MountingHole" {
                    let count = all.len();
                    all.retain(|p| !is_via(p));
                    assert!(name.ends_with("Via") == (all.len() < count), "{name}");
                }
                all
            });
            // KiCad draws pad 1 of these by its corners, and its size is that of a square within.
            let [ours, kicads] = [ours, kicads].map(|mut all| {
                if name.contains("-ZESK-") {
                    all.iter_mut().filter(|p| p.number == "1").for_each(|p| p.size = [1.4, 1.75]);
                }
                all
            });
            let is_near = |a: &[f64], b: &[f64], by: f64| {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < by)
            };
            // KiCad has one hole for all wires of Pulse and Bourns, 1.5 or 1.8 mm, and 1.0 mm for the wires of
            // 1.0 mm of Abracon.
            let is_coil = [
                "_Pulse_",
                "D21.8mm_P19.10",
                "Bourns_2200",
                "L_Radial_D18.0mm",
                "L_Radial_D21.0mm_P19",
            ]
            .iter()
            .any(|part| name.contains(part));
            // KiCad's has 6.38 mm where its name says 6.35.
            let is_chip = library.name.ends_with("_SMD") || library.name == "Fuse";
            let by = if name == "Fuse_Bourns_MF-RHT1300" {
                // This disc is thicker, but KiCad has its wires where those of the thin ones are.
                0.201
            } else if library.name == "Fuse" {
                // Two makers want the pads of resettable fuses further apart.
                0.17
            } else if name.starts_with("L_Taiyo") && name.ends_with("_HandSoldering") {
                // How much longer they are is ours to say.
                0.21
            } else if name == "L_Vishay_IHLP-5050" {
                // No sheet of Vishay has the pads as near as KiCad.
                0.35
            } else if library.name == "Inductor_SMD" {
                // KiCad has two that are nearer to each other, or narrower, than Vishay wants them.
                0.16
            } else if ["Crystal", "Oscillator"].contains(&library.name) {
                0.051
            } else if library.name == "Connector_USB" {
                // From the front of the board the sheets say 2.85 mm of a body of 6.9 mm: 0.0025 mm apart.
                0.003
            } else if name.starts_with("TO-218") {
                // Vishay has the leads 0.2165 inches apart, KiCad 5.475 mm.
                0.051
            } else if name.starts_with("TO-264") {
                0.011
            } else if library.name == "Battery" {
                // KiCad rounds the inches of the sheet to 0.1 mm.
                0.061
            } else if is_chip {
                0.13
            } else if name.starts_with("PinSocket_2x") && name.ends_with("P2.54mm_Vertical_SMD") {
                // Two makers want them to begin 0.8 mm further out than KiCad.
                0.44
            } else if library.name.starts_with("Connector_Pin") && name.contains("_SMD") {
                // Pads by the makers' sheets. Some of KiCad's begin nearer to the middle.
                0.26
            } else if name.starts_with("Diode_Bridge_1") || name == "Diode_Bridge_Vishay_KBPC1" {
                // The sheets have a square; one wire of KiCad's stands 0.1 mm beside it.
                0.101
            } else if name.contains("PTS645V") {
                // The feet are 2.55 mm behind the legs by the sheet, and at 2.49 in KiCad.
                0.061
            } else if library.name == "Connector_Dsub" {
                // The holes for screws, by the makers' tables.
                0.041
            } else if name.starts_with("Samtec_FSI") {
                0.0101
            } else if name.contains("Pitch6.35mm") {
                0.031
            } else {
                1e-6
            };
            // Some of KiCad's are by the chips of one maker, with other lengths of the lead. Ours have
            // all that is in the standard: the leads lie where they lay, and none sticks out.
            let covers = |a: &Pad, b: &Pad| {
                if a.at == b.at && a.size == b.size {
                    return true;
                }
                // Metal under the chip.
                if b.at == [0.0; 2] {
                    return a.at == b.at && is_near(&a.size, &b.size, 1e-6);
                }
                // Along the lead, and across it.
                let (i, j) = if b.at[0].abs() > b.at[1].abs()
                    || !["Package_QFP", "Package_LCC"].contains(&library.name)
                {
                    (0, 1)
                } else {
                    (1, 0)
                };
                let ends = |p: &Pad| [-0.5, 0.5].map(|s| p.at[i].abs() + s * p.size[i]);
                let ([a_in, a_out], [b_in, b_out]) = (ends(a), ends(b));
                // KiCad has four pads of the TSOP-II-32 0.01 mm beside their place.
                (a.at[j] - b.at[j]).abs() < if name.starts_with("TSOP-II-32") { 0.011 } else { 0.006 }
                    && a.at[i] * b.at[i] > 0.0
                    && a_in < b_in + 0.11
                    // This one has pads that lie further out than those of its sister with 44 leads.
                    && a_out > b_out - if name.starts_with("TSOP-II-54") { 0.16 } else { 0.11 }
                    // Broadcom wants 0.76 mm for these, KiCad has 0.64.
                    && (a.size[j] - b.size[j]).abs() < if name.starts_with("SSO-") { 0.121 } else { 0.11 }
            };
            // Power parts differ by a millimetre from maker to maker. Three quarters of the smaller pad
            // lie on the other one.
            let lies_on = |a: &Pad, b: &Pad| {
                let shared = |i: usize| {
                    let end = |p: &Pad, side: f64| p.at[i] + side * p.size[i] / 2.0;
                    (end(a, 1.0).min(end(b, 1.0)) - end(a, -1.0).max(end(b, -1.0))).max(0.0)
                };
                let area = |p: &Pad| p.size[0] * p.size[1];
                // KiCad has one with leads 2.3 mm apart in place of 0.09 inches.
                (a.at[1] - b.at[1]).abs() < if name == "TO-252-2_TabPin1" { 0.015 } else { 0.01 }
                    && shared(0) * shared(1) > 0.75 * area(a).min(area(b))
            };
            // Where contacts are under two edges only, one maker wants pads that end 0.13 mm nearer.
            let by_two = |name: &str| if name.contains("QFN") { 0.11 } else { 0.13 };
            // Contacts under the edge are as long as each maker likes. The pads end at the same place
            // outside, and three quarters of the shorter one lie on the other.
            let lies_under = |a: &Pad, b: &Pad| {
                // Contacts lie across the edge that they are at, and ours are all longer than wide.
                let i = usize::from(a.size[0] < a.size[1]);
                // Its corners are cut, and the file gives the size of a small square within.
                if b.size[0] == b.size[1] && b.size[0] < 0.2 {
                    return is_near(&a.at, &b.at, 0.11);
                }
                let ends = |p: &Pad| [-0.5, 0.5].map(|s| p.at[i].abs() + s * p.size[i]);
                let ([a_in, a_out], [b_in, b_out]) = (ends(a), ends(b));
                let shared = a_out.min(b_out) - a_in.max(b_in);
                (a.at[1 - i] - b.at[1 - i]).abs() < 1e-6
                    && a.at[i] * b.at[i] >= 0.0
                    && a_out > b_out - 0.11
                    && a_out < b_out + by_two(name)
                    && shared > 0.75 * a.size[i].min(b.size[i])
                    && (a.size[1 - i] - b.size[1 - i]).abs() < 0.11
            };
            // Pads of these are by the makers, not by KiCad's formula.
            let is_wide = ["CP_EIA", "CP_Elec", "C_Elec"].iter().any(|n| name.starts_with(n));
            let is_power = ["SOT-223", "TO-252", "TO-263"].iter().any(|n| name.starts_with(n));
            let is_so = ["Package_SO", "Package_QFP", "Package_TO_SOT_SMD"].contains(&library.name)
                || library.name == "Package_LCC" && !name.contains("THT");
            // KiCad's pads for diodes are not by the leads: SOD-123 is 1.2 mm wide
            // for 0.65 mm, SOD-323 0.6 mm long where leads can lie on 0.8 mm.
            let size_by = match library.name {
                "Diode_SMD" => 0.41,
                // Makers want pads from 0.2 to 0.35 mm for the same pitch of 0.5 mm.
                // KiCad has 0.52 mm at some of Micron, 0.45 at others with the same balls.
                "Package_TO_SOT_THT" if name.starts_with("TO-264") => 0.201,
                "Package_BGA" if name.contains("FBGA") => 0.171,
                // KiCad has 0.2 to 0.26 mm for a pitch of 0.4 mm, NXP wants 0.22.
                "Package_CSP" => 0.081,
                "Package_BGA" => 0.111,
                _ if name.starts_with("PinSocket_2x") && name.contains("P2.54mm_") => 0.81,
                _ if library.name.starts_with("Connector_Pin") => 0.51,
                // KiCad has 0.28 mm of copper around the holes, too little by hand.
                "Fuse" if name.contains("0ZRE") => 0.541,
                "Fuse" if name == "Fuse_Bourns_MF-RHT100" => 0.291,
                "Fuse" => 0.38,
                // KiCad has a free shape as the first pad of the small ones, and its middle counts here.
                "Connector_Molex" if name.contains("Nano-Fit") => 0.29,
                // The copper around the pins is ours: KiCad has it 6 mm long at some.
                "Converter_DCDC" => 3.51,
                "Diode_THT" if name.starts_with("Diode_Bridge") => 0.63,
                "Diode_THT" if name.starts_with("D_DO-27") => 0.61,
                "Inductor_THT" if is_coil => 1.21,
                "Diode_THT" if name.starts_with("D_5KP") => 0.21,
                "Connector_Samtec_HLE_THT" => 0.151,
                "Relay_THT" => 0.61,
                "Potentiometer_THT" => 0.31,
                "Connector_USB" if name.contains("USB_B_") => 0.51,
                // How large the bare pad under a cell is, is ours to say. The feet are by the table.
                "Battery" => 2.01,
                // As long as the sheet has them, KiCad's are those of the kind with legs bent inwards.
                "Button_Switch_SMD" if name.contains("CHS-") => 0.34,
                // The makers say 1.65 mm for contacts of 1.6 mm, and 2.1 for all that are 2 mm wide.
                "Inductor_SMD" if name == "L_Taiyo-Yuden_MD-1616" => 1.01,
                "Inductor_SMD" if name == "L_Vishay_IHLP-5050" => 0.31,
                "Inductor_SMD" if name == "L_Changjiang_FTC252012S" => 0.41,
                "Inductor_SMD" if name.starts_with("L_Taiyo") => 0.41,
                "Inductor_SMD" if name.starts_with("L_Cenker_CKCS2") => 0.51,
                "Inductor_SMD" => 0.26,
                _ => 0.21,
            };
            // Wires of 0.5 mm are tight in KiCad's holes of 0.6 mm, and so are the widest leads of TO-220
            // (1.01 by 0.61 mm) in 1.1 mm and of TO-247 in 1.5 mm.
            let wider = match library.name {
                // Leads of up to 1.42 by 0.83 mm.
                "Package_TO_SOT_THT" if name.starts_with("TO-264") => 0.301,
                // Flat leads of up to 0.71 by 0.41 mm, KiCad has holes of 0.7 mm.
                "Diode_THT" if name.contains("DIP-4") => 0.301,
                "Diode_THT" if name.starts_with("Diode_Bridge") => 0.201,
                // Wires of up to 0.65, 0.85 and 1.05 mm do not go through KiCad's holes.
                "Package_TO_SOT_THT" | "Varistor" => 0.201,
                // Augat wants 0.89 mm, KiCad has the 0.8 mm of others.
                "Package_LCC" => 0.091,
                // The pins of these are as thick as KiCad's holes at most.
                "Inductor_THT" if name.contains("Schaffner") => 0.151,
                // The makers want 0.9 to 1.0 mm for their leads of 0.6 mm.
                "Button_Switch_THT" => 0.151,
                // Phoenix Contact now wants 1.2 mm for the pins of 0.8 by 0.8 mm, before it was 1.1.
                "Connector_Phoenix_SPT" => 0.101,
                // Leads of ceramic ones are up to 0.76 mm from corner to corner.
                "Package_DIP" if name.contains("SideBrazed") => 0.151,
                "Capacitor_THT" if ["D4.0", "D5.0"].iter().any(|d| name.contains(d)) => 0.101,
                // Molex wants 1.6 mm, up to 0.05 more, for the pegs of those that lie. KiCad has 1.7.
                "Connector_Molex" if name.contains("Nano-Fit_105313") => 0.101,
                // Omron wants 1 mm, KiCad has 0.7 mm. Panasonic and Fujitsu want 1.3 mm.
                "Battery" => 0.051,
                // The makers of USB-B say 2.3 mm, KiCad 2.33 at one. Ours has the same copper all around.
                "Connector_USB" => 0.051,
                // Room for pins that come through the board: Samtec's drawing of it can't be read.
                "Connector_Samtec_HLE_THT" => 0.151,
                // Bourns has leads of 0.51 mm.
                "Potentiometer_THT" if name.contains("3006") => 0.201,
                "Relay_THT" if name.contains("G5V-2") => 0.301,
                // KiCad's hole for wires of 0.51 mm, but the sheet has 0.81 mm.
                "Fuse" if name.ends_with("MF-RHT100") => 0.301,
                // No sheet tells the wires of the larger ones: a hole for all that they can be.
                "Fuse" if name.contains("0ZRE") => 0.201,
                "Fuse" => 0.011,
                // KiCad's hole of 1.2 mm is for a wire of 1.2 to 1.3 mm.
                "Diode_THT" if name.starts_with("D_DO-27") => 0.301,
                "Inductor_THT" if is_coil => 0.601,
                "Diode_THT" if name.starts_with("D_5KP") => 0.101,
                "Relay_THT" if ["JW", "FTR-F1"].iter().any(|n| name.contains(n)) => 0.201,
                _ => 1e-6,
            };
            // Molex has the pegs of Micro-Fit at 2.15 mm, KiCad at 2.16 mm.
            let peg = |p: &Pad| -> f64 {
                if name.contains("Micro-Fit") && p.number.is_empty() {
                    0.0101
                } else if library.name == "Varistor" {
                    // The mean of several voltages, of which KiCad takes other ones.
                    0.051
                } else {
                    by
                }
            };
            // The ring of copper is ours too, so sizes may differ a little: most in the button head of M2.5.
            let is_array = ["R_Array", "R_Cat16", "R_Shunt"].iter().any(|n| name.starts_with(n));
            // By other makers than KiCad's: three quarters of the smaller pad lie on the other one.
            let shares = |a: &Pad, b: &Pad| {
                let along = |i: usize| {
                    let end = |p: &Pad, side: f64| p.at[i] + side * p.size[i] / 2.0;
                    end(a, 1.0).min(end(b, 1.0)) - end(a, -1.0).max(end(b, -1.0))
                };
                let area = |p: &Pad| p.size[0] * p.size[1];
                along(0) > 0.0
                    && along(1) > 0.0
                    && along(0) * along(1) > 0.75 * area(a).min(area(b))
                    && (a.at[1] - b.at[1]).abs() < 0.15
            };
            let is_same = |(a, b): (&Pad, &Pad)| {
                a.number == b.number
                    && a.kind == b.kind
                    && a.layers == b.layers
                    && is_near(&a.drill, &b.drill, wider)
                    && match is_so {
                        _ if is_array => shares(a, b),
                        // By MCC, and by the smallest pads that Vishay wants.
                        _ if name == "D_SOD-123F"
                            || name.starts_with("Diode_Bridge_Vishay_DFS") =>
                        {
                            shares(a, b)
                        }
                        // How much longer they are, and the copper under a can, is ours to say.
                        _ if ["Diode_SMD", "Package_TO_SOT_SMD"].contains(&library.name)
                            && name.to_lowercase().ends_with("_handsoldering") =>
                        {
                            // The same leads lie on them: three quarters of the shorter one is shared.
                            let ends = |p: &Pad| [-0.5, 0.5].map(|s| p.at[0].abs() + s * p.size[0]);
                            let ([a_in, a_out], [b_in, b_out]) = (ends(a), ends(b));
                            let shared = a_out.min(b_out) - a_in.max(b_in);
                            // Two of KiCad's have 0.98 mm for one and a half steps of 0.65 mm.
                            let beside = if name.contains("SOT-23-8_") { 0.006 } else { 1e-6 };
                            a.at[0] * b.at[0] > 0.0
                                && (a.at[1] - b.at[1]).abs() < beside
                                && (a.size[1] - b.size[1]).abs() < 0.41
                                && shared > 0.75 * a.size[0].min(b.size[0])
                        }
                        _ if ["Crystal", "Oscillator"].contains(&library.name)
                            && name.ends_with("_HandSoldering") =>
                        {
                            (0..2).all(|i| {
                                let inner = |p: &Pad| p.at[i].abs() - p.size[i] / 2.0;
                                (inner(a) - inner(b)).abs() < 0.081 && a.at[i] * b.at[i] >= 0.0
                                    || a.at[i] == 0.0
                                        && b.at[i] == 0.0
                                        && (a.size[i] - b.size[i]).abs() < 0.21
                            })
                        }
                        // Vishay lets no pad end further out than 3.455 mm, KiCad's end at 3.575 mm.
                        _ if name == "TO-269AA" => is_near(&a.at, &b.at, 0.121) && a.size == b.size,
                        _ if name.contains("_1EP_style") && a.number == "3" => {
                            is_near(&a.at, &b.at, 0.31) && is_near(&a.size, &b.size, 0.56)
                        }
                        _ if ["Package_DFN_QFN", "Package_SON"].contains(&library.name)
                            || name.contains("LFCSP") =>
                        {
                            lies_under(a, b)
                        }
                        _ if is_power || is_wide => lies_on(a, b),
                        true => covers(a, b),
                        false => {
                            is_near(&a.at, &b.at, peg(a)) && is_near(&a.size, &b.size, size_by)
                        }
                    }
            };
            match ours.len() == kicads.len() && ours.iter().zip(&kicads).all(is_same) {
                true => same += 1,
                false => wrong.push(format!("{}:{name}\n  {ours:?}\n  {kicads:?}", library.name)),
            }
        }
        if PARTLY.contains(&library.name) {
            println!("{}: {} are still KiCad's", library.name, theirs.len());
            continue;
        }
        wrong.extend(theirs.iter().map(|n| format!("{}:{n} is missing", library.name)));
    }
    println!("{same} as in KiCad, {more} that KiCad does not have, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
