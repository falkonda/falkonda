//! From bodies, a wind, openings, fans and heat to an answer: lays the grid, marches until it is steady or its mean is, and says how
//! much it still moved. Millimetres go in, everything inside is in metres.
use crate::P;
use crate::cut::{Cut, flats, reached};
use crate::flow::{FLOWS, Flow, Gate, POOL, SHUT, Setup, Side};
use crate::grid::{EDGE, Grid, Want, within};
use crate::warm::{self, Takes, Warm};
use app_solve::cells::{Skin, cross, dot, sub, unit};
use rayon::prelude::*;

/// Something that flows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff { /** kg/m³ */ pub density: f64, /** m²/s */ pub nu: f64, /** W/(m K) */ pub leads: f64, /** J/(kg K) */ pub stores: f64, /** How much larger it gets for each degree. */ pub grows: f64, /** m/s: sound in it. */ pub sound: f64 }
impl Stuff {
    /// Dry air at the pressure of the sea, by its temperature (Sutherland).
    pub fn air(c: f64) -> Self { let t = (c + 273.15).max(150.0); let d = 101_325.0 / 287.05 / t; let mu = 1.716e-5 * (t / 273.15).powf(1.5) * (273.15 + 110.4) / (t + 110.4); Self { density: d, nu: mu / d, leads: 0.02414 * (t / 273.15).powf(1.5) * (273.15 + 194.0) / (t + 194.0), stores: 1006.0, grows: 1.0 / t, sound: 20.05 * t.sqrt() } }
    /// Water between freezing and boiling.
    pub fn water(c: f64) -> Self { let t = c.clamp(0.5, 99.0); let mu = 2.414e-5 * 10f64.powf(247.8 / (t + 133.15)); let d = 1000.0 * (1.0 - (t + 288.9414) * (t - 3.9863).powi(2) / (508_929.2 * (t + 68.12963))); Self { density: d, nu: mu / d, leads: 0.5562 + 0.00199 * t - 8.0e-6 * t * t, stores: 4186.0, grows: (-6.4e-5 + 1.7e-5 * t - 2.0e-7 * t * t).clamp(-7e-5, 7.5e-4), sound: 1480.0 } }
    pub fn takes(&self) -> Takes { Takes { leads: self.leads, stores: self.density * self.stores } }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// m³/s that go in here.
    In(f64),
    /// Free to leave.
    Out,
    /// A fan that blows along the direction of the rim: m³/s with nothing in its way, and Pa when nothing gets through. No Pa: it always moves that much.
    Fan(f64, Option<f64>),
}
/// A hole with something at it. The rim runs so that `along` looks out of the body.
#[derive(Clone, Debug, PartialEq)]
pub struct Mouth { pub rim: Vec<P>, pub along: P, pub does: Does }

#[derive(Clone)]
pub struct Solid { pub skin: Skin, pub takes: Takes, /** W made in it. */ pub watt: f64, /** °C it is kept at. */ pub kept: Option<f64>, /** How much of the rays of a black skin it gives off. */ pub shines: f64, /** The grid has to show how thick it is, however thin. */ pub shown: bool }
#[derive(Clone, Debug, PartialEq)]
pub enum Where { /** Wind at m/s from far away. */ Around(P), /** Only the inside, between the mouths. */ Through, /** In still air, with fans, slits and warm air that rises. */ Case }
pub struct Ask<'a> {
    pub solids: &'a [Solid], pub mouths: &'a [Mouth], pub place: Where, pub stuff: Stuff,
    /// °C of what comes in.
    pub fresh: f64,
    /// W at places on the surface: body, where, how much.
    pub spots: &'a [(usize, P, f64)],
    /// Down.
    pub down: P,
    pub cells: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    /// Nothing solid; nothing that moves the fluid.
    Empty, Still,
    /// The inside is not closed: the fluid gets out here, mm.
    Leaks(P),
    /// No way from an inlet to an outlet.
    Blocked,
    /// A mouth has no opening the fluid could go through, by its number.
    Shut(usize),
    /// Too fast: this share of the speed of sound.
    Sound(f64),
    Stopped, Unsure,
}

/// What moved, as means over the time it was looked at.
#[derive(Clone, Debug)]
pub struct Answer {
    pub grid: Grid, turn: [P; 3],
    /// m/s in the middle of each cell, along the directions of the grid; Pa; °C above what comes in.
    pub speed: [Vec<f32>; 3], pub press: Vec<f32>, pub warm: Option<Vec<f32>>,
    /// The body of each cell, counted from one, and whether anything flows there.
    pub body: Vec<u16>, pub live: Vec<bool>,
    /// N on all bodies together: from pressure and from rubbing.
    pub force: [P; 2],
    /// For each mouth: m³/s along it, Pa in front of it (for a fan what it pushes up), °C of what goes through.
    pub mouths: Vec<(f64, f64, f64)>,
    /// W that each body gives to what is around it, at the end.
    pub gives: Vec<f64>,
    /// W the fluid carries away. As much as is made when it is settled.
    pub leaves: f64,
    /// How far each number was from settled, as a share: the force, the pressure, the warmth.
    pub sway: [f64; 3],
    /// It never came to rest: whirls. The numbers are means.
    pub whirls: bool,
    /// Speed times size over rubbing, with what was taken as size, m.
    pub re: f64, pub size: f64, pub fastest: f64,
    pub cells: usize, pub finest: f64, pub steps: usize, pub seconds: f64,
}

