//! Heat in the fluid and in the bodies at once: it wanders through both, and the fluid carries it away.
use crate::cut::Cut;
use crate::flow::Flow;
use crate::grid::{EDGE, Grid};
use crate::many::Many;
use crate::seven::{Seven, Tame};
use rayon::prelude::*;

/// How a fluid or a body takes heat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Takes { /** W/(m K) */ pub leads: f64, /** J/(m³ K) */ pub stores: f64 }

pub struct Setup<'a> {
    pub grid: &'a Grid, pub cut: &'a Cut,
    pub fluid: Takes, pub bodies: &'a [Takes],
    /// How badly a joint between two bodies leads heat, m² K/W.
    pub joint: f64,
    /// °C of what comes in, and of everything at the beginning.
    pub fresh: f64,
    /// W made in each cell.
    pub makes: Vec<f32>,
    /// Bodies that stay at a temperature.
    pub kept: Vec<Option<f64>>,
    /// Walls of the box that stay at a temperature; the others let no heat through.
    pub walls: [Option<f64>; 6],
    /// Bodies follow at once instead of slowly: right for everything that ends up steady.
    pub quick: bool,
}

pub struct Warm<'a> {
    grid: &'a Grid, cut: &'a Cut, fluid: Takes, fresh: f64, makes: Vec<f32>, kept: Vec<Option<f64>>, walls: [Option<f64>; 6], bare: Vec<bool>,
    /// °C above what comes in, in every cell.
    pub now: Vec<f32>, was: Vec<f32>, ahead: Vec<f32>,
    /// Between a cell and the one before it: what the solid part of the way holds back, m² K/W, and how long the way through the fluid is, m.
    solid: [Vec<f32>; 3], wet: [Vec<f32>; 3],
    /// J/K of each cell.
    stores: Vec<f32>,
    /// How much skin of a body each cell has that gives off rays, m² as of a black one: to the outside, and to everything else inside.
    shines: [Vec<f32>; 2],
    /// Which cells take part.
    used: Vec<bool>,
    mix: [Vec<[[f32; 3]; 3]>; 3],
    seven: Seven, tame: Tame, rhs: Vec<f32>, many: Option<Many>, many_dt: f64,
    last: f64, pub steps: usize, pub rounds: usize,
}

