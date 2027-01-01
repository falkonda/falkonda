//! Finds holes: round spots in pads, and the small dots of vias. What is a hole shows on both sides.

use crate::pic::{Gray, Mask, Pic};
use crate::see::Seen;
use rayon::prelude::*;

/// A round spot that may be a hole, in points of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    /// Metal stands around it.
    pub in_pad: bool,
    /// From 0 to 1.
    pub sure: f64,
}

fn round(s: &crate::pic::Spot) -> f64 {
    let (w, h) = (s.wide() as f64, s.high() as f64);
    let full = s.size as f64 / (std::f64::consts::FRAC_PI_4 * w * h);
    let even = w.min(h) / w.max(h);
    // A full round one is 1 in both.
    (1.0 - (1.0 - full).abs() * 2.0).clamp(0.0, 1.0) * ((even - 0.5) * 2.0).clamp(0.0, 1.0)
}

fn middle(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = v.len() / 2;
    *v.select_nth_unstable_by(i, f32::total_cmp).1
}

/// The round spots of one side.
pub fn dots(pic: &Pic, s: &Seen) -> Vec<Dot> {
    let (w, h) = (pic.w, pic.h);
    let mm = s.per_mm;
    let light = Gray { w, h, v: pic.light().v.par_iter().map(|v| (v + 0.03).ln()).collect() }.blurred((mm * 0.02).max(0.6));
    let mut out = in_pads(&light, s);
    // Vias in which something bright can be seen look like tiny pads.
    let tiny: Vec<Dot> = s.metal.spots(true).all.iter().filter_map(|p| {
        let d = (p.size as f64 / std::f64::consts::FRAC_PI_4).sqrt();
        let is_one = (0.1 * mm..0.65 * mm).contains(&d) && round(p) > 0.5 && !out.iter().any(|o| (o.x - p.middle.0).hypot(o.y - p.middle.1) < d / 2.0);
        is_one.then_some(Dot { x: p.middle.0, y: p.middle.1, r: d / 2.0, in_pad: false, sure: round(p) * 0.7 })
    }).collect();
    out.extend(tiny);
    // Small spots that are neither lacquer nor print, and darker than what is around them.
    let under = Gray { w, h, v: light.v.par_iter().zip(&light.blurred(mm * 0.28).v).map(|(a, b)| b - a).collect() };
    let small = Mask { w, h, v: under.v.par_iter().zip(&s.metal.v).map(|(u, m)| *u > 0.16 && !m).collect() };
    let spots = small.spots(false);
    let around = |x: f64, y: f64, r: f64, g: &Gray| {
        (0..16).map(|i| {
            let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 16.0).sin_cos();
            g.at((x + r * cos).floor() as isize, (y + r * sin).floor() as isize)
        }).sum::<f32>() / 16.0
    };
    for p in &spots.all {
        let d = (p.size as f64 / std::f64::consts::FRAC_PI_4).sqrt();
        let fit = round(p);
        if !(0.11 * mm..0.9 * mm).contains(&d) || p.size < 6 || fit < 0.45 {
            continue;
        }
        let (x, y) = p.middle;
        let ring = f64::from(around(x, y, d / 2.0 + mm * 0.09, &s.copper));
        if ring < 0.45 {
            continue;
        }
        out.push(Dot { x, y, r: d / 2.0, in_pad: false, sure: fit * ring.min(1.0) });
    }
    // Large ones without metal: screws go there.
    let bare = s.dark.with(&s.metal, |a, b| a || b).with(&s.print, |a, b| a || b).closed(mm * 0.05).spots(true);
    for p in &bare.all {
        let d = p.wide().max(p.high()) as f64;
        if d > 1.3 * mm && d < 9.0 * mm && round(p) > 0.8 && !out.iter().any(|o| (o.x - p.middle.0).hypot(o.y - p.middle.1) < d / 2.0) {
            let (x, y) = p.middle;
            let (c, r) = (light.at(x as isize, y as isize), around(x, y, d / 2.0 + mm * 0.2, &light));
            out.push(Dot { x, y, r: (p.size as f64 / std::f64::consts::PI).sqrt(), in_pad: false, sure: if (c - r).abs() > 0.25 { 0.8 } else { 0.3 } });
        }
    }
    out
}

