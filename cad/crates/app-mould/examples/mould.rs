//! Makes the moulds of files and proves them: `cargo run --release -p app-mould --example mould -- [--exact] [--out folder] part.step ...`
use app_mould::extras::{Extras, Kind, add, trays};
use app_mould::{Ask, make, prove, pulled, volume};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::{Cancel, Ctx, Format, Part};
use std::time::Instant;

fn main() {
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    let pull = files.iter().position(|a| a == "--pull").map(|i| { files.remove(i); match files.remove(i).as_str() { "x" => kern_math::Vec3::X, "y" => kern_math::Vec3::Y, _ => kern_math::Vec3::Z } });
    let out = files.iter().position(|a| a == "--out").map(|i| { files.remove(i); files.remove(i) });
    let exact = files.iter().position(|a| a == "--exact").map(|i| files.remove(i)).is_some();
    let want = files.iter().position(|a| a == "--kind").map(|i| { files.remove(i); match files.remove(i).as_str() { "silicone" => Kind::Silicone, "print" => Kind::Print, _ => Kind::Inject } });
    let cx = Ctx::new(1, Cancel::default());
    for f in &files {
        let name = f.rsplit('/').next().unwrap_or(f);
        let bodies = match std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| Occt.read(&cx, &b).map_err(|e| e.message)) { Ok(b) => b, Err(e) => { println!("{name}: cannot be read: {e}"); continue } };
        let Some(b) = bodies.iter().filter(|b| !b.sheet).max_by(|a, b| volume(a).total_cmp(&volume(b))) else { println!("{name}: no solid"); continue };
        let size = b.bounds().map(|b| b.size()).unwrap_or_default();
        print!("{name} ({} of {} bodies, {:.1} x {:.1} x {:.1}, {} faces): ", 1, bodies.len(), size.x, size.y, size.z, b.faces().map_or(0, |f| f.len()));
        let ask = Ask { pull, ..Ask::usual(size.norm(), want.unwrap_or(Kind::Inject)) };
        let t = Instant::now();
        let (mut m, skin) = match make(&cx, b, &ask) { Ok(m) => m, Err(e) => { println!("NO MOULD after {:.1} s: {e:?}", t.elapsed().as_secs_f64()); continue } };
        let p = &m.plan.clone();
        let c = t.elapsed().as_secs_f64();
        let d = p.f.z();
        print!("opens {:.2} {:.2} {:.2}, line {:.3?}, {} own heights, {} slides. ", d.x, d.y, d.z, p.parting.line.pts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), p.parting.own.len(), p.slides.len());
        match prove(b, &m, p.px / 1.3) {
            Ok(r) => println!("{} off by {:.2e} of the block, {} ({c:.1} s, {:.1} s proof)", if r.hits.is_empty() && (r.filled / r.block - 1.0).abs() < 1e-6 { "OK" } else { "BAD" }, r.filled / r.block - 1.0, if r.hits.is_empty() { "nothing touches".into() } else { format!("{:?}", r.hits) }, t.elapsed().as_secs_f64() - c),
            Err(e) => println!("no proof: {e}"),
        }
        if exact { let far = size.norm(); println!("   pulled out with the exact shapes: {}", pulled(&cx, b, &m, &[0.003 * far, 0.03 * far, 0.2 * far]).map_or_else(|e| e.message, |c| format!("at most {c:.2e} mm³ of two pieces in one place"))); continue; }
        for kind in [Kind::Inject, Kind::Silicone, Kind::Print] {
            let mut n = m.clone();
            let t = Instant::now();
            match add(&cx, &skin, &mut n, &Extras { kind, pins: true, feed: true, vents: true, from: None, vent: 0.02 }) {
                Err(e) => println!("   {kind:?}: FAILED {e:?}"),
                Ok(a) => {
                    let r = prove(b, &n, p.px / 1.3);
                    let y = if kind == Kind::Silicone { trays(&cx, &n, 2.4).map_or_else(|e| format!("{e:?}"), |t| format!("trays {:.0} {:.0}", volume(&t[0]), volume(&t[1]))) } else { String::new() };
                    println!("   {kind:?}: {} pins, gate {}, {} vents, missed {:?}, {} ({:.1} s) {y}", a.pins.len(), a.gate.is_some(), a.vents.len(), a.missed.iter().map(|m| m.0).collect::<Vec<_>>(), r.map_or_else(|e| e.to_string(), |r| if r.hits.is_empty() { "nothing touches".into() } else { format!("TOUCHES {:?}", r.hits) }), t.elapsed().as_secs_f64());
                }
            }
            if out.is_some() && Some(kind) == want { m = n; }
        }
        if let Some(o) = &out {
            let all: Vec<(String, Vec<kern_occt::Body>)> = [("part".to_string(), vec![b.clone()]), ("upper".into(), vec![m.upper.clone()]), ("lower".into(), vec![m.lower.clone()])].into_iter().chain(m.slides.iter().enumerate().map(|(i, b)| (format!("slide {}", i + 1), vec![b.clone()]))).collect();
            let parts: Vec<Part<'_, kern_occt::Body>> = all.iter().map(|(n, b)| Part { name: n, bodies: b }).collect();
            if let Ok(x) = Occt.write(&cx, Format::Step, &parts) { let _ = std::fs::write(format!("{o}/{name}.mould.step"), x); }
        }
    }
}
