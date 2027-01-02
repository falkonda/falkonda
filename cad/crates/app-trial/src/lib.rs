//! From the question in the document to an answer that can be shown: see `Cargo.toml`.
mod air;
pub mod draw;
mod heat;
mod join;
mod plain;
mod strength;
mod sway;
mod tired;

use app_doc::tables::Material;
use app_doc::trial::{Asks, Comes, Finely, Grip, How, Load, Push, Trial, Way};
use app_doc::{Body as Name, Face};
use join::{Joined, join, sizes, touches};
use app_solve::cells::{Cells, P, Skin, cross, dot, sub, unit};
use app_solve::strength::{Faces, No, Solid, Stuff};
use app_stage::Mesh;
use std::sync::Arc;

pub use air::{Drag, Flowed, Stood, unit_of};
pub use draw::Drawn;
pub use heat::Warmed;
pub use join::{Bolt, Limit, Pair, Stock, Why, pin, stands};
pub use plain::{Grips, Plain};
pub use strength::{Gives, Peak, ROUND, Strain, Trust};
pub use sway::{Swing, Swung};
pub use tired::{Life, Tire, Tires, Weak};

/// A round face: a place on its axis, the direction of it, half its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round { pub o: P, pub axis: P, pub r: f64, /** A bore, not a shaft. */ pub hollow: bool }

/// A body as the question needs it.
#[derive(Clone, Debug)]
pub struct Body { /** Its component, 0 in a part. */ pub comp: u32, pub id: Name, /** A standard part that is taken for something simpler. */ pub stock: Option<Stock>, pub mesh: Arc<Mesh>, /** In the order of the mesh. */ pub faces: Vec<Face>, pub rounds: Vec<Option<Round>>, pub material: &'static Material }

/// What is asked about which bodies.
#[derive(Clone, Debug)]
pub struct Ask { pub bodies: Vec<Body>, pub trial: Trial, /** Pairs of bodies that a joint lets move, by their numbers here. */ pub moves: Vec<(usize, usize)>, /** Boards in the cases among them. Only what flows needs to know. */ pub boards: Vec<Stood> }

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
    Loose { body: usize, slides: P, turns: P },
    /// The load is more than the friction under the screws can hold: between which bodies, and how much that could be, N.
    Slips { a: usize, b: usize, could: f64 },
    /// Nothing warms it; nothing takes the heat away.
    NoHeat, NoCool,
    /// Nothing moves the air; nowhere for it to come in, or to get out; the faces of an opening are gone.
    Still, NoIn, NoOut, GoneMouth,
    /// No hole can be found at the faces of this opening.
    NoHole(u32),
    /// The inside is not closed here; no way from one opening to the other; so much of the speed of sound.
    Leaks(P), Blocked, Sound(f64),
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
    pub strain: Option<Strain>, pub warmed: Option<Warmed>, pub swung: Option<Swung>, pub flowed: Option<Flowed>,
    /// What the bodies do where they touch, and the screws.
    pub pairs: Vec<Pair>, pub bolts: Vec<Bolt>,
    /// How many small cubes, and their side in mm where it is worked hardest.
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
    fn alone(&self) -> Option<f64> { if self.trial.asks != Asks::Strength || !self.firm() { return None; } let c = self.trial.case()?; let [l] = &c.loads[..] else { return None }; (!c.weight && !self.warm_too() && l.size > 0.0).then_some(l.size) }
    /// Everything is one piece, so twice the load does twice as much.
    fn firm(&self) -> bool { self.bodies.iter().all(|b| b.stock.is_none()) && self.trial.touches.iter().all(|t| matches!(t.how, How::Glued | How::Apart)) && self.moves.is_empty() }
    /// Loads count: for strength, and where it swings with its load on it.
    fn pushed(&self) -> bool { self.trial.pushed() }
    fn warm_too(&self) -> bool { self.trial.asks == Asks::Strength && self.trial.both && !self.trial.warms.is_empty() }
    /// Differs whenever the answer does. The size of a load that is alone does not count: see `Answer::times`.
    pub fn key(&self) -> String {
        use std::fmt::Write;
        let t = &self.trial;
        let mut s = format!("{:?} {:?}", t.asks, t.finely);
        for b in &self.bodies { let _ = write!(s, " {}{}{:?}", b.mesh.id, b.material.id, b.stock); }
        if t.asks == Asks::Flow { return s + &self.flow_key(); }
        if t.asks == Asks::Heat || self.warm_too() { let _ = write!(s, " {} {} {}", t.air, t.wind, t.dull); for w in &t.warms { let _ = write!(s, " {:?}{}{:?}", w.kind, w.size, self.on(&w.faces)); } }
        if t.asks != Asks::Heat { let _ = write!(s, " {:?} {:?}", t.touches, self.moves); if !self.firm() { let _ = write!(s, " {} {} {:?}", t.grip, t.tight, t.class); } }
        if t.asks == Asks::Swing { for h in &t.holds { let _ = write!(s, " {:?}{:?}", h.grip, self.on(&h.faces)); } let _ = write!(s, " {}", t.loaded); }
        if self.pushed() {
            for h in &t.holds { let _ = write!(s, " {:?}{:?}", h.grip, self.on(&h.faces)); }
            if let Some(c) = t.case() { let one = self.alone().is_some(); let _ = write!(s, " {} {}", c.weight, c.comes != Comes::Once); for l in &c.loads { let _ = write!(s, " {:?}{:?}{}{}{:?}", l.push, self.way(l), l.even, if one { 1.0 } else { l.size }, self.on(&l.faces)); } }
        }
        s
    }
    /// How large the load is, for an answer that was worked out for a load of one.
    pub fn times(&self) -> f64 { self.alone().unwrap_or(1.0) }

