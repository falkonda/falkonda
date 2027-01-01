//! From the question in the document to an answer that can be shown: see `Cargo.toml`.
pub mod draw;
mod heat;
mod strength;

use app_doc::tables::Material;
use app_doc::trial::{Asks, Finely, Grip, Load, Push, Trial, Way};
use app_doc::{Body as Name, Face};
use app_solve::cells::{Cells, P, Skin, cross, dot, sub, unit};
use app_solve::strength::{Faces, No, Solid, Stuff};
use app_stage::Mesh;
use std::sync::Arc;

pub use draw::Drawn;
pub use heat::Warmed;
pub use strength::{Peak, ROUND, Strain, Trust};

/// A round face: a place on its axis, the direction of it, half its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round { pub o: P, pub axis: P, pub r: f64, /** A bore, not a shaft. */ pub hollow: bool }

/// A body as the question needs it.
#[derive(Clone, Debug)]
pub struct Body { pub id: Name, pub mesh: Arc<Mesh>, /** In the order of the mesh. */ pub faces: Vec<Face>, pub rounds: Vec<Option<Round>>, pub material: &'static Material }

/// What is asked about which bodies.
#[derive(Clone, Debug)]
pub struct Ask { pub bodies: Vec<Body>, pub trial: Trial }

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Lack {
    /// There is nothing solid.
    Empty,
    /// Nobody has said what one of the bodies is made of.
    Unmade,
    NoHold, NoLoad,
    /// The part was changed and no longer has the faces.
    GoneHold, GoneLoad,
    /// The load sits on the face that is held.
    Same,
    /// It can still move: which body, where to and around what.
    Loose { body: Name, slides: P, turns: P },
    /// Nothing warms it; nothing takes the heat away.
    NoHeat, NoCool,
    Stopped,
    Unsure,
}

/// A place on a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub body: usize, pub at: P, pub out: P, pub face: u32 }

/// What came out.
#[derive(Clone, Debug)]
pub struct Answer {
    /// The first quick look; the fine one follows.
    pub rough: bool,
    /// Which question this answers.
    pub key: String,
    /// The bodies of the question that were worked out, coloured. What touches nothing that matters is left out.
    pub drawn: Vec<Option<Drawn>>,
    pub strain: Option<Strain>, pub warmed: Option<Warmed>,
    /// How many small cubes, and their side in mm.
    pub cells: usize, pub size: f64,
    pub grams: f64,
    pub seconds: f64,
}

pub(crate) fn len(a: P) -> f64 { dot(a, a).sqrt() }
pub(crate) fn add(a: P, b: P, k: f64) -> P { std::array::from_fn(|c| a[c] + k * b[c]) }

/// Where some faces are: what an arrow needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat { /** The middle, a place on the faces near it, and the direction out of them. */ pub mid: P, pub on: P, pub out: P, pub area: f64, /** All of them are round and go all around: the axis of the first one. */ pub round: Option<Round> }

impl Body {
    pub fn skin(&self) -> Skin { let m = &self.mesh; Skin { pts: m.v.iter().map(|c| [c[0] as f64, c[1] as f64, c[2] as f64]).collect(), tri: m.tri.clone(), face: (0..m.tri.len()).map(|t| m.face_of(t)).collect() } }
    fn find(&self, f: &Face) -> Option<(u32, f64)> { self.faces.iter().enumerate().filter(|(_, g)| *g == f).map(|(i, g)| (i as u32, len(sub(g.near, f.near)))).min_by(|a, b| a.1.total_cmp(&b.1)) }
    fn stuff(&self) -> Stuff { let m = self.material; Stuff { e: m.stiffness, nu: m.poisson, density: m.density, leads: m.leads, grows: m.grows } }
}

impl Ask {
    /// The faces that are still there, by body.
    pub fn on(&self, l: &[Face]) -> Vec<Faces> {
        let mut out: Vec<Faces> = vec![];
        for f in l {
            let Some((b, i, _)) = self.bodies.iter().enumerate().filter_map(|(b, q)| q.find(f).map(|(i, d)| (b, i, d))).min_by(|a, b| a.2.total_cmp(&b.2)) else { continue };
            match out.iter_mut().find(|o| o.body == b) { Some(o) => if !o.faces.contains(&i) { o.faces.push(i); }, None => out.push(Faces { body: b, faces: vec![i] }) }
        }
        out
    }
    pub fn seat(&self, l: &[Face]) -> Option<Seat> {
        let on = self.on(l);
        let (mut mid, mut out, mut area) = ([0.0; 3], [0.0; 3], 0.0);
        let mut tri: Vec<(P, P)> = vec![];
        for f in &on { let s = self.bodies[f.body].skin(); for t in 0..s.tri.len() { if !f.faces.contains(&s.face[t]) { continue; } let [a, b, c] = s.corners(t); let n = cross(sub(b, a), sub(c, a)); let w = len(n) / 2.0; if w <= 0.0 { continue; } let m: P = std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.0); mid = add(mid, m, w); out = add(out, n, 0.5); area += w; tri.push((m, unit(n))); } }
        if area <= 0.0 { return None; }
        let mid = mid.map(|v| v / area);
        let rounds: Vec<Option<Round>> = on.iter().flat_map(|f| f.faces.iter().map(|i| self.bodies[f.body].rounds.get(*i as usize).copied().flatten())).collect();
        let round = rounds[0].filter(|_| rounds.iter().all(Option::is_some) && len(out) / area < 0.3);
        let near = tri.iter().min_by(|a, b| len(sub(a.0, mid)).total_cmp(&len(sub(b.0, mid))))?;
        // the middle of a ring lies in its hole
        let flat = len(out) / area > 0.999;
        Some(Seat { mid, on: if flat && len(sub(near.0, mid)) < area.sqrt() * 0.3 { mid } else { near.0 }, out: if len(out) / area > 0.3 { unit(out) } else { near.1 }, area, round })
    }
    /// Where a load goes, as a direction.
    pub fn way(&self, l: &Load) -> P {
        let Some(s) = self.seat(&l.faces) else { return [0.0, 0.0, -1.0] };
        match (l.way, s.round) { (Way::Into | Way::Out, Some(r)) => { let d = if l.push == Push::Twist { r.axis } else { across(r.axis) }; if l.way == Way::Into { d } else { d.map(|v| -v) } } (w, _) => unit(w.dir(s.out)) }
    }
    /// The load as one that only needs to be made larger or smaller, if there is just one and nothing else counts.
    fn alone(&self) -> Option<f64> { let c = self.trial.case()?; let [l] = &c.loads[..] else { return None }; (!c.weight && !self.warm_too() && l.size > 0.0).then_some(l.size) }
    fn warm_too(&self) -> bool { self.trial.asks == Asks::Strength && self.trial.both && !self.trial.warms.is_empty() }
    /// Differs whenever the answer does. The size of a load that is alone does not count: see `Answer::times`.
    pub fn key(&self) -> String {
        use std::fmt::Write;
        let t = &self.trial;
        let mut s = format!("{:?} {:?}", t.asks, t.finely);
        for b in &self.bodies { let _ = write!(s, " {}{}", b.mesh.id, b.material.id); }
        if t.asks == Asks::Heat || self.warm_too() { let _ = write!(s, " {} {} {}", t.air, t.wind, t.dull); for w in &t.warms { let _ = write!(s, " {:?}{}{:?}", w.kind, w.size, self.on(&w.faces)); } }
        if t.asks == Asks::Strength {
            for h in &t.holds { let _ = write!(s, " {:?}{:?}", h.grip, self.on(&h.faces)); }
            if let Some(c) = t.case() { let one = self.alone().is_some(); let _ = write!(s, " {}", c.weight); for l in &c.loads { let _ = write!(s, " {:?}{:?}{}{}{:?}", l.push, self.way(l), l.even, if one { 1.0 } else { l.size }, self.on(&l.faces)); } }
        }
        s
    }
    /// How large the load is, for an answer that was worked out for a load of one.
    pub fn times(&self) -> f64 { self.alone().unwrap_or(1.0) }

