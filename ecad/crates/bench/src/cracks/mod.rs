//! Which solder joints crack first, and when: from warm and cold in turn, from shaking, and from a fall. And what helps, each
//! idea worked out on the same board.
//!
//! The rules with their sources and tests are in [`rules`], the board that swings in [`plate`], what it has to bear in
//! [`uses`], and how each part hangs on it in [`joints`].

pub mod joints;
pub mod plate;
#[cfg(test)]
mod proof;
pub mod rules;
pub mod shake;
pub mod uses;

use crate::report::Runs;
use crate::{Bench, Settings, State, all_pins, filled};
use ecad_board::{Board, Layer, PadKind};
use ecad_geom::{Geometry, Pt};
use ecad_heat::Body;
use ecad_roles::Kind;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
pub use joints::{Hung, Joint, Why};
use plate::{Hold, Plate, Stuff, Weight};
use rayon::prelude::*;
use rules::{FIRST_SHAKEN, FIRST_WARM, Solder};
use shake::{Shake, each, hardest, hit, swing};
pub use uses::{Use, Warmth};

/// Nothing is promised for longer, in years and in falls.
pub const MOST_YEARS: f64 = 50.0;
pub const MOST_FALLS: f64 = 1000.0;

/// What to say below each list.
pub const HOW_SURE: &str = "The rules were held against 66 published tests: 51 come out within a factor of two, 11 too short and 4 too long. Good for comparing and for finding the weak spot, but no promise.";

/// What cracks a joint.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Cause {
    Warmth,
    Shaking,
    Fall,
    /// A ceramic capacitor that breaks when the board is bent.
    Bent,
}

impl Cause {
    pub fn says(self) -> &'static str {
        match self {
            Cause::Warmth => "warm and cold",
            Cause::Shaking => "shaking",
            Cause::Fall => "falls",
            Cause::Bent => "a bent board",
        }
    }
}

/// How long one joint holds out: until it is cracked on 1 of 100 boards, and on half of them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    /// Its place in [`Joints::all`].
    pub joint: usize,
    /// In years, by warm and cold and by shaking together.
    pub years: Option<[f64; 2]>,
    /// Which of the two does more.
    pub cause: Cause,
    /// Alone, for half of the boards.
    pub warmth: Option<f64>,
    pub shaking: Option<f64>,
    pub falls: Option<[f64; 2]>,
    /// A ceramic capacitor: which part of what 1 in 100 breaks at it bears when a bent board is screwed flat, and in a fall.
    pub bent: Option<[f64; 2]>,
    /// By how many degrees it gets warmer and colder.
    pub swing: f64,
    /// How much the board is stretched below it when it is shaken, and in a fall, in millionths.
    pub stretch: [f64; 2],
}

impl Row {
    /// Whether something is wrong with it before its life has begun.
    pub fn is_broken(&self) -> bool {
        self.bent.is_some_and(|b| b[0] >= 1.0 || b[1] >= 1.0)
    }
}

/// A way on the board, seen from its front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Right,
    Down,
    Left,
    Up,
}

/// What can be done for a joint.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// A quarter turn.
    Turn,
    /// So many millimetres.
    Move(f64, Way),
    /// At this place, in mm.
    Screw([f64; 2]),
    /// Screws at the corners of a board that has none.
    Corners,
    /// From so many millimetres to so many.
    Thicker(f64, f64),
    /// A chip of this size.
    Smaller(&'static str),
    /// Its own warmth, from so many degrees to so many.
    Cooler(f64, f64),
    /// A package with leads.
    Leads,
    /// Instead of aluminium.
    Fr4,
    /// A capacitor with ends that give.
    Soft,
    Glue,
}

