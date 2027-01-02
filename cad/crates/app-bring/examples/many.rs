//! Reads all drawings below a folder and says what became of them: `cargo run --release -p app-bring --example many -- folder`.
use app_bring::{Kind, Way, read};
use app_sketch::Sketch;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

fn all(p: &Path, out: &mut Vec<PathBuf>) { for e in std::fs::read_dir(p).into_iter().flatten().flatten() { let p = e.path(); if p.is_dir() { all(&p, out); } else if p.extension().and_then(|e| e.to_str()).and_then(Kind::of).is_some() { out.push(p); } } }

fn main() {
    let mut l = vec![];
    for a in std::env::args().skip(1) { all(Path::new(&a), &mut l); }
    let (at, out) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| for _ in 0..4 { s.spawn(|| while let Some(p) = l.get(at.fetch_add(1, Relaxed)) {
        let Ok(b) = std::fs::read(p) else { continue };
        let kind = Kind::of(p.extension().unwrap().to_str().unwrap()).unwrap();
        let t = Instant::now();
        let r = std::panic::catch_unwind(|| read(kind, &b));
        let first = t.elapsed().as_millis();
        let line = match r {
            Err(_) => "PANIC".into(),
            Ok(Err(e)) => format!("no: {}", e.english()),
            Ok(Ok(d)) => {
                let w = Way::new(&d);
                let t = Instant::now();
                let mut s = Sketch::default();
                let p = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| d.put(&mut s, &w)));
                let put = t.elapsed().as_millis();
                let t = Instant::now();
                let n = if s.entities().len() < 6000 { s.regions().list.len() } else { 0 };
                let size = d.bounds(&w.on).map(|(a, b)| (b - a) * w.scale).unwrap_or_default();
                match p { Err(_) => "PANIC put".into(), Ok(Err(e)) => format!("refused: {} {size:?}", e.english()), Ok(Ok(p)) => format!("{}{} lines, {} layers, {:.1}x{:.1}, {} put, {} double, {} tiny, {} lost, {} rules, {n} areas; ms {first} {put} {} {}", if p.lost > 0 { "LOST " } else { "ok " }, d.lines.len(), d.layers.len(), size.x, size.y, p.ents.len(), p.doubles, p.tiny, p.lost, p.rules, t.elapsed().as_millis(), d.notes.iter().map(|n| n.english()).collect::<Vec<_>>().join(" ")) }
            }
        };
        out.lock().unwrap().push((p.clone(), line));
    }); });
    let mut o = out.into_inner().unwrap();
    o.sort();
    for (p, l) in o { println!("{}\t{l}", p.display()); }
}