    /// What is still missing. `None`: it can be worked out.
    pub fn lacks(&self) -> Option<Lack> {
        let t = &self.trial;
        if self.bodies.is_empty() { return Some(Lack::Empty); }
        if self.bodies.iter().any(|b| !b.material.known()) { return Some(Lack::Unmade); }
        if t.asks == Asks::Heat {
            if !t.warms.iter().any(|w| w.kind != app_doc::trial::Warmth::Covered && !self.on(&w.faces).is_empty()) { return Some(Lack::NoHeat); }
            return None;
        }
        let held: Vec<Faces> = t.holds.iter().flat_map(|h| self.on(&h.faces)).collect();
        if held.is_empty() { return Some(if t.holds.is_empty() { Lack::NoHold } else { Lack::GoneHold }); }
        if self.warm_too() { return None; }
        let Some(c) = t.case() else { return Some(Lack::NoLoad) };
        if c.weight { return None; }
        if !c.loads.iter().any(|l| l.size != 0.0 && !self.on(&l.faces).is_empty()) { return Some(if c.loads.iter().all(|l| l.size == 0.0) { Lack::NoLoad } else { Lack::GoneLoad }); }
        let fixed: Vec<Faces> = t.holds.iter().filter(|h| h.grip == Grip::Fixed).flat_map(|h| self.on(&h.faces)).collect();
        let all_held = c.loads.iter().flat_map(|l| self.on(&l.faces)).all(|f| f.faces.iter().all(|i| fixed.iter().any(|h| h.body == f.body && h.faces.contains(i))));
        all_held.then_some(Lack::Same)
    }

