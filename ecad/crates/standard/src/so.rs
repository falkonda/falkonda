//! Chips with two rows of bent leads that lie on the board, as JEDEC fixes them. Pads by IPC-7351B.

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
}

const FAMILIES: [Family; 9] = [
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
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for family in &FAMILIES {
        for &(leads, long) in family.lengths {
            out.extend(family.names.iter().map(|name| family.file(name, leads, long)));
        }
    }
    out
}

impl Family {
    fn file(&self, first: &str, leads: u32, long: f64) -> (String, String) {
        // Names have one digit after the point and are rounded up, but for SO-14.
        let told = if first == "SO" { long } else { (long * 10.0 - 1e-6).ceil() / 10.0 };
        let name =
            format!("{first}-{leads}{}_{}x{told}mm_P{}mm", self.more, self.across, self.pitch);
        let size = |[least, most]: [f64; 2]| Size::between(least, most);
        let package = Package::GullWing {
            name: first.to_owned(),
            body: [size(self.body), Size::within(long, self.off)],
            span: [size(self.span), Size::default()],
            lead_length: size(self.foot),
            lead_width: size(self.width),
            pitch: self.pitch,
            pins: Pins { rows: leads / 2, ..Pins::default() },
            middle: None,
            is_flat: false,
            first: None,
        };
        let made = package.footprint(Density::Nominal).expect("the sizes above are those of chips");
        let about = format!(
            "{first}, {leads} leads, {} x {long} mm, pitch {} mm, JEDEC {}, pads by IPC-7351B",
            self.across, self.pitch, self.standard
        );
        // A QSOP is an SSOP of the same size, and only that one always has a body.
        let body = name.replace("QSOP", "SSOP");
        let model = format!(
            "(model \"${{KICAD10_3DMODEL_DIR}}/Package_SO.3dshapes/{body}.step\" \
             (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
        );
        let text = narrow(&made.text, ((self.pitch - 0.2) * 20.0 + 1e-6).floor() / 20.0);
        let file =
            crate::draw::renamed(&text, [&made.name, &name], [&made.description, &about], &model);
        (name, file)
    }
}

/// Pads no wider than this, so that at least 0.2 mm stays free between them.
fn narrow(text: &str, most: f64) -> String {
    let mut parts = text.split("(pad ");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for pad in parts {
        out.push_str("(pad ");
        let size = pad.find("(size ").expect("each pad has a size") + 6;
        let end = size + pad[size..].find(')').expect("it is closed");
        let (long, wide) = pad[size..end].split_once(' ').expect("two numbers");
        let wide = wide.parse::<f64>().expect("a number").min(most);
        out.push_str(&format!("{}{long} {}{}", &pad[..size], crate::draw::mm(wide), &pad[end..]));
    }
    out
}
