//! Headers of Molex for cables: KK 396, Mega-Fit, PicoBlade, Pico-Clasp, CLIK-Mate, DuraClik, MicroClasp,
//! Micro-Latch, Mini-SPOX, Micro-Fit 3.0, Nano-Fit and SL.
//!
//! All sizes are those that Molex prints in the drawing for customers of the series (SD-43045-001,
//! 532610000-SD, ...): the table with the length of the body, its views, and the layout for the board.

use crate::draw::mm;
use crate::plug::{Pad, Plug, ring};

/// What series, how its numbers are built, and what stands around the contacts.
struct Kind {
    family: &'static str,
    series: &'static str,
    /// What follows the number of contacts in the part number.
    end: &'static str,
    places: &'static [usize],
    pitch: f64,
    /// How much longer than from the first to the last contact the body is.
    longer: f64,
    /// Where it begins and ends in y.
    depth: [f64; 2],
    is_flat: bool,
    /// Up to how many contacts there is a 3D body.
    models: usize,
}

impl Kind {
    fn plug(&self, places: usize, rows: usize, tabs: &str, left: f64, pads: Vec<Pad>) -> Plug {
        let &Kind { family, series, end, pitch, longer, depth, is_flat, .. } = self;
        let count = places * rows;
        let side = if is_flat { "Horizontal" } else { "Vertical" };
        let grid = if rows == 1 { format!("1x{count:02}") } else { format!("2x{places:02}") };
        // Two series count with four digits.
        let digits = if end.is_empty() { 4 } else { 2 };
        let part = format!("{series}-{count:0digits$}{end}");
        let long = (places - 1) as f64 * pitch;
        // Mega-Fit with two contacts has walls that are 1 mm thicker.
        let longer = if family == "Mega-Fit" && places == 1 { longer + 2.0 } else { longer };
        // SL with two is 7.38 mm long, all others 5 mm more than their contacts.
        let longer = if family == "SL" && places == 2 { 4.84 } else { longer };
        Plug {
            library: "Connector_Molex",
            name: format!("Molex_{family}_{part}_{grid}{tabs}_P{pitch:.2}mm_{side}"),
            about: format!(
                "Header of Molex, {}, {part}, {count} contacts, pitch {} mm, {}, sizes by Molex",
                family.replace('_', " "),
                mm(pitch),
                if is_flat { "the cable leaves along the board" } else { "the cable goes up" }
            ),
            tags: "connector Molex header",
            body: [(left - longer / 2.0, depth[0]), (left + long + longer / 2.0, depth[1])],
            pads,
            has_model: count <= self.models,
            key: 0.0,
        }
    }
}

/// Contacts through the board, the first at 0, 0.
struct Through {
    kind: Kind,
    /// A second row this far below the first, with the numbers that follow.
    second: Option<f64>,
    hole: f64,
    /// How large the pads are, if not as large as the pitch allows.
    pad: Option<(f64, f64)>,
    pegs: Pegs,
}

/// Holes for pegs of plastic: where in y, and how wide.
enum Pegs {
    None,
    /// Under the body: one in the middle of up to three columns, else 2.15 mm inside of the outer ones.
    Under(f64, f64),
    /// The same, but above the outer ones from three columns on.
    Outer(f64, f64),
    /// As far beside the first and the last contact as one is from the next.
    Beside(f64, f64),
    /// Only behind the last contact.
    After(f64, f64),
}

const TO_12: &[usize] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
const TO_15: &[usize] = &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

const TO_25: &[usize] =
    &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25];

