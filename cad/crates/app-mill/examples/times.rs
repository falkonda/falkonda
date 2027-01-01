//! How long each stage of the milling takes, for a binary STL: `cargo run --release -p app-mill --example times -- part.stl router alu`
use app_mill::{AS_DRAWN, Job, Shape, lays, machine, make, plan, simulate, stuff, used, write};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let b = std::fs::read(&a[0]).expect("a file");
    let f = |k: usize| f64::from(f32::from_le_bytes(b[k..k + 4].try_into().unwrap()));
    let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
    let (mut points, mut tri) = (vec![], vec![]);
    let mut had = std::collections::HashMap::new();
    for i in 0..n {
        tri.push([0, 1, 2].map(|c| { let at = [0, 1, 2].map(|k| f(84 + i * 50 + 12 + c * 12 + k * 4)); *had.entry(at.map(|v: f64| (v * 1e4).round() as i64)).or_insert_with(|| { points.push(at); points.len() as u32 - 1 }) }));
    }
    // what goes on without a crease is one face
    let way = |t: &[u32; 3]| { let [a, b, c] = t.map(|i| points[i as usize]); let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k])); let w = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]; let l = w.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12); w.map(|x| x / l) };
    let mut face: Vec<u32> = (0..n as u32).collect();
    fn top(f: &mut [u32], mut i: u32) -> u32 { while f[i as usize] != i { f[i as usize] = f[f[i as usize] as usize]; i = f[i as usize]; } i }
    let mut edge = std::collections::HashMap::new();
    for (i, t) in tri.iter().enumerate() { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); if let Some(j) = edge.insert((a.min(b), a.max(b)), i as u32) { let (u, v) = (way(t), way(&tri[j as usize])); if u[0] * v[0] + u[1] * v[1] + u[2] * v[2] > 0.97 { let (p, q) = (top(&mut face, i as u32), top(&mut face, j)); face[p as usize] = q; } } } }
    let face: Vec<u32> = (0..n as u32).map(|i| top(&mut face, i)).collect();
    let s = Shape { points: &points, tri: &tri, face: &face };
    let job = Job::new(machine(a.get(1).map_or("router", |s| s)), stuff(a.get(2).map_or("alu", |s| s)));
    let watch = Default::default();
    let mut t = Instant::now();
    let mut lap = |s: &str| { println!("{:7.0} ms  {s}", t.elapsed().as_secs_f64() * 1e3); t = Instant::now(); };
    println!("{} sides looked at", lays(s, None, None).len());
    lap("which side up");
    let Some(p) = plan(s, &AS_DRAWN, &job, &watch) else { println!("nothing to plan"); return };
    lap("the plan");
    let files = write(&p, "part");
    lap("the G-code");
    let r = simulate(&p, &files, &used(&p), &watch).unwrap();
    lap("the simulation");
    println!("  the spindle is too weak in {} places", r.heavy.len());
    let w = make(s, &AS_DRAWN, &job, "part", &watch).unwrap();
    lap("all of it as in the app");
    for q in &w.plan.sides { for o in &q.ops { println!("  {:22} {:22} {:5.1} min", o.id, o.tool.name().english(), o.secs / 60.0); } }
    for c in &w.checks { println!("  {}", c.say.english()); }
}
