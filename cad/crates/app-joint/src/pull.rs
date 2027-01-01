//! Pulling: the numbers for which parts come as near as they can to where somebody wants them, while all loops stay shut and no
//! number goes past its limits.
//!
//! What is made small is half the square of how far all numbers are from where they began, plus a much heavier square of what is left
//! to the target. So nothing creeps, however long the hand moves about: pulled back, everything is where it was, unless it went past a
//! place from which it could go on in two ways. The way goes downhill in steps that also know how the paths of the parts bend. That is
//! why it neither shakes where an arm is stretched nor crawls where a target is out of reach.

use crate::close::SHUT;
use crate::dense;
use crate::look::{Chain, Look};
use crate::many::Many;
use crate::mech::{Mech, NONE, State};
use crate::net::{Net, Rows};
use crate::pose::{Rt, Twist};
use crate::table::Table;
use crate::thread::Thread;
use kern_math::Vec3;

/// What is wanted.
#[derive(Clone, Copy, Debug)]
pub enum Wish {
    /// A point of a body at a point of the world.
    Point { body: u32, at: Vec3, to: Vec3 },
    /// A point of a body on a line in the world.
    Line { body: u32, at: Vec3, from: Vec3, along: Vec3 },
    /// A direction of a body along a direction of the world. One radian counts as much as `arm` mm.
    Dir { body: u32, dir: Vec3, to: Vec3, arm: f64 },
    /// A number of the [`Mech`] at a value.
    Num { var: u32, to: f64 },
}

/// How much heavier a mm to the target is than a mm of motion, both squared, as long as the target is near.
const HEAVY: f64 = 1e10;
/// The same for a place that is only passed.
const PASSING: f64 = 1e4;
/// How hard anything is pulled at most, in mm of motion for each mm of size. So a target far out of reach does not drown out all else.
/// Very many loops together are not so firm, and are pulled at less.
const MOST: [(usize, f64); 2] = [(60, 1e5), (usize::MAX, 1e3)];
/// How firmly the table holds the loops, and how firmly at most. What is still missing then is added by [`Pull::exact`].
const FIRM: [f64; 2] = [1e10, 1e12];
/// From this many numbers on, those that have nothing to do with each other are left out of the arithmetic.
const MANY: usize = 140;
/// After so many steps that did not come to rest more of them are of no use.
const ONCE: usize = 80;
/// Enough steps for whatever comes to rest at all.
pub const PLENTY: usize = 240;

/// The gap of a loop and the pull at a number, for each small motion on a way.
type Six = [f64; 6];
fn six(a: Vec3, b: Vec3) -> Six { [a.x, a.y, a.z, b.x, b.y, b.z] }
fn dot6(a: &Six, b: &Six) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] + a[4] * b[4] + a[5] * b[5] }
/// `a` and `f` times `b`.
fn plus(a: &[Six], f: f64, b: &[Six]) -> Vec<Six> { a.iter().zip(b).map(|(a, b)| std::array::from_fn(|i| a[i] + f * b[i])).collect() }

#[derive(Clone, Debug)]
pub struct Pull {
    pub net: Net,
    pub wishes: Vec<Wish>,
    /// The way to the body of each wish, and where it begins.
    ways: Vec<(Chain, Rt)>,
    /// Where all numbers want to stay.
    pub from: State,
    /// How much heavier the target is right now, at most [`HEAVY`], and how hard it may be pulled at.
    k: f64,
    most: f64,
    /// How hard each wish is pulled at, and what each loop holds against.
    pulled: Vec<Vec3>,
    force: Vec<Six>,
    /// Numbers that stand at a limit and are pressed against it: -1 the lower, 1 the upper one.
    pub held: Vec<i8>,
    /// How far one step may go right now, and at most, all numbers together. Many numbers may each go as far as few.
    radius: f64,
    wide: f64,
    // room to work in
    z: Vec<f64>,
    per: Vec<f64>,
    go: Vec<Vec<Twist>>,
    /// How everything bends, and how firmly the loops are held in there right now.
    table: Table,
    firm: f64,
}

/// Where pulling ended.
#[derive(Clone, Copy, Debug)]
pub struct Settled {
    /// What is left to the wishes, in mm.
    pub left: f64,
    /// It came to rest. Otherwise it ran out of steps and can go on from there.
    pub done: bool,
    /// How many steps that took.
    pub steps: usize,
}

/// How the wishes change with the numbers, and the loops with each small motion on their way.
struct Slopes {
    pulls: Vec<Vec<(usize, Vec3)>>,
    loops: Vec<Vec<Six>>,
    /// How much of the heaviness of the target is in the table, and how much is left out of it. Both together would be so much more than
    /// what holds the loops that these would seem to give way.
    k: f64,
    more: f64,
}

/// How hard the loops hold and the wishes pull in the end.
#[derive(Clone, Debug, Default)]
struct Forces { loops: Vec<Six>, pulled: Vec<Vec3> }

/// A step worked out: by how much every number changes.
struct Step { s: Vec<f64>, held: Vec<i8>, forces: Forces }

