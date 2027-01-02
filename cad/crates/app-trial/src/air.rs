//! What do air or water do around it, through it, or inside of a case? Openings are found from the faces somebody clicked, the board
//! of a case goes in with its parts as boxes, and the answer says how sure it is.
use crate::{Answer, Ask, Body, Drawn, Lack, Place, add, len};
use app_doc::case::Board;
use app_doc::trial::{Does, Finely, Flow, Fluid, Mouth, Place as Where, Warmth, Way};
use app_flow::run::{self, No, Solid, Stuff};
use app_flow::warm::Takes;
use app_solve::cells::{P, Skin, cross, dot, sub, unit};
use std::collections::HashMap;
use std::sync::Arc;

/// A board as it stands in its case: the step of the case, and where the middle of its upper side is.
#[derive(Clone, Debug)]
pub struct Stood { pub step: u32, pub board: Arc<Board>, pub at: P }

/// What came out.
#[derive(Clone, Debug)]
pub struct Flowed {
    /// m/s, the fastest place.
    pub fastest: f64,
    /// For something in the wind: N along it and across it, the coefficient, and m² seen from the front.
    pub drag: Option<Drag>,
    /// Pa it takes to get through.
    pub fall: Option<f64>,
    /// For each opening: its number, how much goes through in its own unit, Pa, °C.
    pub mouths: Vec<(u32, f64, f64, Option<f64>)>,
    /// °C: the warmest place of the bodies, and each part of a board that was asked about.
    pub warmest: Option<(Place, f64)>, pub chips: Vec<(u32, f64)>,
    /// Pa on the skin.
    pub press: (f64, f64), pub pressed: Vec<Option<Drawn>>,
    /// The lines the fluid moves along, with m/s as values, and where some of them are.
    pub lines: Option<Drawn>, pub paths: Vec<Vec<(P, f64)>>,
    /// Speed times size over rubbing. Whether it whirls and never comes to rest.
    pub re: f64, pub whirls: bool,
    /// How far off the main number may be, as a share, and how much of that is the size of the cells.
    pub unsure: f64, pub coarse: f64,
    /// °C of the skins, least and most, which of them is closest to getting weak: how warm it is, and from where on; W that what is kept warm gives away.
    pub skins: Option<(f64, f64)>, pub weak: Option<(usize, f64, f64)>, pub gives: Option<f64>,
    /// The share of the heat that had found its way out when the counting ended.
    pub out: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag { pub along: f64, pub across: f64, pub cd: f64, pub front: f64 }

/// The unit of an amount.
pub fn unit_of(f: Fluid) -> &'static str { match f { Fluid::Air => "m³/h", Fluid::Water => "l/min" } }
fn per(f: Fluid) -> f64 { match f { Fluid::Air => 3600.0, Fluid::Water => 60_000.0 } }
/// How well a board with its copper leads along itself, and a part on it, W/(m K).
const PLATE: f64 = 12.0;
const PART: f64 = 5.0;

// ---- openings ----

/// The skin of a body with corners at the same place counted as one.
struct Net { skin: Skin, id: Vec<u32> }
struct Loop { at: Vec<P>, ids: Vec<(u32, u32)>, /** Area as a direction. */ area: P }
impl Loop { fn mid(&self) -> P { let n = self.at.len().max(1) as f64; std::array::from_fn(|c| self.at.iter().map(|p| p[c]).sum::<f64>() / n) } }
impl Net {
    fn new(b: &Body) -> Self {
        let skin = b.skin();
        let mut seen: HashMap<[i64; 3], u32> = HashMap::new();
        let id = skin.pts.iter().map(|p| { let n = seen.len() as u32; *seen.entry(p.map(|v| (v * 2000.0).round() as i64)).or_insert(n) }).collect();
        Self { skin, id }
    }
    fn of(&self, face: u32) -> impl Iterator<Item = [u32; 3]> + '_ { self.skin.tri.iter().zip(&self.skin.face).filter(move |(_, f)| **f == face).map(|(t, _)| *t) }
    /// The way a face looks, if it is flat.
    fn flat(&self, face: u32) -> Option<P> {
        let n: Vec<P> = self.of(face).map(|t| { let [a, b, c] = t.map(|i| self.skin.pts[i as usize]); cross(sub(b, a), sub(c, a)) }).filter(|n| len(*n) > 1e-9).collect();
        let sum = unit(n.iter().fold([0.0; 3], |a, b| add(a, *b, 1.0)));
        n.iter().all(|n| dot(unit(*n), sum) > 0.9995).then_some(sum).filter(|_| !n.is_empty())
    }
    /// The closed lines around a face, each so that the face lies to the left.
    fn loops(&self, face: u32) -> Vec<Loop> {
        let mut next: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
        for t in self.of(face) { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); let (x, y) = (self.id[a as usize], self.id[b as usize]); if x != y { edges.insert((x, y), a); } } }
        for ((x, y), a) in &edges { if !edges.contains_key(&(*y, *x)) { next.entry(*x).or_default().push((*y, *a)); } }
        let mut out = vec![];
        loop {
            let Some(start) = next.iter().filter(|(_, l)| !l.is_empty()).map(|(k, _)| *k).min() else { break };
            let (mut at, mut ids, mut now) = (vec![], vec![], start);
            while let Some((to, a)) = next.get_mut(&now).and_then(Vec::pop) { at.push(self.skin.pts[a as usize]); ids.push((now, to)); now = to; if now == start { break; } }
            if now == start && at.len() > 2 { let o = at[0]; let area = (1..at.len() - 1).fold([0.0; 3], |s, i| add(s, cross(sub(at[i], o), sub(at[i + 1], o)), 0.5)); out.push(Loop { at, ids, area }); }
        }
        out
    }
}
/// An opening: the line around it, and the way out of the body.
pub type Rim = (Vec<P>, P);

