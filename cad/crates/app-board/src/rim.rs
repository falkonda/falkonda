//! The outline of a board out of the many short lines it was drawn with: straight sides and true arcs, so that a screw hole is round
//! and a rounded corner can be measured.
use app_doc::circuit::Rim;

/// Points this close to an arc lie on it.
const NEAR: f64 = 0.004;
/// Two sides of an arc turn less than this against each other. More is a corner that somebody drew.
const BEND: f64 = 0.7;

type P = [f64; 2];
fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1]] }
fn cross(a: P, b: P) -> f64 { a[0] * b[1] - a[1] * b[0] }
fn dot(a: P, b: P) -> f64 { a[0] * b[0] + a[1] * b[1] }
fn far(a: P, b: P) -> f64 { dot(sub(a, b), sub(a, b)).sqrt() }
fn round(v: f64) -> f64 { (v * 1e6).round() / 1e6 }

/// Middle and radius of the circle through three points.
fn circle(a: P, b: P, c: P) -> Option<(P, f64)> {
    let (u, v) = (sub(b, a), sub(c, a));
    let d = 2.0 * cross(u, v);
    if d.abs() < 1e-9 { return None; }
    let m = [a[0] + (v[1] * dot(u, u) - u[1] * dot(v, v)) / d, a[1] + (u[0] * dot(v, v) - v[0] * dot(u, u)) / d];
    Some((m, far(m, a)))
}
/// How far it turns from one side to the next, to the left above zero.
fn turn(a: P, b: P, c: P) -> f64 { let (u, v) = (sub(b, a), sub(c, b)); cross(u, v).atan2(dot(u, v)) }

/// The points go once around, the first one is not told again at the end.
pub fn rim(p: &[P]) -> Rim {
    let mut p: Vec<P> = p.to_vec();
    p.dedup_by(|a, b| far(*a, *b) < 1e-5);
    while p.len() > 1 && far(p[0], p[p.len() - 1]) < 1e-5 { p.pop(); }
    let n = p.len();
    if n < 3 { return Rim::default(); }
    // all of it one circle
    if n >= 8 && let Some((m, r)) = circle(p[0], p[n / 3], p[2 * n / 3]) && p.iter().all(|q| (far(*q, m) - r).abs() < NEAR) && (0..n).all(|i| turn(p[i], p[(i + 1) % n], p[(i + 2) % n]).abs() < BEND) {
        let way = if turn(p[0], p[1], p[2]) > 0.0 { 1.0 } else { -1.0 };
        return Rim { at: vec![[round(m[0] + r), round(m[1]), way], [round(m[0] - r), round(m[1]), way]] };
    }
    // a line that is surely straight is where it starts
    let from = (0..n).max_by(|a, b| far(p[*a], p[(a + 1) % n]).total_cmp(&far(p[*b], p[(b + 1) % n]))).unwrap_or(0);
    p.rotate_left(from);
    p.push(p[0]);
    let mut at: Vec<[f64; 3]> = vec![];
    let mut i = 0;
    while i < n {
        let arc = || {
            let (a, b, c) = (p[i], p[i + 1], *p.get(i + 2)?);
            let first = turn(a, b, c);
            let (m, r) = circle(a, b, c)?;
            if first.abs() > BEND || first.abs() < 1e-3 { return None; }
            let mut j = i + 2;
            let mut all = first;
            while let Some(q) = p.get(j + 1) {
                let t = turn(p[j - 1], p[j], *q);
                if (far(*q, m) - r).abs() > NEAR || t * first <= 0.0 || t.abs() > 2.0 * first.abs() { break; }
                all += t;
                j += 1;
            }
            // the sides at both ends lie half beside it
            let all = all * (j - i) as f64 / (j - i - 1) as f64;
            (j - i >= 3 && all.abs() < 6.0).then(|| { let half = (far(a, p[j]) / (2.0 * r)).clamp(-1.0, 1.0).asin(); (j, (if all.abs() > std::f64::consts::PI { std::f64::consts::PI - half } else { half } / 2.0).tan() * all.signum()) })
        };
        match arc() {
            Some((j, k)) => { at.push([round(p[i][0]), round(p[i][1]), k]); i = j; }
            None => {
                // points in the middle of a straight side are no corners
                if !(at.last().is_some_and(|q| q[2] == 0.0) && turn([at[at.len() - 1][0], at[at.len() - 1][1]], p[i], p[i + 1]).abs() < 1e-5) { at.push([round(p[i][0]), round(p[i][1]), 0.0]); }
                i += 1;
            }
        }
    }
    Rim { at }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn arc(m: P, r: f64, a: f64, b: f64, n: usize) -> Vec<P> { (0..=n).map(|i| { let w = (a + (b - a) * i as f64 / n as f64).to_radians(); [m[0] + r * w.cos(), m[1] + r * w.sin()] }).collect() }

    #[test]
    fn round_corners_and_holes_are_round_again() {
        let mut p = vec![];
        for (m, a) in [([17.0, -7.0], -90.0), ([17.0, 7.0], 0.0), ([-17.0, 7.0], 90.0), ([-17.0, -7.0], 180.0)] { p.extend(arc(m, 3.0, a, a + 90.0, 9)); }
        let r = rim(&p);
        assert_eq!(r.at.len(), 8, "{r:?}");
        let k = std::f64::consts::FRAC_PI_8.tan();
        assert_eq!(r.at.iter().filter(|q| (q[2] - k).abs() < 1e-6).count(), 4, "{r:?}");
        // a hole goes the other way round
        let mut h = arc([2.0, 1.0], 1.6, 0.0, 360.0, 32);
        h.reverse();
        assert_eq!(rim(&h).at, [[3.6, 1.0, -1.0], [0.4, 1.0, -1.0]]);
    }
    #[test]
    fn corners_stay_corners() {
        let square = [[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(rim(&square).at.len(), 4);
        let eight = arc([0.0, 0.0], 10.0, 0.0, 315.0, 7);
        assert!(rim(&eight).at.len() == 8 && rim(&eight).at.iter().all(|q| q[2] == 0.0));
        // more than half around, as at a notch
        let mut p = arc([0.0, 0.0], 5.0, -120.0, 120.0, 24);
        p.push([-9.0, 4.330127]);
        p.push([-9.0, -4.330127]);
        let r = rim(&p);
        assert!(r.at.len() == 4 && r.at.iter().any(|q| (q[2] - 60f64.to_radians().tan()).abs() < 1e-4), "{r:?}");
    }
}