    /// Works it out: `rough` in about a second, otherwise as finely as the document asks. `hear` gets how far it is and stops it with `false`.
    pub fn answer(&self, rough: bool, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
        if let Some(l) = self.lacks() { return Err(l); }
        let clock = std::time::Instant::now();
        let job = Job::new(self, rough)?;
        let strong = self.trial.asks == Asks::Strength;
        let mut a = if strong { strength::answer(&job, hear)? } else { heat::answer(&job, hear)? };
        a.seconds = clock.elapsed().as_secs_f64();
        Ok(a)
    }
}
/// The direction across an axis that looks down most, or to the front if that is not possible.
pub fn across(axis: P) -> P { let d = if axis[2].abs() < 0.9 { [0.0, 0.0, -1.0] } else { [0.0, -1.0, 0.0] }; unit(add(d, axis, -dot(d, axis))) }

/// The bodies that count, ready to be worked out.
pub(crate) struct Job<'a> { ask: &'a Ask, rough: bool, /** Which bodies of the question. */ which: Vec<usize>, solids: Vec<Solid>, cells: Vec<Cells>, touches: Vec<app_solve::strength::Touch>, size: f64 }

impl<'a> Job<'a> {
    fn new(ask: &'a Ask, rough: bool) -> Result<Self, Lack> {
        let t = &ask.trial;
        let skins: Vec<Skin> = ask.bodies.iter().map(Body::skin).collect();
        let touches = touching(&skins);
        // a body that neither carries anything nor touches one that does stays out of it
        let mut used = vec![false; skins.len()];
        let mut named = |l: &[Face]| for f in ask.on(l) { used[f.body] = true; };
        if t.asks == Asks::Heat || ask.warm_too() { for w in &t.warms { named(&w.faces); } }
        if t.asks == Asks::Strength { for h in &t.holds { named(&h.faces); } if let Some(c) = t.case() { for l in &c.loads { named(&l.faces); } } }
        loop { let mut more = false; for t in &touches { if used[t.a] != used[t.b] { (used[t.a], used[t.b]) = (true, true); more = true; } } if !more { break; } }
        let which: Vec<usize> = (0..skins.len()).filter(|b| used[*b]).collect();
        let place = |b: usize| which.iter().position(|w| *w == b);
        let touches = touches.into_iter().filter_map(|t| Some(app_solve::strength::Touch { a: place(t.a)?, b: place(t.b)?, faces: t.faces })).collect();
        let solids: Vec<Solid> = which.iter().map(|b| Solid { skin: skins[*b].clone(), stuff: ask.bodies[*b].stuff() }).collect();
        let most = if rough { 2500.0 } else { match t.finely { Finely::Quick => 8000.0, Finely::Good => 25000.0, Finely::Best => 110_000.0 } };
        // how many cubes there are: the inside, and the skin that cuts more of them
        let (v, a): (f64, f64) = solids.iter().map(|s| { let f: Vec<u32> = { let mut f = s.skin.face.clone(); f.sort_unstable(); f.dedup(); f }; (s.skin.volume().abs(), s.skin.area(&f)) }).fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        if v <= 0.0 { return Err(Lack::Empty); }
        let (mut lo, mut hi) = (1e-3, 1e4);
        for _ in 0..60 { let h = f64::sqrt(lo * hi); if v / h.powi(3) + 0.5 * a / (h * h) > most { lo = h; } else { hi = h; } }
        let cells = solids.iter().map(|s| Cells::new(&s.skin, hi)).collect();
        Ok(Self { ask, rough, which, solids, cells, touches, size: hi })
    }
    /// The faces, with the bodies counted as in here.
    fn on(&self, l: &[Face]) -> Vec<Faces> { self.ask.on(l).into_iter().filter_map(|f| Some(Faces { body: self.which.iter().position(|w| *w == f.body)?, faces: f.faces })).collect() }
    fn grams(&self) -> f64 { self.solids.iter().map(|s| s.skin.volume().abs() * s.stuff.density / 1000.0).sum() }
    fn count(&self) -> usize { self.cells.iter().map(|c| c.elems.len()).sum() }
    fn lack(&self, n: No) -> Lack { match n { No::Loose { body, slides, turns } => if self.ask.trial.asks == Asks::Heat { Lack::NoCool } else { Lack::Loose { body: self.ask.bodies[self.which[body]].id, slides, turns } }, No::Stopped => Lack::Stopped, No::Unsure => Lack::Unsure, No::Nothing => Lack::Empty } }
    /// For each body of the question what was drawn of it.
    fn all(&self, mut l: Vec<Drawn>) -> Vec<Option<Drawn>> { let mut out: Vec<Option<Drawn>> = self.ask.bodies.iter().map(|_| None).collect(); for b in self.which.iter().rev() { out[*b] = l.pop(); } out }
}

