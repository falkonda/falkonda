//! DC/DC converters as blocks. Pin 1 is at the origin, and the body lies around it as the makers'
//! sheets have it. Each entry has the numbers of its sheet: what is left over at the sides is the
//! length of the body less its pins.

use crate::plug::{Pad, Plug, ring};

struct Block {
    /// The maker as KiCad writes it, and as people do.
    maker: [&'static str; 2],
    /// What the name has after the maker, and what the part is called.
    kinds: &'static [&'static str],
    /// The first corner of the body from pin 1, and its size.
    corner: [f64; 2],
    body: [f64; 2],
    /// Number, and place across and down.
    pins: &'static [(&'static str, f64, f64)],
    hole: f64,
    has_model: bool,
}

const TRACO: [&str; 2] = ["TRACO_", "Traco Power"];
const XP: [&str; 2] = ["XP_POWER-", "XP Power"];
const MURATA: [&str; 2] = ["Murata_", "Murata"];
const RECOM: [&str; 2] = ["RECOM_", "Recom"];

/// Pins in a row away from pin 1, by how many steps of 2.54 mm.
const FOUR: &[(&str, f64, f64)] =
    &[("1", 0.0, 0.0), ("2", 0.0, 2.54), ("3", 0.0, 5.08), ("4", 0.0, 7.62)];
const THREE: &[(&str, f64, f64)] = &[("1", 0.0, 0.0), ("2", 0.0, 2.54), ("3", 0.0, 5.08)];
/// Of six or seven places in a row, the ones that have a pin. A single voltage has no middle.
const SIX_SINGLE: &[(&str, f64, f64)] =
    &[("1", 0.0, 0.0), ("2", 0.0, 2.54), ("4", 0.0, 7.62), ("6", 0.0, 12.7)];
const SIX_DUAL: &[(&str, f64, f64)] =
    &[("1", 0.0, 0.0), ("2", 0.0, 2.54), ("4", 0.0, 7.62), ("5", 0.0, 10.16), ("6", 0.0, 12.7)];
const SEVEN_SINGLE: &[(&str, f64, f64)] =
    &[("1", 0.0, 0.0), ("2", 0.0, 2.54), ("5", 0.0, 10.16), ("7", 0.0, 15.24)];
const SEVEN_DUAL: &[(&str, f64, f64)] =
    &[("1", 0.0, 0.0), ("2", 0.0, 2.54), ("5", 0.0, 10.16), ("6", 0.0, 12.7), ("7", 0.0, 15.24)];
/// The same rows across.
const EIGHT_ACROSS: &[(&str, f64, f64)] = &[
    ("1", 0.0, 0.0),
    ("2", 2.54, 0.0),
    ("3", 5.08, 0.0),
    ("5", 10.16, 0.0),
    ("6", 12.7, 0.0),
    ("7", 15.24, 0.0),
    ("8", 17.78, 0.0),
];
/// Cases of one inch, or one by two: the places of the pins are those of the whole trade.
const INCH_SINGLE: &[(&str, f64, f64)] =
    &[("1", 0.0, 0.0), ("2", 5.08, 0.0), ("3", -7.62, 20.32), ("5", 12.7, 20.32)];
const INCH_DUAL: &[(&str, f64, f64)] = &[
    ("1", 0.0, 0.0),
    ("2", 5.08, 0.0),
    ("3", -7.62, 20.32),
    ("4", 2.54, 20.32),
    ("5", 12.7, 20.32),
];

/// Two rows of three that stand a little apart from each other, along cases of one inch.
const fn rail(far: f64) -> [(&'static str, f64, f64); 6] {
    [
        ("1", 0.0, 0.0),
        ("2", 5.08, 0.0),
        ("3", 15.24, 0.0),
        ("4", -2.54, far),
        ("5", 7.62, far),
        ("6", 17.78, far),
    ]
}

/// The places of a DIP, of which few have a pin.
const DIP: &[(&str, f64, f64)] = &[
    ("1", 0.0, 0.0),
    ("2", 0.0, 15.24),
    ("3", 7.62, 0.0),
    ("4", 7.62, 7.62),
    ("5", 7.62, 12.7),
    ("6", 7.62, 15.24),
];
const TO_220: &[(&str, f64, f64)] = &[("1", 0.0, 0.0), ("2", 2.54, 0.0), ("3", 5.08, 0.0)];

const fn traco(
    kinds: &'static [&'static str],
    corner: [f64; 2],
    body: [f64; 2],
    pins: &'static [(&'static str, f64, f64)],
) -> Block {
    Block { maker: TRACO, kinds, corner, body, pins, hole: 1.0, has_model: false }
}

