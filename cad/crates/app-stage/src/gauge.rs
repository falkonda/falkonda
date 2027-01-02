//! What lies between two things: axes, flat faces, edges, or simply the nearest places. The window and the page for the browser both measure with this.
use ecad_say::word;
use kern_math::Vec3;

/// A thing that is measured from, as far as its shape says something.
#[derive(Clone, Copy, Debug)]
pub enum Thing { /** The middle line of something round. */ Axis { o: Vec3, d: Vec3 }, Flat { o: Vec3, n: Vec3 }, Line { o: Vec3, d: Vec3 }, Ball { o: Vec3 }, Other }

/// A result: what it is, how much (in mm, or in degrees), and between which two places.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading { pub say: &'static str, pub value: f64, pub degrees: bool, pub a: Vec3, pub b: Vec3, /** More about it, each with its name. */ pub rows: Vec<Row> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row { pub name: &'static str, pub value: f64, pub degrees: bool, /** So many digits are worth telling. */ pub digits: usize }
fn mm(name: &'static str, value: f64, digits: usize) -> Row { Row { name, value, degrees: false, digits } }
fn turned(value: f64) -> Row { Row { name: word!("Angle"), value, degrees: true, digits: 2 } }

/// Triangles of a face, or the pieces of an edge.
#[derive(Clone, Debug, Default)]
pub struct Hull { pub tri: Vec<[Vec3; 3]>, pub line: Vec<[Vec3; 2]> }
impl Hull {
    pub fn face(tri: Vec<[Vec3; 3]>) -> Self { Self { tri, line: vec![] } }
    /// Long straight pieces are divided, so that the middle of one can be the nearest.
    pub fn edge(p: &[Vec3]) -> Self { Self { tri: vec![], line: p.windows(2).flat_map(|q| { let n = (q[0].dist(q[1]) / 0.5).ceil().clamp(1.0, 200.0) as usize; let (a, b) = (q[0], q[1]); (0..n).map(move |k| [a.lerp(b, k as f64 / n as f64), a.lerp(b, (k + 1) as f64 / n as f64)]) }).collect() } }
    fn near(&self, p: Vec3) -> Option<Vec3> { self.tri.iter().map(|t| on_triangle(p, t)).chain(self.line.iter().map(|l| on_line(p, l[0], l[1]))).min_by(|a, b| a.dist(p).total_cmp(&b.dist(p))) }
    /// Some of its points, spread over all of it.
    fn some(&self, most: usize) -> Vec<Vec3> { let n = self.tri.len() + self.line.len(); let step = n.div_ceil(most).max(1); self.tri.iter().map(|t| (t[0] + t[1] + t[2]) / 3.0).chain(self.line.iter().map(|l| l[0])).step_by(step).collect() }
}
fn on_line(p: Vec3, a: Vec3, b: Vec3) -> Vec3 { let d = b - a; a + d * ((p - a).dot(d) / d.norm2().max(1e-18)).clamp(0.0, 1.0) }
fn on_triangle(p: Vec3, t: &[Vec3; 3]) -> Vec3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let n = (b - a).cross(c - a);
    let k = n.norm2();
    if k > 1e-24 {
        let q = p - n * ((p - a).dot(n) / k);
        if (b - a).cross(q - a).dot(n) >= 0.0 && (c - b).cross(q - b).dot(n) >= 0.0 && (a - c).cross(q - c).dot(n) >= 0.0 { return q; }
    }
    [on_line(p, a, b), on_line(p, b, c), on_line(p, c, a)].into_iter().min_by(|x, y| x.dist(p).total_cmp(&y.dist(p))).unwrap_or(a)
}
/// The two places that are nearest to each other.
pub fn nearest(a: &Hull, b: &Hull) -> Option<(Vec3, Vec3)> {
    let mut best: Option<(Vec3, Vec3)> = None;
    for p in a.some(60) {
        let mut p = p;
        let mut q = b.near(p)?;
        for _ in 0..24 { let r = a.near(q)?; if r.dist(p) < 1e-9 { break; } p = r; q = b.near(p)?; }
        if best.is_none_or(|o| p.dist(q) < o.0.dist(o.1) - 1e-12) { best = Some((p, q)); }
    }
    best
}

/// Nearest places of two straight lines without ends, and whether they run side by side.
fn lines(o: Vec3, d: Vec3, q: Vec3, e: Vec3, like: Vec3) -> (Vec3, Vec3, bool) {
    if d.cross(e).norm() < 1e-7 { let a = o + d * (like - o).dot(d); return (a, q + e * (a - q).dot(e), true); }
    let (w, b) = (o - q, d.dot(e));
    let k = 1.0 - b * b;
    let (x, y) = (w.dot(d), w.dot(e));
    (o + d * ((b * y - x) / k), q + e * ((y - b * x) / k), false)
}