fn turned(t: &[P; 3], p: P) -> P { [dot(t[0], p), dot(t[1], p), dot(t[2], p)] }
fn back(t: &[P; 3], p: P) -> P { std::array::from_fn(|c| (0..3).map(|a| t[a][c] * p[a]).sum()) }
const MM: f64 = 1e-3;
/// On the way to a steady answer the warmth runs ahead of the flow by this much: the air far off and the walls take long to get warm,
/// and what makes them warm is missing everywhere until then. What is steady in the end does not depend on it.
const HASTE: f64 = 20.0;

/// A hole as the grid sees it.
struct Hole { mid: P, out: P, rim: Vec<P>, wide: f64, area: f64 }
impl Hole {
    fn new(m: &Mouth, t: &[P; 3]) -> Self {
        let rim: Vec<P> = m.rim.iter().map(|p| turned(t, p.map(|v| v * MM))).collect();
        let n = rim.len().max(1) as f64;
        let mid = std::array::from_fn(|c| rim.iter().map(|p| p[c]).sum::<f64>() / n);
        let mut a = [0.0; 3];
        for i in 0..rim.len() { let x = cross(sub(rim[i], mid), sub(rim[(i + 1) % rim.len()], mid)); for c in 0..3 { a[c] += x[c] / 2.0; } }
        let wide = rim.iter().map(|p| { let d = sub(*p, mid); dot(d, d).sqrt() }).fold(0.0, f64::max);
        Self { mid, out: unit(turned(t, m.along)), rim, wide, area: dot(a, a).sqrt() }
    }
    /// Whether a way crosses it, the hole made larger by `more`.
    fn crossed(&self, p: P, q: P, more: f64) -> bool {
        let (a, b) = (dot(sub(p, self.mid), self.out), dot(sub(q, self.mid), self.out));
        // a middle exactly on the hole counts as outside
        if (a >= 0.0) == (b >= 0.0) { return false; }
        let k = a / (a - b);
        let x: P = std::array::from_fn(|c| p[c] + k * (q[c] - p[c]) - self.mid[c]);
        let s = self.wide / (self.wide + more);
        let x = x.map(|v| v * s);
        // two directions in the plane, and rays through the rim
        let c = (0..3).max_by(|a, b| self.out[*a].abs().total_cmp(&self.out[*b].abs())).unwrap_or(2);
        let (u, v) = ((c + 1) % 3, (c + 2) % 3);
        let mut inside = false;
        for i in 0..self.rim.len() { let (a, b) = (sub(self.rim[i], self.mid), sub(self.rim[(i + 1) % self.rim.len()], self.mid)); if (a[v] > x[v]) != (b[v] > x[v]) && x[u] < (b[u] - a[u]) * (x[v] - a[v]) / (b[v] - a[v]) + a[u] { inside = !inside; } }
        inside
    }
    /// The sides of cells it goes through, and whether `out` looks along the axis there.
    fn sides(&self, g: &Grid, cut: &Cut) -> Vec<(usize, usize, f64)> {
        let cell = |i: [usize; 3]| (0..3).map(|a| g.row[a].wide(i[a])).fold(0.0, f64::max);
        let m = g.find(self.mid);
        let more = 1.5 * cell(m);
        let r = self.wide + more * 2.0;
        let (lo, hi) = (g.find(self.mid.map(|v| v - r)), g.find(self.mid.map(|v| v + r)));
        let mut l = vec![];
        let mut seeds = vec![];
        for k in lo[2]..=hi[2] { for j in lo[1]..=hi[1] { for i in lo[0]..=hi[0] { let q = [i, j, k]; for c in 0..3 {
            if q[c] == EDGE { continue; }
            let at = g.at(q);
            if cut.open[c][at] < 0.05 { continue; }
            let p: P = std::array::from_fn(|a| g.row[a].c[q[a]]);
            let mut o = p;
            o[c] = g.row[c].c[q[c] - 1];
            if self.crossed(o, p, more) { let s = if self.out[c] >= 0.0 { 1.0 } else { -1.0 }; l.push((c, at, s)); if self.crossed(o, p, 0.0) { seeds.push(if s > 0.0 { at - g.step[c] } else { at }); } }
        } } } }
        // made larger it may stand out beyond the wall: only what hangs together with the hole itself counts
        let inner = |x: &(usize, usize, f64)| if x.2 > 0.0 { x.1 - g.step[x.0] } else { x.1 };
        let mut left: std::collections::HashSet<usize> = l.iter().map(inner).collect();
        let mut ok = std::collections::HashSet::new();
        while let Some(i) = seeds.pop() { if !left.remove(&i) { continue; } ok.insert(i); for a in 0..3 { if cut.open[a][i] > 0.0 { seeds.push(i - g.step[a]); } if cut.open[a][i + g.step[a]] > 0.0 { seeds.push(i + g.step[a]); } } }
        l.retain(|x| ok.contains(&inner(x)));
        l
    }
}

