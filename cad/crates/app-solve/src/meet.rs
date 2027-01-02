//! Bodies that only lie on each other: they press, slide and lift, and nothing glues them. And screws that pull them together.
//!
//! Every place of a touching face is open, sticks or slides. That is guessed, the bodies are worked out, and each place then says
//! whether the guess was right, until none changes its mind (the contact of Nitsche, solved by its active places).
use crate::cells::{Cells, P, Spot, dot, sub, unit};
use crate::strength::{Near, Solid, Stress};
use crate::system::{Bond, Grip, System};
use rayon::prelude::*;

/// A round face, exactly: a place on its axis, the direction of it, half its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round { pub o: P, pub axis: P, pub r: f64, /** A bore, not a shaft. */ pub hollow: bool }

/// What two bodies do where they touch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Between {
    /// They are one.
    #[default] Glued,
    /// One turns on the other around this axis through `o` and can do nothing else, like a hinge that has no play.
    Turns { o: P, axis: P },
    /// They press on each other. `grips` is the share of the pressure that friction holds; `tight`: where they overlap they are pressed into each other.
    Rubs { grips: f64, tight: bool },
}

/// A screw that is tightened. The part of its shank between `from` and `to`, counted from `o` along `z`, is made shorter until it pulls with `force`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screw { pub body: usize, pub o: P, pub z: P, pub from: f64, pub to: f64, /** N */ pub force: f64 }
impl Screw {
    /// How the shortening is spread along the shank: 1 in all, and nothing at its ends.
    pub fn share(&self, p: P) -> f64 {
        let (s, l) = (dot(sub(p, self.o), self.z) - self.from, self.to - self.from);
        if s <= 0.0 || s >= l { 0.0 } else { 2.0 / l * (std::f64::consts::PI * s / l).sin().powi(2) }
    }
    /// The stress that the shortening would leave if nothing moved, for a shank that gets `short` mm shorter.
    pub fn strained(&self, p: P, short: f64, lambda: f64, mu: f64) -> Stress {
        let e = -short * self.share(p);
        let z = self.z;
        std::array::from_fn(|k| { let (a, b) = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (0, 2)][k]; 2.0 * mu * e * z[a] * z[b] + if a == b { lambda * e } else { 0.0 } })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Open, Sticks, Slides }
/// One place where two bodies may touch.
#[derive(Clone, Debug)]
pub struct Meet {
    /// Which pair of bodies.
    pub touch: usize,
    pub bond: Bond, /** How far apart they are there before anything pushes, mm. */ pub gap: f64, pub grips: f64,
    pub state: State, /** Where along the face friction counts from, mm. */ slip: P, /** How stiffly friction holds now, and before it slides, N/mm³. */ holds: f64, firm: f64, eager: f64,
    /// What friction gives from the first to the second, N/mm², and what presses there.
    pub drag: P, pub press: f64,
    /// What would press there, less than nothing where it is open; how stiffly it is stopped, N/mm³.
    pub raw: f64, pub stops: f64,
    /// The friction is known from a larger piece.
    given: bool,
}
impl Meet {
    pub fn normal(&self) -> P { self.bond.a.1.normal }
    pub fn shut(&self) -> bool { self.state != State::Open }
    /// As something the sums can hold.
    pub fn bond(&self) -> Bond { let n = self.normal(); Bond { grip: if self.shut() { Grip::Slides } else { Grip::Free }, to: std::array::from_fn(|c| n[c] * self.gap + self.slip[c]), drags: if self.given || !self.shut() { 0.0 } else { self.holds }, ..self.bond.clone() } }
    /// Before the first try everything sticks.
    pub fn begin(&mut self, s: &System<3>) { self.stops = s.stops(&self.bond); if self.grips > 0.0 { self.firm = s.sticks(&self.bond); self.holds = self.firm; } }
    pub fn known(&self) -> bool { self.given }
    /// Firm, as it is for a small and quick swing. Counted from where it is now.
    pub fn firm(&self) -> Bond { Bond { grip: Grip::All, to: [0.0; 3], ..self.bond.clone() } }
    pub fn know(&mut self, drag: P) { (self.given, self.drag, self.state) = (true, drag, State::Slides);
 }
    /// What is reached is kept: from here on friction counts anew, beginning with what it holds now.
    pub fn settle(&mut self, s: &System<3>, x: &[[f64; 3]]) {
        if self.grips <= 0.0 { return; }
        let jump = s.carried(x, &self.bond(), Grip::Slides).1;
        self.slip = along(jump, self.normal());
        if self.shut() { for c in 0..3 { self.slip[c] -= self.drag[c] / self.firm; } }
        self.holds = self.firm;
    }
    /// Begins with what a neighbour in an earlier answer does.
    pub fn like(&mut self, o: &Meet) { (self.state, self.press, self.raw) = (o.state, o.press, o.raw); self.holds = self.firm * if o.firm > 0.0 { o.holds / o.firm } else { 1.0 }; if self.grips <= 0.0 && self.state == State::Sticks { self.state = State::Slides; } }
    /// What would press there for this movement.

