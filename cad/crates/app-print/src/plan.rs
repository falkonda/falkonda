//! What changes along the height and from place to place: how thick each layer is, and the places where something else is wanted.
use crate::area::{Area, U};
use crate::settings::{Does, Settings};
use crate::skin::{Place, Skin, placed};
use std::f64::consts::TAU;

/// Steps of the height in which the slope of the skin is looked at, mm.
const STEP: f64 = 0.02;

/// The upper side of every layer and its thickness.
pub fn heights(skins: &[Skin], o: &Settings) -> (Vec<f64>, Vec<f64>) {
    let high = skins.iter().filter(|s| !s.tri.is_empty()).map(|s| s.hi[2]).fold(0.0, f64::max);
    let (mut tops, mut thick) = (vec![], vec![]);
    if high <= 0.0 { return (tops, thick); }
    tops.push(o.first);
    thick.push(o.first);
    if o.vary.is_none() && o.bands.is_empty() {
        while tops.len() < 30_000 { let z = o.first + tops.len() as f64 * o.layer; if z - o.layer / 2.0 >= high - 1e-6 { break; } tops.push(z); thick.push(o.layer); }
        return (tops, thick);
    }
    // how thick a layer may be at each height: what leans needs thin ones, or its steps show
    let n = (high / STEP).ceil() as usize + 1;
    let mut may = vec![o.layer; n];
    let mut flats: Vec<f64> = vec![];
    if let Some([lo, hi]) = o.vary {
        may.fill(hi);
        let fine = 0.45 * o.layer;
        let mut l: Vec<(f64, f64, f64)> = vec![];
        for s in skins { for t in 0..s.tri.len() {
            let (a, b, up) = (s.low(t), s.high(t), s.up[t].abs());
            if up > 0.9995 { flats.push(a); } else if up > fine / hi && b - a > 1e-4 { l.push((up, a, b)); }
        } }
        // the flattest first, each place is filled once: `next` skips what is filled
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut next: Vec<u32> = (0..=n as u32).collect();
        fn find(next: &mut [u32], mut i: usize) -> usize { while next[i] as usize != i { next[i] = next[next[i] as usize]; i = next[i] as usize; } i }
        for (up, a, b) in l { let mut i = find(&mut next, (a / STEP) as usize); while i < n && i as f64 * STEP < b { may[i] = (fine / up).clamp(lo, hi); next[i] = i as u32 + 1; i = find(&mut next, i); } }
        // thickness changes gently from layer to layer
        for i in 1..n { may[i] = may[i].min(may[i - 1] + 0.2 * STEP); }
        for i in (1..n).rev() { may[i - 1] = may[i - 1].min(may[i] + 0.2 * STEP); }
        flats.sort_by(f64::total_cmp);
        flats.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    }
    for (i, m) in may.iter_mut().enumerate() { let z = i as f64 * STEP; if let Some(b) = o.bands.iter().rev().find(|b| z >= b.from - 1e-6 && z < b.to - 1e-6) { *m = b.layer.clamp(0.04, o.width * 0.9); } }
    let least = o.vary.map_or(0.04, |v| v[0]).min(o.bands.iter().map(|b| b.layer).fold(f64::INFINITY, f64::min)).max(0.04);
    while tops.len() < 30_000 {
        let z = tops[tops.len() - 1];
        let mut h = may[((z + 1e-6) / STEP) as usize % n.max(1)];
        // as thick as everything it passes allows
        for i in ((z + 1e-6) / STEP) as usize..n { if i as f64 * STEP >= z + h - 1e-6 { break; } h = h.min(may[i].max(i as f64 * STEP - z)); }
        h = (h * 100.0 + 1e-6).floor() / 100.0;
        // a flat face gets a layer that ends right there
        if let Some(f) = flats.iter().find(|f| **f > z + 0.3 * least) && *f < z + 2.0 * h { let d = f - z; h = if d <= h * 1.05 { d } else { d / 2.0 }; }
        let h = h.max(least * 0.6);
        if z + h / 2.0 >= high - 1e-6 { break; }
        tops.push(z + h);
        thick.push(h);
    }
    (tops, thick)
}

/// Where a ball cuts through a layer.
#[derive(Clone, Debug)]
pub struct Spot { pub area: Area, pub mid: [f64; 2], pub does: Does }
/// The places that matter at every layer.
pub fn places(at: &[Place], mid: &[f64], o: &Settings) -> Vec<Vec<Spot>> {
    let mut out = vec![vec![]; mid.len()];
    for (z, at) in o.zones.iter().flat_map(|z| at.iter().map(move |a| (z, a))) {
        let c = placed(at, z.at);
        for (i, h) in mid.iter().enumerate() {
            let q = z.r * z.r - (h - c[2]) * (h - c[2]);
            if q <= 0.01 { continue; }
            let r = q.sqrt();
            out[i].push(Spot { area: vec![(0..48).map(|k| { let a = k as f64 / 48.0 * TAU; [((c[0] + r * a.cos()) * U).round() as i64, ((c[1] + r * a.sin()) * U).round() as i64] }).collect()], mid: [c[0], c[1]], does: z.does });
        }
    }
    out
}
