//! The tower beside the parts on which the nozzle is cleaned after a change of colour. It has a strip for each change of a layer.
use crate::area::U;
use crate::below::Under;
use crate::settings::{Kind, Settings, bead, pitch};
use crate::walls::{Bench, Run, Start};

/// How long a strip is, mm.
const LONG: f64 = 32.0;
pub struct Tower { /** Left, front, right, back. */ pub at: [f64; 4], pub strips: usize, deep: f64, /** The last layer that changes. */ pub last: usize }
impl Tower {
    /// Beside everything else on the plate. None where there is no room, or nothing to clean.
    pub fn new(swaps: &[usize], thick: &[f64], parts: [f64; 4], under: &[Under], o: &Settings) -> Option<Self> {
        let (strips, last) = (swaps.iter().copied().max().filter(|m| *m > 0)?, swaps.iter().rposition(|s| *s > 0)?);
        // the thinnest layer that changes needs the most room
        let h = swaps.iter().zip(thick).filter(|s| *s.0 > 0).map(|s| *s.1).fold(f64::INFINITY, f64::min);
        let sp = pitch(o.width, h);
        let deep = ((o.purge / bead(o.width, h) / LONG).ceil().max(3.0) * sp * 10.0).ceil() / 10.0;
        let (w, d) = (LONG + 1.0, strips as f64 * deep + 1.0);
        let mut b = parts;
        for r in under.iter().flatten().flat_map(|u| u.1.iter()).flatten() { let p = r.map(|v| v as f64 / U); b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]; }
        let far = 4.0 + o.brim;
        let (mx, my) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let clamp = |v: f64, s: f64, k: usize| v.clamp(8.0, (o.plate[k] - s - 3.0).max(8.0));
        let ways = [[clamp(mx - w / 2.0, w, 0), b[3] + far], [b[2] + far, clamp(my - d / 2.0, d, 1)], [b[0] - far - w, clamp(my - d / 2.0, d, 1)], [clamp(mx - w / 2.0, w, 0), b[1] - far - d]];
        let p = ways.into_iter().find(|p| p[0] >= 3.0 && p[1] >= 3.0 && p[0] + w <= o.plate[0] - 3.0 && p[1] + d <= o.plate[1] - 3.0 && (p[0] >= o.keep[0] || p[1] >= o.keep[1]))?;
        Some(Self { at: [p[0], p[1], p[0] + w, p[1] + d], strips, deep, last })
    }
    fn rows(&self, s: usize, h: f64, first: bool, o: &Settings, full: bool) -> Vec<Run> {
        let b = Bench { o, first, h, seam: Start::Hidden };
        let (x, y) = ((self.at[0] + 0.5) * U, (self.at[1] + 0.5 + s as f64 * self.deep) * U);
        let (w, d) = (LONG * U, self.deep * U - b.gap());
        // full rows lie along the strip, the others across it, so that each holds the other
        let n = if full { (d / b.gap()).floor() as usize + 1 } else { (w / (2.5 * U)) as usize + 1 };
        let step = if full { d / (n - 1).max(1) as f64 } else { w / (n - 1).max(1) as f64 };
        let p = (0..n).flat_map(|k| { let (q, turn) = (k as f64 * step, k % 2 == 1); let e = if full { [[x, y + q], [x + w, y + q]] } else { [[x + q, y], [x + q, y + d]] }; if turn { [e[1], e[0]] } else { e } }).collect::<Vec<_>>();
        vec![b.run(Kind::Tower, &p, false)]
    }
    /// The strip for a change of this layer.
    pub fn strip(&self, i: usize, s: usize, h: f64, o: &Settings) -> Vec<Run> { self.rows(s, h, i == 0, o, true) }
    /// A strip that only has to carry those above it.
    pub fn rest(&self, s: usize, h: f64, first: bool, o: &Settings) -> Vec<Run> { self.rows(s, h, first, o, first) }
}
