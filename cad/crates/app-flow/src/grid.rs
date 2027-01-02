//! A grid of boxes: three rows of planes. They are close together where it matters and lie on the flat faces of the bodies.

/// Cells outside of the grid at each end of a row, so that every cell has neighbours.
pub const EDGE: usize = 3;

/// The planes of one direction, with the cells outside.
#[derive(Clone, Debug)]
pub struct Row { /** Where cell `i` begins; one more than there are cells. */ pub f: Vec<f64>, /** The middle of cell `i`. */ pub c: Vec<f64> }
impl Row {
    pub fn new(planes: &[f64]) -> Self {
        let n = planes.len() - 1;
        let mut f = vec![0.0; n + 1 + 2 * EDGE];
        f[EDGE..=n + EDGE].copy_from_slice(planes);
        // outside it goes on like a mirror
        for e in 1..=EDGE { let k = e.min(n); f[EDGE - e] = 2.0 * planes[0] - planes[k] - (e - k) as f64 * (planes[1] - planes[0]); f[n + EDGE + e] = 2.0 * planes[n] - planes[n - k] + (e - k) as f64 * (planes[n] - planes[n - 1]); }
        let c = f.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect();
        Self { f, c }
    }
    pub fn even(from: f64, to: f64, n: usize) -> Self { Self::new(&(0..=n).map(|i| from + (to - from) * i as f64 / n as f64).collect::<Vec<_>>()) }
    /// Cells, without those outside.
    pub fn n(&self) -> usize { self.c.len() - 2 * EDGE }
    pub fn wide(&self, i: usize) -> f64 { self.f[i + 1] - self.f[i] }
    pub fn from(&self) -> f64 { self.f[EDGE] }
    pub fn to(&self) -> f64 { self.f[EDGE + self.n()] }
    /// The cell a place is in, the nearest one if it is outside.
    pub fn find(&self, x: f64) -> usize { (self.f.partition_point(|f| *f <= x)).saturating_sub(1).clamp(EDGE, EDGE + self.n() - 1) }
}

#[derive(Clone, Debug)]
pub struct Grid { pub row: [Row; 3], /** How far apart neighbours lie in a list of all cells. */ pub step: [usize; 3], pub all: usize }
impl Grid {
    pub fn new(row: [Row; 3]) -> Self { let l = [0, 1, 2].map(|a: usize| row[a].c.len()); Self { row, step: [1, l[0], l[0] * l[1]], all: l[0] * l[1] * l[2] } }
    pub fn n(&self) -> [usize; 3] { [0, 1, 2].map(|a| self.row[a].n()) }
    pub fn cells(&self) -> usize { self.n().iter().product() }
    pub fn at(&self, i: [usize; 3]) -> usize { i[0] + i[1] * self.step[1] + i[2] * self.step[2] }
    pub fn find(&self, p: [f64; 3]) -> [usize; 3] { [0, 1, 2].map(|a| self.row[a].find(p[a])) }
    pub fn volume(&self, i: [usize; 3]) -> f64 { (0..3).map(|a| self.row[a].wide(i[a])).product() }
    /// Every cell that is not outside.
    pub fn inside(&self) -> impl Iterator<Item = [usize; 3]> + '_ {
        let n = self.n();
        (EDGE..EDGE + n[2]).flat_map(move |k| (EDGE..EDGE + n[1]).flat_map(move |j| (EDGE..EDGE + n[0]).map(move |i| [i, j, k])))
    }
}

