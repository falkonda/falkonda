//! Finds the board in a photo: what looks different from the rim of the picture, and four straight sides around it.

use crate::pic::{Gray, Mask, Pic};
use crate::plane::{Plane, Spot};
use rayon::prelude::*;

/// Where the board is. The corners go round from the top left one, as one sees the photo.
#[derive(Clone)]
pub struct Found {
    pub corners: [Spot; 4],
    /// From 0 to 1: how much of the box between the corners looks like board.
    pub sure: f64,
    /// What is board, in a picture so many times smaller.
    pub shape: Mask,
    pub by: usize,
}

impl Found {
    /// As the mirrored photo has it. The corners stay as they were.
    pub fn mirrored(mut self) -> Found {
        self.shape.v.chunks_mut(self.shape.w).for_each(<[bool]>::reverse);
        self
    }

    /// What of a flat picture is board, by the plane that says where its points are in the photo. Small dents are
    /// more likely pads at the rim that look like the table.
    pub fn board(&self, plane: &Plane, w: usize, h: usize, per_mm: f64) -> Mask {
        let by = self.by as f64;
        let at = |x: usize, y: usize| {
            let p = plane.at((x as f64 + 0.5, y as f64 + 0.5));
            ((p.0 / by).floor() as isize, (p.1 / by).floor() as isize)
        };
        let own = Mask { w, h, v: (0..w * h).into_par_iter().map(|i| { let p = at(i % w, i / w); self.shape.is(p.0, p.1) }).collect() };
        // Contacts of an edge connector have the lacquer between them, which the table has not.
        let own = own.closed(per_mm * 1.4);
        let least = per_mm * 1.2;
        let gone = own.not();
        let deep = gone.opened(least * 0.5);
        if deep.count() < w * h / 400 {
            return Mask { w, h, v: vec![true; w * h] };
        }
        deep.grown(least * 2.0).with(&gone, |a, b| a && b).not()
    }
}

const LEVELS: usize = 24;

fn bin(p: [f32; 3]) -> usize {
    // Shadows change how bright the ground is, but hardly its colour, so colour counts more.
    let sum = (p[0] + p[1] + p[2]).max(0.06);
    let level = |v: f32| ((v * LEVELS as f32) as usize).min(LEVELS - 1);
    let bright = level((sum / 3.0).sqrt() * 0.999) / 3;
    let stretch = |v: f32| ((v / sum - 1.0 / 3.0) * 2.2 + 0.5).clamp(0.0, 0.999);
    (bright * LEVELS + level(stretch(p[0]))) * LEVELS + level(stretch(p[2]))
}

fn counted(bins: &[usize], weight: impl Fn(usize) -> bool) -> Vec<f32> {
    let mut out = vec![0.0f32; LEVELS * LEVELS * LEVELS];
    let mut sum = 0.0f32;
    for (i, b) in bins.iter().enumerate().filter(|(i, _)| weight(*i)) {
        let _ = i;
        out[*b] += 1.0;
        sum += 1.0;
    }
    // Colours beside a common one are common too.
    let mut soft = out.clone();
    for step in [1, LEVELS, LEVELS * LEVELS] {
        let old = soft.clone();
        for (i, s) in soft.iter_mut().enumerate() {
            let side = |j: Option<usize>| j.and_then(|j| old.get(j)).copied().unwrap_or(0.0);
            *s = old[i] * 0.6 + 0.2 * (side(i.checked_sub(step)) + side(i.checked_add(step)));
        }
    }
    soft.iter().map(|v| (v + 0.2) / (sum + 50.0)).collect()
}

/// A colour without how bright it is.
fn tone(p: [f32; 3]) -> Spot {
    let log = |v: f32| f64::from(v.max(0.0) + 0.03).ln();
    (log(p[0]) - log(p[1]), log(p[2]) - log(p[1]))
}

