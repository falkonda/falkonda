//! Lines that lie on each other are drawn once: visible before hidden before thin. Pieces in one line become one piece.

use crate::cells::Cells;
use crate::tools::{Map, wrap};
use crate::trace::{Rect, Trace};
use kern_math::Vec2;
use std::f64::consts::TAU;

/// How a line of a view is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind { Visible, Hidden, /** Where one face runs smoothly into another. */ Thin }

/// What of a body a line shows. The numbers are places in the lists of bodies, edges and faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Of {
    Edge { body: u32, edge: u32 },
    /// Where a round face turns away from the eye.
    Outline { body: u32, face: u32 },
    /// Where a section cuts a face.
    Cut { body: u32, face: u32 },
}

/// A line of a view, in the millimetres of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink { pub kind: Kind, pub trace: Trace, pub of: Vec<Of> }

pub(crate) struct Raw { pub kind: Kind, pub trace: Trace, pub of: Of }

/// Finds what is nearly the same as something before.
struct Near<const D: usize> { tol: [f64; D], by: Map<[i64; D], Vec<u32>>, all: Vec<[f64; D]> }

impl<const D: usize> Near<D> {
    fn new(tol: [f64; D]) -> Self { Self { tol, by: Map::default(), all: vec![] } }
    /// Its number, a new one if there is nothing like it.
    fn find(&mut self, k: [f64; D]) -> usize {
        let cell: [f64; D] = std::array::from_fn(|i| k[i] / (4.0 * self.tol[i]) + 0.137);
        for m in 0..1 << D {
            let key: [i64; D] = std::array::from_fn(|i| (cell[i] - 0.5).floor() as i64 + (m >> i & 1));
            for j in self.by.get(&key).into_iter().flatten() { if (0..D).all(|i| (self.all[*j as usize][i] - k[i]).abs() <= self.tol[i]) { return *j as usize; } }
        }
        let n = self.all.len();
        self.all.push(k);
        self.by.entry(std::array::from_fn(|i| cell[i].floor() as i64)).or_default().push(n as u32);
        n
    }
}

/// All pieces in one straight line: its direction, how far it passes the middle, and how long the piece is that told both.
struct Straight { d: Vec2, off: f64, len: f64, bits: Vec<Bit> }

/// A piece of a line that several may share, from one number along it to another.
struct Bit { a: f64, b: f64, kind: Kind, of: Of }

/// The best of all pieces everywhere, neighbours of one kind joined. Numbers closer than `snap` are the same.
fn best(bits: &[Bit], snap: f64) -> Vec<(f64, f64, Kind, Vec<Of>)> {
    let mut x: Vec<f64> = bits.iter().flat_map(|b| [b.a, b.b]).collect();
    x.sort_unstable_by(f64::total_cmp);
    x.dedup_by(|b, a| *b - *a <= snap);
    let place = |v: f64| x.partition_point(|x| *x < v - snap);
    let mut count = vec![[0i32; 3]; x.len() + 1];
    let spans: Vec<(usize, usize)> = bits.iter().map(|b| (place(b.a), place(b.b))).collect();
    for (b, (i, j)) in bits.iter().zip(&spans) { count[*i][b.kind as usize] += 1; count[*j][b.kind as usize] -= 1; }
    let mut out: Vec<(usize, usize, Kind, Vec<Of>)> = vec![];
    let mut now = [0; 3];
    for i in 0..x.len().saturating_sub(1) {
        for k in 0..3 { now[k] += count[i][k]; }
        let Some(k) = [Kind::Visible, Kind::Hidden, Kind::Thin].into_iter().find(|k| now[*k as usize] > 0) else { continue };
        match out.last_mut() { Some(l) if l.1 == i && l.2 == k => l.1 = i + 1, _ => out.push((i, i + 1, k, vec![])) }
    }
    for (b, (i, j)) in bits.iter().zip(&spans) {
        if i == j { continue; }
        for o in &mut out[..] { if o.0 < *j && *i < o.1 && o.2 == b.kind && !o.3.contains(&b.of) && o.3.len() < 64 { o.3.push(b.of); } }
    }
    out.into_iter().map(|(i, j, k, of)| (x[i], x[j], k, of)).collect()
}

