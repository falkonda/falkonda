//! How long things take, beside the first version of the solver in Node (`tests/beside/speed.mjs`, which builds the same sketches):
//! `cargo run --release --offline -p app-sketch --example speed [rounds]`. Both take turns, three rounds if nothing is said, and the
//! lowest times count. Without Node, or without the folder of the concept, only the own times are shown.

use app_sketch::*;
use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// What is timed in every sketch.
const WHAT: [&str; 11] = ["drag, one step", "drag, first step", "state", "regions", "clone", "snap", "solve", "add, taken", "add, refused", "ways, all", "ways, one bite"];

fn main() {
    let rounds = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(3);
    let (mut here, mut there) = (vec![], HashMap::new());
    for round in 0..rounds {
        println!("round {}, load {}", round + 1, load());
        let mut l = vec![];
        for asked in [10, 50, 200] {
            for (name, case) in [("comb", comb(asked)), ("truss", truss(asked))] {
                let head = format!("{name} {}", case.0.entities().len());
                for (what, t) in WHAT.into_iter().zip(times(case)) { l.push((format!("{head} {what}"), t)); }
            }
        }
        if here.is_empty() { here = l; } else { for (old, new) in here.iter_mut().zip(l) { old.1 = lower(old.1, new.1); } }
        for (key, t) in node() { let old = there.entry(key).or_insert(t); *old = lower(*old, t); }
    }
    println!("load {} at the end\n", load());
    let mut out = String::from("in ms, half of all calls are faster than the first number, 99 of 100 faster than the second\n\n");
    for what in WHAT {
        writeln!(out, "{what:<16}{:>24}{:>24}{:>10}", "Rust", "Node", "faster").unwrap();
        for (key, t) in here.iter().filter(|(k, _)| k.ends_with(what)) {
            let name = key.strip_suffix(what).unwrap();
            let old = there.get(key);
            let show = |t: &[f64; 2]| format!("{:.3} {:>9.3}", t[0], t[1]);
            writeln!(out, "  {name:<14}{:>24}{:>24}{:>10}", show(t), old.map_or("-".into(), show), old.map_or("-".into(), |o| format!("{:.0} x", o[0] / t[0]))).unwrap();
        }
        out += "\n";
    }
    print!("{out}");
}

/// A sketch, the point it is pulled at, and something that cannot hold.
type Case = (Sketch, PointId, Ask);

/// A comb with rounded teeth, all straight lines level or upright. It is pulled at the first tooth. The top of that is level and
/// cannot be upright as well.
fn comb(things: usize) -> Case {
    let teeth = ((things + 4) / 8).max(1);
    let mut row = vec![];
    for i in 0..teeth {
        let (x, y) = (16.0 * i as f64, 20.0 + (i % 3) as f64);
        row.extend([[x + 10.0, 0.0], [x + 10.0, y], [x + 16.0, y], [x + 16.0, 0.0]]);
    }
    let x = 16.0 * teeth as f64;
    row.extend([[x + 10.0, 0.0], [x + 10.0, -15.0], [0.0, -15.0]]);
    let mut s = Sketch::new();
    let mut p = vec![PointId::ORIGIN];
    p.extend(row.into_iter().map(|[x, y]| s.add_point(Point2::new(x, y)).unwrap()));
    let l: Vec<EntityId> = (0..p.len()).map(|i| s.line(p[i], p[(i + 1) % p.len()]).unwrap()).collect();
    for (i, &e) in l.iter().enumerate() { s.tie(if i % 2 == 0 { ConKind::Level(Span::Line(e)) } else { ConKind::Upright(Span::Line(e)) }).unwrap(); }
    s.fillet(&p[1..=4 * teeth], 1.5).unwrap();
    let held = s.entity(l[2]).and_then(|e| e.ends()).unwrap()[0];
    (s, held, ConKind::Upright(Span::Line(l[2])).into())
}