impl What {
    pub fn says(self) -> String {
        match self {
            What::Turn => "turn it by 90°".into(),
            What::Move(far, way) => {
                let way = match way {
                    Way::Right => "to the right",
                    Way::Down => "down",
                    Way::Left => "to the left",
                    Way::Up => "up",
                };
                format!("move it {far:.0} mm {way}, if there is room")
            }
            What::Screw([x, y]) => format!("one more screw beside it, at {x:.0}, {y:.0} mm"),
            What::Corners => "screws at the corners of the board".into(),
            What::Thicker(from, to) => format!("a board of {to} mm instead of {from:.1} mm"),
            What::Smaller(name) => format!("a smaller one, {name}, or several of them"),
            What::Cooler(from, to) => format!("keep it cooler: {to:.0} °C of warmth of its own instead of {from:.0} °C"),
            What::Leads => "the same in a package with leads, which give a little".into(),
            What::Fr4 => "a board out of FR4 instead of aluminium, if it stays as cool".into(),
            What::Soft => "one with ends that give (\"soft termination\"): in the tests they hardly ever broke".into(),
            What::Glue => "glue below it (underfill) or at its corners. It helps against all of it, but by how much depends on the glue: no number here".into(),
        }
    }
}

/// What makes a joint last longer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Help {
    pub what: What,
    /// How many times as long it then lasts. `None` where no source gives a number.
    pub gain: Option<f64>,
}

/// How the board is held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// By so many screws.
    Screws(usize),
    /// No screw hole: both of its shorter sides lie in something.
    Sides,
}

impl Held {
    pub fn says(self) -> String {
        match self {
            Held::Screws(n) => format!("held by its {n} screw holes"),
            Held::Sides => "without two screw holes, so it is taken as held at its shorter sides".to_owned(),
        }
    }
}

/// Where there is board, in steps of a millimetre.
#[derive(Clone, Debug)]
struct Shape {
    from: [f64; 2],
    to: [f64; 2],
    across: usize,
    there: Vec<bool>,
}

impl Shape {
    fn has(&self, at: [f64; 2]) -> bool {
        let [x, y] = [0, 1].map(|k| at[k] - self.from[k]);
        if x < 0.0 || y < 0.0 || x >= self.to[0] - self.from[0] || y >= self.to[1] - self.from[1] {
            return false;
        }
        self.there.get(y as usize * self.across + x as usize).copied().unwrap_or(false)
    }
}

/// All solder joints of a board with what doesn't hang on its use. From here on each use is quick.
pub struct Joints {
    pub all: Vec<Joint>,
    /// How many degrees each of them makes by itself.
    pub own: Vec<f64>,
    /// Why the warmth that parts make by themselves isn't counted, if it isn't.
    pub is_cold: Option<String>,
    /// Parts without a number, by why.
    pub unknown: Vec<(Why, Vec<u32>)>,
    /// The name and the value of each part of the board.
    pub parts: Vec<(String, String)>,
    pub held: Held,
    pub plate: Plate,
    /// What the board grows by, in millionths for each degree.
    grows: f64,
    shape: Shape,
    holds: Vec<Hold>,
    weights: Vec<Weight>,
    stuff: Stuff,
}

/// How many ways to swing are looked at.
const MODES: usize = 12;

/// How many times a swinging board outdoes its screws: 16, 17, 39 and 111 were measured on the boards of the tests in
/// [`rules`], and this lies in the middle of them, between 17 at 70 Hz and 40 at 400 Hz.
pub fn rings(hertz: f64) -> f64 {
    (2.0 * hertz.sqrt()).clamp(10.0, 60.0)
}

/// The same in a fall, as measured by T. Zhou and X. Fan, InterPACK2009-89018: it takes 7 % of its swing away.
fn rings_in_falls(_: f64) -> f64 {
    7.0
}

/// A fall from this height gives 1500 g for 0.5 ms (JESD22-B111, condition B), which is how fast something is after it.
const FALL: f64 = 1.1;
/// How far a board may be from flat, as a part of its length: 0.75 % with parts on its surface (IPC-6012, as told by
/// <https://www.eurocircuits.com/blog/Bow-and-Twist-in-printed-circuits/>). Screws pull that flat.
const BOW: f64 = 0.0075;