const THROUGH: [Through; 13] = [
    Through {
        // 1719710000-SD: 5.1 mm deep, 6.6 with the place for the latch.
        kind: Kind {
            family: "SL",
            series: "171971",
            end: "",
            places: TO_25,
            pitch: 2.54,
            longer: 5.0,
            depth: [-2.55, 4.05],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 1.09,
        pad: Some((1.74, 1.74)),
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "KK-396",
            series: "A-41791",
            end: "",
            places: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18],
            pitch: 3.96,
            longer: 3.81,
            depth: [-5.11, 4.9],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 1.7,
        pad: Some((3.16, 4.1)),
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "Mega-Fit",
            series: "76825",
            end: "",
            places: &[1, 2, 3, 4, 5, 6],
            pitch: 5.7,
            longer: 6.35,
            depth: [-15.9, -1.1],
            is_flat: true,
            models: 0,
        },
        second: Some(5.5),
        hole: 1.8,
        pad: Some((3.7, 3.7)),
        pegs: Pegs::Outer(-7.3, 3.0),
    },
    Through {
        kind: Kind {
            family: "MicroClasp",
            series: "55932",
            end: "10",
            places: TO_15,
            pitch: 2.0,
            longer: 6.0,
            depth: [-3.7, 3.0],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 0.8,
        pad: None,
        pegs: Pegs::After(-1.9, 1.3),
    },
    Through {
        kind: Kind {
            family: "MicroClasp",
            series: "55932",
            end: "30",
            places: TO_15,
            pitch: 2.0,
            longer: 6.0,
            depth: [-3.7, 3.0],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 0.8,
        pad: None,
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "Micro-Latch",
            series: "53253",
            end: "70",
            places: TO_15,
            pitch: 2.0,
            longer: 4.0,
            depth: [-1.5, 2.15],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 0.8,
        pad: None,
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "PicoBlade",
            series: "53047",
            end: "10",
            places: TO_15,
            pitch: 1.25,
            longer: 3.0,
            depth: [-2.05, 1.15],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 0.5,
        pad: None,
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "PicoBlade",
            series: "53048",
            end: "10",
            places: TO_15,
            pitch: 1.25,
            longer: 3.0,
            depth: [-1.05, 4.45],
            is_flat: true,
            models: 0,
        },
        second: None,
        hole: 0.5,
        pad: None,
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "SPOX",
            series: "5267",
            end: "A",
            places: TO_15,
            pitch: 2.5,
            longer: 4.9,
            depth: [-3.1, 1.8],
            is_flat: false,
            models: 0,
        },
        second: None,
        hole: 0.85,
        pad: None,
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "SPOX",
            series: "5268",
            end: "A",
            places: TO_15,
            pitch: 2.5,
            longer: 4.9,
            depth: [-1.3, 6.6],
            is_flat: true,
            models: 0,
        },
        second: None,
        hole: 0.85,
        pad: None,
        pegs: Pegs::None,
    },
    Through {
        kind: Kind {
            family: "Micro-Fit_3.0",
            series: "43650",
            end: "00",
            places: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            pitch: 3.0,
            longer: 6.65,
            depth: [-8.92, 0.99],
            is_flat: true,
            models: 0,
        },
        second: None,
        hole: 1.02,
        pad: Some((1.5, 2.02)),
        pegs: Pegs::Under(-4.32, 3.0),
    },
    Through {
        kind: Kind {
            family: "Micro-Fit_3.0",
            series: "43045",
            end: "00",
            places: TO_12,
            pitch: 3.0,
            longer: 6.65,
            depth: [-8.92, 0.99],
            is_flat: true,
            models: 0,
        },
        second: Some(3.0),
        hole: 1.02,
        pad: Some((1.5, 1.5)),
        pegs: Pegs::Under(-4.32, 3.0),
    },
    Through {
        kind: Kind {
            family: "Micro-Fit_3.0",
            series: "43045",
            end: "12",
            places: TO_12,
            pitch: 3.0,
            longer: 6.65,
            depth: [-2.47, 6.3],
            is_flat: false,
            models: 0,
        },
        second: Some(3.0),
        hole: 1.02,
        pad: Some((1.5, 1.5)),
        pegs: Pegs::Beside(3.94, 1.02),
    },
];

impl Through {
    fn plug(&self, places: usize) -> Plug {
        let &Through { ref kind, second, hole, pad, ref pegs } = self;
        let long = (places - 1) as f64 * kind.pitch;
        let wide = ring(hole, kind.pitch);
        let size = pad.unwrap_or((wide, if second.is_some() { wide } else { hole + 1.0 }));
        let mut pads = Vec::new();
        for (row, y) in [Some(0.0), second].into_iter().flatten().enumerate() {
            pads.extend((0..places).map(|i| Pad {
                number: (row * places + i + 1).to_string(),
                at: (i as f64 * kind.pitch, y),
                size,
                hole: Some(hole),
            }));
        }
        let (at, y, wide) = match *pegs {
            Pegs::None => (vec![], 0.0, 0.0),
            Pegs::Under(y, wide) if places < 4 => (vec![long / 2.0], y, wide),
            Pegs::Under(y, wide) => (vec![2.15, long - 2.15], y, wide),
            Pegs::Outer(y, wide) if places < 3 => (vec![long / 2.0], y, wide),
            Pegs::Outer(y, wide) => (vec![0.0, long], y, wide),
            Pegs::Beside(y, wide) => (vec![-kind.pitch, long + kind.pitch], y, wide),
            Pegs::After(y, wide) => (vec![long + kind.pitch], y, wide),
        };
        pads.extend(at.into_iter().map(|x| Pad::boss((x, y), wide)));
        kind.plug(places, if second.is_some() { 2 } else { 1 }, "", 0.0, pads)
    }
}

/// Contacts on the board and a tab at each end that holds it. The middle of the row is at x 0.
struct Flat {
    kind: Kind,
    /// Where the pads for the contacts begin and end in y, and how wide they are.
    contact: [f64; 3],
    /// The same of the tabs.
    tab: [f64; 3],
    /// From the middle of the last contact to its tab.
    beside: f64,
}

