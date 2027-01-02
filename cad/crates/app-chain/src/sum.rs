//! A chain of sizes and what it adds up to.

use crate::law::Law;

/// How a size is spread within its tolerance when many are made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    /// Like a bell in the middle of its tolerance. `cp` tells how well the maker does it: with 1 the tolerance is as wide as six standard
    /// deviations, and 3 of 1,000 lie outside of it.
    Bell { cp: f64 },
    /// Anything that is allowed is as likely.
    Even,
    /// Even in the middle, and less and less often over the last part at each side: `top` is how much of the width is even.
    Sloped { top: f64 },
}
impl Default for Spread { fn default() -> Self { Self::Bell { cp: 1.0 } } }
impl Spread {
    /// The standard deviation for a tolerance of ±`t`.
    pub fn sigma(self, t: f64) -> f64 { match self { Self::Bell { cp } => t / (3.0 * cp), Self::Even => t / 3f64.sqrt(), Self::Sloped { top } => t * ((1.0 + top * top) / 6.0).sqrt() } }
}

/// One size of one part.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// As it is on the drawing.
    pub size: f64,
    /// The largest and the smallest it may be, as differences.
    pub up: f64,
    pub lo: f64,
    /// By how much the gap grows when it grows by one.
    pub slope: f64,
    pub spread: Spread,
    /// Sizes with the same number are the same one of equal parts: they have one tolerance, and each part is off by itself.
    pub same: usize,
    /// It can't be made tighter: it is bought.
    pub fixed: bool,
    /// How dear it is to make compared to others with the same tolerance: a hole more than a shaft.
    pub dear: f64,
}
impl Link {
    pub fn new(size: f64, up: f64, lo: f64, slope: f64) -> Self { Self { size, up: up.max(lo), lo: lo.min(up), slope, spread: Spread::default(), same: usize::MAX, fixed: false, dear: 1.0 } }
    /// As much up as down.
    pub fn both(size: f64, t: f64, slope: f64) -> Self { Self::new(size, t.abs(), -t.abs(), slope) }
    pub fn spread(mut self, s: Spread) -> Self { self.spread = s; self }
    /// The middle of what is allowed.
    pub fn mid(&self) -> f64 { self.size + 0.5 * (self.up + self.lo) }
    /// Half of its width.
    pub fn half(&self) -> f64 { 0.5 * (self.up - self.lo) }
    /// How much of the gap it takes.
    pub fn takes(&self) -> f64 { self.slope.abs() * self.half() }
    pub fn sigma(&self) -> f64 { self.slope.abs() * self.spread.sigma(self.half()) }
}

/// Where a pin lies in a hole that is wider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lies { /** Anywhere. */ #[default] Any, /** In the middle. */ Middle, /** Against the side that makes the gap larger. */ Wide, /** Against the side that makes it smaller. */ Tight }

/// A pin in a hole, or something between two walls: it can be pushed from one side to the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    /// Both diameters. Their `slope` does not count.
    pub hole: Link,
    pub pin: Link,
    /// By how much the gap changes when the pin moves by one.
    pub slope: f64,
    pub lies: Lies,
}
impl Play {
    /// How far the pin gets from the middle: on average, at most and at least. Below zero it does not go in.
    pub fn room(&self) -> (f64, f64, f64) {
        let c = |h: f64, p: f64| 0.5 * (h - p);
        (c(self.hole.mid(), self.pin.mid()), c(self.hole.size + self.hole.up, self.pin.size + self.pin.lo), c(self.hole.size + self.hole.lo, self.pin.size + self.pin.up))
    }
    /// One standard deviation of that room.
    fn bell(&self) -> f64 { 0.5 * self.hole.spread.sigma(self.hole.half()).hypot(self.pin.spread.sigma(self.pin.half())) }
    /// How many of one pin do not go into their hole.
    pub fn jams(&self) -> f64 { let (m, _, _) = self.room(); let s = self.bell(); if s > 0.0 { crate::law::below(-m / s) } else if m < 0.0 { 1.0 } else { 0.0 } }
    /// Which way it is pushed: +1 or −1 for the side that opens the gap. None for anywhere.
    fn push(&self) -> Option<f64> { match self.lies { Lies::Any => None, Lies::Middle => Some(0.0), Lies::Wide => Some(1.0), Lies::Tight => Some(-1.0) } }
}

