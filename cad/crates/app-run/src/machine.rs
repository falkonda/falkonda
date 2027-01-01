//! What is heavy and moves: how much each joint has to bring to speed, what pulls at it, and how loose things swing.
//!
//! The numbers of the joints are all there is, so joints hold exactly and nothing has to be pulled together. Inside of here angles are
//! in radians, ways in metres, masses in kg, so a load is in Nm or in N.

use crate::touch::Touch;
use crate::weight::Weight;
use app_joint::{Assembly, CompId, Refusal, Ride, Swing, Unit, Val, Vec3};

/// The pull of the earth, in m/s².
pub const EARTH: f64 = 9.80665;
/// So many loose joints are followed. With more of them they stay as they are, or it would not run at its real pace.
pub const LOOSE: usize = 24;
/// The step for looking how speeds change: so many seconds, and no further than so many radians or metres.
const GLANCE: f64 = 1e-5;
const NEAR: f64 = 2e-6;

pub struct Machine {
    pub(crate) ride: Ride,
    /// What is heavy of each body, as seen from the body.
    pub(crate) heavy: Vec<Weight>,
    /// Which way things fall and how fast, in m/s².
    pub pull: Vec3,
    /// What part of its speed a loose joint loses in a second.
    pub rubs: f64,
    /// Where each number stands and how fast it goes.
    pub at: Vec<f64>,
    pub speed: Vec<f64>,
    pub(crate) ends: Vec<(f64, f64)>,
    /// What each number is worth in what people see: degrees for a radian, mm for a metre.
    unit: Vec<f64>,
    /// How many of them something else moves. They come first.
    pub(crate) led: usize,
    /// Where joints further away stopped a number, and which way it went.
    walls: Vec<Option<(f64, f64)>>,
    /// Loose numbers that stay as they are.
    pub(crate) stays: bool,
    /// What somebody pulls at: a body, where in it in mm, and how hard in N.
    pub hand: Option<(usize, Vec3, Vec3)>,
    /// Parts that push each other.
    pub(crate) touch: Option<Touch>,
}

/// All about one moment: the masses, what moves them, how each number moves the bodies, and how the speeds of the bodies change while all
/// numbers go on evenly.
pub(crate) struct Whole { pub mass: Vec<f64>, pub load: Vec<f64>, pub each: Vec<Vec<Swing>>, pub bend: Vec<Swing> }
/// What a machine does to the numbers that something else moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Felt {
    /// What has to be brought to speed, for each pair, row by row: kg·m², or kg where both are ways. Loose things are in it already.
    pub mass: Vec<f64>,
    /// What moves each one onwards, in Nm or N, all but masses that are brought to speed.
    pub load: Vec<f64>,
    /// It stands at its lower or its upper end.
    pub ends: Vec<[bool; 2]>,
}

impl Machine {
    /// `led` are the numbers that something else moves. `weights` tells of each component what is heavy in it, as seen from there.
    pub fn new(a: &Assembly, led: &[Val], weights: &[(CompId, Weight)], down: Vec3) -> Result<Self, Refusal> {
        let ride = a.ride(led)?;
        let n = ride.vals().len();
        let mut heavy: Vec<Weight> = vec![];
        for (c, w) in weights {
            let (Some(b), Some(p)) = (ride.body(a, *c), ride.inside(a, *c)) else { continue };
            if heavy.len() <= b { heavy.resize(b + 1, Weight::default()); }
            heavy[b] = heavy[b].plus(&w.moved(&p));
        }
        let unit: Vec<f64> = (0..n).map(|i| match ride.unit(i) { Unit::Degrees => 180.0 / std::f64::consts::PI, Unit::Mm => 1e3 }).collect();
        let now = ride.now();
        let mut m = Self {
            heavy, pull: down.normalized().map_or(Vec3::ZERO, |d| d * EARTH), rubs: 0.1, at: now.iter().zip(&unit).map(|(q, u)| q / u).collect(), speed: vec![0.0; n],
            ends: ride.ends().iter().zip(&unit).map(|((a, b), u)| (a / u, b / u)).collect(), unit, led: led.len(), walls: vec![None; n], stays: n - led.len() > LOOSE, hand: None, touch: None, ride,
        };
        // what weighs nothing cannot swing: it stays
        if !m.stays && n > m.led { let (mass, _) = m.all(); let most = (0..n).map(|i| mass[i * n + i]).fold(0.0, f64::max); if (m.led..n).any(|i| !(mass[i * n + i] > 1e-12 * most.max(1e-12))) { m.stays = true; } }
        Ok(m)
    }
    pub fn ride(&mut self) -> &mut Ride { &mut self.ride }
    /// Loose joints that are not followed, although they could swing.
    pub fn stiff(&self) -> usize { if self.stays { self.at.len() - self.led } else { 0 } }
    /// The numbers in degrees and mm.
    pub fn shown(&self) -> Vec<f64> { self.at.iter().zip(&self.unit).map(|(q, u)| q * u).collect() }

