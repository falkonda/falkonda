//! What a board is made of, in millimetres from its top left corner: pads, vias, holes, tracks and areas.

use crate::nets::Nets;
use crate::pic::{Gray, Mask};
use crate::strips::Strip;
use crate::whole::Whole;
use rayon::prelude::*;

pub type P = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Rect,
    /// With the radius of its corners as a part of the shorter side.
    RoundRect(f64),
    Oval,
    Circle,
}

#[derive(Clone, Debug)]
pub struct Pad {
    /// Front and back.
    pub sides: [bool; 2],
    pub at: P,
    pub size: P,
    /// In degrees, counter-clockwise as one sees it, from -45 up to 45.
    pub angle: f64,
    pub form: Form,
    pub hole: Option<f64>,
    /// The hole from the middle of the pad.
    pub off: P,
    pub net: u32,
    /// How well the form fits what was seen, 1 is perfect.
    pub fits: f64,
}

#[derive(Clone, Debug)]
pub struct Via {
    pub at: P,
    pub hole: f64,
    pub size: f64,
    pub net: u32,
}

/// A hole without copper.
#[derive(Clone, Debug)]
pub struct Hole {
    pub at: P,
    pub size: f64,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub back: bool,
    pub from: P,
    pub to: P,
    pub wide: f64,
    pub net: u32,
}

#[derive(Clone, Debug)]
pub struct Area {
    pub back: bool,
    pub outline: Vec<P>,
    pub holes: Vec<Vec<P>>,
    pub net: u32,
    pub size: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Pieces {
    pub wide: f64,
    pub high: f64,
    pub edge: Vec<Vec<P>>,
    pub pads: Vec<Pad>,
    pub vias: Vec<Via>,
    pub holes: Vec<Hole>,
    pub tracks: Vec<Track>,
    pub areas: Vec<Area>,
    /// Print, by sides.
    pub print: [Vec<Area>; 2],
}

/// Outlines of a mask: each with what it holes out. Corners are in points.
pub fn outlines(m: &Mask, off: f64) -> Vec<(Vec<P>, Vec<Vec<P>>)> {
    let (w, h) = (m.w as isize, m.h as isize);
    // Each edge between inside and outside is walked once, with the inside on the right.
    let mut done = vec![0u8; ((w + 1) * (h + 1)) as usize];
    let mut outer: Vec<(Vec<P>, Vec<Vec<P>>)> = Vec::new();
    let mut inner: Vec<Vec<P>> = Vec::new();
    const WAYS: [(isize, isize); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    // The points right and left ahead of a corner, by the way one goes.
    let ahead = |x: isize, y: isize, d: usize| {
        let (r, l) = match d {
            0 => ((x, y), (x, y - 1)),
            1 => ((x - 1, y), (x, y)),
            2 => ((x - 1, y - 1), (x - 1, y)),
            _ => ((x, y - 1), (x - 1, y - 1)),
        };
        (m.is(r.0, r.1), m.is(l.0, l.1))
    };
    for y in 0..h {
        for x in 0..w {
            for d in [0usize, 2] {
                // A top edge starts an outline, an edge below something a hole.
                let (sx, sy) = if d == 0 { (x, y) } else { (x + 1, y + 1) };
                if ahead(sx, sy, d) != (true, false) || done[(sy * (w + 1) + sx) as usize] >> d & 1 == 1 {
                    continue;
                }
                let (mut cx, mut cy, mut way) = (sx, sy, d);
                let mut ring: Vec<P> = Vec::new();
                loop {
                    let mark = &mut done[(cy * (w + 1) + cx) as usize];
                    if *mark >> way & 1 == 1 {
                        break;
                    }
                    *mark |= 1 << way;
                    // The middle of each edge makes slanted lines smooth.
                    ring.push((cx as f64 + WAYS[way].0 as f64 / 2.0, cy as f64 + WAYS[way].1 as f64 / 2.0));
                    cx += WAYS[way].0;
                    cy += WAYS[way].1;
                    way = match ahead(cx, cy, way) {
                        (true, false) => way,
                        (false, false) => (way + 1) % 4,
                        (true, true) => (way + 3) % 4,
                        // Two corners touch: they stay apart.
                        (false, true) => (way + 1) % 4,
                    };
                }
                let sum: f64 = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
                let plain = simple(&ring, off);
                if plain.len() < 3 {
                    continue;
                }
                if sum > 0.0 { outer.push((plain, Vec::new())) } else { inner.push(plain) }
            }
        }
    }
    let boxes: Vec<(P, P)> = outer.iter().map(|o| bounds(&o.0)).collect();
    for hole in inner {
        let p = hole[0];
        let fits = |n: &usize| {
            let b = &boxes[*n];
            b.0.0 <= p.0 && b.0.1 <= p.1 && p.0 <= b.1.0 && p.1 <= b.1.1 && inside(&outer[*n].0, p)
        };
        let size = |n: usize| (boxes[n].1.0 - boxes[n].0.0) * (boxes[n].1.1 - boxes[n].0.1);
        if let Some(n) = (0..outer.len()).filter(fits).min_by(|a, b| size(*a).total_cmp(&size(*b))) {
            outer[n].1.push(hole);
        }
    }
    outer
}

fn bounds(r: &[P]) -> (P, P) {
    r.iter().fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |b, p| ((b.0.0.min(p.0), b.0.1.min(p.1)), (b.1.0.max(p.0), b.1.1.max(p.1))))
}

pub fn inside(ring: &[P], p: P) -> bool {
    let mut is = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            is = !is;
        }
    }
    is
}

