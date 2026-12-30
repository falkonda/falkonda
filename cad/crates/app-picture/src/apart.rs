//! How a thing of several bodies comes apart: which way, in which order, and how far each body goes, so that none has to pass
//! through another and all of them can be seen.
use kern_math::{Aabb3, Transform, Vec3};

/// The triangles of a body, as far as a film needs them.
#[derive(Default)]
pub struct Rough { pub v: Vec<[f32; 3]>, pub tri: Vec<[u32; 3]> }
impl Rough {
    pub fn of(corners: &[[f32; 7]], triangles: &[[u32; 3]]) -> Self { Self { v: corners.iter().map(|c| [c[0], c[1], c[2]]).collect(), tri: triangles.to_vec() } }
    fn at(&self, i: u32, t: &Transform) -> Vec3 { let c = self.v[i as usize]; t.point(Vec3::new(f64::from(c[0]), f64::from(c[1]), f64::from(c[2]))) }
    /// How far along a line its triangles are, `way` being one long.
    pub fn hits(&self, from: Vec3, way: Vec3) -> Vec<f64> {
        self.tri.iter().filter_map(|t| {
            let [a, b, c] = t.map(|i| self.at(i, &Transform::IDENTITY));
            let (e, f) = (b - a, c - a);
            let p = way.cross(f);
            let det = e.dot(p);
            if det.abs() < 1e-14 { return None; }
            let s = from - a;
            let u = s.dot(p) / det;
            let q = s.cross(e);
            let v = way.dot(q) / det;
            let d = f.dot(q) / det;
            (u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9 && d > 0.0).then_some(d)
        }).collect()
    }
    /// About so many of its corners, evenly taken: where there is much detail there are many. The outermost are always among them.
    pub fn dots(&self, most: usize, t: &Transform) -> Vec<Vec3> {
        let n = self.v.len();
        let mut out: Vec<Vec3> = (0..n).step_by(n / most.max(1) + 1).map(|i| self.at(i as u32, t)).collect();
        if n > most {
            for d in 0..13 {
                let d = [(1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 0), (1, -1, 0), (1, 0, 1), (1, 0, -1), (0, 1, 1), (0, 1, -1), (1, 1, 1), (1, 1, -1), (1, -1, 1), (-1, 1, 1)][d];
                let d = Vec3::new(f64::from(d.0), f64::from(d.1), f64::from(d.2));
                let (mut lo, mut hi) = ((f64::MAX, Vec3::ZERO), (f64::MIN, Vec3::ZERO));
                for i in 0..n { let p = self.at(i as u32, t); let k = p.dot(d); if k < lo.0 { lo = (k, p); } if k > hi.0 { hi = (k, p); } }
                out.extend([lo.1, hi.1]);
            }
        }
        out
    }
}

/// How far a body goes, and when: 0 leaves first, 1 last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way { pub by: Vec3, pub turn: f64 }

const N: usize = 40;
fn part(v: Vec3, k: usize) -> f64 { [v.x, v.y, v.z][k] }
fn axis(k: usize) -> Vec3 { [Vec3::X, Vec3::Y, Vec3::Z][k] }

