//! What a cable looks like: a tube along a line, or many wires side by side.
use kern_math::{Point3, Vec3};

/// Triangles with a place and a way out for each corner. The parts are 0 for the skin, 1 for the first end and 2 for the last one.
#[derive(Clone, Debug, Default)]
pub struct Shape { pub at: Vec<Point3>, pub out: Vec<Vec3>, pub part: Vec<u32>, pub tri: Vec<[u32; 3]> }

/// Two directions across the line at each point, which turn as little as they can on the way.
pub fn across(line: &[Point3]) -> Vec<(Vec3, Vec3)> {
    let n = line.len();
    let way = |i: usize| (line[(i + 1).min(n - 1)] - line[i.saturating_sub(1)]).normalized();
    let mut d = (0..n).find_map(way).unwrap_or(Vec3::Z);
    let mut u = d.any_perp().unwrap_or(Vec3::X);
    (0..n).map(|i| { d = way(i).unwrap_or(d); u = (u - d * u.dot(d)).normalized().or_else(|| d.any_perp()).unwrap_or(u); (u, d.cross(u)) }).collect()
}

/// Leaves out points where the line is straight enough: nothing is farther off than `fine`.
pub fn thin(line: &[Point3], fine: f64) -> Vec<Point3> {
    let mut keep = vec![false; line.len()];
    if line.len() < 3 { return line.to_vec(); }
    (keep[0], keep[line.len() - 1]) = (true, true);
    let mut open = vec![(0, line.len() - 1)];
    while let Some((a, b)) = open.pop() {
        let d = line[b] - line[a];
        let far = |p: Point3| { let v = p - line[a]; if d.norm2() > 0.0 { (v - d * (v.dot(d) / d.norm2()).clamp(0.0, 1.0)).norm() } else { v.norm() } };
        let Some((i, e)) = (a + 1..b).map(|i| (i, far(line[i]))).max_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
        if e > fine { keep[i] = true; open.extend([(a, i), (i, b)]); }
    }
    line.iter().zip(keep).filter(|k| k.1).map(|k| *k.0).collect()
}

/// A round tube along a line with closed ends. With `inner` it is hollow at its ends.
pub fn tube(line: &[Point3], r: f64, inner: f64, sides: usize) -> Shape {
    let (mut s, n) = (Shape::default(), line.len());
    if n < 2 { return s; }
    let f = across(line);
    let circle: Vec<(f64, f64)> = (0..sides).map(|k| (std::f64::consts::TAU * k as f64 / sides as f64).sin_cos()).collect();
    for (p, (u, v)) in line.iter().zip(&f) { for (y, x) in &circle { let o = *u * *x + *v * *y; s.at.push(*p + o * r); s.out.push(o); s.part.push(0); } }
    let m = sides as u32;
    for i in 0..n as u32 - 1 { for k in 0..m { let (a, b, c, d) = (i * m + k, i * m + (k + 1) % m, (i + 1) * m + (k + 1) % m, (i + 1) * m + k); s.tri.extend([[a, b, c], [a, c, d]]); } }
    for (end, i, side) in [(1, 0, -1.0), (2, n - 1, 1.0)] {
        let (u, v) = f[i];
        let out = u.cross(v) * side;
        let from = s.at.len() as u32;
        for q in [r, inner] { for (y, x) in &circle { s.at.push(line[i] + (u * *x + v * *y) * q); s.out.push(out); s.part.push(end); } }
        for k in 0..m { let (a, b, c, d) = (from + k, from + (k + 1) % m, from + m + (k + 1) % m, from + m + k); let t = if inner > 0.0 { vec![[a, b, c], [a, c, d]] } else { vec![[a, b, c]] }; s.tri.extend(t.into_iter().map(|t| if side > 0.0 { t } else { [t[0], t[2], t[1]] })); }
    }
    s
}

