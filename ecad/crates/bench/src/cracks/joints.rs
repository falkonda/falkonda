//! How each part hangs on its solder: by what its footprint is called, its pads, and its body as it is drawn.

use super::rules::{BALL, CERAMIC_GROWS, FILLET, Grip, LEADS_LESS, PLASTIC_LESS, SILICON_GROWS, THIN, TSOP_LESS};
use crate::view::View;
use ecad_board::{Footprint, Layer, PadKind, PadShape};
use ecad_geom::{Geometry, MM, Pt, Rect};
use ecad_roles::Kind;

/// What kind of solder joint it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hung {
    /// Solder at both ends of a chip out of ceramic.
    Chip,
    /// A ceramic case without leads, such as an oscillator.
    Case,
    /// Balls of this many millimetres below a package.
    Balls(f64),
    /// Balls below a bare chip.
    Bare(f64),
    /// A plastic package without leads.
    Flat,
    Leads,
    /// A thin package with leads at its short sides, TSOP.
    Thin,
}

impl Hung {
    pub fn says(self) -> &'static str {
        match self {
            Hung::Chip => "soldered at both ends",
            Hung::Case => "ceramic without leads",
            Hung::Balls(_) => "on balls",
            Hung::Bare(_) => "bare chip on balls",
            Hung::Flat => "without leads",
            Hung::Leads | Hung::Thin => "on leads",
        }
    }

    pub fn grip(self) -> Grip {
        match self {
            Hung::Chip | Hung::Flat => Grip::Ends,
            Hung::Case => Grip::Ceramic,
            Hung::Balls(_) | Hung::Bare(_) => Grip::Balls,
            Hung::Leads | Hung::Thin => Grip::Leads,
        }
    }

    /// The longest in mm that was in a test that the rules were held against.
    pub fn tested(self) -> f64 {
        match self {
            Hung::Chip => 6.5,
            Hung::Case | Hung::Balls(_) => 17.0,
            Hung::Bare(_) => 10.0,
            Hung::Flat => 9.0,
            Hung::Leads | Hung::Thin => 20.0,
        }
    }

    /// How much less it grows than a board that grows by `board`, and the height of solder that counts.
    pub fn grows(self, board: f64) -> (f64, f64) {
        // What plastic packages lack was found on FR4.
        let plastic = |less: f64| (board - (super::rules::FR4_GROWS - less)).abs();
        match self {
            Hung::Chip | Hung::Case => (board - CERAMIC_GROWS, FILLET),
            Hung::Balls(ball) => (plastic(PLASTIC_LESS), BALL * ball),
            Hung::Bare(ball) => (board - SILICON_GROWS, BALL * ball),
            Hung::Flat => (plastic(PLASTIC_LESS), THIN),
            Hung::Leads => (plastic(LEADS_LESS), FILLET),
            Hung::Thin => (plastic(TSOP_LESS), FILLET),
        }
    }
}

/// Why a part has no number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Holes,
    Hands,
    Module,
    Large,
}

impl Why {
    pub fn says(self) -> &'static str {
        match self {
            Why::Holes => "stands in holes that are filled with solder, which lasts longer than all joints on the surface. If it is heavy and stands on thin wires, glue it",
            Why::Hands => "what hands, plugs and cables do to it isn't worked out",
            Why::Module => "is a board on the board, of which no test was found",
            Why::Large => "is much larger than anything that was tested",
        }
    }
}

/// A part on its solder.
#[derive(Clone, PartialEq, Debug)]
pub struct Joint {
    pub part: u32,
    pub hung: Hung,
    /// The middle of its body on the board, in mm.
    pub at: [f64; 2],
    /// Its longer and its shorter side.
    pub size: [f64; 2],
    /// The direction of the longer side on the board, in radians.
    pub along: f64,
    /// From the middle to the last solder, in mm.
    pub far: f64,
    /// A ceramic capacitor that cracks when it is bent, and not one with ends that give.
    pub is_brittle: bool,
}

impl Joint {
    /// Half of what it covers along the axes of the board.
    pub fn half(&self) -> [f64; 2] {
        let (s, c) = self.along.sin_cos();
        let [a, b] = self.size.map(|v| v / 2.0);
        [(a * c).abs() + (b * s).abs(), (a * s).abs() + (b * c).abs()]
    }
}

fn mm(v: f64) -> f64 {
    v / f64::from(MM)
}

pub fn place(p: Pt) -> [f64; 2] {
    [mm(f64::from(p.x)), mm(f64::from(p.y))]
}

