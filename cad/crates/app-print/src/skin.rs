//! The skin of a part: corners joined, every triangle knowing its neighbours, so that a cut can walk along it.
use crate::area::{Pt, Ring, U};

/// Triangles as they come.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> { pub points: &'a [[f32; 3]], pub tri: &'a [[u32; 3]] }

/// Turns and moves: three rows of turn and shift.
pub type Place = [f64; 12];
pub const AS_DRAWN: Place = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
pub fn placed(m: &Place, p: [f64; 3]) -> [f64; 3] { [0, 4, 8].map(|k| m[k] * p[0] + m[k + 1] * p[1] + m[k + 2] * p[2] + m[k + 3]) }

pub struct Skin {
    pub x: Vec<[f64; 3]>, pub tri: Vec<[u32; 3]>,
    /// The same edge in the neighbour (three to a triangle), or -1 where there is none.
    pub beside: Vec<i32>,
    /// How far each looks up: 1 = up, -1 = down.
    pub up: Vec<f64>,
    pub place: Place, pub lo: [f64; 3], pub hi: [f64; 3], pub vol: f64,
    /// Edges without a neighbour.
    pub open: usize,
}
fn minus(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn length(a: [f64; 3]) -> f64 { dot(a, a).sqrt() }

impl Skin {
    /// Several parts as one, each where its place puts it.
    pub fn of(l: &[(Shape, Place)]) -> Self {
        let (mut p, mut t) = (vec![], vec![]);
        for (s, m) in l { let n = p.len() as u32; p.extend(s.points.iter().map(|q| placed(m, q.map(f64::from)))); t.extend(s.tri.iter().map(|q| q.map(|i| i + n))); }
        Self::made(p, &t, l.first().map_or(AS_DRAWN, |l| l.1))
    }
    /// It always ends up standing on the plate. Without a place it goes to the middle of it as it is drawn.
    pub fn new(s: Shape, place: Option<&Place>, plate: [f64; 3]) -> Self {
        let mut m = place.copied().unwrap_or(AS_DRAWN);
        let used: Vec<[f64; 3]> = s.points.iter().map(|p| placed(&m, p.map(|v| v as f64))).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for t in s.tri { for i in t { for j in 0..3 { let v = used[*i as usize][j]; lo[j] = lo[j].min(v); hi[j] = hi[j].max(v); } } }
        if s.tri.is_empty() { (lo, hi) = ([0.0; 3], [0.0; 3]); }
        let d = if place.is_some() { [0.0, 0.0, -lo[2]] } else { [plate[0] / 2.0 - (lo[0] + hi[0]) / 2.0, plate[1] / 2.0 - (lo[1] + hi[1]) / 2.0, -lo[2]] };
        for j in 0..3 { m[4 * j + 3] += d[j]; }
        Self::made(used.into_iter().map(|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]]).collect(), s.tri, m)
    }
    fn made(used: Vec<[f64; 3]>, tri: &[[u32; 3]], m: Place) -> Self {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in tri.iter().flatten() { for j in 0..3 { let v = used[*i as usize][j]; lo[j] = lo[j].min(v); hi[j] = hi[j].max(v); } }
        if tri.is_empty() { (lo, hi) = ([m[3], m[7], m[11]], [m[3], m[7], m[11]]); }
        let (x, id) = weld(used.into_iter());
        let tri: Vec<[u32; 3]> = tri.iter().map(|t| t.map(|i| id[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
        // edges by the corner they start at
        let mut first = vec![0u32; x.len() + 1];
        for t in &tri { for a in t { first[*a as usize + 1] += 1; } }
        for i in 1..first.len() { first[i] += first[i - 1]; }
        let (mut to, mut list) = (first.clone(), vec![0u32; 3 * tri.len()]);
        for e in 0..3 * tri.len() { let k = &mut to[tri[e / 3][e % 3] as usize]; list[*k as usize] = e as u32; *k += 1; }
        let end = |e: usize| if e % 3 == 2 { tri[e / 3][0] } else { tri[e / 3][e % 3 + 1] };
        let (mut beside, mut open) = (vec![-1i32; 3 * tri.len()], 0);
        for e in 0..beside.len() {
            if beside[e] >= 0 { continue; }
            let (a, b) = (tri[e / 3][e % 3], end(e) as usize);
            match list[first[b] as usize..first[b + 1] as usize].iter().find(|f| beside[**f as usize] < 0 && end(**f as usize) == a) { Some(f) => { beside[e] = *f as i32; beside[*f as usize] = e as i32; } None => open += 1 }
        }
        let (mut up, mut vol) = (Vec::with_capacity(tri.len()), 0.0);
        for t in &tri { let [a, b, c] = t.map(|i| x[i as usize]); let n = cross(minus(b, a), minus(c, a)); up.push(n[2] / length(n).max(1e-30)); vol += dot(n, minus(a, lo)); }
        Self { x, tri, beside, up, place: m, lo, hi, vol: vol / 6.0, open }
    }
    pub fn low(&self, t: usize) -> f64 { let [a, b, c] = self.tri[t].map(|i| self.x[i as usize][2]); a.min(b).min(c) }
    pub fn high(&self, t: usize) -> f64 { let [a, b, c] = self.tri[t].map(|i| self.x[i as usize][2]); a.max(b).max(c) }
    /// How many pieces hang together.
    pub fn pieces(&self) -> usize {
        let (mut seen, mut pile, mut n) = (vec![false; self.tri.len()], vec![], 0);
        for t in 0..self.tri.len() {
            if seen[t] { continue; }
            seen[t] = true;
            n += 1;
            pile.push(t);
            while let Some(q) = pile.pop() { for e in &self.beside[3 * q..3 * q + 3] { let r = *e as usize / 3; if *e >= 0 && !seen[r] { seen[r] = true; pile.push(r); } } }
        }
        n
    }
}

/// Corners closer than 1 µm become one. Gives the corners that are left, and which one each has become.
fn weld(p: impl ExactSizeIterator<Item = [f64; 3]>) -> (Vec<[f64; 3]>, Vec<u32>) {
    const CELL: f64 = 0.004;
    const NEAR: f64 = 0.001;
    const NONE: u32 = u32::MAX;
    let size = (p.len() * 2).max(1024).next_power_of_two();
    let (mut head, mut next, mut out, mut id) = (vec![NONE; size], Vec::with_capacity(p.len()), Vec::<[f64; 3]>::with_capacity(p.len()), Vec::with_capacity(p.len()));
    let slot = |c: [i64; 3]| ((c[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (c[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ (c[2] as u64).wrapping_mul(0x1656_67B1_9E37_79F9)).wrapping_mul(0xFF51_AFD7_ED55_8CCD) as usize >> 20 & (size - 1);
    for q in p {
        let (a, b) = (q.map(|v| ((v - NEAR) / CELL).floor() as i64), q.map(|v| ((v + NEAR) / CELL).floor() as i64));
        let mut hit = NONE;
        'look: for i in a[0]..=b[0] { for j in a[1]..=b[1] { for k in a[2]..=b[2] {
            let mut n = head[slot([i, j, k])];
            while n != NONE { let o = out[n as usize]; if (0..3).all(|c| (o[c] - q[c]).abs() < NEAR) { hit = n; break 'look; } n = next[n as usize]; }
        } } }
        if hit == NONE { hit = out.len() as u32; let s = slot(q.map(|v| (v / CELL).floor() as i64)); next.push(head[s]); head[s] = hit; out.push(q); }
        id.push(hit);
    }
    (out, id)
}

/// Cuts a skin. Keeps what it needs from one cut to the next.
pub struct Knife<'a> { s: &'a Skin, x: &'a [[f64; 3]], stamp: Vec<u32>, no: u32 }
impl<'a> Knife<'a> {
    /// `x` = the corners, turned as they are to be cut.
    pub fn new(s: &'a Skin, x: &'a [[f64; 3]]) -> Self { Self { s, x, stamp: vec![0; s.tri.len()], no: 0 } }
    /// Walks along the skin at height h, from triangle to triangle. `act` = the triangles to look at, at least all that reach that height. Gives the closed outlines, and how many were not closed by themselves.
    pub fn cut(&mut self, h: f64, act: &[u32]) -> (Vec<Ring>, usize) {
        let (mut out, mut bits, mut open) = (vec![], vec![], 0);
        self.no += 1;
        for s in act {
            if self.stamp[*s as usize] == self.no { continue; }
            let mut p: Ring = vec![];
            if self.walk(*s, h, true, &mut p) { if p.len() > 2 { out.push(p); } continue; }
            if p.is_empty() { continue; }
            open += 1;
            let mut q = vec![];
            self.walk(*s, h, false, &mut q);
            q.reverse();
            q.append(&mut p);
            if q.len() > 1 { bits.push(q); }
        }
        if !bits.is_empty() { close(&bits, &mut out); }
        (out, open)
    }
    /// Whether it came round.
    fn walk(&mut self, s: u32, h: f64, on: bool, out: &mut Ring) -> bool {
        let mut t = s as usize;
        loop {
            self.stamp[t] = self.no;
            let c = self.s.tri[t].map(|i| self.x[i as usize]);
            let Some(j) = (0..3).find(|j| { let (a, b) = (c[*j][2] < h, c[(j + 1) % 3][2] < h); if on { a && !b } else { !a && b } }) else { return false };
            let (mut lo, mut hi) = (c[j], c[(j + 1) % 3]);
            if lo[2] >= h { std::mem::swap(&mut lo, &mut hi); }
            let f = (h - lo[2]) / (hi[2] - lo[2]);
            let p: Pt = [((lo[0] + (hi[0] - lo[0]) * f) * U).round() as i64, ((lo[1] + (hi[1] - lo[1]) * f) * U).round() as i64];
            if out.last() != Some(&p) { out.push(p); }
            let w = self.s.beside[3 * t + j];
            if w < 0 { return false; }
            t = w as usize / 3;
            if t == s as usize { return true; }
            if self.stamp[t] == self.no { return false; }
        }
    }
}
/// Where triangles are missing the outline falls into bits: joins the two ends that lie nearest, again and again.
fn close(bits: &[Ring], out: &mut Vec<Ring>) {
    let m = bits.len();
    let (mut to, mut used) = ((0..m).collect::<Vec<_>>(), vec![false; m]);
    if m < 1500 {
        let mut pairs: Vec<(i64, usize, usize)> = (0..m).flat_map(|a| (0..m).map(move |b| (a, b))).map(|(a, b)| { let (p, q) = (bits[a][bits[a].len() - 1], bits[b][0]); ((p[0] - q[0]).pow(2) + (p[1] - q[1]).pow(2), a, b) }).collect();
        pairs.sort_unstable();
        let mut set = vec![false; m];
        for (_, a, b) in pairs { if !set[a] && !used[b] { to[a] = b; set[a] = true; used[b] = true; } }
    }
    let mut done = vec![false; m];
    for a in 0..m { let (mut r, mut b) = (vec![], a); while !done[b] { done[b] = true; r.extend(&bits[b]); b = to[b]; } if r.len() > 2 { out.push(r); } }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::area::{clean, total};
    /// A shape pulled up from an outline, for tests. Any number of them can go into one.
    #[derive(Default, Clone)]
    pub struct Build { pub p: Vec<[f32; 3]>, pub t: Vec<[u32; 3]> }
    impl Build {
        pub fn quad(&mut self, q: [[f64; 3]; 4]) { let n = self.p.len() as u32; self.p.extend(q.map(|p| p.map(|v| v as f32))); self.t.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]); }
        /// A box.
        pub fn block(mut self, a: [f64; 3], b: [f64; 3]) -> Self {
            let c = |i: usize| [if i & 1 > 0 { b[0] } else { a[0] }, if i & 2 > 0 { b[1] } else { a[1] }, if i & 4 > 0 { b[2] } else { a[2] }];
            for f in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [3, 2, 6, 7], [2, 0, 4, 6], [1, 3, 7, 5]] { self.quad(f.map(c)); }
            self
        }
        /// Rings of corners stacked on top of each other, closed at both ends around the middle: a ball, a cone, a post.
        pub fn turned(mut self, at: [f64; 2], line: &[[f64; 2]], n: usize) -> Self {
            let c = |r: f64, z: f64, i: usize| { let a = (i % n) as f64 / n as f64 * std::f64::consts::TAU; [at[0] + r * a.cos(), at[1] + r * a.sin(), z] };
            for w in line.windows(2) { for i in 0..n { self.quad([c(w[0][0], w[0][1], i), c(w[0][0], w[0][1], i + 1), c(w[1][0], w[1][1], i + 1), c(w[1][0], w[1][1], i)]); } }
            let (a, b) = (line[0], line[line.len() - 1]);
            for i in 0..n { let k = self.p.len() as u32; self.p.extend([[at[0], at[1], a[1]], c(a[0], a[1], i + 1), c(a[0], a[1], i), [at[0], at[1], b[1]], c(b[0], b[1], i), c(b[0], b[1], i + 1)].map(|p| p.map(|v| v as f32))); self.t.extend([[k, k + 1, k + 2], [k + 3, k + 4, k + 5]]); }
            self
        }
        /// A plate with a round hole.
        pub fn drilled(mut self, a: [f64; 3], b: [f64; 3], at: [f64; 2], r: f64, n: usize) -> Self {
            // n has to be a multiple of 8: every corner of the hole looks at one place on the rim
            let rim = |i: usize| { let t = (i % n) as f64 / n as f64 * 8.0; let k = t as usize; let f = t - k as f64; let (x, y) = match k { 0 => (1.0, f), 1 => (1.0 - f, 1.0), 2 => (-f, 1.0), 3 => (-1.0, 1.0 - f), 4 => (-1.0, -f), 5 => (f - 1.0, -1.0), 6 => (f, -1.0), _ => (1.0, f - 1.0) }; [if x > 0.0 { at[0] + (b[0] - at[0]) * x } else { at[0] + (at[0] - a[0]) * x }, if y > 0.0 { at[1] + (b[1] - at[1]) * y } else { at[1] + (at[1] - a[1]) * y }] };
            let hole = |i: usize| { let t = (i % n) as f64 / n as f64 * std::f64::consts::TAU; [at[0] + r * t.cos(), at[1] + r * t.sin()] };
            let z = |p: [f64; 2], z: f64| [p[0], p[1], z];
            for i in 0..n { let (o, q, h, k) = (rim(i), rim(i + 1), hole(i), hole(i + 1)); self.quad([z(o, a[2]), z(q, a[2]), z(q, b[2]), z(o, b[2])]); self.quad([z(k, a[2]), z(h, a[2]), z(h, b[2]), z(k, b[2])]); self.quad([z(h, b[2]), z(o, b[2]), z(q, b[2]), z(k, b[2])]); self.quad([z(k, a[2]), z(q, a[2]), z(o, a[2]), z(h, a[2])]); }
            self
        }
        pub fn shape(&self) -> Shape<'_> { Shape { points: &self.p, tri: &self.t } }
    }

    #[test]
    fn a_block_and_a_ball() {
        let b = Build::default().block([-5.0, 0.0, 3.0], [15.0, 10.0, 8.0]);
        let s = Skin::new(b.shape(), None, [100.0, 100.0, 100.0]);
        assert_eq!((s.x.len(), s.tri.len(), s.open, s.pieces()), (8, 12, 0, 1));
        assert!((s.vol - 1000.0).abs() < 1e-3 && s.lo[2] == 0.0 && (s.lo[0] - 40.0).abs() < 1e-6 && (s.hi[1] - 55.0).abs() < 1e-6);
        let all: Vec<u32> = (0..12).collect();
        let (l, open) = Knife::new(&s, &s.x).cut(2.5, &all);
        assert_eq!((l.len(), open), (1, 0));
        assert!((total(&clean(&l)) / U / U - 200.0).abs() < 1e-3);
        assert_eq!(clean(&l)[0].len(), 4);
        let ball: Vec<[f64; 2]> = (0..=60).map(|i| { let a = (i as f64 / 60.0 - 0.5) * std::f64::consts::PI; [(10.0 * a.cos()).max(1e-4), 10.0 * a.sin()] }).collect();
        let b = Build::default().turned([0.0, 0.0], &ball, 90);
        let s = Skin::new(b.shape(), None, [100.0; 3]);
        assert_eq!(s.open, 0);
        let all: Vec<u32> = (0..s.tri.len() as u32).collect();
        for z in [0.7, 5.0, 10.0, 16.3] {
            let l = clean(&Knife::new(&s, &s.x).cut(z, &all).0);
            let want = std::f64::consts::PI * (100.0 - (z - 10.0f64).powi(2));
            assert!((total(&l) / U / U / want - 1.0).abs() < 0.006, "{z}: {} {want}", total(&l) / U / U);
        }
    }
    #[test]
    fn a_skin_with_gaps_is_closed() {
        let mut b = Build::default().block([0.0; 3], [10.0, 10.0, 10.0]);
        b.t.remove(5);
        let s = Skin::new(b.shape(), None, [100.0; 3]);
        assert_eq!(s.open, 3);
        let all: Vec<u32> = (0..s.tri.len() as u32).collect();
        let (l, open) = Knife::new(&s, &s.x).cut(5.0, &all);
        assert!(open > 0 && (total(&clean(&l)) / U / U - 100.0).abs() < 0.01);
        assert_eq!(Skin::new(Shape { points: &[], tri: &[] }, None, [100.0; 3]).hi, [50.0, 50.0, 0.0]);
    }
}