/// What of a small picture is board: once without thin things at its rim, and once with them.
fn board(small: &Pic) -> (Mask, Option<[Spot; 2]>) {
    let (w, h) = (small.w, small.h);
    let bins: Vec<usize> = small.px.iter().map(|p| bin(*p)).collect();
    let rim = (w.min(h) / 110).max(2);
    let at_rim = |i: usize| {
        let (x, y) = (i % w, i / w);
        x < rim || y < rim || x >= w - rim || y >= h - rim
    };
    let inner = |i: usize| {
        let (x, y) = (i % w, i / w);
        x > w / 4 && x < w * 3 / 4 && y > h / 4 && y < h * 3 / 4
    };
    let mut ground = counted(&bins, at_rim);
    let mut own = counted(&bins, inner);
    // Shadows leave the colour as it is, so colour is asked apart from the rest.
    let colour: Vec<Spot> = small.px.iter().map(|p| tone(*p)).collect();
    let usual = |f: &dyn Fn(usize) -> bool| {
        let own: Vec<Spot> = (0..w * h).step_by(3).filter(|i| f(*i)).map(|i| colour[i]).collect();
        let half = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        (half(own.iter().map(|c| c.0).collect()), half(own.iter().map(|c| c.1).collect()))
    };
    let (table, mut lacquer) = (usual(&at_rim), usual(&inner));
    let mut out = Mask::new(w, h);
    let mut fine = Mask::new(w, h);
    for _ in 0..8 {
        let apart = (lacquer.0 - table.0, lacquer.1 - table.1);
        let long = apart.0.hypot(apart.1);
        let more = |i: usize| {
            let t = ((colour[i].0 - table.0) * apart.0 + (colour[i].1 - table.1) * apart.1) / (long * long).max(1e-6);
            if long > 0.35 && t > 0.5 { ((t - 0.5) * 12.0).min(5.0) as f32 } else { 0.0 }
        };
        let odds = Gray { w, h, v: bins.iter().enumerate().map(|(i, b)| ((own[*b] / ground[*b]).ln().clamp(-4.0, 4.0) + more(i)).min(4.0)).collect() };
        // Thin lacquer around a pad at the rim keeps the pad in.
        fine = largest(&odds.blurred(0.7).over(0.0)).opened(w.max(h) as f64 / 350.0);
        out = odds.blurred(w.max(h) as f64 / 250.0).over(0.0);
        out = largest(&out.opened(w.max(h) as f64 / 160.0));
        if out.count() < w * h / 50 {
            break;
        }
        let near = out.grown(rim as f64 * 2.0);
        ground = counted(&bins, |i| !near.v[i]);
        own = counted(&bins, |i| out.v[i]);
        lacquer = usual(&|i| out.v[i]);
        // A photo that the board fills has no ground left to learn from.
        if near.count() > w * h * 97 / 100 {
            break;
        }
    }
    let is_colored = (lacquer.0 - table.0).hypot(lacquer.1 - table.1) > 0.35;
    (if fine.count() > out.count() / 2 { largest(&fine) } else { out }, is_colored.then_some([table, lacquer]))
}

/// The largest spot without its holes.
fn largest(m: &Mask) -> Mask {
    let s = m.spots(false);
    let Some(best) = (1..=s.all.len()).max_by_key(|n| s.all[n - 1].size) else { return Mask::new(m.w, m.h) };
    let own = Mask { w: m.w, h: m.h, v: s.of.iter().map(|n| *n as usize == best).collect() };
    let around = own.not().spots(false);
    let open = |s: &crate::pic::Spot| s.x.0 == 0 || s.y.0 == 0 || s.x.1 == m.w - 1 || s.y.1 == m.h - 1;
    Mask { w: m.w, h: m.h, v: around.of.iter().map(|n| *n == 0 || !open(&around.all[*n as usize - 1])).collect() }
}

