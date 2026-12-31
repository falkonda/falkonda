//! Relays with pins through the board. The first pin of the coil is at the origin, and the body lies
//! around it as the makers' sheets have it. All views are from above: some sheets show the copper side.

use crate::plug::{Pad, Plug};

type Pin = (&'static str, f64, f64);

struct Relay {
    /// What the name has after "Relay_", and what people call it.
    name: &'static str,
    about: &'static str,
    corner: [f64; 2],
    body: [f64; 2],
    /// Number, and place across and down.
    pins: &'static [Pin],
    /// The hole of the coil's pins, and of the others.
    holes: [f64; 2],
    has_model: bool,
}

/// Rows of the usual relay for the mains: the coil at one end, the contacts at the other. Steps of 5 mm
/// carry more than those of 3.5 mm.
const FINDER_31: &[Pin] =
    &[("A1", 0.0, 0.0), ("A2", 0.0, 7.5), ("11", 20.0, 0.0), ("12", 16.5, 7.5), ("14", 23.5, 7.5)];
const FINDER_51: &[Pin] =
    &[("A1", 0.0, 0.0), ("A2", 0.0, 7.5), ("11", 20.0, 0.0), ("12", 15.0, 7.5), ("14", 25.0, 7.5)];
const FINDER_52: &[Pin] = &[
    ("A1", 0.0, 0.0),
    ("A2", 0.0, 7.5),
    ("11", 20.0, 0.0),
    ("12", 15.0, 0.0),
    ("14", 25.0, 0.0),
    ("21", 20.0, 7.5),
    ("22", 15.0, 7.5),
    ("24", 25.0, 7.5),
];
/// Slim ones of 5 mm: all pins in one row.
const FINDER_34: &[Pin] = &[
    ("A1", 0.0, 0.0),
    ("A2", -3.75, 0.0),
    ("11", 16.25, 0.0),
    ("12", 11.25, 0.0),
    ("14", 21.25, 0.0),
];
/// Relays for signals: places as in a DIP, two rows.
const SIGNAL: &[Pin] = &[
    ("1", 0.0, 0.0),
    ("3", 0.0, 5.08),
    ("4", 0.0, 7.62),
    ("5", 0.0, 10.16),
    ("8", 5.08, 10.16),
    ("9", 5.08, 7.62),
    ("10", 5.08, 5.08),
    ("12", 5.08, 0.0),
];
/// With a second coil at the far end.
const SIGNAL_TWO: &[Pin] = &[
    ("1", 0.0, 0.0),
    ("3", 0.0, 5.08),
    ("4", 0.0, 7.62),
    ("5", 0.0, 10.16),
    ("6", 0.0, 12.7),
    ("7", 5.08, 12.7),
    ("8", 5.08, 10.16),
    ("9", 5.08, 7.62),
    ("10", 5.08, 5.08),
    ("12", 5.08, 0.0),
];

const OPENS: &str = "one contact that closes";
const CHANGES: &str = "one change-over contact";
const TWO_CHANGE: &str = "two change-over contacts";

const RELAYS: &[(Relay, &str)] = &[
    (
        Relay {
            name: "DPDT_Hongfa_HF115F-2Z-x4",
            about: "Hongfa HF115F-2Z",
            corner: [-2.6, -2.57],
            body: [29.0, 12.7],
            pins: &[
                ("A1", 0.0, 0.0),
                ("A2", 0.0, 7.56),
                ("11", 20.16, 0.0),
                ("12", 15.12, 0.0),
                ("14", 25.2, 0.0),
                ("21", 20.16, 7.56),
                ("22", 15.12, 7.56),
                ("24", 25.2, 7.56),
            ],
            holes: [1.3, 1.3],
            has_model: true,
        },
        TWO_CHANGE,
    ),
    (
        Relay {
            name: "SPDT_Omron-G5LE-1",
            about: "Omron G5LE-1",
            corner: [-8.25, -2.55],
            body: [16.5, 22.5],
            pins: &[
                ("1", 0.0, 0.0),
                ("2", -6.0, 2.0),
                ("3", -6.0, 14.2),
                ("4", 6.0, 14.2),
                ("5", 6.0, 2.0),
            ],
            holes: [1.3, 1.3],
            has_model: true,
        },
        CHANGES,
    ),
    (finder("SPDT_Finder_40.31", "Finder 40.31", FINDER_31, true), CHANGES),
    (finder("SPDT_Finder_40.51", "Finder 40.51", FINDER_51, true), CHANGES),
    (finder("DPDT_Finder_40.52", "Finder 40.52", FINDER_52, true), TWO_CHANGE),
    (
        finder("SPDT_Finder_40.61", "Finder 40.61", FINDER_52, false),
        "one strong change-over contact",
    ),
    (
        Relay {
            name: "SPDT_Finder_34.51_Vertical",
            about: "Finder 34.51, upright",
            corner: [-4.85, -1.2],
            body: [28.0, 5.0],
            pins: FINDER_34,
            holes: [1.0, 1.3],
            has_model: true,
        },
        CHANGES,
    ),
    (
        Relay {
            name: "SPDT_Finder_34.51_Horizontal",
            about: "Finder 34.51, lying",
            corner: [-4.85, -15.6],
            body: [28.0, 15.0],
            pins: FINDER_34,
            holes: [1.0, 1.3],
            has_model: true,
        },
        CHANGES,
    ),
    (
        Relay {
            name: "DPDT_Omron_G5V-2",
            about: "Omron G5V-2",
            corner: [-1.14, -1.3],
            body: [9.9, 20.3],
            pins: &[
                ("1", 0.0, 0.0),
                ("4", 0.0, 7.62),
                ("6", 0.0, 12.7),
                ("8", 0.0, 17.78),
                ("9", 7.62, 17.78),
                ("11", 7.62, 12.7),
                ("13", 7.62, 7.62),
                ("16", 7.62, 0.0),
            ],
            holes: [1.0, 1.0],
            has_model: true,
        },
        TWO_CHANGE,
    ),
    (signal("DPDT_Omron_G6S-2", "Omron G6S-2", [7.3, 14.8], 1.0, SIGNAL), TWO_CHANGE),
    (signal("DPDT_Omron_G6SK-2", "Omron G6SK-2", [7.3, 14.8], 1.0, SIGNAL_TWO), LATCHES),
    (signal("DPDT_Kemet_EC2_NU", "Kemet EC2 NU", [7.5, 15.0], 0.8, SIGNAL), TWO_CHANGE),
    (signal("DPDT_Kemet_EC2_NU_DoubleCoil", "Kemet EC2 NU", [7.5, 15.0], 0.8, SIGNAL_TWO), LATCHES),
    (
        Relay {
            name: "SPST-NO_Fujitsu_FTR-LYAA005x_FormA_Vertical",
            about: "Fujitsu FTR-LYAA, upright",
            corner: [-0.7, -1.2],
            body: [28.0, 5.0],
            pins: &[("A1", 0.0, 0.0), ("A2", 3.78, 0.0), ("13", 20.16, 0.0), ("14", 25.2, 0.0)],
            holes: [1.0, 1.3],
            has_model: false,
        },
        OPENS,
    ),
    (
        Relay {
            name: "SPDT_Fujitsu_FTR-LYCA005x_FormC_Vertical",
            about: "Fujitsu FTR-LYCA, upright",
            corner: [-0.7, -1.2],
            body: [28.0, 5.0],
            pins: &[
                ("A1", 0.0, 0.0),
                ("A2", 3.78, 0.0),
                ("11", 20.16, 0.0),
                ("12", 15.12, 0.0),
                ("14", 25.2, 0.0),
            ],
            holes: [1.0, 1.3],
            has_model: false,
        },
        CHANGES,
    ),
    (
        fujitsu(
            "DPST_Fujitsu_FTR-F1A",
            "Fujitsu FTR-F1A",
            &[
                ("1", 0.0, 0.0),
                ("2", 0.0, 5.0),
                ("4", 0.0, 25.0),
                ("5", 7.5, 25.0),
                ("7", 7.5, 5.0),
                ("8", 7.5, 0.0),
            ],
        ),
        "two contacts that close",
    ),
    (
        fujitsu(
            "DPDT_Fujitsu_FTR-F1C",
            "Fujitsu FTR-F1C",
            &[
                ("1", 0.0, 0.0),
                ("2", 0.0, 5.0),
                ("3", 0.0, 10.0),
                ("4", 0.0, 25.0),
                ("5", 7.5, 25.0),
                ("6", 7.5, 10.0),
                ("7", 7.5, 5.0),
                ("8", 7.5, 0.0),
            ],
        ),
        TWO_CHANGE,
    ),
    (
        omron_power(
            "SPDT_Omron_G2RL-1",
            "Omron G2RL-1",
            &[
                ("A1", 0.0, 0.0),
                ("A2", 7.5, 0.0),
                ("11", 7.5, 20.0),
                ("12", 0.0, 16.5),
                ("14", 0.0, 23.5),
            ],
        ),
        CHANGES,
    ),
    (
        omron_power(
            "SPST_Omron_G2RL-1A",
            "Omron G2RL-1A",
            &[("A1", 0.0, 0.0), ("A2", 7.5, 0.0), ("13", 7.5, 20.0), ("14", 0.0, 23.5)],
        ),
        OPENS,
    ),
    // 2.4 mm from the last pin to the end, at the one with two contacts 1.3 mm.
    (
        panasonic(
            "SPST_Panasonic_JW1_FormA",
            "Panasonic JW1, form A",
            [-2.7, -10.2],
            &[("1", 0.0, 0.0), ("4", 23.5, 0.0), ("6", 20.0, -7.6), ("8", 0.0, -7.6)],
        ),
        OPENS,
    ),
    (
        panasonic(
            "SPDT_Panasonic_JW1_FormC",
            "Panasonic JW1, form C",
            [-2.7, -10.2],
            &[
                ("1", 0.0, 0.0),
                ("2", 16.5, 0.0),
                ("4", 23.5, 0.0),
                ("6", 20.0, -7.6),
                ("8", 0.0, -7.6),
            ],
        ),
        CHANGES,
    ),
    (
        panasonic(
            "DPDT_Panasonic_JW2",
            "Panasonic JW2",
            [-2.3, -10.15],
            &[
                ("1", 0.0, 0.0),
                ("2", 15.0, 0.0),
                ("3", 20.0, 0.0),
                ("4", 25.0, 0.0),
                ("5", 25.0, -7.5),
                ("6", 20.0, -7.5),
                ("7", 15.0, -7.5),
                ("8", 0.0, -7.5),
            ],
        ),
        TWO_CHANGE,
    ),
];

const LATCHES: &str = "two change-over contacts, two coils, keeps its state";

/// Finder has 29 by 12.4 mm for all of the 40 series.
const fn finder(
    name: &'static str,
    about: &'static str,
    pins: &'static [Pin],
    has_model: bool,
) -> Relay {
    Relay {
        name,
        about,
        corner: [-2.5, -2.45],
        body: [29.0, 12.4],
        pins,
        holes: [1.5, 1.5],
        has_model,
    }
}

const fn signal(
    name: &'static str,
    about: &'static str,
    body: [f64; 2],
    hole: f64,
    pins: &'static [Pin],
) -> Relay {
    let corner = [-(body[0] - 5.08) / 2.0, -1.05];
    Relay { name, about, corner, body, pins, holes: [hole, hole], has_model: true }
}

const fn fujitsu(name: &'static str, about: &'static str, pins: &'static [Pin]) -> Relay {
    let (corner, body) = ([-2.65, -2.0], [12.8, 29.0]);
    Relay { name, about, corner, body, pins, holes: [1.3, 1.3], has_model: true }
}

const fn omron_power(name: &'static str, about: &'static str, pins: &'static [Pin]) -> Relay {
    let (corner, body) = ([-2.5, -2.3], [12.5, 28.8]);
    Relay { name, about, corner, body, pins, holes: [1.3, 1.3], has_model: false }
}

const fn panasonic(
    name: &'static str,
    about: &'static str,
    corner: [f64; 2],
    pins: &'static [Pin],
) -> Relay {
    Relay { name, about, corner, body: [28.6, 12.8], pins, holes: [1.3, 1.3], has_model: true }
}

pub(crate) fn all() -> Vec<(String, String)> {
    RELAYS.iter().map(|(relay, contacts)| relay.plug(contacts).file()).collect()
}

impl Relay {
    fn plug(&self, contacts: &str) -> Plug {
        let [x, y] = self.corner;
        let pad = |&(number, x, y): &Pin| {
            let near = self.pins.iter().map(|p| (p.1 - x).hypot(p.2 - y)).filter(|d| *d > 0.0);
            let is_coil = number.starts_with('A');
            let hole = self.holes[usize::from(!is_coil)];
            // As much copper as the way to the next pin allows, for the voltage of the mains.
            let size = (hole + 1.2).min(near.fold(9.0, f64::min) - 1.0).min(hole * 2.0);
            Pad { number: number.into(), at: (x, y), size: (size, size), hole: Some(hole) }
        };
        Plug {
            library: "Relay_THT",
            name: format!("Relay_{}", self.name),
            about: format!(
                "Relay, {}, {contacts}, {} x {} mm",
                self.about, self.body[0], self.body[1]
            ),
            tags: "relay",
            body: [(x, y), (x + self.body[0], y + self.body[1])],
            pads: self.pins.iter().map(pad).collect(),
            has_model: self.has_model,
            key: 0.0,
        }
    }
}
