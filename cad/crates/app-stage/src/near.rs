//! Finds boxes among thousands of them without asking each.
use kern_math::{Aabb3, Point3};

/// Boxes, halved again and again. What they belong to is known by its number in the list they came from.
#[derive(Clone, Debug, Default)]
pub struct Near { nodes: Vec<Node>, order: Vec<u32>, boxes: Vec<Aabb3> }
/// `n` is 0 where two halves follow: the first right behind this one, the second at `at`. Otherwise so many boxes from `at` on.
#[derive(Clone, Copy, Debug)]
struct Node { b: Aabb3, at: u32, n: u32 }
const LEAF: usize = 4;

fn sum(a: &Aabb3) -> [f64; 3] { [a.min.x + a.max.x, a.min.y + a.max.y, a.min.z + a.max.z] }

impl Near {
    /// Empty boxes are never found.
    pub fn new(boxes: Vec<Aabb3>) -> Self {
        let mut s = Self { nodes: vec![], order: (0..boxes.len() as u32).filter(|i| !boxes[*i as usize].is_empty()).collect(), boxes };
        let n = s.order.len();
        if n > 0 { s.split(0, n); }
        s
    }
    fn split(&mut self, from: usize, to: usize) {
        let (me, boxes) = (self.nodes.len(), &self.boxes);
        let part = &mut self.order[from..to];
        let b = part.iter().fold(Aabb3::EMPTY, |b, i| b.union(boxes[*i as usize]));
        self.nodes.push(Node { b, at: from as u32, n: part.len() as u32 });
        if part.len() <= LEAF { return; }
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in part.iter() { let c = sum(&boxes[*i as usize]); for k in 0..3 { lo[k] = lo[k].min(c[k]); hi[k] = hi[k].max(c[k]); } }
        let k = (0..3).max_by(|a, b| (hi[*a] - lo[*a]).total_cmp(&(hi[*b] - lo[*b]))).unwrap_or(0);
        let half = part.len() / 2;
        part.select_nth_unstable_by(half, |a, b| sum(&boxes[*a as usize])[k].total_cmp(&sum(&boxes[*b as usize])[k]));
        self.split(from, from + half);
        let second = self.nodes.len() as u32;
        self.split(from + half, to);
        (self.nodes[me].at, self.nodes[me].n) = (second, 0);
    }
    /// Every box for which `may` is true, in no order, until `f` says true. `may` has to be true for whatever holds such a box.
    pub fn any(&self, may: impl Fn(&Aabb3) -> bool, mut f: impl FnMut(usize) -> bool) -> bool {
        if self.nodes.is_empty() { return false; }
        let mut open = vec![0u32];
        while let Some(i) = open.pop() {
            let n = &self.nodes[i as usize];
            if !may(&n.b) { continue; }
            if n.n == 0 { open.push(n.at); open.push(i + 1); continue; }
            for k in &self.order[n.at as usize..(n.at + n.n) as usize] { if may(&self.boxes[*k as usize]) && f(*k as usize) { return true; } }
        }
        false
    }
    /// The boxes that touch this one, in the order of the list.
    pub fn touching(&self, b: &Aabb3) -> Vec<usize> { let mut out = vec![]; self.any(|q| q.intersects(b), |i| { out.push(i); false }); out.sort_unstable(); out }
    /// Whether `f` is true for any box a point is in.
    pub fn at(&self, p: Point3, f: impl FnMut(usize) -> bool) -> bool { self.any(|b| p.x >= b.min.x && p.y >= b.min.y && p.z >= b.min.z && p.x <= b.max.x && p.y <= b.max.y && p.z <= b.max.z, f) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_what_asking_each_finds() {
        let mut seed = 7u64;
        let mut r = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as f64 / (1u64 << 31) as f64 };
        let mut some = |n: usize, large: f64| -> Vec<Aabb3> { (0..n).map(|i| { if i % 17 == 3 { return Aabb3::EMPTY; } let p = Point3::new(r() * 100.0, r() * 100.0, r() * 100.0); Aabb3::from_points([p, p + Point3::new(r() * large, r() * large, r() * large)]) }).collect() };
        for n in [0, 1, 4, 5, 300] {
            let (l, asked) = (some(n, 12.0), some(60, 30.0));
            let near = Near::new(l.clone());
            for a in asked.iter().filter(|a| !a.is_empty()) {
                assert_eq!(near.touching(a), (0..n).filter(|i| !l[*i].is_empty() && l[*i].intersects(a)).collect::<Vec<_>>());
                let (p, mut got) = (a.min, vec![]);
                near.at(p, |i| { got.push(i); false });
                got.sort_unstable();
                assert_eq!(got, (0..n).filter(|i| { let b = &l[*i]; !b.is_empty() && p.x >= b.min.x && p.y >= b.min.y && p.z >= b.min.z && p.x <= b.max.x && p.y <= b.max.y && p.z <= b.max.z }).collect::<Vec<_>>());
            }
        }
        // many in one place do not go down for ever
        assert_eq!(Near::new(vec![Aabb3::from_points([Point3::ZERO, Point3::X]); 500]).touching(&Aabb3::from_points([Point3::ZERO])).len(), 500);
    }
}
