//! Reads G-code back, also that of others, and works out from the text alone what a printer would do. A second way to every number, for tests.
use crate::motion::Corner;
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
    /// Strands with their two ends, height, mm² of cut and kind. Only if asked for.
    pub strands: Vec<([f64; 2], [f64; 2], f64, f64, usize)>, pub kinds: Vec<String>,
}
struct Move { d: [f64; 3], e: f64, l: f64, v: f64, a: f64, kind: usize }

/// `accel` = where the text says none, `pull` = that of the filament alone.
pub fn read(s: &str, accel: f64, corner: Corner, keep: bool) -> Read {
    let (mut p, mut e, mut f, mut a, mut at) = ([0.0f64; 3], 0.0f64, 1500.0f64, [accel; 2], false);
    let (mut kinds, mut kind) = (vec!["moves".to_owned()], 0);
    let mut moves: Vec<Move> = vec![];
    let mut r = Read { box_: [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], ..Read::default() };
    let (mut heights, mut flat): (Vec<i64>, bool) = (vec![], true);
    for line in s.lines() {
        if let Some(k) = line.strip_prefix(";TYPE:") { kind = kinds.iter().position(|q| q == k).unwrap_or_else(|| { kinds.push(k.to_owned()); kinds.len() - 1 }); at = k != "Custom"; continue; }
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
                    if keep { r.strands.push(([p[0], p[1]], [q[0], q[1]], q[2], de * PI * 1.75 * 1.75 / 4.0 / l, kind)); }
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
