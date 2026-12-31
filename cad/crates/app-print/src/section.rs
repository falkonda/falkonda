//! Cuts a skin at the middle of every layer.
use crate::area::{Area, Ring, U, clean, size};
use crate::settings::Settings;
use crate::skin::{Knife, Skin};
use crate::work::Watch;
use rayon::prelude::*;
use std::collections::HashMap;

/// The different outlines there are, which one each layer has, and how often an outline did not close by itself.
pub fn sections(s: &Skin, mid: &[f64], o: &Settings, watch: &Watch) -> Option<(Vec<Area>, Vec<usize>, usize)> {
    let (n, nt) = (mid.len(), s.tri.len());
    if n == 0 { return Some((vec![], vec![], 0)); }
    // the first layer each triangle reaches, and the first it does not reach any more
    let span: Vec<(u32, u32)> = (0..nt).into_par_iter().map(|t| { let of = |z: f64| mid.partition_point(|m| *m <= z) as u32; (of(s.low(t)), of(s.high(t))) }).collect();
    let mut first = vec![0u32; n + 1];
    let (mut change, mut lean) = (vec![false; n + 1], vec![0i64; n + 1]);
    change[0] = true;
    for (t, (a, b)) in span.iter().enumerate() {
        if a >= b { continue; }
        first[*a as usize + 1] += 1;
        change[*a as usize] = true;
        change[*b as usize] = true;
        if s.up[t].abs() > 2e-5 { lean[*a as usize] += 1; lean[*b as usize] -= 1; }
    }
    for i in 1..=n { first[i] += first[i - 1]; lean[i] += lean[i - 1]; }
    let (mut to, mut born) = (first.clone(), vec![0u32; first[n] as usize]);
    for (t, (a, b)) in span.iter().enumerate() { if a < b { let k = &mut to[*a as usize]; born[*k as usize] = t as u32; *k += 1; } }
    // layers that meet nothing but the same upright faces have the same section
    let fresh: Vec<usize> = (0..n).filter(|i| change[*i] || lean[*i] > 0).collect();
    let many = fresh.len().div_ceil(rayon::current_num_threads() * 4).clamp(1, 64);
    let cuts: Vec<Vec<(Area, usize)>> = fresh.par_chunks(many).map(|c| {
        let mut knife = Knife::new(s, &s.x);
        let mut act: Vec<u32> = (0..nt as u32).filter(|t| { let (a, b) = span[*t as usize]; (a as usize) < c[0] && b as usize > c[0] }).collect();
        let mut from = c[0];
        c.iter().map(|i| {
            if watch.stopped() { return (vec![], 0); }
            act.retain(|t| span[*t as usize].1 as usize > *i);
            act.extend(born[first[from] as usize..first[i + 1] as usize].iter().filter(|t| span[**t as usize].1 as usize > *i));
            from = i + 1;
            let (l, open) = knife.cut(mid[*i], &act);
            let mut l = wider(clean(&l), o.hole);
            // equal outlines have to look equal: every loop begins at its lowest corner
            for r in &mut l { let k = (0..r.len()).min_by_key(|k| (r[*k][1], r[*k][0])).unwrap_or(0); r.rotate_left(k); }
            (l, open)
        }).collect()
    }).collect();
    if watch.stopped() { return None; }
    let (mut book, mut shapes, mut gid, mut open): (HashMap<Area, usize>, Vec<Area>, _, _) = (HashMap::new(), vec![], vec![0; n], 0);
    let mut at = 0;
    for (l, bad) in cuts.into_iter().flatten() {
        open += bad;
        let g = *book.entry(l).or_insert_with_key(|l| { shapes.push(l.clone()); shapes.len() - 1 });
        let end = fresh.get(at + 1).copied().unwrap_or(n);
        gid[fresh[at]..end].fill(g);
        at += 1;
    }
    watch.at(0.15);
    Some((shapes, gid, open))
}

/// Round holes come out too small, so they are drawn wider, by as much as is asked for across.
fn wider(l: Area, by: f64) -> Area {
    if by <= 0.0 { return l; }
    let mut some = false;
    let l: Area = l.into_iter().map(|r| match round_hole(&r) { Some((c, d)) => { some = true; let f = 1.0 + by * U / d; r.iter().map(|p| [(c[0] + (p[0] as f64 - c[0]) * f).round() as i64, (c[1] + (p[1] as f64 - c[1]) * f).round() as i64]).collect() } None => r }).collect();
    if some { clean(&l) } else { l }
}
/// The middle and the width of a loop that is a round hole.
pub fn round_hole(r: &Ring) -> Option<([f64; 2], f64)> {
    if r.len() < 8 || size(r) >= 0.0 { return None; }
    // the corners may stand unevenly, so the middle is that of the box
    let b = crate::area::bounds(r);
    let c = [(b[0] + b[2]) as f64 / 2.0, (b[1] + b[3]) as f64 / 2.0];
    let far = |p: &[i64; 2]| (p[0] as f64 - c[0]).hypot(p[1] as f64 - c[1]);
    let (lo, hi) = r.iter().map(far).fold((f64::INFINITY, 0.0f64), |a, v| (a.0.min(v), a.1.max(v)));
    // no side cuts deeper than an eight-cornered hole would, so a hexagon or a slot is none
    let deep = (0..r.len()).map(|i| { let (p, q) = (r[i], r[(i + 1) % r.len()]); (((p[0] + q[0]) as f64 / 2.0) - c[0]).hypot((p[1] + q[1]) as f64 / 2.0 - c[1]) }).fold(f64::INFINITY, f64::min);
    (hi - lo < 0.02 * U + 0.015 * hi && deep > 0.92 * hi).then_some((c, 2.0 * hi))
}
