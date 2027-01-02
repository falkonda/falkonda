//! Reads G-code back, also that of others, and works out from the text alone what a printer would do. A second way to every number, for tests.
use crate::motion::Corner;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;

#[derive(Default, Debug)]
pub struct Read {
    /// Seconds, mm³ laid, how often the filament is pulled back, heights with strands.
    pub time: f64, pub vol: f64, pub pulls: usize, pub layers: usize,
    /// For each kind of strand: mm, mm³, seconds.
    pub by: BTreeMap<String, [f64; 3]>,
    /// Left, front, right and back of all strands, without those of the start.
    pub box_: [f64; 4],
    /// Only if asked for.
    pub strands: Vec<Strand>, pub kinds: Vec<String>,
}
/// A straight piece: its two ends, its height, mm² of cut, kind, and how thick its layer is as far as the text says.
#[derive(Clone, Copy, Debug)]
pub struct Strand { pub a: [f64; 2], pub b: [f64; 2], pub z: f64, pub cut: f64, pub kind: usize, pub h: f64 }
struct Move { d: [f64; 3], e: f64, l: f64, v: f64, a: f64, kind: usize }

/// `accel` = where the text says none, `pull` = that of the filament alone.
pub fn read(s: &str, accel: f64, corner: Corner, keep: bool) -> Read {
    let (mut p, mut e, mut f, mut a, mut at) = ([0.0f64; 3], 0.0f64, 1500.0f64, [accel; 2], false);
    let (mut kinds, mut kind) = (vec!["moves".to_owned()], 0);
    let (mut moves, mut high): (Vec<Move>, f64) = (vec![], 0.2);
    let mut r = Read { box_: [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], ..Read::default() };
    let (mut heights, mut flat): (Vec<i64>, bool) = (vec![], true);
    for line in s.lines() {
        if let Some(k) = line.strip_prefix(";TYPE:") { kind = kinds.iter().position(|q| q == k).unwrap_or_else(|| { kinds.push(k.to_owned()); kinds.len() - 1 }); at = k != "Custom"; continue; }
        if let Some(v) = line.strip_prefix(";HEIGHT:").and_then(|v| v.trim().parse().ok()) { high = v; continue; }
        let c = line.split(';').next().unwrap_or("").trim();
        let mut w = c.split_whitespace();
        let Some(cmd) = w.next() else { continue };
        let arg = |k: char| c.split_whitespace().skip(1).find_map(|t| t.strip_prefix(k).and_then(|v| v.parse::<f64>().ok()));
        match cmd {
            "M204" => { if let Some(v) = arg('S') { a = [v, v]; } if let Some(v) = arg('P') { a[0] = v; } if let Some(v) = arg('T') { a[1] = v; } }
            "G92" => if let Some(v) = arg('E') { e = v; },
            "M82" => flat = false,
            "M83" => flat = true,
            "G0" | "G1" => {
                if let Some(v) = arg('F') { f = v; }
                let q = [arg('X').unwrap_or(p[0]), arg('Y').unwrap_or(p[1]), arg('Z').unwrap_or(p[2])];
                let de = arg('E').map_or(0.0, |v| if flat { v } else { let d = v - e; e = v; d });
                let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let laid = de > 0.0 && l > 0.0;
                if l == 0.0 && de < 0.0 { r.pulls += 1; }
                if laid && at {
                    let z = (q[2] * 1000.0).round() as i64;
                    if heights.last() != Some(&z) { heights.push(z); }
                    for v in [p, q] { r.box_ = [r.box_[0].min(v[0]), r.box_[1].min(v[1]), r.box_[2].max(v[0]), r.box_[3].max(v[1])]; }
                    if keep { r.strands.push(Strand { a: [p[0], p[1]], b: [q[0], q[1]], z: q[2], cut: de * PI * 1.75 * 1.75 / 4.0 / l, kind, h: high }); }
                }
                if l > 0.0 || de != 0.0 { let m = if l > 0.0 { l } else { de.abs() }; moves.push(Move { d: d.map(|v| if l > 0.0 { v / l } else { 0.0 }), e: de, l: m, v: f / 60.0, a: if l == 0.0 { 3000.0 } else if d[2] != 0.0 && d[0] == 0.0 && d[1] == 0.0 { 500.0 } else if laid { a[0] } else { a[1] }, kind: if laid { kind } else { 0 } }); }
                p = q;
            }
            _ => {}
        }
    }
    // the look-ahead over everything at once
    let n = moves.len();
    let mut j = vec![0.0f64; n + 1];
    for i in 1..n {
        let (b, c) = (&moves[i - 1], &moves[i]);
        let top = b.v.min(c.v).powi(2);
        j[i] = if (b.e != 0.0 && b.d == [0.0; 3]) || (c.e != 0.0 && c.d == [0.0; 3]) || b.d[2].abs() > 0.5 || c.d[2].abs() > 0.5 { 0.0 } else { corner.speed2([b.d[0], b.d[1]], [c.d[0], c.d[1]], b.l, c.l, b.a.min(c.a)).min(top) };
    }
    for i in (0..n).rev() { j[i] = j[i].min(j[i + 1] + 2.0 * moves[i].a * moves[i].l); }
    for i in 0..n { j[i + 1] = j[i + 1].min(j[i] + 2.0 * moves[i].a * moves[i].l); }
    for (i, m) in moves.iter().enumerate() {
        let (u, w, v2) = (j[i], j[i + 1], m.v * m.v);
        let peak = ((2.0 * m.a * m.l + u + w) / 2.0).min(v2);
        let t = (2.0 * peak.sqrt() - u.sqrt() - w.sqrt()) / m.a + (m.l - (2.0 * peak - u - w) / (2.0 * m.a)).max(0.0) / m.v;
        let vol = if m.kind > 0 { m.e * PI * 1.75 * 1.75 / 4.0 } else { 0.0 };
        r.time += t;
        r.vol += vol;
        let b = r.by.entry(kinds[m.kind].clone()).or_default();
        *b = [b[0] + m.l, b[1] + vol, b[2] + t];
    }
    heights.sort_unstable();
    heights.dedup();
    r.layers = heights.len();
    r.kinds = kinds;
    r
}