/// `tol` is how far off lines may be and still count as one; `rough` is the same for lines that are only known as points. Shorter
/// than `crumb` is not worth drawing, unless it is visible.
pub(crate) fn once(raw: Vec<Raw>, mid: Vec2, tol: f64, rough: f64, crumb: f64) -> Vec<Ink> {
    let mut out: Vec<Ink> = vec![];
    let keep = |t: &Trace, k: Kind| { let n = t.len(); n > 2.0 * tol && (k == Kind::Visible || n >= crumb) };
    let (mut lines, mut rounds, mut ovals) = (Near::new([2e-6, 2.0 * tol]), Near::new([2.0 * tol; 3]), Near::new([2.0 * tol; 5]));
    let (mut line, mut round, mut oval): (Vec<Straight>, Vec<(Vec2, f64, Vec<Bit>)>, Vec<(Vec2, Vec2, Vec2, Vec<Bit>)>) = (vec![], vec![], vec![]);
    let mut runs: Vec<Raw> = vec![];
    // a line that goes around: from one angle to a larger one, in two pieces when it passes the start
    let about = |a: f64, sweep: f64, kind: Kind, of: Of, to: &mut Vec<Bit>| {
        let (a, w) = if sweep >= 0.0 { (wrap(a), sweep) } else { (wrap(a + sweep), -sweep) };
        if w >= TAU - 1e-9 { to.push(Bit { a: 0.0, b: TAU, kind, of }); } else if a + w <= TAU { to.push(Bit { a, b: a + w, kind, of }); } else { to.push(Bit { a, b: TAU, kind, of }); to.push(Bit { a: 0.0, b: a + w - TAU, kind, of }); }
    };
    for r in raw {
        match r.trace {
            Trace::Line { a, b } => {
                let Some(mut d) = (b - a).normalized() else { continue };
                if d.x < -1e-6 || (d.x.abs() <= 1e-6 && d.y < 0.0) { d = -d; }
                let i = lines.find([d.y.atan2(d.x), d.cross(a - mid)]);
                if i == line.len() { line.push(Straight { d, off: 0.0, len: 0.0, bits: vec![] }); }
                let l = &mut line[i];
                // the longest piece knows the direction best
                if a.dist(b) > l.len { (l.len, l.d, l.off) = (a.dist(b), d, d.cross(a - mid)); }
                let (x, y) = (l.d.dot(a - mid), l.d.dot(b - mid));
                l.bits.push(Bit { a: x.min(y), b: x.max(y), kind: r.kind, of: r.of });
            }
            Trace::Arc { c, r: size, from, sweep } => {
                let i = rounds.find([c.x - mid.x, c.y - mid.y, size]);
                if i == round.len() { round.push((c, size, vec![])); }
                about(from, sweep, r.kind, r.of, &mut round[i].2);
            }
            Trace::Ellipse { c, p, q, from, sweep } => {
                let (mut from, mut sweep) = (from, sweep);
                let (mut m, mut n) = (p, q);
                if m.x < -1e-6 || (m.x.abs() <= 1e-6 && m.y < 0.0) { m = -m; n = -n; from += std::f64::consts::PI; }
                if m.cross(n) < 0.0 { n = -n; from = -from; sweep = -sweep; }
                let i = ovals.find([c.x - mid.x, c.y - mid.y, m.x, m.y, n.norm()]);
                if i == oval.len() { oval.push((c, m, n, vec![])); }
                about(from, sweep, r.kind, r.of, &mut oval[i].3);
            }
            Trace::Run(_) => runs.push(r),
        }
    }
    let mut put = |trace: Trace, kind: Kind, of: Vec<Of>| if keep(&trace, kind) { out.push(Ink { kind, trace, of }); };
    for l in &line {
        let o = mid + l.d.perp() * l.off;
        for (a, b, k, of) in best(&l.bits, 2.0 * tol) { put(Trace::Line { a: o + l.d * a, b: o + l.d * b }, k, of); }
    }
    let mut turn = |bits: &[Bit], snap: f64, make: &dyn Fn(f64, f64) -> Trace| {
        let mut l = best(bits, snap);
        // what ends at a full turn goes on at its start
        if l.len() > 1 && l[0].0 <= snap && l[l.len() - 1].1 >= TAU - snap && l[0].2 == l[l.len() - 1].2 && let Some(e) = l.pop() { l[0].0 = e.0 - TAU; for o in e.3 { if !l[0].3.contains(&o) { l[0].3.push(o); } } }
        for (a, b, k, of) in l { put(make(a, if b - a >= TAU - 2.0 * snap { TAU } else { b - a }), k, of); }
    };
    for (c, r, bits) in &round { turn(bits, (2.0 * tol / r).clamp(1e-9, 0.1), &|from, sweep| Trace::Arc { c: *c, r: *r, from, sweep }); }
    for (c, p, q, bits) in &oval { turn(bits, (2.0 * tol / p.norm()).clamp(1e-9, 0.1), &|from, sweep| Trace::Ellipse { c: *c, p: *p, q: *q, from, sweep }); }
    if !runs.is_empty() { by_points(&mut out, runs, rough, &keep); }
    out.sort_by(|a, b| (a.kind, a.of.first()).cmp(&(b.kind, b.of.first())));
    out
}

