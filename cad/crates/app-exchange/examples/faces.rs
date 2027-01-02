//! Every face of the solids of a file with its area, to hold against another program: faces FILE...
use app_engine::{Engine, Order};
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(o) = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| app_exchange::open(&b, "Part").map_err(|e| e.to_string())) else { println!("not opened"); continue };
        let b = Engine::default().build(&o.part, &Order::default());
        for s in b.iter().flat_map(|b| &b.bodies) {
            println!("body, sheet {}, volume {:.3}, from {:?}", s.body.sheet, s.body.mass().map_or(0.0, |m| m.volume), s.body.bounds().map(|b| [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z].map(|v| (v * 100.0).round() / 100.0)).ok());
            let mut l: Vec<_> = s.body.faces().unwrap_or_default().iter().map(|f| (f.area, format!("{:.5}\t{:.3} {:.3} {:.3}\t{:?}", f.area, f.mid.x, f.mid.y, f.mid.z, f.kind))).collect();
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            for f in l { println!("{}", f.1); }
        }
    }
}