/// What one row of planes has to respect.
#[derive(Clone, Debug, Default)]
pub struct Want {
    pub from: f64, pub to: f64,
    /// Where a plane should lie, and how much it matters. One that matters without end is only left out right beside another.
    pub planes: Vec<(f64, f64)>,
    /// Here the cells are at most as large as `size`; away from it they grow.
    pub near: Vec<(f64, f64)>,
    /// From where to where the bodies are: in there cells are never longer than `size` this many times.
    pub body: (f64, f64), pub longest: f64,
    /// The row ends one cell beyond the bodies, not at `from` and `to`.
    pub tight: bool,
    /// How much larger a cell may be than what is near it, for each unit away from it.
    pub grow: f64,
    /// At least so many cells between two planes.
    pub least: usize,
}
impl Want {
    /// The planes for cells of this size.
    pub fn row(&self, size: f64) -> Vec<f64> {
        // the most important ones first; what is too close to one of them is left out
        let (from, to) = if self.tight { (self.body.0 - size, self.body.1 + size) } else { (self.from, self.to) };
        let mut l = self.planes.clone();
        l.retain(|p| p.0 > from && p.0 < to && p.1 > 0.0);
        l.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
        let mut at = vec![from, to];
        for (p, w) in l { if at.iter().all(|q| (q - p).abs() > if w.is_infinite() { size * 0.02 } else { size * 0.2 }) { at.push(p); } }
        at.sort_by(f64::total_cmp);
        // a wall thinner than the cells beside it gets cells of its own, but does not make those beside it much smaller
        let near = |x: f64| self.near.iter().map(|n| (n.0 - x).max(x - n.1).max(0.0)).fold(f64::MAX, f64::min);
        let pieces: Vec<(f64, f64, f64)> = at.windows(2).filter(|w| w[1] - w[0] < size * self.least.max(1) as f64 && w[0] < self.body.1 && w[1] > self.body.0).map(|w| (w[0], w[1], (w[1] - w[0]) / self.least.max(1) as f64)).collect();
        let large = |x: f64| -> f64 {
            let mut s = size + self.grow * near(x);
            if x > self.body.0 && x < self.body.1 { s = s.min(size * self.longest); }
            for (a, b, w) in &pieces { let d = (a - x).max(x - b); s = s.min(if d <= 0.0 { *w } else { w.max(0.4 * size) + self.grow * d }); }
            s.min((to - from) / 4.0)
        };
        let mut out = vec![at[0]];
        for w in at.windows(2) {
            let (a, b) = (w[0], w[1]);
            // the way counted in cells
            const M: usize = 400;
            let mut sum = vec![0.0];
            for i in 0..M { let x = a + (b - a) * (i as f64 + 0.5) / M as f64; sum.push(sum[i] + (b - a) / M as f64 / large(x)); }
            let all = sum[M];
            let n = (all - 1e-6).ceil().max(1.0) as usize;
            let mut i = 0;
            for k in 1..n { let t = all * k as f64 / n as f64; while sum[i + 1] < t { i += 1; } out.push(a + (b - a) * (i as f64 + (t - sum[i]) / (sum[i + 1] - sum[i])) / M as f64); }
            out.push(b);
        }
        out
    }
}
/// The finest grid with at most so many cells.
pub fn within(want: &[Want; 3], cells: f64, finest: f64) -> (Grid, f64) {
    let count = |s: f64| want.iter().map(|w| w.row(s).len() as f64 - 1.0).product::<f64>();
    let (mut lo, mut hi) = (finest, want.iter().map(|w| w.to - w.from).fold(finest, f64::max));
    if count(lo) <= cells { hi = lo; } else { for _ in 0..40 { let m = f64::sqrt(lo * hi); if count(m) > cells { lo = m; } else { hi = m; } } }
    (Grid::new([0, 1, 2].map(|a: usize| Row::new(&want[a].row(hi)))), hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planes_lie_on_faces_and_grow_away_from_them() {
        let w = Want { from: -1.0, to: 2.0, planes: vec![(0.0, 1.0), (0.02, 1.0), (0.021, 0.1), (0.5, 1.0)], near: vec![(0.0, 0.5)], body: (0.0, 0.5), longest: 1.0, tight: false, grow: 0.2, least: 2 };
        let r = w.row(0.05);
        for p in [-1.0, 0.0, 0.02, 0.5, 2.0] { assert!(r.contains(&p), "{p}"); }
        assert!(!r.contains(&0.021));
        assert!(r.windows(2).all(|w| w[1] > w[0]));
        for w in r.windows(3) { let q = (w[2] - w[1]) / (w[1] - w[0]); assert!((0.4..2.5).contains(&q), "{q} at {}", w[1]); }
        let (g, _) = within(&[w.clone(), w.clone(), w], 50_000.0, 1e-4);
        assert!((25_000..=50_000).contains(&g.cells()), "{}", g.cells());
    }
}
