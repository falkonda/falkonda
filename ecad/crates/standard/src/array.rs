//! Several resistors in one chip, and shunts with contacts of their own for the voltage: pads by Vishay
//! (CRA, CRAS, WSK, WSKW, WSR) and Bourns (CAT16, CAY16).

use crate::plug::{Pad, Plug};

/// Resistors one below the other: how far the contacts are from the middle, sideways, and how long their pads
/// are. Then where each of them lies below the middle and how wide it is, from the middle to the end. An odd
/// number has one in the middle.
struct Array {
    name: &'static str,
    source: &'static str,
    body: [f64; 2],
    side: [f64; 2],
    lower: &'static [[f64; 2]],
}

const fn array(
    name: &'static str,
    source: &'static str,
    body: [f64; 2],
    side: [f64; 2],
    lower: &'static [[f64; 2]],
) -> Array {
    Array { name, source, body, side, lower }
}

const ARRAYS: [Array; 15] = [
    // 0.8 mm between the pads, 2.6 mm over both.
    array("Concave_2x0603", "Vishay CRA06P", [1.6, 1.6], [0.85, 0.9], &[[0.4, 0.4]]),
    array("Concave_4x0603", "Vishay CRA06P", [1.6, 3.2], [0.85, 0.9], &[[0.4, 0.4], [1.2, 0.4]]),
    // 0.45 mm between them, 1.45 mm over both.
    array(
        "Concave_4x0402",
        "Vishay CRA04P",
        [1.0, 2.0],
        [0.475, 0.5],
        &[[0.25, 0.28], [0.75, 0.28]],
    ),
    array("Convex_2x0402", "Vishay CRA04S", [1.0, 1.0], [0.475, 0.5], &[[0.335, 0.34]]),
    // The contacts at the ends are wider: 0.4 mm, and as all 0.2 mm apart.
    array("Convex_4x0402", "Vishay CRA04S", [1.0, 2.0], [0.475, 0.5], &[[0.25, 0.3], [0.8, 0.4]]),
    array(
        "Convex_2x0603",
        "Vishay CRA06S, Bourns CAY16-J2",
        [1.6, 1.6],
        [0.9, 0.8],
        &[[0.4, 0.45]],
    ),
    array(
        "Convex_4x0603",
        "Vishay CRA06S, Bourns CAY16-J4",
        [1.6, 3.2],
        [0.9, 0.8],
        &[[0.4, 0.45], [1.2, 0.45]],
    ),
    // 0.8 mm between them and 3.1 mm over both. Below each other 0.36 mm at the end, and 0.3 mm inside.
    array("Convex_2x0606", "Vishay CRAS0606", [1.5, 1.6], [0.975, 1.15], &[[0.5, 0.64]]),
    array(
        "Convex_4x0612",
        "Vishay CRAS0612",
        [1.5, 3.2],
        [0.975, 1.15],
        &[[0.4, 0.5], [1.33, 0.64]],
    ),
    array(
        "Convex_8x0602",
        "Bourns CAY16-J8",
        [1.6, 3.8],
        [0.75, 0.7],
        &[[0.25, 0.3], [0.75, 0.3], [1.25, 0.3], [1.75, 0.3]],
    ),
    // For reflow 2.2 mm between them and 3.9 mm over both, below each other 0.57 mm.
    array(
        "Convex_4x1206",
        "Vishay CRA12E",
        [3.05, 5.08],
        [1.525, 0.85],
        &[[0.635, 0.71], [2.105, 1.09]],
    ),
    array(
        "Convex_5x1206",
        "Vishay CRA12E",
        [3.05, 6.4],
        [1.525, 0.85],
        &[[0.0, 0.71], [1.27, 0.71], [2.74, 1.09]],
    ),
    // In the middle of the range that Bourns gives.
    array("Cat16-2", "Bourns CAT16-J2", [1.6, 1.6], [0.8, 0.8], &[[0.4, 0.43]]),
    array("Cat16-4", "Bourns CAT16-J4", [1.6, 3.2], [0.8, 0.8], &[[0.4, 0.43], [1.2, 0.43]]),
    array(
        "Cat16-8",
        "Bourns CAT16-J8",
        [1.6, 6.4],
        [0.8, 0.8],
        &[[0.4, 0.43], [1.2, 0.43], [2.0, 0.43], [2.8, 0.43]],
    ),
];