    /// What is still missing. `None`: it can be worked out.
    pub fn lacks(&self) -> Option<Lack> {
        let t = &self.trial;
        if self.bodies.is_empty() { return Some(Lack::Empty); }
        if t.asks == Asks::Flow { return self.flow_lacks(); }
        if self.bodies.iter().any(|b| !b.material.known()) { return Some(Lack::Unmade); }
        if t.asks == Asks::Heat {
            if !t.warms.iter().any(|w| w.kind != app_doc::trial::Warmth::Covered && !self.on(&w.faces).is_empty()) { return Some(Lack::NoHeat); }
            return None;
        }
        if t.asks == Asks::Swing && !t.loaded { return (!t.holds.is_empty() && t.holds.iter().all(|h| self.on(&h.faces).is_empty())).then_some(Lack::GoneHold); }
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

    /// Which bodies touch, what they are taken to do there, and which screws were found: known before anything is worked out.
    pub fn touching(&self) -> (Vec<Pair>, Vec<Bolt>) {
        let skins: Vec<Skin> = self.bodies.iter().map(Body::skin).collect();
        let j = join(self, &skins);
        (j.pairs, j.bolts)
    }
    /// Works it out: `rough` in about a second, otherwise as finely as the document asks. `hear` gets how far it is and stops it with `false`.
    pub fn answer(&self, rough: bool, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
        if let Some(l) = self.lacks() { return Err(l); }
        let clock = std::time::Instant::now();
        if self.trial.asks == Asks::Flow { let mut a = air::answer(self, rough, hear)?; a.seconds = clock.elapsed().as_secs_f64(); return Ok(a); }
        let job = Job::new(self, if rough { Size::Rough } else { Size::Fine })?;
        let mut a = match self.trial.asks { Asks::Strength => strength::answer(&job, hear)?, Asks::Swing => sway::answer(&job, hear)?, _ => heat::answer(&job, hear)? };
        a.seconds = clock.elapsed().as_secs_f64();
        Ok(a)
    }
}
/// The direction across an axis that looks down most, or to the front if that is not possible.
pub fn across(axis: P) -> P { let d = if axis[2].abs() < 0.9 { [0.0, 0.0, -1.0] } else { [0.0, -1.0, 0.0] }; unit(add(d, axis, -dot(d, axis))) }

/// The bodies that count, ready to be worked out.
/// How large the cubes are. The first look also takes what screws press together as one piece. Next: small enough to find out what touches.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size { Rough, Next, Fine }
pub(crate) struct Job<'a> {
    ask: &'a Ask, rough: bool, /** Which bodies of the question. */ which: Vec<usize>, solids: Vec<Solid>, cells: Vec<Cells>,
    touches: Vec<app_solve::strength::Touch>, /** Which pair of `joined` each of them belongs to. */ of: Vec<Option<usize>>, screws: Vec<app_solve::meet::Screw>, /** Which bolt of `joined`. */ bolts: Vec<usize>,
    /** How large the cubes of each body are. */ size: Vec<f64>, joined: Joined,
}

