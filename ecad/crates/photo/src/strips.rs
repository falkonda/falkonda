//! Straight pieces of tracks, and of the gaps between tracks: two edges that face each other, for a while.

use crate::pic::{Gray, Mask};
use rayon::prelude::*;

/// From one edge straight across to the other.
#[derive(Clone, Copy, Debug)]
struct Across {
    x: f64,
    y: f64,
    /// Along the strip.
    way: (f64, f64),
    wide: f64,
}

/// A straight strip. Where nothing could be seen in between, `hidden` has it: from, to, along the way from `a`.
#[derive(Clone, Debug)]
pub struct Strip {
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub wide: f64,
    pub hidden: Vec<(f64, f64)>,
    /// How much of it was really seen.
    pub seen: f64,
}

impl Strip {
    pub fn long(&self) -> f64 {
        (self.b.0 - self.a.0).hypot(self.b.1 - self.a.1)
    }

    pub fn way(&self) -> (f64, f64) {
        let l = self.long().max(1e-9);
        ((self.b.0 - self.a.0) / l, (self.b.1 - self.a.1) / l)
    }

    pub fn at(&self, t: f64) -> (f64, f64) {
        let d = self.way();
        (self.a.0 + d.0 * t, self.a.1 + d.1 * t)
    }
}

pub struct Scene<'a> {
    /// From 0, bare, to 1, copper.
    pub copper: &'a Gray,
    /// Seen for sure.
    pub clear: &'a Mask,
    /// Bare metal: copper, but no strip.
    pub metal: &'a Mask,
    pub per_mm: f64,
}

impl Scene<'_> {
    fn index(&self, x: f64, y: f64) -> Option<usize> {
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.copper.w && (y as usize) < self.copper.h).then(|| y as usize * self.copper.w + x as usize)
    }

    /// Is this surely of the other kind?
    pub fn is_other(&self, x: f64, y: f64, is_copper: bool) -> bool {
        self.index(x, y).is_none_or(|i| (self.clear.v[i] && (self.copper.v[i] > 0.5) != is_copper) || (self.metal.v[i] && !is_copper))
    }

    /// Is this surely of that kind?
    pub fn is_same(&self, x: f64, y: f64, is_copper: bool) -> bool {
        self.index(x, y).is_some_and(|i| (self.clear.v[i] && (self.copper.v[i] > 0.5) == is_copper) || (self.metal.v[i] && is_copper))
    }

    /// Between the points around, 1 is the kind that is looked for.
    fn value(&self, x: f64, y: f64, is_copper: bool) -> Option<f64> {
        let (x, y) = (x - 0.5, y - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let (fx, fy) = (x - i, y - j);
        let mut sum = 0.0;
        for (a, b, w) in [(0.0, 0.0, (1.0 - fx) * (1.0 - fy)), (1.0, 0.0, fx * (1.0 - fy)), (0.0, 1.0, (1.0 - fx) * fy), (1.0, 1.0, fx * fy)] {
            let n = self.index(i + a, j + b)?;
            if !self.clear.v[n] {
                return None;
            }
            sum += w * f64::from(self.copper.v[n]);
        }
        Some(if is_copper { sum } else { 1.0 - sum })
    }

    /// Where it goes up fastest.
    fn slope(&self, x: f64, y: f64, is_copper: bool) -> Option<(f64, f64)> {
        let (mut gx, mut gy) = (0.0, 0.0);
        for k in 0..8 {
            let (sin, cos) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos();
            let v = self.value(x + cos * 1.7, y + sin * 1.7, is_copper)?;
            gx += v * cos;
            gy += v * sin;
        }
        let much = gx.hypot(gy);
        (much > 0.25).then(|| (gx / much, gy / much))
    }

    fn across(&self, x: f64, y: f64, is_copper: bool) -> Option<Across> {
        let (nx, ny) = self.slope(x, y, is_copper)?;
        // Back to where it is a half.
        let mut t0 = None;
        let mut last = self.value(x - nx * 1.5, y - ny * 1.5, is_copper)?;
        for k in 1..=12 {
            let t = -1.5 + 0.25 * f64::from(k);
            let v = self.value(x + nx * t, y + ny * t, is_copper)?;
            if last < 0.5 && v >= 0.5 {
                t0 = Some(t - 0.25 * (v - 0.5) / (v - last));
                break;
            }
            last = v;
        }
        let t0 = t0?;
        let most = self.per_mm * 2.2;
        let (mut t, mut last) = (t0 + 1.0, 1.0);
        loop {
            let v = self.value(x + nx * t, y + ny * t, is_copper)?;
            if v < 0.5 {
                let t1 = t - 0.5 * (0.5 - v) / (last - v).max(1e-6);
                let (mx, my) = self.slope(x + nx * t1, y + ny * t1, is_copper)?;
                let wide = t1 - t0;
                if -(mx * nx + my * ny) < 0.96 || wide < self.per_mm * 0.06 {
                    return None;
                }
                let mid = (t0 + t1) / 2.0;
                let (ax, ay) = (nx - mx, ny - my);
                let much = ax.hypot(ay);
                return Some(Across { x: x + nx * mid, y: y + ny * mid, way: (-ay / much, ax / much), wide });
            }
            last = v;
            t += 0.5;
            if t - t0 > most {
                return None;
            }
        }
    }

    /// Is nothing of the other kind seen on the way?
    pub fn is_open(&self, a: (f64, f64), b: (f64, f64), is_copper: bool) -> bool {
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let n = long.ceil().max(1.0) as usize;
        (0..=n).filter(|k| {
            let t = *k as f64 / n as f64;
            self.is_other(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, is_copper)
        }).count() < 2
    }
}

