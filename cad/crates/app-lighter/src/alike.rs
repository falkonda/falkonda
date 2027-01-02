//! What belongs together: pieces that would float are tied to the rest, and what is alike on both sides stays alike.
use crate::grow::{Boxes, Grow, NONE};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// For each field and column the one across a middle plane.
pub(crate) type Mirror = Vec<Vec<(u32, u32)>>;

fn beside(b: &Boxes, e: usize) -> impl Iterator<Item = usize> + use<> { let (c, n) = (b.at(e), b.n); let step = [1, n[0], n[0] * n[1]]; (0..6).filter_map(move |k| { let (a, up) = (k / 2, k % 2 == 1); if up { (c[a] + 1 < n[a]).then(|| e + step[a]) } else { (c[a] > 0).then(|| e - step[a]) } }) }

/// Which piece each box belongs to, and how many boxes each piece has.
fn pieces(b: &Boxes, there: impl Fn(usize) -> bool) -> (Vec<u32>, Vec<usize>) {
    let (mut of, mut many) = (vec![NONE; b.count()], vec![]);
    for s in 0..b.count() {
        if of[s] != NONE || !there(s) { continue; }
        let me = many.len() as u32;
        let (mut l, mut k) = (vec![s], 0);
        of[s] = me;
        while let Some(e) = l.pop() { k += 1; for q in beside(b, e) { if of[q] == NONE && there(q) { of[q] = me; l.push(q); } } }
        many.push(k);
    }
    (of, many)
}
impl Grow {
    /// Finds pieces that have to stay but hang on nothing, and the columns that would tie them to the largest one.
    pub(crate) fn untied(&self, rho: &[f64]) -> Vec<(usize, usize)> {
        let b = &self.set.boxes;
        let there = |e: usize| b.fill[e] > 0.3 && rho[e] > 0.5;
        let (of, many) = pieces(b, there);
        if many.len() < 2 { return vec![]; }
        let stays = |e: usize| self.set.fields.iter().zip(&self.columns).all(|(f, c)| c[e] == NONE || f.stays[c[e] as usize]);
        let mut need = vec![0usize; many.len()];
        for e in 0..b.count() { if of[e] != NONE && stays(e) { need[of[e] as usize] += 1; } }
        let Some(main) = (0..many.len()).max_by_key(|k| many[*k]) else { return vec![] };
        let mut tied = vec![false; many.len()];
        tied[main] = true;
        let mut out = vec![];
        for k in 0..many.len() {
            if tied[k] || need[k] == 0 { continue; }
            // the way with the least new material
            let mut far = vec![f64::MAX; b.count()];
            let mut from = vec![NONE; b.count()];
            let mut heap = BinaryHeap::new();
            for e in 0..b.count() { if of[e] == k as u32 { far[e] = 0.0; heap.push((Reverse(0u64), e)); } }
            let mut end = None;
            while let Some((Reverse(d), e)) = heap.pop() {
                if d as f64 > far[e] * 1e6 + 1.0 { continue; }
                if of[e] != NONE && tied[of[e] as usize] { end = Some(e); break; }
                let c = b.at(e);
                for q in beside(b, e) { if b.fill[q] < 0.5 { continue; } let a = (0..3).find(|a| b.at(q)[*a] != c[*a]).unwrap_or(0); let w = far[e] + b.h[a] * (0.05 + 1.0 - rho[q].min(1.0)); if w < far[q] { far[q] = w; from[q] = e as u32; heap.push((Reverse((w * 1e6) as u64), q)); } }
            }
            let Some(mut e) = end else { continue };
            tied[k] = true;
            while from[e] != NONE {

                for (f, (field, col)) in self.set.fields.iter().zip(&self.columns).enumerate() {
                    if col[e] == NONE { continue; }
                    let [u, v] = Boxes::across(field.axis);
                    let r = self.set.wall * 0.55;
                    let c = b.at(e);
                    let (ru, rv) = ((r / b.h[u]).ceil() as i64, (r / b.h[v]).ceil() as i64);
                    for dv in -rv..=rv { for du in -ru..=ru {
                        let (x, y) = (c[u] as i64 + du, c[v] as i64 + dv);
                        if x < 0 || y < 0 || x >= b.n[u] as i64 || y >= b.n[v] as i64 || (du as f64 * b.h[u]).hypot(dv as f64 * b.h[v]) > r { continue; }
                        out.push((f, x as usize + b.n[u] * y as usize));
                    } }

                }
                e = from[e] as usize;
            }
        }
        // what is alike on both sides gets both
        for m in &self.mirrors { for k in 0..out.len() { let (f, i) = out[k]; let (g, j) = m[f][i]; out.push((g as usize, j as usize)); } }
        out
    }
    /// Columns that belong only to pieces that hang on nothing and need not stay.
    pub(crate) fn floating(&self, rho: &[f64]) -> Vec<(usize, usize)> {
        let b = &self.set.boxes;
        let (of, many) = pieces(b, |e| b.fill[e] > 0.1 && rho[e] > 0.5);
        if many.len() < 2 { return vec![]; }
        let Some(main) = (0..many.len()).max_by_key(|k| many[*k]) else { return vec![] };
        let mut out = vec![];
        for (f, (field, col)) in self.set.fields.iter().zip(&self.columns).enumerate() {
            let (mut loose, mut held) = (vec![false; field.stays.len()], field.stays.clone());
            for e in 0..b.count() { if col[e] != NONE && of[e] != NONE { if of[e] == main as u32 { held[col[e] as usize] = true; } else { loose[col[e] as usize] = true; } } }
            out.extend((0..loose.len()).filter(|i| loose[*i] && !held[*i]).map(|i| (f, i)));
        }
        out
    }
    /// Middle planes on both sides of which everything is alike: the part, what stays, what holds and what pulls.
    pub(crate) fn mirrors(&self) -> Vec<(usize, Mirror)> {
        let b = &self.set.boxes;
        let n = b.n;
        (0..3).filter_map(|m| {
            if n[m] < 2 { return None; }
            let id = |mut c: [usize; 3]| { c[m] = n[m] - 1 - c[m]; c[0] + n[0] * (c[1] + n[1] * c[2]) };
            let (mut off, mut all) = (0.0, 0.0);
            for e in 0..b.count() { off += (b.fill[e] - b.fill[id(b.at(e))]).abs(); all += b.fill[e]; }
            note!(ecad_say::plain!("   mirror {m}: fill {:.4}", off / all));
            if off > 0.01 * all { return None; }
            let mirror: Mirror = self.set.fields.iter().map(|f| {
                let (from, to) = if f.axis == m { (n[m] - f.to, n[m] - f.from) } else { (f.from, f.to) };
                let g = self.set.fields.iter().position(|g| g.axis == f.axis && g.from == from && g.to == to)?;
                let [u, v] = Boxes::across(f.axis);
                let l: Vec<(u32, u32)> = (0..f.stays.len()).map(|i| { let (mut x, mut y) = (i % n[u], i / n[u]); if u == m { x = n[u] - 1 - x; } if v == m { y = n[v] - 1 - y; } (g as u32, (x + n[u] * y) as u32) }).collect();
                let bad = l.iter().enumerate().filter(|(i, q)| f.stays[*i] != self.set.fields[g].stays[q.1 as usize]).count();
                note!(ecad_say::plain!("   mirror {m}: stays {bad}"));
                (bad <= f.stays.iter().filter(|s| **s).count() / 12).then_some(l)
            }).collect::<Option<_>>()?;
            // the pulls as they come out on the other side, against themselves
            let middle = b.from[m] + n[m] as f64 * b.h[m] / 2.0;
            // a pin presses on one side of its hole only: what counts is about where it pulls
            let r = self.set.wall * 2.0 + 0.12 * (0..3).map(|c| (n[c] as f64 * b.h[c]).powi(2)).sum::<f64>().sqrt();
            let alike = |l: &[([f64; 3], [f64; 3])], sign: f64| -> bool {
                let l: Vec<_> = if l.len() > 1500 { l.iter().step_by(l.len() / 1500 + 1).collect() } else { l.iter().collect() };
                let (mut off, mut all) = (0.0, 0.0);
                for (p, _) in &l {
                    let sum = |p: [f64; 3]| l.iter().fold([0.0; 3], |s, (q, f)| { let d: f64 = (0..3).map(|c| (p[c] - q[c]).powi(2)).sum::<f64>().sqrt(); let w = (r - d).max(0.0); std::array::from_fn(|c| s[c] + w * f[c]) });
                    let mut q = *p;
                    q[m] = 2.0 * middle - q[m];
                    let (a, z) = (sum(*p), sum(q));
                    for c in 0..3 { off += (a[c] - sign * z[c] * if c == m { -1.0 } else { 1.0 }).powi(2); all += a[c] * a[c]; }
                }
                note!(ecad_say::plain!("   mirror {m} {sign}: {:.4}", off / all)); off <= 0.12 * all
            };
            for p in &self.set.pulls {
                let l: Vec<_> = p.forces.clone();
                // the weight may not pull along the mirror unless nothing else does
                let w = p.weight;
                let ok = [1.0, -1.0].iter().any(|s| alike(&l, *s) && (0..3).all(|c| w[c] == 0.0 || (s * if c == m { -1.0 } else { 1.0 }) > 0.0));
                if !ok { return None; }
            }
            let held: Vec<_> = self.set.held.iter().map(|h| (h.at, [h.k[0][0], h.k[1][1], h.k[2][2]])).collect();
            // stiffness has no direction: it is the same on the other side
            let flipped: Vec<([f64; 3], [f64; 3])> = held.iter().map(|(p, k)| (*p, std::array::from_fn(|c| if c == m { 0.0 } else { k[c] }))).collect();
            if !alike(&flipped, 1.0) { return None; }
            Some((m, mirror))
        }).collect()
    }
}
/// Makes both sides the same.
pub(crate) fn even_out(x: &mut [Vec<f64>], l: &[Mirror]) { for m in l { let was: Vec<Vec<f64>> = x.to_vec(); for (f, c) in m.iter().enumerate() { for (i, (g, k)) in c.iter().enumerate() { x[f][i] = (was[f][i] + was[*g as usize][*k as usize]) / 2.0; } } } }
