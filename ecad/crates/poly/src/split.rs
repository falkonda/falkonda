use crate::index::Index;
use crate::segment::{length, resized};
use crate::shapes::halved;
use crate::{PolySet, Polygon, Ring, Segment, edges, ring_contains};
use ecad_geom::{Pt, pt};
use std::cell::Cell;

impl PolySet {
    /// Splits outlines whose sides run along each other with nothing between them, so that a
    /// strip without any width does not hold two shapes together.
    pub(crate) fn split_waists(&mut self) {
        let mut i = 0;
        // Each step is short. Outlines that lie on each other a thousand times would never end.
        let corners: usize = self.polygons.iter().map(|p| p.outline.len()).sum();
        let left = Cell::new(20_000_000 + 100 * corners);
        while i < self.polygons.len() {
            while let Some((a, b)) = self.waist(i, corners, &left) {
                let ring = &self.polygons[i].outline;
                let (first, second) = (walk(ring, a + 1, b), walk(ring, b + 1, a));
                self.polygons[i].outline = first;
                self.polygons.push(Polygon::new(second));
            }
            i += 1;
        }
    }

    /// The first two sides of polygon `i` with such a strip.
    fn waist(&self, i: usize, all: usize, left: &Cell<usize>) -> Option<(usize, usize)> {
        let sides: Vec<Segment> = edges(&self.polygons[i].outline).collect();
        let n = sides.len();
        let spend = |steps: usize| left.set(left.get().saturating_sub(steps));
        spend(n);
        if left.get() == 0 {
            return None;
        }
        let index = Index::new(&sides);
        sides.iter().enumerate().find_map(|(i, side)| {
            index.find(side, |j| {
                spend(1);
                if left.get() == 0 || j == i || j == (i + 1) % n || j == (i + n - 1) % n {
                    return None;
                }
                let other = sides[j];
                let same = other == *side || (other.a == side.b && other.b == side.a);
                if same || !side.nearly_in_line(&other, 10) {
                    return None;
                }
                spend(all);
                self.empty_around(side, &other).then_some((i, j))
            })
        })
    }

    /// Whether there is nothing on either side of where two segments on one line overlap.
    fn empty_around(&self, a: &Segment, b: &Segment) -> bool {
        let d = pt(a.b.x - a.a.x, a.b.y - a.a.y);
        let mut ends = [a.a, a.b, b.a, b.b];
        if d.x.abs() >= d.y.abs() {
            ends.sort_unstable_by_key(|p| (p.x, p.y));
        } else {
            ends.sort_unstable_by_key(|p| (p.y, p.x));
        }
        let [_, s, e, _] = ends;
        let along = e - s;
        if length(along) <= 25 {
            return false;
        }
        let middle = halved(s + e);
        let aside = resized(pt(-along.y, along.x), 10);
        let inside = |p| self.polygons.iter().any(|poly| ring_contains(&poly.outline, p));
        !inside(middle + aside) && !inside(middle - aside)
    }
}

/// Whether two sides of these outlines cross. Those that only touch, as where a hole is joined to its
/// outline, don't count. Outlines that lie on each other too often to be told apart count as crossing.
pub fn any_cross<'a>(rings: impl IntoIterator<Item = &'a [Pt]>) -> bool {
    let sides = |r: &'a [Pt]| (0..r.len()).map(|i| Segment { a: r[i], b: r[(i + 1) % r.len()] });
    let sides: Vec<Segment> = rings.into_iter().flat_map(sides).collect();
    if sides.is_empty() {
        return false;
    }
    let side = |s: &Segment, p: Pt| {
        let of = |a: i32, b: i32| i128::from(a) - i128::from(b);
        (of(s.b.x, s.a.x) * of(p.y, s.a.y) - of(s.b.y, s.a.y) * of(p.x, s.a.x)).signum()
    };
    let cross = |s: &Segment, t: &Segment| {
        side(s, t.a) * side(s, t.b) < 0 && side(t, s.a) * side(t, s.b) < 0
    };
    let index = Index::new(&sides);
    let mut left = 1_000_000 + 100 * sides.len();
    let mut meets = |s: &Segment, j: usize| {
        left = left.saturating_sub(1);
        (left == 0 || cross(s, &sides[j])).then_some(())
    };
    sides.iter().any(|s| index.find(s, |j| meets(s, j)).is_some())
}

/// The points from one corner to another, both included.
fn walk(ring: &[Pt], from: usize, to: usize) -> Ring {
    let n = ring.len();
    let count = (to + n - from % n) % n + 1;
    let mut out: Ring = (0..count).map(|i| ring[(from + i) % n]).collect();
    out.dedup();
    out
}
