//! Reads robots, writes each in all three ways, reads those again, and says what is different. For trying it on many files:
//! `cargo run -p app-robot --example tour -- robots/*.urdf`
use app_robot::{Form, Kind, Robot, mjcf, read, read_text, sdf, urdf};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

fn write(r: &Robot, f: Form) -> String { let name = |p: &Path| p.display().to_string(); match f { Form::Urdf => urdf::write(r, &name).0, Form::Sdf => sdf::write(r, &name).0, Form::Mjcf => mjcf::write(r, &name).0 } }
/// How far links with the same name are from each other, at most, in joints that stand anywhere.
fn apart(a: &Robot, b: &Robot, seed: u64, rooted: bool) -> Result<f64, String> {
    let mut s = seed;
    let mut far: f64 = 0.0;
    for _ in 0..5 {
        let mut q = a.zero();
        let mut p = b.zero();
        for (i, j) in a.joints.iter().enumerate() {
            if j.free() != 1 { continue; }
            s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let t = (s >> 33) as f64 / (1u64 << 31) as f64;
            let v = j.lo.unwrap_or(-1.0) + t * (j.hi.unwrap_or(1.0) - j.lo.unwrap_or(-1.0));
            q[i][0] = v;
            let k = b.joint(&j.name).or(b.joint(&format!("{}_joint", j.name))).ok_or_else(|| format!("{} is gone", j.name))?;
            if p[k].len() != 1 { return Err(format!("{} is of another kind", j.name)); }
            p[k][0] = v;
        }
        a.along(&mut q);
        b.along(&mut p);
        let (x, y) = (a.places(&q), b.places(&p));
        // where the first link stands is up to the simulator in URDF
        let base = |r: &Robot, at: &[app_joint::Place], l: usize| { if !rooted { return app_joint::Place::HOME; } let mut l = l; while let Some(j) = r.holds(l) { l = r.joints[j].parent; } at[l] };
        for (i, l) in a.links.iter().enumerate().filter(|l| !l.1.between) {
            if l.heavy.is_none() { continue; }
            let k = b.link(&l.name).ok_or_else(|| format!("{} is gone", l.name))?;
            // a point of the link that all agree on
            let m = l.heavy.map_or(kern_math::Vec3::ZERO, |h| h.middle);
            let n = b.links[k].heavy.map_or(m, |h| h.middle);
            let (u, v) = (x[i].then(&base(a, &x, i).inverse()).point(m), y[k].then(&base(b, &y, k).inverse()).point(n));
            far = far.max((u - v).norm());
        }
    }
    Ok(far)
}
/// Whether two texts say the same, but for rounding.
fn same(a: &str, b: &str) -> Option<String> {
    let words = |l: &str| l.split(|c: char| c.is_whitespace() || "<>\"=".contains(c)).map(String::from).collect::<Vec<_>>();
    let one = |(a, b): (&String, &String)| a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-7 || ((a - b).abs() - std::f64::consts::TAU).abs() < 1e-5);
    a.lines().zip(b.lines()).filter(|l| !l.0.contains("hardwareInterface") && !l.0.contains("<compiler")).find(|(a, b)| { let (a, b) = (words(a), words(b)); a.len() != b.len() || !a.iter().zip(&b).all(one) }).map(|l| format!("\n        {}\n        {}", l.0.trim(), l.1.trim()))
}
fn main() {
    let files: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    // one alone: what is said about it, too
    if let [f] = &files[..] && let Ok(r) = read(f) { for n in &r.notes { println!("  - {}", n.english()); } for l in &r.links { println!("  {} {:?}", l.name, l.heavy.map(|h| (h.mass, h.about))); } }
    let all: Vec<(bool, String)> = files.par_iter().map(|f| {
        let name = f.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join(" < ");
        let r = match read(f) { Ok(r) => r, Err(e) => return (false, format!("NO   {name}: {}", e.english())) };
        let moves = |r: &Robot| r.joints.iter().filter(|j| j.free() > 0).count();
        let mut s = format!("{name}: {} links, {} joints, {} motors, {} loops, {:.4} kg, {} notes", r.links.iter().filter(|l| !l.between).count(), moves(&r), r.motors.len(), r.loops.len(), r.mass(), r.notes.len());
        let mut ok = true;
        for k in Form::ALL {
            let t = write(&r, k);
            match read_text(&t) {
                Ok(b) => {
                    let m = (b.mass() - r.mass()).abs();
                    let balls = r.joints.iter().any(|j| matches!(j.kind, Kind::Ball | Kind::Plane | Kind::Screw { .. }));
                    let d = apart(&r, &b, 7, k == Form::Urdf && r.roots().len() == 1);
                    if d.as_ref().is_ok_and(|d| *d < 1e-9) && m < 2e-4 * r.links.len() as f64 && (balls || moves(&b) == moves(&r)) && same(&t, &write(&b, k)).is_none() { continue; }
                    ok = false;
                    s += &format!("\n     {}: {} joints, mass off by {m:.2e}, places {d:?}, {}", k.name(), moves(&b), same(&t, &write(&b, k)).unwrap_or_default());
                }
                Err(e) => { ok = false; s += &format!("\n     {}: {}", k.name(), e.english()); }
            }
        }
        (ok, format!("{} {s}", if ok { "ok  " } else { "BAD " }))
    }).collect();
    for a in &all { println!("{}", a.1); }
    println!("{} of {} are the same after the tour", all.iter().filter(|a| a.0).count(), all.len());
}