/// What a board is made of, by what its stackup says.
fn stuff(board: &ecad_board::Board) -> Result<(Stuff, f64), String> {
    let thick = ecad_solid_mm(board.thickness);
    let doc = &board.doc;
    let list = doc.find(doc.root(), "setup").and_then(|s| doc.find(s, "stackup"));
    let mut names = String::new();
    for layer in list.into_iter().flat_map(|l| doc.children(l)) {
        if let Some(text) = doc.find(layer, "material").and_then(|m| doc.arg(m, 0)) {
            names += &(doc.text(text).to_lowercase() + " ");
        }
    }
    let has = |words: &[&str]| words.iter().any(|w| names.contains(w));
    if has(&["polyimide", "kapton"]) && !has(&["fr4", "fr-4"]) {
        return Err("this board bends by itself. How long the joints on it last isn't known here".into());
    }
    if has(&["al2o3", "alumina", "ceramic", "aln"]) && !has(&["fr4", "fr-4", "ro4", "rogers"]) {
        return Err("how long joints on a ceramic board last isn't known here".into());
    }
    Ok(if has(&["alumin"]) || names.split_whitespace().any(|w| w == "al") {
        (Stuff { thick, young: 70.0, poisson: 0.33, dense: 2700.0 }, 23.0)
    } else {
        // 19 GPa and 1950 kg/m³ were measured on a board with parts at Chalmers.
        (Stuff { thick, young: 19.0, poisson: 0.3, dense: 1950.0 }, rules::FR4_GROWS)
    })
}

fn ecad_solid_mm(v: ecad_geom::Nm) -> f64 {
    let thick = f64::from(v) / f64::from(ecad_geom::MM);
    if thick > 0.05 { thick } else { 1.6 }
}

/// What holds the board: screws through holes that are made for them.
fn screws(bench: &Bench) -> Vec<Hold> {
    let mut out: Vec<Hold> = Vec::new();
    let mut add = |at: Pt, radius: f64| {
        let at = joints::place(at);
        let is_new = out.iter().all(|h| matches!(h, Hold::Screw { at: o, .. } if (o[0] - at[0]).hypot(o[1] - at[1]) > 1.0));
        if (0.95..4.5).contains(&radius) && is_new {
            // The head of a screw is about 1.8 times as wide as its hole.
            out.push(Hold::Screw { at, radius: 1.8 * radius });
        }
    };
    for (f, p) in bench.board.footprints.iter().zip(&bench.roles.parts) {
        if p.kind != Kind::MountingHole {
            continue;
        }
        let largest = f.pads.iter().filter_map(|p| Some((p, p.drill.as_ref()?))).max_by_key(|p| p.1.size.x);
        if let Some((pad, drill)) = largest.filter(|p| matches!(p.0.kind, PadKind::Mechanical | PadKind::ThroughHole)) {
            add(pad.position, f64::from(drill.size.x.min(drill.size.y)) / f64::from(ecad_geom::MM) / 2.0);
        }
    }
    for s in bench.board.shapes.iter().filter(|s| s.layers.contains(Layer::EDGE)) {
        if let Geometry::Circle { center, radius } = &s.geometry {
            add(*center, f64::from(*radius) / f64::from(ecad_geom::MM));
        }
    }
    out
}