/// Which bodies lie on each other, and with which faces.
fn touching(skins: &[Skin]) -> Vec<app_solve::strength::Touch> {
    let mut out = vec![];
    let bounds: Vec<(P, P)> = skins.iter().map(Skin::bounds).collect();
    let mut near: Vec<Option<app_solve::strength::Near>> = skins.iter().map(|_| None).collect();
    for a in 0..skins.len() { for b in a + 1..skins.len() {
        if (0..3).any(|c| bounds[a].0[c] > bounds[b].1[c] + app_solve::NEAR || bounds[b].0[c] > bounds[a].1[c] + app_solve::NEAR) { continue; }
        let n = near[b].get_or_insert_with(|| app_solve::strength::Near::new(&skins[b]));
        let step = len(sub(bounds[a].1, bounds[a].0)) / 60.0;
        let mut faces: Vec<u32> = app_solve::strength::all_over(&skins[a], step, Some((bounds[b].0.map(|v| v - 0.1), bounds[b].1.map(|v| v + 0.1)))).into_iter().filter(|(p, q, _)| n.nearest(*p, app_solve::NEAR).is_some_and(|(_, m, d)| d <= app_solve::NEAR && dot(m, *q) < -0.7)).map(|q| q.2).collect();
        faces.sort_unstable();
        faces.dedup();
        if !faces.is_empty() { out.push(app_solve::strength::Touch { a, b, faces }); }
    } }
    out
}