/// Holes in pads: darker than the metal around them, or otherwise unlike it if something bright lies behind.
fn in_pads(light: &Gray, s: &Seen) -> Vec<Dot> {
    let w = light.w;
    let mm = s.per_mm;
    // What metal goes around and is no lacquer belongs to it here.
    let gaps = s.metal.not().spots(false);
    let mut coated = vec![0usize; gaps.all.len()];
    gaps.of.iter().zip(&s.lacquer.v).filter(|(n, l)| **n != 0 && **l).for_each(|(n, _)| coated[*n as usize - 1] += 1);
    let mut whole = s.metal.clone();
    for (i, n) in gaps.of.iter().enumerate().filter(|(_, n)| **n != 0) {
        let g = &gaps.all[*n as usize - 1];
        whole.v[i] |= (g.size as f64) < (mm * 6.5).powi(2) * 0.8 && coated[*n as usize - 1] * 2 < g.size;
    }
    let depth = whole.depth();
    let parts = whole.spots(true);
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); parts.all.len()];
    for (i, n) in parts.of.iter().enumerate().filter(|(_, n)| **n != 0) {
        of[*n as usize - 1].push(i);
    }
    of.par_iter()
        .zip(&parts.all)
        .flat_map_iter(|(own, spot)| {
            let (bw, bh) = (spot.wide(), spot.high());
            if bw.min(bh) < (mm * 0.3) as usize {
                return Vec::new();
            }
            let rim: Vec<f32> = own.iter().filter(|i| (1.5..mm as f32 * 0.16 + 1.5).contains(&depth.v[**i])).map(|i| light.v[*i]).collect();
            let usual = middle(rim.clone());
            let off = middle(rim.iter().map(|v| (v - usual).abs()).collect()) * 1.5;
            let mut inner: Vec<f32> = own.iter().filter(|i| depth.v[**i] > mm as f32 * 0.12).map(|i| light.v[*i]).collect();
            inner.sort_by(f32::total_cmp);
            let share = |s: f64| inner.get((inner.len() as f64 * s) as usize).copied().unwrap_or(usual);
            let find = |is_odd: &dyn Fn(f32) -> bool| {
                let mut odd = Mask::new(bw + 2, bh + 2);
                for i in own {
                    let (x, y) = (i % w - spot.x.0 + 1, i / w - spot.y.0 + 1);
                    odd.v[y * (bw + 2) + x] = is_odd(light.v[*i]) && depth.v[*i] > 2.0;
                }
                let all = odd.closed(mm * 0.06).opened(mm * 0.06).spots(false).all;
                all.into_iter().filter_map(|p| {
                    let d = (p.size as f64 / std::f64::consts::FRAC_PI_4).sqrt();
                    let fit = round(&p).max(long(&p));
                    let at = (p.middle.0 - 1.0 + spot.x.0 as f64, p.middle.1 - 1.0 + spot.y.0 as f64);
                    (d > mm * 0.2 && fit > 0.5).then_some(Dot { x: at.0, y: at.1, r: d / 2.0, in_pad: true, sure: fit })
                }).collect::<Vec<_>>()
            };
            // A few points in a hundred are enough, as large pads can have small holes.
            let low = share(0.03);
            if usual - low > (off * 2.5).max(0.3) {
                let middle = (usual + low) / 2.0;
                let dark = find(&|v| v < middle);
                if !dark.is_empty() {
                    return dark;
                }
            }
            let limit = (off * 3.5).max(0.25);
            find(&|v| (v - usual).abs() > limit)
        })
        .collect()
}

/// How much a spot is like a slot, along the picture's sides.
fn long(s: &crate::pic::Spot) -> f64 {
    let (w, h) = (s.wide().max(s.high()) as f64, s.wide().min(s.high()) as f64);
    let area = (w - h) * h + h * h * std::f64::consts::FRAC_PI_4;
    if w > h * 4.0 { 0.0 } else { (1.0 - (1.0 - s.size as f64 / area).abs() * 3.0).clamp(0.0, 1.0) * 0.9 }
}