/// A strip of slanted triangles, and six of seven bars have a length: everything depends on everything. It is pulled at its end, and
/// that cannot be ten times as far away.
fn truss(things: usize) -> Case {
    let mut s = Sketch::new();
    let mut p = vec![PointId::ORIGIN];
    for i in 1..=things / 2 {
        let (x, y) = (10.0 * i as f64, if i % 2 == 1 { 17.0 } else { 0.0 });
        p.push(s.add_point(Point2::new(0.98 * x - 0.2 * y, 0.2 * x + 0.98 * y)).unwrap());
    }
    let mut bars = 0;
    for i in 1..p.len() {
        for j in i.saturating_sub(2)..i {
            let e = s.line(p[j], p[i]).unwrap();
            bars += 1;
            if bars % 7 != 3 { let k = ConKind::Len(e); s.tie(k.value(s.measure(&k).unwrap())).unwrap(); }
        }
    }
    let (q, k) = (p[p.len() - 1], |q| ConKind::Dist { p: PointId::ORIGIN, q, along: None });
    let far = k(q).value(10.0 * s.measure(&k(q)).unwrap());
    (s, q, far)
}

fn times((mut s, p, no): Case) -> [[f64; 2]; 11] {
    assert!(s.solve().ok);
    let (rest, from) = (s.clone(), s.point(p).unwrap());
    let way = |i: usize| { let u = i as f64 / 40.0; Point2::new(from.x + 4.0 * u.sin(), from.y + 6.0 * (1.7 * u).sin()) };
    let mut d = Drag::point(p);
    let drag = clock(|i| assert!(d.step(&mut s, way(i)).ok));
    let first = clock(|i| assert!(Drag::point(p).step(&mut rest.clone(), way(i)).ok));
    let long = ConKind::Len(rest.entities()[2].id);
    let long = long.value(1.1 * rest.measure(&long).unwrap());
    let ends = rest.entities()[rest.entities().len() / 2].what.ends().unwrap();
    let mid = rest.point(ends[0]).unwrap().lerp(rest.point(ends[1]).unwrap(), 0.4);
    let mut bites = vec![];
    let ways = clock(|_| {
        let mut job = WaysJob::new(&rest);
        loop {
            let t = Instant::now();
            let part = job.step(Duration::ZERO);
            bites.push(ms(t));
            if part >= 1.0 { break; }
        }
    });
    [
        drag,
        first,
        clock(|_| { std::hint::black_box(rest.state()); }),
        clock(|_| { std::hint::black_box(rest.regions()); }),
        clock(|_| { std::hint::black_box(rest.clone()); }),
        clock(|i| { std::hint::black_box(rest.snap(mid + (way(i) - from) * 0.2, 1.5, &Pen::default())); }),
        clock(|_| { std::hint::black_box(rest.clone().solve()); }),
        clock(|_| { rest.clone().add(long.clone()).unwrap(); }),
        clock(|_| { rest.clone().add(no.clone()).unwrap_err(); }),
        ways,
        middle(bites),
    ]
}

/// How much runs on this computer: the mean number of busy threads in the last minute.
fn load() -> String { std::fs::read_to_string("/proc/loadavg").ok().and_then(|l| Some(l.split(' ').next()?.into())).unwrap_or("unknown".into()) }
fn lower(a: [f64; 2], b: [f64; 2]) -> [f64; 2] { [a[0].min(b[0]), a[1].min(b[1])] }
fn ms(since: Instant) -> f64 { since.elapsed().as_secs_f64() * 1e3 }
/// The time that half of all calls stay below, and the one that 99 of 100 stay below.
fn middle(mut l: Vec<f64>) -> [f64; 2] { l.sort_by(f64::total_cmp); [l[l.len() / 2], l[l.len() * 99 / 100]] }
/// Does something 300 times to warm up, then 1,000 times on the clock. What is slow is done less often.
fn clock(mut f: impl FnMut(usize)) -> [f64; 2] {
    let (start, mut n) = (Instant::now(), 0);
    while n < 300 && ms(start) < 300.0 { f(n); n += 1; }
    let (start, mut l) = (Instant::now(), vec![]);
    while l.len() < 5 || l.len() < 1000 && ms(start) < 700.0 { let t = Instant::now(); f(n + l.len()); l.push(ms(t)); }
    middle(l)
}

/// The times of the first version, by the same names.
fn node() -> HashMap<String, [f64; 2]> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Command::new("node").arg(here.join("tests/beside/speed.mjs")).arg(here.join("../../concept")).output();
    let Ok(out) = out else { println!("Node is not there to run the first version"); return HashMap::new() };
    if !out.status.success() { println!("The first version does not run: {}", String::from_utf8_lossy(&out.stderr)); }
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| {
        let (name, t) = l.split_once(" = ")?;
        let (a, b) = t.split_once(' ')?;
        Some((name.into(), [a.parse().ok()?, b.parse().ok()?]))
    }).collect()
}