const BLOCKS: &[Block] = &[
    // Pins of 0.5 by 0.25 mm.
    Block { has_model: true, ..traco(&["TSR-1"], [-3.3, -5.5], [11.7, 7.5], TO_220) },
    // Pins of 0.7 by 0.25 mm.
    Block { hole: 1.2, ..traco(&["TSR0.5-24xx_TSR0.5-24xxx"], [-2.0, -3.2], [7.55, 11.5], THREE) },
    traco(&["TSR1-xxxxE"], [-2.05, -3.26], [7.5, 11.6], THREE),
    Block {
        has_model: true,
        ..traco(
            &["TMR-1-xxxx_Single"],
            [-2.15, -2.5],
            [17.0, 7.62],
            &[("1", 0.0, 0.0), ("2", 2.54, 0.0), ("4", 7.62, 0.0), ("6", 12.7, 0.0)],
        )
    },
    Block {
        has_model: true,
        ..traco(
            &["TMR-1-xxxx_Dual"],
            [-2.15, -2.5],
            [17.0, 7.62],
            &[
                ("1", 0.0, 0.0),
                ("2", 2.54, 0.0),
                ("4", 7.62, 0.0),
                ("5", 10.16, 0.0),
                ("6", 12.7, 0.0),
            ],
        )
    },
    traco(&["TMR4-xxxxWI"], [-2.0, -2.7], [21.8, 9.3], EIGHT_ACROSS),
    Block { hole: 1.1, ..traco(&["TMR8-xxxxWI"], [-2.0, -2.5], [21.8, 9.6], EIGHT_ACROSS) },
    // One case for 5 and 12 V, a thicker one for more.
    traco(&["TMV-051xS_121xS_Single"], [-4.8, -2.1], [6.1, 19.5], SEVEN_SINGLE),
    traco(&["TMV-051xD_121xD_Dual"], [-4.8, -2.1], [6.1, 19.5], SEVEN_DUAL),
    traco(&["TMV-241xS_Single"], [-5.8, -2.1], [7.1, 19.5], SEVEN_SINGLE),
    traco(&["TMV-241xD_Dual"], [-5.8, -2.1], [7.1, 19.5], SEVEN_DUAL),
    traco(&["TMA-05xxS_12xxS_Single"], [-4.8, -2.1], [6.1, 19.5], SIX_SINGLE),
    traco(&["TMA-05xxD_12xxD_Dual"], [-4.8, -2.1], [6.1, 19.5], SIX_DUAL),
    traco(&["TMA-15xxS_24xxS_Single"], [-5.8, -2.1], [7.1, 19.5], SIX_SINGLE),
    traco(&["TMA-15xxD_24xxD_Dual"], [-5.8, -2.1], [7.1, 19.5], SIX_DUAL),
    traco(&["TEA1-xxxx"], [-0.9, -2.03], [6.0, 11.68], FOUR),
    traco(&["TBA1-xxxx"], [-1.35, -2.03], [6.0, 11.68], FOUR),
    traco(&["TBA2-xxxx_Single"], [-6.15, -2.4], [7.6, 19.55], SIX_SINGLE),
    traco(&["TBA2-xxxx_Dual"], [-6.15, -2.4], [7.6, 19.55], SIX_DUAL),
    traco(
        &["TRN3-xx1x_Single"],
        [-3.7, -1.6],
        [7.7, 11.9],
        &[("1", 0.0, 0.0), ("2", 0.0, 2.0), ("3", 0.0, 4.8), ("5", 0.0, 8.8)],
    ),
    traco(
        &["TRN3-xx2x_Dual"],
        [-3.7, -1.6],
        [7.7, 11.9],
        &[("1", 0.0, 0.0), ("2", 0.0, 2.0), ("3", 0.0, 4.8), ("4", 0.0, 6.8), ("5", 0.0, 8.8)],
    ),
    // Round pins of 1 mm.
    Block {
        hole: 1.5,
        has_model: true,
        ..traco(&["TEN10-xxxx", "TEN10-xxxx_Single"], [-10.16, -15.24], [25.4, 50.8], INCH_SINGLE)
    },
    Block {
        hole: 1.5,
        has_model: true,
        ..traco(&["TEN10-xxxx_Dual"], [-10.16, -15.24], [25.4, 50.8], INCH_DUAL)
    },
    Block {
        hole: 1.4,
        ..traco(
            &["THL30-xxxxWI"],
            [-10.16, -2.54],
            [25.4, 25.4],
            &[
                ("1", 0.0, 0.0),
                ("2", 5.08, 0.0),
                ("3", -7.62, 20.32),
                ("4", 2.54, 20.32),
                ("5", 12.7, 20.32),
                ("6", 12.7, 0.0),
            ],
        )
    },
    Block {
        hole: 1.5,
        ..traco(
            &["THN20-xxxxUIR"],
            [-2.54, -2.54],
            [25.4, 25.4],
            &[
                ("1", 0.0, 0.0),
                ("2", 7.62, 0.0),
                ("3", 12.7, 0.0),
                ("4", 20.32, 0.0),
                ("5", 0.0, 20.32),
                ("6", 10.16, 20.32),
                ("7", 20.32, 20.32),
            ],
        )
    },
    traco(&["TBA1-xxxxE_Single"], [-4.65, -2.4], [6.0, 19.5], SIX_SINGLE),
    traco(&["TBA1-xxxxE_Dual"], [-4.65, -2.4], [6.0, 19.5], SIX_DUAL),
    traco(&["TEA1-xxxxE"], [-5.1, -2.4], [6.0, 19.5], SIX_SINGLE),
    Block { hole: 1.5, ..traco(&["TEN20-110xxWIRH"], [-5.08, -2.54], [25.4, 40.64], &rail(35.56)) },
    Block { hole: 1.5, ..traco(&["TEN40-110xxWIRH"], [-5.08, -2.54], [25.4, 50.8], &rail(45.72)) },
    Block {
        maker: RECOM,
        has_model: true,
        ..traco(&["R-78E-0.5"], [-3.21, -6.5], [11.6, 8.5], TO_220)
    },
    // Pins of 0.64 by 0.64 mm.
    Block {
        maker: RECOM,
        hole: 1.2,
        has_model: true,
        ..traco(&["R-78B-2.0"], [-3.21, -2.0], [11.5, 8.5], TO_220)
    },
    Block {
        maker: MURATA,
        has_model: true,
        ..traco(&["OKI-78SR_Vertical"], [-2.66, -5.34], [10.4, 8.64], TO_220)
    },
    Block {
        maker: MURATA,
        has_model: true,
        ..traco(&["OKI-78SR_Horizontal"], [-2.66, -1.27], [10.4, 16.5], TO_220)
    },
    Block {
        maker: XP,
        hole: 0.85,
        has_model: true,
        ..traco(&["IHxxxxD"], [-1.27, -2.54], [10.16, 20.32], DIP)
    },
    Block {
        maker: XP,
        hole: 0.85,
        has_model: true,
        ..traco(
            &["IHxxxxS"],
            [-5.95, -2.29],
            [7.2, 19.5],
            &[
                ("1", 0.0, 0.0),
                ("2", 0.0, 2.54),
                ("4", 0.0, 7.62),
                ("5", 0.0, 10.16),
                ("6", 0.0, 12.7),
            ],
        )
    },
    Block {
        maker: XP,
        hole: 0.85,
        has_model: true,
        ..traco(
            &["ITQxxxxS-H"],
            [-6.0, -2.035],
            [9.2, 21.85],
            &[
                ("1", 0.0, 0.0),
                ("2", 0.0, 2.54),
                ("3", 0.0, 5.08),
                ("6", 0.0, 12.7),
                ("7", 0.0, 15.24),
                ("8", 0.0, 17.78),
            ],
        )
    },
    Block {
        maker: XP,
        hole: 0.85,
        has_model: true,
        ..traco(
            &["ITXxxxxSA"],
            [-6.0, -2.035],
            [9.2, 21.85],
            &[
                ("1", 0.0, 0.0),
                ("2", 0.0, 2.54),
                ("6", 0.0, 12.7),
                ("7", 0.0, 15.24),
                ("8", 0.0, 17.78),
            ],
        )
    },
    Block {
        maker: ["XP_POWER_", "XP Power"],
        hole: 0.91,
        has_model: true,
        ..traco(
            &["JTExxxxDxx"],
            [-2.54, -4.445],
            [20.32, 31.75],
            &[
                ("2", 0.0, 0.0),
                ("3", 0.0, 2.54),
                ("9", 0.0, 17.78),
                ("11", 0.0, 22.86),
                ("14", 15.24, 22.86),
                ("16", 15.24, 17.78),
                ("22", 15.24, 2.54),
                ("23", 15.24, 0.0),
            ],
        )
    },
    // Holes as the makers want them. The case of the first stands 2.5 mm out at both ends.
    Block {
        maker: XP,
        kinds: &["IAxxxxD", "IA48xxD"],
        corner: [-1.24, -2.53],
        body: [10.1, 20.3],
        pins: DIP,
        hole: 0.85,
        has_model: true,
    },
    Block {
        maker: MURATA,
        kinds: &["MEE1SxxxxSC"],
        corner: [-1.13, -2.08],
        body: [6.1, 11.53],
        pins: FOUR,
        hole: 1.075,
        has_model: false,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out: Vec<_> =
        BLOCKS.iter().flat_map(|b| b.kinds.iter().map(|kind| b.plug(kind).file())).collect();
    out.push(isu02());
    out
}

impl Block {
    fn plug(&self, kind: &str) -> Plug {
        let [x, y] = self.corner;
        let size = ring(self.hole, 2.54);
        let pad = |&(number, x, y): &(&str, f64, f64)| {
            let row = self.pins.iter().map(|p| (p.1 - x).hypot(p.2 - y)).filter(|d| *d > 0.0);
            // Those far apart get more copper.
            let size = if row.fold(9.0, f64::min) > 3.0 { self.hole + 1.0 } else { size };
            Pad { number: number.into(), at: (x, y), size: (size, size), hole: Some(self.hole) }
        };
        let outputs = match kind.rsplit('_').next() {
            Some("Single") => ", one output",
            Some("Dual") => ", two outputs",
            Some("Vertical") => ", upright",
            Some("Horizontal") => ", lying",
            _ => "",
        };
        let mut series = kind;
        for end in ["_Single", "_Dual", "_Vertical", "_Horizontal"] {
            series = series.trim_end_matches(end);
        }
        let series = series.replace('_', ", ");
        Plug {
            library: "Converter_DCDC",
            name: match kind.starts_with("OKI") {
                true => format!("Converter_DCDC_{}{kind}", self.maker[0]),
                false => format!("Converter_DCDC_{}{kind}_THT", self.maker[0]),
            },
            about: format!(
                "DC/DC converter, {} {series}{outputs}, {} x {} mm",
                self.maker[1], self.body[0], self.body[1]
            ),
            tags: "dc-dc converter module",
            body: [(x, y), (x + self.body[0], y + self.body[1])],
            pads: self.pins.iter().map(pad).collect(),
            has_model: self.has_model,
            key: 0.0,
        }
    }
}

/// The one that lies on the board, with the pads of its sheet.
fn isu02() -> (String, String) {
    let pad = |(number, x, y): (&str, f64, f64)| Pad {
        number: number.into(),
        at: (x, y),
        size: (2.45, 1.6),
        hole: None,
    };
    let (x, y, inner) = (8.075, 7.62, 5.08);
    let places = [
        ("1", -x, -y),
        ("2", -x, -inner),
        ("6", -x, inner),
        ("7", -x, y),
        ("8", x, y),
        ("9", x, inner),
        ("14", x, -y),
    ];
    let plug = Plug {
        library: "Converter_DCDC",
        name: "Converter_DCDC_XP_POWER-ISU02_SMD".into(),
        about: "DC/DC converter that lies on the board, XP Power ISU02, 14.9 x 19 mm".into(),
        tags: "dc-dc converter module",
        body: [(-7.45, -9.5), (7.45, 9.5)],
        pads: places.map(pad).into(),
        has_model: true,
        key: 0.0,
    };
    let (name, text) = plug.file();
    // KiCad's body has another name.
    let text =
        text.replace(&format!("{name}.step"), "Converter_DCDC_XP_POWER_ISU02-Series_SMD.step");
    (name, text)
}
