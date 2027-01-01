//! Transistors and chips in round metal cans: TO-3, and those with a small tab at the edge of the flange.
//!
//! Sizes: MIL-HDBK-6100 (TO-3, TO-5, TO-18, TO-39, TO-46, TO-72), Renesas T3.B (TO-46), T3.C (TO-39), T8.C (eight
//! leads on 5.08 mm) and T10.B (ten leads on 5.84 mm), Central TO-18. TO-52 is a TO-18 that is less high. The tab
//! stands one step before lead 1, and the leads are counted against the clock, seen from above. TO-12, TO-33 and TO-75
//! have the can of a TO-39 and other counts of leads on 5.08 mm (JEDEC TO-205). Ten always stand on 5.84 mm. KiCad also has
//! TO-99, TO-78 and others with eight leads on 5.84 mm: no sheet that we found has that, so they stay KiCad's.

use crate::draw::{Page, ROOM, mm};
use crate::led::open_line;
use std::f64::consts::{PI, TAU};
use std::fmt::Write;

struct Can {
    name: &'static str,
    /// Flange, can, and the circle that the leads stand on.
    across: [f64; 3],
    /// How wide and long the tab is.
    tab: [f64; 2],
    /// Leads: how many, in how many steps around the circle, and at which.
    leads: &'static [(&'static str, u32, &'static [u32])],
    /// With a lens instead of a flat window too.
    has_lens: bool,
}

const TWO: (&str, u32, &[u32]) = ("2", 8, &[0, 4]);
const THREE: (&str, u32, &[u32]) = ("3", 8, &[0, 2, 4]);
const FOUR: (&str, u32, &[u32]) = ("4", 8, &[0, 2, 4, 6]);
const SIX: (&str, u32, &[u32]) = ("6", 8, &[0, 1, 2, 4, 5, 6]);
const EIGHT: (&str, u32, &[u32]) = ("8_PD5.08", 8, &[0, 1, 2, 3, 4, 5, 6, 7]);
const TEN: (&str, u32, &[u32]) = ("10", 10, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);

const SMALL_TAB: [f64; 2] = [1.17, 1.22];
const LARGE_TAB: [f64; 2] = [0.86, 1.14];

const CANS: [Can; 15] = [
    Can {
        name: "TO-18",
        across: [5.84, 4.95, 2.54],
        tab: SMALL_TAB,
        leads: &[TWO, THREE, FOUR],
        has_lens: true,
    },
    Can {
        name: "TO-46",
        across: [5.84, 4.95, 2.54],
        tab: SMALL_TAB,
        leads: &[TWO, THREE, FOUR],
        has_lens: false,
    },
    Can {
        name: "TO-52",
        across: [5.84, 4.95, 2.54],
        tab: SMALL_TAB,
        leads: &[TWO, THREE],
        has_lens: false,
    },
    Can {
        name: "TO-72",
        across: [5.84, 4.95, 2.54],
        tab: SMALL_TAB,
        leads: &[FOUR],
        has_lens: false,
    },
    Can {
        name: "TO-5",
        across: [9.4, 9.02, 5.08],
        tab: LARGE_TAB,
        leads: &[TWO, THREE, FOUR, SIX, EIGHT],
        has_lens: false,
    },
    Can {
        name: "TO-39",
        across: [9.4, 8.51, 5.08],
        tab: LARGE_TAB,
        leads: &[TWO, THREE, FOUR, SIX],
        has_lens: false,
    },
    Can {
        name: "TO-78",
        across: [9.4, 8.51, 5.08],
        tab: LARGE_TAB,
        leads: &[SIX],
        has_lens: false,
    },
    Can {
        name: "TO-99",
        across: [9.4, 8.51, 5.08],
        tab: LARGE_TAB,
        leads: &[SIX],
        has_lens: false,
    },
    Can {
        name: "TO-100",
        across: [9.52, 8.51, 5.84],
        tab: LARGE_TAB,
        leads: &[TEN],
        has_lens: false,
    },
    Can {
        name: "TO-12",
        across: [9.4, 8.51, 5.08],
        tab: LARGE_TAB,
        leads: &[FOUR],
        has_lens: false,
    },
    Can {
        name: "TO-33",
        across: [9.4, 8.51, 5.08],
        tab: LARGE_TAB,
        leads: &[FOUR],
        has_lens: false,
    },
    Can {
        name: "TO-75",
        across: [9.4, 8.51, 5.08],
        tab: LARGE_TAB,
        leads: &[SIX],
        has_lens: false,
    },
    Can {
        name: "TO-5",
        across: [9.52, 9.02, 5.84],
        tab: LARGE_TAB,
        leads: &[TEN],
        has_lens: false,
    },
    Can {
        name: "TO-39",
        across: [9.52, 8.51, 5.84],
        tab: LARGE_TAB,
        leads: &[TEN],
        has_lens: false,
    },
    Can {
        name: "TO-78",
        across: [9.52, 8.51, 5.84],
        tab: LARGE_TAB,
        leads: &[TEN],
        has_lens: false,
    },
];