/// Where the wires of a bundle lie across it, each with half its thickness, and how thick the whole is: the thick ones inside.
pub fn packed(r: &[f64]) -> (Vec<(f64, f64)>, f64) {
    let mut order: Vec<usize> = (0..r.len()).collect();
    order.sort_by(|a, b| r[*b].total_cmp(&r[*a]).then(a.cmp(b)));
    let mut at = vec![(0.0, 0.0); r.len()];
    let mut laid: Vec<usize> = vec![];
    for i in order {
        // beside two that lie there, as near to the middle as it goes
        let mut best: Option<(f64, (f64, f64))> = None;
        let mut look = |p: (f64, f64)| {
            if laid.iter().all(|k| (p.0 - at[*k].0).hypot(p.1 - at[*k].1) >= r[*k] + r[i] - 1e-6) { let d = p.0.hypot(p.1) + r[i]; if best.is_none_or(|b| d < b.0 - 1e-9) { best = Some((d, p)); } }
        };
        match laid[..] { [] => look((0.0, 0.0)), [k] => look((at[k].0 + r[k] + r[i], at[k].1)), _ => {} }
        for (n, a) in laid.iter().enumerate() { for b in &laid[n + 1..] {
            let (p, q, ra, rb) = (at[*a], at[*b], r[*a] + r[i], r[*b] + r[i]);
            let d = (q.0 - p.0).hypot(q.1 - p.1);
            if d > ra + rb || d < 1e-9 { continue; }
            let x = (d * d + ra * ra - rb * rb) / (2.0 * d);
            let y = (ra * ra - x * x).max(0.0).sqrt();
            let (ux, uy) = ((q.0 - p.0) / d, (q.1 - p.1) / d);
            for s in [1.0, -1.0] { look((p.0 + ux * x - uy * y * s, p.1 + uy * x + ux * y * s)); }
        } }
        at[i] = best.map_or((0.0, 0.0), |b| b.1);
        laid.push(i);
    }
    // about the middle of the smallest circle around them, found step by step
    let mut c = (0.0, 0.0);
    let far = |c: (f64, f64)| (0..r.len()).map(|i| ((at[i].0 - c.0).hypot(at[i].1 - c.1) + r[i], i)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0));
    for k in 1..400 { let i = far(c).1; if r.is_empty() { break; } let t = 1.0 / f64::from(k + 1); c = (c.0 + (at[i].0 - c.0) * t * 0.5, c.1 + (at[i].1 - c.1) * t * 0.5); }
    let all = far(c).0;
    (at.iter().map(|p| (p.0 - c.0, p.1 - c.1)).collect(), all)
}

/// The lines of wires that lie side by side along one line and turn about each other once in `lay` mm. `more` is
/// how far they are turned on top of that from one end to the other.
pub fn strands(line: &[Point3], at: &[(f64, f64)], lay: f64, more: f64) -> Vec<Vec<Point3>> {
    let f = across(line);
    let mut gone = vec![0.0; line.len()];
    for i in 1..line.len() { gone[i] = gone[i - 1] + line[i].dist(line[i - 1]); }
    let all = gone.last().copied().unwrap_or(0.0).max(1e-9);
    at.iter().map(|(x, y)| line.iter().zip(&f).zip(&gone).map(|((p, (u, v)), g)| { let (s, c) = (std::f64::consts::TAU * g / lay + more * g / all).sin_cos(); *p + *u * (x * c - y * s) + *v * (x * s + y * c) }).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tube_is_closed_and_as_large_as_it_should_be() {
        let line: Vec<Point3> = (0..=40).map(|i| { let a = f64::from(i) * 0.05; Point3::new(30.0 * a.sin(), 30.0 - 30.0 * a.cos(), 0.0) }).collect();
        let s = tube(&line, 3.0, 0.0, 48);
        let v: f64 = s.tri.iter().map(|t| { let [a, b, c] = t.map(|i| s.at[i as usize]); a.dot(b.cross(c)) / 6.0 }).sum();
        let hand = std::f64::consts::PI * 9.0 * 60.0;
        assert!((v / hand - 1.0).abs() < 0.01, "{v} {hand}");
        for t in &s.tri { let [a, b, c] = t.map(|i| s.at[i as usize]); assert!((b - a).cross(c - a).dot(s.out[t[0] as usize]) > 0.0); }
        assert!(thin(&line, 0.05).len() < 36);
    }
    #[test]
    fn wires_lie_side_by_side() {
        // one, two, three and seven equal wires: the circles around them are known
        for (n, want) in [(1, 1.0), (2, 2.0), (3, 1.0 + 2.0 / 3f64.sqrt()), (7, 3.0)] { let (at, r) = packed(&vec![1.0; n]); assert!((r - want).abs() < 0.03, "{n}: {r} {want} {at:?}"); }
        let r = [0.5, 1.5, 0.8, 0.8, 0.5, 1.0, 0.65];
        let (at, all) = packed(&r);
        for i in 0..r.len() { assert!(at[i].0.hypot(at[i].1) + r[i] <= all + 1e-9); for j in 0..i { assert!((at[i].0 - at[j].0).hypot(at[i].1 - at[j].1) > r[i] + r[j] - 1e-6); } }
    }
}