    pub(crate) fn swings(&mut self, rates: &[f64]) -> Vec<Swing> { let r: Vec<f64> = rates.iter().zip(&self.unit).map(|(r, u)| r * u).collect(); self.ride.swings(&r) }

    /// The masses of all numbers, and what moves them, with everything where it is and as fast as it goes.
    fn all(&mut self) -> (Vec<f64>, Vec<f64>) { let w = self.whole(); (w.mass, w.load) }
    /// The same, and how each number moves the bodies. Things that others hang on and that hang on nothing come behind the numbers.
    pub(crate) fn whole(&mut self) -> Whole {
        let n = self.wide();
        let now = self.shown();
        // the middle of each body, how fast it goes there and how fast it turns, in m and radians
        let world: Vec<Weight> = self.heavy.iter().enumerate().map(|(b, w)| if w.grams > 0.0 { w.moved(&self.ride.stands(b)) } else { *w }).collect();
        let goes = |s: &[Swing], b: usize, at: Vec3| s.get(b).map_or((Vec3::ZERO, Vec3::ZERO), |s| (s.at(at) * 1e-3, s.turn));
        let each: Vec<Vec<Swing>> = (0..n).map(|i| { let mut r = vec![0.0; n]; r[i] = 1.0; self.flows(&r) }).collect();
        // how the speeds change by themselves while everything goes on evenly
        let (speed, mut later) = (self.rates(), None);
        if speed.iter().any(|v| *v != 0.0) {
            let h = GLANCE.min(NEAR / speed.iter().fold(0.0f64, |m, v| m.max(v.abs())));
            for h in [h, -h] {
                let to: Vec<f64> = now.iter().zip(speed.iter().zip(&self.unit)).map(|(q, (v, u))| q + v * u * h).collect();
                if self.later(&to, h) { later = Some((h, self.flows(&speed), (0..world.len()).map(|b| self.ride.stands(b).point(self.heavy[b].middle)).collect::<Vec<_>>())); break; }
            }
            self.later(&now, 0.0);
        }
        let go = self.flows(&speed);
        let (mut mass, mut load) = (vec![0.0; n * n], vec![0.0; n]);
        for (b, w) in world.iter().enumerate().filter(|(_, w)| w.grams > 0.0) {
            let kg = w.grams * 1e-3;
            let own: Vec<(Vec3, Vec3)> = each.iter().map(|s| goes(s, b, w.middle)).collect();
            if own.iter().all(|(v, t)| v.norm() == 0.0 && t.norm() == 0.0) { continue; }
            let (_, turn) = goes(&go, b, w.middle);
            let (mut force, mut twist) = (self.pull * kg, Vec3::ZERO);
            if let Some((h, s, at)) = &later {
                let ((v0, _), (v1, t1)) = (goes(&go, b, w.middle), goes(s, b, at[b]));
                force = force - (v1 - v0) / *h * kg;
                twist = -(w.turned((t1 - turn) / *h) + turn.cross(w.turned(turn))) * 1e-9;
            }
            for i in 0..n {
                let (v, t) = own[i];
                load[i] += v.dot(force) + t.dot(twist);
                let spin = w.turned(t) * 1e-9;
                for j in 0..=i { let m = kg * v.dot(own[j].0) + spin.dot(own[j].1); mass[i * n + j] += m; if i != j { mass[j * n + i] += m; } }
            }
        }
        if let Some((b, p, f)) = self.hand { let p = self.ride.stands(b).point(p); for (l, s) in load.iter_mut().zip(&each) { if let Some(s) = s.get(b) { *l += s.at(p).dot(f) * 1e-3; } } }
        for (i, l) in load.iter_mut().enumerate().take(self.at.len()).skip(self.led) { *l -= self.rubs * mass[i * n + i] * speed[i]; }
        let bend = later.map_or(vec![], |(h, s, _)| s.iter().zip(&go).map(|(s, g)| Swing { turn: (s.turn - g.turn) / h, slide: (s.slide - g.slide) / h }).collect());
        Whole { mass, load, each, bend }
    }

    /// Which way each number cannot go on.
    fn shut(&self, i: usize) -> [bool; 2] {
        let (lo, hi) = self.ends[i];
        let near = 1e-9 * (1.0 + self.at[i].abs());
        let w = self.walls[i];
        [self.at[i] <= lo + near || w.is_some_and(|w| w.1 < 0.0), self.at[i] >= hi - near || w.is_some_and(|w| w.1 > 0.0)]
    }

