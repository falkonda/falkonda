//! Draws what a sketch gets from drawings into SVG files, to look at: `look out-folder file...`.
use app_bring::{Corner, Kind, Way, read};
use app_sketch::Sketch;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for (i, f) in a[1..].iter().enumerate() {
        let Ok(d) = read(Kind::of(f.rsplit('.').next().unwrap()).unwrap(), &std::fs::read(f).unwrap()) else { continue };
        let w = Way { at: Corner::Low, ..Way::new(&d) };
        let mut s = Sketch::default();
        if let Err(e) = d.put(&mut s, &w) { eprintln!("{f}: {e:?}"); continue; }
        let (lo, hi) = d.bounds(&w.on).unwrap();
        let b = (hi - lo) * w.scale;
        let mut o = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='{} {} {} {}' width='400' height='400'><g fill='none' stroke-width='{}'>", -0.02 * b.x, -1.02 * b.y, 1.04 * b.x, 1.04 * b.y, b.x.max(b.y) / 400.0);
        for e in s.entities() { if let Some(g) = s.piece(e.id) { let n = if g.is_line() { 1 } else { 60 }; let p: Vec<String> = (0..=n).map(|i| { let q = g.at(f64::from(i) / f64::from(n)).0; format!("{:.4},{:.4}", q.x, -q.y) }).collect(); o += &format!("<polyline stroke='{}' points='{}'/>", if e.help { "orange" } else if g.is_line() { "black" } else { "blue" }, p.join(" ")); } }
        std::fs::write(format!("{}/{i:02}.svg", a[0]), o + "</g></svg>").unwrap();
    }
}
