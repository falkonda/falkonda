//! What to do when it does not fit: first another size, which costs nothing, then the cheapest tighter tolerances.
//!
//! What a tolerance costs follows A. Armillotta, "Selection of parameters in cost-tolerance functions" (Int. J. Adv. Manuf. Technol., 2020):
//! he put the data of four sources together and found the cost to grow with (D^(1/3) / T)^0.55. So halving a tolerance costs 1.46 times as
//! much. It is a comparison between sizes and no price.

use crate::sum::{Chain, Link, Rule, Want};

/// What it costs to keep a size of `d` within a width of `t`, compared to others.
pub fn cost(d: f64, t: f64) -> f64 { (d.abs().max(1.0).cbrt() / t.max(1e-6)).powf(0.55) }
/// Which grade of ISO 286 a width of `t` is at a size of `d`, also between them: 7.0 for IT7.
pub fn grade(d: f64, t: f64) -> f64 { let d = d.abs().max(1.0); let i = (0.45 * d.cbrt() + 0.001 * d) / 1000.0; 6.0 + 5.0 * (t / (10.0 * i)).max(1e-9).log10() }

/// The next finer number somebody would write on a drawing.
pub fn rounded(t: f64) -> f64 {
    let e = 10f64.powf(t.log10().floor());
    [9.999, 8.0, 6.0, 5.0, 4.0, 3.0, 2.5, 2.0, 1.5, 1.2, 1.0].into_iter().map(|m| if m > 9.0 { 10.0 * e } else { m * e }).find(|v| *v <= t * (1.0 + 1e-9)).map_or(t, |v| (v * 1e6).round() / 1e6)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tighter { /** Which size: its [`Link::same`]. */ pub same: usize, pub up: f64, pub lo: f64, /** How many times as dear this size gets. */ pub times: f64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Mend {
    pub tighter: Vec<Tighter>,
    /// The chain with them.
    pub chain: Chain,
    /// By so much the gap itself should be another one, so that what comes out lies in the middle of what is wanted. A size is changed for
    /// that and nothing gets dearer.
    pub shift: f64,
    /// That alone would do.
    pub shift_does: bool,
    /// Even the tightest tolerances that are usual do not do.
    pub fails: bool,
}

/// Finer than this nobody makes it without grinding and measuring each one: IT6 for what is round, IT7 for lengths.
const FINEST: f64 = 6.0;
const LEVELS: usize = 12;

/// One size that can be tightened, wherever it stands in the chain.
struct Pick { same: usize, like: Link, /** Width, cost of it, what it adds to the cost. */ ways: Vec<(f64, f64)> }

fn each(c: &mut Chain, mut f: impl FnMut(&mut Link)) { for l in &mut c.links { f(l); } for p in &mut c.plays { f(&mut p.hole); f(&mut p.pin); } }
/// A tolerance of another width, at the same side of the size.
fn narrowed(l: &Link, w: f64) -> (f64, f64) {
    let r = |v: f64| (v * 1e6).round() / 1e6;
    let (up, lo) = (l.up, l.lo);
    if lo >= 0.0 { (r(lo + w), lo) } else if up <= 0.0 { (up, r(up - w)) } else { let k = w / (up - lo); (r(up * k), r(lo * k)) }
}
fn with(c: &Chain, set: &[(usize, f64, f64)]) -> Chain {
    let mut n = c.clone();
    n.bent = None;
    each(&mut n, |l| if let Some(s) = set.iter().find(|s| s.0 == l.same) { (l.up, l.lo) = (s.1, s.2); });
    n
}

impl Chain {
    /// How far the gap should be moved so that it lies in the middle of what is wanted. Zero where it only has to be above or below something
    /// and is.
    fn off(&self, w: Want, rule: Rule) -> f64 {
        let (lo, hi) = match rule { Rule::Always => self.worst(), Rule::But(_) => self.usual() };
        match (w.min, w.max) { (Some(a), Some(b)) => 0.5 * (a + b) - 0.5 * (lo + hi), (Some(a), None) => (a - lo).max(0.0), (None, Some(b)) => (b - hi).min(0.0), _ => 0.0 }
    }
    /// The cheapest tighter tolerances with which it fits. None if it fits as it is. `check` looks again with joints that turn and gives the
    /// chain as it truly is; for sizes in a row it gives back what it gets.
    pub fn mend(&self, want: Want, rule: Rule, check: &dyn Fn(Chain) -> Chain) -> Option<Mend> {
        if self.fits(want, rule) { return None; }
        let shift = self.off(want, rule);
        let shift_does = { let mut c = self.clone(); c.gap += shift; if let Some(b) = &mut c.bent { b.lo += shift; b.hi += shift; b.tries = std::sync::Arc::new(b.tries.iter().map(|v| v + shift).collect()); } c.fits(want, rule) };
        let mut picks: Vec<Pick> = vec![];
        let mut seen = self.clone();
        each(&mut seen, |l| {
            if l.fixed || l.half() <= 0.0 || picks.iter().any(|p| p.same == l.same) { return; }
            let w = 2.0 * l.half();
            let was = l.dear * cost(l.size, w);
            let sides = if l.up > 0.0 && l.lo < 0.0 { 2.0 } else { 1.0 };
            let mut ways = vec![(w, 0.0)];
            let mut at = w / sides;
            while ways.len() < LEVELS { at = rounded(at * 0.999); let n = at * sides; if grade(l.size, n) < FINEST - 1e-9 || n < 0.002 { break; } ways.push((n, l.dear * cost(l.size, n) - was)); }
            picks.push(Pick { same: l.same, like: l.clone(), ways });
        });
        let set = |at: &[usize]| -> Vec<(usize, f64, f64)> { picks.iter().zip(at).filter(|(_, i)| **i > 0).map(|(p, i)| { let (up, lo) = narrowed(&p.like, p.ways[*i].0); (p.same, up, lo) }).collect() };
        let does = |at: &[usize]| { let c = with(self, &set(at)); c.fits(want, rule) && (self.bent.is_none() || check(c).fits(want, rule)) };
        let dear = |at: &[usize]| picks.iter().zip(at).map(|(p, i)| p.ways[*i].1).sum::<f64>();
        let most: Vec<usize> = picks.iter().map(|p| p.ways.len() - 1).collect();
        let fails = !does(&most);
        let best = if fails { most.clone() } else { cheapest(&picks, &most, &does, &dear) };
        let tighter: Vec<Tighter> = set(&best).into_iter().map(|(same, up, lo)| { let p = picks.iter().find(|p| p.same == same).unwrap_or(&picks[0]); let (w, n) = (2.0 * p.like.half(), up - lo); Tighter { same, up, lo, times: cost(p.like.size, n) / cost(p.like.size, w) } }).collect();
        let c = with(self, &set(&best));
        let chain = if self.bent.is_some() { check(c) } else { c };
        Some(Mend { tighter, chain, shift, shift_does, fails })
    }
}

/// Goes through all that can be cheaper than the best known. First a good answer by taking always the step that buys most, then every size that
/// is not needed goes back, then all others are tried as long as they could still be cheaper.
fn cheapest(picks: &[Pick], most: &[usize], does: &dyn Fn(&[usize]) -> bool, dear: &dyn Fn(&[usize]) -> f64) -> Vec<usize> {
    let n = picks.len();
    let mut best = most.to_vec();
    let back = |at: &mut Vec<usize>| loop {
        let mut won: Option<(f64, usize)> = None;
        for i in 0..n { if at[i] == 0 { continue; } at[i] -= 1; if does(at) { let c = dear(at); if won.is_none_or(|w| c < w.0) { won = Some((c, i)); } } at[i] += 1; }
        match won { Some((_, i)) => at[i] -= 1, None => break }
    };
    back(&mut best);
    // one size alone is what somebody wants to hear, if it is not dearer
    for i in 0..n { let mut at = vec![0; n]; at[i] = most[i]; if does(&at) { back(&mut at); if dear(&at) <= dear(&best) + 1e-12 { best = at; } } }
    // all others: a size after the other, and what is left takes the tightest to see whether it can still do
    let mut tries = 20_000usize;
    fn go(i: usize, at: &mut Vec<usize>, best: &mut Vec<usize>, tries: &mut usize, most: &[usize], does: &dyn Fn(&[usize]) -> bool, dear: &dyn Fn(&[usize]) -> f64) {
        if *tries == 0 { return; }
        let n = at.len();
        let so_far: f64 = { let mut a = at.clone(); a[i..].fill(0); dear(&a) };
        if so_far >= dear(best) - 1e-12 { return; }
        *tries -= 1;
        { let mut a = at.clone(); a[i..].copy_from_slice(&most[i..]); if !does(&a) { return; } }
        { let mut a = at.clone(); a[i..].fill(0); if does(&a) { *best = a; return; } }
        if i == n { return; }
        for k in 0..=most[i] { at[i] = k; go(i + 1, at, best, tries, most, does, dear); }
        at[i] = 0;
    }
    go(0, &mut vec![0; n], &mut best, &mut tries, most, does, dear);
    best
}
