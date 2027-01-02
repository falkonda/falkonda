//! The solids of files that are not hidden with volume, area and outer size, one line each with tabs, to hold against another program: measure FILE...
//! A file that is not opened says why.
use app_engine::{Engine, Order};
fn main() {
    for f in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let name = std::path::Path::new(&f).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let r = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| if app_exchange::dwg::is_one(&b) {
            let d = app_exchange::dwg::open(&b, "Part").map_err(|e| e.to_string())?;
            // everything that is drawn, to count it elsewhere
            if let (Some(t), Some(to)) = (&d.dxf, std::env::var_os("DRAWN")) { std::fs::write(std::path::Path::new(&to).join(format!("{name}.dxf")), t).map_err(|e| e.to_string())?; }
            d.part.ok_or_else(|| format!("only drawn: {} kB. {}", d.dxf.map_or(0, |t| t.len() / 1024), d.notes.join(" ")))
        } else { app_exchange::open(&b, "Part").map_err(|e| e.to_string()) });
        match r {
            Err(e) => println!("{name}\tno\t{:.1}\t{e}", t.elapsed().as_secs_f64()),
            Ok(o) => {
                let b = Engine::default().build(&o.part, &Order::default());
                let (mut solids, mut sheets, mut v, mut a) = (0, 0, 0.0, 0.0);
                let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
                for s in b.iter().flat_map(|b| &b.bodies).filter(|s| !o.part.look(s.id).hide) {
                    if std::env::var_os("BODIES").is_some() { println!("  {} of step {}: {:?}", if s.body.sheet { "surface" } else { "solid" }, o.part.steps.iter().find(|x| x.id == s.id.step).map_or("?", |x| &x.name), s.body.bounds().ok().map(|b| (b.min, b.max))); }
                    if s.body.sheet { sheets += 1; } else { solids += 1; }
                    if let Ok(m) = s.body.mass() { a += m.area; if !s.body.sheet { v += m.volume; } }
                    if let Ok(x) = s.body.bounds() { for (i, (l, h)) in [(x.min.x, x.max.x), (x.min.y, x.max.y), (x.min.z, x.max.z)].into_iter().enumerate() { low[i] = low[i].min(l); high[i] = high[i].max(h); } }
                }
                println!("{name}\tyes\t{:.1}\t{solids}\t{sheets}\t{v:.6}\t{a:.6}\t{:.5}\t{:.5}\t{:.5}\t{}\t{}", t.elapsed().as_secs_f64(), high[0] - low[0], high[1] - low[1], high[2] - low[2], o.report.short(), o.report.notes.join(" | "));
            }
        }
    }
}
