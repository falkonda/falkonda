//! What lies along one line through a print: `cross FILE.gcode Y Z0 Z1 [X0 X1]` prints, for each layer between two heights, where the strands cross y = Y.
use app_print::{Corner, back::read};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: f64| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (y, z0, z1, x0, x1) = (n(1, 0.0), n(2, 0.0), n(3, 1e9), n(4, -1e9), n(5, 1e9));
    let Ok(s) = std::fs::read_to_string(a.first().map_or("", |v| v)) else { return };
    let r = read(&s, 5000.0, Corner::Jump(8.0), true);
    let mut rows: std::collections::BTreeMap<i64, Vec<(f64, usize)>> = Default::default();
    for s in &r.strands { if s.z < z0 || s.z > z1 || (s.a[1] < y) == (s.b[1] < y) { continue; } let x = s.a[0] + (s.b[0] - s.a[0]) * (y - s.a[1]) / (s.b[1] - s.a[1]); if x > x0 && x < x1 { rows.entry((s.z * 1000.0).round() as i64).or_default().push((x, s.kind)); } }
    for (z, mut l) in rows.into_iter().rev() { l.sort_by(|a, b| a.0.total_cmp(&b.0)); println!("{:6.2}: {}", z as f64 / 1e3, l.iter().map(|(x, k)| format!("{x:.2}{}", match r.kinds[*k].as_str() { "External perimeter" => "W", "Perimeter" => "p", "Support material" => "s", "Internal infill" => "i", "Solid infill" => "f", "Bridge infill" => "b", _ => "?" })).collect::<Vec<_>>().join(" ")); }
}