/// Around the body of a part as it is drawn, in its own directions. Without a drawing, around its pads.
fn body(f: &Footprint) -> Rect {
    let fab = if f.side == Layer::B_CU { Layer::B_FAB } else { Layer::F_FAB };
    let mut out = Rect::of([]);
    for s in f.shapes.iter().filter(|s| s.layers.contains(fab)) {
        let mut add = |p: &Pt| out.add(f.transform.invert(*p));
        match &s.geometry {
            Geometry::Line(a, b) => [a, b].into_iter().for_each(&mut add),
            Geometry::Rect { a, b, angle, .. } => {
                let far = *b - *a;
                let all = [Pt::default(), Pt { y: 0, ..far }, Pt { x: 0, ..far }, far];
                all.iter().for_each(|p| add(&(p.rotated(*angle) + *a)));
            }
            Geometry::Polygon(chain) => chain.points().iter().for_each(&mut add),
            Geometry::Circle { center, radius } => {
                let r = *radius;
                [(-r, -r), (r, r), (-r, r), (r, -r)].iter().for_each(|&(x, y)| add(&(Pt { x, y } + *center)));
            }
            _ => {}
        }
    }
    let pads = Rect::of(f.pads.iter().flat_map(|p| {
        let size = p.stack.on(f.side).size;
        let at = f.transform.invert(p.position);
        let r = size.x.min(size.y) / 2;
        [Pt { x: at.x - r, y: at.y - r }, Pt { x: at.x + r, y: at.y + r }]
    }));
    let is_fair = !out.is_empty() && {
        let ([a, b], [c, d]) = ([out.size().0, out.size().1], [pads.size().0, pads.size().1]);
        a * 3 > c && b * 3 > d && a < c * 4 && b < d * 6
    };
    if is_fair { out } else { pads }
}

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

const BARE: [&str; 6] = ["WLCSP", "WLP", "DSBGA", "UCSP", "WCSP", "CSPBGA"];
const BALLS: [&str; 2] = ["BGA", "CSP"];
const CASES: [&str; 6] = ["CLCC", "CRYSTAL_SMD_", "OSCILLATOR_SMD_", "_LCC-", "RESONATOR", "CERAMIC_"];
const FLAT: [&str; 16] =
    ["QFN", "DFN", "LGA", "MLF", "MLP", "WSON", "VSON", "USON", "XSON", "X2SON", "HVSON", "SON-", "POWERPAK", "LFPAK", "SOT-553", "SOT-563"];
const MODULES: [&str; 11] = ["WROOM", "WROVER", "RF_MODULE", "ESP-12", "ESP32-", "MINI-1", "RFM9", "SX127", "MODULE", "_CM4", "_CM5"];
const ENDS_THAT_GIVE: [&str; 5] = ["FLEXITERM", "SOFT TERM", "FLEX TERM", "FLEXIBLE TERM", "OPEN MODE"];