    pub fn would(&self, s: &System<3>, x: &[[f64; 3]]) -> f64 { dot(s.carried(x, &self.bond(), Grip::Slides).0, self.normal()) }
    /// Looks whether the guess was right. Says how much force changed its mind, N. Places that press less than `calm` out of their way keep their mind.
    pub fn look(&mut self, s: &System<3>, x: &[[f64; 3]], calm: f64) -> f64 {
        let n = self.normal();
        let area = self.bond.a.1.area;
        let (t, jump) = s.carried(x, &self.bond(), Grip::Slides);
        let (press, was, shut) = (dot(t, n), self.press, self.shut());
        self.press = press.max(0.0);
        self.raw = press;
        let mut off = 0.0;
        if shut && press < -calm || !shut && press <= calm {
            if shut { off = was.max(-press) * area; }
            (self.state, self.drag) = (State::Open, [0.0; 3]);
            return off;
        }
        if !shut { off += press * area; self.state = State::Sticks; }
        if self.given { return off; }
        if self.grips <= 0.0 { self.state = State::Slides; return off; }
        // friction as a spring that gets softer until it gives just what the pressure allows
        let d = along(sub(jump, self.slip), n);
        let l = dot(d, d).sqrt();
        let most = self.grips * self.press;
        let (now, next) = (self.holds, if l * self.firm > most { self.state = State::Slides; most / l } else { self.state = State::Sticks; self.firm });
        // the same way again: take larger steps
        let step = (next / now).ln();
        self.eager = if step * self.eager > 0.0 { (self.eager.abs() * 1.3).min(3.0) } else { 1.0 }.copysign(step);
        self.holds = (now * (step * self.eager.abs()).exp()).clamp(self.firm * 1e-7, self.firm);
        self.drag = d.map(|v| v * now);
        off + (now - next).abs() * l * area
    }
}
fn along(v: P, n: P) -> P { let k = dot(v, n); std::array::from_fn(|c| v[c] - k * n[c]) }