/// Leads are up to 0.53 mm thick.
const HOLE: f64 = 0.7;
const PAD: f64 = 1.2;

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = vec![large()];
    for can in &CANS {
        for leads in can.leads {
            out.push(can.file(leads, ""));
            out.push(can.file(leads, "Window"));
            if can.has_lens {
                out.push(can.file(leads, "Lens"));
            }
        }
    }
    out
}

fn model(name: &str) -> String {
    format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/Package_TO_SOT_THT.3dshapes/{name}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    )
}

impl Can {
    fn file(&self, (count, steps, at): &(&str, u32, &[u32]), top: &str) -> (String, String) {
        let end = if top.is_empty() { String::new() } else { format!("_{top}") };
        let name = format!("{}-{count}{end}", self.name);
        let [flange, can, circle] = self.across;
        let middle = circle / 2.0;
        // Lead 1 is at the left, and the others follow below it.
        let spot = |step: f64, r: f64| {
            let t = PI - step * TAU / f64::from(*steps);
            (middle + r * t.cos(), r * t.sin())
        };
        let with = match top {
            "Window" => ", window in the lid",
            "Lens" => ", lens in the lid",
            _ => "",
        };
        let about = format!(
            "{}, metal can with {} leads on a circle of {} mm{with}",
            self.name,
            at.len(),
            mm(circle)
        );
        let outline = |more: f64| {
            let r = flange / 2.0 + more;
            let half = self.tab[0] / 2.0 + more;
            let tip = flange / 2.0 + self.tab[1] + more;
            // The tab, then round.
            let open = (half / r).asin();
            let t = PI + TAU / f64::from(*steps);
            let place = |along: f64, side: f64| {
                (middle + along * t.cos() - side * t.sin(), along * t.sin() + side * t.cos())
            };
            let mut points = vec![place(tip, -half), place(tip, half)];
            for i in 0..=72 {
                let a = t + open + (TAU - 2.0 * open) * f64::from(i) / 72.0;
                points.push((middle + r * a.cos(), r * a.sin()));
            }
            points
        };
        let r = flange / 2.0 + ROOM;
        let mut page = Page::part(&name, &about, "transistor metal can", middle, [-r - 0.6, r]);
        page.shape(&outline(ROOM), 0.05, "F.CrtYd");
        page.shape(&outline(0.0), 0.1, "F.Fab");
        let ring = |r: f64| -> Vec<(f64, f64)> {
            (0..48)
                .map(|i| f64::from(i) * TAU / 48.0)
                .map(|t| (middle + r * t.cos(), r * t.sin()))
                .collect()
        };
        page.shape(&ring(can / 2.0), 0.1, "F.Fab");
        if !top.is_empty() {
            page.shape(&ring(can / 3.0), 0.1, "F.Fab");
        }
        let pads: Vec<(f64, f64, f64)> = at
            .iter()
            .enumerate()
            .map(|(i, &step)| {
                let (x, y) = spot(f64::from(step), circle / 2.0);
                (x, y, if i == 0 { PAD + 0.4 } else { PAD })
            })
            .collect();
        let clear = |x: f64, y: f64| {
            pads.iter().all(|&(px, py, wide)| {
                (x - px).abs() > wide / 2.0 + 0.2 || (y - py).abs() > PAD / 2.0 + 0.2
            })
        };
        let around = outline(0.11);
        for (i, &from) in around.iter().enumerate() {
            open_line(&mut page, from, around[(i + 1) % around.len()], &clear);
        }
        for (i, (x, y, wide)) in pads.iter().enumerate() {
            let shape = if i == 0 { "oval" } else { "circle" };
            page.add(&format!(
                "(pad \"{}\" thru_hole {shape} (at {} {}) (size {} {}) (drill {}) \
                 (layers \"*.Cu\" \"*.Mask\"))",
                i + 1,
                mm(*x),
                mm(*y),
                mm(*wide),
                mm(PAD),
                mm(HOLE)
            ));
        }
        // KiCad has bodies for these.
        if matches!(*count, "2" | "3") {
            page.add(&model(&name));
        }
        (name, page.write())
    }
}