impl Pull {
    pub fn new(m: &Mech, net: Net, from: State, wishes: Vec<Wish>) -> Self {
        let ways: Vec<(Chain, Rt)> = wishes.iter().map(|w| match *w {
            Wish::Point { body, .. } | Wish::Line { body, .. } | Wish::Dir { body, .. } => (net.way_to(m, body), *m.was(m.root[body as usize])),
            Wish::Num { .. } => (Chain::default(), Rt::HOME),
        }).collect();
        let n = net.len();
        let per = net.vars.iter().map(|&v| 1.0 / m.vars[v as usize].unit).collect();
        // no loop, and no number twice
        let single = net.loops.is_empty() && ways.len() == 1 && ways[0].0.cols.len() == n && ways[0].0.items.iter().filter(|i| i.col != NONE).count() == n;
        let table = if single { Table::Thread(Thread::default()) } else if n <= MANY { Table::full(n) } else {
            // one set for each wish and one for each loop
            let own = |w: &Wish| if let Wish::Num { var, .. } = w { net.place(*var).into_iter().map(|c| c as u32).collect() } else { vec![] };
            let sets = wishes.iter().zip(&ways).map(|(w, (c, _))| if c.cols.is_empty() { own(w) } else { c.cols.clone() }).chain(net.chains.iter().map(|c| c.cols.clone())).collect();
            Table::Many(Box::new(Many::new(n, sets)))
        };
        let wide = 2.0 * net.size * (n as f64 / 12.0).sqrt().max(1.0);
        let most = MOST.iter().find(|(l, _)| net.loops.len() <= *l).map_or(0.0, |l| l.1);
        Self { force: vec![[0.0; 6]; net.loops.len()], pulled: vec![Vec3::ZERO; wishes.len()], held: vec![0; n], radius: 0.3 * wide, wide, z: vec![], per, go: vec![vec![]; ways.len()], table, firm: FIRM[0], k: HEAVY, most, net, wishes, ways, from }
    }
    /// Forgets how it was pulled before, for one that begins somewhere else.
    pub fn restart(&mut self, m: &Mech, st: &State, look: &Look) {
        self.force.fill([0.0; 6]);
        self.pulled.fill(Vec3::ZERO);
        self.held.fill(0);
        let far = length(&self.left(m, st, look, false));
        self.k = self.heavy(far);
    }
    /// How heavy a target counts that is this far away.
    fn heavy(&self, far: f64) -> f64 { (self.most * self.net.size / far.max(1e-300)).min(HEAVY) }

    /// What is left to each wish. With `walk` also how every small motion moves it.
    fn left(&mut self, m: &Mech, st: &State, look: &Look, walk: bool) -> Vec<Vec3> {
        let mut out = Vec::with_capacity(self.wishes.len());
        for ((w, (c, root)), go) in self.wishes.iter().zip(&self.ways).zip(&mut self.go) {
            if let Wish::Num { var, to } = *w { out.push(Vec3::X * ((st.y[var as usize] - to) * m.vars[var as usize].unit)); continue; }
            let x = if walk { m.walk(look, c, root, go) } else { m.end(look, c, root) };
            out.push(match *w {
                Wish::Point { at, to, .. } => x.point(at) - to,
                Wish::Line { at, from, along, .. } => { let d = x.point(at) - from; d - along * d.dot(along) }
                Wish::Dir { dir, to, arm, .. } => (x.dir(dir) - to) * arm,
                Wish::Num { .. } => Vec3::ZERO,
            });
        }
        out
    }
    /// How the thing a wish is about goes with each small motion on its way. `r` is what is left.
    fn speeds(&self, m: &Mech, look: &Look, i: usize, r: Vec3) -> Vec<Vec3> {
        let (c, root) = &self.ways[i];
        let place = |go: &[Twist], f: &dyn Fn(&Twist) -> Vec3| c.items.iter().zip(go).map(|(i, t)| if i.col == NONE { Vec3::ZERO } else { f(t) * self.per[c.cols[i.col as usize] as usize] }).collect();
        match self.wishes[i] {
            Wish::Point { to, .. } => { let p = to + r; place(&self.go[i], &|t| t.at(p)) }
            Wish::Line { at, .. } => { let p = m.end(look, c, root).point(at); place(&self.go[i], &|t| t.at(p)) }
            Wish::Dir { to, arm, .. } => { let u = to + r / arm; place(&self.go[i], &|t| t.w.cross(u) * arm) }
            Wish::Num { .. } => vec![],
        }
    }