impl Ask {
    fn middle(&self) -> P { let (lo, hi) = self.bodies.iter().map(|b| b.skin().bounds()).fold(([f64::MAX; 3], [f64::MIN; 3]), |a, b| (std::array::from_fn(|c| a.0[c].min(b.0[c])), std::array::from_fn(|c| a.1[c].max(b.1[c])))); std::array::from_fn(|c| 0.5 * (lo[c] + hi[c])) }
    /// The openings some faces mean: the holes in a flat face, or the hole that a face lies in.
    pub fn rims(&self, m: &Mouth) -> Vec<Rim> {
        let c = self.middle();
        let mut out: Vec<Rim> = vec![];
        for on in self.on(&m.faces) {
            let net = Net::new(&self.bodies[on.body]);
            let all: u32 = net.skin.face.iter().max().map_or(0, |f| f + 1);
            for f in on.faces {
                let mine = net.loops(f);
                let away = |l: &Loop, n: P| -> Rim { let n = if dot(n, sub(l.mid(), c)) < 0.0 { n.map(|v| -v) } else { n }; (l.at.clone(), n) };
                let mut found: Vec<Rim> = vec![];
                if let Some(n) = net.flat(f) {
                    let holes: Vec<&Loop> = mine.iter().filter(|l| dot(l.area, n) < 0.0).collect();
                    let most = holes.iter().map(|l| len(l.area)).fold(0.0, f64::max);
                    // holes for screws beside a large one are not meant
                    found.extend(holes.into_iter().filter(|l| len(l.area) > 0.2 * most).map(|l| away(l, n)));
                }
                if found.is_empty() {
                    let edges: std::collections::HashSet<(u32, u32)> = mine.iter().flat_map(|l| l.ids.iter().map(|(a, b)| (*b, *a))).collect();
                    let beside: Vec<Rim> = (0..all).filter(|g| *g != f).filter_map(|g| Some((g, net.flat(g)?))).flat_map(|(g, n)| net.loops(g).into_iter().filter(move |l| dot(l.area, n) < 0.0).map(move |l| (l, n))).filter(|(l, _)| l.ids.iter().any(|e| edges.contains(e))).map(|(l, n)| away(&l, n)).collect();
                    let far = |r: &Rim| { let n = r.0.len() as f64; let m: P = std::array::from_fn(|k| r.0.iter().map(|p| p[k]).sum::<f64>() / n); len(sub(m, c)) };
                    found.extend(beside.into_iter().max_by(|a, b| far(a).total_cmp(&far(b))));
                }
                if found.is_empty() && mine.len() > 1 && let Some(l) = mine.iter().max_by(|a, b| len(sub(a.mid(), c)).total_cmp(&len(sub(b.mid(), c)))) { found.push(away(l, unit(l.area))); }
                for r in found { let same = |a: &Rim, b: &Rim| len(sub(a.0.iter().fold([0.0; 3], |s, p| add(s, *p, 1.0 / a.0.len() as f64)), b.0.iter().fold([0.0; 3], |s, p| add(s, *p, 1.0 / b.0.len() as f64)))) < 1e-3; if !out.iter().any(|o| same(o, &r)) { out.push(r); } }
            }
        }
        out
    }
    pub(crate) fn flow_key(&self) -> String {
        let t = &self.trial;
        let f = &t.flow;
        let mut s = format!("{:?} {:?} {} {}", f.place, f.fluid, t.air, t.dull);
        if f.place == Where::Around { s += &format!(" {} {:?}", f.speed, f.way); } else { for m in &f.mouths { s += &format!(" {:?}{}{}{}{:?}", m.does, m.size, m.push, m.inward, self.on(&m.faces)); } }
        for w in &t.warms { s += &format!(" {:?}{}{:?}", w.kind, w.size, self.on(&w.faces)); }
        for c in &f.chips { s += &format!(" {}:{}:{}", c.step, c.no, c.size); }
        for b in &self.boards { s += &format!(" {}{:?}", b.board.stamp, b.at); }
        s
    }
    fn hot(&self) -> bool { self.trial.warms.iter().any(|w| w.kind != Warmth::Covered && !self.on(&w.faces).is_empty()) || self.trial.flow.chips.iter().any(|c| c.size != 0.0 && self.thing(c).is_some()) }
    fn thing(&self, c: &app_doc::trial::Chip) -> Option<(usize, &app_doc::case::Thing)> { self.boards.iter().enumerate().find(|b| b.1.step == c.step).and_then(|(i, b)| Some((i, b.board.thing(c.no)?))) }
    pub(crate) fn flow_lacks(&self) -> Option<Lack> {
        let f = &self.trial.flow;
        if self.hot() && self.bodies.iter().any(|b| !b.material.known()) { return Some(Lack::Unmade); }
        let has = |d: Does| f.mouths.iter().filter(|m| m.does == d).any(|m| !self.on(&m.faces).is_empty());
        let gone = f.mouths.iter().any(|m| self.on(&m.faces).is_empty() && (m.does == Does::Fan) == (f.place == Where::Case));
        match f.place {
            Where::Around => (f.speed <= 0.0).then_some(Lack::Still),
            Where::Through => if !has(Does::In) { Some(if gone { Lack::GoneMouth } else { Lack::NoIn }) } else if !has(Does::Out) { Some(if gone { Lack::GoneMouth } else { Lack::NoOut }) } else { None },
            Where::Case => if has(Does::Fan) || self.hot() { None } else { Some(if gone { Lack::GoneMouth } else { Lack::Still }) },
        }
    }
}

