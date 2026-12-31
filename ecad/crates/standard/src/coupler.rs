//! Couplers with light inside, and others, whose makers tell the pads in numbers: Toshiba in its catalogue of photocouplers
//! (May 2015, land patterns), Broadcom in the sheets of ACPL-P341, W341, H342 and K342. The leads there are
//! 0.4 mm wide, and all pads are wider than those by IPC. Also Broadcom's ACNT-H50L, Vishay's VOR1142B4, and
//! VSO40 of NXP, which tells them the same way.

use crate::plug::{Pad, Plug};

struct Coupler {
    name: &'static str,
    about: &'static str,
    /// Across, from lead to lead, and along.
    body: [f64; 2],
    /// Places at each side, and the leads that are not there.
    rows: u32,
    missing: &'static [u32],
    /// How long a pad is, how wide, and how far apart the middles of the two rows are.
    pads: [f64; 3],
    pitch: f64,
}

/// Broadcom tells the length over both rows.
const fn over(all: f64, long: f64) -> [f64; 3] {
    [long, 0.76, all - long]
}

const TOSHIBA: [f64; 3] = [1.2, 0.8, 6.3];

const COUPLERS: [Coupler; 11] = [
    Coupler {
        name: "SO-5-6_4.55x3.7mm_P1.27mm",
        about: "SO6 of Toshiba, 5 leads in 6 places",
        body: [4.55, 3.7],
        rows: 3,
        missing: &[2],
        pads: TOSHIBA,
        pitch: 1.27,
    },
    Coupler {
        name: "Toshiba_SOIC-4-6_4.4x3.6mm_P1.27mm",
        about: "MFSOP6 of Toshiba, 4 leads in 6 places",
        body: [4.4, 3.6],
        rows: 3,
        missing: &[2, 5],
        pads: TOSHIBA,
        pitch: 1.27,
    },
    Coupler {
        name: "Toshiba_SOIC-5-6_4.4x3.6mm_P1.27mm",
        about: "MFSOP6 of Toshiba, 5 leads in 6 places",
        body: [4.4, 3.6],
        rows: 3,
        missing: &[2],
        pads: TOSHIBA,
        pitch: 1.27,
    },
    Coupler {
        name: "SO-6L_10x3.84mm_P1.27mm",
        about: "SO6L of Toshiba, 6 leads, 10 mm from tip to tip",
        body: [7.5, 3.84],
        rows: 3,
        missing: &[],
        pads: [1.3, 0.8, 9.5],
        pitch: 1.27,
    },
    Coupler {
        name: "SSO-6_6.8x4.6mm_P1.27mm_Clearance7mm",
        about: "Stretched SO-6 of Broadcom, 6 leads, 7 mm of air",
        body: [6.807, 4.58],
        rows: 3,
        missing: &[],
        pads: over(10.7, 2.16),
        pitch: 1.27,
    },
    Coupler {
        name: "SSO-6_6.8x4.6mm_P1.27mm_Clearance8mm",
        about: "Stretched SO-6 of Broadcom, 6 leads, 8 mm of air",
        body: [6.807, 4.58],
        rows: 3,
        missing: &[],
        pads: over(12.65, 1.905),
        pitch: 1.27,
    },
    Coupler {
        name: "SSO-8_6.8x5.9mm_P1.27mm_Clearance7mm",
        about: "Stretched SO-8 of Broadcom, 8 leads, 7 mm of air",
        body: [6.807, 5.85],
        rows: 4,
        missing: &[],
        pads: over(10.7, 2.16),
        pitch: 1.27,
    },
    Coupler {
        name: "SSO-8_6.8x5.9mm_P1.27mm_Clearance8mm",
        about: "Stretched SO-8 of Broadcom, 8 leads, 8 mm of air",
        body: [6.807, 5.85],
        rows: 4,
        missing: &[],
        pads: over(12.65, 1.905),
        pitch: 1.27,
    },
    Coupler {
        name: "SSO-8_13.6x6.3mm_P1.27mm_Clearance14.2mm",
        about: "Stretched SO-8 of Broadcom, 8 leads, 14.2 mm of air",
        body: [13.6, 6.248],
        rows: 4,
        missing: &[],
        // The 14.047 mm between them are in the sheet of ACNT-H50L too.
        pads: [1.905, 0.635, 17.857 - 1.905],
        pitch: 1.27,
    },
    Coupler {
        name: "SSO-4_6.7x5.1mm_P2.54mm_Clearance8mm",
        about: "SMD-4 of Vishay, 4 leads, 8 mm of air",
        body: [6.65, 4.69],
        rows: 2,
        missing: &[],
        pads: [1.5, 1.5, 11.0 - 1.5],
        pitch: 2.54,
    },
    Coupler {
        name: "VSO-40_7.6x15.4mm_P0.762mm",
        about: "VSO40 of NXP, SOT158-2, 40 leads",
        body: [7.55, 15.4],
        rows: 20,
        missing: &[],
        // From 8.3 to 12.7 mm.
        pads: [2.2, 0.45, 10.5],
        pitch: 0.762,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    COUPLERS.iter().map(|c| c.plug().file()).collect()
}

impl Coupler {
    fn plug(&self) -> Plug {
        let [long, wide, apart] = self.pads;
        let end = (self.rows - 1) as f64 / 2.0 * self.pitch;
        let pads = (0..2 * self.rows)
            .filter(|i| !self.missing.contains(&(i + 1)))
            .map(|i| {
                // Down at the left, up at the right.
                let (side, place) =
                    if i < self.rows { (-0.5, i) } else { (0.5, 2 * self.rows - 1 - i) };
                Pad {
                    number: (i + 1).to_string(),
                    at: (side * apart, place as f64 * self.pitch - end),
                    size: (long, wide),
                    hole: None,
                }
            })
            .collect();
        let [x, y] = self.body.map(|v| v / 2.0);
        Plug {
            library: "Package_SO",
            name: self.name.to_owned(),
            about: format!(
                "{}, body {} x {} mm, {} mm pitch, pads as the maker wants them",
                self.about, self.body[0], self.body[1], self.pitch
            ),
            tags: "SO",
            body: [(-x, -y), (x, y)],
            pads,
            // There is no 3D file of this one.
            has_model: self.rows != 2,
            key: 0.0,
        }
    }
}
