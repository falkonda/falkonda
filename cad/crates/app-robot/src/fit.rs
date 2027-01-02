//! Simple shapes for triangles: exactly the one they show, or one that lies closely around them. Simulators are quick and calm with those.
use crate::{MM, Shape, skin};
use app_joint::Place;
use app_mesh::Mesh;
use kern_math::Vec3;

/// The smallest circle around points, as its middle and radius.
fn circle(p: &[(f64, f64)]) -> (f64, f64, f64) {
    let inside = |c: (f64, f64, f64), q: (f64, f64)| (q.0 - c.0).hypot(q.1 - c.1) <= c.2 * (1.0 + 1e-10) + 1e-12;
    let two = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (a.0 - b.0).hypot(a.1 - b.1) / 2.0);
    let three = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        let (bx, by, cx, cy) = (b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1);
        let d = 2.0 * (bx * cy - by * cx);
        if d.abs() < 1e-300 { return [two(a, b), two(b, c), two(a, c)].into_iter().max_by(|x, y| x.2.total_cmp(&y.2)).unwrap_or(two(a, b)); }
        let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
        let (x, y) = ((cy * b2 - by * c2) / d, (bx * c2 - cx * b2) / d);
        (a.0 + x, a.1 + y, x.hypot(y))
    };
    // in no order at all it takes as long as there are points
    let mut p = p.to_vec();
    let mut s = 7u64;
    for i in (1..p.len()).rev() { s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); p.swap(i, (s >> 33) as usize % (i + 1)); }
    let Some(f) = p.first() else { return (0.0, 0.0, 0.0) };
    let mut c = (f.0, f.1, 0.0);
    for i in 1..p.len() {
        if inside(c, p[i]) { continue; }
        c = (p[i].0, p[i].1, 0.0);
        for j in 0..i {
            if inside(c, p[j]) { continue; }
            c = two(p[i], p[j]);
            for k in 0..j { if !inside(c, p[k]) { c = three(p[i], p[j], p[k]); } }
        }
    }
    c
}
/// A place whose z goes along `z`, and whose x is as near to `x` as it can be.
fn along(z: Vec3, x: Vec3) -> Option<Place> { let z = z.normalized()?; let x = (x - z * x.dot(z)).normalized().or_else(|| z.any_perp())?; Some(Place::from_frame(&app_joint_frame(z, x)?)) }
fn app_joint_frame(z: Vec3, x: Vec3) -> Option<kern_math::Frame> { kern_math::Frame::new(Vec3::ZERO, z, x) }

