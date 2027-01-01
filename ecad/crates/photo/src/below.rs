//! What goes on below print: tracks, and the gaps between them, go in on one side and come out on another.
//!
//! Every strip that ends at something hidden looks for the one that goes on from it. Straight on is best, one bend
//! is possible. Tracks and gaps are treated alike, since both keep their width.

use crate::pic::{Gray, Mask};
use crate::strips::{Scene, Strip, find};
use rayon::prelude::*;
use std::collections::HashMap;

/// The place where something visible goes below.
#[derive(Clone, Copy, Debug)]
struct End {
    is_copper: bool,
    x: f64,
    y: f64,
    /// Where it comes from: one long, pointing away from what is hidden.
    out: (f64, f64),
    wide: f64,
}

/// The ends of a strip that go below something.
fn ends(scene: &Scene, strip: &Strip, is_copper: bool) -> Vec<End> {
    let way = strip.way();
    [(strip.a, -1.0), (strip.b, 1.0)]
        .into_iter()
        .filter_map(|((x, y), sign)| {
            let (dx, dy) = (way.0 * sign, way.1 * sign);
            let most = (scene.per_mm * 0.5 + strip.wide) as i32;
            let first = (0..most).map(f64::from).find(|k| !scene.is_same(x + dx * k, y + dy * k, is_copper))?;
            let at = (x + dx * first, y + dy * first);
            let next = (x + dx * (first + 1.0), y + dy * (first + 1.0));
            (!scene.is_other(at.0, at.1, is_copper) && !scene.is_other(next.0, next.1, is_copper)).then_some(End { is_copper, x: at.0, y: at.1, out: (-dx, -dy), wide: strip.wide })
        })
        .collect()
}

/// Pieces of track that are too short for a strip, such as those between a pad and the print around it.
fn stubs(copper: &Gray, clear: &Mask, metal: &Mask, per_mm: f64) -> Vec<End> {
    let (w, h) = (copper.w, copper.h);
    let bare = Mask { w, h, v: (0..w * h).map(|i| clear.v[i] && !metal.v[i] && copper.v[i] > 0.5).collect() };
    let spots = bare.spots(false);
    let most = (per_mm * 0.9) as usize;
    let mut out = Vec::new();
    for (n, s) in spots.all.iter().enumerate() {
        if s.size < 8 || s.x.1 - s.x.0 > most || s.y.1 - s.y.0 > most || s.x.0 == 0 || s.y.0 == 0 || s.x.1 + 2 >= w || s.y.1 + 2 >= h {
            continue;
        }
        // Where it goes below something, piece by piece along its rim.
        let mut rim: Vec<(f64, f64)> = Vec::new();
        let (mut mx, mut my, mut c) = (0.0, 0.0, 0.0);
        for y in s.y.0..=s.y.1 {
            for x in s.x.0..=s.x.1 {
                if spots.of[y * w + x] != n as u32 + 1 {
                    continue;
                }
                (mx, my, c) = (mx + x as f64 + 0.5, my + y as f64 + 0.5, c + 1.0);
                for (qx, qy) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    let i = qy * w + qx;
                    if !clear.v[i] && !metal.v[i] {
                        rim.push((qx as f64 + 0.5, qy as f64 + 0.5));
                    }
                }
            }
        }
        let (mx, my) = (mx / c, my / c);
        let mut groups: Vec<Vec<(f64, f64)>> = Vec::new();
        while let Some(p) = rim.pop() {
            let mut group = vec![p];
            let mut k = 0;
            while k < group.len() {
                let q = group[k];
                rim.retain(|r| {
                    let near = (r.0 - q.0).abs() < 1.6 && (r.1 - q.1).abs() < 1.6;
                    if near {
                        group.push(*r);
                    }
                    !near
                });
                k += 1;
            }
            groups.push(group);
        }
        for g in groups {
            let k = g.len() as f64;
            let (x, y) = g.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / k, s.1 + p.1 / k));
            let (xx, yy, xy) = g.iter().fold((0.0, 0.0, 0.0), |s, p| (s.0 + (p.0 - x).powi(2), s.1 + (p.1 - y).powi(2), s.2 + (p.0 - x) * (p.1 - y)));
            let a = 0.5 * (2.0 * xy).atan2(xx - yy);
            let (along, across) = ((a.cos(), a.sin()), (-a.sin(), a.cos()));
            let reach = |d: (f64, f64)| {
                let v = g.iter().map(|p| (p.0 - x) * d.0 + (p.1 - y) * d.1);
                v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min) + 1.0
            };
            let wide = reach(along);
            // A track ends in a straight cut. Along something slanted it is a step or two deeper.
            if wide < per_mm * 0.08 || wide > per_mm * 0.6 || reach(across) > 3.0 + wide * 0.4 {
                continue;
            }
            let sign = if (mx - x) * across.0 + (my - y) * across.1 > 0.0 { 1.0 } else { -1.0 };
            out.push(End { is_copper: true, x, y, out: (across.0 * sign, across.1 * sign), wide });
        }
    }
    out
}

