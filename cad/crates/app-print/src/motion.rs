//! Time: speed up, cruise, slow down, and slow down for corners. The same look-ahead the controller of a machine does.

/// Seconds for moves of these lengths and top speeds; `j` = the largest speed² at the start of each, and at the end of the last. `add` gets each of them.
fn solve(l: &[f64], v: f64, j: &mut [f64], a: f64) -> f64 {
    let (n, a2) = (l.len(), 2.0 * a);
    for i in (0..n).rev() { j[i] = j[i].min(j[i + 1] + a2 * l[i]); }
    for i in 0..n { j[i + 1] = j[i + 1].min(j[i] + a2 * l[i]); }
    (0..n).map(|i| {
        let (p, q) = (j[i], j[i + 1]);
        let (top, u) = ((a2 * l[i] + p + q) / 2.0, p.sqrt() + q.sqrt());
        if top <= v * v { (2.0 * top.sqrt() - u) / a } else { (2.0 * v - u) / a + (l[i] - (2.0 * v * v - p - q) / a2) / v }
    }).sum()
}

/// How fast a machine goes around a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    /// The speed of each axis may jump by this many mm/s: Marlin, and what the slicers of Bambu Lab and Prusa count with.
    Jump(f64),
    /// A square corner is taken at this speed, others by their angle, tight curves as fast as the acceleration holds them on the line: Klipper.
    Square(f64),
}
impl Corner {
    /// The speed² a corner allows between two directions with these lengths on both sides.
    pub fn speed2(self, u: [f64; 2], w: [f64; 2], l0: f64, l1: f64, a: f64) -> f64 {
        match self {
            Self::Jump(j) => {
                // an axis that turns round only counts its faster half, as the controllers do
                let d = [0, 1].map(|k| if u[k] * w[k] < 0.0 { u[k].abs().max(w[k].abs()) } else { (w[k] - u[k]).abs() });
                let d = d[0].max(d[1]);
                if d < 1e-9 { f64::INFINITY } else { (j / d).powi(2) } 
            }
            Self::Square(v) => {
                // c = cosine of the turn, 1 = straight on
                let c = u[0] * w[0] + u[1] * w[1];
                let (s, k) = ((0.5 * (1.0 + c)).max(0.0).sqrt(), (0.5 * (1.0 - c)).max(0.0).sqrt());
                if k < 1e-6 { f64::INFINITY } else { (v * v * 0.414_213_56 * s / (1.0 - s)).min(0.5 * a * l0.min(l1) * s / k) }
            }
        }
    }
    /// The speed² a line may begin and end with.
    fn rest(self, v: f64) -> f64 { match self { Self::Jump(j) => j.min(v).powi(2), Self::Square(_) => 0.0 } }
}

/// Seconds for one line at one speed, from rest to rest.
pub fn along(p: &[[f32; 2]], closed: bool, v: f64, a: f64, corner: Corner) -> f64 {
    let n = p.len();
    if n < 2 { return 0.0; }
    let (mut l, mut j) = (Vec::with_capacity(n), Vec::with_capacity(n + 1));
    let (mut u, mut x, rest) = ([0.0; 2], p[0], corner.rest(v));
    for i in 1..=if closed { n } else { n - 1 } {
        let q = p[i % n];
        let d = [(q[0] - x[0]) as f64, (q[1] - x[1]) as f64];
        let s = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if s < 1e-6 { continue; }
        let w = [d[0] / s, d[1] / s];
        j.push(match l.last() { Some(b) => corner.speed2(u, w, *b, s, a).min(v * v), None => rest });
        l.push(s);
        (u, x) = (w, q);
    }
    if l.is_empty() { return 0.0; }
    j.push(rest);
    solve(&l, v, &mut j, a)
}

/// Seconds for a straight move from rest to rest.
pub fn hop(d: f64, v: f64, a: f64) -> f64 { if d <= 0.0 { 0.0 } else if d > v * v / a { d / v + v / a } else { 2.0 * (d / a).sqrt() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn by_hand() {
        // 100 mm at 100 mm/s with 1000 mm/s²: 0.1 s to speed up over 5 mm, 90 mm at full speed, 0.1 s to stop
        let line = [[0.0, 0.0], [100.0, 0.0]];
        assert!((along(&line, false, 100.0, 1000.0, Corner::Square(8.0)) - 1.1).abs() < 1e-9);
        assert!((hop(100.0, 100.0, 1000.0) - 1.1).abs() < 1e-9);
        // too short to get there: 4 mm at 1000 mm/s² take 2 × √(4 / 1000)
        assert!((along(&[[0.0, 0.0], [4.0, 0.0]], false, 100.0, 1000.0, Corner::Square(8.0)) - 2.0 * 0.004f64.sqrt()).abs() < 1e-9);
        // a point in the middle of a straight line changes nothing
        assert!((along(&[[0.0, 0.0], [37.0, 0.0], [100.0, 0.0]], false, 100.0, 1000.0, Corner::Square(8.0)) - 1.1).abs() < 1e-6);
        // a square corner is taken at 8 mm/s: two legs of 50 mm, each from 0 to 8 or from 8 to 0
        let leg = { let (v, a, c): (f64, f64, f64) = (100.0, 1000.0, 8.0); v / a + (v - c) / a + (50.0 - v * v / 2.0 / a - (v * v - c * c) / 2.0 / a) / v };
        assert!((along(&[[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]], false, 100.0, 1000.0, Corner::Square(8.0)) - 2.0 * leg).abs() < 1e-3);
        // where each axis may jump by 8 mm/s the line begins and ends with that, and a square corner is taken at 8
        let leg = (92.0 * 2.0) / 1000.0 + (50.0 - (1e4 - 64.0) / 1000.0) / 100.0;
        assert!((along(&[[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]], false, 100.0, 1000.0, Corner::Jump(8.0)) - 2.0 * leg).abs() < 1e-3);
        assert_eq!(along(&[[3.0, 3.0]], false, 100.0, 1000.0, Corner::Square(8.0)), 0.0);
    }
    #[test]
    fn against_small_steps_of_time() {
        // a zigzag, walked through with the greatest speed every place allows, looked up in steps of 0.001 mm
        let p: Vec<[f32; 2]> = (0..40).map(|i| [i as f32 * 1.7, if i % 2 == 0 { 0.0 } else { (i % 7) as f32 }]).collect();
        let (v, a, c) = (120.0, 3000.0, Corner::Square(8.0));
        let (mut at, mut limit, mut s) = (vec![0.0], vec![0.0], 0.0f64);
        for i in 1..p.len() {
            let d = |i: usize| { let (x, y) = ((p[i][0] - p[i - 1][0]) as f64, (p[i][1] - p[i - 1][1]) as f64); (x, y, x.hypot(y)) };
            let q = d(i); s += q.2; at.push(s);
            limit.push(if i + 1 < p.len() { let r = d(i + 1); c.speed2([q.0 / q.2, q.1 / q.2], [r.0 / r.2, r.1 / r.2], q.2, r.2, a).min(v * v) } else { 0.0 });
        }
        let h = 0.001; let n = (s / h) as usize; let top = |x: f64| at.iter().zip(&limit).map(|(p, l)| l + 2.0 * a * (x - p).abs()).fold(v * v, f64::min);
        let t: f64 = (0..n).map(|i| h / top((i as f64 + 0.5) * h).sqrt()).sum();
        let got = along(&p, false, v, a, c);
        assert!((got / t - 1.0).abs() < 0.004, "{got} {t}");
    }
}
