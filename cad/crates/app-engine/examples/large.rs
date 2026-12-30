//! Where the time and the memory go when a large STEP file is opened: `cargo run --release -p app-engine --example large -- file.step`.
use app_engine::{Engine, Order, fine_for_all, rough};
use rayon::prelude::*;
use std::collections::HashSet;
use std::time::Instant;

/// Megabytes this program holds now, and held at most.
fn held() -> String {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let of = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.trim().trim_end_matches(" kB").parse::<u64>().ok()).unwrap_or(0) / 1024;
    format!("{} MB held, {} MB at most", of("VmRSS:"), of("VmHWM:"))
}

fn main() {
    let path = std::env::args().nth(1).expect("the name of a STEP file");
    let data = std::sync::Arc::new(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned());
    let t = Instant::now();
    let said = app_doc::stepfile::solids(&data);
    println!("{:8.2} s  names of {} solids; {}", t.elapsed().as_secs_f64(), said.len(), held());
    let t = Instant::now();
    if std::env::var_os("ALONE").is_some() { match occt_io::read_step(data.as_bytes()) {
        Ok(r) => println!("{:8.2} s  read alone: {} solids, {} warnings; {}", t.elapsed().as_secs_f64(), r.solids.len(), r.warnings.len(), held()),
        Err(e) => println!("not read: {e}"),
    } }
    let mut p = app_doc::Part::new("Large");
    p.add(app_doc::steps::Does::File(app_doc::steps::File { name: "large.step".into(), data }));
    p.now = p.steps.len();
    let (eng, t) = (Engine::default(), Instant::now());
    let b = eng.build(&p, &Order::default()).unwrap();
    println!("{:8.2} s  built: {} bodies, {:?}; {}", t.elapsed().as_secs_f64(), b.bodies.len(), b.steps[0].is, held());
    let all = b.bodies.par_iter().map(|b| b.body.reach()).reduce(|| kern_math::Aabb3::EMPTY, |a, b| a.union(b)).size();
    let fine = fine_for_all(all.x.max(all.y).max(all.z), b.bodies.iter().map(|b| b.faces.len()).sum());
    for (what, fine) in [("a first look", rough(fine)), ("all of it", fine)] {
        let t = Instant::now();
        let seen = eng.seen_all(&b.bodies, fine, &|_| true).unwrap();
        let (mut tri, mut corners, mut lines, mut had) = (0, 0, 0, HashSet::new());
        for s in seen.iter().filter_map(|s| s.as_ref().ok()).filter(|s| had.insert(s.mesh.kin.0)) { tri += s.mesh.tri.len(); corners += s.mesh.v.len(); lines += s.mesh.edges.iter().map(|e| e.pts.len().saturating_sub(1)).sum::<usize>(); }
        println!("{:8.2} s  {what}: {:.0} mm, chord {:.2}, turn {:.2}, {} different shapes, {tri} triangles, {corners} corners, {lines} lines, {} not shown; {} MB for the graphics card; {}", t.elapsed().as_secs_f64(), all.norm(), fine.chord, fine.turn, had.len(), seen.iter().filter(|s| s.is_err()).count(), (tri * 12 + corners * 28 + lines * 60) >> 20, held());
    }
    let t = Instant::now();
    b.bodies.par_iter().for_each(|b| if b.body.kin().is_none() { kern_occt::show::chains(&b.body); });
    println!("{:8.2} s  chains", t.elapsed().as_secs_f64());
}