/// A closed line with as few corners as `off` allows.
pub fn simple(ring: &[P], off: f64) -> Vec<P> {
    if ring.len() < 4 {
        return ring.to_vec();
    }
    let far = |a: P| (0..ring.len()).max_by(|i, j| {
        let d = |k: usize| (ring[k].0 - a.0).hypot(ring[k].1 - a.1);
        d(*i).total_cmp(&d(*j))
    }).expect("not empty");
    let one = far(ring[0]);
    let two = far(ring[one]);
    let (one, two) = (one.min(two), one.max(two));
    let turned: Vec<P> = ring[one..].iter().chain(&ring[..=one]).copied().collect();
    let middle = two - one;
    let mut at = plain(&turned[..=middle], off);
    at.pop();
    at.extend(plain(&turned[middle..], off).into_iter().map(|i| i + middle));
    // Each side as the line that fits all its points best. They meet in the corners.
    let n = at.len() - 1;
    let sides: Vec<Option<(P, P)>> = at.windows(2).map(|w| {
        let p = &turned[w[0]..=w[1]];
        if p.len() < 5 {
            return None;
        }
        let p = &p[1..p.len() - 1];
        let k = p.len() as f64;
        let (mx, my) = p.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / k, s.1 + p.1 / k));
        let (xx, yy, xy) = p.iter().fold((0.0, 0.0, 0.0), |s, p| (s.0 + (p.0 - mx).powi(2), s.1 + (p.1 - my).powi(2), s.2 + (p.0 - mx) * (p.1 - my)));
        let (sin, cos) = (0.5 * (2.0 * xy).atan2(xx - yy)).sin_cos();
        Some(((mx, my), (cos, sin)))
    }).collect();
    (0..n).map(|i| {
        let p = turned[at[i]];
        let (Some((a, d)), Some((b, e))) = (sides[(i + n - 1) % n], sides[i]) else { return p };
        let cross = d.0 * e.1 - d.1 * e.0;
        if cross.abs() < 0.15 {
            return p;
        }
        let t = ((b.0 - a.0) * e.1 - (b.1 - a.1) * e.0) / cross;
        let q = (a.0 + d.0 * t, a.1 + d.1 * t);
        if (q.0 - p.0).hypot(q.1 - p.1) < off * 2.0 + 0.5 { q } else { p }
    }).collect()
}

fn plain(line: &[P], off: f64) -> Vec<usize> {
    let mut keep = vec![false; line.len()];
    let last = line.len() - 1;
    (keep[0], keep[last]) = (true, true);
    let mut todo = vec![(0, last)];
    while let Some((a, b)) = todo.pop() {
        let (dx, dy) = (line[b].0 - line[a].0, line[b].1 - line[a].1);
        let long = dx.hypot(dy);
        let gap = |p: P| if long < 1e-9 { (p.0 - line[a].0).hypot(p.1 - line[a].1) } else { ((p.0 - line[a].0) * dy - (p.1 - line[a].1) * dx).abs() / long };
        if let Some(k) = (a + 1..b).max_by(|i, j| gap(line[*i]).total_cmp(&gap(line[*j])))
            && gap(line[k]) > off
        {
            keep[k] = true;
            todo.extend([(a, k), (k, b)]);
        }
    }
    (0..line.len()).filter(|i| keep[*i]).collect()
}