/// All straight strips of copper, or of what lies between it.
pub fn find(scene: &Scene, is_copper: bool) -> Vec<Strip> {
    let (w, h, per_mm) = (scene.copper.w, scene.copper.h, scene.per_mm);
    let kind = |i: usize| scene.clear.v[i] && (scene.copper.v[i] > 0.5) == is_copper;
    let mut all: Vec<Across> = (w..w * (h - 1))
        .into_par_iter()
        .filter(|i| i % w > 0 && i % w + 1 < w && kind(*i) && [i - 1, i + 1, i - w, i + w].iter().any(|n| scene.clear.v[*n] && !kind(*n)))
        .filter_map(|i| scene.across((i % w) as f64 + 0.5, (i / w) as f64 + 0.5, is_copper))
        .collect();
    // The narrow ones are surely tracks, so they begin.
    all.sort_by(|a, b| a.wide.total_cmp(&b.wide));
    let cell = (per_mm * 0.2).max(4.0);
    let (cw, ch) = ((w as f64 / cell) as usize + 1, (h as f64 / cell) as usize + 1);
    let mut grid: Vec<Vec<u32>> = vec![Vec::new(); cw * ch];
    for (n, a) in all.iter().enumerate() {
        grid[(a.y / cell) as usize * cw + (a.x / cell) as usize].push(n as u32);
    }
    let mut used = vec![false; all.len()];
    let mut out = Vec::new();
    // Those in the middle of the sorted ones would do as well, each is tried once.
    for seed in 0..all.len() {
        if used[seed] {
            continue;
        }
        let s = all[seed];
        let (mut px, mut py, mut way, mut wide) = (s.x, s.y, s.way, s.wide);
        let mut taken: Vec<u32> = vec![seed as u32];
        // From seed on to both sides: what was reached there.
        let mut reach = [0.0f64, 0.0];
        let mut gaps: Vec<(f64, f64)> = Vec::new();
        for (side, sign) in [1.0, -1.0].into_iter().enumerate() {
            let mut t = 0.0;
            loop {
                // The nearest one ahead that lies on the line.
                let mut best: Option<(f64, u32)> = None;
                let (dx, dy) = (way.0 * sign, way.1 * sign);
                let far = per_mm * 2.6;
                let mut k = 0.0;
                while k < far + cell {
                    let (x, y) = (px + dx * (t + k), py + dy * (t + k));
                    if k > cell && best.is_some_and(|b| b.0 < t + k - cell) {
                        break;
                    }
                    // Nothing else may lie in between.
                    if k > 0.0 && scene.is_other(x, y, is_copper) && scene.is_other(x + dx, y + dy, is_copper) {
                        break;
                    }
                    let (cx, cy) = ((x / cell).floor() as isize, (y / cell).floor() as isize);
                    for gy in cy - 1..=cy + 1 {
                        for gx in cx - 1..=cx + 1 {
                            if gx < 0 || gy < 0 || gx as usize >= cw || gy as usize >= ch {
                                continue;
                            }
                            for n in &grid[gy as usize * cw + gx as usize] {
                                let c = &all[*n as usize];
                                if used[*n as usize] {
                                    continue;
                                }
                                let (rx, ry) = (c.x - px, c.y - py);
                                let along = rx * dx + ry * dy;
                                if along <= t || along > t + far || best.is_some_and(|b| b.0 <= along) {
                                    continue;
                                }
                                let jump = along - t;
                                let off = (rx * dy - ry * dx).abs();
                                let turn = (c.way.0 * dy - c.way.1 * dx).abs();
                                if off < per_mm * 0.03 + 0.6 + jump * 0.06 && turn < 0.14 && (c.wide - wide).abs() < per_mm * 0.035 + wide * 0.13 {
                                    best = Some((along, *n));
                                }
                            }
                        }
                    }
                    k += cell * 0.5;
                }
                let Some((along, n)) = best else { break };
                let jump = along - t;
                if jump > per_mm * 0.1 && !scene.is_open((px + dx * t, py + dy * t), (px + dx * along, py + dy * along), is_copper) {
                    break;
                }
                if jump > per_mm * 0.1 {
                    gaps.push((t * sign, along * sign));
                }
                t = along;
                taken.push(n);
                used[n as usize] = true;
                // The line follows all that lie on it.
                if taken.len() % 8 == 0 || jump > per_mm * 0.1 {
                    let m = taken.len() as f64;
                    let of = |f: &dyn Fn(&Across) -> f64| taken.iter().map(|n| f(&all[*n as usize])).sum::<f64>() / m;
                    let (mx, my) = (of(&|a| a.x), of(&|a| a.y));
                    let (xx, yy, xy) = (of(&|a| (a.x - mx).powi(2)), of(&|a| (a.y - my).powi(2)), of(&|a| (a.x - mx) * (a.y - my)));
                    if xx + yy > (per_mm * 0.08).powi(2) {
                        let a = 0.5 * (2.0 * xy).atan2(xx - yy);
                        let (sin, cos) = a.sin_cos();
                        let turn = if cos * way.0 + sin * way.1 < 0.0 { -1.0 } else { 1.0 };
                        way = (cos * turn, sin * turn);
                        // The start stays where it is along the line.
                        let back = (px - mx) * way.0 + (py - my) * way.1;
                        (px, py) = (mx + way.0 * back, my + way.1 * back);
                        wide = of(&|a| a.wide);
                    }
                }
            }
            reach[side] = t;
        }
        used[seed] = true;
        let (from, to) = (-reach[1], reach[0]);
        let mut hidden: Vec<(f64, f64)> = gaps.into_iter().map(|(a, b)| (a.min(b) - from, a.max(b) - from)).collect();
        hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
        let seen = to - from - hidden.iter().map(|g| g.1 - g.0).sum::<f64>();
        if taken.len() < 5 || seen < per_mm * 0.07 || seen + to - from < wide * 0.5 {
            continue;
        }
        out.push(Strip { a: (px + way.0 * from, py + way.1 * from), b: (px + way.0 * to, py + way.1 * to), wide, hidden, seen });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(f: impl Fn(f64, f64) -> f32) -> Gray {
        let (w, h) = (200, 120);
        // As sharp as a photo is.
        Gray { w, h, v: (0..w * h).map(|i| f((i % w) as f64 + 0.5, (i / w) as f64 + 0.5)).collect() }.blurred(1.0)
    }

    #[test]
    fn a_slanted_track_is_one_strip_even_below_print() {
        let (sin, cos) = 27.0f64.to_radians().sin_cos();
        let copper = drawn(|x, y| f32::from(u8::from(((x - 100.0) * sin - (y - 60.0) * cos).abs() < 5.0)));
        let clear = Mask { w: 200, h: 120, v: (0..200 * 120).map(|i| !(90..112).contains(&(i % 200))).collect() };
        let none = Mask::new(200, 120);
        let all = find(&Scene { copper: &copper, clear: &clear, metal: &none, per_mm: 40.0 }, true);
        assert_eq!(all.len(), 1, "{all:?}");
        let s = &all[0];
        assert!((s.wide - 10.0).abs() < 0.4, "{s:?}");
        assert!((s.way().0 * sin - s.way().1 * cos).abs() < 0.01, "{s:?}");
        assert_eq!(s.hidden.len(), 1);
        assert!(s.long() > 180.0);
    }
}