    /// Which of the numbers that something else moves stand at an end.
    pub(crate) fn ends(&self) -> Vec<[bool; 2]> { (0..self.led).map(|i| self.shut(i)).collect() }
    /// What the numbers feel that something else moves.
    pub fn feel(&mut self) -> Felt {
        let (n, k) = (self.at.len(), self.led);
        let (mass, load) = self.all();
        let ends = (0..k).map(|i| self.shut(i)).collect();
        let loose: Vec<usize> = if self.stays { vec![] } else { (k..n).filter(|&i| { let [a, b] = self.shut(i); !a && !b }).collect() };
        // loose things pull at their holder as hard as it takes to bring them along
        let mut out = Felt { mass: (0..k * k).map(|i| mass[i / k * n + i % k]).collect(), load: load[..k].to_vec(), ends };
        if loose.is_empty() || k == 0 { return out; }
        let of = |i: usize| -> Vec<f64> { loose.iter().map(|&l| mass[i * n + l]).collect() };
        let Some(solve) = Halves::new(loose.iter().flat_map(|&i| loose.iter().map(move |&j| (i, j))).map(|(i, j)| mass[i * n + j]).collect(), loose.len()) else { return out };
        let mut free: Vec<f64> = loose.iter().map(|&i| load[i]).collect();
        solve.solve(&mut free);
        for i in 0..k {
            let row = of(i);
            out.load[i] -= dot(&row, &free);
            for j in 0..k { let mut c = of(j); solve.solve(&mut c); out.mass[i * k + j] -= dot(&row, &c); }
        }
        out
    }

    /// Goes on for a moment. `to` says where the numbers are then that something else moves, and how fast they go.
    pub fn go(&mut self, dt: f64, to: &[(f64, f64)]) {
        let (n, k) = (self.at.len(), self.led);
        let mut next = self.at.clone();
        if self.touch.is_some() {
            if dt > 0.0 { next = self.push_on(dt, to); }
        } else if n > k && !self.stays && dt > 0.0 {
            let (mass, load) = self.all();
            let gain: Vec<f64> = (0..k).map(|i| (to[i].1 - self.speed[i]) / dt).collect();
            let mut held: Vec<bool> = (0..n).map(|i| i < k).collect();
            // what stands at an end and is pushed on stays there. The others go as if it were fixed
            let mut a = vec![0.0; n];
            for _ in k..=n {
                let free: Vec<usize> = (k..n).filter(|i| !held[*i]).collect();
                let mut x: Vec<f64> = free.iter().map(|&i| load[i] - (0..k).map(|j| mass[i * n + j] * gain[j]).sum::<f64>()).collect();
                let Some(solve) = Halves::new(free.iter().flat_map(|&i| free.iter().map(move |&j| (i, j))).map(|(i, j)| mass[i * n + j]).collect(), free.len()) else { break };
                solve.solve(&mut x);
                a = vec![0.0; n];
                for (i, x) in free.iter().zip(x) { a[*i] = x; }
                let stop = free.iter().copied().find(|&i| { let [lo, hi] = self.shut(i); let v = self.speed[i] + a[i] * dt; lo && v < 0.0 || hi && v > 0.0 });
                let Some(i) = stop else { break };
                held[i] = true;
                // the stop takes its speed, and what hangs on it feels that
                let v = self.speed[i];
                if v != 0.0 && let Some(whole) = Halves::new((k..n).flat_map(|i| (k..n).map(move |j| (i, j))).map(|(i, j)| mass[i * n + j]).collect(), n - k) {
                    let mut e = vec![0.0; n - k];
                    e[i - k] = 1.0;
                    whole.solve(&mut e);
                    let push = v / e[i - k];
                    for (s, e) in self.speed[k..].iter_mut().zip(e) { *s -= push * e; }
                    self.speed[i] = 0.0;
                }
            }
            for i in k..n {
                self.speed[i] = if held[i] { 0.0 } else { self.speed[i] + a[i] * dt };
                next[i] = (self.at[i] + self.speed[i] * dt).clamp(self.ends[i].0, self.ends[i].1);
            }
        }
        for (i, (q, v)) in to.iter().enumerate() {
            next[i] = q.clamp(self.ends[i].0, self.ends[i].1);
            self.speed[i] = *v;
            // it came back from where others stopped it
            if let Some((w, way)) = self.walls[i] { if (q - w) * way < 0.0 { self.walls[i] = None; } else { next[i] = w; } }
        }
        for (i, w) in self.walls.iter_mut().enumerate().skip(k) { if let Some((_, way)) = *w && self.speed[i] * way < 0.0 { *w = None; } }
        let shown: Vec<f64> = next.iter().zip(&self.unit).map(|(q, u)| q * u).collect();
        if self.ride.take(&shown) { self.at = next; return; }
        // some joint further away lets it go no further
        let got: Vec<f64> = self.ride.now().iter().zip(&self.unit).map(|(q, u)| q / u).collect();
        for i in 0..n {
            let miss = next[i] - got[i];
            if miss.abs() > 1e-9 * (1.0 + next[i].abs()) { self.walls[i] = Some((got[i], miss.signum())); if i >= k { self.speed[i] = 0.0; } }
        }
        self.at = got;
    }