const FLAT: [Flat; 8] = [
    Flat {
        kind: Kind {
            family: "DuraClik",
            series: "502352",
            end: "00",
            places: TO_15,
            pitch: 2.0,
            longer: 6.0,
            depth: [-4.435, 4.965],
            is_flat: true,
            models: 0,
        },
        contact: [-4.865, -1.665, 1.2],
        tab: [-0.435, 4.865, 1.7],
        beside: 1.7,
    },
    Flat {
        kind: Kind {
            family: "CLIK-Mate",
            series: "502443",
            end: "70",
            places: TO_15,
            pitch: 2.0,
            longer: 6.0,
            depth: [-4.4, 2.45],
            is_flat: false,
            models: 0,
        },
        contact: [1.05, 3.95, 1.0],
        tab: [-3.95, -0.35, 1.8],
        beside: 1.45,
    },
    Flat {
        kind: Kind {
            family: "PicoBlade",
            series: "53261",
            end: "71",
            places: TO_15,
            pitch: 1.25,
            longer: 6.4,
            depth: [-1.6, 2.6],
            is_flat: true,
            models: 15,
        },
        contact: [-3.2, -1.6, 0.8],
        tab: [-1.0, 2.0, 2.1],
        beside: 1.5,
    },
    Flat {
        kind: Kind {
            family: "PicoBlade",
            series: "53398",
            end: "71",
            places: TO_15,
            pitch: 1.25,
            longer: 6.4,
            depth: [-1.1, 2.6],
            is_flat: false,
            models: 15,
        },
        contact: [-1.9, -0.6, 0.8],
        tab: [0.0, 3.0, 2.1],
        beside: 1.5,
    },
    Flat {
        kind: Kind {
            family: "Pico-Clasp",
            series: "501331",
            end: "07",
            places: TO_15,
            pitch: 1.0,
            longer: 3.0,
            depth: [-1.85, 1.15],
            is_flat: false,
            models: 0,
        },
        contact: [0.55, 2.1, 0.6],
        tab: [-2.1, -0.3, 1.2],
        beside: 0.7,
    },
    Flat {
        kind: Kind {
            family: "Pico-Clasp",
            series: "202396",
            end: "07",
            places: TO_15,
            pitch: 1.0,
            longer: 3.0,
            depth: [-1.875, 3.475],
            is_flat: true,
            models: 0,
        },
        contact: [-2.775, -1.275, 0.6],
        tab: [0.975, 2.775, 1.2],
        beside: 0.7,
    },
    Flat {
        kind: Kind {
            family: "CLIK-Mate",
            series: "502494",
            end: "70",
            places: &[2, 3, 4, 6, 8, 10, 12, 13, 14, 15],
            pitch: 2.0,
            longer: 6.0,
            depth: [-1.7, 5.15],
            is_flat: true,
            models: 0,
        },
        contact: [-3.85, -1.15, 1.0],
        tab: [0.05, 3.85, 1.8],
        beside: 1.45,
    },
    Flat {
        kind: Kind {
            family: "CLIK-Mate",
            series: "502585",
            end: "70",
            places: TO_15,
            pitch: 1.5,
            longer: 5.8,
            depth: [-1.675, 5.275],
            is_flat: true,
            models: 0,
        },
        contact: [-4.025, -1.125, 0.8],
        tab: [0.225, 4.025, 1.8],
        beside: 1.7,
    },
];

impl Flat {
    fn plug(&self, places: usize) -> Plug {
        let Flat { kind, contact, tab, beside } = self;
        let left = (places - 1) as f64 * kind.pitch / -2.0;
        let pad = |number: String, x: f64, [from, to, wide]: [f64; 3]| Pad {
            number,
            at: (x, (from + to) / 2.0),
            size: (wide, to - from),
            hole: None,
        };
        let mut pads: Vec<Pad> = (0..places)
            .map(|i| pad((i + 1).to_string(), left + i as f64 * kind.pitch, *contact))
            .collect();
        let x = left - beside - tab[2] / 2.0;
        pads.extend([x, -x].map(|x| pad("MP".to_owned(), x, *tab)));
        kind.plug(places, 1, "-1MP", left, pads)
    }
}

/// Two rows of contacts on the board, between them the middle, and what holds the body beside them.
struct Rows {
    kind: Kind,
    /// How far each row is from the middle, and how long its pads are.
    contact: [f64; 2],
    hold: Hold,
}

enum Hold {
    /// Nails that are soldered to the board, here in y.
    Nails(f64),
    /// Clips in holes.
    Clips,
}

