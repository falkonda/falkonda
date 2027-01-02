//! Writes robots as folders, and where all their links are in a hundred random poses. `tools/robots` holds that against MuJoCo.
//! `cargo run -p app-robot --example poses -- folder robots/*.urdf`
use app_robot::{Form, Kind, Robot, pack::pack, read};
use rayon::prelude::*;
use std::fmt::Write;
use std::path::PathBuf;

/// The joints with their numbers, a ball with four, and the links with their places. The numbers are random, and the same each time.
pub fn poses(r: &Robot, count: usize) -> String {
    let mut s = 11u64;
    let mut next = |lo: f64, hi: f64| { s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); lo + (s >> 33) as f64 / (1u64 << 31) as f64 * (hi - lo) };
    let mut t = String::new();
    for l in r.links.iter().filter(|l| !l.between) { let h = l.heavy; let _ = writeln!(t, "link\t{}\t{}\t{}", l.name, h.map_or(0.0, |h| h.mass), h.filter(|h| h.real()).map_or(String::new(), |h| { let i = h.main_axes().1; format!("{} {} {}", i[0], i[1], i[2]) })); }
    for m in &r.motors { let (kp, kv) = match m.does { app_robot::Drives::Place { kp, kv } => (kp, kv), app_robot::Drives::Speed { kv } => (kv, kv), app_robot::Drives::Force => (1.0, 0.0) }; let _ = writeln!(t, "motor\t{}\t{kp} {kv} {}", m.name, m.gear); }
    for k in 0..count {
        let mut q = r.zero();
        for (q, j) in q.iter_mut().zip(&r.joints) { let n = q.len(); for v in q.iter_mut() { *v = if n == 1 { let lo = j.lo.unwrap_or(-1.0); next(lo, j.hi.unwrap_or(lo + 2.0)) } else { next(-1.0, 1.0) }; } }
        // the first one is where it is drawn
        if k == 0 { q = r.zero(); }
        r.along(&mut q);
        t += "pose\n";
        for (j, v) in r.joints.iter().zip(&q) {
            if v.is_empty() || j.kind == Kind::Plane { continue; }
            let v = if j.kind == Kind::Ball { j.moved(v).turn.to_vec() } else { v.clone() };
            let _ = writeln!(t, "q\t{}\t{}", j.name, v.iter().map(f64::to_string).collect::<Vec<_>>().join(" "));
        }
        for (l, p) in r.links.iter().zip(r.places(&q)) { if !l.between { let _ = writeln!(t, "at\t{}\t{} {} {} {} {} {} {}", l.name, p.at.x, p.at.y, p.at.z, p.turn[0], p.turn[1], p.turn[2], p.turn[3]); } }
    }
    t
}
fn main() {
    let mut a = std::env::args().skip(1).map(PathBuf::from);
    let Some(to) = a.next() else { return };
    let a: Vec<PathBuf> = a.collect();
    a.par_iter().enumerate().for_each(|(i, f)| {
        let r = match read(f) { Ok(r) => r, Err(e) => { eprintln!("{}: {}", f.display(), e.english()); return } };
        let dir = to.join(format!("{i:03}"));
        let _ = std::fs::create_dir_all(&dir);
        let mut names = format!("{}\n", f.display());
        for k in Form::ALL { let p = pack(&r, k); match p.save(&dir.join(k.name())) { Ok(p) => { let _ = writeln!(names, "{}", p.display()); } Err(e) => eprintln!("{}: {}", f.display(), e.english()) } for n in p.notes.iter().filter(|n| n.contains("is left out:")) { if k == Form::Mjcf { eprintln!("{}: {}", f.display(), n.english()); } } }
        let _ = std::fs::write(dir.join("names"), names);
        let _ = std::fs::write(dir.join("poses"), poses(&r, 100));
    });
}
