//! Speed and pressure through time, for a fluid that keeps its volume.
//!
//! Speeds stand on the sides of the cells, pressure in their middles. Each step carries the speed along and lets it rub (second order in
//! time and place, both taken at the end of the step), then the pressure takes out what would pile up. A wall may stand anywhere between
//! two places: friction counts the true way to it, and only the open share of a side lets fluid through.
use crate::P;
use crate::cut::{Cut, first};
use crate::grid::{EDGE, Grid};
use crate::many::{Many, dot};
use crate::seven::Seven;
use rayon::prelude::*;

/// What is at one side of the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side { /** A wall, and how it moves along itself. */ Wall(P), /** Nothing goes through and nothing rubs: a mirror. */ Slip, /** Comes in like this. */ In(P), /** Free to go in and out against the pressure 0. */ Open }

/// What a cell is for.
pub const FLOWS: u8 = 0;
/// The pressure is 0 here: the free air behind an opening.
pub const POOL: u8 = 1;
/// Closed off.
pub const SHUT: u8 = 2;

const DEAD: u8 = 0;
const FREE: u8 = 1;
const GIVEN: u8 = 2;
const MUTE: u8 = 3;

/// A plane of sides through which the fluid goes as fast as somebody says: an inlet, a fan.
#[derive(Clone, Debug)]
pub struct Gate { pub axis: usize, /** The cells whose side towards the cell before is meant. */ pub at: Vec<usize>, /** m³/s along the axis. */ pub flow: f64 }

pub struct Setup<'a> {
    pub grid: &'a Grid, pub cut: &'a Cut, pub sides: [Side; 6],
    /// What each cell is for, or nothing if all of them just flow.
    pub kind: Vec<u8>,
    pub gates: Vec<Gate>,
    /// m²/s, how much it rubs.
    pub nu: f64,
    /// Fast enough to whirl: rubbing at a wall goes by the rule of walls, and whirls smaller than the cells die in the way speeds are carried along.
    pub swirl: bool,
}

/// One direction of the speed.
struct Part { now: Vec<f32>, was: Vec<f32>, ahead: Vec<f32>, state: Vec<u8>, /** Between a place and the one before it: area over distance. 0: a wall or nothing between them. */ link: [Vec<f32>; 3], /** The same for the walls around a place. */ wall: Vec<f32>, /** The same with the true area and distance of a slanting wall, not of its steps. */ skin: Vec<f32>, /** How far the nearest wall is. */ far: Vec<f32>, /** How far apart places are, for each direction. */ apart: [Vec<f64>; 3], /** How wide the space of a place is. */ wide: [Vec<f64>; 3], /** What a side gets from the two places before it and the one after, and from the one before it and the two after. */ mix: [Vec<[[f32; 3]; 3]>; 3] }

impl Part {
    /// How strongly the walls around a place hold it, m³/s.
    #[inline]
    fn rub(&self, at: usize, swirl: bool, speed: impl Fn() -> f32, nu: f32) -> f32 {
        if swirl { let r = rough(speed(), self.far[at], nu); if r > nu { return r * self.skin[at]; } }
        nu * self.wall[at]
    }
}

pub struct Flow<'a> {
    pub grid: &'a Grid, cut: &'a Cut, sides: [Side; 6], pub kind: Vec<u8>, pub gates: Vec<Gate>, nu: f64, pub swirl: bool,
    part: [Part; 3],
    /// Pressure over density, m²/s².
    pub p: Vec<f32>,
    /// How far each cell is from the walls, m, and what whirls add to the rubbing there, m²/s. Empty: nothing is added.
    walls: Vec<f32>, pub extra: Vec<f32>,
    /// m³/s through each side at the coming step, for heat as well.
    pub through: [Vec<f32>; 3],
    many: Many, seven: Seven, rhs: Vec<f32>, phi: Vec<f32>,
    /// Which cells have a pressure of their own.
    pub live: Vec<bool>,
    size: f64, last: f64, pub time: f64, /** Damps everything that comes and goes: for flows that settle. */ pub calm: bool, pub steps: usize,
    /// Rounds of the last step: the three speeds and the pressure.
    pub rounds: [usize; 4],
}

pub(crate) fn planes<'b>(l: Vec<&'b mut Vec<f32>>, size: usize) -> Vec<Vec<&'b mut [f32]>> {
    let mut out: Vec<Vec<&'b mut [f32]>> = (0..l[0].len() / size).map(|_| Vec::with_capacity(l.len())).collect();
    for v in l { for (o, c) in out.iter_mut().zip(v.chunks_mut(size)) { o.push(c); } }
    out
}

