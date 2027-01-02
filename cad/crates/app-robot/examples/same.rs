//! Whether two files hold the same robot: its joints with their limits, its mass, and where every link stands in so many random poses.
//! `cargo run --release -p app-robot --example same -- 100 before.urdf after.xml`
use app_robot::{Robot, read};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [n, x, y] = &a[..] else { panic!("how many poses, and two files") };
    let (x, y): (Robot, Robot) = (read(x.as_ref()).unwrap(), read(y.as_ref()).unwrap());
    let moves = |r: &Robot| r.joints.iter().filter(|j| j.free() > 0).count();
    let mut s = 11u64;
    let mut next = |lo: f64, hi: f64| { s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); lo + (s >> 33) as f64 / (1u64 << 31) as f64 * (hi - lo) };
    let mut far = 0f64;
    let (mut worst, mut gone) = (String::new(), std::collections::BTreeSet::new());
    let mut lost = 0;
    let mut limits = 0;
    let plain = |s: &str| s.replace(|c: char| !c.is_alphanumeric(), "_");
    let to: Vec<Option<usize>> = x.joints.iter().map(|j| y.joints.iter().position(|k| plain(&k.name) == plain(&j.name)).or_else(|| y.joints.iter().position(|k| k.free() == j.free() && plain(&y.links[k.child].name) == plain(&x.links[j.child].name)))).collect();
    for (j, k) in x.joints.iter().zip(&to).filter(|j| j.0.free() == 1) { let Some(k) = k else { lost += 1; continue }; let k = &y.joints[*k]; if [(j.lo, k.lo), (j.hi, k.hi)].iter().any(|(a, b)| match (a, b) { (Some(a), Some(b)) => (a - b).abs() > 1e-9, (None, None) => false, _ => true }) { limits += 1; if std::env::var_os("SHOW").is_some() { println!("{}: {:?} {:?} -> {:?} {:?}", j.name, j.lo, j.hi, k.lo, k.hi); } } }
    for _ in 0..n.parse().unwrap_or(100) {
        let mut q = x.zero();
        for (q, j) in q.iter_mut().zip(&x.joints) { let n = q.len(); for v in q.iter_mut() { *v = if n == 1 { let lo = j.lo.unwrap_or(-1.0); next(lo, j.hi.unwrap_or(lo + 2.0)) } else { next(-1.0, 1.0) }; } }
        x.along(&mut q);
        let mut p = y.zero();
        for (q, k) in q.iter().zip(&to) { if let Some(k) = k && p[*k].len() == q.len() { p[*k].clone_from(q); } }
        y.along(&mut p);
        let (a, b) = (x.places(&q), y.places(&p));
        // one that floats stands where it likes: what counts is how the links stand to the first one
        let root = |r: &Robot, at: &[app_doc::app_joint::Place], name: &str| r.links.iter().position(|l| plain(&l.name) == name).map(|i| at[i]);
        let Some(first) = x.order().into_iter().map(|i| plain(&x.links[i].name)).find(|n| y.links.iter().any(|l| plain(&l.name) == *n)) else { println!("no link in common"); return };
        let (o, w) = (root(&x, &a, &first).unwrap(), root(&y, &b, &first).unwrap());
        // URDF puts a link where its joint is: the middle of its mass is the same place in both
        let mid = |l: &app_robot::Link| l.heavy.filter(|h| h.mass > 0.0).map_or(Default::default(), |h| h.middle);
        for (i, l) in x.links.iter().enumerate().filter(|l| !l.1.between) { if let Some(k) = y.links.iter().position(|k| plain(&k.name) == plain(&l.name)) { let d = (o.inverse().point(a[i].point(mid(l))) - w.inverse().point(b[k].point(mid(&y.links[k])))).norm() * 1000.0; if d > far { far = d; worst.clone_from(&l.name); } } else { gone.insert(l.name.clone()); } }
    }
    println!("{} joints -> {}, {:.6} kg -> {:.6}, {} motors -> {}, {limits} other limits, {lost} joints and {} links not found, places {far:.0e} mm apart {} {:?}", moves(&x), moves(&y), x.mass(), y.mass(), x.motors.len(), y.motors.len(), gone.len(), if far > 1e-3 { &worst } else { "" }, gone.iter().take(3).collect::<Vec<_>>());
}