    /// How many steps one movement of the hand may take. Few numbers need no such care. Of very many the rest has to wait for the next
    /// movement, so that the hand always feels them.
    pub fn room(&self) -> usize { if self.net.loops.len() <= MOST[0].0 { PLENTY } else { 16 } }
    /// Goes downhill until nothing moves any more, at most `most` steps. The loops have to be shut to begin with, and stay so.
    pub fn settle(&mut self, m: &Mech, st: &mut State, look: &mut Look, most: usize) -> Settled {
        if self.net.len() == 0 { return Settled { left: length(&self.left(m, st, look, false)), done: true, steps: 0 }; }
        let mut out = Settled { left: 0.0, done: false, steps: 0 };
        let mut before: Option<(f64, f64)> = None;
        for _ in 0..6 {
            let now = self.descend(m, st, look, (most - out.steps).min(ONCE));
            out = Settled { steps: out.steps + now.steps, ..now };
            // Out of reach it is pulled less heavily, near by all the way. And if pulling harder brings it nearer by as much, only the parts
            // were holding back, and it gets there
            let there = before.is_some_and(|(k, left)| self.k > k && out.left * self.k < 3.0 * left * k);
            let k = if there { HEAVY } else { self.heavy(out.left) };
            if !out.done || (k / self.k).ln().abs() < 2.0 { break; }
            before = Some((self.k, out.left));
            self.k = k;
            if out.steps >= most { out.done = false; break; }
        }
        out
    }
    /// Goes past a place on the way to another one, and tells in how many steps. It only has to come near: a way that is cut into straight
    /// parts leads a little beside the one the parts can really go, and to pull hard at such a place would strain everything for nothing.
    pub fn pass(&mut self, m: &Mech, st: &mut State, look: &mut Look) -> usize {
        if self.net.len() == 0 { return 0; }
        let k = std::mem::replace(&mut self.k, PASSING);
        let steps = self.descend(m, st, look, 12).steps;
        self.k = k;
        steps
    }
    fn at_limit(&self, m: &Mech, st: &State, i: usize) -> bool { let (lo, hi) = self.net.room(m, st, i); if self.held[i] < 0 { lo > -1e-9 * self.net.size } else { hi < 1e-9 * self.net.size } }
    /// What is to be made small.
    fn cost(&self, r: &[Vec3]) -> f64 { 0.5 * dense::dot(&self.z, &self.z) + 0.5 * self.k * r.iter().map(|r| r.norm2()).sum::<f64>() }

    /// The same with one heaviness of the target, or with less of it if that is too much.
    fn descend(&mut self, m: &Mech, st: &mut State, look: &mut Look, most: usize) -> Settled {
        let (n, size) = (self.net.len(), self.net.size);
        for i in 0..n { if self.held[i] != 0 && !self.at_limit(m, st, i) { self.held[i] = 0; } }
        let mut b = vec![0.0; n];
        let mut r = self.left(m, st, look, true);
        self.net.apart(m, &self.from, st, &mut self.z);
        let mut f = self.cost(&r);
        let (mut shift, mut last) = (0.0, 0.0);
        // what was too far for the last target may not be for this one
        self.radius = (8.0 * self.radius).clamp(0.02 * self.wide, 0.3 * self.wide);
        self.firm = FIRM[0];
        let mut refused = 0i32;
        for i in 0..most {
            self.net.slope(m, look);
            let slopes = self.assemble(m, look, &r, &mut b);
            // the step, once it respects the limits and its longest allowed length
            let Some(step) = self.find_step(m, st, &b, &r, &slopes, &mut shift) else { return Settled { left: length(&r), done: false, steps: i + 1 } };
            let (long, far) = (step.s.iter().fold(0.0f64, |a, b| a.max(b.abs())), dense::norm(&step.s));
            // what the slopes and bends promise
            let by = slopes.moves(&step.s);
            let told: Vec<Vec3> = r.iter().zip(&by).map(|(r, by)| *r + *by).collect();
            let pull: f64 = r.iter().zip(&by).map(|(r, by)| self.k * r.dot(*by) + 0.5 * slopes.more * by.norm2()).sum();
            let gain = -(dense::dot(&self.z, &step.s) + pull + 0.5 * far * far + 0.5 * dense::dot(&step.s, &self.table.bend(&step.s).0));
            // so much is left that it is pulled too hard: the same again with less
            let k = self.heavy(length(&told).min(length(&r)));
            if k < 0.15 * self.k {
                shift *= k / self.k;
                self.k = k;
                f = self.cost(&r);
                continue;
            }
            (self.force, self.pulled) = (step.forces.loops, step.forces.pulled);
            // go there and shut the loops again
            let was = st.clone();
            m.go(st, &self.net.vars, &step.s);
            self.net.look(m, st, look);
            let shut = self.shut(m, st, look, &slopes, &step.held, far);
            let r1 = self.left(m, st, look, true);
            self.net.apart(m, &self.from, st, &mut self.z);
            let f1 = self.cost(&r1);
            let noise = 1e-13 * f.abs() + 1e-20 * size * size;
            // the longer it takes the less the last bit of it is worth
            let enough = noise + (1e-16 * 4f64.powi(i as i32)).min(1e-9) * size * size;
            let small = long <= 1e-6 * size;
            if shut && f1.is_finite() && (f - f1 >= 1e-4 * gain - noise || (small && f1 <= f + noise)) {
                let won = (f - f1) / gain.max(1e-300);
                refused = (refused - 1).max(0);
                if won > 0.7 && far > 0.7 * self.radius && (refused == 0 || (won - 1.0).abs() < 0.01) { self.radius = (2.5 * self.radius).min(self.wide); } else if won < 0.25 && !small { self.radius = 0.4 * far; }
                self.held = step.held;
                // free steps shrink with the square of the one before: if the next one would be next to nothing, this one was the last
                let miss = r1.iter().zip(&told).map(|(a, b)| a.dist(*b)).fold(0.0, f64::max);
                let next = if last > long { long * (long / last).powi(2) } else { long };
                (r, f, last) = (r1, f1, long);
                if small || gain <= enough || (shift < 1e-3 && next <= 1e-8 * size && miss <= 1e-8 * size) { return Settled { left: length(&r), done: true, steps: i + 1 }; }
                continue;
            }
            refused = 3;
            // not so far next time. How hard the loops and the target pull is known better now, and with it how the paths bend
            st.clone_from(&was);
            self.net.look(m, st, look);
            r = self.left(m, st, look, true);
            self.net.apart(m, &self.from, st, &mut self.z);
            if small || far < 1e-9 * size || gain.abs() <= enough { return Settled { left: length(&r), done: true, steps: i + 1 }; }
            self.radius = 0.3 * far.min(self.radius);
        }
        Settled { left: length(&r), done: false, steps: most }
    }

