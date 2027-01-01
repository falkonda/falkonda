//! Lays two sides of a board on each other by their holes, and finds out how large the board is by rows of pins.

use crate::holes::Dot;
use crate::plane::{Plane, Spot};

/// Dots by place, to find what is near.
struct Near {
    cell: f64,
    all: std::collections::HashMap<(i64, i64), Vec<usize>>,
}

impl Near {
    fn new(p: &[Spot], cell: f64) -> Near {
        let mut all: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
        for (i, p) in p.iter().enumerate() {
            all.entry(((p.0 / cell).floor() as i64, (p.1 / cell).floor() as i64)).or_default().push(i);
        }
        Near { cell, all }
    }

    fn nearest(&self, p: &[Spot], q: Spot, within: f64, good: impl Fn(usize) -> bool) -> Option<(usize, f64)> {
        let (x, y) = ((q.0 / self.cell).floor() as i64, (q.1 / self.cell).floor() as i64);
        let n = (within / self.cell).ceil() as i64;
        let mut best: Option<(usize, f64)> = None;
        for j in y - n..=y + n {
            for i in x - n..=x + n {
                for k in self.all.get(&(i, j)).into_iter().flatten().filter(|k| good(**k)) {
                    let d = (p[*k].0 - q.0).hypot(p[*k].1 - q.1);
                    if d <= within && best.is_none_or(|b| d < b.1) {
                        best = Some((*k, d));
                    }
                }
            }
        }
        best
    }
}

/// How the back lies on the front.
#[derive(Clone, Debug)]
pub struct Match {
    /// From the back's picture, seen through the board, to the front's.
    pub plane: Plane,
    /// Dots of the front with those of the back.
    pub pairs: Vec<(usize, usize)>,
    /// How far pairs are apart, in points.
    pub off: f64,
    /// Share of the holes that were found on both sides.
    pub share: f64,
    /// Quarter turns that the back was taken.
    pub quarters: u32,
}

/// Both pictures are straightened and about equally large; the back is mirrored already. It can still lie with
/// any of its sides up, as nobody knows how the board was turned over.
pub fn sides(front: &[Dot], back: &[Dot], size: (f64, f64), back_size: (f64, f64), per_mm: f64) -> Option<Match> {
    let good = |d: &&Dot| d.sure > 0.3;
    let a: Vec<Spot> = front.iter().map(|d| (d.x, d.y)).collect();
    let b: Vec<Spot> = back.iter().map(|d| (d.x, d.y)).collect();
    let count = front.iter().filter(good).count().min(back.iter().filter(good).count());
    if count < 4 {
        return None;
    }
    let ratio = (size.0 / size.1) / (back_size.0 / back_size.1);
    let near = Near::new(&a, per_mm);
    let alike = |i: usize, j: usize| {
        let (p, q) = (front[i].r, back[j].r);
        front[i].in_pad == back[j].in_pad && p.max(q) < p.min(q) * 2.0
    };
    let pairs_of = |plane: &Plane, within: f64| {
        let mut out: Vec<(usize, usize, f64)> = Vec::new();
        for (j, q) in b.iter().enumerate() {
            if let Some((i, d)) = near.nearest(&a, plane.at(*q), within, |i| alike(i, j)) {
                out.push((i, j, d));
            }
        }
        out.sort_by(|x, y| x.2.total_cmp(&y.2));
        let mut used = vec![false; a.len()];
        out.retain(|(i, ..)| !std::mem::replace(&mut used[*i], true));
        out
    };
    let mut best: Option<Match> = None;
    for quarters in 0..4 {
        let odd = quarters % 2 == 1;
        let fits = if odd { (size.0 / size.1) * (back_size.0 / back_size.1) } else { ratio };
        if !(0.8..1.25).contains(&fits) {
            continue;
        }
        let (w, h) = back_size;
        let from = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let (w, h) = size;
        let to = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let q = quarters as usize;
        let Some(mut plane) = Plane::corners(from, [to[q], to[(1 + q) % 4], to[(2 + q) % 4], to[(3 + q) % 4]]) else { continue };
        // The corners are off by a little; the shift that brings most holes together comes first.
        let mut shift = (0, (0.0, 0.0));
        for i in -6..=6 {
            for j in -6..=6 {
                let by = (f64::from(i) * per_mm * 0.3, f64::from(j) * per_mm * 0.3);
                let n = pairs_of(&plane.then(&Plane::moved(by.0, by.1)), per_mm * 0.28).len() * 100 - (i * i + j * j) as usize;
                if n > shift.0 {
                    shift = (n, by);
                }
            }
        }
        plane = plane.then(&Plane::moved(shift.1.0, shift.1.1));
        let mut within = per_mm * 0.7;
        for round in 0..12 {
            let p = pairs_of(&plane, within);
            let all: Vec<(Spot, Spot, f64)> = p.iter().map(|(i, j, d)| (b[*j], a[*i], 1.0 / (1.0 + (d / (within * 0.4)).powi(2)))).collect();
            let fitted = if p.len() >= 8 && round > 1 { Plane::fit(&all) } else { Plane::fit_flat(&all) };
            let Some(next) = fitted else { break };
            plane = next;
            within = (within * 0.8).max(per_mm * 0.15);
        }
        let p = pairs_of(&plane, per_mm * 0.2);
        let off = p.iter().map(|p| p.2).sum::<f64>() / p.len().max(1) as f64;
        let found = Match { plane, share: p.len() as f64 / count as f64, pairs: p.iter().map(|p| (p.0, p.1)).collect(), off, quarters };
        if best.as_ref().is_none_or(|b| found.pairs.len() > b.pairs.len()) {
            best = Some(found);
        }
    }
    best.filter(|m| m.pairs.len() >= 4)
}