/// A piece of bare metal as the pad it most likely is.
fn pad(points: &[P]) -> (P, P, f64, Form, f64) {
    let n = points.len() as f64;
    let (mx, my) = points.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let (xx, yy, xy) = points.iter().fold((0.0, 0.0, 0.0), |s, p| {
        let (x, y) = (p.0 - mx, p.1 - my);
        (s.0 + x * x / n, s.1 + y * y / n, s.2 + x * y / n)
    });
    let round = (xx - yy).hypot(2.0 * xy) / (xx + yy);
    let extent = |a: f64| {
        let (sin, cos) = a.sin_cos();
        let (mut x, mut y) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
        for p in points {
            let (u, v) = ((p.0 - mx) * cos + (p.1 - my) * sin, -(p.0 - mx) * sin + (p.1 - my) * cos);
            x = (x.0.min(u), x.1.max(u));
            y = (y.0.min(v), y.1.max(v));
        }
        (x, y)
    };
    // Squares show no way by how they are spread, so the smallest box decides.
    let angle = if round > 0.08 {
        let a = 0.5 * (2.0 * xy).atan2(xx - yy);
        let q = std::f64::consts::FRAC_PI_2;
        a - (a / q).round() * q
    } else {
        let size = |a: f64| {
            let (x, y) = extent(a);
            (x.1 - x.0 + 1.0) * (y.1 - y.0 + 1.0)
        };
        let best = (-22..23).map(|k| f64::from(k * 2).to_radians()).min_by(|a, b| size(*a).total_cmp(&size(*b))).unwrap_or(0.0);
        // Nearly all stand straight, and for a circle it means nothing.
        if size(best) > size(0.0) * 0.97 { 0.0 } else { best }
    };
    let angle = if angle.abs() < 2.5f64.to_radians() { 0.0 } else { angle };
    let (x, y) = extent(angle);
    // Turned points reach further than straight ones, and their rims are rough.
    let rough = 1.0 - 0.4 * (2.0 * angle).sin().abs();
    let (w, h) = (x.1 - x.0 + rough, y.1 - y.0 + rough);
    let (sin, cos) = angle.sin_cos();
    let (u, v) = ((x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0);
    let middle = (mx + u * cos - v * sin, my + u * sin + v * cos);
    let small = w.min(h);
    let gone = (w * h - n).max(0.0);
    let radius = (gone / (4.0 - std::f64::consts::PI)).sqrt();
    let part = radius / small;
    let form = if part > 0.44 { if w.max(h) / small < 1.08 { Form::Circle } else { Form::Oval } } else if part < 0.1 { Form::Rect } else { Form::RoundRect(part.min(0.5)) };
    let fits = if part > 0.5 { (1.0 - (gone - small * small * (1.0 - std::f64::consts::FRAC_PI_4)).max(0.0) / (w * h)).max(0.0) } else { 1.0 };
    (middle, (w, h), angle, form, fits)
}

fn net_at(w: &Whole, layers: &[&Gray], side: usize, x: f64, y: f64) -> u32 {
    w.nets.at(layers, side, x, y, w.per_mm * 0.15).unwrap_or(Nets::NONE)
}

pub fn find(w: &Whole) -> Pieces {
    let per_mm = w.per_mm;
    let layers = w.copper();
    let mm = |p: P| (p.0 / per_mm, p.1 / per_mm);
    let mut out = Pieces { wide: w.w as f64 / per_mm, high: w.h as f64 / per_mm, ..Pieces::default() };
    out.edge = vec![vec![(0.0, 0.0), (out.wide, 0.0), (out.wide, out.high), (0.0, out.high)]];
    let board = &w.sides[0].board;
    if board.count() < w.w * w.h {
        let mut all: Vec<_> = outlines(board, per_mm * 0.05);
        all.sort_by_key(|o| std::cmp::Reverse(o.0.len()));
        let size = |r: &[P]| { let b = bounds(r); (b.1.0 - b.0.0) * (b.1.1 - b.0.1) };
        if let Some(o) = all.into_iter().max_by(|a, b| size(&a.0).total_cmp(&size(&b.0))) {
            out.edge = std::iter::once(o.0).chain(o.1.into_iter().filter(|h| size(h) > per_mm * per_mm)).map(|r| r.into_iter().map(mm).collect()).collect();
        }
    }

    // ---- Pads, each side by itself
    let mut pads: Vec<Vec<Pad>> = Vec::new();
    for (side, s) in w.sides.iter().enumerate() {
        // Holes belong to their pads.
        let mut metal = s.seen.metal.clone();
        for j in &w.joints {
            disc(&mut metal, j.x, j.y, j.r + 1.0, |p| {
                let (x, y) = (p % w.w, p / w.w);
                let (dx, dy) = (x as f64 + 0.5 - j.x, y as f64 + 0.5 - j.y);
                let much = dx.hypot(dy).max(0.5);
                // Only where metal lies further out the same way.
                [1.5, 3.0, 4.5].iter().any(|d| s.seen.metal.is((j.x + dx / much * (j.r + d)) as isize, (j.y + dy / much * (j.r + d)) as isize))
            });
        }
        let spots = metal.spots(false);
        let mut points: Vec<Vec<P>> = vec![Vec::new(); spots.all.len()];
        for (i, n) in spots.of.iter().enumerate().filter(|(_, n)| **n != 0) {
            points[*n as usize - 1].push(((i % w.w) as f64 + 0.5, (i / w.w) as f64 + 0.5));
        }
        let least = (per_mm * 0.12).powi(2);
        pads.push(points.par_iter().filter(|p| p.len() as f64 > least).map(|p| {
            let (at, size, angle, form, fits) = pad(p);
            let inner = p.iter().min_by(|a, b| (a.0 - at.0).hypot(a.1 - at.1).total_cmp(&(b.0 - at.0).hypot(b.1 - at.1))).expect("not empty");
            let mut sides = [false; 2];
            sides[side] = true;
            Pad { sides, at, size, angle: -angle.to_degrees(), form, hole: None, off: (0.0, 0.0), net: net_at(w, &layers, side, inner.0, inner.1), fits }
        }).collect());
    }
    // ---- Holes: of a pad if they are in its middle and large enough, else a via
    let mut is_gone: Vec<Vec<bool>> = pads.iter().map(|p| vec![false; p.len()]).collect();
    for j in &w.joints {
        let of: Vec<Option<usize>> = pads.iter().enumerate().map(|(side, all)| {
            all.iter().enumerate().filter(|(n, p)| {
                let (dx, dy) = (j.x - p.at.0, j.y - p.at.1);
                let (sin, cos) = (-p.angle.to_radians()).sin_cos();
                let (u, v) = ((dx * cos + dy * sin).abs(), (-dx * sin + dy * cos).abs());
                let small = p.size.0.min(p.size.1);
                let long = p.size.0.max(p.size.1) / small;
                // A small hole in a long pad is a via in it.
                !is_gone[side][*n] && (long < 2.3 || j.r * 2.0 > small * 0.5) && u < p.size.0 / 2.0 && v < p.size.1 / 2.0 && j.r * 2.0 > small * 0.28
                    && u.min(v) < small * 0.15 && (j.r * 2.0 > small * 0.45 || u.max(v) < small * 0.15)
            }).map(|(n, _)| n).next()
        }).collect();
        let copper = |side: usize| ring(layers[side], j.x, j.y, j.r + 1.5) > 0.4 || ring(layers[side], j.x, j.y, j.r + 3.0) > 0.5;
        if let Some((side, n)) = of.iter().enumerate().find_map(|(s, n)| n.map(|n| (s, n))) {
            let mut p = pads[side][n].clone();
            p.hole = Some(j.r * 2.0);
            p.off = (j.x - p.at.0, j.y - p.at.1);
            if p.off.0.hypot(p.off.1) < per_mm * 0.06 {
                p.at = (j.x, j.y);
                p.off = (0.0, 0.0);
            }
            p.sides = [true; 2];
            if p.net == Nets::NONE {
                p.net = net_at(w, &layers, side, j.x + j.r + 2.0, j.y);
            }
            of.iter().enumerate().for_each(|(s, n)| if let Some(n) = n { is_gone[s][*n] = true });
            out.pads.push(p);
        } else if (0..layers.len()).any(copper) {
            // How far its copper goes, where no track and no area is.
            let reach: Vec<f64> = (0..layers.len()).flat_map(|s| (0..32).map(move |k| (s, k))).map(|(s, k)| {
                let (sin, cos) = (f64::from(k) * std::f64::consts::TAU / 32.0).sin_cos();
                let far = (per_mm * 0.9) as i32;
                (1..far).map(f64::from).find(|d| layers[s].at((j.x + (j.r + d) * cos) as isize, (j.y + (j.r + d) * sin) as isize) < 0.5).unwrap_or(f64::from(far))
            }).collect();
            let mut sorted = reach;
            sorted.sort_by(f64::total_cmp);
            let usual = sorted[sorted.len() / 4];
            let rim = if usual > per_mm * 0.45 { per_mm * 0.15 } else { usual.max(per_mm * 0.05) };
            let side = usize::from(!copper(0));
            out.vias.push(Via { at: (j.x, j.y), hole: j.r * 2.0, size: (j.r + rim) * 2.0, net: net_at(w, &layers, side, j.x + j.r + 1.5, j.y) });
        } else {
            out.holes.push(Hole { at: (j.x, j.y), size: j.r * 2.0 });
        }
    }
    for (all, gone) in pads.into_iter().zip(is_gone) {
        out.pads.extend(all.into_iter().zip(gone).filter(|(_, g)| !g).map(|(p, _)| p));
    }

    // ---- Tracks, and areas for all that is neither
    for (side, s) in w.sides.iter().enumerate() {
        let back = side == 1;
        let mut left = Mask { w: w.w, h: w.h, v: s.seen.copper.v.par_iter().map(|v| *v > 0.5).collect() };
        let copper = left.clone();
        // Through a hole goes what is around it.
        let mut filled = copper.clone();
        for j in &w.joints {
            disc(&mut filled, j.x, j.y, j.r + 2.0, |_| true);
        }
        let ground = Ground { copper: &filled, nets: w.nets.roots(side) };
        let strips: Vec<Strip> = s.seen.strips.par_iter().filter(|s| s.long() > s.wide * 0.4).map(|s| ground.tuned(s)).collect();
        let strips = joined(&strips, &out.pads, &out.vias, side, per_mm, &|p| net_at(w, &layers, side, p.0, p.1));
        // One that lies over what is no copper, or over another net, was understood wrongly.
        let strips: Vec<(P, P, f64)> = strips.into_par_iter().filter_map(|(new, old)| {
            let narrow = |l: (P, P, f64), t: f64| (l.0, l.1, l.2 * t);
            [new, narrow(new, 0.88), (new.0, old.1, old.2), (old.0, new.1, old.2), old, narrow(old, 0.88), narrow(old, 0.75)].into_iter().find(|l| ground.holds(l.0, l.1, l.2))
        }).collect();
        let more = 1.6;
        for t in &strips {
            line(&mut left, t.0, t.1, t.2 / 2.0 + more);
        }
        for p in out.pads.iter().filter(|p| p.sides[side]) {
            body(&mut left, p, more);
        }
        for v in &out.vias {
            disc_off(&mut left, v.at, v.size / 2.0 + more);
        }
        for h in &out.holes {
            disc_off(&mut left, h.at, h.size / 2.0 + more);
        }
        out.tracks.extend(strips.iter().map(|(a, b, wide)| {
            let net = [0.5, 0.3, 0.7, 0.1, 0.9].iter().map(|t| net_at(w, &layers, side, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)).find(|n| *n != Nets::NONE).unwrap_or(Nets::NONE);
            Track { back, from: *a, to: *b, wide: *wide, net }
        }));
        // What is left reaches a little below its neighbours, so that they hang together.
        let rest = left.opened(1.2).cleaned(((per_mm * 0.15).powi(2)) as usize);
        let rest = rest.grown(4.0).with(&copper, |a, b| a && b);
        // Small pieces that were left out, but hold others together.
        let mut drawn = Mask { w: w.w, h: w.h, v: vec![true; w.w * w.h] };
        strips.iter().for_each(|t| line(&mut drawn, t.0, t.1, t.2 / 2.0));
        out.pads.iter().filter(|p| p.sides[side]).for_each(|p| body(&mut drawn, p, 0.0));
        out.vias.iter().for_each(|v| disc_off(&mut drawn, v.at, v.size / 2.0));
        drawn.v.par_iter_mut().zip(&rest.v).for_each(|(d, r)| *d = !*d || *r);
        let rest = rest.with(&between(&copper, &drawn), |a, b| a || b);
        out.areas.extend(outlines(&rest, 0.7).into_iter().map(|(outline, holes)| {
            let size = area(&outline) - holes.iter().map(|h| area(h)).sum::<f64>();
            let at = inner(&rest, &outline);
            Area { back, net: net_at(w, &layers, side, at.0, at.1), outline, holes, size }
        }));
        out.print[side] = outlines(&s.seen.print.opened(1.0), 0.6).into_iter().map(|(outline, holes)| Area { back, net: Nets::NONE, size: area(&outline), outline, holes }).collect();
    }
    // ---- Millimetres
    for p in &mut out.pads {
        (p.at, p.size, p.off) = (mm(p.at), mm(p.size), mm(p.off));
        p.hole = p.hole.map(|h| h / per_mm);
    }
    for v in &mut out.vias {
        v.at = mm(v.at);
        v.hole /= per_mm;
        v.size /= per_mm;
    }
    for h in &mut out.holes {
        h.at = mm(h.at);
        h.size /= per_mm;
    }
    for t in &mut out.tracks {
        (t.from, t.to) = (mm(t.from), mm(t.to));
        t.wide /= per_mm;
    }
    for a in out.areas.iter_mut().chain(out.print.iter_mut().flatten()) {
        a.outline.iter_mut().chain(a.holes.iter_mut().flatten()).for_each(|p| *p = mm(*p));
        a.size /= per_mm * per_mm;
    }
    out
}

fn area(r: &[P]) -> f64 {
    (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>().abs() / 2.0
}

/// A point that is surely in it.
fn inner(m: &Mask, outline: &[P]) -> P {
    let p = outline[0];
    (1..6)
        .flat_map(|r| (0..16).map(move |k| (f64::from(r), f64::from(k) * 0.3927)))
        .map(|(r, a)| (p.0 + r * a.cos(), p.1 + r * a.sin()))
        .filter(|q| m.is(q.0 as isize, q.1 as isize))
        .max_by_key(|q| (-2..3).flat_map(|y| (-2..3).map(move |x| (x, y))).filter(|(x, y)| m.is(q.0 as isize + x, q.1 as isize + y)).count())
        .unwrap_or(p)
}

fn ring(g: &Gray, x: f64, y: f64, r: f64) -> f64 {
    let hits = (0..32).filter(|k| {
        let (sin, cos) = (f64::from(*k) * std::f64::consts::TAU / 32.0).sin_cos();
        g.at((x + r * cos) as isize, (y + r * sin) as isize) > 0.5
    });
    hits.count() as f64 / 32.0
}

fn each(m: &Mask, lo: P, hi: P) -> impl Iterator<Item = (usize, P)> + use<> {
    let (w, h) = (m.w, m.h);
    let x = lo.0.max(0.0) as usize..((hi.0 + 1.0).max(0.0) as usize).min(w);
    (lo.1.max(0.0) as usize..((hi.1 + 1.0).max(0.0) as usize).min(h)).flat_map(move |y| x.clone().map(move |x| (y * w + x, (x as f64 + 0.5, y as f64 + 0.5))))
}

fn disc(m: &mut Mask, x: f64, y: f64, r: f64, only: impl Fn(usize) -> bool) {
    for (i, p) in each(m, (x - r, y - r), (x + r, y + r)) {
        if (p.0 - x).hypot(p.1 - y) <= r && only(i) {
            m.v[i] = true;
        }
    }
}

fn disc_off(m: &mut Mask, at: P, r: f64) {
    for (i, p) in each(m, (at.0 - r, at.1 - r), (at.0 + r, at.1 + r)) {
        if (p.0 - at.0).hypot(p.1 - at.1) <= r {
            m.v[i] = false;
        }
    }
}

fn line(m: &mut Mask, a: P, b: P, r: f64) {
    for (i, p) in each(m, (a.0.min(b.0) - r, a.1.min(b.1) - r), (a.0.max(b.0) + r, a.1.max(b.1) + r)) {
        if to_line(p, a, b).0 <= r {
            m.v[i] = false;
        }
    }
}

fn body(m: &mut Mask, pad: &Pad, more: f64) {
    let r = pad.size.0.hypot(pad.size.1) / 2.0 + more;
    let (sin, cos) = (-pad.angle.to_radians()).sin_cos();
    for (i, p) in each(m, (pad.at.0 - r, pad.at.1 - r), (pad.at.0 + r, pad.at.1 + r)) {
        let (dx, dy) = (p.0 - pad.at.0, p.1 - pad.at.1);
        let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
        let is_in = match pad.form {
            Form::Circle => dx.hypot(dy) < pad.size.0 / 2.0 + more,
            _ => u.abs() < pad.size.0 / 2.0 + more && v.abs() < pad.size.1 / 2.0 + more,
        };
        if is_in {
            m.v[i] = false;
        }
    }
}

/// How far from a line, and where along it, from 0 to 1.
pub fn to_line(p: P, a: P, b: P) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
    ((p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t), t)
}

/// The strips with their ends where they belong: in the middle of pads and vias, and on each other.
fn joined(strips: &[Strip], pads: &[Pad], vias: &[Via], side: usize, per_mm: f64, net: &(dyn Fn(P) -> u32 + Sync)) -> Vec<((P, P, f64), (P, P, f64))> {
    // Where it is, how far it reaches, its net, half its size and its angle.
    let places: Vec<(P, f64, u32, P, f64)> = pads
        .iter()
        .filter(|p| p.sides[side])
        .map(|p| (p.at, p.size.0.hypot(p.size.1) / 2.0, p.net, (p.size.0 / 2.0, p.size.1 / 2.0), p.angle))
        .chain(vias.iter().map(|v| (v.at, v.size / 2.0, v.net, (v.size * 0.45, v.size * 0.45), 0.0)))
        .collect();
    let cell = per_mm * 3.0;
    let key = |p: P| ((p.0 / cell).floor() as i32, (p.1 / cell).floor() as i32);
    let mut near: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
    for (n, (at, r, ..)) in places.iter().enumerate() {
        let (lo, hi) = (key((at.0 - r, at.1 - r)), key((at.0 + r, at.1 + r)));
        (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))).for_each(|k| near.entry(k).or_default().push(n));
    }
    let mut lines: Vec<(P, P, f64)> = strips.iter().map(|s| (s.a, s.b, s.wide)).collect();
    let fixed = lines.clone();
    let own: Vec<u32> = fixed.par_iter().map(|(a, b, _)| {
        [0.5, 0.3, 0.7, 0.1, 0.9].iter().map(|t| net((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))).find(|n| *n != Nets::NONE).unwrap_or(Nets::NONE)
    }).collect();
    let mut by_cell: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
    for (n, (a, b, _)) in fixed.iter().enumerate() {
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let steps = (long / (cell * 0.5)).ceil() as usize + 1;
        let mut last = None;
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let c = key((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            if last != Some(c) {
                by_cell.entry(c).or_default().push(n);
                last = Some(c);
            }
        }
    }
    let around = |map: &std::collections::HashMap<(i32, i32), Vec<usize>>, p: P| {
        let (x, y) = key(p);
        let mut all: Vec<usize> = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))).filter_map(|k| map.get(&k)).flatten().copied().collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    lines.par_iter_mut().enumerate().for_each(|(n, l)| {
        let (a, b, wide) = fixed[n];
        let long = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
        for (is_b, end, (dx, dy)) in [(false, a, ((a.0 - b.0) / long, (a.1 - b.1) / long)), (true, b, ((b.0 - a.0) / long, (b.1 - a.1) / long))] {
            // A pad or a via ahead takes the end into its middle, if the line goes there.
            let place = around(&near, end).into_iter().map(|n| places[n]).filter(|p| p.2 == own[n]).filter_map(|(at, _, _, half, angle)| {
                let (sin, cos) = (-angle.to_radians()).sin_cos();
                let inside = |q: P| {
                    let (x, y) = (q.0 - at.0, q.1 - at.1);
                    (x * cos + y * sin).abs() < half.0 - 2.0 && (-x * sin + y * cos).abs() < half.1 - 2.0
                };
                let along = |t: f64| (end.0 + dx * t, end.1 + dy * t);
                // From a little before the end up to where it still seems to lead there.
                let first = (0..).map(|k| f64::from(k) - wide).take_while(|t| *t < wide + per_mm * 0.3).find(|t| inside(along(*t)))?;
                let ahead = (at.0 - end.0) * dx + (at.1 - end.1) * dy;
                let off = ((at.0 - end.0) * dy - (at.1 - end.1) * dx).abs();
                // Long pads are often met away from their middle.
                let to = if off < (wide * 0.25).min(half.0.min(half.1) * 0.3).max(1.5) && ahead > first - 1.0 {
                    at
                } else {
                    let last = (1..).map(|k| first + f64::from(k)).find(|t| !inside(along(*t))).unwrap_or(first);
                    along((first + (half.0.min(half.1) * 0.7).min((last - first) * 0.5)).max(0.0))
                };
                Some((first, to))
            }).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, to)) = place {
                if is_b { l.1 = to } else { l.0 = to }
                continue;
            }
            // Another strip: both go to where they meet.
            let best = around(&by_cell, end).into_iter().filter(|m| *m != n && own[*m] == own[n]).filter_map(|m| {
                let (c, d, other) = fixed[m];
                let (ex, ey) = (d.0 - c.0, d.1 - c.1);
                let much = ex.hypot(ey).max(1e-9);
                let (ex, ey) = (ex / much, ey / much);
                let reach = wide.max(other) * 0.8 + per_mm * 0.3;
                if to_line(end, c, d).0 > reach {
                    return None;
                }
                let cross = dx * ey - dy * ex;
                if cross.abs() < 0.2 {
                    // In one line: the nearer end.
                    let e = if (c.0 - end.0).hypot(c.1 - end.1) < (d.0 - end.0).hypot(d.1 - end.1) { c } else { d };
                    let gap = (e.0 - end.0).hypot(e.1 - end.1);
                    let ahead = (e.0 - end.0) * dx + (e.1 - end.1) * dy;
                    return (gap < reach && ahead > -wide).then_some((gap + per_mm * 0.1, e));
                }
                let t = ((c.0 - end.0) * ey - (c.1 - end.1) * ex) / cross;
                let at = (end.0 + dx * t, end.1 + dy * t);
                (t > -wide && t < reach * 1.3 && to_line(at, c, d).0 < reach).then_some((t.abs(), at))
            }).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, to)) = best {
                if is_b { l.1 = to } else { l.0 = to }
            }
        }
    });
    lines.into_iter().zip(fixed).filter(|(l, _)| (l.0.0 - l.1.0).hypot(l.0.1 - l.1.1) > per_mm * 0.05).collect()
}