    /// Fills the table of how everything bends, and the slope of what is to be made small as far as the table knows of it.
    fn assemble(&mut self, m: &Mech, look: &Look, r: &[Vec3], b: &mut [f64]) -> Slopes {
        b.copy_from_slice(&self.z);
        self.table.clear();
        let speeds: Vec<Vec<Vec3>> = r.iter().enumerate().map(|(i, r)| self.speeds(m, look, i, *r)).collect();
        let long = speeds.iter().map(|v| v.iter().map(|v| v.norm2()).sum::<f64>()).fold(1.0, f64::max);
        let k = if self.net.loops.is_empty() || self.k * long < 4.0 * FIRM[0] { self.k } else { FIRM[0] / long };
        let mut out = Slopes { pulls: Vec::with_capacity(r.len()), loops: Vec::with_capacity(self.net.loops.len()), k, more: self.k - k };
        for (i, (r, v)) in r.iter().zip(&speeds).enumerate() {
            if let Wish::Num { var, .. } = self.wishes[i] {
                let Some(c) = self.net.place(var) else { out.pulls.push(vec![]); continue };
                self.table.add(i, (c, 0), (c, 0), k, 0.0);
                b[c] += k * r.x;
                out.pulls.push(vec![(c, Vec3::X)]);
                continue;
            }
            let ch = &self.ways[i].0;
            // on a line only what is square to it counts
            let flat = |v: Vec3| if let Wish::Line { along, .. } = self.wishes[i] { v - along * v.dot(along) } else { v };
            // the paths bend towards the pull that is really there: what the target itself asks for is not yet known to be so hard
            let pull = self.pulled[i];
            let its: Vec<((usize, usize), Vec3, Vec3)> = ch.items.iter().zip(v).zip(&self.go[i]).filter(|((i, _), _)| i.col != NONE).map(|((i, v), t)| {
                let c = ch.cols[i.col as usize] as usize;
                ((c, i.col as usize), *v, flat(*v) * k + pull.cross(t.w * self.per[c]))
            }).collect();
            // what is left has nothing along the line but rounding, and that must not pull
            for (c, v, _) in &its { b[c.0] += k * flat(*v).dot(*r); }
            if let Table::Thread(t) = &mut self.table {
                (t.var, t.v, t.q) = (its.iter().map(|i| i.0.0).collect(), its.iter().map(|i| i.1).collect(), its.iter().map(|i| i.2).collect());
            } else {
                for (j, (cj, v, _)) in its.iter().enumerate() { for (l, (cl, _, q)) in its[..=j].iter().enumerate() { self.table.add(i, *cl, *cj, q.dot(*v) * twice(l == j, cl.0 == cj.0), 0.0); } }
            }
            out.pulls.push(its.into_iter().map(|(c, v, _)| (c.0, flat(v))).collect());
        }
        for (i, ch) in self.net.chains.iter().enumerate() {
            let l = &m.loops[self.net.loops[i] as usize];
            if l.row != NONE {
                // a row pulls in one direction only, and it only bends with the number of its law, which comes last
                let (at, w, u, set) = (&look.rows[l.row as usize], m.weight(l), self.force[i][0], self.ways.len() + i);
                let all: Vec<Six> = ch.items.iter().zip(&at.per).map(|(i, per)| [if i.col == NONE { 0.0 } else { per * i.f * w * self.per[ch.cols[i.col as usize] as usize] }, 0.0, 0.0, 0.0, 0.0, 0.0]).collect();
                let has = m.rows[l.row as usize].law.is_some();
                for (j, (a, ia)) in all.iter().zip(&ch.items).enumerate().filter(|(_, (_, i))| i.col != NONE) {
                    let cj = (ch.cols[ia.col as usize] as usize, ia.col as usize);
                    for (l, (o, io)) in all[..=j].iter().zip(&ch.items).enumerate().filter(|(_, (_, i))| i.col != NONE) {
                        let (cl, f) = ((ch.cols[io.col as usize] as usize, io.col as usize), twice(l == j, io.col == ia.col));
                        let bend = if has && l == j && j + 1 == all.len() { u * w * at.bend * (ia.f * self.per[cj.0]).powi(2) } else { 0.0 };
                        self.table.add(set, cl, cj, bend, f * o[0] * a[0]);
                    }
                }
                out.loops.push(all);
                continue;
            }
            let (l, end) = (&m.loops[self.net.loops[i] as usize], &self.net.ends[i]);
            let (at, u) = (end.point(l.at), self.force[i]);
            let (ur, ug) = (Vec3::new(u[0], u[1], u[2]) * 0.5, Vec3::new(u[3], u[4], u[5]));
            let mut its: Vec<((usize, usize), Six, Six)> = Vec::with_capacity(ch.items.len());
            let mut all = Vec::with_capacity(ch.items.len());
            for (i, t) in ch.items.iter().zip(&self.net.go[i]) {
                if i.col == NONE { all.push([0.0; 6]); continue; }
                let c = ch.cols[i.col as usize] as usize;
                let (w, v) = (t.w * self.per[c], t.at(at) * self.per[c]);
                let a = six(w * l.arm, v * l.scale);
                all.push(a);
                its.push(((c, i.col as usize), a, six(ur.cross(w), ug.cross(w))));
            }
            let set = self.ways.len() + i;
            for (j, (cj, a, _)) in its.iter().enumerate() { for (l, (cl, o, q)) in its[..=j].iter().enumerate() { let f = twice(l == j, cl.0 == cj.0); self.table.add(set, *cl, *cj, f * dot6(q, a), f * dot6(o, a)); } }
            out.loops.push(all);
        }
        out
    }