/// The distance that most often lies between neighbours in rows, in points, and how many neighbours have it.
pub fn pitch(dots: &[Dot]) -> Option<(f64, usize)> {
    let p: Vec<&Dot> = dots.iter().filter(|d| d.in_pad && d.sure > 0.4).collect();
    let mut all: Vec<f64> = Vec::new();
    for (i, a) in p.iter().enumerate() {
        let near = p.iter().enumerate().filter(|(j, b)| *j != i && (a.r / b.r - 1.0).abs() < 0.35);
        let d = near.map(|(_, b)| ((b.x - a.x).abs(), (b.y - a.y).abs())).filter(|d| d.0.min(d.1) < d.0.max(d.1) * 0.06).map(|d| d.0.hypot(d.1));
        all.extend(d.min_by(f64::total_cmp));
    }
    all.sort_by(f64::total_cmp);
    let mut best = (0, 0.0);
    for (i, a) in all.iter().enumerate() {
        let n = all[i..].iter().take_while(|b| **b < a * 1.05).count();
        if n > best.0 {
            best = (n, all[i..i + n].iter().sum::<f64>() / n as f64);
        }
    }
    (best.0 >= 4).then_some((best.1, best.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(x: f64, y: f64) -> Dot {
        Dot { x, y, r: 10.0, in_pad: true, sure: 1.0 }
    }

    #[test]
    fn the_back_is_turned_and_laid_on_the_front() {
        let front: Vec<Dot> = (0..40u32).map(|i| dot(60.0 + f64::from(i * 7919 % 900), 50.0 + f64::from(i * 104_729 % 560))).collect();
        // Turned by half, a little leaning, with one hole missing and one too many.
        let there = Plane::turned(180.0).then(&Plane::moved(1004.0, 655.0)).then(&Plane([1.0, 0.004, 0.0, -0.003, 1.01, 0.0, 1e-6, 0.0, 1.0]));
        let mut back: Vec<Dot> = front.iter().skip(1).map(|d| there.at((d.x, d.y))).map(|p| dot(p.0, p.1)).collect();
        back.push(dot(500.0, 333.0));
        let m = sides(&front, &back, (1000.0, 650.0), (1000.0, 655.0), 20.0).unwrap();
        assert_eq!(m.quarters, 2);
        assert!(m.pairs.len() >= 38, "{}", m.pairs.len());
        assert!(m.pairs.iter().all(|(i, j)| *i == j + 1));
        assert!(m.off < 0.5, "{}", m.off);
    }

    #[test]
    fn rows_tell_their_pitch() {
        let mut all: Vec<Dot> = (0..10).map(|i| dot(100.0 + 50.8 * f64::from(i), 90.0)).collect();
        all.extend([dot(400.0, 300.0), dot(520.0, 300.0), dot(100.0, 400.0)]);
        let (p, n) = pitch(&all).unwrap();
        assert!((p - 50.8).abs() < 0.1 && n == 10);
    }
}