/// Pieces of copper that touch two or more of the things drawn, which do not touch each other.
fn between(copper: &Mask, drawn: &Mask) -> Mask {
    let of = drawn.spots(false);
    let left = copper.with(drawn, |c, d| c && !d);
    let pieces = left.spots(true);
    let w = copper.w;
    let mut meets: Vec<[u32; 2]> = vec![[0; 2]; pieces.all.len() + 1];
    for (i, n) in pieces.of.iter().enumerate().filter(|(_, n)| **n != 0) {
        for dy in -2isize..=2 {
            for dx in -2isize..=2 {
                let (x, y) = ((i % w) as isize + dx, (i / w) as isize + dy);
                if x < 0 || y < 0 || x as usize >= w || y as usize >= copper.h {
                    continue;
                }
                let d = of.of[y as usize * w + x as usize];
                let m = &mut meets[*n as usize];
                if d != 0 && m[0] == 0 {
                    m[0] = d;
                } else if d != 0 && m[0] != d {
                    m[1] = d;
                }
            }
        }
    }
    let wanted = Mask { w, h: copper.h, v: pieces.of.iter().map(|n| *n != 0 && meets[*n as usize][1] != 0).collect() };
    wanted.grown(5.0).with(copper, |a, b| a && b)
}

/// What the figures have to lie on.
struct Ground<'a> {
    copper: &'a Mask,
    nets: &'a [u32],
}