/// The same for lines that are only known as points: a piece is left out where a better one is close by and runs the same way.
fn by_points(out: &mut Vec<Ink>, mut runs: Vec<Raw>, rough: f64, keep: &dyn Fn(&Trace, Kind) -> bool) {
    runs.sort_by_key(|r| r.kind);
    let exact = std::mem::take(out);
    let area = exact.iter().map(|i| i.trace.bounds()).chain(runs.iter().map(|r| r.trace.bounds())).fold(Rect::EMPTY, |a, b| a.with(&b));
    // pieces of everything, with the kind and whether it is a run of points
    let mut segs: Vec<(Vec2, Vec2, Kind, u32)> = vec![];
    for (i, k) in exact.iter().enumerate() { let p = k.trace.points(rough * 0.3); segs.extend(p.windows(2).map(|w| (w[0], w[1], k.kind, i as u32))); }
    let first = segs.len();
    for (i, r) in runs.iter().enumerate() { let Trace::Run(p) = &r.trace else { continue }; segs.extend(p.windows(2).map(|w| (w[0], w[1], r.kind, (exact.len() + i) as u32))); }
    let mut cells = Cells::new(&area.grown(rough), segs.len());
    cells.put(segs.len(), |c, i, f| c.walk(segs[i].0, segs[i].1, rough, f));
    let covered = |p: Vec2, d: Vec2, kind: Kind, no: u32, points: bool| cells.at(p).iter().any(|i| {
        let (a, b, k, n) = segs[*i as usize];
        // of two that are as good as each other the first one stays
        if n == no || (k, n) >= (kind, no) || (!points && (*i as usize) < first) { return false; }
        let e = b - a;
        let t = ((p - a).dot(e) / e.norm2().max(1e-300)).clamp(0.0, 1.0);
        (a + e * t).dist(p) <= rough && e.cross(d).abs() <= 0.25 * e.norm() * d.norm()
    });
    let mut left = |trace: Trace, kind: Kind, of: Vec<Of>, no: u32, points: bool| {
        let len = trace.len();
        let ks: Vec<f64> = match &trace {
            Trace::Run(l) => { let n = (l.len() - 1) as f64; (0..l.len() - 1).flat_map(|i| [i as f64 / n, (i as f64 + 0.5) / n]).chain([1.0]).collect() }
            t => { let n = (len / (rough * 20.0)).ceil().clamp(4.0, 400.0) as usize; let mut k = t.steps(rough); k.extend((0..=n).map(|i| i as f64 / n as f64)); crate::tools::tidy(&mut k, 1e-9); k }
        };
        let hid: Vec<bool> = ks.iter().map(|k| covered(trace.at(*k), trace.speed(*k), kind, no, points)).collect();
        // two in a row, or it is only a crossing
        let hid: Vec<bool> = (0..hid.len()).map(|i| hid[i] && ((i > 0 && hid[i - 1]) || (i + 1 < hid.len() && hid[i + 1]))).collect();
        if !hid.contains(&true) { if keep(&trace, kind) { out.push(Ink { kind, trace, of }); } return; }
        let mut i = 0;
        while i < hid.len() {
            if hid[i] { i += 1; continue; }
            let from = i.saturating_sub(1);
            while i < hid.len() && !hid[i] { i += 1; }
            let piece = trace.part(ks[from], ks[i.min(ks.len() - 1)]);
            // what sticks out by less than the lines are known to is nothing
            if piece.len() > 6.0 * rough && keep(&piece, kind) { out.push(Ink { kind, trace: piece, of: of.clone() }); }
        }
    };
    let many = exact.len();
    for (i, k) in exact.into_iter().enumerate() { left(k.trace, k.kind, k.of, i as u32, false); }
    for (i, r) in runs.into_iter().enumerate() { left(r.trace, r.kind, vec![r.of], (many + i) as u32, true); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(kind: Kind, trace: Trace, edge: u32) -> Raw { Raw { kind, trace, of: Of::Edge { body: 0, edge } } }

    #[test]
    fn the_better_line_wins_and_neighbours_join() {
        let v = Vec2::new;
        let l = |a: f64, b: f64| Trace::line(v(a, 3.0), v(b, 3.0));
        let out = once(vec![raw(Kind::Hidden, l(0.0, 10.0), 0), raw(Kind::Visible, l(6.0, 2.0), 1), raw(Kind::Visible, l(6.0, 7.0), 2), raw(Kind::Thin, l(-1.0, 7.5), 3), raw(Kind::Visible, Trace::line(v(0.0, 3.1), v(9.0, 3.1)), 4)], Vec2::ZERO, 1e-6, 1e-3, 0.0);
        let has = |k: Kind, a: f64, b: f64| out.iter().any(|i| i.kind == k && matches!(i.trace, Trace::Line { a: p, b: q } if p.dist(v(a, 3.0)) < 1e-9 && q.dist(v(b, 3.0)) < 1e-9));
        assert!(has(Kind::Visible, 2.0, 7.0) && has(Kind::Hidden, 0.0, 2.0) && has(Kind::Hidden, 7.0, 10.0) && has(Kind::Thin, -1.0, 0.0), "{out:?}");
        assert_eq!(out.len(), 5);
        assert_eq!(out[0].of.len(), 2);
    }

    #[test]
    fn arcs_join_across_the_start() {
        let a = |from: f64, sweep: f64| Trace::Arc { c: Vec2::new(4.0, 4.0), r: 2.0, from, sweep };
        let out = once(vec![raw(Kind::Visible, a(-1.0, 2.0), 0), raw(Kind::Visible, a(1.0, 1.0), 1), raw(Kind::Hidden, a(0.0, TAU), 2)], Vec2::ZERO, 1e-6, 1e-3, 0.0);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!((out[0].trace.len() - 6.0).abs() < 1e-9 && (out[1].trace.len() - 2.0 * (TAU - 3.0)).abs() < 1e-9);
        let full = once(vec![raw(Kind::Visible, a(3.0, 4.0), 0), raw(Kind::Visible, a(0.5, 3.0), 1)], Vec2::ZERO, 1e-6, 1e-3, 0.0);
        assert!(full.len() == 1 && full[0].trace.is_closed());
    }

    #[test]
    fn points_are_compared_by_distance() {
        let w = |n: usize, y: f64| Trace::Run((0..=n).map(|i| { let x = 10.0 * i as f64 / n as f64; Vec2::new(x, y + x.sin()) }).collect());
        let out = once(vec![raw(Kind::Visible, w(100, 0.0), 0), raw(Kind::Hidden, w(173, 0.0), 1), raw(Kind::Hidden, w(100, 0.5), 2), raw(Kind::Visible, w(100, 0.0), 3)], Vec2::ZERO, 1e-6, 2e-3, 0.0);
        assert_eq!(out.len(), 2, "{:?}", out.iter().map(|i| (i.kind, &i.of)).collect::<Vec<_>>());
    }
}