struct Seen { lo: Vec3, hi: Vec3, p: Vec<Vec3> }
fn seen(m: &Mesh, f: &Place) -> Seen {
    let b = f.inverse();
    let p: Vec<Vec3> = m.corners.iter().map(|c| b.point(*c)).collect();
    let (lo, hi) = p.iter().fold((Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY), -Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY)), |(l, h), p| (l.min(*p), h.max(*p)));
    Seen { lo, hi, p }
}
/// The directions of its largest flat sides, square to each other as far as there are any. Only the first is sure to be there.
fn sides(m: &Mesh) -> Vec<Vec3> {
    let mut all: Vec<(Vec3, f64)> = vec![];
    for t in skin::corners(m) {
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        let (l, Some(u)) = (n.norm(), n.normalized()) else { continue };
        match all.iter_mut().find(|a| a.0.dot(u).abs() > 0.999_999) { Some(a) => a.1 += l, None => if all.len() < 400 { all.push((u, l)); } }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.into_iter().map(|a| a.0).take(4).collect()
}
fn volume(m: &Mesh) -> f64 { skin::corners(m).map(|t| t[0].dot(t[1].cross(t[2])) / 6.0).sum() }
fn holds(s: &Shape) -> f64 { use std::f64::consts::PI; match s { Shape::Box([a, b, c]) => a * b * c, Shape::Cylinder { r, l } => PI * r * r * l, Shape::Capsule { r, l } => PI * r * r * (l + 4.0 / 3.0 * r), Shape::Ball { r } => 4.0 / 3.0 * PI * r * r * r, _ => f64::INFINITY } }
fn small(s: Shape) -> Shape { match s { Shape::Box(b) => Shape::Box(b.map(|v| v / MM)), Shape::Cylinder { r, l } => Shape::Cylinder { r: r / MM, l: l / MM }, Shape::Capsule { r, l } => Shape::Capsule { r: r / MM, l: l / MM }, Shape::Ball { r } => Shape::Ball { r: r / MM }, s => s } }

/// Tries all simple shapes that stand along these directions, each just around it.
fn tries(m: &Mesh) -> Vec<(Place, Shape)> {
    let mut frames = vec![Place::HOME];
    let s = sides(m);
    for (i, z) in s.iter().enumerate() { for (k, x) in s.iter().enumerate() { if i != k && z.dot(*x).abs() < 1e-3 { frames.extend(along(*z, *x)); } } frames.extend(along(*z, Vec3::X)); }
    if let Some(h) = skin::weigh(m, 1.0) { let (p, _) = h.main_axes(); for (z, x) in [(Vec3::Z, Vec3::X), (Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z)] { frames.extend(along(p.dir(z), p.dir(x))); } }
    let mut out = vec![];
    for f in frames {
        let s = seen(m, &f);
        let (size, mid) = (s.hi - s.lo, (s.lo + s.hi) / 2.0);
        if !size.is_finite() || size.x.min(size.y).min(size.z) <= 0.0 { continue; }
        let put = |c: Vec3, turn: &Place| turn.then(&Place { at: f.point(c), ..f });
        out.push((put(mid, &Place::HOME), Shape::Box([size.x, size.y, size.z])));
        // round ones along each of the three
        for (axis, get) in [(Vec3::Z, (|p: &Vec3| (p.x, p.y, p.z)) as fn(&Vec3) -> (f64, f64, f64)), (Vec3::X, |p| (p.y, p.z, p.x)), (Vec3::Y, |p| (p.z, p.x, p.y))] {
            let q: Vec<(f64, f64, f64)> = s.p.iter().map(get).collect();
            let (x, y, r) = circle(&q.iter().map(|q| (q.0, q.1)).collect::<Vec<_>>());
            let (lo, hi) = q.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.2), h.max(q.2)));
            let back = |x: f64, y: f64, z: f64| if axis == Vec3::Z { Vec3::new(x, y, z) } else if axis == Vec3::X { Vec3::new(z, x, y) } else { Vec3::new(y, z, x) };
            let Some(turn) = along(axis, if axis == Vec3::X { Vec3::Y } else { Vec3::X }) else { continue };
            out.push((put(back(x, y, (lo + hi) / 2.0), &turn), Shape::Cylinder { r, l: hi - lo }));
            // the ends of a capsule reach as far as each point asks for
            let up = q.iter().map(|q| q.2 - (r * r - (q.0 - x).powi(2) - (q.1 - y).powi(2)).max(0.0).sqrt()).fold(f64::NEG_INFINITY, f64::max);
            let down = q.iter().map(|q| q.2 + (r * r - (q.0 - x).powi(2) - (q.1 - y).powi(2)).max(0.0).sqrt()).fold(f64::INFINITY, f64::min);
            let l = (up - down).max(0.0);
            out.push((put(back(x, y, (up + down) / 2.0), &turn), if l > 1e-6 * r { Shape::Capsule { r, l } } else { Shape::Ball { r: r.max(q.iter().map(|q| ((q.0 - x).powi(2) + (q.1 - y).powi(2) + (q.2 - (up + down) / 2.0).powi(2)).sqrt()).fold(0.0, f64::max)) } }));
        }
    }
    out
}
/// The simple shape that these triangles are, up to how finely round things are divided. Its place is in mm, its sizes are in metres.
pub fn exact(m: &Mesh) -> Option<(Place, Shape)> {
    if m.triangles.len() < 12 || m.triangles.len() > 20_000 { return None; }
    let v = volume(m);
    let close = |s: &Shape, p: &Place| {
        // every corner lies on it, and so does the middle of every triangle, nearly
        let b = p.inverse();
        let size = holds(s).cbrt();
        let off = |q: Vec3| { let q = b.point(q); match s { Shape::Box(d) => { let e = Vec3::new(q.x.abs() - d[0] / 2.0, q.y.abs() - d[1] / 2.0, q.z.abs() - d[2] / 2.0); e.x.max(e.y).max(e.z).abs() } Shape::Cylinder { r, l } => (q.x.hypot(q.y) - r).max(q.z.abs() - l / 2.0).abs(), Shape::Ball { r } => (q.norm() - r).abs(), Shape::Capsule { r, l } => ((q - Vec3::new(0.0, 0.0, q.z.clamp(-l / 2.0, l / 2.0))).norm() - r).abs(), _ => f64::INFINITY } };
        m.triangles.iter().flatten().all(|c| off(m.corners[*c as usize]) < 1e-5 * size) && skin::corners(m).all(|t| off((t[0] + t[1] + t[2]) / 3.0) < if matches!(s, Shape::Box(_)) { 1e-5 } else { 0.03 } * size)
    };
    tries(m).into_iter().filter(|(_, s)| { let h = holds(s); v > 0.0 && v / h < 1.0 + 1e-5 && v / h > if matches!(s, Shape::Box(_)) { 1.0 - 1e-5 } else { 0.93 } }).find(|(p, s)| close(s, p)).map(|(p, s)| (p, small(s)))
}
/// A simple shape around a skin that is not much larger than it. Its place is in mm, its sizes are in metres.
pub fn around(hull: &Mesh) -> Option<(Place, Shape)> {
    let v = volume(hull);
    // a box or a cylinder at the same price is better than a capsule: it can stand
    let price = |s: &Shape| holds(s) * match s { Shape::Capsule { .. } => 1.03, Shape::Box(_) => 0.99, _ => 1.0 };
    let (p, s) = tries(hull).into_iter().min_by(|a, b| price(&a.1).total_cmp(&price(&b.1)))?;
    (holds(&s) < 1.18 * v).then(|| (p, small(s)))
}
/// A skin with at most about a hundred corners, as far out as before in all of that many directions. Simulators ask each corner at every step.
pub fn fewer(hull: &Mesh) -> Mesh {
    const MOST: usize = 128;
    if hull.corners.len() <= MOST { return hull.clone(); }
    let mut keep: Vec<usize> = (0..MOST).filter_map(|i| {
        // evenly spread over a ball
        let z = 1.0 - (2.0 * i as f64 + 1.0) / MOST as f64;
        let (r, a) = ((1.0 - z * z).sqrt(), i as f64 * 2.399_963_229_728_653);
        let d = Vec3::new(r * a.cos(), r * a.sin(), z);
        (0..hull.corners.len()).max_by(|x, y| hull.corners[*x].dot(d).total_cmp(&hull.corners[*y].dot(d)))
    }).collect();
    keep.sort_unstable();
    keep.dedup();
    skin::hull(&keep.iter().map(|i| hull.corners[*i]).collect::<Vec<_>>()).unwrap_or_else(|| hull.clone())
}
