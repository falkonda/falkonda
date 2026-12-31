//! Clock oscillators: cans and ceramic boxes with a crystal and its driver inside. Pads by the makers'
//! sheets, which give the distance between them, their length and their width.

use crate::draw::BY_HAND;
use crate::plug::{Pad, Plug};

/// In which corner the first pad is, and which way the numbers go on.
#[derive(Clone, Copy, PartialEq)]
enum First {
    /// Below at the left, on to the right: the long side lies.
    Below,
    /// Above at the left, on downwards: the long side stands.
    Above,
}

struct Clock {
    /// After `Oscillator_SMD_`, without the word for longer pads.
    name: &'static str,
    about: &'static str,
    first: First,
    /// Across and down.
    body: [f64; 2],
    /// From middle to middle, across and down.
    apart: [f64; 2],
    pad: [f64; 2],
    /// The two pads between those in the corners, if there are six: their size.
    between: Option<[f64; 2]>,
    has_hand: bool,
    has_model: bool,
}

const fn clock(
    name: &'static str,
    about: &'static str,
    body: [f64; 2],
    apart: [f64; 2],
    pad: [f64; 2],
) -> Clock {
    let first = First::Below;
    Clock { name, about, first, body, apart, pad, between: None, has_hand: true, has_model: false }
}

const fn sitime(name: &'static str, body: [f64; 2], apart: [f64; 2], pad: [f64; 2]) -> Clock {
    Clock { has_hand: false, ..clock(name, "SiTime", body, apart, pad) }
}

