//! Power transistors and regulators: leads at the left, a wide metal tab at the right. Pads by IPC-7351B.

use crate::draw::renamed;
use ecad_package::{Density, Package, Pins, Size};

struct Family {
    /// Away from the leads, and along them.
    body: [[f64; 2]; 2],
    /// From the tips of the leads to the end of the tab.
    span: [f64; 2],
    /// How far the tab stands out of the body.
    out: [f64; 2],
    foot: [f64; 2],
    width: [f64; 2],
    pitch: f64,
    /// Length and width of the metal that is soldered.
    tab: [[f64; 2]; 2],
    /// Name, whether the lead in the middle is cut short, the number of the tab, and the 3D body.
    /// Tab number 1 is for diodes: there the leads count 1, 2 without a gap.
    names: &'static [(&'static str, bool, u32, &'static str)],
    /// Places for leads.
    rows: u32,
    standard: &'static str,
}

const FAMILIES: [Family; 5] = [
    // Alpha & Omega PO-00152, NXP SOT223-1.
    Family {
        body: [[3.3, 3.7], [6.3, 6.7]],
        span: [6.7, 7.3],
        out: [1.7, 1.8],
        foot: [0.8, 1.2],
        width: [0.65, 0.85],
        pitch: 2.3,
        tab: [[0.8, 1.2], [2.95, 3.15]],
        names: &[("SOT-223-3_TabPin2", false, 2, "SOT-223"), ("SOT-223", false, 4, "SOT-223")],
        rows: 3,
        standard: "TO-261",
    },
    // Alpha & Omega PO-00009, Vishay 64424. The metal is up to 6.65 mm long. Pads take less of it, so
    // that 2 mm stay free between it and the leads, as Diodes (AP02001) has it: these parts switch
    // up to 600 V.
    Family {
        body: [[5.97, 6.22], [6.35, 6.8]],
        span: [9.4, 10.5],
        out: [0.89, 1.27],
        foot: [1.27, 2.03],
        width: [0.635, 0.889],
        pitch: 2.286,
        tab: [[5.0, 5.22], [4.95, 5.5]],
        names: &[
            ("TO-252-2", true, 2, "TO-252-2"),
            ("TO-252-2_TabPin1", true, 1, "TO-252-2"),
            ("TO-252-3_TabPin2", false, 2, "TO-252-3_TabPin2"),
            ("TO-252-3_TabPin4", false, 4, "TO-252-3_TabPin4"),
        ],
        rows: 3,
        standard: "TO-252",
    },
    // Alpha & Omega PO-00005, Diodes TO263AB.
    Family {
        body: [[8.38, 9.65], [9.65, 10.67]],
        span: [14.6, 15.88],
        out: [1.02, 1.68],
        foot: [1.78, 2.79],
        width: [0.51, 0.99],
        pitch: 2.54,
        tab: [[7.3, 9.7], [9.65, 10.67]],
        names: &[
            ("TO-263-2", true, 2, "TO-263-2"),
            ("TO-263-2_TabPin1", true, 1, "TO-263-2"),
            ("TO-263-3_TabPin2", false, 2, "TO-263-3_TabPin2"),
            ("TO-263-3_TabPin4", false, 4, "TO-263-3_TabPin4"),
        ],
        rows: 3,
        standard: "TO-263",
    },
    // The same with 5 leads: Micrel LM2576 (package U), Diodes TO263-5.
    Family {
        body: [[8.38, 9.65], [9.65, 10.67]],
        span: [14.6, 15.88],
        out: [1.02, 1.68],
        foot: [1.78, 2.79],
        width: [0.74, 0.89],
        pitch: 1.7,
        tab: [[7.3, 9.7], [9.65, 10.67]],
        names: &[
            ("TO-263-4", true, 3, "TO-263-4"),
            ("TO-263-5_TabPin3", false, 3, "TO-263-5_TabPin3"),
            ("TO-263-5_TabPin6", false, 6, "TO-263-5_TabPin6"),
        ],
        rows: 5,
        standard: "TO-263",
    },
    // The same with 7 leads: MCC TO-263-7, sizes else as above.
    Family {
        body: [[8.38, 9.65], [9.65, 10.67]],
        span: [14.6, 15.88],
        out: [1.02, 1.68],
        foot: [1.78, 2.79],
        width: [0.5, 0.9],
        pitch: 1.27,
        tab: [[7.3, 9.7], [9.65, 10.67]],
        names: &[
            ("TO-263-6", true, 4, "TO-263-6"),
            ("TO-263-7_TabPin4", false, 4, "TO-263-7_TabPin4"),
            ("TO-263-7_TabPin8", false, 8, "TO-263-7_TabPin8"),
        ],
        rows: 7,
        standard: "TO-263",
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    FAMILIES.iter().flat_map(|f| f.names.iter().map(|n| f.file(n))).collect()
}

impl Family {
    fn file(&self, &(name, is_cut, tab_pin, body): &(&str, bool, u32, &str)) -> (String, String) {
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        let package = Package::Tab {
            name: "TO".to_owned(),
            body: self.body.map(size),
            span: size(self.span),
            out: size(self.out),
            lead_length: size(self.foot),
            lead_width: size(self.width),
            pitch: self.pitch,
            pins: Pins {
                rows: self.rows,
                gaps: if is_cut { vec![self.rows.div_ceil(2)] } else { Vec::new() },
                keeps_numbers: true,
                ..Pins::default()
            },
            tab: self.tab.map(size),
            tab_pin: Some(tab_pin),
        };
        let made = package.footprint(Density::Nominal).expect("the sizes above are those of parts");
        let leads = self.rows - u32::from(is_cut);
        let about = format!(
            "{}, {leads} leads and a tab with number {tab_pin}, pitch {} mm, pads by IPC-7351B",
            self.standard, self.pitch
        );
        let model = format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_TO_SOT_SMD.3dshapes/{body}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        let file = renamed(&made.text, [&made.name, name], [&made.description, &about], &model);
        // A diode has no number 3.
        let file = if tab_pin == 1 { file.replace("(pad \"3\"", "(pad \"2\"") } else { file };
        (name.to_owned(), file)
    }
}