/// How much is laid with nothing under it, told by the strands alone: mm of them, for walls and for what fills.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Air {
    /// Walls with nothing below and nothing at one of their ends, and those drawn straight from one hold to the next.
    pub loose: f64, pub bridged: f64,
    /// The same for floors, roofs and bridges.
    pub fill_loose: f64, pub fill_bridged: f64,
    /// Support that itself has nothing below and is no straight bridge.
    pub prop: f64,
    /// The longest piece of a wall that hangs loosely, and where.
    pub worst: f64, pub at: [f64; 3],
    /// Every piece of a wall that hangs loosely: where it begins, where it ends, and its length.
    pub spots: Vec<([f64; 3], [f64; 2], f64)>,
}
/// Paints every layer on a fine grid and looks what each strand rests on. A strand is held where at least about half of its width lies on
/// the layer below. Support may end one layer earlier, so that it comes off, and what is as near to the plate sinks onto it.
pub fn air(r: &Read) -> Air {
    const G: f64 = 0.1;
    let s = &r.strands;
    if s.is_empty() { return Air::default(); }
    let (x0, y0) = (r.box_[0] - 2.0, r.box_[1] - 2.0);
    let (nx, ny) = (((r.box_[2] - x0 + 2.0) / G) as usize + 1, ((r.box_[3] - y0 + 2.0) / G) as usize + 1);
    let kind = |k: &[&str]| -> Vec<bool> { r.kinds.iter().map(|n| k.iter().any(|q| n.contains(q))).collect() };
    let (wall, prop, skip) = (kind(&["erimeter"]), kind(&["Support", "Wipe tower", "Prime"]), kind(&["Internal infill", "Skirt", "Gap", "Custom", "Ironing"]));
    let width = |s: &Strand| (s.cut / s.h + s.h * (1.0 - PI / 4.0)).clamp(0.05, 3.0);
    let paint = |g: &mut Vec<u64>, s: &Strand, more: f64| {
        let (w, d) = (width(s) / 2.0 + more, [s.b[0] - s.a[0], s.b[1] - s.a[1]]);
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let f = |v: f64, o: f64, n: usize| (((v - o) / G).max(0.0) as usize).min(n - 1);
        for y in f(s.a[1].min(s.b[1]) - w, y0, ny)..=f(s.a[1].max(s.b[1]) + w, y0, ny) {
            for x in f(s.a[0].min(s.b[0]) - w, x0, nx)..=f(s.a[0].max(s.b[0]) + w, x0, nx) {
                let q = [x0 + (x as f64 + 0.5) * G - s.a[0], y0 + (y as f64 + 0.5) * G - s.a[1]];
                let t = ((q[0] * d[0] + q[1] * d[1]) / l2).clamp(0.0, 1.0);
                if (q[0] - d[0] * t).powi(2) + (q[1] - d[1] * t).powi(2) <= w * w { let i = y * nx + x; g[i / 64] |= 1 << (i % 64); }
            }
        }
    };
    // layers by the height of their upper side. Several parts of one height may come at different times
    let mut tops: Vec<i64> = s.iter().map(|s| (s.z * 1000.0).round() as i64).collect();
    tops.sort_unstable();
    tops.dedup();
    let mut of: Vec<Vec<u32>> = vec![vec![]; tops.len()];
    for (i, s) in s.iter().enumerate() { if let Ok(k) = tops.binary_search(&((s.z * 1000.0).round() as i64)) { of[k].push(i as u32); } }
    let parts: Vec<Air> = (1..tops.len()).into_par_iter().map(|k| {
        let mut out = Air::default();
        let seen: Vec<u32> = of[k].iter().copied().filter(|i| !skip[s[*i as usize].kind]).collect();
        if seen.is_empty() { return out; }
        let h = s[seen[0] as usize].h;
        let low = tops[k] as f64 / 1000.0 - h;
        let mut g = vec![if low < 0.32 { u64::MAX } else { 0 }; (nx * ny).div_ceil(64)];
        let mut g2 = if seen.iter().any(|i| prop[s[*i as usize].kind]) { g.clone() } else { vec![] };
        for j in (0..k).rev() {
            let gap = low - tops[j] as f64 / 1000.0;
            if gap > 0.32 { break; }
            for i in &of[j] { let q = &s[*i as usize]; if gap < 0.03 || prop[q.kind] { paint(&mut g, q, if prop[q.kind] { 0.45 } else { 0.05 }); } if !g2.is_empty() { paint(&mut g2, q, 0.05); } }
        }
        let on = |p: [f64; 2], sup: bool| { let g = if sup { &g2 } else { &g }; let (x, y) = (((p[0] - x0) / G) as usize, ((p[1] - y0) / G) as usize); let i = y.min(ny - 1) * nx + x.min(nx - 1); g[i / 64] >> (i % 64) & 1 == 1 };
        // along each line: stretches with nothing below
        let mut lines: Vec<(usize, usize, Vec<([f64; 2], bool)>)> = vec![];
        let mut a = 0;
        while a < seen.len() {
            let mut b = a + 1;
            while b < seen.len() && seen[b] == seen[b - 1] + 1 && { let (p, q) = (&s[seen[b - 1] as usize], &s[seen[b] as usize]); p.kind == q.kind && (p.b[0] - q.a[0]).abs() + (p.b[1] - q.a[1]).abs() < 1e-6 } { b += 1; }
            let last = &s[seen[b - 1] as usize];
            lines.push((a, b, vec![]));
            let p = &mut lines.last_mut().unwrap().2;
            for i in &seen[a..b] { let q = &s[*i as usize]; let l = (q.b[0] - q.a[0]).hypot(q.b[1] - q.a[1]); let n = (l / 0.15).ceil().max(1.0) as usize; for j in 0..n { let t = j as f64 / n as f64; let c = [q.a[0] + (q.b[0] - q.a[0]) * t, q.a[1] + (q.b[1] - q.a[1]) * t]; p.push((c, on(c, prop[q.kind]))); } }
            p.push((last.b, on(last.b, prop[last.kind])));
            a = b;
        }
        // an end that hangs is held too where it touches a strand beside it that lies on something, or swings out no further than its own width
        let near = |e: [f64; 2], me: usize| lines.iter().enumerate().any(|(n, (a, b, p))| n != me && !prop[s[seen[*a] as usize].kind] && {
            let w = width(&s[seen[*b - 1] as usize]) + 0.1;
            (0..p.len()).any(|i| (p[i].0[0] - e[0]).hypot(p[i].0[1] - e[1]) < w && {
                let back = (0..=i).rev().scan((0.0, p[i].0), |s, k| { s.0 += (p[k].0[0] - s.1[0]).hypot(p[k].0[1] - s.1[1]); s.1 = p[k].0; (s.0 < 0.6).then_some((k, s.0)) }).find(|(k, _)| p[*k].1);
                back.is_some_and(|(_, l)| (i..p.len()).scan((l, p[i].0), |s, k| { s.0 += (p[k].0[0] - s.1[0]).hypot(p[k].0[1] - s.1[1]); s.1 = p[k].0; (s.0 < 0.6).then_some(k) }).any(|k| p[k].1))
            })
        });
        // its round end reaches half a width further
        let caps = |p: &[([f64; 2], bool)], back: bool, w: f64| {
            let n = p.len();
            let (e, q) = if back { (p[0].0, p[2.min(n - 1)].0) } else { (p[n - 1].0, p[n.saturating_sub(3)].0) };
            let l = (e[0] - q[0]).hypot(e[1] - q[1]).max(1e-9);
            on([e[0] + (e[0] - q[0]) / l * w / 2.0, e[1] + (e[1] - q[1]) / l * w / 2.0], false)
        };
        for (me, (a, b, p)) in lines.iter().enumerate() {
            let (first, last, mut p) = (&s[seen[*a] as usize], &s[seen[*b - 1] as usize], p.clone());
            let round = (first.a[0] - last.b[0]).hypot(first.a[1] - last.b[1]) < 0.6;
            if round && let Some(f) = p.iter().position(|q| q.1) { p.rotate_left(f); }
            let (is, sup) = (wall[first.kind], prop[first.kind]);
            let mut i = 0;
            while i < p.len() {
                if p[i].1 { i += 1; continue; }
                let mut j = i;
                while j < p.len() && !p[j].1 { j += 1; }
                let from = i.saturating_sub(1);
                let to = j.min(p.len() - 1);
                let long: f64 = p[from..=to].windows(2).map(|w| (w[0].0[0] - w[1].0[0]).hypot(w[0].0[1] - w[1].0[1])).filter(|d| *d < 1.0).sum();
                let chord = (p[from].0[0] - p[to].0[0]).hypot(p[from].0[1] - p[to].0[1]);
                if long > 0.6 {
                    let held = chord > 0.97 * long && (i > 0 || (if round { j < p.len() } else { !sup && (near(p[0].0, me) || caps(&p, true, width(first))) })) && (j < p.len() || (if round { i > 0 } else { !sup && (near(p[p.len() - 1].0, me) || caps(&p, false, width(last))) }));
                    if sup { if !held { out.prop += long; } } else { match (is, held) { (true, true) => out.bridged += long, (true, false) => { out.loose += long; out.spots.push(([p[i].0[0], p[i].0[1], tops[k] as f64 / 1000.0], p[to].0, long)); if long > out.worst { out.worst = long; out.at = [p[i].0[0], p[i].0[1], tops[k] as f64 / 1000.0]; } } (false, true) => out.fill_bridged += long, (false, false) => out.fill_loose += long } }
                }
                i = j;
            }
        }
        out
    }).collect();
    parts.into_iter().fold(Air::default(), |mut a, b| { a.loose += b.loose; a.bridged += b.bridged; a.fill_loose += b.fill_loose; a.fill_bridged += b.fill_bridged; a.prop += b.prop; a.spots.extend(b.spots); if b.worst > a.worst { a.worst = b.worst; a.at = b.at; } a })
}
