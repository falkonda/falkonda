//! Bodies that a step turned and moved, when the file does not say how. The flat faces of the body before and after show it.
use super::*;
use kern_math::Transform;

/// A flat face as seen from the middle of its body: where it looks, how far out it lies, and how large its outline is.
struct Side { n: Vec3, far: f64, rim: f64 }
fn sides(b: &kern_occt::Body, middle: Vec3) -> Vec<Side> {
    let mut l: Vec<Side> = lies(b).unwrap_or_default().into_iter().filter_map(|l| {
        let Sits::Plane { o, n } = l.sits else { return None };
        let k = l.rim.len().max(1) as f64;
        let c = l.rim.iter().fold(Vec3::ZERO, |a, p| a + *p) / k;
        Some(Side { n, far: (o - middle).dot(n), rim: l.rim.iter().map(|p| p.dist(c)).sum::<f64>() / k })
    }).collect();
    l.sort_by(|a, b| b.rim.total_cmp(&a.rim));
    l
}
/// The turn that takes two directions to two others.
fn turn(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> Option<[Vec3; 3]> {
    let axes = |(x, y): (Vec3, Vec3)| { let z = x.cross(y).normalized()?; Some([x, z.cross(x), z]) };
    let (p, q) = (axes(a)?, axes(b)?);
    // The columns: where X, Y and Z go.
    Some([Vec3::X, Vec3::Y, Vec3::Z].map(|v| q[0] * p[0].dot(v) + q[1] * p[1].dot(v) + q[2] * p[2].dot(v)))
}
/// A turn as three, around X, then Y, then Z, in degrees.
fn three([x, y, z]: [Vec3; 3]) -> [f64; 3] {
    let about_y = (-x.z).clamp(-1.0, 1.0).asin();
    let (about_x, about_z) = if x.z.abs() < 1.0 - 1e-12 { (y.z.atan2(z.z), x.y.atan2(x.x)) } else { (0.0, (-y.x).atan2(y.y)) };
    [about_x, about_y, about_z].map(|w| { let d = w.to_degrees(); let r = (d * 1e6).round() / 1e6; (if (d - r).abs() < 1e-7 { r } else { d }) + 0.0 })
}
fn whole([x, y, z]: [f64; 3]) -> Option<Transform> {
    let one = |d: Vec3, w: f64| if w == 0.0 { Some(Transform::IDENTITY) } else { Transform::rotation(Vec3::ZERO, d, w.to_radians()) };
    Some(one(Vec3::X, x)?.then(&one(Vec3::Y, y)?).then(&one(Vec3::Z, z)?))
}
/// How a body got from one place to the other: turned around X, Y and Z, and then moved.
fn between(a: &kern_occt::Body, b: &kern_occt::Body) -> Option<([f64; 3], Vec3)> {
    let (m, n) = (Measure::of(a).ok()?, Measure::of(b).ok()?);
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(1.0);
    if !near(m.volume, n.volume) || !near(m.area, n.area) { return None; }
    let at = |c: [f64; 3]| Vec3::new(c[0], c[1], c[2]);
    let (c, d) = (at(m.center), at(n.center));
    let (p, q) = (sides(a, c), sides(b, d));
    let first = p.first()?;
    let second = p.iter().find(|s| s.n.cross(first.n).norm() > 0.1)?;
    let alike = |a: &Side, b: &Side| (a.far - b.far).abs() < 1e-4 && (a.rim - b.rim).abs() < 1e-3;
    let mut tried = 0;
    for f in q.iter().filter(|s| alike(first, s)) { for s in q.iter().filter(|s| alike(second, s) && (s.n.dot(f.n) - second.n.dot(first.n)).abs() < 1e-6) {
        tried += 1;
        if tried > 24 { return None; }
        let Some(t) = turn((first.n, second.n), (f.n, s.n)).map(three) else { continue };
        let Some(by) = whole(t) else { continue };
        let shift = d - by.point(c);
        if crate::solid::changed(a, &by.then(&Transform::translation(shift))).and_then(|b| Measure::of(&b).ok()).is_some_and(|m| m.same(&n)) { return Some((t, shift)); }
    } }
    None
}

impl Maker<'_> {
    /// The moves that bring the bodies to where they are after the step.
    pub(super) fn went(&mut self, want: &[Solid]) -> Option<Way> {
        let mut left: Vec<&Solid> = want.iter().collect();
        let mut old = vec![];
        for b in self.bodies().to_vec() {
            let m = self.measure(&b)?;
            match left.iter().position(|w| Measure::of(&w.body).is_ok_and(|n| n.same(&m))) { Some(i) => { left.swap_remove(i); } None => old.push(b) }
        }
        if std::env::var_os("EXCHANGE_LOUD").is_some() { for b in &old { eprintln!("  went from {:.4?}", self.measure(b)); } for w in &left { eprintln!("  went to   {:.4?}", Measure::of(&w.body).ok()); } }
        if old.is_empty() || old.len() != left.len() || old.len() > 24 { return None; }
        // Bodies that went the same way go in one step.
        let mut ways: Vec<([f64; 3], Vec3, Vec<Name>)> = vec![];
        for b in old {
            // What moved the others is tried first, so that they stay together.
            let known = ways.iter().position(|(t, s, _)| whole(*t).and_then(|w| crate::solid::changed(&b.body, &w.then(&Transform::translation(*s)))).and_then(|b| Measure::of(&b).ok()).is_some_and(|m| left.iter().any(|w| Measure::of(&w.body).is_ok_and(|n| n.same(&m)))));
            if let Some(k) = known { ways[k].2.push(b.id); continue; }
            let (t, s) = left.iter().find_map(|w| between(&b.body, &w.body))?;
            ways.push((t, s, vec![b.id]));
        }
        let n = |v: f64| Said::plain(if (v - (v * 1e6).round() / 1e6).abs() < 1e-8 { (v * 1e6).round() / 1e6 + 0.0 } else { v }).num();
        let mut out = vec![];
        for (t, s, bodies) in ways {
            let turns: Vec<(Axis, f64)> = [Axis::X, Axis::Y, Axis::Z].into_iter().zip(t).filter(|t| t.1.abs() > 1e-9).collect();
            let last = turns.len().max(1) - 1;
            for i in 0..=last {
                let (axis, turn) = turns.get(i).cloned().unwrap_or((Axis::Z, 0.0));
                let s = if i == last { s } else { Vec3::ZERO };
                out.push(Does::Move(st::Move { bodies: bodies.clone(), x: n(s.x), y: n(s.y), z: n(s.z), axis, turn: n(turn), ..Default::default() }));
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kern_script::{Kernel, kernel::{BoolOp, Ctx}};
    /// Nothing about this one is the same from two sides.
    fn hook() -> kern_occt::Body {
        let cx = Ctx::new(0, Default::default());
        let bar = |o: Vec3, s: Vec3| kern_occt::Occt.cuboid(&cx, &Frame::WORLD.with_origin(o), s).unwrap();
        let (a, b, c) = (bar(Vec3::ZERO, Vec3::new(30.0, 8.0, 5.0)), bar(Vec3::ZERO, Vec3::new(6.0, 20.0, 5.0)), bar(Vec3::ZERO, Vec3::new(4.0, 5.0, 17.0)));
        kern_occt::Occt.boolean(&cx, BoolOp::Union, &[&a, &b, &c], &[]).unwrap().remove(0)
    }
    #[test]
    fn a_turned_body_is_found_again() {
        let a = hook();
        for t in [[0.0, 0.0, 90.0], [20.0, -35.0, 110.0], [0.0, 90.0, 40.0], [180.0, 0.0, 0.0]] {
            let to = whole(t).unwrap().then(&Transform::translation(Vec3::new(12.0, -7.0, 3.5)));
            let b = crate::solid::changed(&a, &to).unwrap();
            let (found, shift) = between(&a, &b).unwrap_or_else(|| panic!("{t:?} is not found"));
            let got = whole(found).unwrap().then(&Transform::translation(shift));
            for p in [Vec3::ZERO, Vec3::X * 30.0, Vec3::Y * 20.0, Vec3::Z * 17.0] { assert!(got.point(p).dist(to.point(p)) < 1e-5, "{t:?} became {found:?}"); }
        }
    }
    #[test]
    fn another_body_is_not_the_same_one_moved() {
        let cx = Ctx::new(0, Default::default());
        let bar = |x: f64| kern_occt::Occt.cuboid(&cx, &Frame::WORLD, Vec3::new(x, 8.0, 5.0)).unwrap();
        assert!(between(&bar(30.0), &bar(31.0)).is_none());
    }
}
