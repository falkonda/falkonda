//! Trimmers: small potentiometers that a screwdriver sets. Pin 1 is at the origin, pin 2 is the wiper.
//! The makers' sheets have the pins 2.54 mm apart, in a row or as a triangle, and leads of up to 0.56 mm.

use crate::plug::{Pad, Plug, ring};

struct Trimmer {
    /// The maker, the kind, and which way the screw points.
    name: &'static str,
    corner: [f64; 2],
    body: [f64; 2],
    /// Pins 1 to 3.
    pins: [(f64, f64); 3],
    has_model: bool,
}

/// Bourns 3296: 9.53 mm long and 4.83 mm thick, so 2.225 mm are left beside the outer pins. The screw of
/// some stands 1.52 mm out.
const LONG: f64 = 9.53;
const THICK: f64 = 4.83;
const END: f64 = (LONG - 5.08) / 2.0;
const SCREW: f64 = 1.52;
const ROW: [(f64, f64); 3] = [(0.0, 0.0), (-2.54, 0.0), (-5.08, 0.0)];
const TRIANGLE: [(f64, f64); 3] = [(0.0, 0.0), (-2.54, 2.54), (-5.08, 0.0)];

const fn bourns(
    name: &'static str,
    corner: [f64; 2],
    body: [f64; 2],
    pins: [(f64, f64); 3],
) -> Trimmer {
    Trimmer { name, corner, body, pins, has_model: true }
}

const TRIMMERS: &[Trimmer] = &[
    bourns("Bourns_3296W_Vertical", [END - LONG, -THICK / 2.0], [LONG, THICK], ROW),
    bourns(
        "Bourns_3296X_Horizontal",
        [END - LONG - SCREW, -THICK / 2.0],
        [LONG + SCREW, THICK],
        ROW,
    ),
    bourns("Bourns_3296Y_Vertical", [END - LONG, -1.14], [LONG, THICK], TRIANGLE),
    bourns("Bourns_3296Z_Horizontal", [END - LONG - SCREW, -1.14], [LONG + SCREW, THICK], TRIANGLE),
    // Lies on its side, 10.03 mm from the board's view.
    bourns(
        "Bourns_3296P_Horizontal",
        [-10.03 / 2.0 - SCREW, -END],
        [10.03 + SCREW, LONG],
        [(0.0, 0.0), (-2.54, 2.54), (0.0, 5.08)],
    ),
    // One turn, set from the side.
    Trimmer {
        has_model: false,
        ..bourns(
            "Bourns_3386C_Horizontal",
            [-THICK / 2.0, -END],
            [THICK, LONG],
            [(0.0, 0.0), (0.0, 2.54), (0.0, 5.08)],
        )
    },
    bourns(
        "Bourns_3386W_Horizontal",
        [-END, -THICK / 2.0],
        [LONG, THICK],
        [(0.0, 0.0), (2.54, 0.0), (5.08, 0.0)],
    ),
    Trimmer {
        has_model: false,
        ..bourns(
            "Bourns_3386H_Horizontal",
            [-2.54 - 1.145, -END],
            [THICK, LONG],
            [(0.0, 0.0), (-2.54, 2.54), (0.0, 5.08)],
        )
    },
    Trimmer {
        has_model: false,
        ..bourns(
            "Bourns_3386X_Horizontal",
            [-1.145, -END],
            [THICK, LONG],
            [(0.0, 0.0), (2.54, 2.54), (0.0, 5.08)],
        )
    },
    // Three quarters of an inch long, and the screw 1.52 mm more.
    bourns(
        "Bourns_3006P_Horizontal",
        [-12.7 - 3.3 - SCREW, -2.54 - 1.145],
        [19.05 + SCREW, THICK],
        [(0.0, 0.0), (-7.62, -2.54), (-12.7, 0.0)],
    ),
    bourns(
        "Bourns_3006Y_Horizontal",
        [-17.78 - 0.635 - SCREW, -2.54 - 1.145],
        [19.05 + SCREW, THICK],
        [(0.0, 0.0), (-10.16, -2.54), (-17.78, 0.0)],
    ),
    vishay(
        "Vishay_T73XW_Horizontal",
        [-4.87 / 2.0, -0.76],
        4.87,
        [(0.0, 0.0), (0.0, 2.54), (0.0, 5.08)],
    ),
    vishay(
        "Vishay_T73XX_Horizontal",
        [-1.02, -0.76],
        4.87,
        [(0.0, 0.0), (2.54, 2.54), (0.0, 5.08)],
    ),
    vishay("Vishay_T73YP_Vertical", [-3.53, -5.84], 7.0, [(0.0, 0.0), (2.54, -2.54), (0.0, -5.08)]),
];

