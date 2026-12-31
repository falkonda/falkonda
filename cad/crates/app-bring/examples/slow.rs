//! How long the drawing window has to work on a sketch after a drawing came in: `slow file...`.
use app_bring::{Kind, Way, read};
use app_sketch::Sketch;
use std::time::Instant;
fn main() {
    for f in std::env::args().skip(1) {
        let d = read(Kind::of(f.rsplit('.').next().unwrap()).unwrap(), &std::fs::read(&f).unwrap()).unwrap();
        let mut s = Sketch::default();
        let t = Instant::now(); let p = d.put(&mut s, &Way::new(&d)).unwrap(); let a = t.elapsed();
        let t = Instant::now(); let r = s.regions(); let b = t.elapsed();
        let t = Instant::now(); let st = s.state(); let c = t.elapsed();
        let t = Instant::now(); let _ = s.names(); let e = t.elapsed();
        println!("{f}: {} entities, {} rules, put {a:?}, regions {b:?} ({}), state {c:?} ({} free), names {e:?}", p.ents.len(), p.rules, r.list.len(), st.free);
    }
}
