//! Diodes with a lead at each end. The cathode is number 1, at the left.

use crate::draw::{Page, ROOM, mm};
use ecad_package::{Density, Package, Pins, Size};
use std::fmt::Write;

enum Lead {
    /// Bent outwards, or flat.
    Out { is_flat: bool },
    /// Bent back below the body.
    Under,
}

struct Diode {
    name: &'static str,
    /// As others name it.
    also: &'static str,
    lead: Lead,
    /// From one end of the part to the other, with the leads.
    span: [f64; 2],
    long: [f64; 2],
    wide: [f64; 2],
    /// Of a lead: how wide, and how much of it lies on the board.
    width: [f64; 2],
    foot: [f64; 2],
}

/// Each size has the limits of two makers together: Vishay (95400, 95401, 95402, 80128) and MCC
/// (M-SMA-A, M-SMB-A, M-SOD-123-A, M-SOD-323-A, M-SOD-123FL-A), for SMC Alpha & Omega (PO-00354).
const DIODES: [Diode; 6] = [
    Diode {
        name: "SMA",
        also: "DO-214AC",
        lead: Lead::Under,
        span: [4.8, 5.28],
        long: [3.99, 4.75],
        wide: [2.4, 2.92],
        width: [1.25, 1.65],
        foot: [0.76, 1.52],
    },
    Diode {
        name: "SMB",
        also: "DO-214AA",
        lead: Lead::Under,
        span: [5.1, 5.59],
        long: [4.06, 4.85],
        wide: [3.3, 3.94],
        width: [1.85, 2.2],
        foot: [0.76, 1.52],
    },
    Diode {
        name: "SMC",
        also: "DO-214AB",
        lead: Lead::Under,
        span: [7.75, 8.13],
        long: [6.6, 7.11],
        wide: [5.59, 6.22],
        width: [2.9, 3.2],
        foot: [0.76, 1.52],
    },
    Diode {
        name: "SMF",
        also: "DO-219AB, SOD-123FL",
        lead: Lead::Out { is_flat: true },
        span: [3.5, 3.9],
        long: [2.55, 2.9],
        wide: [1.6, 1.9],
        width: [0.8, 1.2],
        foot: [0.35, 0.9],
    },
    Diode {
        name: "SOD-123",
        also: "",
        lead: Lead::Out { is_flat: false },
        span: [3.55, 3.85],
        long: [2.55, 2.85],
        wide: [1.4, 1.75],
        width: [0.45, 0.65],
        foot: [0.15, 0.45],
    },
    Diode {
        name: "SOD-323",
        also: "SC-76",
        lead: Lead::Out { is_flat: false },
        span: [2.3, 2.85],
        long: [1.6, 1.95],
        wide: [1.1, 1.5],
        width: [0.25, 0.4],
        foot: [0.1, 0.45],
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    DIODES.iter().map(Diode::file).collect()
}

impl Diode {
    /// The pad at the right: its inner and outer end, and its width.
    fn pad(&self) -> [f64; 3] {
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        let up = |v: f64| (v * 20.0 - 1e-6).ceil() / 20.0;
        let Lead::Out { is_flat } = self.lead else {
            // IPC-7351B for leads that are bent inwards: 0.5 mm of solder at the outer side, 0.15 mm
            // at the inner one. The makers want pads a little wider than the widest lead.
            let spread = |varies: f64| (varies * varies + 0.1 * 0.1 + 0.05 * 0.05).sqrt();
            let [least, most] = self.span;
            let [short, long] = self.foot;
            let outer = least / 2.0 + 0.5 + spread(most - least) / 2.0;
            let varies = f64::hypot(most - least, std::f64::consts::SQRT_2 * (long - short));
            let middle = (least + most) / 2.0 - short - long;
            let inner = (middle + varies / 2.0) / 2.0 - 0.15 - spread(varies) / 2.0;
            return [up(inner), up(outer), up(self.width[1] + 0.03)];
        };
        let package = Package::GullWing {
            name: "SOD".to_owned(),
            body: [size(self.long), size(self.wide)],
            span: [size(self.span), Size::default()],
            lead_length: size(self.foot),
            lead_width: size(self.width),
            pitch: 1.27,
            pins: Pins { rows: 1, ..Pins::default() },
            middle: None,
            is_flat,
            first: None,
        };
        // Nexperia gives 3.05 mm from end to end for SOD-323, which is what small pads come to.
        let density = if self.long[1] < 2.0 { Density::Least } else { Density::Nominal };
        let made = package.footprint(density).expect("the sizes above are those of parts");
        let pad = made.pads[1].1;
        // The makers recommend 0.1 mm more at each side than the lead can have.
        let wide = pad.size.1.max(self.width[1] + 0.2);
        [pad.at.0 - pad.size.0 / 2.0, pad.at.0 + pad.size.0 / 2.0, wide]
    }

    fn file(&self) -> (String, String) {
        let [inner, outer, wide] = self.pad();
        let long = outer - inner;
        let name = format!("D_{}", self.name);
        let also = if self.also.is_empty() { String::new() } else { format!(" ({})", self.also) };
        let about = format!("Diode, {}{also}, cathode is number 1, pads by IPC-7351B", self.name);
        let half = [self.long, self.wide].map(|[least, most]| (least + most) / 4.0);
        let high = half[1].max(wide / 2.0);
        // The bar at the cathode, 0.2 mm beside the pad, and lines from it along the body.
        let bar = outer + 0.26;
        let line = (half[1] + 0.11).max(wide / 2.0 + 0.26);
        let left = bar + 0.06 + ROOM;
        let (right, up) = (outer + ROOM, (high + ROOM).max(line + 0.06 + 0.1));
        let text = (half[0] / 2.0).min(1.2 * half[1]).clamp(0.25, 1.0);
        let mut page = Page::flat(&name, &about, "diode", text, [-up, up]);
        page.shape(&[(-left, -up), (right, -up), (right, up), (-left, up)], 0.05, "F.CrtYd");
        let [x, y] = half;
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.1, "F.Fab");
        page.line((-x * 0.6, -y), (-x * 0.6, y), 0.1, "F.Fab");
        page.line((-bar, -line), (-bar, line), 0.12, "F.SilkS");
        page.line((-bar, -line), (inner.max(x * 0.5), -line), 0.12, "F.SilkS");
        page.line((-bar, line), (inner.max(x * 0.5), line), 0.12, "F.SilkS");
        let mut out = String::new();
        let round = f64::min(0.25 / long.min(wide), 0.25);
        for (number, side) in [("1", -1.0), ("2", 1.0)] {
            let _ = write!(
                out,
                "(pad \"{number}\" smd roundrect (at {} 0) (size {} {}) \
                 (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
                mm(side * (outer - long / 2.0)),
                mm(long),
                mm(wide),
                mm(round)
            );
        }
        let _ = write!(
            out,
            "(model \"${{KICAD10_3DMODEL_DIR}}/Diode_SMD.3dshapes/{name}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        page.add(&out);
        (name, page.write())
    }
}