// ---- the work ----

fn box_of(lo: P, hi: P) -> Skin {
    let pts: Vec<P> = (0..8).map(|i| std::array::from_fn(|c| if i >> c & 1 == 1 { hi[c] } else { lo[c] })).collect();
    let tri = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    Skin { pts, tri, face: (0..12).map(|i| i / 2).collect() }
}
/// m² that some skins cover seen along a direction, mm in.
fn seen_from(skins: &[Skin], d: P) -> f64 {
    const N: usize = 240;
    let u = unit(cross(d, if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }));
    let v = cross(d, u);
    let flat = |p: P| [dot(p, u), dot(p, v)];
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in skins.iter().flat_map(|s| &s.pts) { let q = flat(*p); for c in 0..2 { lo[c] = lo[c].min(q[c]); hi[c] = hi[c].max(q[c]); } }
    let h = [(hi[0] - lo[0]).max(1e-9) / N as f64, (hi[1] - lo[1]).max(1e-9) / N as f64];
    let mut on = vec![false; N * N];
    for s in skins { for t in 0..s.tri.len() {
        let q = s.corners(t).map(flat).map(|q| [(q[0] - lo[0]) / h[0] - 0.5, (q[1] - lo[1]) / h[1] - 0.5]);
        let side = |a: [f64; 2], b: [f64; 2], x: f64, y: f64| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let r = |c: usize| { let l = q.iter().map(|p| p[c]); (l.clone().fold(f64::MAX, f64::min).ceil().max(0.0) as usize, (l.fold(f64::MIN, f64::max).floor() + 1.0).clamp(0.0, N as f64) as usize) };
        let ((a, b), (c, d)) = (r(0), r(1));
        for j in c..d { for i in a..b { let (x, y) = (i as f64, j as f64); let e = [side(q[0], q[1], x, y), side(q[1], q[2], x, y), side(q[2], q[0], x, y)]; if e.iter().all(|e| *e >= 0.0) || e.iter().all(|e| *e <= 0.0) { on[j * N + i] = true; } } }
    } }
    on.iter().filter(|o| **o).count() as f64 * h[0] * h[1] * 1e-6
}

