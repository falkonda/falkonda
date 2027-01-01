//! Power parts with leads through the board and a tab for the screw: TO-220, the same all in plastic
//! (TO-220F), TO-247, TO-264, TO-218 and TO-126. Upright, or lying with the tab down or up. TO-251 and TO-262 are upright only.

use crate::draw::{Page, ROOM, mm};
use std::fmt::Write;

struct Case {
    name: &'static str,
    /// From lead to lead, where there are three.
    pitch: f64,
    /// The widest lead, and the thickest.
    lead: [f64; 2],
    hole: f64,
    /// Along the row, and across.
    pad: [f64; 2],
    /// The body: how wide, how high with the tab, how far it reaches behind the leads and in front.
    wide: f64,
    high: f64,
    reach: [f64; 2],
    /// Where the tab begins, from the lower end of the body. In plastic there is none.
    tab: Option<f64>,
    /// Lying: from the leads to the body, and to the hole for the screw. The bend is behind the wide
    /// part of the leads.
    bend: f64,
    screw: [f64; 2],
    /// How thick the metal at the back is.
    metal: f64,
    leads: &'static [u32],
    ways: &'static [&'static str],
}

const UP: &[&str] = &["Vertical"];
const WAYS: &[&str] = &["Vertical", "Horizontal_TabDown", "Horizontal_TabUp"];

/// Vishay TO-220AB (92506) and TO-220AC (95221), JEDEC; Alpha & Omega TO-220F (PO-00059) and TO-247
/// (PO-00146) with Nexperia SOT429-2. The sheets don't say in words whether they measure to the
/// middle or to the face of a lead, so the body reaches as far as either would let it.
/// TO-247 with 4 leads: Alpha & Omega PO-00341, in the case of that with 3. TO-264: Littelfuse, whose leads
/// are wide for up to 2.59 mm. TO-218: Vishay, upright only, as its sheet does not say how high the body is.
/// TO-126: Diodes TO126 and NXP SOT32, leads up to 0.88 by 0.60 mm, 1.07 mm from corner to corner, too much for
/// KiCad's holes of 1.0 mm. TO-251 and TO-262: MCC.
const CASES: [Case; 9] = [
    Case {
        name: "TO-220",
        pitch: 2.54,
        lead: [1.01, 0.61],
        hole: 1.3,
        pad: [1.905, 2.0],
        wide: 10.51,
        high: 15.86,
        reach: [3.2, 2.1],
        tab: Some(9.02),
        bend: 4.05,
        screw: [16.66, 3.5],
        metal: 1.34,
        leads: &[2, 3, 4],
        ways: WAYS,
    },
    Case {
        name: "TO-220F",
        pitch: 2.54,
        lead: [0.79, 0.74],
        hole: 1.2,
        pad: [1.905, 2.0],
        wide: 10.36,
        high: 16.07,
        reach: [3.2, 2.56],
        tab: None,
        bend: 3.0,
        screw: [15.8, 3.5],
        metal: 1.34,
        leads: &[2, 3],
        ways: WAYS,
    },
    Case {
        name: "TO-247",
        pitch: 5.45,
        lead: [1.33, 0.68],
        hole: 1.7,
        pad: [2.5, 4.5],
        wide: 16.13,
        high: 21.1,
        reach: [2.85, 2.9],
        tab: None,
        bend: 4.5,
        screw: [19.86, 3.6],
        metal: 1.34,
        leads: &[2, 3],
        ways: WAYS,
    },
    Case {
        name: "TO-247",
        pitch: 5.08,
        lead: [1.27, 0.67],
        hole: 1.7,
        pad: [2.04, 4.5],
        wide: 16.07,
        high: 21.1,
        reach: [2.85, 2.9],
        tab: None,
        bend: 4.5,
        screw: [19.86, 3.6],
        metal: 1.34,
        leads: &[4],
        ways: WAYS,
    },
    Case {
        name: "TO-264",
        pitch: 5.45,
        lead: [1.42, 0.83],
        hole: 1.8,
        pad: [2.7, 4.5],
        wide: 19.96,
        high: 26.16,
        reach: [2.89, 2.59],
        tab: None,
        bend: 5.2,
        screw: [25.07, 3.3],
        metal: 2.05,
        leads: &[2, 3],
        ways: WAYS,
    },
    Case {
        name: "TO-218",
        pitch: 5.5,
        lead: [1.24, 0.65],
        hole: 1.6,
        pad: [2.5, 3.5],
        wide: 15.43,
        high: 0.0,
        reach: [3.17, 1.76],
        tab: None,
        bend: 0.0,
        screw: [0.0, 0.0],
        metal: 1.35,
        leads: &[2, 3],
        ways: UP,
    },
    Case {
        name: "TO-126",
        pitch: 2.28,
        lead: [0.88, 0.6],
        hole: 1.2,
        pad: [1.71, 1.8],
        wide: 8.2,
        high: 11.2,
        reach: [1.84, 1.84],
        tab: None,
        bend: 3.8,
        screw: [11.1, 3.2],
        metal: 0.0,
        leads: &[3],
        ways: WAYS,
    },
    Case {
        name: "TO-251",
        pitch: 2.29,
        lead: [0.7, 0.58],
        hole: 1.1,
        pad: [1.7175, 1.8],
        wide: 6.65,
        high: 7.0,
        reach: [1.35, 1.35],
        tab: None,
        bend: 0.0,
        screw: [0.0, 0.0],
        metal: 0.58,
        leads: &[2, 3],
        ways: UP,
    },
    Case {
        name: "TO-262",
        pitch: 2.54,
        lead: [0.8, 0.47],
        hole: 1.1,
        pad: [1.905, 2.0],
        wide: 10.2,
        high: 10.0,
        reach: [3.2, 2.1],
        tab: None,
        bend: 0.0,
        screw: [0.0, 0.0],
        metal: 1.3,
        leads: &[3],
        ways: UP,
    },
];