const CLOCKS: &[Clock] = &[
    // Sheet SiT8008. The numbers of all five sizes stand there one after the other, and go up with them.
    sitime("SiT_PQFN-4Pin_2.0x1.6mm", [2.0, 1.6], [1.5, 1.2], [0.9, 0.8]),
    sitime("SiT_PQFN-4Pin_2.5x2.0mm", [2.5, 2.0], [1.9, 1.5], [1.1, 1.0]),
    sitime("SiT_PQFN-4Pin_3.2x2.5mm", [3.2, 2.5], [2.2, 1.9], [1.4, 1.2]),
    sitime("SiT_PQFN-4Pin_5.0x3.2mm", [5.0, 3.2], [2.54, 2.2], [1.5, 1.6]),
    sitime("SiT_PQFN-4Pin_7.0x5.0mm", [7.0, 5.0], [5.08, 3.81], [2.2, 2.0]),
    // Sheet SiT9121. The second name has the same chip.
    Clock {
        first: First::Above,
        between: Some([1.0, 0.65]),
        ..sitime("SiTime_SiT9121-6Pin_3.2x2.5mm", [2.5, 3.2], [1.6, 2.25], [1.0, 1.05])
    },
    Clock {
        first: First::Above,
        between: Some([1.0, 0.65]),
        ..sitime("SiTime_PQFD-6L_3.2x2.5mm", [2.5, 3.2], [1.6, 2.25], [1.0, 1.05])
    },
    // Sheet SG-8002 series.
    clock(
        "SeikoEpson_SG8002CA-4Pin_7.0x5.0mm",
        "Seiko Epson SG-8002CA",
        [7.0, 5.0],
        [5.08, 4.2],
        [1.8, 2.0],
    ),
    clock(
        "SeikoEpson_SG8002CE-4Pin_3.2x2.5mm",
        "Seiko Epson SG-8002CE",
        [3.2, 2.5],
        [2.4, 1.9],
        [1.4, 1.2],
    ),
    // Pads of 1.3 mm with 3.8 between, 2.1 with 2.5 between.
    clock(
        "SeikoEpson_SG8002JC-4Pin_10.5x5.0mm",
        "Seiko Epson SG-8002JC",
        [10.5, 5.0],
        [5.1, 4.6],
        [1.3, 2.1],
    ),
    // Catalogue of the Z series: one block of numbers for each size.
    Clock {
        first: First::Above,
        has_hand: false,
        ..clock(
            "Kyocera_KC2520Z-4Pin_2.5x2.0mm",
            "Kyocera KC2520Z",
            [2.0, 2.5],
            [1.45, 1.85],
            [0.95, 1.05],
        )
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out: Vec<_> = CLOCKS
        .iter()
        .flat_map(|c| [Some(c.file(false)), c.has_hand.then(|| c.file(true))])
        .flatten()
        .collect();
    out.push(si570(false));
    out.push(si570(true));
    // Epson's in a plastic DIP, leads of 0.51 mm.
    out.push(dip("SeikoEpson_SG-8002DB", 14, [6.6, 19.8]));
    out.push(dip("SeikoEpson_SG-8002DC", 8, [6.6, 13.7]));
    out.extend(
        [(14, false), (14, true), (8, false), (8, true)].map(|(count, large)| can(count, large)),
    );
    out
}

fn flat(number: usize, at: (f64, f64), size: [f64; 2]) -> Pad {
    Pad { number: number.to_string(), at, size: (size[0], size[1]), hole: None }
}

fn plug(name: String, about: String, [w, h]: [f64; 2], pads: Vec<Pad>, has_model: bool) -> Plug {
    Plug {
        library: "Oscillator",
        name,
        about,
        tags: "clock oscillator",
        body: [(-w / 2.0, -h / 2.0), (w / 2.0, h / 2.0)],
        pads,
        has_model,
        key: 0.0,
    }
}

impl Clock {
    fn file(&self, by_hand: bool) -> (String, String) {
        let [x, mut y] = self.apart.map(|v| v / 2.0);
        let mut pad = self.pad;
        if by_hand {
            // The outer end goes further out.
            pad[1] += BY_HAND;
            y += BY_HAND / 2.0;
        }
        let mut places = match self.first {
            First::Below => vec![(-x, y), (x, y), (x, -y), (-x, -y)],
            First::Above => vec![(-x, -y), (-x, y), (x, y), (x, -y)],
        };
        if self.between.is_some() {
            places.insert(1, (-x, 0.0));
            places.insert(4, (x, 0.0));
        }
        let size = |at: (f64, f64)| match self.between {
            Some(size) if at.1 == 0.0 => size,
            _ => pad,
        };
        let count = places.len();
        let pads = places.iter().enumerate().map(|(i, &at)| flat(i + 1, at, size(at))).collect();
        let more = if by_hand { ", longer pads for soldering by hand" } else { "" };
        let end = if by_hand { "_HandSoldering" } else { "" };
        let long = self.body[0].max(self.body[1]);
        let short = self.body[0].min(self.body[1]);
        let about = format!(
            "Clock oscillator, {}, {count} pads, {long:.1} x {short:.1} mm{more}",
            self.about
        );
        let name = format!("Oscillator_SMD_{}{end}", self.name);
        plug(name, about, self.body, pads, self.has_model).file()
    }
}

/// Sheet of the Si570 and Si571: three pads at each long side, 2.54 mm apart, and one at each end.
fn si570(by_hand: bool) -> (String, String) {
    let more = if by_hand { BY_HAND } else { 0.0 };
    let (x, y, end) = (2.54, 2.1 + more / 2.0, 5.705 / 2.0 + more / 2.0);
    let places = [(-x, y), (0.0, y), (x, y), (x, -y), (0.0, -y), (-x, -y), (-end, 0.0), (end, 0.0)];
    let size = |i: usize| if i < 6 { [1.7, 2.15 + more] } else { [1.545 + more, 1.3] };
    let pads = places.iter().enumerate().map(|(i, &at)| flat(i + 1, at, size(i))).collect();
    let (kind, words) = match by_hand {
        true => ("HandSoldering", ", longer pads for soldering by hand"),
        false => ("Standard", ""),
    };
    let about = format!("Clock oscillator that is set by I2C, Si570 and Si571, 7 x 5 mm{words}");
    plug(format!("Oscillator_SMD_SI570_SI571_{kind}"), about, [7.0, 5.0], pads, false).file()
}

/// Four leads at the corners of a DIP. The body is across and down, with pin 1 above at the left.
fn dip(name: &str, count: usize, body: [f64; 2]) -> (String, String) {
    let long = (count / 2 - 1) as f64 * 2.54;
    let places =
        [(1, 0.0, 0.0), (count / 2, 0.0, long), (count / 2 + 1, 7.62, long), (count, 7.62, 0.0)];
    let pad = |(number, x, y): (usize, f64, f64)| Pad {
        number: number.to_string(),
        at: (x, y),
        size: (1.6, 1.6),
        hole: Some(0.8),
    };
    let about = format!(
        "Clock oscillator, {}, DIP-{count} with 4 leads, {} x {} mm",
        name.replace('_', " ").replace("SeikoEpson", "Seiko Epson"),
        body[1],
        body[0]
    );
    let name = format!("Oscillator_{name}");
    let mut plug = plug(name, about, body, places.map(pad).into(), true);
    plug.body = plug.body.map(|(x, y)| (x + 3.81, y + long / 2.0));
    plug.file()
}

/// Cans of metal with four leads at the corners of a DIP, lying: pin 1 below at the left. With hand-made
/// boards in mind there are kinds with more copper.
fn can(count: usize, is_large: bool) -> (String, String) {
    let long = (count / 2 - 1) as f64 * 2.54;
    let places =
        [(1, 0.0, 0.0), (count / 2, long, 0.0), (count / 2 + 1, long, -7.62), (count, 0.0, -7.62)];
    let (size, hole) = if is_large { (2.5, 1.0) } else { (1.6, 0.8) };
    let pad = |(number, x, y): (usize, f64, f64)| Pad {
        number: number.to_string(),
        at: (x, y),
        size: (size, size),
        hole: Some(hole),
    };
    let body = if count == 14 { [20.8, 13.2] } else { [13.2, 13.2] };
    let more = if is_large { ", large pads" } else { "" };
    let about = format!(
        "Clock oscillator in a can of metal, DIP-{count} with 4 leads, {} x {} mm{more}",
        body[0], body[1]
    );
    let end = if is_large { "_LargePads" } else { "" };
    let name = format!("Oscillator_DIP-{count}{end}");
    let mut plug = plug(name, about, body, places.map(pad).into(), !is_large);
    plug.body = plug.body.map(|(x, y)| (x + long / 2.0, y - 3.81));
    plug.file()
}