impl<'a> Flow<'a> {
    pub fn new(s: Setup<'a>) -> Self {
        let g = s.grid;
        let n = g.n();
        let kind = if s.kind.is_empty() { vec![FLOWS; g.all] } else { s.kind };
        let zero = || vec![0f32; g.all];
        let edge = |a: usize, i: usize| i < EDGE || i >= EDGE + n[a];
        let out = |i: [usize; 3]| (0..3).any(|a| edge(a, i[a]));
        let side_of = |i: [usize; 3]| (0..3).find_map(|a| if i[a] < EDGE { Some(s.sides[2 * a]) } else if i[a] >= EDGE + n[a] { Some(s.sides[2 * a + 1]) } else { None });
        let part = [0, 1, 2].map(|c: usize| {
            let mut state = vec![DEAD; g.all];
            let mut now = zero();
            // where the speeds stand; outside the box on the wall itself, so that what is there is what counts there
            let place = [0, 1, 2].map(|a: usize| if a == c { g.row[a].f.clone() } else {
                let mut p = g.row[a].c.clone();
                for (side, (i, w)) in [(EDGE - 1, g.row[a].from()), (EDGE + n[a], g.row[a].to())].into_iter().enumerate() { if matches!(s.sides[2 * a + side], Side::Wall(_) | Side::In(_)) { p[i] = w; } }
                p
            });
            for k in 0..n[2] + 2 * EDGE { for j in 0..n[1] + 2 * EDGE { for i in 0..n[0] + 2 * EDGE {
                let q = [i, j, k];
                let at = g.at(q);
                let others = (0..3).filter(|a| *a != c).any(|a| edge(a, q[a]));
                if others || q[c] < EDGE || q[c] > EDGE + n[c] {
                    // outside: what the wall or the wind does there, or nothing at all
                    let mut o = q;
                    if !others { o[c] = if q[c] < EDGE { 0 } else { EDGE + n[c] }; }
                    if let (Some(Side::Wall(v) | Side::In(v)), true) = (side_of(o), (0..3).filter(|a| edge(*a, q[*a])).count() == 1 || !others) { state[at] = GIVEN; now[at] = v[c] as f32; } else { state[at] = MUTE; }
                    continue;
                }
                // in the plane of a side of the box
                let end = if q[c] == EDGE { Some(s.sides[2 * c]) } else if q[c] == EDGE + n[c] { Some(s.sides[2 * c + 1]) } else { None };
                let (a, b) = (at - g.step[c], at);
                let (ka, kb) = if q[c] == EDGE { (kind[b], kind[b]) } else if q[c] == EDGE + n[c] { (kind[a], kind[a]) } else { (kind[a], kind[b]) };
                let blocked = s.cut.open[c][at] < 0.05;
                if blocked || ka == SHUT || kb == SHUT { continue; }
                if ka == POOL && kb == POOL { state[at] = MUTE; continue; }
                match end { Some(Side::Wall(v) | Side::In(v)) => { state[at] = GIVEN; now[at] = if let Some(Side::In(_)) = end { v[c] as f32 } else { 0.0 }; } Some(Side::Slip) => state[at] = GIVEN, _ => state[at] = FREE }
            } } }
            for q in s.gates.iter().filter(|q| q.axis == c) { for i in &q.at { if s.cut.open[c][*i] >= 0.05 { state[*i] = GIVEN; } } }
            let last = |a: usize| if a == c { EDGE + n[a] } else { EDGE + n[a] - 1 };
            let apart = [0, 1, 2].map(|a: usize| (0..place[a].len()).map(|i| if i == 0 { 1.0 } else { place[a][i] - place[a][i - 1] }).collect::<Vec<f64>>());
            let wide = [0, 1, 2].map(|a: usize| (0..g.row[a].c.len()).map(|i| if a != c { g.row[a].wide(i) } else if i == 0 { 1.0 } else {
                let (lo, hi) = (i == EDGE && s.sides[2 * a] == Side::Open, i == EDGE + n[a] && s.sides[2 * a + 1] == Side::Open);
                if lo { 0.5 * g.row[a].wide(i) } else if hi { 0.5 * g.row[a].wide(i - 1) } else { g.row[a].c[i] - g.row[a].c[i - 1] }
            }).collect::<Vec<f64>>());
            let mix = [0, 1, 2].map(|a: usize| (0..place[a].len()).map(|i| {
                let p = &place[a];
                if i < 2 || i + 1 >= p.len() { return [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.5, 0.0]]; }
                let x = if a == c { g.row[a].c[i - 1] } else { g.row[a].f[i] };
                let w = |q: [f64; 3]| -> [f32; 3] { std::array::from_fn(|k| { let (m, n) = ((k + 1) % 3, (k + 2) % 3); let d = (q[k] - q[m]) * (q[k] - q[n]); if d == 0.0 { 0.0 } else { ((x - q[m]) * (x - q[n]) / d) as f32 } }) };
                let b = ((x - p[i - 1]) / (p[i] - p[i - 1])) as f32;
                [w([p[i - 2], p[i - 1], p[i]]), w([p[i - 1], p[i], p[i + 1]]), [1.0 - b, b, 0.0]]
            }).collect::<Vec<_>>());
            let (mut link, mut wall, mut skin, mut far) = ([zero(), zero(), zero()], zero(), zero(), vec![f32::MAX; g.all]);
            let top = [0, 1, 2].map(last);
            for k in EDGE..=top[2] { for j in EDGE..=top[1] { for i in EDGE..=top[0] {
                let q = [i, j, k];
                let at = g.at(q);
                // what of a wall is seen along each direction, and how near
                let (mut seen, mut near) = ([0f64; 3], [f64::MAX; 3]);
                for a in 0..3 {
                    let area: f64 = (0..3).filter(|b| *b != a).map(|b| wide[b][q[b]]).product();
                    // towards the place before, and at the far end also towards the one behind
                    for up in [false, true] {
                        let mut o = q;
                        if up { o[a] += 1; } else { o[a] -= 1; }
                        let other = g.at(o);
                        let hi = if up { o[a] } else { q[a] };
                        let d = apart[a][hi];
                        let l = s.cut.through(c, a, q);
                        let (x, y) = (place[a][q[a]], place[a][o[a]]);
                        if state[at] != FREE { continue; }
                        let hit = first(l, x, y);
                        if let Some(h) = hit { // whirls mix a cell through: what stands very close to a wall then goes about as fast as the middle of its cell
                            let h = h.max(if s.swirl { 0.5 } else { 1e-3 } * d); wall[at] += (area / h) as f32; seen[a] += area; near[a] = near[a].min(h); }
                        else if state[other] == DEAD { wall[at] += (area / d) as f32; seen[a] += area; near[a] = near[a].min(d); }
                        else if state[other] != MUTE {
                            link[a][if up { other } else { at }] = (area / d) as f32;
                            // a wall of the box or a moving one: near enough for the rule of walls
                            if out(o) && a != c { far[at] = far[at].min(d as f32); }
                        }
                    }
                }
                let k = near.iter().map(|h| 1.0 / h / h).sum::<f64>().sqrt();
                if seen.iter().any(|s| *s > 0.0) { far[at] = far[at].min((1.0 / k) as f32); skin[at] = (seen.iter().map(|s| s * s).sum::<f64>().sqrt() * k) as f32; }
            } } }
            Part { was: now.clone(), ahead: now.clone(), now, state, link, wall, skin, far, apart, wide, mix }
        });
        // what ties the pressures of two cells together
        let mut link = [zero(), zero(), zero()];
        let mut hold = zero();
        let mut live = vec![false; g.all];
        let real = |q: [usize; 3]| !out(q) && kind[g.at(q)] == FLOWS;
        for c in 0..3 { let p = &part[c]; for q in every(g) {
            let at = g.at(q);
            if p.state[at] != FREE { continue; }
            let area: f64 = (0..3).filter(|b| *b != c).map(|b| p.wide[b][q[b]]).product();
            let l = (s.cut.open[c][at] as f64 * area / p.wide[c][q[c]]) as f32;
            let mut o = q;
            o[c] -= 1;
            match (real(o), real(q)) { (true, true) => { link[c][at] = l; live[at] = true; live[at - g.step[c]] = true; } (true, false) => { hold[at - g.step[c]] += l; live[at - g.step[c]] = true; } (false, true) => { hold[at] += l; live[at] = true; } _ => {} }
        } }
        let mut f = Self { grid: g, cut: s.cut, sides: s.sides, kind, gates: s.gates, nu: s.nu, swirl: s.swirl, part, p: zero(), walls: vec![], extra: vec![], through: [zero(), zero(), zero()], many: Many::new(g, link, hold), seven: Seven::new(n, g.step, g.all), rhs: zero(), phi: zero(), live, size: 0.0, last: 0.0, calm: false, time: 0.0, steps: 0, rounds: [0; 4] };
        f.blow();
        f
    }
    /// Counts what whirls do in a room or a pipe by how fast it is and how far the walls are (LVEL: Agonafer, Gan-Li and Spalding 1996,
    /// with Spalding's law of the wall). How far they are comes from one equation like that of a warm room with cold walls.
    pub fn mixed(&mut self) {
        let g = self.grid;
        let n = g.n();
        let zero = || vec![0f32; g.all];
        let (mut link, mut hold, mut b) = ([zero(), zero(), zero()], zero(), zero());
        for q in g.inside() {
            let at = g.at(q);
            if !self.live[at] { continue; }
            b[at] = g.volume(q) as f32;
            for a in 0..3 {
                let area: f64 = (0..3).filter(|b| *b != a).map(|b| g.row[b].wide(q[b])).product();
                for up in 0..2 {
                    let o = if up == 0 { at - g.step[a] } else { at + g.step[a] };
                    let (x, y) = (g.row[a].c[q[a]], if up == 0 { g.row[a].c[q[a] - 1] } else { g.row[a].c[q[a] + 1] });
                    let end = q[a] + up;
                    if end == EDGE || end == EDGE + n[a] { if matches!(self.sides[2 * a + up], Side::Wall(_)) { hold[at] += (2.0 * area / g.row[a].wide(q[a])) as f32; } continue; }
                    if let Some(h) = first(self.cut.through(a, a, q), x, y) { hold[at] += (area / h.max(0.1 * (y - x).abs())) as f32; }
                    else if self.live[o] { if up == 0 { link[a][at] = (area / (x - y).abs()) as f32; } }
                    else if self.kind[o] == SHUT { hold[at] += (area / (x - y).abs()) as f32; }
                }
            }
        }
        let mut many = Many::new(g, link, hold);
        if many.loose { return; }
        let mut f = zero();
        many.solve(&b, &mut f, 1e-4, 60);
        let live = &self.live;
        self.walls = zero();
        for q in g.inside() {
            let at = g.at(q);
            if !live[at] { continue; }
            let slope: f64 = (0..3).map(|a| { let v = |i: usize, d: f64| if live[i] { ((f[i] - f[at]) as f64 / d).powi(2) } else { 0.0 }; let c = &g.row[a].c; v(at + g.step[a], c[q[a] + 1] - c[q[a]]).max(v(at - g.step[a], c[q[a]] - c[q[a] - 1])) }).sum::<f64>();
            self.walls[at] = ((slope + 2.0 * f[at].max(0.0) as f64).sqrt() - slope.sqrt()) as f32;
        }
        self.extra = zero();
    }
    fn whirls(&mut self) {
        let (part, walls, st, nu) = (&self.part, &self.walls, self.grid.step, self.nu as f32);
        self.extra.par_chunks_mut(st[2]).enumerate().for_each(|(k, out)| for (l, e) in out.iter_mut().enumerate() {
            let at = k * st[2] + l;
            if walls[at] == 0.0 { continue; }
            let s: f32 = (0..3).map(|c| { let v = 0.5 * (part[c].now[at] + part[c].now[at + st[c]]); v * v }).sum();
            // not at once: what follows too fast begins to swing
            *e += 0.3 * (nu * by_wall(s.sqrt() * walls[at] / nu) - *e);
        });
    }
    /// Gives the gates the speed that fits their flow.
    pub fn blow(&mut self) {
        for q in &self.gates {
            let open: f64 = q.at.iter().map(|i| self.area(q.axis, *i)).sum::<f64>();
            let v = if open > 0.0 { (q.flow / open) as f32 } else { 0.0 };
            let p = &mut self.part[q.axis];
            for i in &q.at { if self.cut.open[q.axis][*i] >= 0.05 { p.now[*i] = v; p.was[*i] = v; } }
        }
    }
    fn spot(&self, i: usize) -> [usize; 3] { let s = self.grid.step; [i % s[1], i / s[1] % (s[2] / s[1]), i / s[2]] }
    /// m² of the open part of a side.
    pub fn area(&self, c: usize, i: usize) -> f64 { let q = [i % self.grid.step[1], i / self.grid.step[1] % (self.grid.step[2] / self.grid.step[1]), i / self.grid.step[2]]; let o = self.cut.open[c][i] as f64; if o < 0.05 { 0.0 } else { o * (0..3).filter(|b| *b != c).map(|b| self.grid.row[b].wide(q[b])).product::<f64>() } }
    /// Begins with this speed everywhere where the fluid is free.
    pub fn begin(&mut self, v: P) { for (p, v) in self.part.iter_mut().zip(v) { for i in 0..p.now.len() { if p.state[i] == FREE { p.now[i] = v as f32; p.was[i] = v as f32; } } } self.steps = 0; }
    /// The speed along `c` at the side of a cell towards the one before it.
    pub fn speed(&self, c: usize) -> &[f32] { &self.part[c].now }
    /// The speed in the middle of a cell.
    pub fn mid(&self, i: usize) -> P { std::array::from_fn(|c| 0.5 * (self.part[c].now[i] + self.part[c].now[i + self.grid.step[c]]) as f64) }

    /// How many cells the fastest fluid passes in a second.
    pub fn hurry(&self) -> f64 {
        let g = self.grid;
        let n = g.n();
        (EDGE..EDGE + n[2]).into_par_iter().map(|k| { let mut m = 0f64; for j in EDGE..EDGE + n[1] { for i in EDGE..EDGE + n[0] { let q = [i, j, k]; let at = g.at(q); if !self.live[at] { continue; } let s: f64 = (0..3).map(|c| self.part[c].now[at].abs().max(self.part[c].now[at + g.step[c]].abs()) as f64 / g.row[c].wide(q[c])).sum(); m = m.max(s); } } m }).reduce(|| 0.0, f64::max)
    }

    /// One step of `dt` seconds. `push`: an acceleration in m/s² for each cell, times a direction. Tells how much the speed changed, in m/s² (usual size).
    pub fn step(&mut self, dt: f64, push: Option<(&[f32], P)>) -> f64 {
        let g = self.grid;
        let first = self.steps == 0 || self.calm;
        let r = if first { 0.0 } else { dt / self.last };
        let (c0, c1, c2) = if first { (1.0, 1.0, 0.0) } else { ((1.0 + 2.0 * r) / (1.0 + r), 1.0 + r, -r * r / (1.0 + r)) };
        for p in &mut self.part {
            // outside a mirror or an opening goes on as inside; needed only where something is taken from two places away
            p.ahead.par_chunks_mut(8192).zip(p.now.par_chunks(8192).zip(p.was.par_chunks(8192))).for_each(|(e, (u, w))| for i in 0..e.len() { e[i] = u[i] + r as f32 * (u[i] - w[i]); });
        }
        for c in 0..3 {
            let (ahead, open, state) = (&self.part[c].ahead, &self.cut.open[c], &self.part[c].state);
            self.through[c].par_chunks_mut(g.step[2]).enumerate().skip(EDGE).take(g.n()[2] + 1).for_each(|(k, out)| for j in EDGE..=EDGE + g.n()[1] { for i in EDGE..=EDGE + g.n()[0] {
                let q = [i, j, k];
                let at = g.at(q);
                let a: f64 = (0..3).filter(|b| *b != c).map(|b| g.row[b].wide(q[b])).product();
                out[at - k * g.step[2]] = if matches!(state[at], FREE | GIVEN) && open[at] >= 0.05 { ahead[at] * open[at] * a as f32 } else { 0.0 };
            } });
        }
        if !self.extra.is_empty() { self.whirls(); }
        let mut moved = 0.0;
        let (mut most, mut sizes) = (self.size, 0f64);
        let mut count = 0usize;
        for c in 0..3 {
            self.gather(c, dt, (c0, c1, c2), push);
            let p = &mut self.part[c];
            // start from where it seems to go
            let mut x = std::mem::take(&mut p.ahead);
            x.par_chunks_mut(8192).zip(p.state.par_chunks(8192).zip(p.now.par_chunks(8192))).for_each(|(x, (s, n))| for i in 0..x.len() { if s[i] != FREE { x[i] = n[i]; } });
            self.seven.n = g.n();
            self.seven.n[c] += 1;
            let size = dot(&self.rhs, &self.rhs).sqrt();
            let (n, _) = self.seven.solve(&self.rhs, &mut x, 1e-6, most, 40, None, None);
            most = most.max(size);
            sizes = sizes.max(size);
            self.rounds[c] = n;
            p.ahead = x;
            // the older speed goes out, the new one stays aside until the pressure has had its say
            std::mem::swap(&mut p.was, &mut p.now);
            std::mem::swap(&mut p.now, &mut p.ahead);
        }
        self.size = sizes;
        // what piles up in each cell
        let k = dt / c0;
        let n = g.n();
        let (part, cut, live) = (&self.part, &self.cut, &self.live);
        self.rhs.par_chunks_mut(g.step[2]).enumerate().for_each(|(kz, out)| {
            out.fill(0.0);
            if kz < EDGE || kz >= EDGE + n[2] { return; }
            for j in EDGE..EDGE + n[1] { for i in EDGE..EDGE + n[0] {
                let q = [i, j, kz];
                let at = g.at(q);
                if !live[at] { continue; }
                let mut s = 0f64;
                for c in 0..3 { let a: f64 = (0..3).filter(|b| *b != c).map(|b| g.row[b].wide(q[b])).product(); let hi = at + g.step[c]; let f = |i: usize| if part[c].state[i] == FREE || part[c].state[i] == GIVEN { let o = cut.open[c][i]; if o >= 0.05 { (part[c].now[i] * o) as f64 } else { 0.0 } } else { 0.0 }; s += a * (f(hi) - f(at)); }
                out[at - kz * g.step[2]] = (-s / k) as f32;
            } }
        });
        if self.many.loose {
            let (sum, m) = self.rhs.par_iter().zip(&self.live).map(|(r, l)| if *l { (*r as f64, 1usize) } else { (0.0, 0) }).reduce(|| (0.0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            let mean = (sum / m.max(1) as f64) as f32;
            self.rhs.par_iter_mut().zip(&self.live).for_each(|(r, l)| if *l { *r -= mean; });
        }
        self.phi.par_iter_mut().for_each(|p| *p = 0.0);
        let (m, _) = self.many.solve(&self.rhs, &mut self.phi, 1e-3, 40);
        self.rounds[3] = m;
        for c in 0..3 {
            let (phi, live) = (&self.phi, &self.live);
            let Part { now, was, state, wide, .. } = &mut self.part[c];
            let st = g.step[c];
            let (state, was, wide) = (&*state, &*was, &wide[c]);
            let (s, m) = now.par_chunks_mut(g.step[2]).enumerate().map(|(kz, now)| {
                let (mut s, mut m) = (0f64, 0usize);
                for (l, u) in now.iter_mut().enumerate() {
                    let at = kz * g.step[2] + l;
                    if state[at] != FREE { continue; }
                    let i = [l % g.step[1], l / g.step[1], kz][c];
                    let (a, b) = (if live[at - st] { phi[at - st] } else { 0.0 }, if live[at] { phi[at] } else { 0.0 });
                    *u -= (k / wide[i]) as f32 * (b - a);
                    s += ((*u - was[at]) as f64).powi(2);
                    m += 1;
                }
                (s, m)
            }).reduce(|| (0.0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            moved += s;
            count += m;
        }
        let nu = self.nu;
        let (rhs, phi) = (&self.rhs, &self.phi);
        self.p.par_iter_mut().enumerate().for_each(|(i, p)| if live[i] { let q = [i % g.step[1], i / g.step[1] % (g.step[2] / g.step[1]), i / g.step[2]]; *p += phi[i] + (nu * k * rhs[i] as f64 / g.volume(q)) as f32; });
        self.last = dt;
        self.time += dt;
        self.steps += 1;
        (moved / count.max(1) as f64).sqrt() / dt
    }

    /// Writes down what each place of one direction needs: itself, its neighbours, and all that is known already.
    fn gather(&mut self, c: usize, dt: f64, (c0, c1, c2): (f64, f64, f64), push: Option<(&[f32], P)>) {
        let g = self.grid;
        let (n, st) = (g.n(), g.step);
        let part = &self.part[c];
        let (through, p, live, extra, nu, swirl) = (&self.through, &self.p, &self.live, &self.extra, self.nu as f32, self.swirl);
        let (speeds, bare) = (&self.part, &self.cut.bare);
        let sc = st[c];
        let Seven { own, to, far, .. } = &mut self.seven;
        let ([t0, t1, t2, t3, t4, t5], [f0, f1, f2, f3, f4, f5]) = (to, far);
        planes(vec![own, &mut self.rhs, t0, t1, t2, t3, t4, t5, f0, f1, f2, f3, f4, f5], st[2]).into_par_iter().enumerate().for_each(|(k, mut out)| {
            for o in &mut out { o.fill(0.0); }
            out[0].fill(1.0);
            let top = [0, 1, 2].map(|a: usize| if a == c { EDGE + n[a] } else { EDGE + n[a] - 1 });
            if k < EDGE || k > top[2] { return; }
            for j in EDGE..=top[1] { for i in EDGE..=top[0] {
                let l = i + j * st[1];
                let at = l + k * st[2];
                let q = [i, j, k];
                if part.state[at] != FREE { out[1][l] = part.now[at]; continue; }
                                let area: f64 = (0..3).filter(|b| *b != c).map(|b| part.wide[b][q[b]]).product();
                let vol = area * part.wide[c][q[c]];
                let mut own = (vol * c0 / dt) as f32;
                let mut rhs = vol / dt * (c1 * part.now[at] as f64 + c2 * part.was[at] as f64);
                let (pa, pb) = (if live[at - sc] { p[at - sc] } else { 0.0 }, if live[at] { p[at] } else { 0.0 });
                rhs -= area * (pb - pa) as f64;
                if let Some((f, d)) = push && d[c] != 0.0 { rhs += vol * d[c] * 0.5 * (f[at] + f[at - sc]) as f64; }
                // where a slanting wall keeps an unknown part of what comes in, what goes out must not be guessed ahead, or it would feed itself
                let short = swirl && (0..3).any(|a| [(at, at - st[a]), (at + st[a], at + st[a])].into_iter().enumerate().any(|(up, (s, o))| a != c && part.link[a][s] == 0.0 && part.state[o] == DEAD && bare[c][o] > 0.05 && { let f = 0.5 * (through[a][s] + through[a][s - sc]); if up == 0 { f > 0.0 } else { f < 0.0 } }));
                for a in 0..3 {
                    let (sa, x) = (st[a], &part.mix[a]);
                    // the side towards the place before, then the one behind
                    for up in 0..2 {
                        let s = if up == 0 { at } else { at + sa };
                        let li = part.link[a][s];
                        if li == 0.0 {
                            // what comes in from beside a wall or from the free air stood still there: it has to be taken along
                            // a cell that a slanting wall fills more than half goes along with its neighbours, that is no place to come from
                            let o = if up == 0 { at - sa } else { s };
                            if part.state[o] == DEAD && bare[c][o] > 0.05 { continue; }
                            let f = &through[a];
                            // straight out of a wall it has reached half its speed half way there
                            let flow = if a == c { if up == 0 && q[a] == EDGE || up == 1 && q[a] == top[a] { f[at] } else { 0.25 * f[at] } } else { 0.5 * (f[s] + f[s - sc]) };
                            own += if up == 0 { flow } else { -flow }.max(0.0);
                            continue;
                        }
                        let rub = if extra.is_empty() { nu } else { let m = s - sa; nu + 0.25 * (extra[s] + extra[m] + extra[s - sc] + extra[m - sc]) };
                        let f = &through[a];
                        // what goes through this side, along the direction
                        let flow = if a == c { 0.5 * (f[s] + f[s - sa]) } else { 0.5 * (f[s] + f[s - sc]) };
                        let into = if up == 0 { flow } else { -flow };
                        let rub = li * rub;
                        // what is carried through: shares of the places before and behind the side, and of the one before those
                        let iq = q[a] + up;
                        let (near, far, back, from) = if flow >= 0.0 { let w = &x[iq][0]; if part.link[a][s - sa] != 0.0 { (w[1], w[2], w[0], 0) } else { (x[iq][2][0], x[iq][2][1], 0.0, 0) } } else { let w = &x[iq][1]; if part.link[a][s + sa] != 0.0 { (w[1], w[0], w[2], 1) } else { (x[iq][2][1], x[iq][2][0], 0.0, 1) } };
                        // `near` belongs to the place the fluid comes from, `far` to the other one, `back` to the one behind where it comes from
                        let mine = from != up;
                        let (near, far, back) = if short && mine { (1.0, 0.0, 0.0) } else { (near, far, back) };
                        let (me, other) = if mine { (near, far) } else { (far, near) };
                        own += rub + into * (1.0 - me);
                        out[2 + 2 * a + up][l] += rub + into * other;
                        if back != 0.0 { if mine { out[2 + 2 * a + 1 - up][l] += into * back; } else { out[8 + 2 * a + up][l] += into * back; } }
                    }
                }
                if part.wall[at] > 0.0 {
                    own += part.rub(at, swirl, || self_speed(speeds, at, c, st), nu);
                }
                out[0][l] = own;
                out[1][l] = rhs as f32;
            } }
        });
    }

    /// m³/s that go through a set of sides along their axis.
    pub fn flows(&self, c: usize, at: &[usize]) -> f64 { at.iter().map(|i| self.part[c].now[*i] as f64 * self.area(c, *i)).sum() }
    /// The force on all bodies over the density, m⁴/s²: pressure, then friction.
    pub fn force(&self) -> [P; 2] {
        let g = self.grid;
        let mut out = [[0.0; 3]; 2];
        for c in 0..3 {
            let p = &self.part[c];
            for q in every(g) {
                let at = g.at(q);
                let area: f64 = (0..3).filter(|b| *b != c).map(|b| p.wide[b][q[b]]).product();
                if p.state[at] == DEAD && q[c] > EDGE && q[c] < EDGE + g.n()[c] { let v = |i: usize| if self.live[i] { self.p[i] as f64 } else { 0.0 }; out[0][c] += area * (v(at - g.step[c]) - v(at)); }
                if p.state[at] == FREE && p.wall[at] > 0.0 { out[1][c] += p.rub(at, self.swirl, || self_speed(&self.part, at, c, g.step), self.nu as f32) as f64 * p.now[at] as f64; }
            }
        }
        out
    }
    /// The same from what goes in and out of a box around the bodies: a second opinion. `lo` and `hi` are cells, `hi` is the first one behind.
    pub fn force_around(&self, lo: [usize; 3], hi: [usize; 3]) -> P {
        let g = self.grid;
        let st = g.step;
        std::array::from_fn(|c| {
            let mut s = 0.0;
            for a in 0..3 { for (end, sign) in [(lo[a], 1.0), (hi[a], -1.0)] {
                if end == EDGE || end == EDGE + g.n()[a] { continue; }
                let (b, d) = ((a + 1) % 3, (a + 2) % 3);
                for x in lo[b]..hi[b] { for y in lo[d]..hi[d] {
                    let mut q = [0; 3];
                    (q[a], q[b], q[d]) = (end, x, y);
                    let at = g.at(q);
                    let area = g.row[b].wide(x) * g.row[d].wide(y);
                    let v = &self.part;
                    let un = v[a].now[at] as f64;
                    let dist = g.row[a].c[q[a]] - g.row[a].c[q[a] - 1];
                    let mid = |i: usize| self.mid(i)[c];
                    let uc = if a == c { un } else { 0.5 * (mid(at) + mid(at - st[a])) };
                    let slope = (mid(at) - mid(at - st[a])) / dist;
                    let press = if a == c { 0.5 * (self.p[at] + self.p[at - st[a]]) as f64 } else { 0.0 };
                    s += sign * area * (un * uc + press - self.nu * slope * if a == c { 2.0 } else { 1.0 });
                } }
            } }
            s
        })
    }
    /// Stirs a little, always the same way, so that what wants to whirl begins to.
    pub fn whisk(&mut self, much: f64) { let mut x = 12345u32; for p in &mut self.part { for i in 0..p.now.len() { x = x.wrapping_mul(1664525).wrapping_add(1013904223); if p.state[i] == FREE { p.now[i] += much as f32 * ((x >> 16) as f32 / 32768.0 - 1.0); } } } self.steps = 0; }
    /// Gives the wind that comes in through a side a shape of its own: its speed at each place.
    pub fn shape(&mut self, side: usize, v: impl Fn(P) -> f64) {
        let g = self.grid;
        let (c, i) = (side / 2, if side % 2 == 0 { EDGE } else { EDGE + g.n()[side / 2] });
        for q in every(g).filter(|q| q[c] == i) { let at = g.at(q); if self.part[c].state[at] == GIVEN { let p: P = std::array::from_fn(|a| if a == c { g.row[a].f[q[a]] } else { g.row[a].c[q[a]] }); let v = v(p) as f32; self.part[c].now[at] = v; self.part[c].was[at] = v; } }
    }
    /// Makes a part of a side that is a mirror into a wall that stands still.
    pub fn wall_on(&mut self, side: usize, on: impl Fn(P) -> bool) {
        let g = self.grid;
        let (a, up) = (side / 2, side % 2);
        let i = if up == 0 { EDGE } else { EDGE + g.n()[a] - 1 };
        for c in (0..3).filter(|c| *c != a) { for q in every(g).filter(|q| q[a] == i) {
            let at = g.at(q);
            let part = &mut self.part[c];
            if part.state[at] != FREE { continue; }
            let p: P = std::array::from_fn(|b| if b == c { g.row[b].f[q[b]] } else { g.row[b].c[q[b]] });
            if !on(p) { continue; }
            let area: f64 = (0..3).filter(|b| *b != a).map(|b| part.wide[b][q[b]]).product();
            let d = 0.5 * g.row[a].wide(i);
            part.wall[at] += (area / d) as f32;
            part.skin[at] += (area / d) as f32;
            part.far[at] = part.far[at].min(d as f32);
        } }
    }
    pub fn nu(&self) -> f64 { self.nu }
    pub fn sides(&self) -> &[Side; 6] { &self.sides }
    /// Whether the speed at this side is free, given, or cannot be.
    pub fn is_free(&self, c: usize, i: usize) -> bool { self.part[c].state[i] == FREE }
    pub fn place(&self, i: usize) -> P { let q = self.spot(i); std::array::from_fn(|a| self.grid.row[a].c[q[a]]) }
    pub fn wall_near(&self, c: usize, i: usize) -> f32 { self.part[c].far[i] }
    pub fn apart(&self, c: usize, a: usize) -> &[f64] { &self.part[c].apart[a] }
}

/// All places where speeds may stand: one more than there are cells in each direction.
fn every(g: &Grid) -> impl Iterator<Item = [usize; 3]> + '_ { let n = g.n(); (EDGE..=EDGE + n[2]).flat_map(move |k| (EDGE..=EDGE + n[1]).flat_map(move |j| (EDGE..=EDGE + n[0]).map(move |i| [i, j, k]))) }
/// How fast the fluid is around a place where the speed along `c` stands.
#[inline]
fn self_speed(p: &[Part; 3], at: usize, c: usize, st: [usize; 3]) -> f32 {
    let mut s = p[c].now[at] * p[c].now[at];
    for a in 0..3 { if a != c { let v = &p[a].now; let m = 0.25 * (v[at] + v[at + st[a]] + v[at - st[c]] + v[at - st[c] + st[a]]); s += m * m; } }
    s.sqrt()
}
/// How many times more than by itself a fluid rubs where whirls mix it, by speed times way to the wall over rubbing (Spalding's law of the wall).
fn by_wall(re: f32) -> f32 {
    if !(re > 20.0) { return 0.0; }
    const K: f32 = 0.417;
    const E: f32 = 8.6;
    // re = u+ y+
    let of = |u: f32| { let k = K * u; let e = k.exp() - 1.0 - k - k * k / 2.0 - k * k * k / 6.0; (u * (u + e / E), K / E * (e + k * k * k / 6.0)) };
    let (mut a, mut b) = (0.0f32, re.sqrt().min(45.0));
    for _ in 0..14 { let m = 0.5 * (a + b); if of(m).0 < re { a = m; } else { b = m; } }
    of(0.5 * (a + b)).1
}
/// How strongly a wall at this distance slows a fluid that whirls there: Werner and Wengle's rule, as rubbing in m²/s.
#[inline]
pub fn rough(speed: f32, far: f32, nu: f32) -> f32 {
    let re = speed * far / nu;
    if !(re > 139.5) { return nu; }
    let tau = (speed / 8.3 * (nu / far).powf(1.0 / 7.0)).powf(1.75);
    (tau * far / speed).max(nu)
}