/// What a part hangs on, or why nothing is told for it. `None` for what is no part.
pub(crate) fn joint(view: &View, part: u32) -> Option<Result<Joint, Why>> {
    let kind = view.part_kind(part);
    if kind.is_mechanical() || matches!(kind, Kind::TestPoint | Kind::NetTie | Kind::Jumper) || view.is_absent(part) {
        return None;
    }
    let f = view.footprint(part);
    let pads: Vec<_> = f.pads.iter().filter(|p| !matches!(p.kind, PadKind::Mechanical | PadKind::NonComponent)).collect();
    if pads.is_empty() || pads.iter().all(|p| p.kind == PadKind::Connector) {
        return None;
    }
    if pads.iter().any(|p| p.kind == PadKind::ThroughHole && p.stack.on(f.side).size.x > ecad_geom::MM * 9 / 10) {
        return Some(Err(Why::Holes));
    }
    if matches!(kind, Kind::Connector | Kind::Switch | Kind::Battery | Kind::Relay | Kind::Shield) {
        return Some(Err(Why::Hands));
    }
    let name = f.lib_id.to_uppercase();
    let all = body(f);
    if is_module(&name, all) {
        return Some(Err(Why::Module));
    }
    let (w, h) = all.size();
    let (w, h) = (mm(w as f64), mm(h as f64));
    let size = [w.max(h), w.min(h).max(0.1)];
    let middle = Pt { x: ((i64::from(all.min.x) + i64::from(all.max.x)) / 2) as i32, y: ((i64::from(all.min.y) + i64::from(all.max.y)) / 2) as i32 };
    let on_board = f.transform.apply(middle);
    let tip = f.transform.apply(if w >= h { Pt { x: middle.x + MM, ..middle } } else { Pt { y: middle.y + MM, ..middle } });
    let along = f64::from(tip.y - on_board.y).atan2(f64::from(tip.x - on_board.x));
    let own = |r: &&ecad_board::Pad| f.transform.invert(r.position);
    let far = pads.iter().map(|p| mm(own(&p).distance(middle))).fold(0.0, f64::max);
    let count = pads.len();
    let ball = || {
        let mut all: Vec<f64> = pads.iter().map(|p| mm(f64::from(p.stack.on(f.side).size.x))).collect();
        all.sort_by(f64::total_cmp);
        // Pads are made about 0.8 as large as the ball.
        all[all.len() / 2] / 0.8
    };
    let is_round = || pads.iter().filter(|p| matches!(p.stack.on(f.side).shape, PadShape::Circle)).count() * 10 > count * 9;
    let reaches_out = || {
        // Solder outside of the body on two sides belongs to leads.
        let out = |p: &&&ecad_board::Pad| {
            let at = own(p);
            let size = p.stack.on(f.side).size;
            let long = i64::from(size.x.max(size.y)) / 2;
            let beyond = |v: i32, min: i32, max: i32| (i64::from(min) - i64::from(v)).max(i64::from(v) - i64::from(max)) + long;
            beyond(at.x, all.min.x, all.max.x).max(beyond(at.y, all.min.y, all.max.y)) > i64::from(ecad_geom::MM * 7 / 10)
        };
        pads.iter().filter(out).count() * 2 > count
    };
    let is_two = count == 2 || matches!(kind, Kind::Resistor | Kind::Capacitor) && view.by_number(part).len() == 2;
    let polar = has(&name, &["CP_", "ELEC", "TANTAL", "EIA-", "7343", "CAPAE", "CAEM", "TRIMMER"]);
    let hung = match () {
        () if has(&name, &CASES) || kind == Kind::Crystal => Hung::Case,
        () if has(&name, &BARE) => Hung::Bare(ball()),
        () if has(&name, &BALLS) || count >= 16 && is_round() => Hung::Balls(ball()),
        () if name.contains("TSOP-") && !name.contains("TSSOP") && count >= 20 => Hung::Thin,
        () if is_two && !polar && !has(&name, &["SOD", "SMA", "SMB", "SMC", "DO-2"]) => match kind {
            // Coils with a body of their own stand on leads, and give.
            Kind::Inductor | Kind::Transformer if size[0] > 3.5 => Hung::Leads,
            _ => Hung::Chip,
        },
        () if polar || kind == Kind::Transformer => Hung::Leads,
        () if has(&name, &FLAT) => Hung::Flat,
        () if count <= 8 && has(&name, &["R_ARRAY", "C_ARRAY"]) => Hung::Chip,
        () if reaches_out() || has(&name, &["SOT", "SOIC", "SOP", "QFP", "TO-", "SC-", "SOD", "PLCC", "SO-"]) => Hung::Leads,
        () => Hung::Flat,
    };
    if size[0] > 3.0 * hung.tested() {
        return Some(Err(Why::Large));
    }
    let is_brittle = kind == Kind::Capacitor && hung == Hung::Chip && {
        let about = view.about(part);
        // Small ones are made of the other kind of ceramic, which bears much more.
        ecad_roles::value::farads(f.value()).is_none_or(|farads| farads > 1.1e-9) && !has(&about, &["C0G", "COG", "NP0", "NPO"]) && !has(&about, &ENDS_THAT_GIVE)
    };
    let far = if hung == Hung::Chip { size[0] / 2.0 } else { far.min(size[0].hypot(size[1]) / 2.0) };
    Some(Ok(Joint { part, hung, at: place(on_board), size, along, far, is_brittle }))
}

fn is_module(name: &str, body: Rect) -> bool {
    let (w, h) = body.size();
    has(name, &MODULES) && mm(w.min(h) as f64) > 8.0
}

/// About how much it weighs, in grams: what usual parts of its size and kind weigh.
pub(crate) fn grams(view: &View, part: u32, hung: Option<Hung>) -> f64 {
    let f = view.footprint(part);
    let all = body(f);
    let (w, h) = all.size();
    let area = mm(w as f64) * mm(h as f64);
    // The height in mm, and how heavy it is for its room, in g/cm³.
    let (high, dense): (f64, f64) = match hung {
        Some(Hung::Chip) => ((area.sqrt() * 0.5).min(2.5), 4.0),
        Some(Hung::Case | Hung::Bare(_)) => (0.9, 2.8),
        Some(Hung::Balls(_)) => (1.3, 2.0),
        Some(Hung::Flat) => (0.9, 2.5),
        Some(Hung::Leads | Hung::Thin) => (area.sqrt().clamp(0.9, 4.0) * 0.6, 2.2),
        None if is_module(&f.lib_id.to_uppercase(), all) => (3.0, 1.3),
        None => (area.sqrt().clamp(2.0, 12.0) * 0.8, 1.3),
    };
    area * high * dense * 1e-3
}