/// Vishay's are 6.6 mm along the outer pins, which leaves 0.76 mm beside them.
const fn vishay(
    name: &'static str,
    corner: [f64; 2],
    thick: f64,
    pins: [(f64, f64); 3],
) -> Trimmer {
    Trimmer { name, corner, body: [thick, 6.6], pins, has_model: false }
}

pub(crate) fn all() -> Vec<(String, String)> {
    let sliders = SLIDERS.iter().map(|&s| slider(s).file());
    TRIMMERS.iter().map(|t| t.plug().file()).chain(sliders).collect()
}

/// Bourns PTA with one track: how far it slides, then of the table A (length), C and D (tabs), and E (from
/// contact 1 to 3).
const SLIDERS: [[f64; 5]; 5] = [
    [15.0, 30.0, 17.8, 20.2, 28.5],
    [20.0, 35.0, 22.8, 25.2, 33.0],
    [30.0, 45.0, 32.8, 35.2, 43.5],
    [45.0, 60.0, 47.8, 50.2, 58.5],
    [60.0, 75.0, 62.8, 65.2, 73.5],
];

fn slider([travel, long, rear, front, ends]: [f64; 5]) -> Plug {
    let pin =
        |number: &str, at| Pad { number: number.to_owned(), at, size: (2.0, 2.0), hole: Some(1.2) };
    let mut pads = vec![pin("1", (0.0, 0.0)), pin("2", (0.0, 3.5)), pin("3", (ends, 0.0))];
    // All lies around one middle: contacts 3.5 mm apart, tabs 8.4 mm, and the body 9 mm.
    let (x, y) = (ends / 2.0, 1.75);
    for side in [-0.5, 0.5] {
        for (apart, y) in [(rear, y - 4.2), (front, y + 4.2)] {
            let at = (x + side * apart, y);
            pads.push(Pad { number: "MP".to_owned(), at, size: (2.7, 2.7), hole: Some(1.7) });
        }
    }
    Plug {
        library: "Potentiometer_THT",
        name: format!("Potentiometer_Bourns_PTA{travel}43_Single_Slide"),
        about: format!("Slide potentiometer Bourns PTA{travel}43, slides {travel} mm"),
        tags: "slide potentiometer fader resistor",
        body: [(x - long / 2.0, y - 4.5), (x + long / 2.0, y + 4.5)],
        pads,
        has_model: false,
        key: 0.0,
    }
}

impl Trimmer {
    fn plug(&self) -> Plug {
        let [x, y] = self.corner;
        let pad = |(i, &at): (usize, &(f64, f64))| {
            let (hole, size) = (0.8, ring(0.8, 2.54));
            Pad { number: (i + 1).to_string(), at, size: (size, size), hole: Some(hole) }
        };
        let (kind, way) = self.name.rsplit_once('_').unwrap_or((self.name, ""));
        let way = if way == "Vertical" { "set from above" } else { "set from the side" };
        Plug {
            library: "Potentiometer_THT",
            name: format!("Potentiometer_{}", self.name),
            about: format!(
                "Trimmer, {}, {way}, {:.2} x {:.2} mm",
                kind.replace('_', " "),
                self.body[0],
                self.body[1]
            ),
            tags: "potentiometer trimmer trimpot",
            body: [(x, y), (x + self.body[0], y + self.body[1])],
            pads: self.pins.iter().enumerate().map(pad).collect(),
            has_model: self.has_model,
            key: 0.0,
        }
    }
}