/// Seen along an axis: from where to where a body reaches in each cell.
struct Shade { cell: Vec<(f32, f32)>, /** The cells it lies in: from and to, across and up. */ of: [usize; 4], n: usize }
fn shade(group: &[(&Rough, Transform)], k: usize, all: Aabb3) -> Shade {
    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
    let (o, s) = ((part(all.min, a), part(all.min, b)), (part(all.size(), a).max(1e-9), part(all.size(), b).max(1e-9)));
    let mut out = Shade { cell: vec![(f32::MAX, f32::MIN); N * N], of: [N, 0, N, 0], n: 0 };
    let to = |p: Vec3| ((part(p, a) - o.0) / s.0 * N as f64, (part(p, b) - o.1) / s.1 * N as f64, part(p, k));
    let mut put = |x: usize, y: usize, z: f64| {
        let (x, y) = (x.min(N - 1), y.min(N - 1));
        let c = &mut out.cell[y * N + x];
        if c.0 > c.1 { out.n += 1; }
        *c = (c.0.min(z as f32), c.1.max(z as f32));
        out.of = [out.of[0].min(x), out.of[1].max(x + 1), out.of[2].min(y), out.of[3].max(y + 1)];
    };
    for (r, t) in group {
        for q in &r.tri {
            let [p, q, w] = q.map(|i| to(r.at(i, t)));
            let (x0, x1) = (p.0.min(q.0).min(w.0), p.0.max(q.0).max(w.0));
            let (y0, y1) = (p.1.min(q.1).min(w.1), p.1.max(q.1).max(w.1));
            put(((x0 + x1) / 2.0) as usize, ((y0 + y1) / 2.0) as usize, (p.2 + q.2 + w.2) / 3.0);
            let area = (q.0 - p.0) * (w.1 - p.1) - (w.0 - p.0) * (q.1 - p.1);
            if area.abs() < 1e-6 { continue; }
            // the middles of the cells that lie in it
            for y in (y0 - 0.5).ceil().max(0.0) as usize..((y1 + 0.5).floor().max(0.0) as usize).min(N) {
                for x in (x0 - 0.5).ceil().max(0.0) as usize..((x1 + 0.5).floor().max(0.0) as usize).min(N) {
                    let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                    let u = ((cx - p.0) * (w.1 - p.1) - (w.0 - p.0) * (cy - p.1)) / area;
                    let v = ((q.0 - p.0) * (cy - p.1) - (cx - p.0) * (q.1 - p.1)) / area;
                    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 { put(x, y, p.2 + (q.2 - p.2) * u + (w.2 - p.2) * v); }
                }
            }
        }
    }
    out
}
/// Whether the first lies above the second: how many cells speak for it, less those against it, and how many they share.
fn above(a: &Shade, b: &Shade) -> (f64, usize) {
    let (mut vote, mut both) = (0.0, 0);
    for y in a.of[2].max(b.of[2])..a.of[3].min(b.of[3]) {
        for x in a.of[0].max(b.of[0])..a.of[1].min(b.of[1]) {
            let (p, q) = (a.cell[y * N + x], b.cell[y * N + x]);
            if p.0 > p.1 || q.0 > q.1 { continue; }
            both += 1;
            // one goes right through the other here: that says nothing about which is above
            if p.0 < q.0 && p.1 > q.1 || q.0 < p.0 && q.1 > p.1 { continue; }
            let (d, h) = ((p.0 + p.1) - (q.0 + q.1), (p.1 - p.0) + (q.1 - q.0) + 1e-6);
            vote += f64::from((d / h).clamp(-1.0, 1.0));
        }
    }
    (vote, both)
}

/// `groups` are the bodies where they stand. What stays is the lowest one, so nothing goes through the ground.
pub fn ways(groups: &[Vec<(&Rough, Transform)>]) -> Vec<Way> {
    let still = Way { by: Vec3::ZERO, turn: 0.0 };
    let n = groups.len();
    if !(2..=2000).contains(&n) { return vec![still; n]; }
    let boxes: Vec<Aabb3> = groups.iter().map(|g| Aabb3::from_points(g.iter().flat_map(|(r, t)| (0..r.v.len()).map(|i| r.at(i as u32, t))))).collect();
    let all = boxes.iter().fold(Aabb3::EMPTY, |a, b| a.union(*b));
    if all.is_empty() { return vec![still; n]; }
    // along which axis do most lie over each other, and tell clearly which one is above?
    let mut best: Option<(f64, usize, Vec<(usize, usize)>, Vec<bool>)> = None;
    for k in [2, 0, 1] {
        let s: Vec<Shade> = groups.iter().map(|g| shade(g, k, all)).collect();
        let (mut score, mut on, mut meets) = (0.0, vec![], vec![false; n * n]);
        for i in 0..n {
            for j in 0..i {
                let (vote, both) = above(&s[i], &s[j]);
                if both == 0 { continue; }
                meets[i * n + j] = true; meets[j * n + i] = true;
                // one inside of the other, evenly: the smaller one leaves
                let vote = if vote.abs() < 0.04 * both as f64 { let v = |i: usize| { let s = boxes[i].size(); s.x * s.y * s.z }; if v(i) < v(j) { 0.05 } else { -0.05 } } else { vote };
                on.push(if vote > 0.0 { (i, j) } else { (j, i) });
                score += (vote.abs() / s[i].n.min(s[j].n).max(1) as f64).min(1.0);
            }
        }
        if k == 2 { score *= 1.25; }
        if best.as_ref().is_none_or(|b| score > b.0 + 1e-9) { best = Some((score, k, on, meets)); }
    }
    let Some((_, k, on, meets)) = best else { return vec![still; n] };
    // from the lowest up; in a ring of bodies the lowest middle goes first
    let mut below = vec![0usize; n];
    for (i, _) in &on { below[*i] += 1; }
    let (mut left, mut order): (Vec<usize>, Vec<usize>) = ((0..n).collect(), vec![]);
    let mid = |i: usize| part(boxes[i].center(), k);
    while !left.is_empty() {
        let free = left.iter().copied().filter(|i| below[*i] == 0).min_by(|a, b| mid(*a).total_cmp(&mid(*b))).or_else(|| left.iter().copied().min_by(|a, b| mid(*a).total_cmp(&mid(*b))));
        let Some(i) = free else { break };
        left.retain(|q| *q != i);
        for (a, b) in &on { if *b == i { below[*a] = below[*a].saturating_sub(1); } }
        order.push(i);
    }
    let go = |gap: f64| {
        let (mut by, mut deep) = (vec![0.0f64; n], vec![0usize; n]);
        for (q, i) in order.iter().enumerate() {
            for j in &order[..q] {
                if !meets[i * n + j] { continue; }
                by[*i] = by[*i].max(part(boxes[*j].max, k) + by[*j] + gap - part(boxes[*i].min, k));
                deep[*i] = deep[*i].max(deep[*j] + 1);
            }
        }
        (by, deep)
    };
    let r = all.size().norm() / 2.0;
    let (tight, deep) = go(0.0);
    let floors = deep.iter().copied().max().unwrap_or(0).max(1) as f64;
    // as much air as looks good, but not so much that everything gets tiny
    let high = |by: &[f64]| (0..n).map(|i| part(boxes[i].max, k) + by[i]).fold(f64::MIN, f64::max) - part(all.min, k);
    let gap = (r * 0.22).min(((r * 5.0 - high(&tight)) / floors).max(r * 0.05));
    let (by, _) = go(gap);
    // sideways it opens to both sides
    let middle = if k == 2 { 0.0 } else { let l = by.iter().copied().fold(0.0, f64::max); l / 2.0 };
    let last = by.iter().copied().fold(0.0, f64::max).max(1e-9);
    by.iter().map(|b| Way { by: axis(k) * (b - middle), turn: 1.0 - b / last }).collect()
}
/// How far along its way a body is when everything together is `x` along, 0 to 1. The outermost leaves first and comes back last.
pub fn along(w: &Way, x: f64) -> f64 { const LATE: f64 = 0.45; let v = ((x * (1.0 + LATE)) - LATE * w.turn).clamp(0.0, 1.0); v * v * (3.0 - 2.0 * v) }