/// A face drawn with many small pieces has far more places than its cells can tell apart: those close to each other become one.
pub(crate) fn fewer(mut all: Vec<Spot>) -> Vec<Spot> {
    const BITS: f64 = 5.0;
    let bin = |s: &Spot| (s.elem, s.at.map(|v| (v * BITS).floor() as i32), s.normal.map(|v| (v * 4.0).round() as i32));
    all.par_sort_by_key(bin);
    let cells: Vec<&[Spot]> = all.chunk_by(|a, b| a.elem == b.elem).collect();
    cells.into_par_iter().flat_map_iter(|l| if l.len() < 48 { l.to_vec() } else { l.chunk_by(|a, b| bin(a) == bin(b)).map(|l| {
        let area: f64 = l.iter().map(|s| s.area).sum();
        let mean = |f: &dyn Fn(&Spot) -> P| -> P { std::array::from_fn(|c| l.iter().map(|s| f(s)[c] * s.area).sum::<f64>() / area) };
        let (at, place, normal) = (mean(&|s| s.at), mean(&|s| s.place), unit(mean(&|s| s.normal)));
        // flat: the middle. Round: the middle would lie inside of the body, so the place next to it is taken
        if l.iter().all(|s| dot(s.normal, normal) > 1.0 - 1e-12) { return Spot { at, place, normal, area, ..l[0].clone() }; }
        let far = |s: &Spot| { let d = sub(s.place, place); dot(d, d) };
        Spot { area, normal, ..l.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap().clone() }
    }).collect() }).collect()
}
/// All places where the faces of one body are no further than `reach` from another body.
pub fn meets(solids: &[Solid], cells: &[Cells], touch: usize, t: &crate::strength::Touch) -> Vec<Meet> {
    let Between::Rubs { grips, tight } = t.how else { return vec![] };
    if cells[t.a].elems.is_empty() || cells[t.b].elems.is_empty() { return vec![]; }
    let near = Near::new(&solids[t.b].skin);
    let mut l: Vec<Meet> = fewer(cells[t.a].spots_of(&solids[t.a].skin, &t.faces, 3)).into_par_iter().filter_map(|mut s: Spot| {
        let (p, n, far) = near.nearest(s.place, t.reach.max(crate::NEAR))?;
        if dot(n, s.normal) > -0.5 { return None; }
        let mut gap = dot(sub(p, s.place), s.normal);
        if let Some((a, b)) = t.rounds {
            // the true circles, not the straight pieces they are drawn with
            let out = unit(along(sub(s.place, a.o), a.axis));
            let off = dot(along(sub(b.o, a.o), a.axis), out);
            s.normal = if a.hollow { out.map(|v| -v) } else { out };
            gap = if a.hollow { a.r - b.r - off } else { b.r + off - a.r };
        } else if far > crate::NEAR && gap <= 0.0 { return None; }
        let (e, at) = cells[t.b].find(p, s.normal.map(|v| -v));
        Some(Meet { touch, bond: Bond { a: (t.a as u32, s), b: Some((t.b as u32, e, at)), grip: Grip::All, to: [0.0; 3], gap: 0.0, drags: 0.0 }, gap, grips, state: State::Open, slip: [0.0; 3], holds: 0.0, firm: 0.0, eager: 1.0, drag: [0.0; 3], press: 0.0, raw: 0.0, stops: 1.0, given: false })
    }).collect();
    if !tight { for m in &mut l { m.gap = m.gap.max(0.0); } }
    // faces that lie on each other all over, but are drawn with straight pieces
    if t.rounds.is_none() && l.iter().all(|m| m.gap.abs() < crate::NEAR * 1.5) { for m in &mut l { m.gap = 0.0; } }
    for m in &mut l { if m.gap.abs() < 1e-5 { m.gap = 0.0; } }
    // to begin with everything sticks that touches, or what is nearest
    let least = l.iter().map(|m| m.gap).fold(f64::MAX, f64::min);
    for m in &mut l { if m.gap <= least + 1e-4 { m.state = if grips > 0.0 { State::Sticks } else { State::Slides }; } }
    l
}
/// What the two bodies of a pair do to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    /// N from the first body to the second, and what of it presses.
    pub force: P, pub presses: f64,
    /// N that friction could hold, and what it holds: what goes round in circles or against itself does not count.
    pub could: f64, pub holds: f64,
    /// mm² that touch now, and that did before anything pushed.
    pub area: f64, pub before: f64,
    /// N/mm²
    pub most: f64,
    /// How far the faces slid or opened at most, mm.
    pub slid: f64, pub opened: f64,
    /// All that still presses slides.
    pub slips: bool,
}
pub(crate) fn told(s: &System<3>, x: &[[f64; 3]], list: &[Meet], many: usize) -> Vec<Told> {
    let mut o = vec![Told { slips: true, ..Told::default() }; many];
    let mut drags = vec![[0.0; 3]; many];
    for m in list {
        let (t, n, a) = (&mut o[m.touch], m.normal(), m.bond.a.1.area);
        if m.gap <= 1e-4 { t.before += a; }
        let (c, jump) = s.carried(x, &m.bond(), Grip::Slides);
        if m.gap <= 1e-4 { t.opened = t.opened.max(m.gap - dot(jump, n)); }
        if !m.shut() { continue; }
        let p = dot(c, n);
        let pull = m.drag;
        for k in 0..3 { t.force[k] += a * (p * n[k] + pull[k]); }
        t.presses += p * a;
        t.most = t.most.max(p);
        t.could += m.grips * p * a;
        for k in 0..3 { drags[m.touch][k] += pull[k] * a; }
        t.area += a;
        let d = along(sub(jump, m.slip), n);
        if m.state == State::Slides { t.slid = t.slid.max(dot(d, d).sqrt()); } else { t.slips = false; }
    }
    for (t, d) in o.iter_mut().zip(&drags) { t.holds = dot(*d, *d).sqrt(); }
    for t in &mut o { if t.area == 0.0 || t.could == 0.0 { t.slips = false; } }
    o
}
/// A place on another body as one of its own, for what pushes there.
pub(crate) fn there(m: &Meet) -> Option<(u32, Spot)> { let (b, e, at) = m.bond.b?; let s = &m.bond.a.1; Some((b, Spot { elem: e, at, normal: s.normal.map(|v| -v), ..s.clone() })) }
