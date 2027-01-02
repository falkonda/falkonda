//! Lays STEP files flat: `cargo run --release -p app-engine --example flat -- [k=0.44] [sides] part.step ...`. With `sides` it tells where every flat side stands,
//! so that the lengths can be worked out by hand
use app_engine::metal::{Metal, unfold};
use kern_occt::show::{Sits, lies};
use kern_script::kernel::{Cancel, Ctx};
use std::time::Instant;

fn main() {
    let (mut k, mut sides) = (0.44, false);
    for f in std::env::args().skip(1) {
        if let Some(v) = f.strip_prefix("k=") { k = v.parse().expect("a number after k="); continue; }
        if f == "sides" { sides = true; continue; }
        let bytes = match std::fs::read(&f) { Ok(b) => b, Err(e) => { println!("{f}: {e}"); continue } };
        let all = match kern_occt::file::bodies(&Ctx::new(0, Cancel::default()), &bytes) { Ok(l) => l, Err(e) => { println!("{f}: {}", e.message); continue } };
        println!("\n{}: {} bodies", f.rsplit('/').next().unwrap_or(&f), all.len());
        for b in all.iter().take(12) {
            let (size, vol) = (b.bounds().unwrap().size(), b.mass().map_or(0.0, |m| m.volume));
            let Some(t) = Metal::guess(b) else { println!("  {:.2} x {:.2} x {:.2}: no thickness", size.x, size.y, size.z); continue };
            let m = Metal { t, k, ..Metal::default() };
            let at = Instant::now();
            match unfold(b, &m, None) {
                Ok(l) => {
                    println!("  {:.3} x {:.3} x {:.3}, {t:.3} thick: flat {:.4} x {:.4}, {} rings, {} bends, {} forms{}, area x t against volume {:+.4} %, {:.2} s", size.x, size.y, size.z, l.size.x, l.size.y, l.rings.len(), l.bends.len(), l.forms.len(), if l.more { ", MORE" } else { "" }, 100.0 * (l.area * t / vol - 1.0), at.elapsed().as_secs_f64());
                    for b in &l.bends { println!("    {:7.3}° r {:.4}, {:.3} long, takes {:.4}", b.th.to_degrees(), b.r, b.long(), b.takes); }
                    if sides { for (i, f) in b.faces().unwrap().iter().enumerate().filter(|f| l.zones.iter().any(|z| z.face == f.0)) { if let Sits::Plane { n, o } = lies(b).unwrap()[i].sits { let (a, z) = (f.bounds.min, f.bounds.max); println!("    side ({:.3} {:.3} {:.3}) at {:.4}, x {:.4} {:.4}, y {:.4} {:.4}, z {:.4} {:.4}", n.x, n.y, n.z, o.dot(n), a.x, z.x, a.y, z.y, a.z, z.z); } } }
                }
                Err(e) => println!("  {:.3} x {:.3} x {:.3}, {t:.3} thick: {e:?}", size.x, size.y, size.z),
            }
        }
    }
}
