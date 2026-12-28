//! Fills a flat outline with holes: cuts it into triangles.
use kern_math::Vec2;

fn cross(a: Vec2, b: Vec2, c: Vec2) -> f64 { (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) }
fn area(l: &[Vec2]) -> f64 { (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a.x * b.y - a.y * b.x }).sum::<f64>() / 2.0 }
fn inside(a: Vec2, b: Vec2, c: Vec2, p: Vec2) -> bool { cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0 }
fn clean(l: &[Vec2]) -> Vec<Vec2> { let mut v: Vec<Vec2> = vec![]; for p in l { if v.last().is_none_or(|q| q.dist(*p) > 1e-9) { v.push(*p); } } while v.len() > 1 && v[0].dist(v[v.len() - 1]) < 1e-9 { v.pop(); } v }

/// Whether somebody who stands at `m` is seen from the corner `q` of an outline that turns left, looking into its inside.
fn faces(before: Vec2, q: Vec2, after: Vec2, m: Vec2) -> bool {
    let (a, b) = (cross(before, q, m) >= 0.0, cross(q, after, m) >= 0.0);
    if cross(before, q, after) > 0.0 { a && b } else { a || b }
}

/// Triangles that turn left. Outline and holes may turn either way; nothing may cross.
pub fn triangles(outer: &[Vec2], holes: &[Vec<Vec2>]) -> Vec<[Vec2; 3]> {
    let mut ring = clean(outer);
    if ring.len() < 3 { return vec![]; }
    if area(&ring) < 0.0 { ring.reverse(); }
    // each hole is tied to the outline by a cut, the rightmost first
    let mut holes: Vec<Vec<Vec2>> = holes.iter().map(|h| clean(h)).filter(|h| h.len() > 2).collect();
    for h in &mut holes { if area(h) > 0.0 { h.reverse(); } }
    let right = |h: &[Vec2]| (0..h.len()).max_by(|a, b| h[*a].x.total_cmp(&h[*b].x)).unwrap_or(0);
    holes.sort_by(|a, b| b[right(b)].x.total_cmp(&a[right(a)].x));
    for h in holes {
        let i = right(&h);
        let m = h[i];
        // the nearest place of the outline to the right, then the best corner that sees it
        let mut hit: Option<(f64, usize)> = None;
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            // only sides that go up have their inside on the left. The two sides of an earlier cut lie on each other.
            if a.y > m.y || b.y <= m.y { continue; }
            let x = a.x + (m.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x >= m.x - 1e-12 && hit.is_none_or(|h| x < h.0) { hit = Some((x, k)); }
        }
        let Some((x, k)) = hit else { continue };
        let next = (k + 1) % ring.len();
        let mut at = if ring[k].x > ring[next].x { k } else { next };
        let p = Vec2::new(x, m.y);
        let (a, b, c) = if ring[at].y > m.y { (m, p, ring[at]) } else { (m, ring[at], p) };
        let mut best = (f64::INFINITY, f64::INFINITY);
        for (j, q) in ring.iter().enumerate() {
            if q.x < m.x || !inside(a, b, c, *q) { continue; }
            // where an earlier cut begins the corner stands there twice, and only one of them looks this way
            if !faces(ring[(j + ring.len() - 1) % ring.len()], *q, ring[(j + 1) % ring.len()], m) { continue; }
            let (slope, far) = ((q.y - m.y).abs() / (q.x - m.x).max(1e-12), m.dist(*q));
            if slope < best.0 - 1e-12 || slope <= best.0 + 1e-12 && far < best.1 { (best, at) = ((slope, far), j); }
        }
        let mut new = ring[..=at].to_vec();
        new.extend(h[i..].iter().chain(&h[..=i]));
        new.extend(&ring[at..]);
        ring = new;
    }
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut out = Vec::with_capacity(ring.len());
    let mut slack = 0;
    let mut i = 0;
    while left.len() > 3 {
        let n = left.len();
        let (a, b, c) = (ring[left[(i + n - 1) % n]], ring[left[i % n]], ring[left[(i + 1) % n]]);
        let t = cross(a, b, c);
        let same = |p: Vec2| p == a || p == b || p == c;
        let ear = t > 1e-14 && !left.iter().any(|j| { let p = ring[*j]; !same(p) && inside(a, b, c, p) });
        // a whole round without an ear: take the next one that bends the right way, so that it always ends
        if ear || (slack > n && t > -1e-14) || slack > 2 * n {
            if t > 1e-14 { out.push([a, b, c]); }
            left.remove(i % n);
            slack = 0;
            i = if i == 0 { 0 } else { i - 1 };
        } else { i = (i + 1) % n; slack += 1; }
        i %= left.len();
    }
    let (a, b, c) = (ring[left[0]], ring[left[1]], ring[left[2]]);
    if cross(a, b, c) > 1e-14 { out.push([a, b, c]); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;
    fn sum(t: &[[Vec2; 3]]) -> f64 { t.iter().map(|t| cross(t[0], t[1], t[2]) / 2.0).sum() }
    fn round(x: f64, y: f64, r: f64, n: usize) -> Vec<Vec2> { (0..n).map(|i| { let a = i as f64 / n as f64 * TAU; Vec2::new(x + a.cos() * r, y + a.sin() * r) }).collect() }

    #[test]
    fn outlines_with_holes_are_filled_exactly() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|p| Vec2::new(p.0, p.1));
        assert!((sum(&triangles(&square, &[])) - 100.0).abs() < 1e-9);
        let mut back = square;
        back.reverse();
        assert!((sum(&triangles(&back, &[])) - 100.0).abs() < 1e-9);
        // holes side by side, one above the other, and at the same height
        let holes = vec![round(3.0, 3.0, 1.5, 24), round(7.0, 3.0, 1.5, 24), round(3.0, 7.0, 1.5, 24), round(7.0, 7.0, 1.5, 24)];
        let want = 100.0 - holes.iter().map(|h| area(h)).sum::<f64>();
        let t = triangles(&square, &holes);
        assert!((sum(&t) - want).abs() < 1e-9, "{} instead of {want}", sum(&t));
        assert!(t.iter().all(|t| cross(t[0], t[1], t[2]) > 0.0));
        // a star has corners that point inwards
        let star: Vec<Vec2> = (0..20).map(|i| { let (a, r) = (i as f64 / 20.0 * TAU, if i % 2 == 0 { 10.0 } else { 4.0 }); Vec2::new(a.cos() * r, a.sin() * r) }).collect();
        assert!((sum(&triangles(&star, &[round(0.3, 0.1, 2.0, 40)])) - area(&star) + area(&round(0.3, 0.1, 2.0, 40))).abs() < 1e-9);
        assert!(triangles(&square[..2], &[]).is_empty());
    }

    #[test]
    fn many_random_outlines() {
        let mut seed = 7u64;
        let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 10000) as f64 / 10000.0 };
        for _ in 0..4000 {
            let n = 8 + (rnd() * 40.0) as usize;
            let outer: Vec<Vec2> = (0..n).map(|i| { let (a, r) = (i as f64 / n as f64 * TAU, 12.0 + rnd() * 10.0); Vec2::new(a.cos() * r, a.sin() * r) }).collect();
            let holes: Vec<Vec<Vec2>> = (0..(rnd() * 6.0) as usize).map(|i| { let a = i as f64 / 6.0 * TAU; round(a.cos() * 5.5, a.sin() * 5.5, 0.6 + rnd() * 1.8, 3 + (rnd() * 20.0) as usize) }).collect();
            let want = area(&outer) - holes.iter().map(|h| area(h)).sum::<f64>();
            let t = triangles(&outer, &holes);
            let got = sum(&t);
            assert!((got - want).abs() < 1e-6, "{got} instead of {want} with {n} corners and {} holes", holes.len());
            // none of them reaches into a hole
            for h in &holes { let m = h.iter().fold(Vec2::ZERO, |a, p| a + *p) / h.len() as f64; assert!(!t.iter().any(|t| inside(t[0], t[1], t[2], m))); }
        }
    }
}