/// TO-3: a flange like a leaf, with a screw at each end, that is the third connection.
fn large() -> (String, String) {
    let name = "TO-3";
    let about = "TO-3, large metal can with two leads, the can itself is 3 and is screwed on";
    let pins = [[0.0, 0.0], [0.0, 10.92]];
    let screws = [[-13.3, 5.45], [16.9, 5.45]];
    let y = 5.46;
    let x = (screws[0][0] + screws[1][0]) / 2.0;
    let far = (screws[1][0] - screws[0][0]) / 2.0;
    let outline = |more: f64| {
        // Round about the middle and about each screw, with straight edges that touch both.
        let [r, end] = [13.34 + more, 4.78 + more];
        let turn = ((r - end) / far).acos();
        let mut points = Vec::new();
        let mut arc = |cx: f64, r: f64, from: f64, to: f64| {
            for i in 0..=24 {
                let t = from + (to - from) * f64::from(i) / 24.0;
                points.push((cx + r * t.cos(), y + r * t.sin()));
            }
        };
        arc(x + far, end, -turn, turn);
        arc(x, r, turn, PI - turn);
        arc(x - far, end, PI - turn, PI + turn);
        arc(x, r, PI + turn, TAU - turn);
        points
    };
    let (top, bottom) = (y - 13.34 - ROOM, y + 13.34 + ROOM);
    let mut page = Page::part(name, about, "transistor metal can", x, [top, bottom]);
    page.shape(&outline(ROOM), 0.05, "F.CrtYd");
    page.shape(&outline(0.0), 0.1, "F.Fab");
    page.shape(&outline(0.11), 0.12, "F.SilkS");
    let can: Vec<_> = (0..72)
        .map(|i| f64::from(i) * TAU / 72.0)
        .map(|t| (x + 11.11 * t.cos(), y + 11.11 * t.sin()))
        .collect();
    page.shape(&can, 0.1, "F.Fab");
    let mut out = String::new();
    for (number, shape, [x, y], pad, hole) in [
        ("1", "rect", pins[0], 2.6, 1.3),
        ("2", "circle", pins[1], 2.6, 1.3),
        ("3", "circle", screws[0], 6.35, 4.0),
        ("3", "circle", screws[1], 6.35, 4.0),
    ] {
        let _ = write!(
            out,
            "(pad \"{number}\" thru_hole {shape} (at {} {}) (size {2} {2}) (drill {3}) \
             (layers \"*.Cu\" \"*.Mask\"))",
            mm(x),
            mm(y),
            mm(pad),
            mm(hole)
        );
    }
    page.add(&out);
    page.add(&model(name));
    (name.to_owned(), page.write())
}