impl Bench<'_> {
    /// How all parts hang on the board, how it swings, and how warm each part gets by itself. `runs` is the board at work;
    /// if it can't be simulated, it is told and that warmth is left out.
    pub fn joints(&self, body: &Body, runs: Result<&Runs, String>) -> Result<Joints, String> {
        let view = self.view();
        let (state, is_cold): (Option<&State>, _) = match runs {
            Ok(runs) => (Some(&runs.normal), None),
            Err(why) => (None, Some(why)),
        };
        let (stuff, grows) = stuff(self.board)?;
        let bounds = body.bounds();
        let (from, to) = (joints::place(bounds.min), joints::place(bounds.max));
        let [across, down] = [0, 1].map(|k| (to[k] - from[k]).ceil() as usize + 1);
        let nm = |v: f64| (v * f64::from(ecad_geom::MM)) as i32;
        let there = (0..across * down).map(|i| {
            let at = [from[0] + (i % across) as f64 + 0.5, from[1] + (i / across) as f64 + 0.5];
            body.is_board(Pt { x: nm(at[0].min(to[0] - 0.05)), y: nm(at[1].min(to[1] - 0.05)) })
        }).collect();
        let shape = Shape { from, to, across, there };
        let (mut all, mut own) = (Vec::new(), Vec::new());
        let mut unknown: Vec<(Why, Vec<u32>)> = Vec::new();
        let mut weights = Vec::new();
        for part in 0..self.parts.len() as u32 {
            let Some(found) = joints::joint(&view, part) else { continue };
            let hung = found.as_ref().ok().map(|j| j.hung);
            let (at, half) = match &found {
                Ok(j) => (j.at, j.half()),
                Err(_) => (joints::place(view.footprint(part).transform.translate), [2.0; 2]),
            };
            weights.push(Weight { at, half, grams: joints::grams(&view, part, hung) });
            match found {
                Ok(joint) => {
                    own.push(state.map_or(0.0, |s| (s.celsius[part as usize] - self.around).max(0.0)));
                    all.push(joint);
                }
                Err(why) => match unknown.iter_mut().find(|u| u.0 == why) {
                    Some(own) => own.1.push(part),
                    None => unknown.push((why, vec![part])),
                },
            }
        }
        let mut holds = screws(self);
        let held = if holds.len() >= 2 { Held::Screws(holds.len()) } else { Held::Sides };
        if held == Held::Sides {
            let k = usize::from(to[1] - from[1] > to[0] - from[0]);
            let side = |v: f64| {
                let (mut a, mut b) = (from, to);
                (a[k], b[k]) = (v, v);
                Hold::Rests { from: a, to: b }
            };
            holds = vec![side(from[k]), side(to[k])];
        }
        let plate = Plate::new([from, to], |p| shape.has(p), stuff, &holds, &weights, MODES).ok_or("nothing of this board can swing")?;
        let parts = (0..self.parts.len() as u32).map(|p| (view.footprint(p).reference().to_owned(), view.footprint(p).value().to_owned())).collect();
        Ok(Joints { all, own, is_cold, unknown, parts, held, plate, grows, shape, holds, weights, stuff })
    }
}

/// How often half of the joints outlast.
struct Bears {
    shaking: Option<f64>,
    falls: Option<f64>,
    stretch: [f64; 2],
}