/// From 0 to 1, how well one strip goes on as the other, and the bend between them.
fn fits(scene: &Scene, a: &End, b: &End) -> Option<(f64, Option<(f64, f64)>)> {
    let per_mm = scene.per_mm;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let far = dx.hypot(dy);
    if far > per_mm * 1.8 {
        return None;
    }
    let bell = |v: f64| (-v * v).exp();
    let wide = bell((a.wide - b.wide).abs() / (per_mm * 0.05 + a.wide.min(b.wide) * 0.3));
    let near = (-far / (per_mm * 2.5)).exp();
    // Straight on: each lies on the line of the other, and they look away from each other.
    let ahead = -(dx * a.out.0 + dy * a.out.1);
    let along = -(a.out.0 * b.out.0 + a.out.1 * b.out.1);
    let off = |e: &End, dx: f64, dy: f64| (dx * e.out.1 - dy * e.out.0).abs();
    let apart = off(a, dx, dy).max(off(b, dx, dy)) / (per_mm * 0.05 + far * 0.09);
    let angle = along.clamp(-1.0, 1.0).acos().to_degrees();
    let straight = if ahead > -1.5 { bell(apart) * bell(angle / 16.0) * wide * near } else { 0.0 };
    if straight > 0.15 && scene.is_open((a.x, a.y), (b.x, b.y), a.is_copper) {
        return Some((straight, None));
    }
    // One bend: where both lines meet.
    let cross = a.out.0 * b.out.1 - a.out.1 * b.out.0;
    if !(22.0..100.0).contains(&angle) || cross.abs() < 0.3 {
        return None;
    }
    let t = (dx * b.out.1 - dy * b.out.0) / cross;
    let s = (dx * a.out.1 - dy * a.out.0) / cross;
    if t > 1.5 || s > 1.5 || -t > per_mm * 1.2 || -s > per_mm * 1.2 {
        return None;
    }
    let bend = (a.x + a.out.0 * t, a.y + a.out.1 * t);
    let is_usual = bell(((angle + 22.5) % 45.0 - 22.5) / 10.0);
    let score = 0.55 * wide * near * (0.5 + 0.5 * is_usual);
    (scene.is_open((a.x, a.y), bend, a.is_copper) && scene.is_open(bend, (b.x, b.y), a.is_copper)).then_some((score, Some(bend)))
}