    /// How far the loops open and the wishes move when the numbers change like this. Wishes come behind the loops, and only if the table
    /// does not know all of them.
    fn opens(&self, slopes: &Slopes, s: &[f64]) -> Vec<Six> {
        let mut out = Vec::with_capacity(slopes.loops.len() + slopes.pulls.len());
        for (items, ch) in slopes.loops.iter().zip(&self.net.chains) {
            let mut e = [0.0; 6];
            for (a, i) in items.iter().zip(&ch.items).filter(|(_, i)| i.col != NONE) { let s = s[ch.cols[i.col as usize] as usize]; for (e, a) in e.iter_mut().zip(a) { *e += a * s; } }
            out.push(e);
        }
        if slopes.more > 0.0 { out.extend(slopes.moves(s).iter().map(|by| six(*by, Vec3::ZERO))); }
        out
    }
    /// What the numbers feel of forces at the loops and the wishes, and how large the numbers were that were added up for that.
    fn feel(&self, slopes: &Slopes, u: &[Six]) -> (Vec<f64>, Vec<f64>) {
        let (mut out, mut all) = (vec![0.0; self.net.len()], vec![0.0; self.net.len()]);
        let mut add = |c: usize, a: &Six, u: &Six| { out[c] += dot6(a, u); all[c] += a.iter().zip(u).map(|(a, u)| (a * u).abs()).sum::<f64>(); };
        for ((items, u), ch) in slopes.loops.iter().zip(u).zip(&self.net.chains) { for (a, i) in items.iter().zip(&ch.items).filter(|(_, i)| i.col != NONE) { add(ch.cols[i.col as usize] as usize, a, u); } }
        for (its, u) in slopes.pulls.iter().zip(u.get(slopes.loops.len()..).unwrap_or_default()) { for (c, v) in its { add(*c, &six(*v, Vec3::ZERO), u); } }
        (out, all)
    }

    /// Changes the step `x` of the free numbers so that it is the best one that shuts the loops exactly, as far as their slopes tell.
    ///
    /// The table alone holds them only very firmly: where hundreds of loops give way a little each, that adds up to more than the parts
    /// really move. And it knows only a part of how heavy the target is. So what is missing in each of them is pushed back until nothing
    /// is missing any more. A few rounds are enough, because the table is only wrong in the few directions in which something pulls.
    ///
    /// `gap` is what the step has to shut and what is left to the wishes, and `part` as the table was split with. Gives how much harder
    /// everything holds than the table thinks: loops in parts of what they are held with in there, wishes in parts of [`Slopes::k`].
    fn exact(&self, free: &[usize], slopes: &Slopes, gap: &[Six], part: f64, x: &mut [f64]) -> Vec<Six> {
        let (n, l) = (self.net.len(), slopes.loops.len());
        if l == 0 { return vec![]; }
        let weight = |i: usize| if i < l { self.firm } else { slopes.k };
        let dot = |a: &[Six], b: &[Six]| a.iter().zip(b).enumerate().map(|(i, (a, b))| weight(i) * dot6(a, b)).sum::<f64>();
        let opens = |x: &[f64]| { let mut s = vec![0.0; n]; for (&i, x) in free.iter().zip(x) { s[i] = *x; } self.opens(slopes, &s) };
        // how the numbers give way to forces, and what that makes up for. A wish gives way a little itself: it is heavy, not firm
        let give = slopes.k / (part * slopes.more);
        let push = |p: &[Six]| {
            let f: Vec<Six> = p.iter().enumerate().map(|(i, p)| p.map(|p| p * weight(i))).collect();
            let f = self.feel(slopes, &f).0;
            let mut y: Vec<f64> = free.iter().map(|&i| f[i]).collect();
            self.table.solve(&mut y);
            let mut by = opens(&y);
            for (by, p) in by.iter_mut().zip(p).skip(l) { for (by, p) in by.iter_mut().zip(p) { *by += give * p; } }
            (by, y)
        };
        let mut e = plus(gap, 1.0, &opens(x));
        let mut held = vec![[0.0; 6]; e.len()];
        let mut now = dot(&e, &e);
        let tiny = self.firm * (1e-15 * self.net.size).powi(2);
        if now <= tiny { return e; }
        let (mut p, (mut shuts, mut y)) = (e.clone(), push(&e));
        let mut answer = dot(&e, &shuts);
        for _ in 0..30 {
            // loops that contradict each other cannot be shut any further
            if !(answer > 1e-13 * now) { break; }
            let a = answer / dot(&shuts, &shuts);
            for (x, y) in x.iter_mut().zip(&y) { *x -= a * y; }
            held = plus(&held, a, &p);
            e = plus(&e, -a, &shuts);
            now = dot(&e, &e);
            if now <= tiny || !now.is_finite() { break; }
            let (more, by) = push(&e);
            let next = dot(&e, &more);
            let b = next / answer;
            answer = next;
            p = plus(&e, b, &p);
            shuts = plus(&more, b, &shuts);
            for (y, by) in y.iter_mut().zip(&by) { *y = by + b * *y; }
        }
        // what is still missing is held by the table itself
        for (h, e) in held.iter_mut().zip(&e).take(l) { for (h, e) in h.iter_mut().zip(e) { *h += e; } }
        held
    }

