//! Transistors and small chips with 3 to 8 bent leads. Pads by IPC-7351B.

use crate::draw::{longer, renamed};
use ecad_package::{Density, Package, Pins, Size};

struct Family {
    pitch: f64,
    /// Across the leads, and from tip to tip.
    body: [f64; 2],
    span: [f64; 2],
    long: [f64; 2],
    /// Of a lead: how wide, and how much of it lies on the board.
    width: [f64; 2],
    foot: [f64; 2],
    /// Leads and name.
    names: &'static [(u32, &'static str)],
    standard: &'static str,
}

const FAMILIES: [Family; 8] = [
    // Vishay 71196, NXP SOT23.
    Family {
        pitch: 0.95,
        body: [1.2, 1.4],
        span: [2.1, 2.64],
        long: [2.8, 3.04],
        width: [0.35, 0.5],
        foot: [0.4, 0.6],
        names: &[(3, "SOT-23")],
        standard: "TO-236",
    },
    // MO-178, Alpha & Omega PO-00112 (5 leads).
    Family {
        pitch: 0.95,
        body: [1.5, 1.7],
        span: [2.6, 3.0],
        long: [2.8, 3.0],
        width: [0.3, 0.5],
        foot: [0.3, 0.6],
        names: &[
            (3, "SOT-23-3"),
            (5, "SOT-23-5"),
            (6, "SOT-23-6"),
            (6, "SC-74-6_1.55x2.9mm_P0.95mm"),
            (5, "SC-74A-5_1.55x2.9mm_P0.95mm"),
        ],
        standard: "MO-178",
    },
    // Alpha & Omega PO-00295, Vishay 72821, Diodes TSOT26.
    Family {
        pitch: 0.95,
        body: [1.5, 1.7],
        span: [2.6, 3.0],
        long: [2.7, 3.1],
        width: [0.3, 0.5],
        foot: [0.3, 0.6],
        names: &[(3, "TSOT-23"), (5, "TSOT-23-5"), (6, "TSOT-23-6")],
        standard: "MO-193",
    },
    // MCC SOT-323, NXP SOT323.
    Family {
        pitch: 0.65,
        body: [1.15, 1.35],
        span: [2.1, 2.45],
        long: [1.8, 2.2],
        width: [0.15, 0.4],
        foot: [0.25, 0.46],
        names: &[(3, "SOT-323_SC-70")],
        standard: "SC-70",
    },
    // MCC SOT-363, MO-203.
    Family {
        pitch: 0.65,
        body: [1.15, 1.35],
        span: [2.0, 2.45],
        long: [1.8, 2.2],
        width: [0.15, 0.35],
        foot: [0.25, 0.46],
        names: &[(5, "SOT-353_SC-70-5"), (6, "SOT-363_SC-70-6"), (5, "Texas_R-PDSO-G5_DCK-5")],
        standard: "MO-203",
    },
    // The three above with 8 leads, which stand nearer to each other and are thinner.
    Family {
        pitch: 0.65,
        body: [1.5, 1.7],
        span: [2.6, 3.0],
        long: [2.8, 3.0],
        width: [0.22, 0.38],
        foot: [0.3, 0.6],
        names: &[(8, "SOT-23-8"), (8, "Texas_DDF0008A_SOT-8_1.6x2.9mm_P0.65mm")],
        standard: "MO-178",
    },
    Family {
        pitch: 0.65,
        body: [1.5, 1.7],
        span: [2.6, 3.0],
        long: [2.7, 3.1],
        width: [0.22, 0.38],
        foot: [0.3, 0.6],
        names: &[(8, "TSOT-23-8")],
        standard: "MO-193",
    },
    Family {
        pitch: 0.5,
        body: [1.15, 1.35],
        span: [2.0, 2.45],
        long: [1.8, 2.2],
        width: [0.15, 0.25],
        foot: [0.25, 0.46],
        names: &[(8, "SC-70-8")],
        standard: "MO-203",
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let each = |f: &'static Family| f.names.iter().map(|&(leads, name)| f.file(leads, name));
    let mut out: Vec<_> = FAMILIES.iter().flat_map(each).collect();
    // KiCad writes the word in two ways.
    for (name, by_hand) in [
        ("SOT-23", "_Handsoldering"),
        ("SOT-23-5", "_HandSoldering"),
        ("SOT-23-6", "_Handsoldering"),
        ("SOT-23-8", "_Handsoldering"),
        ("TSOT-23", "_HandSoldering"),
        ("TSOT-23-5", "_HandSoldering"),
        ("TSOT-23-6", "_HandSoldering"),
        ("TSOT-23-8", "_HandSoldering"),
    ] {
        let (_, text) = out.iter().find(|(n, _)| n == name).expect("it is one of those above");
        let full = format!("{name}{by_hand}");
        let text = longer(text).replace(&format!("\"{name}\""), &format!("\"{full}\""));
        let text = text.replace("IPC-7351B\"", "IPC-7351B, longer for soldering by hand\"");
        out.push((full, text));
    }
    out
}

impl Family {
    fn file(&self, leads: u32, name: &str) -> (String, String) {
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        // Of the six places, counted around.
        let gaps = match leads {
            3 => vec![2, 4, 6],
            5 => vec![5],
            _ => Vec::new(),
        };
        let package = Package::GullWing {
            name: "SOT".to_owned(),
            body: [size(self.body), size(self.long)],
            span: [size(self.span), Size::default()],
            lead_length: size(self.foot),
            lead_width: size(self.width),
            pitch: self.pitch,
            pins: Pins { rows: if leads == 8 { 4 } else { 3 }, gaps, ..Pins::default() },
            middle: None,
            is_flat: false,
            first: None,
        };
        let made = package.footprint(Density::Nominal).expect("the sizes above are those of parts");
        let about = format!(
            "{}, {leads} leads, pitch {} mm, {}, pads by IPC-7351B",
            name.replace('_', ", "),
            self.pitch,
            self.standard
        );
        // The two of Texas Instruments have no 3D file of their own.
        let looks = match name {
            "Texas_R-PDSO-G5_DCK-5" => "SOT-353_SC-70-5",
            "Texas_DDF0008A_SOT-8_1.6x2.9mm_P0.65mm" => "SOT-23-8",
            name => name,
        };
        let model = format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_TO_SOT_SMD.3dshapes/{looks}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        let file = renamed(&made.text, [&made.name, name], [&made.description, &about], &model);
        (name.to_owned(), file)
    }
}