#[cfg(test)]
mod tests {
    use super::*;
    fn block(a: [f32; 3], b: [f32; 3]) -> Rough {
        let v = (0..8).map(|i| std::array::from_fn(|k| if i >> k & 1 == 0 { a[k] } else { b[k] })).collect();
        Rough { v, tri: vec![[0, 1, 3], [0, 3, 2], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6], [0, 2, 6], [0, 6, 4], [1, 3, 7], [1, 7, 5]] }
    }
    fn join(l: &[Rough]) -> Rough { let mut o = Rough::default(); for r in l { let n = o.v.len() as u32; o.v.extend(&r.v); o.tri.extend(r.tri.iter().map(|t| t.map(|i| i + n))); } o }

    #[test]
    fn a_box_opens_at_its_lid() {
        // high walls: the middle of the case lies above the board on its floor
        let case = join(&[block([0., 0., 0.], [100., 60., 2.]), block([0., 0., 0.], [2., 60., 40.]), block([98., 0., 0.], [100., 60., 40.]), block([0., 0., 0.], [100., 2., 40.]), block([0., 58., 0.], [100., 60., 40.])]);
        let (board, lid) = (block([5., 5., 4.], [95., 55., 6.]), block([0., 0., 40.], [100., 60., 42.]));
        let screws = [(6., 6.), (90., 50.)].map(|(x, y)| join(&[block([x, y, 30.], [x + 3., y + 3., 42.]), block([x - 2., y - 2., 42.], [x + 5., y + 5., 44.])]));
        let all: Vec<_> = [&lid, &board, &case, &screws[0], &screws[1]].map(|r| vec![(r, Transform::IDENTITY)]).into();
        let w = ways(&all);
        let z = |i: usize| w[i].by.z;
        assert!(z(2) == 0.0 && z(1) > 36.0, "{w:?}");
        assert!(40.0 + z(0) > 6.0 + z(1) && 30.0 + z(3) > 42.0 + z(0) && (z(3) - z(4)).abs() < 1e-9, "{w:?}");
        assert!(w.iter().all(|w| w.by.x == 0.0 && w.by.y == 0.0));
        // what is outside goes first, and at the end all are where they belong
        assert!(along(&w[3], 0.3) > along(&w[1], 0.3) && along(&w[1], 1.0) == 1.0 && along(&w[3], 0.0) == 0.0);
    }
    #[test]
    fn what_lies_side_by_side_opens_sideways() {
        let l = [block([0., 0., 0.], [10., 40., 40.]), block([10., 0., 0.], [20., 40., 40.]), block([20., 0., 0.], [30., 40., 40.])];
        let w = ways(&l.iter().map(|r| vec![(r, Transform::IDENTITY)]).collect::<Vec<_>>());
        assert!(w[0].by.x < 0.0 && w[2].by.x > 0.0 && w[1].by.x.abs() < 1e-6 && w[2].by.z == 0.0, "{w:?}");
    }
}