/// All that goes into the sum, kept while it runs.
struct Task { solids: Vec<Solid>, /** Which body of the question each is. */ of: Vec<Option<usize>>, chips: Vec<(u32, usize, P)>, mouths: Vec<run::Mouth>, whose: Vec<u32>, spots: Vec<(usize, P, f64)>, place: run::Where, stuff: Stuff, wind: P }
impl Task {
    fn new(ask: &Ask) -> Result<Self, Lack> {
        let t = &ask.trial;
        let f: &Flow = &t.flow;
        let mut solids: Vec<Solid> = ask.bodies.iter().map(|b| Solid { skin: b.skin(), takes: Takes { leads: b.material.leads.max(0.02), stores: b.material.density * b.material.stores * 1e6 }, watt: 0.0, kept: None, shines: if t.dull { 0.85 } else { b.material.shines }, shown: false }).collect();
        let mut of: Vec<Option<usize>> = (0..solids.len()).map(Some).collect();
        let mut spots = vec![];
        for w in &t.warms { for on in ask.on(&w.faces) { match w.kind {
            Warmth::Kept => solids[on.body].kept = Some(w.size),
            Warmth::Covered => {}
            Warmth::Heats => {
                let all: f64 = ask.on(&w.faces).iter().map(|o| ask.bodies[o.body].skin().area(&o.faces)).sum();
                let s = &solids[on.body].skin;
                let step = (all / 200.0).sqrt();
                for k in (0..s.tri.len()).filter(|k| on.faces.contains(&s.face[*k])) {
                    let [a, b, c] = s.corners(k);
                    let area = len(cross(sub(b, a), sub(c, a))) / 2.0;
                    let n = ((area / step / step).sqrt().ceil() as usize).clamp(1, 24);
                    // the middles of n times n small triangles
                    for i in 0..n { for j in 0..n - i { for up in 0..=usize::from(i + j + 1 < n) { let k = if up == 0 { 1.0 / 3.0 } else { 2.0 / 3.0 }; let (x, y) = ((i as f64 + k) / n as f64, (j as f64 + k) / n as f64); spots.push((on.body, std::array::from_fn(|q| a[q] + x * (b[q] - a[q]) + y * (c[q] - a[q])), w.size * area / all / (n * n) as f64)); } } }
                }
            }
        } } }
        let mut chips = vec![];
        for (i, b) in ask.boards.iter().enumerate() {
            let (q, o) = (&b.board, b.at);
            let at = |lo: P, hi: P| box_of(add(lo, o, 1.0), add(hi, o, 1.0));
            let takes = |leads: f64| Takes { leads, stores: 2e6 };
            solids.push(Solid { skin: at([-q.w / 2.0, -q.d / 2.0, -q.t], [q.w / 2.0, q.d / 2.0, 0.0]), takes: takes(PLATE), watt: 0.0, kept: None, shines: 0.85, shown: f.chips.iter().any(|c| c.step == b.step) });
            of.push(None);
            for th in &q.things {
                let chip = f.chips.iter().find(|c| ask.thing(c).is_some_and(|(k, x)| k == i && x.no == th.no));
                let mut watt = chip.map_or(0.0, |c| c.size);
                for (r, up) in [(th.above, true), (th.below, false)] {
                    let Some(r) = r.filter(|r| r[2] - r[0] > 0.05 && r[3] - r[1] > 0.05) else { continue };
                    // what is flat and stays cold is not in the way
                    if r[4] < 0.8 && chip.is_none() { continue; }
                    let high = r[4].max(0.3);
                    let (lo, hi) = if up { ([r[0], r[1], 0.0], [r[2], r[3], high]) } else { ([r[0], r[1], -q.t - high], [r[2], r[3], -q.t]) };
                    if let Some(c) = chip && watt != 0.0 { chips.push((c.id, solids.len(), add(std::array::from_fn(|k| 0.5 * (lo[k] + hi[k])), o, 1.0))); }
                    solids.push(Solid { skin: at(lo, hi), takes: takes(PART), watt, kept: None, shines: 0.85, shown: watt != 0.0 });
                    of.push(None);
                    watt = 0.0;
                }
            }
        }
        let (mut mouths, mut whose) = (vec![], vec![]);
        let k = per(f.fluid);
        if f.place != Where::Around { for m in f.mouths.iter().filter(|m| (m.does == Does::Fan) == (f.place == Where::Case) && !ask.on(&m.faces).is_empty()) {
            let rims = ask.rims(m);
            let area = |r: &Rim| { let o = r.0[0]; len((1..r.0.len() - 1).fold([0.0; 3], |s, i| add(s, cross(sub(r.0[i], o), sub(r.0[i + 1], o)), 0.5))) };
            let all: f64 = rims.iter().map(area).sum();
            if all <= 0.0 { return Err(Lack::NoHole(m.id)); }
            for r in rims {
                let q = m.size / k * area(&r) / all;
                let along = if m.inward && m.does == Does::Fan { r.1.map(|v| -v) } else { r.1 };
                mouths.push(run::Mouth { rim: r.0, along, does: match m.does { Does::In => run::Does::In(q), Does::Out => run::Does::Out, Does::Fan => run::Does::Fan(q, (m.push > 0.0).then_some(m.push)) } });
                whose.push(m.id);
            }
        } }
        let wind = Way::To(f.way).dir([0.0; 3]).map(|v| v * f.speed);
        let place = match f.place { Where::Around => run::Where::Around(wind), Where::Through => run::Where::Through, Where::Case => run::Where::Case };
        // what it is like near the things that are warm: a little above the air
        let c = t.air + if ask.hot() { 15.0 } else { 0.0 };
        Ok(Self { solids, of, chips, mouths, whose, spots, place, stuff: match f.fluid { Fluid::Air => Stuff::air(c), Fluid::Water => Stuff::water(c) }, wind })
    }
    fn run(&self, fresh: f64, cells: f64, hear: &mut dyn FnMut(f64) -> bool) -> Result<run::Answer, Lack> {
        run::run(&run::Ask { solids: &self.solids, mouths: &self.mouths, place: self.place.clone(), stuff: self.stuff, fresh, spots: &self.spots, down: [0.0, 0.0, -1.0], cells }, hear).map_err(|n| match n {
            No::Empty => Lack::Empty, No::Still => Lack::Still, No::Leaks(p) => Lack::Leaks(p), No::Blocked => Lack::Blocked, No::Shut(i) => Lack::NoHole(self.whose[i]), No::Sound(s) => Lack::Sound(s), No::Stopped => Lack::Stopped, No::Unsure => Lack::Unsure,
        })
    }
    fn warm(&self) -> bool { !self.spots.is_empty() || !self.chips.is_empty() || self.solids.iter().any(|s| s.kept.is_some()) }
    /// The number everybody looks at first.
    fn main(&self, a: &run::Answer) -> f64 {
        match self.place { run::Where::Around(w) => { let d = unit(w); a.force[0].iter().zip(a.force[1]).zip(d).map(|((p, r), d)| (p + r) * d).sum() } run::Where::Through => self.fall(a), run::Where::Case => if self.warm() { self.hottest(a).1 } else { a.mouths.iter().map(|m| m.0.abs()).sum() } }
    }
    fn fall(&self, a: &run::Answer) -> f64 {
        let mean = |inn: bool| { let l: Vec<_> = self.mouths.iter().zip(&a.mouths).filter(|(m, _)| matches!(m.does, run::Does::In(_)) == inn).map(|(_, v)| (v.0.abs(), v.1)).collect(); let q: f64 = l.iter().map(|v| v.0).sum(); l.iter().map(|v| v.0 * v.1).sum::<f64>() / q.max(1e-30) };
        mean(true) - mean(false)
    }
    /// °C above the air, and where.
    fn hottest(&self, a: &run::Answer) -> (P, f64) {
        let g = &a.grid;
        let Some(t) = &a.warm else { return ([0.0; 3], 0.0) };
        g.inside().map(|q| (g.at(q), q)).filter(|(i, _)| a.body[*i] > 0).map(|(i, q)| (q, t[i] as f64)).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(([0.0; 3], 0.0), |(q, v)| (a.at_cell(q), v))
    }
}