const ROWS: [Rows; 3] = [
    Rows {
        kind: Kind {
            family: "Micro-Fit_3.0",
            series: "43045",
            end: "10",
            places: TO_12,
            pitch: 3.0,
            longer: 6.65,
            depth: [-12.385, -2.475],
            is_flat: true,
            models: 0,
        },
        contact: [2.315, 2.92],
        hold: Hold::Nails(-7.785),
    },
    Rows {
        kind: Kind {
            family: "Micro-Fit_3.0",
            series: "43045",
            end: "15",
            places: TO_12,
            pitch: 3.0,
            longer: 6.65,
            depth: [-3.94, 4.83],
            is_flat: false,
            models: 0,
        },
        contact: [4.7, 2.54],
        hold: Hold::Clips,
    },
    Rows {
        kind: Kind {
            family: "Micro-Fit_3.0",
            series: "43045",
            end: "18",
            places: TO_12,
            pitch: 3.0,
            longer: 6.65,
            depth: [-3.94, 4.83],
            is_flat: false,
            models: 0,
        },
        contact: [4.7, 2.54],
        hold: Hold::Nails(0.0),
    },
];

impl Rows {
    fn plug(&self, places: usize) -> Plug {
        let Rows { kind, contact: [far, long], hold } = self;
        let left = (places - 1) as f64 * kind.pitch / -2.0;
        let mut pads: Vec<Pad> = (0..2 * places)
            .map(|i| Pad {
                number: (i + 1).to_string(),
                at: (left + (i % places) as f64 * kind.pitch, if i < places { -far } else { *far }),
                size: (1.27, *long),
                hole: None,
            })
            .collect();
        let tabs = match hold {
            Hold::Nails(y) => {
                let x = left - 3.885;
                pads.extend([x, -x].map(|x| Pad {
                    number: "MP".to_owned(),
                    at: (x, *y),
                    size: (3.43, 1.65),
                    hole: None,
                }));
                "-1MP"
            }
            Hold::Clips => {
                let x = left - 2.15;
                pads.extend([x, -x].map(|x| Pad::boss((x, 0.0), 2.41)));
                ""
            }
        };
        kind.plug(places, 2, tabs, left, pads)
    }
}

/// Nano-Fit, with its contacts one below the other: two rows upright (SD-105310), or one row that lies
/// (SD-105313).
fn nano(places: usize, is_flat: bool) -> Plug {
    const PITCH: f64 = 2.5;
    let rows = if is_flat { 1 } else { 2 };
    let long = (places - 1) as f64 * PITCH;
    let size = if is_flat { (2.2, 1.7) } else { (1.7, 1.7) };
    let mut pads: Vec<Pad> = (0..rows * places)
        .map(|i| Pad {
            number: (i + 1).to_string(),
            at: ((i / places) as f64 * PITCH, (i % places) as f64 * PITCH),
            size,
            hole: Some(1.2),
        })
        .collect();
    if is_flat {
        pads.extend([0.0, long].map(|y| Pad::boss((7.18, y), 1.6)));
    } else {
        // Between two contacts: with an odd number of them that is half a step above the middle.
        let y = if places % 2 == 1 { (long - PITCH) / 2.0 } else { long / 2.0 };
        pads.push(Pad::boss((-1.34, y), 1.3));
    }
    let count = rows * places;
    let (series, side) = if is_flat { ("105313", "Horizontal") } else { ("105310", "Vertical") };
    // The one that lies must keep 12 mm free, 10.38 of them in front of the contacts.
    let [back, front] = if is_flat { [-1.62, 10.38] } else { [-4.6, 4.24] };
    Plug {
        library: "Connector_Molex",
        name: format!("Molex_Nano-Fit_{series}-xx{count:02}_{rows}x{places:02}_P2.50mm_{side}"),
        about: format!(
            "Header of Molex, Nano-Fit, {series}, {count} contacts, pitch 2.5 mm, {}, sizes by Molex",
            if is_flat { "the cable leaves along the board" } else { "the cable goes up" }
        ),
        tags: "connector Molex header",
        body: [(back, -1.72), (front, long + 1.72)],
        pads,
        has_model: false,
        key: 0.0,
    }
}

pub(crate) fn all() -> Vec<(String, String)> {
    let through = THROUGH.iter().flat_map(|t| t.kind.places.iter().map(|&n| t.plug(n)));
    let flat = FLAT.iter().flat_map(|f| f.kind.places.iter().map(|&n| f.plug(n)));
    let rows = ROWS.iter().flat_map(|r| r.kind.places.iter().map(|&n| r.plug(n)));
    let nano = (2..=8).flat_map(|n| [false, true].map(|is_flat| nano(n, is_flat)));
    through.chain(flat).chain(rows).chain(nano).map(Plug::file).collect()
}
