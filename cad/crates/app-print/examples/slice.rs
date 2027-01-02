//! Slices STL files and says what came out: `cargo run --release -p app-print --example slice -- part.stl …`
use app_print::{AS_DRAWN, Kind, Settings, Shape, Watch, few, guess, laid, rank, slice, turns, weave, weigh, why};

fn read(b: &[u8]) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut p = vec![];
    let n = b.get(80..84).map_or(0, |n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize);
    if b.len() == 84 + 50 * n { for t in b[84..].as_chunks::<50>().0 { for c in t[12..48].as_chunks::<12>().0 { p.push([0, 4, 8].map(|i| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]))); } } } else {
        for l in String::from_utf8_lossy(b).lines() { let mut w = l.split_whitespace(); if w.next() == Some("vertex") { let v: Vec<f32> = w.filter_map(|v| v.parse().ok()).collect(); if v.len() == 3 { p.push([v[0], v[1], v[2]]); } } }
    }
    let t = (0..p.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    (p, t)
}
fn main() {
    let set = Settings { support: std::env::var("SUPPORT").is_ok(), prop: match std::env::var("SUPPORT").as_deref() { Ok("trees") => app_print::Prop::Trees, Ok("pillars") => app_print::Prop::Pillars, _ => app_print::Prop::Auto }, ..Settings::default() };
    for f in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&f) else { println!("{f}: cannot be read"); continue };
        let (points, tri) = read(&b);
        let t = std::time::Instant::now();
        let Some(p) = slice(Shape { points: &points, tri: &tri }, None, &set, &Watch::default()) else { continue };
        if let Ok(d) = std::env::var("OUT") { let n = std::path::Path::new(&f).file_stem().unwrap_or_default().to_string_lossy().into_owned(); let _ = std::fs::write(format!("{d}/{n}.gcode"), app_print::gcode(&p, app_print::printer("mk4s"), app_print::filament("petg"), &n, "the example")); }
        println!("{f}: {} triangles in {:.0} ms, {} layers, {:.0} min, {:.2} g, {:.0} mm³ of {:.0}, {} pulls, {:.1} m between", tri.len(), t.elapsed().as_secs_f64() * 1e3, p.layers.len(), p.time / 60.0, p.grams(), p.vol, p.solid, p.pulls, p.travel / 1000.0);
        for k in Kind::ALL { let s = p.sum(k); if s.len > 0.0 { println!("  {k:?}: {:.1} m, {:.2} g, {:.1} min", s.len / 1000.0, set.grams(s.vol), s.time / 60.0); } }
        for n in &p.notes { println!("  {n:?}"); }
        let t = std::time::Instant::now();
        if let Some(w) = weave(&p, 160_000_000, &Watch::default()) { println!("  picture: {:.0} MB, {:.1} million triangles in {:.0} ms{}", w.bytes() as f64 / 1e6, w.triangles() as f64 / 1e6, t.elapsed().as_secs_f64() * 1e3, if w.whole { "" } else { ", plainer" }); }
        if std::env::var("SIDES").is_ok() {
            let (s, t) = (Shape { points: &points, tri: &tri }, std::time::Instant::now());
            let set = Settings { support: true, ..set.clone() };
            let mut l: Vec<_> = turns(s).iter().filter_map(|t| weigh(s, t, &set, 0.7, &Watch::default())).collect();
            rank(&mut l);
            println!("  {} sides in {:.0} ms: {}", l.len(), t.elapsed().as_secs_f64() * 1e3, why(&l).english());
            let g = guess(s, &set, 0.7);
            println!("  guessed: number {:?} of them", l.iter().position(|s| s.is(&g)).map(|i| i + 1));
            for i in few(&l, 3, &AS_DRAWN) { let q = &l[i]; let at = laid(s, &q.turn, 0.0, &set); println!("    {}: {:.0} min, {:.1} g, support {:.1} g, {:.0} mm², {:.0} mm high, {:.0} % ({}), score {:.2}, at {:.1} {:.1}", q.name, q.time / 60.0, q.grams, q.support, q.touch, q.high, q.strong * 100.0, q.weak, q.score, at[3], at[7]); }
        }
    }
}