/// The corners of the smallest shape without dents around all points.
pub fn hull(mut p: Vec<Spot>) -> Vec<Spot> {
    p.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let turn = |a: Spot, b: Spot, c: Spot| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let half = |all: &mut dyn Iterator<Item = Spot>| {
        let mut out: Vec<Spot> = Vec::new();
        for q in all {
            while out.len() > 1 && turn(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

/// The area of the smallest box around a hull.
pub fn box_area(hull: &[Spot]) -> f64 {
    let (sin, cos) = lean(hull).sin_cos();
    let (mut a, mut b) = ((f64::INFINITY, f64::NEG_INFINITY), (f64::INFINITY, f64::NEG_INFINITY));
    for p in hull {
        let (x, y) = (p.0 * cos + p.1 * sin, p.1 * cos - p.0 * sin);
        a = (a.0.min(x), a.1.max(x));
        b = (b.0.min(y), b.1.max(y));
    }
    (a.1 - a.0).max(0.0) * (b.1 - b.0).max(0.0)
}

/// The way of the box with the least area around a hull, in radians.
fn lean(hull: &[Spot]) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..hull.len() {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let way = (b.1 - a.1).atan2(b.0 - a.0);
        let (s, c) = way.sin_cos();
        let span = |f: &dyn Fn(&Spot) -> f64| {
            let all = hull.iter().map(f);
            all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min)
        };
        let area = span(&|p| p.0 * c + p.1 * s) * span(&|p| p.1 * c - p.0 * s);
        if area < best.0 {
            best = (area, way);
        }
    }
    // Within an eighth of a turn, so that the top stays the top.
    let quarter = std::f64::consts::FRAC_PI_2;
    best.1 - (best.1 / quarter).round() * quarter
}

/// A line as a point and a way.
type Line = (Spot, Spot);

/// The line that most points lie on. All else is far away from it, and hardly any of it on the outer side.
fn line(p: &[Spot], near: f64, outward: Option<Spot>) -> Option<Line> {
    let n = p.len();
    if n < 8 {
        return None;
    }
    let off = |l: &Line, q: &Spot| ((q.0 - l.0.0) * l.1.1 - (q.1 - l.0.1) * l.1.0).abs();
    let through = |a: Spot, b: Spot| {
        let far = (b.0 - a.0).hypot(b.1 - a.1);
        (far > near * 4.0).then(|| (a, ((b.0 - a.0) / far, (b.1 - a.1) / far)))
    };
    let mut best: (usize, Option<Line>) = (0, None);
    for i in 0..600usize {
        // Always the same choice, far apart mostly.
        let (a, b) = ((i * 7919 + 13) % n, (i * 104_729 + n / 2) % n);
        if let Some(l) = through(p[a], p[b]) {
            let mut count = p.iter().filter(|q| off(&l, q) < near).count();
            // Little of the board can be outside of its edge, but much inside: gaps between pads at the rim, for one.
            if let Some(o) = outward {
                let beyond = p.iter().filter(|q| (q.0 - l.0.0) * o.0 + (q.1 - l.0.1) * o.1 > near && off(&l, q) >= near).count();
                count = count.saturating_sub(beyond * 2);
            }
            if count > best.0 {
                best = (count, Some(l));
            }
        }
    }
    let mut l = best.1?;
    for _ in 0..3 {
        let own: Vec<&Spot> = p.iter().filter(|q| off(&l, q) < near).collect();
        let c = own.len() as f64;
        let m = own.iter().fold((0.0, 0.0), |a, q| (a.0 + q.0 / c, a.1 + q.1 / c));
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for q in &own {
            let (x, y) = (q.0 - m.0, q.1 - m.1);
            xx += x * x;
            xy += x * y;
            yy += y * y;
        }
        let way = 0.5 * (2.0 * xy).atan2(xx - yy);
        l = (m, (way.cos(), way.sin()));
    }
    Some(l)
}

fn meet(a: &Line, b: &Line) -> Option<Spot> {
    let det = a.1.0 * b.1.1 - a.1.1 * b.1.0;
    if det.abs() < 0.2 {
        return None;
    }
    let (dx, dy) = (b.0.0 - a.0.0, b.0.1 - a.0.1);
    let t = (dx * b.1.1 - dy * b.1.0) / det;
    Some((a.0.0 + a.1.0 * t, a.0.1 + a.1.1 * t))
}

/// Where outside is for the top, right, bottom and left.
fn outward(side: usize, lean: f64) -> Spot {
    let (sin, cos) = lean.sin_cos();
    [(sin, -cos), (cos, sin), (-sin, cos), (-cos, -sin)][side]
}

/// The rim of a mask as points, one for each row and column from outside.
fn rim(m: &Mask, lean: f64) -> [Vec<Spot>; 4] {
    // Sides in the order top, right, bottom, left.
    let mut out: [Vec<Spot>; 4] = Default::default();
    let (w, h) = (m.w as isize, m.h as isize);
    let (s, c) = lean.sin_cos();
    let far = (w + h) as f64;
    let middle = (w as f64 / 2.0, h as f64 / 2.0);
    let steps = (w + h) as usize;
    for (side, own) in out.iter_mut().enumerate() {
        let (nx, ny) = [(s, -c), (c, s), (-s, c), (-c, -s)][side];
        let (tx, ty) = (-ny, nx);
        for i in 0..steps {
            let t = i as f64 - steps as f64 / 2.0;
            let mut hit = None;
            let mut d = far / 2.0;
            while d > -far / 2.0 {
                let p = (middle.0 + tx * t + nx * d, middle.1 + ty * t + ny * d);
                if m.is(p.0.floor() as isize, p.1.floor() as isize) {
                    hit = Some(p);
                    break;
                }
                d -= 0.5;
            }
            own.extend(hit);
        }
    }
    out
}

/// Moves the points of a side onto the sharpest change of the picture near them.
fn sharpened(p: &[Spot], l: &Line, outward: Spot, pic: &Pic, tones: Option<[Spot; 2]>, reach: f64) -> Vec<Spot> {
    let near: Vec<&Spot> = p.iter().filter(|q| ((q.0 - l.0.0) * l.1.1 - (q.1 - l.0.1) * l.1.0).abs() < reach).collect();
    near.par_iter()
        .filter_map(|q| {
            let see = |d: f64| {
                // A little along the side, against noise.
                let mut sum = [0.0f32; 3];
                for k in -2..=2 {
                    let t = f64::from(k) * 1.5;
                    let c = pic.at(q.0 + outward.0 * d + l.1.0 * t, q.1 + outward.1 * d + l.1.1 * t)?;
                    (0..3).for_each(|i| sum[i] += c[i]);
                }
                // Where the colour tells the board from the table, shadows don't matter.
                if let Some([a, b]) = tones {
                    let (c, apart) = (tone(sum.map(|v| v / 5.0)), (b.0 - a.0, b.1 - a.1));
                    let t = ((c.0 - a.0) * apart.0 + (c.1 - a.1) * apart.1) / (apart.0 * apart.0 + apart.1 * apart.1);
                    sum = [t.clamp(-0.3, 1.3) as f32, 0.0, 0.0];
                }
                Some(sum)
            };
            let count = (reach * 2.0) as i32;
            let all: Vec<Option<[f32; 3]>> = (-count..=count).map(|i| see(f64::from(i) * 0.5)).collect();
            let gap = 4;
            let best = (gap..all.len() - gap)
                .filter_map(|i| {
                    let (a, b) = (all[i - gap]?, all[i + gap]?);
                    Some((i, (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>()))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            let d = (best.0 as f64 - f64::from(count)) * 0.5;
            Some((q.0 + outward.0 * d, q.1 + outward.1 * d))
        })
        .collect()
}

pub fn find(pic: &Pic) -> Option<Found> {
    let by = (pic.w.max(pic.h) / 700).max(1);
    let small = pic.smaller(by);
    let (own, tones) = board(&small);
    let count = own.count();
    if count < small.w * small.h / 40 {
        return None;
    }
    let mut edge = Vec::new();
    for y in 0..own.h as isize {
        for x in 0..own.w as isize {
            if own.is(x, y) && !(own.is(x - 1, y) && own.is(x + 1, y) && own.is(x, y - 1) && own.is(x, y + 1)) {
                edge.push((x as f64 + 0.5, y as f64 + 0.5));
            }
        }
    }
    let lean = lean(&hull(edge));
    let sides = rim(&own, lean);
    let long = small.w.max(small.h) as f64;
    let lines: Vec<Line> = sides.iter().enumerate().map(|(i, s)| line(s, long / 350.0, Some(outward(i, lean)))).collect::<Option<_>>()?;
    let large: Vec<Line> = lines
        .iter()
        .zip(&sides)
        .enumerate()
        .map(|(i, (l, s))| {
            let up = |p: Spot| (p.0 * by as f64, p.1 * by as f64);
            let out = outward(i, lean);
            let l = (up(l.0), l.1);
            let points: Vec<Spot> = s.iter().map(|p| up(*p)).collect();
            let reach = by as f64 * 4.0 + 3.0;
            line(&sharpened(&points, &l, out, pic, tones, reach), 1.5 + long * by as f64 / 3000.0, None).unwrap_or(l)
        })
        .collect();
    let corners = [meet(&large[3], &large[0])?, meet(&large[0], &large[1])?, meet(&large[1], &large[2])?, meet(&large[2], &large[3])?];
    let area = 0.5 * (0..4).map(|i| corners[i].0 * corners[(i + 1) % 4].1 - corners[(i + 1) % 4].0 * corners[i].1).sum::<f64>();
    let share = (count * by * by) as f64 / area.max(1.0);
    let far = (pic.w + pic.h) as f64 * 0.2;
    let inside = corners.iter().all(|c| c.0 > -far && c.1 > -far && c.0 < pic.w as f64 + far && c.1 < pic.h as f64 + far);
    (area > 0.0 && inside).then(|| Found { corners, sure: if share > 1.05 { (2.05 - share).max(0.0) } else { share }, shape: own, by })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leaning_plate_is_found() {
        let mut p = Pic::new(900, 700);
        let truth = [(150.0, 120.0), (760.0, 160.0), (740.0, 590.0), (120.0, 560.0)];
        let inside = |x: f64, y: f64| (0..4).all(|i| {
            let (a, b): (Spot, Spot) = (truth[i], truth[(i + 1) % 4]);
            (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) > 0.0
        });
        for y in 0..700 {
            for x in 0..900 {
                let grain = ((x * 31 + y * 17) % 13) as f32 / 200.0;
                p.px[y * 900 + x] = if inside(x as f64 + 0.5, y as f64 + 0.5) { [0.1, 0.4 + grain, 0.2] } else { [0.6 + grain, 0.55, 0.5] };
            }
        }
        let f = find(&p).unwrap();
        for (a, b) in f.corners.iter().zip(truth) {
            assert!((a.0 - b.0).hypot(a.1 - b.1) < 2.0, "{:?}", f.corners);
        }
    }
}