/// Writes into `copper` what most likely goes on where nothing can be seen. `clear` is what can, besides metal.
pub fn go_on(copper: &mut Gray, clear: &Mask, metal: &Mask, per_mm: f64) -> Vec<Strip> {
    let (w, h) = (copper.w, copper.h);
    let seen = copper.clone();
    let scene = Scene { copper: &seen, clear, metal, per_mm };
    let (tracks, gaps) = rayon::join(|| find(&scene, true), || find(&scene, false));
    let strips: Vec<(&Strip, bool)> = tracks.iter().map(|s| (s, true)).chain(gaps.iter().map(|s| (s, false))).collect();
    let mut ends: Vec<End> = strips.par_iter().flat_map_iter(|(s, class)| ends(&scene, s, *class)).collect();
    for e in stubs(&seen, clear, metal, per_mm) {
        if !ends.iter().any(|o| o.is_copper && (o.x - e.x).hypot(o.y - e.y) < per_mm * 0.12) {
            ends.push(e);
        }
    }
    let ends = ends;
    // Who can go on as whom.
    let cell = per_mm * 1.8;
    let mut near: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (n, e) in ends.iter().enumerate() {
        near.entry(((e.x / cell) as i32, (e.y / cell) as i32)).or_default().push(n);
    }
    let mut pairs: Vec<(f64, usize, usize, Option<(f64, f64)>)> = (0..ends.len())
        .into_par_iter()
        .flat_map_iter(|n| {
            let a = &ends[n];
            let (cx, cy) = ((a.x / cell) as i32, (a.y / cell) as i32);
            let (near, ends, scene) = (&near, &ends, &scene);
            (cx - 1..=cx + 1)
                .flat_map(move |x| (cy - 1..=cy + 1).map(move |y| (x, y)))
                .filter_map(move |c| near.get(&c))
                .flatten()
                .filter(move |m| **m > n && ends[**m].is_copper == a.is_copper)
                .filter_map(move |m| fits(scene, a, &ends[*m]).map(|(s, bend)| (s, n, *m, bend)))
        })
        .collect();
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The best first. What is left for an end after that is only a question.
    let mut taken = vec![0.0f64; ends.len()];
    let mut ways: Vec<(f64, bool, Vec<(f64, f64)>, f64)> = Vec::new();
    for (s, class) in &strips {
        for (from, to) in &s.hidden {
            let least = (from.max(0.0)).min(s.long() - to).min(per_mm * 0.3) / (per_mm * 0.3);
            ways.push((0.95 * (-(to - from) / (per_mm * 4.0)).exp() * (0.6 + 0.4 * least), *class, vec![s.at(*from), s.at(*to)], s.wide));
        }
    }
    for (score, a, b, bend) in pairs {
        if score < 0.12 {
            break;
        }
        let rival = taken[a].max(taken[b]);
        let sure = if rival > 0.0 { (score - rival) * 0.5 } else { score };
        if rival == 0.0 {
            taken[a] = score;
            taken[b] = score;
        }
        if sure > 0.0 {
            let mut way = vec![(ends[a].x, ends[a].y)];
            way.extend(bend);
            way.push((ends[b].x, ends[b].y));
            ways.push((sure, ends[a].is_copper, way, (ends[a].wide + ends[b].wide) / 2.0));
        }
    }
    // Who found nobody goes straight on to the area or the pad ahead.
    for (_, e) in ends.iter().enumerate().filter(|(n, e)| taken[*n] == 0.0 && e.is_copper) {
        let most = (per_mm * 1.0) as usize;
        let mut ahead = (2..most).map(|k| (k, e.x - e.out.0 * k as f64, e.y - e.out.1 * k as f64));
        let beside = [0.0, 0.25, -0.25].map(|s| (-e.out.1 * s * e.wide, e.out.0 * s * e.wide));
        if let Some((k, x, y)) = ahead.find(|(_, x, y)| scene.is_same(*x, *y, true) || scene.is_other(*x, *y, true)) {
            // Between a pad and the print around it the track is too short to be seen.
            let pad = (0..(per_mm * 0.17) as i32).map(f64::from).any(|k| scene.metal.is((x - e.out.0 * k) as isize, (y - e.out.1 * k) as isize));
            if pad || beside.iter().any(|(a, b)| scene.is_same(x + a, y + b, true)) {
                ways.push((0.5 * (-(k as f64) / (per_mm * 1.2)).exp(), true, vec![(e.x, e.y), (x, y)], e.wide));
            }
        }
    }
    // Gaps first, so that copper lies over them.
    ways.retain(|w| w.1 || w.0 > 0.3);
    ways.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.total_cmp(&b.0)));
    for (sure, class, way, wide) in &ways {
        let value = if *class { 0.5 + 0.45 * sure.powf(0.7) } else { 0.5 - 0.45 * sure.powf(0.7) } as f32;
        for leg in way.windows(2) {
            let ((ax, ay), (bx, by)) = (leg[0], leg[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let long2 = (dx * dx + dy * dy).max(1e-6);
            let r = (wide / 2.0).max(1.0);
            for y in (ay.min(by) - r).floor().max(0.0) as usize..=((ay.max(by) + r).ceil() as usize).min(h - 1) {
                for x in (ax.min(bx) - r).floor().max(0.0) as usize..=((ax.max(bx) + r).ceil() as usize).min(w - 1) {
                    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                    let t = (((px - ax) * dx + (py - ay) * dy) / long2).clamp(0.0, 1.0);
                    let i = y * w + x;
                    if !clear.v[i] && !metal.v[i] && (px - ax - dx * t).hypot(py - ay - dy * t) <= r {
                        copper.v[i] = value;
                    }
                }
            }
        }
    }
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three parallel tracks below a wide stroke of print: each goes on, and none touches its neighbour.
    #[test]
    fn tracks_go_on_and_stay_apart() {
        let (w, h) = (200, 120);
        let mut copper = Gray::new(w, h, 0.0);
        let mut hidden = Mask::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                // Slanted, 10 wide, one each 20.
                copper.v[i] = f32::from(u8::from((y * 2 + x) % 40 < 20));
                hidden.v[i] = (90..108).contains(&x);
                // As sharp as a photo is.
            }
        }
        let mut copper = copper.blurred(0.8);
        let truth = copper.clone();
        (0..w * h).filter(|i| hidden.v[*i]).for_each(|i| copper.v[i] = 0.5);
        go_on(&mut copper, &hidden.not(), &Mask::new(w, h), 40.0);
        let inside = (30..90).flat_map(|y| (90..108).map(move |x| y * w + x));
        let (right, all) = inside.fold((0, 0), |(r, n), i| (r + usize::from((copper.v[i] > 0.5) == (truth.v[i] > 0.5)), n + 1));
        assert!(right * 100 > all * 93, "{right} of {all}");
    }
}