/// Between two things that were picked at `at`. `close` finds their nearest places, and is only asked when they count.
pub fn between(p: Thing, q: Thing, at: [Vec3; 2], close: impl Fn() -> Option<(Vec3, Vec3)>) -> Option<Reading> {
    let angle = |a: Vec3, b: Vec3| { let t = a.cross(b).norm().atan2(a.dot(b)).to_degrees(); if t > 90.0 { 180.0 - t } else { t } };
    let made = |say: &'static str, a: Vec3, b: Vec3, rows: Vec<Row>| {
        let d = b - a;
        let mut rows = rows;
        rows.extend([mm(word!("Along X"), d.x.abs(), 3), mm(word!("Along Y"), d.y.abs(), 3), mm(word!("Along Z"), d.z.abs(), 3)]);
        Some(Reading { say, value: d.norm(), degrees: false, a, b, rows })
    };
    // the nearest places are worth knowing where the main answer is another one
    let gap = || close().map(|(a, b)| vec![mm(word!("Nearest places"), a.dist(b), 2)]).unwrap_or_default();
    match (p, q) {
        (Thing::Axis { o, d }, Thing::Axis { o: r, d: e }) => {
            let (a, b, side) = lines(o, d, r, e, at[0]);
            if side && a.dist(b) < 1e-6 { let mut l = made(word!("On the same axis"), a, b, vec![])?; l.rows = gap(); return Some(l); }
            let mut rows = gap();
            if !side { rows.insert(0, turned(angle(d, e))); }
            made(word!("Between the axes"), a, b, rows)
        }
        (Thing::Flat { o, n }, Thing::Flat { o: r, n: m }) => {
            if n.cross(m).norm() < 1e-7 { let a = at[0] - n * (at[0] - o).dot(n); return made(word!("Between the faces"), a, a + n * (r - a).dot(n), vec![]); }
            let (a, b) = close()?;
            Some(Reading { say: word!("Angle"), value: angle(n, m), degrees: true, a, b, rows: vec![mm(word!("Nearest places"), a.dist(b), 2)] })
        }
        (Thing::Flat { o, n }, Thing::Axis { o: r, d } | Thing::Line { o: r, d }) | (Thing::Axis { o: r, d } | Thing::Line { o: r, d }, Thing::Flat { o, n }) if n.dot(d).abs() < 1e-7 => {
            let first = matches!(p, Thing::Flat { .. });
            let b = r + d * ((if first { at[1] } else { at[0] }) - r).dot(d);
            let a = b - n * (b - o).dot(n);
            let say = if matches!(p, Thing::Axis { .. }) || matches!(q, Thing::Axis { .. }) { word!("From the axis to the face") } else { word!("From the edge to the face") };
            if first { made(say, a, b, vec![]) } else { made(say, b, a, vec![]) }
        }
        (Thing::Line { o, d }, Thing::Line { o: r, d: e }) if d.cross(e).norm() < 1e-7 => { let (a, b, _) = lines(o, d, r, e, at[0]); made(word!("Between the edges"), a, b, vec![]) }
        (Thing::Ball { o }, Thing::Ball { o: r }) => made(word!("Between the middles"), o, r, gap()),
        _ => {
            let (a, b) = close()?;
            let turn = match (p, q) { (Thing::Line { d, .. }, Thing::Line { d: e, .. }) => Some(angle(d, e)), (Thing::Line { d, .. } | Thing::Axis { d, .. }, Thing::Flat { n, .. }) | (Thing::Flat { n, .. }, Thing::Line { d, .. } | Thing::Axis { d, .. }) => Some(90.0 - angle(d, n)), _ => None };
            made(word!("Nearest places"), a, b, turn.map(|t| vec![turned(t)]).unwrap_or_default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_and_their_nearest_places() {
        let (a, b, side) = lines(Vec3::ZERO, Vec3::X, Vec3::new(5.0, 3.0, 2.0), Vec3::Y, Vec3::ZERO);
        assert!(!side && a.dist(Vec3::new(5.0, 0.0, 0.0)) < 1e-12 && b.dist(Vec3::new(5.0, 0.0, 2.0)) < 1e-12);
        let (a, b, side) = lines(Vec3::ZERO, Vec3::Z, Vec3::new(3.0, 4.0, 9.0), -Vec3::Z, Vec3::new(1.0, 1.0, 7.0));
        assert!(side && (a.dist(b) - 5.0).abs() < 1e-12 && a.z == 7.0);
    }
    #[test]
    fn nearest_places_of_two_shapes() {
        let tri = |z: f64| Hull::face(vec![[Vec3::new(0.0, 0.0, z), Vec3::new(10.0, 0.0, z), Vec3::new(0.0, 10.0, z)]]);
        let (a, b) = nearest(&tri(0.0), &tri(4.0)).unwrap();
        assert!((a.dist(b) - 4.0).abs() < 1e-9);
        // two edges that pass each other
        let e = |a: Vec3, b: Vec3| Hull { tri: vec![], line: (0..40).map(|i| [a.lerp(b, i as f64 / 40.0), a.lerp(b, (i + 1) as f64 / 40.0)]).collect() };
        let (a, b) = nearest(&e(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)), &e(Vec3::new(3.0, -8.0, 6.0), Vec3::new(3.0, 9.0, 6.0))).unwrap();
        assert!((a.dist(b) - 6.0).abs() < 1e-9 && (a.x - 3.0).abs() < 1e-6);
    }
}