/// What the gap has to be. None: any.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want { pub min: Option<f64>, pub max: Option<f64> }
impl Want { pub fn holds(&self, lo: f64, hi: f64) -> bool { self.min.is_none_or(|m| lo >= m - 1e-9) && self.max.is_none_or(|m| hi <= m + 1e-9) } }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chain {
    /// The gap with all sizes as they are on the drawing.
    pub gap: f64,
    pub links: Vec<Link>,
    pub plays: Vec<Play>,
    /// The gap is the room of a pin in its hole, and it runs out at either side: both count, and they are alike.
    pub sides: bool,
    /// The true ends, where they were worked out with joints that turn. Only good for the tolerances they were worked out for.
    pub bent: Option<Bent>,
}
/// What comes out where the gap does not follow the sizes evenly.
#[derive(Clone, Debug, PartialEq)]
pub struct Bent { pub lo: f64, pub hi: f64, /** What many tries gave, in order. Empty where the gap follows the sizes nearly evenly. */ pub tries: std::sync::Arc<Vec<f64>> }

impl Chain {
    /// Sizes that are added up. `gap` is worked out from them.
    pub fn of(links: Vec<Link>) -> Self { Self { gap: links.iter().map(|l| l.size * l.slope).sum(), links, ..Self::default() } }