    /// The step downhill: within the limits, no longer than the radius, and right also where the ground bends the wrong way. `r` is what is
    /// left to the wishes.
    fn find_step(&mut self, m: &Mech, st: &State, b: &[f64], r: &[Vec3], slopes: &Slopes, shift: &mut f64) -> Option<Step> {
        let (n, size) = (self.net.len(), self.net.size);
        let mut held = self.held.clone();
        let mut s = vec![0.0; n];
        let mut forces = Forces::default();
        let mut released = false;
        for round in 0..12 {
            s.fill(0.0);
            // those that run into a limit go right up to it, the others make up for that
            for i in 0..n { if held[i] != 0 { let (lo, hi) = self.net.room(m, st, i); s[i] = if held[i] < 0 { lo.min(0.0) } else { hi.max(0.0) }; } }
            let free: Vec<usize> = (0..n).filter(|&i| held[i] == 0).collect();
            forces = self.solve_free(&free, b, r, slopes, &mut s, shift)?;
            // what presses the wrong way against its limit is let go, once
            if !released && free.len() < n {
                let mut worst = (0.0, usize::MAX);
                let (g, all) = self.table.bend(&s);
                // the table knows only a part of the pull
                let more = forces.pulled.iter().zip(r.iter().zip(slopes.moves(&s))).map(|(p, (r, by))| six(*p - (*r + by) * slopes.k, Vec3::ZERO));
                let (h, large) = self.feel(slopes, &forces.loops.iter().copied().chain(more).collect::<Vec<_>>());
                for i in (0..n).filter(|&i| held[i] != 0) {
                    // what is left of large numbers that cancel each other is no force
                    let off = (s[i] + g[i] + h[i] + b[i]) * f64::from(held[i]) - 1e-9 * size - 1e-12 * (all[i] + large[i] + b[i].abs());
                    if off > worst.0 { worst = (off, i); }
                }
                if worst.1 != usize::MAX { held[worst.1] = 0; released = round >= 6; continue; }
            }
            let mut more = false;
            for &i in &free {
                let (lo, hi) = self.net.room(m, st, i);
                if s[i] < lo - 1e-12 * size { held[i] = -1; more = true; } else if s[i] > hi + 1e-12 * size { held[i] = 1; more = true; }
            }
            if !more { return Some(Step { s, held, forces }); }
            released = true;
        }
        // it did not come to an end: cut the step off where it leaves
        let mut f = 1.0f64;
        for i in 0..n { let (lo, hi) = self.net.room(m, st, i); if s[i] < lo { f = f.min(lo.min(0.0) / s[i]); } else if s[i] > hi { f = f.min(hi.max(0.0) / s[i]); } }
        for s in s.iter_mut() { *s *= f; }
        Some(Step { s, held, forces })
    }

