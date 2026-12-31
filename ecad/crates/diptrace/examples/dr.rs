use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
// dr BOARD DRILL : which via points are drilled
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let data = std::fs::read(&a[0]).unwrap();
    let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
    let d = board::read(&mut b).unwrap();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let scale: f64 = a[2].parse().unwrap();
    let mut holes: Vec<(f64, f64)> = Vec::new();
    let num = |s: &str| { let v: f64 = s.parse().unwrap(); if s.contains('.') { v * scale } else { v * scale / a[3].parse::<f64>().unwrap() } };
    for l in text.lines().filter(|l| l.starts_with('X')) { let (x, y) = l[1..].split_once('Y').unwrap(); holes.push((num(x), num(y.trim()))); }
    // origin: try offsets from first static hole
    let mut own: Vec<(f64, f64)> = Vec::new();
    for n in &d.nets { for (_, t) in &n.traces { for p in t { if p.flag(6) { own.push((p.int(0) as f64, -p.int(1) as f64)); } } } }
    for p in &d.parts { if p.row.int(2) == 16 { own.push((p.place.int(4) as f64, -p.place.int(5) as f64)); } }
    let mut best = (0, (0.0, 0.0));
    for h in &holes { for o in own.iter().take(20) { let s = (h.0 - o.0, h.1 - o.1); let n = own.iter().filter(|o| holes.iter().any(|h| (h.0 - o.0 - s.0).abs() < 150.0 && (h.1 - o.1 - s.1).abs() < 150.0)).count(); if n > best.0 { best = (n, s); } } }
    println!("{} holes, {} of {} vias found, shift {:?}", holes.len(), best.0, own.len(), best.1);
    let s = best.1;
    let mut v = BTreeMap::new();
    for n in &d.nets { for (r, t) in &n.traces { for (i, p) in t.iter().enumerate() {
        if !p.flag(6) { continue }
        let hit = holes.iter().any(|h| (h.0 - p.int(0) as f64 - s.0).abs() < 150.0 && (h.1 + p.int(1) as f64 - s.1).abs() < 150.0);
        let change = i > 0 && i + 1 < t.len() && t[i].int(2) != t[i + 1].int(2);
        let end = if i == 0 { "start" } else if i + 1 == t.len() { "end" } else { "mid" };
        let _ = r; let at = (p.int(0), p.int(1)); let mut layers = std::collections::BTreeSet::new(); for (_, t) in &n.traces { for w in t.windows(2) { if (w[0].int(0), w[0].int(1)) == at || (w[1].int(0), w[1].int(1)) == at { layers.insert(w[1].int(2)); } } }; let change = format!("{change} layers {}", layers.len());
        *v.entry(format!("{} {end} change {change} style {}", if hit { "HOLE" } else { "none" }, p.int(9))).or_insert(0) += 1;
    }}}
    for (k, n) in v { println!("   {n:5} {k}"); }
}