impl<'a> Job<'a> {
    fn new(ask: &'a Ask, how: Size) -> Result<Self, Lack> {
        let t = &ask.trial;
        let skins: Vec<Skin> = ask.bodies.iter().map(Body::skin).collect();
        let mut joined = join(ask, &skins);
        let rough = how == Size::Rough;
        if rough { joined.screws.clear(); for m in &mut joined.meets { if m.pair.is_none_or(|p| !matches!(joined.pairs[p].how, How::Slides | How::Fit(_))) && !matches!(m.how, app_solve::meet::Between::Turns { .. }) { (m.how, m.rounds) = (app_solve::meet::Between::Glued, None); } } }
        // a body that neither carries anything nor touches one that does stays out of it
        let mut used = vec![false; skins.len()];
        let mut named = |l: &[Face]| for f in ask.on(l) { used[f.body] = true; };
        if t.asks == Asks::Heat || ask.warm_too() { for w in &t.warms { named(&w.faces); } }
        if t.asks != Asks::Heat { for h in &t.holds { named(&h.faces); } }
        if ask.pushed() { if let Some(c) = t.case() { for l in &c.loads { named(&l.faces); } } }
        // what hangs in the air swings as a whole: the largest body, and all that belongs to it
        if t.asks == Asks::Swing && !used.contains(&true) { if let Some(b) = (0..skins.len()).max_by(|a, b| skins[*a].volume().abs().total_cmp(&skins[*b].volume().abs())) { used[b] = true; } }
        loop { let mut more = false; for t in &joined.meets { if used[t.a] != used[t.b] { (used[t.a], used[t.b]) = (true, true); more = true; } } if !more { break; } }
        let which: Vec<usize> = (0..skins.len()).filter(|b| used[*b] && !joined.gone(*b)).collect();
        let place = |b: usize| which.iter().position(|w| *w == b);
        let solids: Vec<Solid> = which.iter().map(|b| Solid { skin: joined.skins[*b].as_ref().unwrap_or(&skins[*b]).clone(), stuff: ask.bodies[*b].stuff() }).collect();
        let most = if how != Size::Fine { 2500.0 } else { match t.finely { Finely::Quick => 8000.0, Finely::Good => 25000.0, Finely::Best => 110_000.0 } };
        // many bodies need more than one does
        let size = sizes(&solids, f64::max(most, solids.len() as f64 * if how != Size::Fine { 120.0 } else { 400.0 })).ok_or(Lack::Empty)?;

        let cells = solids.iter().zip(&size).map(|(s, h)| Cells::new(&s.skin, *h)).collect();
        let (touches, of) = touches(&joined, &size, &place);
        let (mut screws, mut bolts) = (vec![], vec![]);
        for s in &joined.screws { if let (Some(b), Some(i)) = (place(s.body), joined.bolts.iter().position(|b| b.body == s.body)) { screws.push(app_solve::meet::Screw { body: b, ..*s }); bolts.push(i); } }
        Ok(Self { ask, rough, which, solids, cells, touches, of, screws, bolts, size, joined })
    }
    /// The faces, with the bodies counted as in here. A standard part that is taken for something simpler has other faces: all of it counts.
    fn on(&self, l: &[Face]) -> Vec<Faces> {
        self.ask.on(l).into_iter().filter_map(|f| {
            let b = self.which.iter().position(|w| *w == f.body)?;
            if !self.joined.plain[f.body] { return Some(Faces { body: b, faces: f.faces }); }
            let own = self.ask.bodies[f.body].skin();
            let picked = strength::only(&own, &f.faces);
            let near = app_solve::strength::Near::new(&picked);
            let s = &self.solids[b].skin;
            // the faces of the simple shape that lie on the picked ones
            let mut faces: Vec<u32> = app_solve::strength::all_over(s, self.size[b] * 0.5, None).into_iter().filter(|(p, _, _)| near.nearest(*p, 0.3).is_some_and(|(_, _, d)| d <= 0.3)).map(|q| q.2).collect();
            faces.sort_unstable();
            faces.dedup();
            Some(Faces { body: b, faces })
        }).collect()
    }
    fn grams(&self) -> f64 { self.solids.iter().zip(&self.which).filter(|(_, b)| self.ask.bodies[**b].stock != Some(Stock::Pin)).map(|q| q.0).map(|s| s.skin.volume().abs() * s.stuff.density / 1000.0).sum() }
    fn count(&self) -> usize { self.cells.iter().map(|c| c.elems.len()).sum() }
    fn lack(&self, n: No) -> Lack { match n { No::Loose { body, slides, turns } => if self.ask.trial.asks == Asks::Heat { Lack::NoCool } else { Lack::Loose { body: self.which[body], slides, turns } }, No::Slips { a, b, could } => Lack::Slips { a: self.which[a], b: self.which[b], could }, No::Stopped => Lack::Stopped, No::Unsure => Lack::Unsure, No::Nothing => Lack::Empty } }
    /// For each body of the question what was drawn of it.
    fn all(&self, mut l: Vec<Drawn>) -> Vec<Option<Drawn>> { let mut out: Vec<Option<Drawn>> = self.ask.bodies.iter().map(|_| None).collect(); for b in self.which.iter().rev() { out[*b] = l.pop().filter(|_| self.ask.bodies[*b].stock != Some(Stock::Pin)); } out }
}