    /// The best step for the free numbers, written into `s`, where the others stand already. Gives how hard everything holds then.
    fn solve_free(&mut self, free: &[usize], b: &[f64], r: &[Vec3], slopes: &Slopes, s: &mut [f64], shift: &mut f64) -> Option<Forces> {
        let (size, l) = (self.net.size, slopes.loops.len());
        // what all numbers feel, those that are held brought along, how far the loops are open then, and what is left to the wishes
        let (mut g, mut gap) = (b.to_vec(), self.net.gaps.clone());
        if slopes.more > 0.0 { gap.extend(r.iter().map(|r| six(*r, Vec3::ZERO))); }
        if s.iter().any(|s| *s != 0.0) {
            for (g, by) in g.iter_mut().zip(self.table.bend(s).0) { *g += by; }
            gap = plus(&gap, 1.0, &self.opens(slopes, s));
        }
        // how hard it all holds, once the step is known and how much harder than the table thinks
        let forces = |s: &[f64], held: &[Six], part: f64, firm: f64| Forces {
            loops: self.force.iter().zip(held).map(|(f, h)| std::array::from_fn(|i| f[i] + firm / part * h[i])).collect(),
            pulled: r.iter().zip(slopes.moves(s)).enumerate().map(|(i, (r, by))| (*r + by + held.get(l + i).map_or(Vec3::ZERO, |h| Vec3::new(h[0], h[1], h[2]) / part)) * slopes.k).collect(),
        };
        if free.is_empty() { *shift = 0.0; return Some(forces(s, &vec![[0.0; 6]; gap.len()], 1.0, self.firm)); }
        for (g, f) in g.iter_mut().zip(self.feel(slopes, &self.force).0) { *g += f; }
        let shuts = self.feel(slopes, &gap[..l]).0;
        // How much shorter the step has to be. `low` was too little, `high` is more than it takes. Only a part of all that pulls is taken
        // then, while the loops are held as firmly as ever
        let (mut up, mut low, mut high, mut bent) = (if *shift < 1e-6 { 0.0 } else { *shift }, -1.0f64, f64::INFINITY, false);
        let between = |low: f64, high: f64| if low > 1e-3 * high { (low * high).sqrt() } else { 0.03 * high };
        let (mut x, mut held, mut part) = (vec![], vec![], 1.0);
        for turn in 0..60 {
            part = 1.0 / (1.0 + up);
            if !self.table.factor(free, part, self.firm) {
                // perhaps it only gives way where the loops are not held firmly enough
                if l > 0 && self.firm < FIRM[1] { self.firm = FIRM[1]; continue; }
                (bent, low) = (true, up);
                up = if high < f64::INFINITY { between(low, high) } else if up == 0.0 { 1.0 } else { up * 4.0 };
                if up > 1e30 { return None; }
                continue;
            }
            x = free.iter().map(|&i| -part * g[i] - self.firm * shuts[i]).collect();
            self.table.solve(&mut x);
            held = self.exact(free, slopes, &gap, part, &mut x);
            let l = dense::norm(&x);
            if !l.is_finite() { return None; }
            // no number goes far all by itself
            let long = x.iter().fold(0.0f64, |a, b| a.max(b.abs()));
            if l <= 1.3 * self.radius && long > 0.8 * size { self.radius = l * 0.6 * size / long; }
            let (far, short) = (l > 1.3 * self.radius, l < 0.7 * self.radius && up > 0.0);
            // where it bends the wrong way it goes as far as it may, also if nothing says to which side
            if short && bent { self.slip(free, slopes, part, &g, &mut x); break; }
            if !(far || short) || turn > 40 || high - low < 1e-3 * high { break; }
            if far { low = up; } else { high = up; }
            // the next one by how fast the length falls
            let mut w = x.clone();
            self.table.forward(&mut w);
            let next = up + (l / self.radius - 1.0) * l * l / (part * dense::dot(&w, &w)).max(1e-300);
            up = if next > low && next < high { next.max(0.0) } else if high < f64::INFINITY { between(low, high) } else { 4.0 * up.max(0.25) };
        }
        let l = dense::norm(&x);
        if l > 1.3 * self.radius { for x in &mut x { *x *= self.radius / l; } }
        *shift = up;
        for (&i, x) in free.iter().zip(&x) { s[i] = *x; }
        let mut out = forces(s, &held, part, self.firm);
        self.lean(free, slopes, &mut out.loops);
        Some(out)
    }
    /// Loops that say the same thing twice can push against each other as hard as they like without moving anything. That is taken away
    /// from what they hold: it is made of rounding, and it would bend the ground where nothing pulls.
    fn lean(&self, free: &[usize], slopes: &Slopes, u: &mut [Six]) {
        if u.is_empty() { return; }
        let f = self.feel(slopes, u).0;
        let mut y: Vec<f64> = free.iter().map(|&i| self.firm * f[i]).collect();
        self.table.solve(&mut y);
        let mut s = vec![0.0; self.net.len()];
        for (&i, y) in free.iter().zip(&y) { s[i] = *y; }
        for (u, by) in u.iter_mut().zip(self.opens(slopes, &s)) { *u = by; }
    }
    /// Adds the direction in which the ground falls away most, up to the radius.
    fn slip(&self, free: &[usize], slopes: &Slopes, part: f64, g: &[f64], x: &mut [f64]) {
        let shut = vec![[0.0; 6]; slopes.loops.len() + if slopes.more > 0.0 { slopes.pulls.len() } else { 0 }];
        let mut e: Vec<f64> = (0..free.len()).map(|i| 1.0 + 0.1 * ((i * 7 + 3) % 5) as f64).collect();
        for _ in 0..3 {
            self.table.solve(&mut e);
            self.exact(free, slopes, &shut, part, &mut e);
            let l = dense::norm(&e);
            if !(l > 0.0) { return; }
            for e in &mut e { *e /= l; }
        }
        // only the table gives way there, and not the parts
        let mut s = vec![0.0; self.net.len()];
        for (&i, e) in free.iter().zip(&e) { s[i] = *e; }
        if 1.0 + dense::dot(&s, &self.table.bend(&s).0) + slopes.more * slopes.moves(&s).iter().map(|v| v.norm2()).sum::<f64>() >= 0.0 { return; }
        if free.iter().zip(&e).map(|(&i, e)| g[i] * e).sum::<f64>() > 0.0 { for e in &mut e { *e = -*e; } }
        let (p, l) = (dense::dot(&e, x), dense::norm(x));
        let t = -p + (p * p + self.radius * self.radius - l * l).max(0.0).sqrt();
        for (x, e) in x.iter_mut().zip(&e) { *x += t * e; }
    }