pub(crate) fn all() -> Vec<(String, String)> {
    let one = |case: &Case| {
        let file = |&leads: &u32| case.ways.iter().map(move |way| case.file(leads, way));
        case.leads.iter().flat_map(file).collect::<Vec<_>>()
    };
    CASES.iter().flat_map(one).chain(STAGGERED.iter().map(Staggered::file)).collect()
}

impl Case {
    fn file(&self, leads: u32, way: &str) -> (String, String) {
        let corner = self.lead[0].hypot(self.lead[1]);
        assert!(self.hole - corner > 0.1, "{}: the lead does not fit", self.name);
        let name = format!("{}-{leads}_{way}", self.name);
        let is_up = way == "Vertical";
        // Where the body lies: before the leads or behind them.
        let side = if way.ends_with("TabUp") { 1.0 } else { -1.0 };
        let stands = match way {
            "Vertical" => "upright",
            "Horizontal_TabUp" => "lying with the tab up",
            _ => "lying with the tab down",
        };
        let about = format!("{}, {leads} leads through the board, {stands}", self.name);
        // With two leads the middle one is missing.
        let at: Vec<f64> = match leads {
            2 => vec![0.0, 2.0 * self.pitch],
            // The first stands apart from the others.
            4 if self.name == "TO-247" => [0.0, 1.0, 1.5, 2.0].map(|n| n * self.pitch).into(),
            _ => (0..leads).map(|n| f64::from(n) * self.pitch).collect(),
        };
        let middle = at[at.len() - 1] / 2.0;
        let half = self.wide / 2.0;
        let (left, right) = (middle - half, middle + half);
        let (from, to) = if is_up {
            (-self.reach[0], self.reach[1])
        } else {
            let (near, far) = (side * self.bend, side * (self.bend + self.high));
            (near.min(far), near.max(far))
        };
        let [long, tall] = self.pad;
        let top = from.min(-tall / 2.0) - ROOM;
        let bottom = to.max(tall / 2.0) + ROOM;
        let tags = "transistor tab";
        let mut page = Page::part(&name, &about, tags, middle, [top, bottom]);
        let (a, b) = (left - ROOM, right + ROOM);
        page.shape(&[(a, top), (b, top), (b, bottom), (a, bottom)], 0.05, "F.CrtYd");
        page.shape(&[(left, from), (right, from), (right, to), (left, to)], 0.1, "F.Fab");
        let clear = tall / 2.0 + 0.26;
        if is_up {
            // The metal at the back.
            let metal = from + self.metal;
            if self.metal > 0.0 {
                page.line((left, metal), (right, metal), 0.1, "F.Fab");
            }
            let (a, b) = (left - 0.11, right + 0.11);
            let (up, down) = (from - 0.11, to + 0.11);
            // The large pads reach out from under the body.
            for y in [up, down] {
                if y.abs() >= clear {
                    page.line((a, y), (b, y), 0.12, "F.SilkS");
                    continue;
                }
                let mut start = a;
                for x in &at {
                    page.line((start, y), (x - long / 2.0 - 0.26, y), 0.12, "F.SilkS");
                    start = x + long / 2.0 + 0.26;
                }
                page.line((start, y), (b, y), 0.12, "F.SilkS");
            }
            page.line((a, up), (a, down), 0.12, "F.SilkS");
            page.line((b, up), (b, down), 0.12, "F.SilkS");
            // The back, where the pads leave room for it.
            if self.metal > 0.0 && -metal >= clear {
                page.line((a, metal), (b, metal), 0.12, "F.SilkS");
            }
        } else {
            let y = side * self.bend;
            for &x in &at {
                for edge in [-0.5, 0.5] {
                    let x = x + edge * self.lead[0];
                    page.line((x, 0.0), (x, y), 0.1, "F.Fab");
                    page.line((x, side * clear), (x, y - side * 0.11), 0.12, "F.SilkS");
                }
            }
            if let Some(tab) = self.tab {
                let y = side * (self.bend + tab);
                page.line((left, y), (right, y), 0.1, "F.Fab");
            }
            let (a, b) = (left - 0.11, right + 0.11);
            let (up, down) = (from - 0.11, to + 0.11);
            page.shape(&[(a, up), (b, up), (b, down), (a, down)], 0.12, "F.SilkS");
        }
        let mut text = String::new();
        if !is_up {
            let _ = write!(
                text,
                "(pad \"\" np_thru_hole circle (at {} {}) (size {2} {2}) (drill {2}) \
                 (layers \"*.Cu\" \"*.Mask\"))",
                mm(middle),
                mm(side * self.screw[0]),
                mm(self.screw[1])
            );
        }
        // Round pads where there is room for them.
        let long = if leads == 2 { long.max(2.0) } else { long };
        for (i, x) in at.iter().enumerate() {
            let shape = match i {
                0 => "roundrect",
                _ if long == tall => "circle",
                _ => "oval",
            };
            let round = if i == 0 { " (roundrect_rratio 0.1)" } else { "" };
            let _ = write!(
                text,
                "(pad \"{}\" thru_hole {shape} (at {} 0) (size {} {}) (drill {}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){round})",
                i + 1,
                mm(*x),
                mm(long),
                mm(tall),
                mm(self.hole)
            );
        }
        // KiCad has these two lying only without a body, and no TO-220 with 4 leads.
        if is_up || (self.name == "TO-220" && leads != 4) {
            let _ = write!(
                text,
                "(model \"${{KICAD10_3DMODEL_DIR}}/Package_TO_SOT_THT.3dshapes/{name}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&text);
        (name, page.write())
    }
}

/// Many leads in two rows, every other one bent further.
struct Staggered {
    case: &'static str,
    leads: u32,
    /// From lead to lead in one row, and between the rows, as the name has them.
    pitch: &'static str,
    rows: &'static str,
    /// Whether the even leads are those nearer to the front.
    is_even: bool,
    /// From the front row to the body.
    to_body: &'static str,
    is_up: bool,
    hole: f64,
    /// The body: how wide, how thick, how high, and from its lower end to the hole for the screw.
    size: [f64; 4],
    source: &'static str,
}

/// Linear Technology T5 and T7: leads up to 0.965 and 0.914 by 0.584 mm, 1.13 and 1.09 mm from corner to
/// corner, too much for KiCad's holes of 1.1 mm.
const T5: [f64; 4] = [10.54, 4.57, 15.75, 0.0];
/// STMicroelectronics Multiwatt15: leads up to 0.75 by 0.55 mm. The screw is 20.57 mm in front of the first row and
/// 5.84 mm of that are leads.
const MULTIWATT: [f64; 4] = [20.2, 5.0, 17.75, 14.7];

/// The same lying: from the lower end of the body to the screw it is 11.3 to 13.3 mm (Vishay 92506).
const LYING: [f64; 4] = [10.54, 4.57, 15.75, 12.85];

const STAGGERED: [Staggered; 21] = [
    Staggered::up("TO-220", 4, ["5.08", "3.7", "3.8"], false, 1.3, T5, "TO-220"),
    Staggered::up("TO-220", 4, ["5.08", "3.7", "3.8"], true, 1.3, T5, "TO-220"),
    Staggered::down("TO-220", 4, ["5.08", "3.8", "5.85"], false, 1.3, LYING, "TO-220"),
    Staggered::down("TO-220", 4, ["5.08", "3.8", "5.85"], true, 1.3, LYING, "TO-220"),
    Staggered::down("TO-220", 5, ["3.4", "3.8", "7.13"], false, 1.3, LYING, "TO-220"),
    Staggered::down("TO-220", 5, ["3.4", "3.8", "7.13"], true, 1.3, LYING, "TO-220"),
    Staggered::down("TO-220", 7, ["2.54", "3.8", "5.85"], false, 1.2, LYING, "TO-220"),
    Staggered::down("TO-220", 7, ["2.54", "3.8", "5.85"], true, 1.2, LYING, "TO-220"),
    Staggered::down("TO-220", 11, ["3.4", "2.54", "5.84"], false, 1.2, MULTIWATT, "Multiwatt11 H"),
    Staggered::down("TO-220", 11, ["3.4", "2.54", "5.84"], true, 1.2, MULTIWATT, "Multiwatt11 H"),
    Staggered::up("TO-220", 5, ["3.4", "3.7", "3.8"], false, 1.3, T5, "Linear Technology T5"),
    Staggered::up("TO-220", 5, ["3.4", "3.7", "3.8"], true, 1.3, T5, "Linear Technology T5"),
    Staggered::up("TO-220", 7, ["2.54", "3.7", "3.8"], false, 1.2, T5, "Linear Technology T7"),
    Staggered::up("TO-220", 7, ["2.54", "3.7", "3.8"], true, 1.2, T5, "Linear Technology T7"),
    Staggered::up("TO-220", 7, ["2.54", "5.08", "3.08"], false, 1.2, T5, "Linear Technology T7"),
    // The same body, with leads up to 0.95 by 0.55 mm.
    Staggered::up("TO-220", 11, ["3.4", "5.08", "4.58"], false, 1.2, MULTIWATT, "Multiwatt11 V"),
    Staggered::up("TO-220", 11, ["3.4", "5.08", "4.58"], true, 1.2, MULTIWATT, "Multiwatt11 V"),
    Staggered::up("TO-220", 15, ["2.54", "5.08", "4.58"], false, 1.05, MULTIWATT, "Multiwatt15 V"),
    Staggered::up("TO-220", 15, ["2.54", "5.08", "4.58"], true, 1.05, MULTIWATT, "Multiwatt15 V"),
    Staggered::down(
        "TO-220",
        15,
        ["2.54", "2.54", "5.84"],
        false,
        1.05,
        MULTIWATT,
        "Multiwatt15 H",
    ),
    Staggered::down("TO-220", 15, ["2.54", "2.54", "5.84"], true, 1.05, MULTIWATT, "Multiwatt15 H"),
];

impl Staggered {
    const fn up(
        case: &'static str,
        leads: u32,
        [pitch, rows, to_body]: [&'static str; 3],
        is_even: bool,
        hole: f64,
        size: [f64; 4],
        source: &'static str,
    ) -> Self {
        Self { case, leads, pitch, rows, is_even, to_body, is_up: true, hole, size, source }
    }

    const fn down(
        case: &'static str,
        leads: u32,
        name: [&'static str; 3],
        is_even: bool,
        hole: f64,
        size: [f64; 4],
        source: &'static str,
    ) -> Self {
        let up = Self::up(case, leads, name, is_even, hole, size, source);
        Self { is_up: false, ..up }
    }

    fn file(&self) -> (String, String) {
        let Self { case, leads, pitch, rows, to_body, source, .. } = self;
        let which = if self.is_even { "Even" } else { "Odd" };
        let way = if self.is_up { "Vertical" } else { "TabDown" };
        let name = format!("{case}-{leads}_P{pitch}x{rows}mm_Stagger{which}_Lead{to_body}mm_{way}");
        let stands = if self.is_up { "upright" } else { "lying with the tab down" };
        let about = format!(
            "{case}, {leads} leads in two rows {rows} mm apart, {pitch} mm from lead to lead, {stands}, {source}"
        );
        let [step, apart, gap] =
            [pitch, rows, to_body].map(|n| n.parse::<f64>().expect("a number in a name"));
        // The odd leads are at 0, the others in front of them or behind.
        let other = if self.is_even { apart } else { -apart };
        let at: Vec<(f64, f64)> = (0..*leads)
            .map(|i| (f64::from(i) * step / 2.0, if i % 2 == 1 { other } else { 0.0 }))
            .collect();
        let middle = f64::from(leads - 1) * step / 4.0;
        let [wide, thick, high, screw] = self.size;
        let near = other.max(0.0) - gap;
        let far = near - if self.is_up { thick } else { high };
        let (left, right) = (middle - wide / 2.0, middle + wide / 2.0);
        const PAD: f64 = 1.8;
        let (top, bottom) = (far - ROOM, other.max(0.0) + PAD / 2.0 + ROOM);
        let mut page = Page::part(&name, &about, "transistor tab", middle, [top, bottom]);
        let (a, b) = (left - ROOM, right + ROOM);
        page.shape(&[(a, top), (b, top), (b, bottom), (a, bottom)], 0.05, "F.CrtYd");
        page.shape(&[(left, far), (right, far), (right, near), (left, near)], 0.1, "F.Fab");
        for &(x, y) in at.iter().filter(|p| p.1 > near) {
            page.line((x, near), (x, y), 0.1, "F.Fab");
        }
        let (a, b) = (left - 0.11, right + 0.11);
        let (up, down) = (far - 0.11, near + 0.11);
        page.line((a, up), (b, up), 0.12, "F.SilkS");
        page.line((a, up), (a, down), 0.12, "F.SilkS");
        page.line((b, up), (b, down), 0.12, "F.SilkS");
        // The front is open where pads are.
        let mut start = a;
        for &(x, y) in &at {
            let away = PAD / 2.0 + 0.26;
            if (y - down).abs() >= away {
                continue;
            }
            if x - away > start + 0.2 {
                page.line((start, down), (x - away, down), 0.12, "F.SilkS");
            }
            start = x + away;
        }
        page.line((start, down), (b, down), 0.12, "F.SilkS");
        let mut text = String::new();
        if !self.is_up {
            let _ = write!(
                text,
                "(pad \"\" np_thru_hole circle (at {} {}) (size 3.5 3.5) (drill 3.5) \
                 (layers \"*.Cu\" \"*.Mask\"))",
                mm(middle),
                mm(near - screw)
            );
        }
        for (i, (x, y)) in at.iter().enumerate() {
            let shape =
                if i == 0 { ("roundrect", " (roundrect_rratio 0.1)") } else { ("circle", "") };
            let _ = write!(
                text,
                "(pad \"{}\" thru_hole {} (at {} {}) (size {PAD} {PAD}) (drill {}) \
                 (layers \"*.Cu\" \"*.Mask\") (remove_unused_layers no){})",
                i + 1,
                shape.0,
                mm(*x),
                mm(*y),
                mm(self.hole),
                shape.1
            );
        }
        if self.is_up && [5, 11].contains(leads) {
            let _ = write!(
                text,
                "(model \"${{KICAD10_3DMODEL_DIR}}/Package_TO_SOT_THT.3dshapes/{name}.step\" \
                 (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
            );
        }
        page.add(&text);
        (name, page.write())
    }
}