/// A row of numbers through time: its mean over the last part, how much it sways and whether it still drifts.
#[derive(Default)]
struct Eye { t: Vec<f64>, v: Vec<f64> }
impl Eye {
    fn see(&mut self, t: f64, v: f64) { self.t.push(t); self.v.push(v); }
    fn mean(&self, from: f64, to: f64) -> f64 { let i = self.t.partition_point(|t| *t < from); let j = self.t.partition_point(|t| *t < to).max(i + 1).min(self.t.len()); if i >= j { return self.v.last().copied().unwrap_or(0.0); } self.v[i..j].iter().sum::<f64>() / (j - i) as f64 }
    /// How far the means of the last two stretches of this length are apart, and how much it moves within the last one.
    fn drift(&self, long: f64) -> Option<(f64, f64)> {
        let now = *self.t.last()?;
        if now < 2.0 * long + self.t[0] { return None; }
        let i = self.t.partition_point(|t| *t < now - long);
        let (lo, hi) = self.v[i..].iter().fold((f64::MAX, f64::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
        Some(((self.mean(now - long, now + 1.0) - self.mean(now - 2.0 * long, now - long)).abs(), hi - lo))
    }
}

/// Where it is open to the outside: from the nearest cell that can see out along an axis, the last place on that line with walls around it.
fn gap(g: &Grid, open: &[Vec<f32>; 3], from: Vec<usize>) -> Option<[usize; 3]> {
    let n = g.n();
    let cell = |i: usize| [i % g.step[1], i / g.step[1] % (g.step[2] / g.step[1]), i / g.step[2]];
    // the next cell along an axis, `Err` at the edge of the box, `None` at a wall
    let next = |i: usize, a: usize, up: bool| -> Option<Result<usize, ()>> {
        if open[a][if up { i + g.step[a] } else { i }] <= 0.05 { return None; }
        let p = cell(i)[a];
        Some(if if up { p + 1 >= EDGE + n[a] } else { p <= EDGE } { Err(()) } else { Ok(if up { i + g.step[a] } else { i - g.step[a] }) })
    };
    let line = |i: usize, a: usize, up: bool| -> Option<Vec<usize>> { let mut l = vec![i]; loop { match next(*l.last()?, a, up)? { Ok(j) => l.push(j), Err(()) => return Some(l) } } };
    let mut seen = vec![false; g.all];
    let mut todo: std::collections::VecDeque<usize> = from.into();
    for i in &todo { seen[*i] = true; }
    while let Some(i) = todo.pop_front() {
        for a in 0..3 { for up in [false, true] {
            if let Some(l) = line(i, a, up) {
                let held = |i: usize| (0..3).filter(|b| *b != a).flat_map(|b| [(b, false), (b, true)]).filter(|(b, up)| line(i, *b, *up).is_none()).count();
                return Some(cell(l.iter().rev().copied().find(|i| held(*i) >= 3).unwrap_or(i)));
            }
            if let Some(Ok(j)) = next(i, a, up) && !seen[j] { seen[j] = true; todo.push_back(j); }
        } }
    }
    None
}

/// Cells that are worth a thread of their own. With fewer, waking it takes longer than what it does.
const EACH: f64 = 15_000.0;

/// Works it out. `hear` gets how far it is and stops it with `false`.
pub fn run(ask: &Ask, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, No> {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    let many = ((ask.cells / EACH) as usize).clamp(1, rayon::current_num_threads());
    let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(many).build() else { return march(ask, hear) };
    // all of it runs inside the pool: a call from outside would wake a thread for each small sum
    let (tell, told) = std::sync::mpsc::channel();
    let go = AtomicBool::new(true);
    std::thread::scope(|s| {
        let go = &go;
        let job = s.spawn(move || pool.install(move || march(ask, &mut |p| tell.send(p).is_ok() && go.load(Relaxed))));
        while let Ok(p) = told.recv() { if !hear(p) { go.store(false, Relaxed); } }
        job.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}
fn march(ask: &Ask, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, No> {
    let clock = std::time::Instant::now();
    if ask.solids.is_empty() || ask.solids.iter().all(|s| s.skin.tri.is_empty()) { return Err(No::Empty); }
    let wind = if let Where::Around(w) = ask.place { dot(w, w).sqrt() } else { 0.0 };
    // the wind blows along x, whatever way it comes from
    let turn: [P; 3] = if wind > 0.0 && let Where::Around(w) = ask.place {
        let x = unit(w);
        if x.iter().any(|v| v.abs() > 0.99999) { let a = (0..3).find(|a| x[*a].abs() > 0.9).unwrap_or(0); let e = |k: usize, s: f64| -> P { std::array::from_fn(|c| if c == k { s } else { 0.0 }) }; let (u, v) = (e(a, x[a].signum()), e((a + 1) % 3, 1.0)); [u, v, cross(u, v)] }
        else { let z = if x[2].abs() < 0.95 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }; let y = unit(cross(z, x)); [x, y, cross(x, y)] }
    } else { [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
    let skins: Vec<Skin> = ask.solids.iter().map(|s| Skin { pts: s.skin.pts.iter().map(|p| turned(&turn, p.map(|v| v * MM))).collect(), tri: s.skin.tri.clone(), face: s.skin.face.clone() }).collect();
    let all: Vec<&Skin> = skins.iter().collect();
    let (lo, hi) = skins.iter().flat_map(|s| s.pts.iter()).fold(([f64::MAX; 3], [f64::MIN; 3]), |a, p| (std::array::from_fn(|c| a.0[c].min(p[c])), std::array::from_fn(|c| a.1[c].max(p[c]))));
    let long: P = std::array::from_fn(|c| (hi[c] - lo[c]).max(1e-6));
    let most = long.iter().copied().fold(0.0, f64::max);
    let holes: Vec<Hole> = ask.mouths.iter().map(|m| Hole::new(m, &turn)).collect();

    // how large the box around it is
    let through = ask.place == Where::Through;
    let face = (long[1] * long[2]).sqrt();
    let (from, to): (P, P) = match ask.place {
        Where::Around(_) => { let s = 3.5 * face + 0.5 * long[1].max(long[2]); ([lo[0] - s, lo[1] - s, lo[2] - s], [hi[0] + 2.2 * s, hi[1] + s, hi[2] + s]) }
        Where::Through => (lo, hi),
        Where::Case => { let s = 0.6 * most; ([lo[0] - s, lo[1] - s, lo[2] - s], [hi[0] + s, hi[1] + s, hi[2] + s]) }
    };
    let mut planes = flats(&all);
    for (k, s) in skins.iter().zip(ask.solids) { if s.shown { let (a, b) = k.bounds(); for c in 0..3 { planes[c].extend([(a[c], f64::INFINITY), (b[c], f64::INFINITY)]); } } }
    for c in 0..3 { planes[c].extend([(lo[c], 1.0), (hi[c], 1.0)]); }
    for h in &holes { for c in 0..3 { if h.out[c].abs() > 0.9999 { planes[c].push((h.mid[c], h.area * 2.0)); } } }
    // where something changes along a direction; a long straight piece needs no short cells along it
    let busy: [Vec<(f64, f64)>; 3] = std::array::from_fn(|c| {
        let mut l: Vec<(f64, f64)> = skins.iter().flat_map(|s| (0..s.tri.len()).filter_map(move |t| { let [a, b, d] = s.corners(t); let n = cross(sub(b, a), sub(d, a)); (n[c].abs() > 0.05 * dot(n, n).sqrt()).then(|| (a[c].min(b[c]).min(d[c]), a[c].max(b[c]).max(d[c]))) })).collect();
        l.extend(holes.iter().map(|h| h.rim.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[c]), a.1.max(p[c])))));
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut m: Vec<(f64, f64)> = vec![];
        for q in l { match m.last_mut() { Some(e) if q.0 <= e.1 => e.1 = e.1.max(q.1), _ => m.push(q) } }
        m
    });
    let want: [Want; 3] = std::array::from_fn(|c| Want { from: from[c], to: to[c], planes: planes[c].clone(), near: busy[c].clone(), body: (lo[c], hi[c]), longest: 6.0, tight: through, grow: 0.28, least: 1 });
    let finest = holes.iter().map(|h| h.wide / 12.0).fold(most / 400.0, f64::min);
    let two = want.clone().map(|w| Want { least: 2, ..w });
    let (one, two) = (within(&want, ask.cells, finest), within(&two, ask.cells, finest));
    // two cells in every thin wall and slit, unless all others have to pay too much for them
    let (grid, finest) = if two.1 < 1.3 * one.1 { two } else { one };
    let g = &grid;
    let cut = Cut::new(g, &all, 2e-5);

    // where the mouths are, and what is inside
    let mut kind = vec![FLOWS; g.all];
    let mut gates = vec![];
    let mut sides_of: Vec<Vec<(usize, usize, f64)>> = vec![];
    let mut open = cut.open.clone();
    for (i, h) in holes.iter().enumerate() { let s = h.sides(g, &cut); if s.is_empty() { return Err(No::Shut(i)); } for (c, at, _) in &s { open[*c][*at] = 0.0; } sides_of.push(s); }
    let outer = |c: usize, at: usize, s: f64| if s > 0.0 { (at - g.step[c], at) } else { (at, at - g.step[c]) };
    if through {
        let first: Vec<usize> = sides_of.iter().flatten().map(|(c, at, s)| outer(*c, *at, *s).0).filter(|i| cut.body[*i] == 0).collect();
        let ok = reached(g, &open, &kind, first.clone());
        let n = g.n();
        for q in g.inside() { let at = g.at(q); if !ok[at] { kind[at] = SHUT; } else if (0..3).any(|a| (q[a] == EDGE || q[a] == EDGE + n[a] - 1) && cut.open[a][if q[a] == EDGE { at } else { at + g.step[a] }] > 0.05 && cut.body[at] == 0) {
            // at the edge of the box and no mouth there: it is open to the outside
            let at = |q: [usize; 3]| -> P { std::array::from_fn(|c| g.row[c].c[q[c]]) };
            let p = at(q);
            let mine = holes.iter().any(|h| { let d = sub(p, h.mid); dot(d, d).sqrt() < h.wide + 3.0 * finest });
            if !mine { let p = gap(g, &open, first).map_or(p, at); return Err(No::Leaks(back(&turn, p).map(|v| v / MM))); }
        } }
        for (m, s) in ask.mouths.iter().zip(&sides_of) { if m.does == Does::Out { for (c, at, s) in s { let o = outer(*c, *at, *s).1; if !ok[o] { kind[o] = POOL; } } } }
        if !ask.mouths.iter().any(|m| m.does == Does::Out) || !ask.mouths.iter().any(|m| matches!(m.does, Does::In(_) | Does::Fan(..))) { return Err(No::Blocked); }
    }
    // the fans and inlets: one gate for each axis, with the share of the flow that goes along it
    let mut gate_of: Vec<Vec<usize>> = vec![vec![]; ask.mouths.len()];
    let area = |c: usize, at: usize| { let q = [at % g.step[1], at / g.step[1] % (g.step[2] / g.step[1]), at / g.step[2]]; cut.open[c][at] as f64 * (0..3).filter(|b| *b != c).map(|b| g.row[b].wide(q[b])).product::<f64>() };
    let mut share: Vec<f64> = vec![];
    for (i, (m, h)) in ask.mouths.iter().zip(&holes).enumerate() {
        if m.does == Does::Out { continue; }
        let into = if matches!(m.does, Does::In(_)) { -1.0 } else { 1.0 };
        let sum: f64 = sides_of[i].iter().map(|(c, at, _)| area(*c, *at) * h.out[*c].abs()).sum();
        for c in 0..3 {
            let at: Vec<usize> = sides_of[i].iter().filter(|s| s.0 == c).map(|s| s.1).collect();
            if at.is_empty() || h.out[c].abs() < 1e-6 { continue; }
            let a: f64 = at.iter().map(|x| area(c, *x)).sum();
            gate_of[i].push(gates.len());
            share.push(into * a * h.out[c] / sum);
            gates.push(Gate { axis: c, at, flow: 0.0 });
        }
    }

    // how fast it will be about, and how large what it goes past is
    let given = |m: &Mouth| match m.does { Does::In(q) | Does::Fan(q, _) => q.abs(), Does::Out => 0.0 };
    let (mut fast, mut size) = (wind, if wind > 0.0 { face } else { most });
    for (m, h) in ask.mouths.iter().zip(&holes) { let v = given(m) / h.area.max(1e-12); if v > fast { fast = v; size = 2.0 * (h.area / std::f64::consts::PI).sqrt(); } }
    let watts: f64 = ask.solids.iter().map(|s| s.watt.abs()).sum::<f64>() + ask.spots.iter().map(|s| s.2.abs()).sum::<f64>();
    let hot = watts > 0.0 || ask.solids.iter().any(|s| s.kept.is_some());
    let rises = ask.place == Where::Case && hot && ask.stuff.grows != 0.0;
    if rises {
        // the speed at which warm air rises along something this high, for a guess of how warm it gets
        let skin: f64 = skins.iter().map(|s| { let mut f = s.face.clone(); f.sort_unstable(); f.dedup(); s.area(&f) }).sum::<f64>().max(1e-9);
        let warmer = ask.solids.iter().filter_map(|s| s.kept).map(|k| (k - ask.fresh).abs()).fold((watts / skin / 6.0).min(150.0), f64::max);
        let v = 0.5 * (9.81 * ask.stuff.grows.abs() * warmer * most).sqrt();
        if v > fast { fast = v; size = most; }
    }
    if fast <= 0.0 { return Err(No::Still); }
    if fast / ask.stuff.sound > 0.3 { return Err(No::Sound(fast / ask.stuff.sound)); }
    let re = fast * size / ask.stuff.nu;
    let swirl = match ask.place { Where::Around(_) => re > 1000.0, Where::Through => re > 2300.0, Where::Case => re > 2300.0 };

    let sides = match ask.place { Where::Around(_) => [Side::In([wind, 0.0, 0.0]), Side::Open, Side::Slip, Side::Slip, Side::Slip, Side::Slip], Where::Through => [Side::Wall([0.0; 3]); 6], Where::Case => [Side::Open; 6] };
    let mut f = Flow::new(Setup { grid: g, cut: &cut, sides, kind, gates, nu: ask.stuff.nu, swirl });
    // in rooms and pipes the walls make the whirls and are near everywhere: a rule of the walls does it. Behind something in the wind they have to be seen.
    let mixed = swirl && !matches!(ask.place, Where::Around(_));
    if mixed { f.mixed(); }
    if wind > 0.0 { f.begin([wind, 0.0, 0.0]); }
    let mut rate: Vec<f64> = ask.mouths.iter().map(given).collect();
    let blow = |f: &mut Flow, rate: &[f64]| { for (i, l) in gate_of.iter().enumerate() { for k in l { f.gates[*k].flow = rate[i] * share[*k]; } } f.blow(); };
    blow(&mut f, &rate);

    // heat: what each body makes, and what goes in at places on its skin
    let takes: Vec<Takes> = ask.solids.iter().map(|s| s.takes).collect();
    let mut warm = hot.then(|| {
        let mut makes = vec![0f32; g.all];
        let mut room = vec![0.0; ask.solids.len()];
        for q in g.inside() { let b = cut.body[g.at(q)]; if b > 0 { room[b as usize - 1] += g.volume(q); } }
        for q in g.inside() { let at = g.at(q); let b = cut.body[at]; if b > 0 && ask.solids[b as usize - 1].watt != 0.0 { makes[at] += (ask.solids[b as usize - 1].watt * g.volume(q) / room[b as usize - 1]) as f32; } }
        // a body too thin for the grid warms the cell it is in
        for (i, s) in ask.solids.iter().enumerate() { if room[i] == 0.0 && s.watt != 0.0 { let (a, b) = skins[i].bounds(); makes[g.at(g.find(std::array::from_fn(|c| 0.5 * (a[c] + b[c]))))] += s.watt as f32; } }
        for (b, p, w) in ask.spots {
            let q = g.find(turned(&turn, p.map(|v| v * MM)));
            // the nearest cell of that body
            let mut best = (f64::MAX, g.at(q));
            for k in q[2].saturating_sub(2).max(EDGE)..=(q[2] + 2).min(EDGE + g.n()[2] - 1) { for j in q[1].saturating_sub(2).max(EDGE)..=(q[1] + 2).min(EDGE + g.n()[1] - 1) { for i in q[0].saturating_sub(2).max(EDGE)..=(q[0] + 2).min(EDGE + g.n()[0] - 1) { let at = g.at([i, j, k]); if cut.body[at] as usize == b + 1 { let x = f.place(at); let d = sub(x, turned(&turn, p.map(|v| v * MM))); let d = dot(d, d); if d < best.0 { best = (d, at); } } } } }
            makes[best.1] += *w as f32;
        }
        let mut w = Warm::new(warm::Setup { grid: g, cut: &cut, fluid: ask.stuff.takes(), bodies: &takes, joint: 5e-5, fresh: ask.fresh, makes, kept: ask.solids.iter().map(|s| s.kept).collect(), walls: [None; 6], quick: true }, &f);
        // water lets no rays through
        if ask.stuff.density < 100.0 && ask.solids.iter().any(|s| s.shines > 0.0) { w.rays(&ask.solids.iter().map(|s| s.shines).collect::<Vec<_>>()); }
        w
    });
    let lift = unit(turned(&turn, ask.down)).map(|v| -v * 9.81 * ask.stuff.grows);

    // marching: first so that everything that comes and goes dies away, then, if it whirls, with all of it
    let pass = match ask.place { Where::Around(_) => face * 4.0 / wind, Where::Through => { let v: f64 = g.inside().map(|q| { let at = g.at(q); if f.live[at] && cut.body[at] == 0 { g.volume(q) } else { 0.0 } }).sum(); v / rate.iter().zip(ask.mouths).filter(|m| m.1.does != Does::Out).map(|r| r.0).sum::<f64>().max(1e-12) } Where::Case => most / fast };
    let (calm_end, whole) = match ask.place { Where::Around(_) => (6.0, 22.0), Where::Through => (3.0, 7.0), Where::Case => (14.0, 22.0) };
    let mut eyes: [Eye; 5] = Default::default();
    let front = 0.5 * wind * wind;
    let mut mean: Option<(f64, [Vec<f32>; 3], Vec<f32>, Option<Vec<f32>>, [P; 2], Vec<(f64, f64, f64)>)> = None;
    f.calm = true;
    let mut whirls = false;
    let mut counts = false;
    let mut begun = 0.0;
    let mut dt = 0.05 * pass / (g.n()[0] as f64);
    let mouths_now = |f: &Flow, w: &Option<Warm>, rate: &[f64]| -> Vec<(f64, f64, f64)> {
        ask.mouths.iter().enumerate().map(|(i, m)| {
            let (mut q, mut p, mut a, mut t, mut tq) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for (c, at, s) in &sides_of[i] {
                let (inn, out) = outer(*c, *at, *s);
                let x = f.area(*c, *at);
                let go = f.speed(*c)[*at] as f64 * x * s;
                let at_p = |i: usize| if f.live[i] { f.p[i] as f64 } else { 0.0 };
                q += go;
                p += x * if matches!(m.does, Does::Fan(..)) { at_p(out) - at_p(inn) } else { at_p(inn) };
                a += x;
                if let Some(w) = w { let from = if go > 0.0 { inn } else { out }; let v = if f.live[from] { w.now[from] as f64 } else { 0.0 }; t += v * go.abs(); tq += go.abs(); }
            }
            let q = if matches!(m.does, Does::Out) { q } else { rate[i] * if matches!(m.does, Does::In(_)) { -1.0 } else { 1.0 } };
            (q, p / a.max(1e-30) * ask.stuff.density, if tq > 0.0 { t / tq } else { 0.0 })
        }).collect()
    };
    let least = 40;
    let limit = 6000;
    // as far ahead as stays cheap
    let mut haste = HASTE;
    let mut settled = 0;
    let mut n = 0;
    let half = 0.5 * pass;
    // this share of the lively part is only there to forget how it began
    let forget = 0.45;
    loop {
        if n % 10 == 0 {
            let h = f.hurry().max(fast / size);
            let want = if f.calm { if swirl && !mixed { 3.0 } else { 5.0 } } else { 1.2 } / h;
            // slowly larger, at once smaller
            let new = want.min(pass / 25.0);
            dt = if n < 30 { (dt * 3.0).min(new * 0.3) } else { new.min(dt * 1.5) };
        }
        let moved = f.step(dt, if rises { warm.as_ref().map(|w| (&w.now[..], lift)) } else { None });
        if !moved.is_finite() || n > 30 && dt < 1e-6 * pass || n > 2 * limit { return Err(No::Unsure); }
        if let Some(w) = &mut warm { let m = w.step(if f.calm { dt * haste } else { dt }, &f); if w.rounds > 20 { haste = (haste * 0.8).max(1.0); } else if w.rounds < 12 { haste = (haste * 1.1).min(HASTE); } if !m.is_finite() { return Err(No::Unsure); } }
        n += 1;
        let now = mouths_now(&f, &warm, &rate);
        // a fan moves less the more it has to push
        let mut other = false;
        for (i, m) in ask.mouths.iter().enumerate() { if let Does::Fan(q, Some(most)) = m.does { let to = q * (1.0 - now[i].1 / most).clamp(0.0, 1.2); let k = (4.0 * dt / pass).min(0.2); rate[i] += k * (to - rate[i]); other = true; } }
        if other { blow(&mut f, &rate); }
        let force = f.force();
        let t = f.time;
        let along = if wind > 0.0 { force[0][0] + force[1][0] } else { 0.0 };
        eyes[0].see(t, along);
        eyes[1].see(t, now.iter().map(|m| m.1.abs()).fold(0.0, f64::max));
        eyes[2].see(t, warm.as_ref().map_or(0.0, |w| w.now.par_iter().copied().reduce(|| 0.0, |a, b| if b.abs() > a.abs() { b } else { a }) as f64));
        eyes[3].see(t, warm.as_ref().map_or(0.0, |w| w.now.par_iter().map(|v| *v as f64).sum::<f64>()));
        eyes[4].see(t, if n % 5 == 0 { warm.as_ref().map_or(0.0, |w| w.leaves(&f) + w.shone()) } else { eyes[4].v.last().copied().unwrap_or(0.0) });
        // what counts as nothing for each number
        let small = [front * face * face * 0.05, ask.stuff.density * 0.05 * fast * fast, 0.5].map(|v: f64| v.max(1e-30));
        let sway: [f64; 3] = std::array::from_fn(|k| eyes[k].drift(half).map_or(1.0, |(d, s)| (d.max(if f.calm { 0.5 * s } else { 0.0 })) / eyes[k].v.last().map_or(1.0, |v| v.abs()).max(small[k])));
        let all = if hot { eyes[3].drift(half).map_or(1.0, |(d, _)| d / eyes[3].v.last().map_or(1.0, |v| v.abs()).max(1e-30)) } else { 0.0 };
        let worst = sway.iter().copied().fold(all, f64::max);
        // all heat that is made has to be on its way out as well
        let all_out = watts <= 0.0 || ask.solids.iter().any(|s| s.kept.is_some()) || (eyes[4].v.last().copied().unwrap_or(0.0) / watts - 1.0).abs() < 0.05;
        let life = (f.time - begun) / pass;
        let part = if whirls || swirl { (f.time / pass / whole).min(1.0) } else { (f.time / pass / whole).min(1.0).max((0.004 / worst.max(0.004)).sqrt()) };
        if !hear(part.min(0.99)) { return Err(No::Stopped); }
        if !counts {
            settled = if worst < if mixed { 0.008 } else { 0.004 } && n > least { settled + 1 } else { 0 };
            let done = settled > 5 && all_out && (!swirl || mixed);
            if !done && (life > calm_end * if swirl { 1.0 } else { 2.0 } || n > limit / 2) { (counts, whirls, begun) = (true, true, f.time); if !mixed { f.calm = false; f.whisk(1e-3 * fast); } }
            if !done { continue; }
        }
        // from here on it counts: after a while to forget the calm beginning
        let last = !counts;
        if !last && life < (whole - calm_end) * forget { continue; }
        if mean.is_none() { mean = Some((0.0, std::array::from_fn(|_| vec![0f32; g.all]), vec![0f32; g.all], warm.as_ref().map(|_| vec![0f32; g.all]), [[0.0; 3]; 2], vec![(0.0, 0.0, 0.0); ask.mouths.len()])); }
        if let Some((w, u, p, t, fo, m)) = &mut mean && (last || n % 3 == 0) {
            *w += dt;
            let k = (dt / *w) as f32;
            for c in 0..3 { let v = f.speed(c); let s = g.step[c]; let live = &f.live; let end = g.all - s; u[c][..end].par_iter_mut().enumerate().for_each(|(i, x)| if live[i] { *x += k * (0.5 * (v[i] + v[i + s]) - *x); }); }
            crate::many::mix(k, &f.p, 1.0 - k, p);
            if let (Some(t), Some(w)) = (t, &warm) { crate::many::mix(k, &w.now, 1.0 - k, t); }
            let k = k as f64;
            for c in 0..3 { for q in 0..2 { fo[q][c] += k * (force[q][c] - fo[q][c]); } }
            for (a, b) in m.iter_mut().zip(&now) { a.0 += k * (b.0 - a.0); a.1 += k * (b.1 - a.1); a.2 += k * (b.2 - a.2); }
        }
        if last || life > whole - calm_end || n > limit {
            let (_, speed, press, warmth, fo, m) = mean.unwrap_or_else(|| unreachable!());
            let d = ask.stuff.density;
            // a mean over whirls is as good as its two halves agree
            let sway = if last { sway } else { let (a, b) = (begun + (whole - calm_end) * forget * pass, f.time); std::array::from_fn(|k| { let (x, y) = (eyes[k].mean(a, 0.5 * (a + b)), eyes[k].mean(0.5 * (a + b), b + 1.0)); (x - y).abs() / (0.5 * (x + y)).abs().max(small[k]) }) };
            let leaves = eyes[4].mean(if last { f.time - half } else { begun + (whole - calm_end) * forget * pass }, f.time + 1.0);
            let fastest = (0..g.all).filter(|i| f.live[*i]).map(|i| (0..3).map(|c| speed[c][i] * speed[c][i]).sum::<f32>()).fold(0.0, f32::max).sqrt() as f64;
            let live = f.live.clone();
            let gives = warm.as_ref().map_or(vec![], |w| (0..ask.solids.len()).map(|b| w.gives(&f, b as u16)).collect());
            drop(f);
            return Ok(Answer { cells: g.cells(), finest: finest / MM, turn, speed, press: press.into_iter().map(|p| p * d as f32).collect(), warm: warmth, body: cut.body.clone(), live, force: fo.map(|v| back(&turn, v.map(|x| x * d))), mouths: m, gives, leaves, sway, whirls, re, size, fastest, steps: n, seconds: clock.elapsed().as_secs_f64(), grid });
        }
    }
}

impl Answer {
    /// The place in the grid of a place in mm.
    fn inside(&self, p: P) -> Option<P> { let q = turned(&self.turn, p.map(|v| v * MM)); (0..3).all(|c| q[c] >= self.grid.row[c].from() && q[c] <= self.grid.row[c].to()).then_some(q) }
    pub fn inside_of(&self, p: P) -> P { turned(&self.turn, p.map(|v| v * MM)) }
    /// The middle of a cell, in mm.
    pub fn at_cell(&self, q: [usize; 3]) -> P { back(&self.turn, std::array::from_fn(|c| self.grid.row[c].c[q[c]] / MM)) }
    /// The eight cells around a place and their shares.
    fn around(&self, q: P) -> [(usize, f64); 8] {
        let g = &self.grid;
        let mut lo = [0; 3];
        let mut k = [0.0; 3];
        for c in 0..3 { let r = &g.row[c]; let i = r.find(q[c]); let i = if q[c] < r.c[i] { i - 1 } else { i }; let i = i.clamp(EDGE, (EDGE + r.n()).saturating_sub(2).max(EDGE)); lo[c] = i; k[c] = ((q[c] - r.c[i]) / (r.c[i + 1] - r.c[i])).clamp(0.0, 1.0); if r.n() == 1 { k[c] = 0.0; } }
        std::array::from_fn(|n| { let b = [n & 1, n >> 1 & 1, n >> 2 & 1]; (g.at([lo[0] + b[0], lo[1] + b[1], lo[2] + b[2]]), (0..3).map(|c| if b[c] == 1 { k[c] } else { 1.0 - k[c] }).product()) })
    }
    /// m/s at a place in mm, nothing outside or inside of a body.
    pub fn speed_at(&self, p: P) -> Option<P> {
        let q = self.inside(p)?;
        let c = self.grid.at(self.grid.find(q));
        if !self.live[c] || self.body[c] > 0 { return None; }
        let l = self.around(q);
        Some(back(&self.turn, std::array::from_fn(|a| l.iter().map(|(i, w)| w * self.speed[a][*i] as f64).sum())))
    }
    /// Pa in the fluid at a place, or right beside it when it lies on a skin that looks to `out`.
    pub fn press_at(&self, p: P, out: P) -> Option<f64> {
        let step = self.finest;
        for k in [0.6, 1.2, 2.0, 0.0] {
            let Some(q) = self.inside(std::array::from_fn(|c| p[c] + out[c] * k * step)) else { continue };
            let (mut s, mut w) = (0.0, 0.0);
            for (i, x) in self.around(q) { if self.live[i] && self.body[i] == 0 { s += x * self.press[i] as f64; w += x; } }
            if w > 0.2 { return Some(s / w); }
        }
        None
    }
    /// °C above what comes in, in body `b` if there is one, else in the fluid.
    pub fn warm_at(&self, p: P, b: Option<usize>) -> Option<f64> {
        let t = self.warm.as_ref()?;
        let q = self.inside(p)?;
        let (mut s, mut w) = (0.0, 0.0);
        for (i, x) in self.around(q) { let mine = match b { Some(b) => self.body[i] as usize == b + 1, None => self.body[i] == 0 && self.live[i] }; if mine { s += x * t[i] as f64; w += x; } }
        if w > 1e-6 { return Some(s / w); }
        // thinner than a cell: the nearest one that belongs to it
        let c = self.grid.find(q);
        let mut best = (f64::MAX, None);
        for k in 0..5 { for j in 0..5 { for i in 0..5 { let o = [c[0] + i, c[1] + j, c[2] + k].map(|v| v.saturating_sub(2)); if (0..3).any(|a| o[a] < EDGE || o[a] >= EDGE + self.grid.n()[a]) { continue; } let at = self.grid.at(o); let mine = match b { Some(b) => self.body[at] as usize == b + 1, None => self.body[at] == 0 && self.live[at] }; if mine { let d: f64 = (0..3).map(|a| (self.grid.row[a].c[o[a]] - q[a]).powi(2)).sum(); if d < best.0 { best = (d, Some(t[at] as f64)); } } } } }
        best.1.or_else(|| Some(t[self.grid.at(c)] as f64))
    }
    /// The way of a grain that swims along from a place, in mm, with how fast it is there in m/s. Both ways if `both`.
    pub fn path(&self, p: P, both: bool, most: usize) -> Vec<(P, f64)> {
        let go = |sign: f64| {
            let mut l = vec![];
            let mut p = p;
            for _ in 0..most {
                let Some(v) = self.speed_at(p) else { break };
                let s = dot(v, v).sqrt();
                if s < self.fastest * 1e-3 { break; }
                l.push((p, s));
                // most of the cell it is in: half a step, look again, then the whole
                let step = 0.7 * self.inside(p).map_or(self.finest, |q| { let i = self.grid.find(q); (0..3).map(|c| self.grid.row[c].wide(i[c])).fold(f64::MAX, f64::min) / MM });
                let m: P = std::array::from_fn(|c| p[c] + 0.5 * sign * step * v[c] / s);
                let Some(w) = self.speed_at(m) else { break };
                let r = dot(w, w).sqrt().max(1e-12);
                p = std::array::from_fn(|c| p[c] + sign * step * w[c] / r);
            }
            l
        };
        let mut a = if both { go(-1.0) } else { vec![] };
        a.reverse();
        a.pop();
        a.extend(go(1.0));
        a
    }
}