    /// The middle of what can come out. Sizes that may only be larger or only be smaller move it away from [`Chain::gap`].
    pub fn mid(&self) -> f64 { self.gap + self.links.iter().map(|l| l.slope * 0.5 * (l.up + l.lo)).sum::<f64>() + self.plays.iter().filter_map(|p| p.push().map(|s| s * p.slope.abs() * p.room().0.max(0.0))).sum::<f64>() }
    /// The smallest and the largest gap there can be while every size keeps its tolerance.
    pub fn worst(&self) -> (f64, f64) {
        if let Some(b) = &self.bent { return (b.lo, b.hi); }
        let flat = self.gap + self.links.iter().map(|l| l.slope * 0.5 * (l.up + l.lo)).sum::<f64>();
        let t: f64 = self.links.iter().map(Link::takes).sum();
        let (mut lo, mut hi) = (flat - t, flat + t);
        for p in &self.plays {
            let (_, most, least) = p.room();
            let (most, least, k) = (most.max(0.0), least.max(0.0), p.slope.abs());
            match p.push() { None => { lo -= k * most; hi += k * most; } Some(s) if s > 0.0 => { lo += k * least; hi += k * most; } Some(s) if s < 0.0 => { lo -= k * most; hi -= k * least; } _ => {} }
        }
        (lo, hi)
    }
    fn law(&self) -> Law {
        let (mut var, mut boxes, mut plays) = (0.0, vec![], vec![]);
        for l in &self.links {
            let t = l.takes();
            if t <= 0.0 { continue; }
            match l.spread { Spread::Bell { .. } => var += l.sigma().powi(2), Spread::Even => boxes.push(t), Spread::Sloped { top } => boxes.extend([0.5 * t * (1.0 + top), 0.5 * t * (1.0 - top)]) }
        }
        for p in &self.plays {
            let k = p.slope.abs();
            match p.push() { None => plays.push((k * p.room().0, k * p.bell())), Some(s) => var += (s * k * p.bell()).powi(2) }
        }
        Law::new(self.mid(), var.sqrt(), &boxes, &plays)
    }
    /// One standard deviation of the gap.
    pub fn sigma(&self) -> f64 { self.parts().iter().sum::<f64>().sqrt() }
    /// What each size and then each play adds to the square of [`Chain::sigma`].
    fn parts(&self) -> Vec<f64> {
        self.links.iter().map(|l| l.sigma().powi(2)).chain(self.plays.iter().map(|p| { let (k, m, s) = (p.slope.abs(), p.room().0.max(0.0), p.bell()); match p.push() { None => k * k * (m * m + s * s) / 3.0, Some(d) => (d * k * s).powi(2) } })).collect()
    }
    /// The root of the sum of squares, as books have it: three standard deviations around the middle.
    pub fn rss(&self) -> (f64, f64) { let (m, s) = (self.mid(), 3.0 * self.sigma()); (m - s, m + s) }
    /// Between which two all but 3 of 1,000 lie. With bells alone that is [`Chain::rss`].
    pub fn usual(&self) -> (f64, f64) {
        const OUT: f64 = 1.349_898_031_630_094_6e-3;
        if let Some(b) = &self.bent { let n = b.tries.len(); if n > 0 { let i = ((n as f64 * OUT) as usize).min(n - 1); return (b.tries[i], b.tries[n - 1 - i]); } }
        let l = self.law();
        let (lo, hi) = (l.at(OUT), l.mid + (l.mid - l.at(OUT)));
        // nothing that keeps its tolerance comes further than the worst of them; bells are not cut off there, as their tails are true
        (lo, hi)
    }
    /// How many of one do not fit.
    pub fn fails(&self, w: Want) -> f64 { let (a, b) = self.fails_by(w); (a + b).min(1.0) }
    /// The same by what is wrong: too small, too large.
    pub fn fails_by(&self, w: Want) -> (f64, f64) {
        if let Some(b) = &self.bent && !b.tries.is_empty() {
            let n = b.tries.len() as f64;
            return (w.min.map_or(0.0, |m| b.tries.partition_point(|v| *v < m) as f64 / n), w.max.map_or(0.0, |m| (b.tries.len() - b.tries.partition_point(|v| *v <= m)) as f64 / n));
        }
        let l = self.law();
        let k = if self.sides { 2.0 } else { 1.0 };
        (w.min.map_or(0.0, |m| (k * l.below(m)).min(1.0)), w.max.map_or(0.0, |m| l.above(m)))
    }
    /// How close the gaps lie around a place, for a curve of it.
    pub fn curve(&self, n: usize) -> Vec<(f64, f64)> {
        let (a, b) = self.usual();
        let (w, s) = (self.worst(), 0.35 * (b - a).max(1e-9));
        let (lo, hi) = (w.0.min(a).max(a - s), w.1.max(b).min(b + s));
        let step = (hi - lo) / n.max(1) as f64;
        if let Some(t) = self.bent.as_ref().map(|b| &b.tries).filter(|t| !t.is_empty()) { return (0..n).map(|i| { let x = lo + step * (i as f64 + 0.5); let c = |y: f64| t.partition_point(|v| *v < y) as f64; (x, (c(x + 1.5 * step) - c(x - 1.5 * step)) / (3.0 * step * t.len() as f64)) }).collect(); }
        let l = self.law();
        (0..n).map(|i| { let x = lo + step * (i as f64 + 0.5); (x, l.density(x, step)) }).collect()
    }
    /// How much each size matters, and then each play: all of them together are 1. `worst` by how far it moves the ends, else by how much it
    /// spreads what comes out.
    pub fn shares(&self, worst: bool) -> Vec<f64> {
        let l: Vec<f64> = if worst { self.links.iter().map(Link::takes).chain(self.plays.iter().map(|p| { let (_, most, least) = p.room(); let k = p.slope.abs(); match p.lies { Lies::Any => k * most.max(0.0), Lies::Middle => 0.0, _ => 0.5 * k * (most.max(0.0) - least.max(0.0)) } })).collect() } else { self.parts() };
        let all: f64 = l.iter().sum();
        l.iter().map(|v| if all > 0.0 { v / all } else { 0.0 }).collect()
    }
    /// Whether it fits: always if `worst`, else for all but `out` of one.
    pub fn fits(&self, w: Want, rule: Rule) -> bool { match rule { Rule::Always => { let (lo, hi) = self.worst(); w.holds(lo, hi) } Rule::But(out) => self.fails(w) <= out } }
}
/// What counts as fitting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule { /** Every single one, whatever comes together. */ Always, /** All but this share. */ But(f64) }
