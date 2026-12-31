//! A pin at work as a circuit for SPICE, for programs that know nothing of IBIS.

use crate::buffer::Buffer;
use crate::curve::Curve;
use std::fmt::Write;

/// So many values of an edge are written.
const VALUES: usize = 400;

fn table(curve: &Curve, x: &str) -> String {
    // Lines go on beyond the ends of a table here, but not in SPICE.
    let mut points = curve.points().to_vec();
    if let ([first, .., last], true) = (points.as_slice(), points.len() > 1) {
        let (a, b) = (first[0] - 10.0, last[0] + 10.0);
        let ends = [[a, curve.at(a).0], [b, curve.at(b).0]];
        points.insert(0, ends[0]);
        points.push(ends[1]);
    }
    let all: Vec<String> = points.iter().map(|p| format!("{:.9e},{:.9e}", p[0], p[1])).collect();
    format!("pwl({x},{})", all.join(","))
}

impl Buffer {
    /// Lines of a circuit that put this pin at `node`, with all that it does up to `end`. `name` keeps several apart.
    pub fn spice(&self, name: &str, node: &str, starts_high: bool, changes: &[(f64, bool)], end: f64) -> String {
        let mut out = String::new();
        let (always, up, down) = self.pulls();
        let mut line = |i: usize, (curve, from): (&Curve, Option<f64>), by: &str| {
            let x = from.map_or(format!("V({node})"), |v| format!("{v:.9e}-V({node})"));
            let _ = writeln!(out, "B{name}{i} {node} 0 I={by}{}", table(curve, &x));
        };
        always.into_iter().enumerate().for_each(|(i, p)| line(i, p, ""));
        if self.sends() {
            up.into_iter().for_each(|p| line(100, p, &format!("V({name}u)*")));
            down.into_iter().for_each(|p| line(101, p, &format!("V({name}d)*")));
            for (which, letter) in ["u", "d"].into_iter().enumerate() {
                let mut points = vec![(0.0, self.on(starts_high, changes, f64::NEG_INFINITY)[which])];
                for (k, &(at, _)) in changes.iter().enumerate() {
                    let last = changes.get(k + 1).map_or(end, |c| c.0).min(at + self.lasts());
                    let each = (0..VALUES).map(|i| at + (last - at) * i as f64 / VALUES as f64);
                    points.extend(each.map(|t| (t, self.on(starts_high, changes, t)[which])));
                }
                points.push((points.last().map_or(0.0, |p| p.0) + self.lasts() / VALUES as f64, self.on(starts_high, changes, end)[which]));
                points.dedup_by(|b, a| b.0 <= a.0);
                let _ = write!(out, "V{name}{letter} {name}{letter} 0 PWL(");
                for (i, (t, v)) in points.iter().enumerate() {
                    let _ = write!(out, "{}{t:.6e} {v:.6e}", if i > 0 && i % 8 == 0 { "\n+ " } else { " " });
                }
                let _ = writeln!(out, ")");
            }
        }
        let _ = writeln!(out, "C{name} {node} 0 {:.6e}", self.farads.max(1e-18));
        out
    }
}