/// Where the lines begin: spread over what comes at it, at the openings, and over the warm parts.
fn seeds(ask: &Ask, k: &Task, a: &run::Answer) -> Vec<(P, bool)> {
    let (lo, hi) = k.solids.iter().map(|s| s.skin.bounds()).fold(([f64::MAX; 3], [f64::MIN; 3]), |a, b| (std::array::from_fn(|c| a.0[c].min(b.0[c])), std::array::from_fn(|c| a.1[c].max(b.1[c]))));
    let mid: P = std::array::from_fn(|c| 0.5 * (lo[c] + hi[c]));
    let ring = |c: P, u: P, v: P, r: f64, out: &mut Vec<(P, bool)>, both: bool| for (s, n) in [(0.0, 1), (0.4, 5), (0.8, 9)] { for i in 0..n { let w = (i as f64 + s) / n as f64 * std::f64::consts::TAU; out.push((add(add(c, u, r * s * w.cos()), v, r * s * w.sin()), both)); } };
    let sides = |d: P| { let u = unit(cross(d, if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] })); (u, cross(d, u)) };
    let mut out = vec![];
    if ask.trial.flow.place == Where::Around {
        let d = unit(k.wind);
        let (u, v) = sides(d);
        let wide = |w: P| k.solids.iter().flat_map(|s| &s.skin.pts).map(|p| dot(sub(*p, mid), w).abs()).fold(0.0, f64::max);
        let (r, s, t) = (wide(d), wide(u), wide(v));
        let more = 0.25 * s.max(t);
        let (s, t) = (s + more, t + more);
        let back = r + 0.9 * s.max(t);
        let (n, m) = (((7.0 * (s / t).sqrt()).round() as usize).clamp(3, 11), ((7.0 * (t / s).sqrt()).round() as usize).clamp(3, 11));
        for i in 0..n { for j in 0..m { out.push((add(add(add(mid, d, -back), u, s * ((2 * i + 1) as f64 / n as f64 - 1.0)), v, t * ((2 * j + 1) as f64 / m as f64 - 1.0)), false)); } }
        return out;
    }
    for m in &k.mouths {
        let c: P = std::array::from_fn(|c| m.rim.iter().map(|p| p[c]).sum::<f64>() / m.rim.len() as f64);
        let r = m.rim.iter().map(|p| len(sub(*p, c))).fold(f64::MAX, f64::min);
        let (u, v) = sides(m.along);
        // just inside of the body
        let inn = if matches!(m.does, run::Does::Fan(..)) { 0.0 } else { -1.0 };
        ring(add(c, m.along, inn * 1.5 * a.finest), u, v, r, &mut out, true);
    }
    for (_, _, c) in &k.chips { for d in [[0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] { out.push(([c[0] + d[0] * 6.0, c[1] + d[1] * 6.0, c[2] + 5.0], true)); } }
    if ask.trial.flow.place == Where::Case { for i in 0..4 { for j in 0..4 { for h in [0.35, 0.75] { out.push(([lo[0] + (hi[0] - lo[0]) * (i as f64 + 0.5) / 4.0, lo[1] + (hi[1] - lo[1]) * (j as f64 + 0.5) / 4.0, lo[2] + (hi[2] - lo[2]) * h], true)); } } } }
    out
}