/// Name, maker, body, and each pad: how far to the right, how far down, how long, how wide.
type Shunt = (&'static str, &'static str, [f64; 2], &'static [[f64; 4]]);

/// The pads for the voltage lie across from each other, so that the part can be turned.
const SHUNTS: [Shunt; 5] = [
    (
        "WSR2_WSR3",
        "Vishay WSR",
        [11.56, 6.98],
        &[[-4.575, 0.0, 3.94, 5.84], [4.575, 0.0, 3.94, 5.84]],
    ),
    // 1.65 mm between the large pads, 3.3 mm long. 2.03 and 0.76 mm wide with 0.51 mm between them.
    ("WSK2512_6332Metric_T2.21mm", "Vishay WSK2512, 1 to 4.9 mOhm", [6.35, 3.18], WSK_LONG),
    ("WSK2512_6332Metric_T2.66mm", "Vishay WSK2512, 0.5 to 0.99 mOhm", [6.35, 3.18], WSK_LONG),
    (
        "WSK2512_6332Metric_T1.19mm",
        "Vishay WSK2512, 5 to 200 mOhm",
        [6.35, 3.18],
        &[
            [-2.985, -0.635, 2.29, 2.03],
            [-3.43, 1.27, 1.4, 0.76],
            [3.43, -1.27, 1.4, 0.76],
            [2.985, 0.635, 2.29, 2.03],
        ],
    ),
    // 2.287, 0.381 and 0.762 mm make the 3.43 mm over all.
    (
        "WSKW0612",
        "Vishay WSKW0612",
        [3.05, 1.5],
        &[
            [-0.5715, -0.885, 2.287, 1.01],
            [1.334, -0.885, 0.762, 1.01],
            [1.334, 0.885, 0.762, 1.01],
            [-0.5715, 0.885, 2.287, 1.01],
        ],
    ),
];

const WSK_LONG: &[[f64; 4]] = &[
    [-2.475, -0.635, 3.3, 2.03],
    [-3.275, 1.27, 1.7, 0.76],
    [3.275, -1.27, 1.7, 0.76],
    [2.475, 0.635, 3.3, 2.03],
];

pub(crate) fn all() -> Vec<(String, String)> {
    ARRAYS.iter().map(Array::file).chain(SHUNTS.iter().map(shunt)).collect()
}

fn pad(number: usize, [x, y, w, h]: [f64; 4]) -> Pad {
    Pad { number: number.to_string(), at: (x, y), size: (w, h), hole: None }
}

fn file(
    name: String,
    about: String,
    [wide, long]: [f64; 2],
    pads: Vec<Pad>,
    has_model: bool,
) -> (String, String) {
    let half = (wide / 2.0, long / 2.0);
    Plug {
        library: "Resistor_SMD",
        name,
        about,
        tags: "resistor",
        body: [(-half.0, -half.1), half],
        pads,
        has_model,
        key: 0.0,
    }
    .file()
}

impl Array {
    fn file(&self) -> (String, String) {
        let is_cat = self.name.starts_with("Cat");
        let name = format!("R_{}{}", if is_cat { "" } else { "Array_" }, self.name);
        let mut rows: Vec<[f64; 2]> =
            self.lower.iter().rev().filter(|r| r[0] > 0.0).map(|&[y, w]| [-y, w]).collect();
        rows.extend(self.lower);
        let [x, long] = self.side;
        // Down at the left and up at the right.
        let left = rows.iter().map(|&[y, wide]| [-x, y, long, wide]);
        let right = rows.iter().rev().map(|&[y, wide]| [x, y, long, wide]);
        let pads: Vec<Pad> = left.chain(right).enumerate().map(|(i, p)| pad(i + 1, p)).collect();
        let kind = if is_cat || self.name.starts_with("Concave") { "inwards" } else { "outwards" };
        let about = format!(
            "{} resistors in one chip of {} x {} mm, contacts bent {kind}, {}",
            rows.len(),
            self.body[1],
            self.body[0],
            self.source
        );
        // These two have no body of their own.
        let has_model = !["Convex_2x0606", "Convex_4x0612"].contains(&self.name);
        file(name, about, self.body, pads, has_model)
    }
}

fn shunt(&(name, source, body, pads): &Shunt) -> (String, String) {
    let about = match pads.len() {
        2 => format!("Shunt, {source}"),
        _ => format!("Shunt with contacts of their own for the voltage, {source}"),
    };
    let pads = pads.iter().enumerate().map(|(i, p)| pad(i + 1, *p)).collect();
    file(format!("R_Shunt_Vishay_{name}"), about, body, pads, name == "WSKW0612")
}
