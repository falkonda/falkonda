//! A pin at work as a circuit for SPICE, for programs that know nothing of IBIS.

use crate::buffer::Buffer;
use crate::curve::Curve;
use std::fmt::Write;

/// So many values of an edge are written.
const VALUES: usize = 400;
/// A point of an edge that is closer than this to a line between others is left out.
const EVEN: f64 = 1e-4;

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

/// Leaves out what a straight line between the others says as well.
fn thinned(points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = points.first().copied().into_iter().collect();
    let mut from = 0;
    for next in 2..points.len() {
        let (a, b) = (points[from], points[next]);
        let is_off = |p: &(f64, f64)| (a.1 + (b.1 - a.1) * (p.0 - a.0) / (b.0 - a.0) - p.1).abs() > EVEN;
        if points[from + 1..next].iter().any(is_off) {
            from = next - 1;
            out.push(points[from]);
        }
    }
    out.extend(points.last().filter(|_| points.len() > 1));
    out
}

impl Buffer {
    /// Lines of a circuit that put this pin at `node`, with all that it does up to `end`. `name` keeps several apart.
    pub fn spice(&self, name: &str, node: &str, starts_high: bool, changes: &[(f64, bool)], end: f64) -> String {
        self.spice_from(name, node, "0", starts_high, changes, end)
    }

    /// The same for a chip whose ground is another node.
    pub fn spice_from(&self, name: &str, node: &str, ground: &str, starts_high: bool, changes: &[(f64, bool)], end: f64) -> String {
        let mut out = String::new();
        let (always, up, down) = self.pulls();
        let drives = up.is_some() || down.is_some();
        let volts = if ground == "0" { format!("V({node})") } else { format!("V({node},{ground})") };
        let mut line = |i: usize, (curve, from): (&Curve, Option<f64>), by: &str| {
            let x = from.map_or(volts.clone(), |v| format!("{v:.9e}-{volts}"));
            let _ = writeln!(out, "B{name}{i} {node} {ground} I={by}{}", table(curve, &x));
        };
        always.into_iter().enumerate().for_each(|(i, p)| line(i, p, ""));
        up.into_iter().for_each(|p| line(100, p, &format!("V({name}u)*")));
        down.into_iter().for_each(|p| line(101, p, &format!("V({name}d)*")));
        for (which, letter) in ["u", "d"].into_iter().enumerate().filter(|_| drives) {
            let begin = self.on(starts_high, changes, f64::NEG_INFINITY)[which];
            if !self.sends() || changes.is_empty() {
                let _ = writeln!(out, "V{name}{letter} {name}{letter} 0 {begin:.6e}");
                continue;
            }
            let mut points = vec![(0.0, begin)];
            for (k, &(at, _)) in changes.iter().enumerate() {
                let last = changes.get(k + 1).map_or(end, |c| c.0).min(at + self.lasts());
                let each = (0..VALUES).map(|i| at + (last - at) * i as f64 / VALUES as f64);
                points.extend(each.map(|t| (t, self.on(starts_high, changes, t)[which])));
                // It rests until the next one.
                points.push((last, self.on(starts_high, changes, last - 1e-18)[which]));
            }
            points.push((points.last().map_or(0.0, |p| p.0) + self.lasts() / VALUES as f64, self.on(starts_high, changes, end)[which]));
            points.dedup_by(|b, a| b.0 <= a.0);
            let _ = write!(out, "V{name}{letter} {name}{letter} 0 PWL(");
            for (i, (t, v)) in thinned(points).iter().enumerate() {
                let _ = write!(out, "{}{t:.9e} {v:.6e}", if i > 0 && i % 8 == 0 { "\n+ " } else { " " });
            }
            let _ = writeln!(out, ")");
        }
        let _ = writeln!(out, "C{name} {node} {ground} {:.6e}", self.farads.max(1e-18));
        out
    }
}