impl Joints {
    /// Works them out for a board, with the warmth of its parts. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings) -> Result<Joints, String> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, know);
        let body = bench.warm_body().ok_or("this board has no outline yet")?;
        let runs = bench.run_all(&body);
        bench.joints(&body, runs.as_ref().map_err(|e| e.to_string()))
    }

    pub fn name(&self, part: u32) -> &str {
        self.parts.get(part as usize).map_or("", |p| &p.0)
    }

    pub fn value(&self, part: u32) -> &str {
        self.parts.get(part as usize).map_or("", |p| &p.1)
    }

    /// How many falls and how many seconds of shaking a joint bears on a board that swings like `plate`.
    fn bears(&self, plate: &Plate, moved: Option<&[Vec<f64>]>, j: &Joint, how: &Use, solder: Solder) -> Bears {
        let places = plate.below(j.at, j.half());
        // A chip with two ends is only bent along itself. For all others every direction counts.
        let turns: Vec<f64> = match j.hung {
            Hung::Chip => vec![j.along],
            _ => (0..8).map(|k| f64::from(k) * std::f64::consts::PI / 8.0).collect(),
        };
        let all: Vec<Vec<f64>> = places.iter().flat_map(|c| turns.iter().map(|a| each(plate, *c, *a))).collect();
        let thick = plate.stuff.thick;
        let (mut shaking, mut falls, mut stretch) = (None, None, [0.0; 2]);
        if let Some((shake, _)) = &how.shake {
            let most = all.iter().map(|e| swing(&plate.modes, e, shake, &rings)).max_by(|a, b| a.stretch.total_cmp(&b.stretch));
            if let Some(most) = most {
                let as_random = if matches!(shake, Shake::Sine { .. }) { rules::SINE } else { 1.0 };
                let n = rules::swings(solder, j.hung.grip(), most.stretch * as_random, thick, j.size[0]);
                shaking = Some(n / most.hertz.max(0.1));
                stretch[0] = most.stretch;
            }
        }
        if let Some(moved) = moved {
            stretch[1] = all.iter().map(|e| hardest(&plate.modes, e, moved)).fold(0.0, f64::max);
            falls = Some(rules::falls(j.hung.grip(), stretch[1], thick, j.size[0]));
        }
        Bears { shaking, falls, stretch }
    }

    fn moved(&self, plate: &Plate, how: &Use) -> Option<Vec<Vec<f64>>> {
        how.fall.map(|m| hit(&plate.modes, 1500.0 * (m / FALL).sqrt(), 0.5, &rings_in_falls))
    }

    /// How many years warm and cold take until half of such joints are cracked, and by how many degrees it changes.
    fn warmth_on(grows: f64, j: &Joint, own: f64, how: &Use, solder: Solder) -> (Option<f64>, f64) {
        let w = how.warmth;
        let swing = w.whole.max(w.air + own);
        let (less, high) = j.hung.grows(grows);
        let shear = j.far * less.abs() * 1e-6 * swing / high;
        ((swing > 0.0 && w.a_year > 0.0).then(|| rules::turns(solder, shear, w.cold + swing / 2.0, w.stays) / w.a_year), swing)
    }

    fn row(&self, plate: &Plate, moved: Option<&[Vec<f64>]>, index: usize, j: &Joint, own: f64, how: &Use, solder: Solder) -> Row {
        let b = self.bears(plate, moved, j, how, solder);
        let (warmth, swing) = Joints::warmth_on(self.grows, j, own, how, solder);
        let shaking = b.shaking.zip(how.shake.as_ref()).map(|(seconds, (_, hours))| seconds / 3600.0 / hours.max(1e-9));
        // What each takes of its life in a year adds up (Palmgren and Miner).
        let together = |parts: [Option<f64>; 2]| {
            let a_year: f64 = parts.into_iter().flatten().map(|y| 1.0 / y.max(1e-9)).sum();
            (a_year > 0.0).then(|| 1.0 / a_year)
        };
        let first = together([warmth.map(|y| y * FIRST_WARM), shaking.map(|y| y * FIRST_SHAKEN)]);
        let years = first.zip(together([warmth, shaking])).map(|(a, b)| [a, b]);
        let is_shaken = shaking.is_some_and(|s| warmth.is_none_or(|w| s * FIRST_SHAKEN < w * FIRST_WARM));
        let bent = j.is_brittle.then(|| {
            let bears = rules::ceramic_bears(j.size[0]);
            let half = plate.stuff.thick * 1e-3 / 2.0;
            let of = |lift: &Vec<plate::Bend>, by: f64| {
                plate.below(j.at, j.half()).into_iter().map(|c| plate::stretch(lift[c], half, Some(j.along)).abs() * by).fold(0.0, f64::max)
            };
            let flat = plate.lifts.iter().zip(self.pulls()).map(|(l, by)| of(l, by)).fold(0.0, f64::max);
            [flat / bears, b.stretch[1] / bears]
        });
        Row {
            joint: index,
            years,
            cause: if is_shaken { Cause::Shaking } else { Cause::Warmth },
            warmth,
            shaking,
            falls: b.falls.map(|n| [n * FIRST_SHAKEN, n]),
            bent,
            swing,
            stretch: b.stretch.map(|s| s * 1e6),
        }
    }

    /// By how many millimetres each screw pulls a board flat that is as bent as it may be.
    fn pulls(&self) -> Vec<f64> {
        let at: Vec<[f64; 2]> = self.holds.iter().filter_map(|h| match h {
            Hold::Screw { at, .. } => Some(*at),
            _ => None,
        }).collect();
        let far = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        at.iter().map(|a| at.iter().filter(|b| *b != a).map(|b| far(a, b)).fold(f64::INFINITY, f64::min)).map(|d| if d.is_finite() { d * BOW } else { 0.0 }).collect()
    }

    /// How long all of them last in this use, what cracks first at the beginning.
    pub fn under(&self, how: &Use, solder: Solder) -> Vec<Row> {
        let moved = self.moved(&self.plate, how);
        let mut out: Vec<Row> = self.all.par_iter().zip(&self.own).enumerate()
            .map(|(i, (j, own))| self.row(&self.plate, moved.as_deref(), i, j, *own, how, solder)).collect();
        let years = |r: &Row| r.years.map_or(f64::INFINITY, |y| y[0]);
        out.sort_by(|a, b| years(a).total_cmp(&years(b)).then(self.all[a.joint].part.cmp(&self.all[b.joint].part)));
        out
    }

    /// Those that bear the fewest falls first.
    pub fn by_falls(rows: &[Row]) -> Vec<Row> {
        let mut out: Vec<Row> = rows.iter().filter(|r| r.falls.is_some()).copied().collect();
        let falls = |r: &Row| r.falls.map_or(f64::INFINITY, |f| f[0]);
        out.sort_by(|a, b| falls(a).total_cmp(&falls(b)));
        out
    }

    /// Ceramic capacitors that a board bent as much as it may be breaks, or a fall. The worst first.
    pub fn broken(rows: &[Row]) -> Vec<Row> {
        let mut out: Vec<Row> = rows.iter().filter(|r| r.is_broken()).copied().collect();
        let most = |r: &Row| r.bent.map_or(0.0, |b| b[0].max(b[1]));
        out.sort_by(|a, b| most(b).total_cmp(&most(a)));
        out
    }

    /// Those that are larger than what was tested, so that their numbers are less sure.
    pub fn beyond(&self) -> Vec<u32> {
        self.all.iter().filter(|j| j.size[0] > 1.05 * j.hung.tested()).map(|j| j.part).collect()
    }

    /// A board like this one, but held or made another way.
    fn other(&self, stuff: Stuff, holds: &[Hold], weights: &[Weight]) -> Option<Plate> {
        Plate::new([self.shape.from, self.shape.to], |p| self.shape.has(p), stuff, holds, weights, MODES)
    }

    /// What makes this joint last longer against `cause`, the best first. Each is worked out on this board; whether there is
    /// room for it isn't looked at.
    pub fn helps(&self, row: &Row, cause: Cause, how: &Use, solder: Solder) -> Vec<Help> {
        let (j, own) = (&self.all[row.joint], self.own[row.joint]);
        let moved = self.moved(&self.plate, how);
        // How long it lasts, in whatever `cause` is counted in.
        let of = |plate: &Plate, moved: Option<&[Vec<f64>]>, j: &Joint, own: f64| -> f64 {
            let r = self.row(plate, moved, row.joint, j, own, how, solder);
            match cause {
                Cause::Warmth => r.warmth.unwrap_or(f64::INFINITY),
                Cause::Shaking => r.shaking.unwrap_or(f64::INFINITY),
                Cause::Fall => r.falls.map_or(f64::INFINITY, |f| f[1]),
                Cause::Bent => r.bent.map_or(f64::INFINITY, |b| 1.0 / b[0].max(b[1]).max(1e-9)),
            }
        };
        let here = |j: &Joint, own: f64| of(&self.plate, moved.as_deref(), j, own);
        let now = here(j, own);
        let mut out: Vec<Help> = Vec::new();
        // Less than this isn't worth a word. What a capacitor is bent by isn't a life, so there less counts more.
        let least = if cause == Cause::Bent { 1.25 } else { 1.5 };
        let mut add = |what: What, then: f64| {
            let gain = then / now;
            if gain >= least && gain.is_finite() {
                out.push(Help { what, gain: Some(gain) });
            }
        };
        let is_moving = cause != Cause::Warmth;
        if is_moving {
            if j.hung == Hung::Chip {
                add(What::Turn, here(&Joint { along: j.along + std::f64::consts::FRAC_PI_2, ..j.clone() }, own));
            }
            let [a, b] = j.half();
            let fits = |at: [f64; 2]| [[-a, -b], [a, -b], [-a, b], [a, b], [0.0, 0.0]].iter().all(|o| self.shape.has([at[0] + o[0], at[1] + o[1]]));
            let ways = [(Way::Right, [1.0, 0.0]), (Way::Down, [0.0, 1.0]), (Way::Left, [-1.0, 0.0]), (Way::Up, [0.0, -1.0])];
            let tries: Vec<(f64, f64, Way, [f64; 2])> = [5.0, 10.0, 15.0, 20.0, 30.0].into_iter().flat_map(|far| ways.map(|(way, d)| (far, way, d))).filter_map(|(far, way, d)| {
                let at = [j.at[0] + far * d[0], j.at[1] + far * d[1]];
                fits(at).then(|| (here(&Joint { at, ..j.clone() }, own), far, way, at))
            }).collect();
            // The shortest way that gives most of what can be had.
            let best = tries.iter().map(|t| t.0).fold(0.0, f64::max);
            let enough = (best / 2.0).min(now * 10.0);
            if let Some((_, far, way, at)) = tries.iter().filter(|t| t.0 >= enough).min_by(|a, b| a.1.total_cmp(&b.1).then(b.0.total_cmp(&a.0))) {
                // Its weight goes with it.
                let mut weights = self.weights.clone();
                weights.iter_mut().filter(|w| w.at == j.at).for_each(|w| w.at = *at);
                if let Some(plate) = self.other(self.stuff, &self.holds, &weights) {
                    let moved = self.moved(&plate, how);
                    add(What::Move(*far, *way), of(&plate, moved.as_deref(), &Joint { at: *at, ..j.clone() }, own));
                }
            }
            let near = 4.0 + a.max(b);
            let spots = (0..8).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_4).map(|t| [j.at[0] + near * 1.2 * t.cos(), j.at[1] + near * 1.2 * t.sin()]);
            let spots: Vec<[f64; 2]> = spots.filter(|s| self.shape.has(*s)).collect();
            let with_screw = spots.par_iter().filter_map(|&at| {
                let holds: Vec<Hold> = match self.held {
                    Held::Screws(_) => self.holds.iter().copied().chain([Hold::Screw { at, radius: 2.9 }]).collect(),
                    Held::Sides => return None,
                };
                let plate = self.other(self.stuff, &holds, &self.weights)?;
                let moved = self.moved(&plate, how);
                Some((of(&plate, moved.as_deref(), j, own), at))
            }).max_by(|a, b| a.0.total_cmp(&b.0));
            if self.held == Held::Sides {
                let ([x, y], [u, v]) = (self.shape.from, self.shape.to);
                let four = [[x + 4.0, y + 4.0], [u - 4.0, y + 4.0], [x + 4.0, v - 4.0], [u - 4.0, v - 4.0]];
                let holds: Vec<Hold> = four.into_iter().filter(|p| self.shape.has(*p)).map(|at| Hold::Screw { at, radius: 2.9 }).collect();
                if let Some(plate) = Some(holds).filter(|h| h.len() >= 3).and_then(|h| self.other(self.stuff, &h, &self.weights)) {
                    let moved = self.moved(&plate, how);
                    add(What::Corners, of(&plate, moved.as_deref(), j, own));
                }
            }
            if let Some((then, at)) = with_screw.filter(|_| cause != Cause::Bent) {
                add(What::Screw(at), then);
            }
            let thick = [1.6, 2.0, 2.4, 3.2].into_iter().find(|t| *t > self.stuff.thick * 1.15);
            if let Some((thick, plate)) = thick.and_then(|t| Some((t, self.other(Stuff { thick: t, ..self.stuff }, &self.holds, &self.weights)?))) {
                let moved = self.moved(&plate, how);
                add(What::Thicker(self.stuff.thick, thick), of(&plate, moved.as_deref(), j, own));
            }
        }
        if j.hung == Hung::Chip {
            // Lengths of usual chips with their names.
            let next = [(3.2, "1206"), (2.0, "0805"), (1.6, "0603"), (1.0, "0402")].into_iter().find(|s| s.0 < j.size[0] * 0.8);
            if let Some((long, name)) = next {
                let small = Joint { size: [long, j.size[1].min(long)], far: long / 2.0, ..j.clone() };
                add(What::Smaller(name), here(&small, own));
            }
        }
        if cause == Cause::Warmth && own > 10.0 && how.warmth.air + own > how.warmth.whole {
            add(What::Cooler(own, own / 2.0), here(j, own / 2.0));
        }
        if cause == Cause::Warmth && matches!(j.hung, Hung::Flat | Hung::Case | Hung::Bare(_)) {
            let leads = Joint { hung: Hung::Leads, ..j.clone() };
            add(What::Leads, here(&leads, own));
        }
        if cause == Cause::Warmth && self.grows > 20.0 {
            let on_fr4 = Joints::warmth_on(rules::FR4_GROWS, j, own, how, solder).0;
            add(What::Fr4, on_fr4.unwrap_or(f64::INFINITY));
        }
        out.sort_by(|a, b| b.gain.partial_cmp(&a.gain).unwrap_or(std::cmp::Ordering::Equal));
        if cause == Cause::Bent || cause == Cause::Fall && j.is_brittle {
            out.push(Help { what: What::Soft, gain: None });
        }
        if matches!(j.hung, Hung::Balls(_) | Hung::Bare(_)) {
            out.push(Help { what: What::Glue, gain: None });
        }
        out
    }

    /// One sentence for all of it.
    pub fn sums_up(&self, rows: &[Row], how: &Use) -> String {
        let name = |r: &Row| self.name(self.all[r.joint].part);
        let mut out = Vec::new();
        if let Some((first, [early, half])) = rows.iter().find_map(|r| Some((r, r.years?))) {
            out.push(if early >= MOST_YEARS {
                format!("No joint is known to crack within {MOST_YEARS:.0} years {}.", how.says)
            } else {
                format!("{} cracks first {}, from {}: on 1 of 100 boards after {}, on half of them after {}.", name(first), how.says, first.cause.says(), years(early), years(half))
            });
        }
        let falls = Joints::by_falls(rows);
        if let (Some(first), Some(metres)) = (falls.first(), how.fall)
            && let Some([early, half]) = first.falls
        {
            out.push(if early >= MOST_FALLS {
                format!("Falls from {metres} m crack nothing for more than {MOST_FALLS:.0} times.")
            } else {
                format!("When it falls from {metres} m, {} cracks first: on 1 of 100 boards after {}, on half of them after {}.", name(first), times(early), times(half))
            });
        }
        match Joints::broken(rows).len() {
            0 => {}
            1 => out.push("1 ceramic capacitor may break when the board is bent.".into()),
            n => out.push(format!("{n} ceramic capacitors may break when the board is bent.")),
        }
        if out.is_empty() {
            return match rows.is_empty() {
                true => "Nothing on this board has a solder joint that is known here.",
                false => "Nothing was told that could crack a joint: no warmth, no shaking and no fall.",
            }.to_owned();
        }
        out.join(" ")
    }

    /// A table that other programs open.
    pub fn csv(&self, rows: &[Row]) -> String {
        let mut out = String::from("Part,Value,Joint,Mostly from,Years until 1 of 100,Years until half,Falls until 1 of 100,Falls until half,Warmer and colder by °C,Stretched when shaken (millionths),Stretched in a fall (millionths),Bent when screwed down (1 breaks 1 in 100),Bent in a fall\n");
        let number = |v: Option<f64>| v.map_or(String::new(), |v| if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.2}") });
        let quoted = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        for r in rows {
            let j = &self.all[r.joint];
            let cells = [
                quoted(self.name(j.part)),
                quoted(self.value(j.part)),
                quoted(j.hung.says()),
                quoted(if r.years.is_some() { r.cause.says() } else { "" }),
                number(r.years.map(|y| y[0])),
                number(r.years.map(|y| y[1])),
                number(r.falls.map(|y| y[0])),
                number(r.falls.map(|y| y[1])),
                number(Some(r.swing)),
                number(Some(r.stretch[0]).filter(|s| *s > 0.0)),
                number(Some(r.stretch[1]).filter(|s| *s > 0.0)),
                number(r.bent.map(|b| b[0])),
                number(r.bent.map(|b| b[1])),
            ];
            out += &(cells.join(",") + "\n");
        }
        for (why, parts) in &self.unknown {
            for p in parts {
                out += &format!("{},{},{},,,,,,,,,,\n", quoted(self.name(*p)), quoted(self.value(*p)), quoted(&format!("not known: {}", why.says())));
            }
        }
        out
    }
}

/// So many years, as a person says it.
pub fn years(y: f64) -> String {
    match y {
        y if y >= MOST_YEARS => format!("more than {MOST_YEARS:.0} years"),
        y if y >= 9.5 => format!("{y:.0} years"),
        y if y >= 1.0 => format!("{y:.1} years"),
        y if y * 12.0 >= 1.5 => format!("{:.0} months", y * 12.0),
        // Nobody knows on which days of a year it is shaken.
        _ => "less than 2 months".to_owned(),
    }
}

/// So many falls.
pub fn times(n: f64) -> String {
    match n {
        n if n >= MOST_FALLS => format!("more than {MOST_FALLS:.0} falls"),
        n if n < 1.5 => "the first fall".to_owned(),
        n => format!("{n:.0} falls"),
    }
}