pub(crate) fn answer(ask: &Ask, rough: bool, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
    let t = &ask.trial;
    let k = Task::new(ask)?;
    // as many cells as there is patience for
    let cells = if rough { 9000.0 } else { match t.finely { Finely::Quick => 20_000.0, Finely::Good => 45_000.0, Finely::Best => 160_000.0 } };
    let (first, share) = if rough { (None, 0.0) } else { (Some(k.run(t.air, cells / 4.0, &mut |s| hear(0.2 * s))?), 0.2) };
    let a = k.run(t.air, cells, &mut |s| hear(share + (0.97 - share) * s))?;
    let (now, was) = (k.main(&a), first.as_ref().map(|f| k.main(f)));
    drop(first);
    let coarse = was.map_or(0.3, |w| (w - now).abs() / now.abs().max(1e-12));
    let sway = match k.place { run::Where::Around(_) => a.sway[0], run::Where::Through => a.sway[1], run::Where::Case => if k.warm() { a.sway[2] } else { 0.0 } };
    // what published cases of this kind were off by, see `tests` of app-flow
    let kind = match k.place { run::Where::Around(_) => if a.re > 1000.0 { 0.12 } else { 0.05 }, run::Where::Through => if a.re > 2300.0 { 0.1 } else { 0.03 }, run::Where::Case => 0.2 };
    let unsure = (kind * kind + (0.5 * coarse).powi(2) + sway * sway).sqrt();
    let drag = matches!(k.place, run::Where::Around(_)).then(|| {
        let d = unit(k.wind);
        let f: P = std::array::from_fn(|c| a.force[0][c] + a.force[1][c]);
        let along = dot(f, d);
        let skins: Vec<Skin> = k.solids.iter().map(|s| s.skin.clone()).collect();
        let front = seen_from(&skins, d);
        Drag { along, across: len(add(f, d, -along)), cd: along / (0.5 * k.stuff.density * dot(k.wind, k.wind) * front).max(1e-30), front }
    });
    let amount = per(t.flow.fluid);
    let mut mouths: Vec<(u32, f64, f64, Option<f64>)> = vec![];
    for (id, v) in k.whose.iter().zip(&a.mouths) { let c = k.warm().then_some(v.2 + t.air); match mouths.iter_mut().find(|m| m.0 == *id) { Some(m) => { let all = m.1 + v.0.abs() * amount; if let (Some(x), Some(c)) = (&mut m.3, c) { *x += (c - *x) * v.0.abs() * amount / all.max(1e-30); } m.1 = all; } None => mouths.push((*id, v.0.abs() * amount, v.1, c)) } }
    let step = a.finest.max(0.2);
    let mine: Vec<usize> = (0..ask.bodies.len()).collect();
    let pressed: Vec<Option<Drawn>> = mine.iter().map(|b| Some(Drawn::new(&ask.bodies[*b].mesh, step, |p, n| (a.press_at(p, n).unwrap_or(0.0), [0.0; 3])))).collect();
    let press = pressed.iter().flatten().flat_map(|d| &d.bent.v).map(|v| v[0] as f64).fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v), r.1.max(v)));
    let warmest = k.warm().then(|| { let (p, v) = k.hottest(&a); let g = a.grid.at(a.grid.find(a.inside_of(p))); let body = (a.body[g] as usize).checked_sub(1).and_then(|s| k.of[s]); (Place { body: body.unwrap_or(0), at: p, out: [0.0, 0.0, 1.0], face: 0 }, v + t.air) });
    let drawn = if k.warm() { mine.iter().map(|b| Some(Drawn::new(&ask.bodies[*b].mesh, step, |p, _| (a.warm_at(p, Some(*b)).unwrap_or(0.0) + t.air, [0.0; 3])))).collect() } else { pressed.clone() };
    let spans: Vec<Option<(f64, f64)>> = drawn.iter().map(|d: &Option<Drawn>| d.as_ref().filter(|_| k.warm()).map(|d| d.bent.v.iter().fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v[0] as f64), r.1.max(v[0] as f64))))).collect();
    let skins = k.warm().then(|| spans.iter().flatten().fold((f64::MAX, f64::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1))));
    let weak = spans.iter().enumerate().filter_map(|(i, s)| Some((i, s.as_ref()?.1, ask.bodies[i].material.softens))).max_by(|a, b| (a.1 - a.2).total_cmp(&(b.1 - b.2)));
    let gives = k.solids.iter().any(|s| s.kept.is_some()).then(|| k.solids.iter().zip(&a.gives).filter(|s| s.0.kept.is_some()).map(|s| s.1).sum());
    let chips = k.chips.iter().map(|(id, s, p)| (*id, a.warm_at(*p, Some(*s)).unwrap_or(0.0) + t.air)).collect();
    let mut paths: Vec<Vec<(P, f64)>> = seeds(ask, &k, &a).into_iter().map(|(p, both)| a.path(p, both, 900)).filter(|l| l.len() > 4).collect();
    // no line longer than what is looked at
    let size = { let (lo, hi) = k.solids.iter().map(|s| s.skin.bounds()).fold(([f64::MAX; 3], [f64::MIN; 3]), |a, b| (std::array::from_fn(|c| a.0[c].min(b.0[c])), std::array::from_fn(|c| a.1[c].max(b.1[c])))); (lo, hi, len(sub(hi, lo))) };
    for l in &mut paths { let near = |p: &P| (0..3).all(|c| p[c] > size.0[c] - 0.9 * size.2 && p[c] < size.1[c] + 0.9 * size.2); let from = l.iter().position(|p| near(&p.0)).unwrap_or(0); l.drain(..from); let end = l.iter().position(|p| !near(&p.0)).unwrap_or(l.len()); l.truncate(end); }
    paths.retain(|l| l.len() > 4);
    let made: f64 = k.spots.iter().map(|s| s.2).sum::<f64>() + k.solids.iter().map(|s| s.watt).sum::<f64>();
    let lines = crate::draw::tubes(&paths, size.2 / 900.0);
    let f = Flowed { fastest: a.fastest, drag, fall: (t.flow.place == Where::Through).then(|| k.fall(&a)), mouths, warmest, chips, press, pressed, lines, paths, re: a.re, whirls: a.whirls, unsure, coarse, skins, weak, gives, out: (made > 0.0 && k.solids.iter().all(|s| s.kept.is_none())).then(|| a.leaves / made) };
    let grams = ask.bodies.iter().map(|b| b.skin().volume().abs() * b.material.density / 1000.0).sum();
    hear(1.0);
    Ok(Answer { rough, key: ask.key(), drawn, strain: None, warmed: None, flowed: Some(f), swung: None, pairs: vec![], bolts: vec![], cells: a.cells, size: (0..3).flat_map(|c| (0..a.grid.n()[c]).map(move |i| (c, i))).map(|(c, i)| a.grid.row[c].wide(i + app_flow::grid::EDGE)).fold(f64::MAX, f64::min) * 1000.0, grams, seconds: 0.0 })
}