    /// Shuts the loops after a step of this length. `false` if they do not shut near by.
    fn shut(&mut self, m: &Mech, st: &mut State, look: &mut Look, slopes: &Slopes, held: &[i8], long: f64) -> bool {
        if self.net.loops.is_empty() { return true; }
        let after = st.clone();
        if !self.shut_there(m, st, look, slopes, held) { return false; }
        // what has to go back half the way may come out on another side
        let mut back = vec![];
        self.net.apart(m, &after, st, &mut back);
        dense::norm(&back) <= 0.5 * long + 1e-6 * self.net.size
    }
    /// The same wherever they shut: with what is known already, and only if that is not enough with new slopes.
    fn shut_there(&mut self, m: &Mech, st: &mut State, look: &mut Look, slopes: &Slopes, held: &[i8]) -> bool {
        let (n, size) = (self.net.len(), self.net.size);
        let free: Vec<usize> = (0..n).filter(|&i| held[i] == 0).collect();
        // a step that was cut off at a limit leaves nothing to go on with
        let (split, mut last) = (!free.is_empty() && self.table.free() == free.len(), f64::INFINITY);
        for _ in 0..8 {
            let c = self.net.measure(m, look);
            let more = c < 0.3 * last && split;
            if c <= SHUT * size || (c <= 1e-10 * size && !more) { return self.within(m, st); }
            if !more { break; }
            last = c;
            // the wishes stay where the step has brought them
            let mut gap = self.net.gaps.clone();
            if slopes.more > 0.0 { gap.resize(gap.len() + slopes.pulls.len(), [0.0; 6]); }
            let mut x = vec![0.0; free.len()];
            self.exact(&free, slopes, &gap, 1.0, &mut x);
            let mut d = vec![0.0; n];
            for (&i, x) in free.iter().zip(&x) { d[i] = *x; }
            m.go(st, &self.net.vars, &d);
            self.net.look(m, st, look);
        }
        for i in 0..n { let v = self.net.vars[i] as usize; st.y[v] = st.y[v].clamp(m.vars[v].lo, m.vars[v].hi); }
        self.net.look(m, st, look);
        let near = st.clone();
        self.net.run(m, st, look, &near) <= 1e-9 * size
    }
    /// No number has gone past its limits, but for rounding, which is taken away.
    fn within(&self, m: &Mech, st: &mut State) -> bool {
        self.net.vars.iter().all(|&v| {
            let (x, y) = (&m.vars[v as usize], &mut st.y[v as usize]);
            let to = y.clamp(x.lo, x.hi);
            let ok = (to - *y).abs() * x.unit <= 1e-9 * self.net.size;
            *y = to;
            ok
        })
    }

    /// What is left to the wishes as rows, each with its slopes.
    fn rows(&self, m: &Mech, look: &Look, r: &[Vec3], k: f64) -> Rows {
        let n = self.net.len();
        let mut rows = Rows { k, ..Rows::default() };
        for (i, r) in r.iter().enumerate() {
            let mut j = [vec![0.0; n], vec![0.0; n], vec![0.0; n]];
            if let Wish::Num { var, .. } = self.wishes[i] && let Some(c) = self.net.place(var) { j[0][c] = 1.0; }
            let v = self.speeds(m, look, i, *r);
            let ch = &self.ways[i].0;
            for (v, i) in v.iter().zip(&ch.items).filter(|(_, i)| i.col != NONE) { let c = ch.cols[i.col as usize] as usize; j[0][c] += v.x; j[1][c] += v.y; j[2][c] += v.z; }
            if let Wish::Line { along, .. } = self.wishes[i] { for c in 0..n { let v = Vec3::new(j[0][c], j[1][c], j[2][c]); let v = v - along * v.dot(along); (j[0][c], j[1][c], j[2][c]) = (v.x, v.y, v.z); } }
            rows.r.extend([r.x, r.y, r.z]);
            rows.j.extend(j);
        }
        rows
    }
    /// Fulfils all wishes to the last digit where they are nearly fulfilled. Gives what is left, in mm, and leaves everything as it is if
    /// that needs more than a little motion.
    pub fn meet(&mut self, m: &Mech, st: &mut State, look: &mut Look) -> f64 {
        let (n, size, was) = (self.net.len(), self.net.size, st.clone());
        let (zero, mut held, mut s) = (vec![0.0; n], vec![false; n], vec![0.0; n]);
        let first = length(&self.left(m, st, look, false));
        let mut best = f64::INFINITY;
        for _ in 0..30 {
            let c = self.net.slope(m, look);
            let r = self.left(m, st, look, true);
            let now = c.max(length(&r));
            if now <= 1e-13 * size || (now <= 1e-9 * size && now > 0.5 * best) { break; }
            best = now.min(best);
            let rows = self.rows(m, look, &r, 1e13);
            let gaps = self.net.gaps.clone();
            self.net.bounded_step(m, st, &zero, &gaps, 0.0, Some(&rows), &mut held, &mut s);
            if !(dense::norm(&s) <= 0.03 * size) { break; }
            m.go(st, &self.net.vars, &s);
            self.net.look(m, st, look);
        }
        let left = length(&self.left(m, st, look, false));
        if left <= 1e-9 * size && self.net.measure(m, look) <= 1e-9 * size { return left; }
        st.clone_from(&was);
        self.net.look(m, st, look);
        first
    }
}

impl Slopes {
    /// How far the things that are wished for go when the numbers change like this.
    fn moves(&self, s: &[f64]) -> Vec<Vec3> { self.pulls.iter().map(|its| its.iter().fold(Vec3::ZERO, |r, (c, v)| r + *v * s[*c])).collect() }
}

/// Two numbers of a way that are the same open one meet twice in its own square.
fn twice(one: bool, same: bool) -> f64 { if same && !one { 2.0 } else { 1.0 } }
fn length(r: &[Vec3]) -> f64 { r.iter().map(|r| r.norm2()).sum::<f64>().sqrt() }