impl Ground<'_> {
    /// Moved into the middle of its copper, and as wide as that.
    fn tuned(&self, s: &Strip) -> Strip {
        let (long, (dx, dy)) = (s.long(), s.way());
        let n = (long / 2.0).clamp(3.0, 200.0) as usize;
        let far = s.wide * 1.5 + 3.0;
        let mut cuts: Vec<(f64, f64)> = (0..n).filter_map(|k| {
            let t = long * (0.1 + 0.8 * (k as f64 + 0.5) / n as f64);
            let (x, y) = (s.a.0 + dx * t, s.a.1 + dy * t);
            let reach = |side: f64| {
                let mut r = 0.0;
                while r < far && self.copper.is((x - dy * r * side).floor() as isize, (y + dx * r * side).floor() as isize) {
                    r += 0.5;
                }
                r
            };
            let (left, right) = (reach(1.0), reach(-1.0));
            (left > 0.0 && left < far && right < far).then_some((left + right - 0.5, (left - right) / 2.0))
        }).collect();
        if cuts.len() * 3 < n {
            return s.clone();
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Things that join make it seem wider, never narrower.
        let wide = cuts[cuts.len() * 2 / 5].0;
        let mut off: Vec<f64> = cuts[..cuts.len() * 3 / 5 + 1].iter().map(|c| c.1).collect();
        off.sort_by(f64::total_cmp);
        let off = off[off.len() / 2];
        if wide > s.wide * 1.5 || wide < s.wide * 0.5 || off.abs() > s.wide * 0.4 {
            return s.clone();
        }
        let moved = |p: P| (p.0 - dy * off, p.1 + dx * off);
        Strip { a: moved(s.a), b: moved(s.b), wide, ..s.clone() }
    }

    /// Whether there is copper below all of it, and of one net only.
    fn holds(&self, a: P, b: P, wide: f64) -> bool {
        let r = wide / 2.0;
        let (mut all, mut copper) = (0, 0);
        let mut of: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for (i, p) in each(self.copper, (a.0.min(b.0) - r, a.1.min(b.1) - r), (a.0.max(b.0) + r, a.1.max(b.1) + r)) {
            if to_line(p, a, b).0 <= r {
                all += 1;
                if self.copper.v[i] {
                    copper += 1;
                    if self.nets[i] == Nets::NONE { copper -= 1; all -= 1 } else { *of.entry(self.nets[i]).or_default() += 1 }
                }
            }
        }
        let most = of.values().copied().max().unwrap_or(0);
        copper * 100 >= all * 88 && (copper - most) * 200 <= all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(is: impl Fn(f64, f64) -> bool) -> Vec<P> {
        (0..100).flat_map(|y| (0..100).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5))).filter(|p| is(p.0 - 50.0, p.1 - 50.0)).collect()
    }

    #[test]
    fn pads_get_back_their_form_and_size() {
        let (at, size, angle, form, _) = pad(&points(|x, y| x.abs() < 20.0 && y.abs() < 10.0));
        assert!((at.0 - 50.0).abs() < 0.3 && (size.0 - 40.0).abs() < 1.1 && (size.1 - 20.0).abs() < 1.1 && angle == 0.0 && form == Form::Rect);
        assert_eq!(pad(&points(|x, y| x.hypot(y) < 20.0)).3, Form::Circle);
        assert_eq!(pad(&points(|x, y| (x.abs() - 15.0).max(0.0).hypot(y) < 12.0)).3, Form::Oval);
        let (sin, cos) = 30f64.to_radians().sin_cos();
        let (_, size, angle, ..) = pad(&points(|x, y| (x * cos + y * sin).abs() < 25.0 && (y * cos - x * sin).abs() < 8.0));
        assert!((angle.to_degrees() - 30.0).abs() < 1.5 && (size.0 - 50.0).abs() < 2.0 && (size.1 - 16.0).abs() < 2.0, "{size:?} {angle}");
    }

    #[test]
    fn an_outline_has_its_hole() {
        let m = Mask { w: 60, h: 40, v: (0..2400).map(|i| { let (x, y) = (i % 60, i / 60); (5..55).contains(&x) && (5..35).contains(&y) && !((20..30).contains(&x) && (10..20).contains(&y)) }).collect() };
        let all = outlines(&m, 0.7);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1.len(), 1);
        assert!((area(&all[0].0) - 1500.0).abs() < 30.0, "{all:?}");
        assert!((area(&all[0].1[0]) - 100.0).abs() < 12.0);
    }
}