    /// What moves and how high it is, in joules: whoever adds nothing finds the same again later.
    pub fn energy(&mut self) -> f64 {
        let speed = self.rates();
        let go = self.flows(&speed);
        self.lone_energy() + self.heavy.iter().enumerate().filter(|(b, w)| w.grams > 0.0 && !self.alone(*b)).map(|(b, w)| {
            let w = w.moved(&self.ride.stands(b));
            let (v, t) = go.get(b).map_or((Vec3::ZERO, Vec3::ZERO), |s| (s.at(w.middle) * 1e-3, s.turn));
            0.5 * w.grams * 1e-3 * v.dot(v) + 0.5e-9 * t.dot(w.turned(t)) - w.grams * 1e-6 * self.pull.dot(w.middle)
        }).sum::<f64>()
    }
}

/// Four at a time, which the processor does at once.
pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    let ((a, x), (b, y)) = (a.as_chunks::<4>(), b.as_chunks::<4>());
    let mut s = [0.0; 4];
    for (a, b) in a.iter().zip(b) { for i in 0..4 { s[i] += a[i] * b[i]; } }
    s[0] + s[1] + s[2] + s[3] + x.iter().zip(y).map(|(a, b)| a * b).sum::<f64>()
}

/// A table of masses split into halves, to divide by it.
#[derive(Clone)]
pub(crate) struct Halves { l: Vec<f64>, n: usize }
impl Halves {
    pub fn new(mut a: Vec<f64>, n: usize) -> Option<Self> {
        for i in 0..n {
            let (above, row) = a.split_at_mut(i * n);
            let most = row[i];
            for j in 0..i { let r = &above[j * n..j * n + j + 1]; row[j] = (row[j] - dot(&row[..j], &r[..j])) / r[j]; }
            let s = most - dot(&row[..i], &row[..i]);
            if !(s > 1e-13 * most && s.is_finite()) { return None; }
            row[i] = s.sqrt();
        }
        // the other half is the same mirrored, so that both ways go along rows
        for i in 0..n { for j in 0..i { a[j * n + i] = a[i * n + j]; } }
        Some(Self { l: a, n })
    }
    /// Ones and nothing else.
    pub fn one(n: usize) -> Self { Self { l: (0..n * n).map(|i| if i % (n + 1) == 0 { 1.0 } else { 0.0 }).collect(), n } }
    pub fn solve(&self, x: &mut [f64]) {
        let (l, n) = (&self.l, self.n);
        for i in 0..n { x[i] = (x[i] - dot(&l[i * n..i * n + i], &x[..i])) / l[i * n + i]; }
        for i in (0..n).rev() { x[i] = (x[i] - dot(&l[i * n + i + 1..(i + 1) * n], &x[i + 1..n])) / l[i * n + i]; }
    }
}

impl Machine {
    /// A point of a component as a point of its body.
    pub(crate) fn point(&self, a: &Assembly, c: CompId, p: Vec3) -> Option<(usize, Vec3)> { Some((self.ride.body(a, c)?, self.ride.inside(a, c)?.point(p))) }
    /// Where a point of a body is, how fast it goes, in mm, and how many kg somebody has in the hand who takes hold there.
    pub(crate) fn moves(&mut self, body: usize, p: Vec3) -> (Vec3, Vec3, f64) {
        let p = self.ride.stands(body).point(p);
        if let Some(s) = self.lone(body) {
            // it gives way by going there, and by turning
            let w = self.heavy[body].moved(&self.ride.stands(body));
            let least = w.about[..3].iter().copied().fold(f64::INFINITY, f64::min).max(1e-6 * w.grams);
            return (p, s.at(p), w.grams * 1e-3 / (1.0 + w.grams * (p - w.middle).dot(p - w.middle) / least));
        }
        let speed = self.rates();
        let v = self.flows(&speed).get(body).map_or(Vec3::ZERO, |s| s.at(p));
        // as much as the lightest way in which it can give way
        let n = self.wide();
        let (mass, _) = self.all();
        let light = (0..n).filter_map(|i| {
            let mut r = vec![0.0; n];
            r[i] = 1.0;
            let v = self.flows(&r).get(body).map_or(0.0, |s| s.at(p).norm()) * 1e-3;
            (v > 1e-6).then(|| mass[i * n + i] / (v * v))
        }).fold(f64::INFINITY, f64::min);
        (p, v, if light.is_finite() { light } else { 0.0 })
    }
}
