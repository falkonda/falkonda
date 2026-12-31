//! Chips with two rows of bent leads that lie on the board, as JEDEC fixes them. Pads by IPC-7351B.

use crate::draw::renamed;
use ecad_package::{Density, Package, Pins, Size};

struct Family {
    /// Words before the number of leads, for each name that people have for it.
    names: &'static [&'static str],
    /// Behind that number.
    more: &'static str,
    /// Across, as names tell it.
    across: &'static str,
    pitch: f64,
    /// Of the body, and from tip to tip.
    body: [f64; 2],
    span: [f64; 2],
    /// Of a lead: how wide, and how much of it lies on the board.
    width: [f64; 2],
    foot: [f64; 2],
    /// Leads and length of the body, which is off by so much at most.
    lengths: &'static [(u32, f64)],
    off: f64,
    standard: &'static str,
    /// Metal under the chip for its heat, for each number of leads. Then only those with metal are made.
    metal: &'static [(u32, [f64; 2])],
}

const FAMILIES: [Family; 38] = [
    Family {
        names: &["SOIC", "SO"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9), (14, 8.65), (16, 9.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[],
    },
    Family {
        names: &["SOIC"],
        more: "W",
        across: "7.5",
        pitch: 1.27,
        body: [7.4, 7.6],
        span: [10.0, 10.6],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(16, 10.3), (18, 11.55), (20, 12.8), (24, 15.4), (28, 17.9)],
        off: 0.1,
        standard: "MS-013",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(8, 3.0), (14, 5.0), (16, 5.0), (20, 6.5), (24, 7.8), (28, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.5,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(48, 12.5), (56, 14.0), (64, 17.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[],
    },
    Family {
        names: &["QSOP", "SSOP"],
        more: "",
        across: "3.9",
        pitch: 0.635,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.2, 0.3],
        foot: [0.41, 1.27],
        lengths: &[(16, 4.9), (20, 8.65), (24, 8.65), (28, 9.9)],
        off: 0.1,
        standard: "MO-137",
        metal: &[],
    },
    Family {
        names: &["SSOP"],
        more: "",
        across: "5.3",
        pitch: 0.65,
        body: [5.0, 5.6],
        span: [7.4, 8.2],
        width: [0.22, 0.38],
        foot: [0.55, 0.95],
        lengths: &[(14, 6.2), (16, 6.2), (20, 7.2), (24, 8.2), (28, 10.2)],
        off: 0.3,
        standard: "MO-150",
        metal: &[],
    },
    Family {
        names: &["SSOP"],
        more: "",
        across: "7.5",
        pitch: 0.635,
        body: [7.4, 7.6],
        span: [10.03, 10.67],
        width: [0.2, 0.34],
        foot: [0.51, 1.02],
        lengths: &[(48, 15.88), (56, 18.42)],
        off: 0.13,
        standard: "MO-118",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.4,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(14, 3.6), (16, 3.6), (20, 5.0), (24, 5.0), (32, 6.5), (36, 7.8), (48, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.5,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[
            (20, 5.0),
            (24, 6.5),
            (28, 7.8),
            (30, 7.8),
            (36, 9.7),
            (38, 9.7),
            (44, 11.0),
            (50, 12.5),
        ],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.4,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.13, 0.23],
        foot: [0.45, 0.75],
        lengths: &[(36, 7.8), (48, 9.7), (52, 11.0), (56, 12.5), (64, 14.0), (80, 17.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.5,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(28, 7.8), (36, 9.7), (40, 11.0), (44, 11.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.65,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(24, 7.8), (28, 9.7), (30, 9.7), (32, 11.0), (36, 12.5), (38, 12.5), (40, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[],
    },
    Family {
        names: &["HTSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(16, 5.0), (20, 6.5), (24, 7.8), (28, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[
            (16, [3.4, 5.0]),
            (16, [3.0, 3.0]),
            (20, [2.74, 3.86]),
            (20, [2.85, 4.0]),
            (20, [3.4, 6.5]),
            (24, [3.2, 5.0]),
            (28, [2.75, 6.2]),
            (28, [2.85, 5.4]),
            (28, [3.4, 9.5]),
        ],
    },
    Family {
        names: &["TSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(16, 5.0), (20, 6.5), (24, 7.8), (28, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[
            (16, [3.0, 3.0]),
            (20, [2.15, 3.35]),
            (28, [2.74, 4.75]),
            (28, [2.85, 6.7]),
            (28, [3.05, 7.56]),
        ],
    },
    Family {
        names: &["ETSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.65,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.19, 0.3],
        foot: [0.45, 0.75],
        lengths: &[(20, 6.5)],
        off: 0.1,
        standard: "MO-153",
        metal: &[(20, [3.0, 4.2])],
    },
    Family {
        names: &["HTSSOP"],
        more: "",
        across: "4.4",
        pitch: 0.5,
        body: [4.3, 4.5],
        span: [6.2, 6.6],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(38, 9.7)],
        off: 0.1,
        standard: "MO-153",
        metal: &[(38, [1.5, 3.3]), (38, [2.74, 4.75]), (38, [3.05, 6.65])],
    },
    Family {
        names: &["HTSSOP"],
        more: "",
        across: "6.1",
        pitch: 0.5,
        body: [6.0, 6.2],
        span: [7.9, 8.3],
        width: [0.17, 0.27],
        foot: [0.45, 0.75],
        lengths: &[(56, 14.0)],
        off: 0.1,
        standard: "MO-153",
        metal: &[(56, [3.61, 6.35])],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(8, [1.5, 1.8]), (8, [1.68, 1.88]), (8, [1.73, 1.85]), (8, [1.95, 2.15])],
    },
    Family {
        names: &["HVSSOP"],
        more: "",
        across: "3",
        pitch: 0.65,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.22, 0.38],
        foot: [0.4, 0.8],
        lengths: &[(8, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(8, [1.57, 1.89])],
    },
    Family {
        names: &["MSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(10, [1.68, 1.88]), (10, [1.73, 1.98])],
    },
    Family {
        names: &["HVSSOP"],
        more: "",
        across: "3",
        pitch: 0.5,
        body: [2.9, 3.1],
        span: [4.75, 5.05],
        width: [0.17, 0.27],
        foot: [0.4, 0.8],
        lengths: &[(10, 3.0)],
        off: 0.1,
        standard: "MO-187",
        metal: &[(10, [1.83, 1.89])],
    },
    Family {
        names: &["SOIC"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[
            (8, [2.29, 3.0]),
            (8, [2.41, 3.05]),
            (8, [2.41, 3.3]),
            (8, [2.41, 3.81]),
            (8, [2.514, 3.2]),
            (8, [2.62, 3.51]),
            (8, [2.71, 3.7]),
        ],
    },
    Family {
        names: &["HSOP"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[(8, [2.3, 2.3]), (8, [2.41, 3.1])],
    },
    Family {
        names: &["HTSOP"],
        more: "",
        across: "3.9",
        pitch: 1.27,
        body: [3.8, 4.0],
        span: [5.8, 6.2],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(8, 4.9)],
        off: 0.1,
        standard: "MS-012",
        metal: &[(8, [2.4, 3.2])],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "12.4",
        pitch: 0.5,
        body: [12.2, 12.6],
        span: [13.8, 14.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "14.4",
        pitch: 0.5,
        body: [14.2, 14.6],
        span: [15.8, 16.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0), (56, 14.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "16.4",
        pitch: 0.5,
        body: [16.2, 16.6],
        span: [17.8, 18.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0), (56, 14.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "18.4",
        pitch: 0.5,
        body: [18.2, 18.6],
        span: [19.8, 20.2],
        width: [0.17, 0.27],
        foot: [0.5, 0.7],
        lengths: &[(24, 6.0), (32, 8.0), (40, 10.0), (48, 12.0), (56, 14.0)],
        off: 0.1,
        standard: "MO-142",
        metal: &[],
    },
    Family {
        names: &["TSOP-II"],
        more: "",
        across: "10.16",
        pitch: 0.8,
        body: [10.06, 10.26],
        span: [11.56, 11.96],
        width: [0.25, 0.4],
        foot: [0.4, 0.6],
        lengths: &[(44, 18.41), (54, 22.2)],
        off: 0.1,
        standard: "MS-024",
        metal: &[],
    },
    // Its footprint in the sheet: pads from 2.5 to 3.75 mm from the middle, 0.9 mm wide.
    Family {
        names: &["SOP", "SSOP"],
        more: "",
        across: "4.4",
        pitch: 1.27,
        body: [4.2, 4.6],
        span: [6.3, 7.2],
        width: [0.3, 0.5],
        foot: [0.35, 0.65],
        lengths: &[(4, 2.6)],
        off: 0.3,
        standard: "Vishay VOS618A",
        metal: &[],
    },
    // Its footprint in the sheet: pads from 4.1 to 5.4 mm from the middle.
    Family {
        names: &["SOP"],
        more: "",
        across: "7.5",
        pitch: 2.54,
        body: [7.3, 7.7],
        span: [9.8, 10.5],
        width: [0.35, 0.55],
        foot: [0.3, 1.0],
        lengths: &[(4, 4.1)],
        off: 0.1,
        standard: "Vishay TCLT1000",
        metal: &[],
    },
    // Renesas has 7.5 to 8.0 mm from tip to tip, ROHM 7.8 mm.
    Family {
        names: &["SO"],
        more: "",
        across: "5.3",
        pitch: 1.27,
        body: [5.0, 5.6],
        span: [7.4, 8.2],
        width: [0.35, 0.51],
        foot: [0.5, 1.05],
        lengths: &[(14, 10.2), (16, 10.2), (20, 12.6), (24, 15.0)],
        off: 0.3,
        standard: "JEITA P-SOP14-5.5x10.06-1.27",
        metal: &[],
    },
    // The same for memories and older logic.
    Family {
        names: &["SOIC"],
        more: "",
        across: "5.3",
        pitch: 1.27,
        body: [5.13, 5.4],
        span: [7.4, 8.26],
        width: [0.35, 0.51],
        foot: [0.5, 1.05],
        lengths: &[(8, 5.3), (8, 6.2)],
        off: 0.3,
        standard: "JEITA P-SOP8-5.3",
        metal: &[],
    },
    // Another name for a wide SOIC.
    Family {
        names: &["SOP"],
        more: "",
        across: "7.5",
        pitch: 1.27,
        body: [7.4, 7.6],
        span: [10.0, 10.6],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(20, 12.8), (24, 15.4)],
        off: 0.1,
        standard: "MS-013",
        metal: &[],
    },
    // MS-013 AF, and long bodies with fewer leads (isolators).
    Family {
        names: &["SOIC"],
        more: "W",
        across: "7.5",
        pitch: 1.27,
        body: [7.4, 7.6],
        span: [10.0, 10.6],
        width: [0.31, 0.51],
        foot: [0.4, 1.27],
        lengths: &[(14, 9.0), (16, 12.8), (20, 15.4)],
        off: 0.1,
        standard: "MS-013",
        metal: &[],
    },
    // Memories. The leads are at the short sides.
    Family {
        names: &["TSOP-I"],
        more: "",
        across: "11.8",
        pitch: 0.5,
        body: [11.7, 11.9],
        span: [13.2, 13.6],
        width: [0.16, 0.27],
        foot: [0.3, 0.7],
        lengths: &[(32, 8.0)],
        off: 0.1,
        standard: "ISSI IS61C1024AL",
        metal: &[],
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for family in &FAMILIES {
        for &(leads, long) in family.lengths {
            for name in family.names {
                if family.metal.is_empty() {
                    out.extend(family.files(name, leads, long, None));
                }
                for (_, metal) in family.metal.iter().filter(|(n, _)| *n == leads) {
                    out.extend(family.files(name, leads, long, Some(*metal)));
                }
            }
        }
    }
    out
}

impl Family {
    /// One, or two if vias can stand in the metal.
    fn files(
        &self,
        first: &str,
        leads: u32,
        long: f64,
        metal: Option<[f64; 2]>,
    ) -> Vec<(String, String)> {
        // Names have one digit after the point and are rounded up, but for SO-14.
        let told = if ["SO", "TSOP-II"].contains(&first) {
            long
        } else {
            (long * 10.0 - 1e-6).ceil() / 10.0
        };
        // The one of memories is named the other way round.
        let size_of = match (first, leads) {
            ("TSOP-II", 54) => format!("_{told}x{}mm_P{}mm", self.across, self.pitch),
            _ => format!("_{}x{told}mm_P{}mm", self.across, self.pitch),
        };
        let name = match metal {
            Some([x, y]) => format!("{first}-{leads}{}-1EP{size_of}_EP{x}x{y}mm", self.more),
            None => format!("{first}-{leads}{}{size_of}", self.more),
        };
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        let package = Package::GullWing {
            name: first.to_owned(),
            body: [size(self.body), Size::within(long, self.off)],
            span: [size(self.span), Size::default()],
            lead_length: size(self.foot),
            lead_width: size(self.width),
            pitch: self.pitch,
            pins: Pins { rows: leads / 2, ..Pins::default() },
            middle: metal.map(|m| m.map(Size::exact)),
            is_flat: false,
            first: None,
        };
        let made = package.footprint(Density::Nominal).expect("the sizes above are those of chips");
        let below = metal.map_or(String::new(), |[x, y]| format!(", metal of {x} x {y} mm below"));
        let about = format!(
            "{first}, {leads} leads, {} x {long} mm, pitch {} mm{below}, {}{}, pads by IPC-7351B",
            self.across,
            self.pitch,
            if self.standard.starts_with('M') { "JEDEC " } else { "" },
            self.standard
        );
        // A QSOP is an SSOP of the same size, and only that one always has a body. Metal below does not
        // show, so those chips look like the ones without it.
        let family = match first {
            "QSOP" => "SSOP",
            "HTSSOP" | "ETSSOP" => "TSSOP",
            "HVSSOP" => "MSOP",
            "HSOP" | "HTSOP" => "SOIC",
            other => other,
        };
        let body = format!("{family}-{leads}{}{size_of}", self.more);
        // There is no 3D file for these, so the program draws a body by their size.
        let lacks = self.pitch == 0.4 && leads <= 20
            || (first, self.across) == ("SO", "5.3")
            || (first, self.across) == ("SOP", "7.5")
            || (first, leads) == ("SSOP", 4);
        let model = match lacks {
            true => String::new(),
            false => format!(
                "(model \"${{KICAD10_3DMODEL_DIR}}/Package_SO.3dshapes/{body}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            ),
        };
        let text = narrow(&made.text, leads, ((self.pitch - 0.2) * 20.0 + 1e-6).floor() / 20.0);
        let write = |text: &str, name: String, about: &str| {
            let text = renamed(text, [&made.name, &name], [&made.description, about], &model);
            (name, text)
        };
        let mut out = vec![write(&text, name.clone(), &about)];
        if let Some(text) = metal.and_then(|m| crate::vias::with(&text, leads + 1, m)) {
            out.push(write(&text, name + "_ThermalVias", &format!("{about}, vias for its heat")));
        }
        out
    }
}

/// Pads of leads no wider than this, so that at least 0.2 mm stays free between them.
fn narrow(text: &str, leads: u32, most: f64) -> String {
    let mut parts = text.split("(pad ");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for pad in parts {
        out.push_str("(pad ");
        let number = pad.split('"').nth(1).and_then(|n| n.parse().ok());
        if !number.is_some_and(|n: u32| n <= leads) {
            // The metal below, and its openings for paste.
            out.push_str(pad);
            continue;
        }
        let size = pad.find("(size ").expect("each pad has a size") + 6;
        let end = size + pad[size..].find(')').expect("it is closed");
        let (long, wide) = pad[size..end].split_once(' ').expect("two numbers");
        let wide = wide.parse::<f64>().expect("a number").min(most);
        out.push_str(&format!("{}{long} {}{}", &pad[..size], crate::draw::mm(wide), &pad[end..]));
    }
    out
}