impl<'a> Warm<'a> {
    pub fn new(s: Setup<'a>, flow: &Flow) -> Self {
        let g = s.grid;
        let n = g.n();
        let zero = || vec![0f32; g.all];
        let (mut solid, mut wet) = ([zero(), zero(), zero()], [zero(), zero(), zero()]);
        for q in g.inside() { let at = g.at(q); for a in 0..3 {
            if q[a] == EDGE { continue; }
            let (x, y) = (g.row[a].c[q[a] - 1], g.row[a].c[q[a]]);
            let l = s.cut.mid[a].on(q[(a + 1) % 3], q[(a + 2) % 3]);
            // along the way: which body, or the fluid
            let (mut hold, mut free, mut end) = (0.0, 0.0, x);
            let mut before: Option<u16> = None;
            for t in l.iter().filter(|t| t.b > x && t.a < y) {
                let (a, b) = (t.a.max(end), t.b.min(y));
                if a > end { free += a - end; before = None; }
                if before.is_some_and(|o| o != t.body) { hold += s.joint; }
                if b > a { hold += (b - a) / s.bodies[t.body as usize].leads; end = b; before = Some(t.body); }
            }
            free += (y - end).max(0.0);
            solid[a][at] = hold as f32;
            wet[a][at] = free as f32;
        } }
        let mut stores = zero();
        let mut used = vec![false; g.all];
        for q in g.inside() {
            let at = g.at(q);
            let b = s.cut.body[at];
            let per = if b == 0 { s.fluid.stores } else if s.quick { 0.02 * s.fluid.stores } else { s.bodies[b as usize - 1].stores };
            stores[at] = (per * g.volume(q)) as f32;
            used[at] = b > 0 || flow.live[at];
        }
        let mix = [0, 1, 2].map(|a: usize| (0..g.row[a].c.len()).map(|i| {
            let (p, x) = (&g.row[a].c, g.row[a].f[i]);
            if i < 2 || i + 1 >= p.len() { return [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.5, 0.0]]; }
            let w = |q: [f64; 3]| -> [f32; 3] { std::array::from_fn(|k| { let (m, n) = ((k + 1) % 3, (k + 2) % 3); ((x - q[m]) * (x - q[n]) / ((q[k] - q[m]) * (q[k] - q[n]))) as f32 }) };
            let b = ((x - p[i - 1]) / (p[i] - p[i - 1])) as f32;
            [w([p[i - 2], p[i - 1], p[i]]), w([p[i - 1], p[i], p[i + 1]]), [1.0 - b, b, 0.0]]
        }).collect());
        Self { grid: g, cut: s.cut, fluid: s.fluid, fresh: s.fresh, shines: [vec![], vec![]], makes: s.makes, kept: s.kept, walls: s.walls.map(|w| w.map(|w| w - s.fresh)), bare: vec![false; g.all], now: zero(), was: zero(), ahead: zero(), solid, wet, stores, used, mix, seven: Seven::new(n, g.step, g.all), tame: Tame::new(n, g.step, g.all), rhs: zero(), many: None, many_dt: 0.0, last: 0.0, steps: 0, rounds: 0 }
    }
    /// Skins give off rays, each body as much of a black one's as it says. What looks out of the box shines on what is as warm as the
    /// fresh fluid; what looks at another body takes as much as the mean of all that is inside gives.
    pub fn rays(&mut self, shines: &[f64]) {
        let g = self.grid;
        let n = g.n();
        let (mut out, mut inn) = (vec![0f32; g.all], vec![0f32; g.all]);
        for q in g.inside() {
            let at = g.at(q);
            let b = self.cut.body[at];
            if b == 0 { continue; }
            for a in 0..3 { for up in [false, true] {
                let mut o = q;
                let mut free = true;
                let mut first = true;
                loop {
                    let side = if up { g.at(o) + g.step[a] } else { g.at(o) };
                    if up { o[a] += 1; } else { o[a] -= 1; }
                    if o[a] < EDGE || o[a] >= EDGE + n[a] { break; }
                    if self.cut.body[g.at(o)] > 0 || !first && self.cut.open[a][side] == 0.0 { free = false; break; }
                    first = false;
                }
                if first { continue; }
                let area: f64 = (0..3).filter(|b| *b != a).map(|b| g.row[b].wide(q[b])).product();
                let to = if free { &mut out } else { &mut inn };
                to[at] += (area * shines.get(b as usize - 1).copied().unwrap_or(0.0)) as f32;
            } }
        }
        self.shines = [out, inn];
    }
    /// W that go out of the box as rays.
    pub fn shone(&self) -> f64 { self.shone_by(|_| true) }
    fn shone_by(&self, which: impl Fn(u16) -> bool) -> f64 { let c = self.fresh; self.shines[0].iter().zip(&self.now).zip(&self.cut.body).map(|((s, t), b)| if *s > 0.0 && which(*b) { ray(c, *t as f64) * *s as f64 * *t as f64 } else { 0.0 }).sum() }
    pub fn fresh(&self) -> f64 { self.fresh }
    /// Only this part of the walls of the box is kept warm.
    pub fn wall_only(&mut self, on: impl Fn(crate::P) -> bool) { let g = self.grid; for q in g.inside() { self.bare[g.at(q)] = !on(std::array::from_fn(|a| g.row[a].c[q[a]])); } }
    /// Begins again from what is there now, for another length of step.
    pub fn again(&mut self) { self.steps = 0; }

    /// How warm what the inner skins see is: the mean of them all, each counted by how much it gives, so that what some give others take.
    fn seen(&self) -> f64 {
        let mut seen = 0.0;
        if self.shines[1].is_empty() { return seen; }
        for _ in 0..3 { let (s, w) = self.shines[1].par_iter().zip(&self.now).map(|(s, t)| { let (t, w) = (*t as f64, *s as f64 * ray(self.fresh, *t as f64 + seen)); (w * t, w) }).reduce(|| (0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1)); seen = s / w.max(1e-30); }
        seen
    }
    /// W/K between a cell and the one before it, without what is carried.
    #[inline]
    fn leads(&self, flow: &Flow, a: usize, at: usize, area: f64) -> f64 {
        let (s, w) = (self.solid[a][at] as f64, self.wet[a][at] as f64);
        let o = at - self.grid.step[a];
        if !self.used[at] || !self.used[o] { return 0.0; }
        let mut wet = 0.0;
        if w > 0.0 {
            let k = self.fluid.leads + if flow.extra.is_empty() { 0.0 } else { 0.5 * (flow.extra[at] + flow.extra[o]) as f64 / 0.9 * self.fluid.stores };
            wet = w / k;
            if s > 0.0 && flow.swirl {
                // along a wall whirls carry more than what the cell can show (Jayatilleke's rule)
                let cell = if self.cut.body[at] == 0 { at } else { o };
                let u = flow.mid(cell).iter().map(|v| v * v).sum::<f64>().sqrt();
                let nu = flow.nu();
                let rub = crate::flow::rough(u as f32, w as f32, nu as f32) as f64;
                if rub > nu * 1.001 { let t = (rub * u / w).sqrt(); let pr = nu * self.fluid.stores / self.fluid.leads; let q = pr / 0.9; let extra = 9.24 * (q.powf(0.75) - 1.0) * (1.0 + 0.28 * (-0.007 * q).exp()); let h = self.fluid.stores * t / (0.9 * (u / t + extra)); if h > 0.0 { wet = wet.min(1.0 / h); } }
            }
        }
        area / (s + wet).max(1e-12)
    }

    /// One step of `dt` seconds with the flow as it is. Tells how much the warmth changed at most places, in °C per second.
    pub fn step(&mut self, dt: f64, flow: &Flow) -> f64 {
        let g = self.grid;
        let (n, st) = (g.n(), g.step);
        let first = self.steps == 0 || flow.calm;
        let r = if first { 0.0 } else { dt / self.last };
        let (c0, c1, c2) = if first { (1.0, 1.0, 0.0) } else { ((1.0 + 2.0 * r) / (1.0 + r), 1.0 + r, -r * r / (1.0 + r)) };
        let (now, was) = (&self.now, &self.was);
        self.ahead.par_iter_mut().enumerate().for_each(|(i, e)| *e = now[i] + r as f32 * (now[i] - was[i]));
        let rebuild = self.many.is_none() || (self.many_dt / dt - 1.0).abs() > 0.3;
        let cp = self.fluid.stores;
        // how warm what the inner skins see is
        let seen = self.seen();
        let mut seven = std::mem::take(&mut self.seven);
        let mut tame = std::mem::take(&mut self.tame);
        let mut rhs = std::mem::take(&mut self.rhs);
        let mut link: [Vec<f32>; 3] = std::array::from_fn(|_| if rebuild { vec![0f32; g.all] } else { vec![] });
        {
            let Seven { own, to, far, .. } = &mut seven;
            let ([t0, t1, t2, t3, t4, t5], [f0, f1, f2, f3, f4, f5]) = (&mut *to, far);
            let Tame { own: calm, to: from, .. } = &mut tame;
            let [g0, g1, g2, g3, g4, g5] = &mut *from;
            let me = &*self;
            crate::flow::planes(vec![own, &mut rhs, t0, t1, t2, t3, t4, t5, f0, f1, f2, f3, f4, f5, &mut *calm, g0, g1, g2, g3, g4, g5], st[2]).into_par_iter().enumerate().for_each(|(k, mut out)| {
                for o in &mut out { o.fill(0.0); }
                out[0].fill(1.0);
                out[14].fill(1.0);
                if k < EDGE || k >= EDGE + n[2] { return; }
                for j in EDGE..EDGE + n[1] { for i in EDGE..EDGE + n[0] {
                    let l = i + j * st[1];
                    let at = l + k * st[2];
                    if !me.used[at] { continue; }
                    let b = me.cut.body[at];
                    if b > 0 && let Some(t) = me.kept.get(b as usize - 1).copied().flatten() { out[1][l] = (t - me.fresh) as f32; continue; }
                    let q = [i, j, k];
                    let e = &me.ahead;
                    let mut own = me.stores[at] as f64 * c0 / dt;
                    let mut sum = me.stores[at] as f64 / dt * (c1 * me.now[at] as f64 + c2 * me.was[at] as f64) + me.makes[at] as f64;
                    if b > 0 && !me.shines[0].is_empty() {
                        let t = me.now[at] as f64;
                        let (o, i) = (me.shines[0][at] as f64 * ray(me.fresh, t), me.shines[1][at] as f64 * ray(me.fresh, t + seen));
                        own += o + i;
                        sum += i * seen;
                    }
                    let mut tame = own;
                    for a in 0..3 {
                        let area: f64 = (0..3).filter(|b| *b != a).map(|b| g.row[b].wide(q[b])).product();
                        for up in 0..2 {
                            let s = at + up * st[a];
                            let into = if up == 0 { flow.through[a][s] as f64 } else { -flow.through[a][s] as f64 } * cp;
                            let end = q[a] + up;
                            if end == EDGE || end == EDGE + n[a] {
                                // a side of the box: what comes in is fresh, and a wall may be warm
                                let side = 2 * a + up;
                                if into > 0.0 { own += into; tame += into; }
                                if let Some(t) = me.walls[side] && !me.bare[at] { let w = me.fluid.leads * area / (0.5 * g.row[a].wide(q[a])); own += w; tame += w; sum += w * t; }
                                continue;
                            }
                            let o = if up == 0 { at - st[a] } else { at + st[a] };
                            if !me.used[o] { if into > 0.0 { own += into; tame += into; } continue; }
                            let w = me.leads(flow, a, s, area);
                            own += w;
                            out[2 + 2 * a + up][l] += w as f32;
                            tame += w + into.max(0.0);
                            out[15 + 2 * a + up][l] = (w + into.max(0.0)) as f32;
                            if into != 0.0 {
                                let x = &me.mix[a][end];
                                let (b, d) = (s - st[a], s);
                                let real = |c: usize| me.used[c] && me.cut.body[c] == 0;
                                let from = usize::from((into > 0.0) != (up == 0));
                                let (near, far, back) = if from == 0 { if end > EDGE + 1 && real(b - st[a]) { (x[0][1], x[0][2], x[0][0]) } else { (x[2][0], x[2][1], 0.0) } } else if end + 1 < EDGE + n[a] && real(d + st[a]) { (x[1][1], x[1][0], x[1][2]) } else { (x[2][1], x[2][0], 0.0) };
                                // as much of the finer guess as stays between what is on either side of it
                                let (c, o, z) = if from == 0 { (e[b], e[d], if back != 0.0 { e[b - st[a]] } else { 0.0 }) } else { (e[d], e[b], if back != 0.0 { e[d + st[a]] } else { 0.0 }) };
                                let more = near * c + far * o + back * z - c;
                                let k = if more == 0.0 { 1.0 } else { (more.clamp((o - c).min(0.0), (o - c).max(0.0)) / more).clamp(0.0, 1.0) };
                                let (near, far, back) = (f64::from(1.0 + k * (near - 1.0)), f64::from(k * far), f64::from(k * back));
                                let mine = from != up;
                                let (one, other) = if mine { (near, far) } else { (far, near) };
                                own += into * (1.0 - one);
                                out[2 + 2 * a + up][l] += (into * other) as f32;
                                if back != 0.0 { if mine { out[2 + 2 * a + 1 - up][l] += (into * back) as f32; } else { out[8 + 2 * a + up][l] += (into * back) as f32; } }
                            }
                        }
                    }
                    out[0][l] = own as f32;
                    out[14][l] = tame as f32;
                    out[1][l] = sum as f32;
                } }
            });
            if rebuild {
                // the same without a direction, for a quick guess
                let mut hold = vec![0f32; g.all];
                for q in g.inside() {
                    let at = g.at(q);
                    let fixed = |i: usize| me.cut.body[i] > 0 && me.kept.get(me.cut.body[i] as usize - 1).copied().flatten().is_some();
                    if !me.used[at] || fixed(at) { hold[at] = 1.0; continue; }
                    let mut h = calm[at];
                    for a in 0..3 { for up in 0..2 { let (s, o) = (at + up * st[a], if up == 0 { at - st[a] } else { at + st[a] }); let w = 0.5 * (from[2 * a + up][at] + from[2 * a + 1 - up][o]); if w > 0.0 && me.used[o] && !fixed(o) { h -= w; if up == 0 { link[a][s] = w; } } } }
                    hold[at] = h.max(1e-6 * calm[at].abs());
                }
                self.many = Some(Many::new(g, link, hold));
                self.many_dt = dt;
            }
        }
        let mut x = std::mem::take(&mut self.ahead);
        if let Some(m) = &mut self.many { self.rounds = seven.solve(&rhs, &mut x, 1e-5, 0.0, 60, Some(&tame), Some(&mut |r, z| m.about(r, z))).0; }
        std::mem::swap(&mut self.was, &mut self.now);
        std::mem::swap(&mut self.now, &mut x);
        self.ahead = x;
        (self.seven, self.tame, self.rhs) = (seven, tame, rhs);
        self.last = dt;
        self.steps += 1;
        let m = self.used.iter().filter(|u| **u).count().max(1);
        (self.now.par_iter().zip(&self.was).zip(&self.used).map(|((a, b), u)| if *u { ((a - b) as f64).powi(2) } else { 0.0 }).sum::<f64>() / m as f64).sqrt() / dt
    }
    /// W that go from a body into everything around it.
    pub fn gives(&self, flow: &Flow, body: u16) -> f64 {
        let g = self.grid;
        let mut s = 0.0;
        for q in g.inside() { let at = g.at(q); for a in 0..3 { if q[a] == EDGE { continue; } let o = at - g.step[a]; let (x, y) = (self.cut.body[at] == body + 1, self.cut.body[o] == body + 1); if x == y { continue; } let area: f64 = (0..3).filter(|b| *b != a).map(|b| g.row[b].wide(q[b])).product(); let w = self.leads(flow, a, at, area) * (self.now[at] - self.now[o]) as f64; s += if x { w } else { -w }; } }
        s + self.shone_by(|b| b == body + 1)
    }
    /// W that the fluid carries away: out of the box and into what lies open behind a mouth.
    pub fn leaves(&self, flow: &Flow) -> f64 {
        let g = self.grid;
        let n = g.n();
        (EDGE..EDGE + n[2]).into_par_iter().map(|k| { let mut s = 0.0; for j in EDGE..EDGE + n[1] { for i in EDGE..EDGE + n[0] {
            let q = [i, j, k];
            let at = g.at(q);
            if !self.used[at] || self.cut.body[at] > 0 { continue; }
            for a in 0..3 { for up in 0..2 {
                let end = q[a] + up;
                if end != EDGE && end != EDGE + n[a] && self.used[if up == 0 { at - g.step[a] } else { at + g.step[a] }] { continue; }
                let f = flow.through[a][at + up * g.step[a]] as f64;
                s += if up == 0 { -f } else { f }.max(0.0) * self.now[at] as f64;
            } }
        } } s }).sum::<f64>() * self.fluid.stores
    }
    /// W that go into the fluid at a wall of the box that is kept warm.
    pub fn wall(&self, side: usize) -> f64 {
        let g = self.grid;
        let (a, up) = (side / 2, side % 2);
        let Some(t) = self.walls[side] else { return 0.0 };
        let edge = if up == 0 { EDGE } else { EDGE + g.n()[a] - 1 };
        g.inside().filter(|q| q[a] == edge && !self.bare[g.at(*q)]).map(|q| { let area: f64 = (0..3).filter(|b| *b != a).map(|b| g.row[b].wide(q[b])).product(); self.fluid.leads * area / (0.5 * g.row[a].wide(edge)) * (t - self.now[g.at(q)] as f64) }).sum()
    }
}
/// W/(m² K) between two black skins: one as warm as the fresh fluid, the other this much warmer.
fn ray(fresh: f64, more: f64) -> f64 { let t = fresh + 273.15 + 0.5 * more.clamp(-200.0, 2000.0); 4.0 * 5.67e-8 * t * t * t }

