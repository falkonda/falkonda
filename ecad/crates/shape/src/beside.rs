//! Whether a point lies in an area, without going through all sides to the right of it.
//!
//! A few lines from top to bottom know in which polygons they are at each height. So a point only has to look at
//! the sides up to the next of them. What counts as inside is the same to the last nanometre.

use ecad_geom::{Nm, Rect};
use ecad_poly::Segment;
use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// So many sides for each line, and no more lines than this.
const EACH: usize = 48;
const MOST: usize = 64;
/// Areas with fewer sides are looked through.
const LEAST: usize = 200;
/// The lines are worth their time once so many times all sides were looked at.
const WORTH: usize = 2;

/// In nanometres. The lines need room between them.
const NARROW: i64 = 1000 * MOST as i64;

/// In no polygon.
pub const NONE: u32 = u32::MAX;
/// In more than one.
pub const SOME: u32 = u32::MAX - 1;

#[derive(Debug, Default)]
pub struct Beside {
    lines: OnceLock<Lines>,
    /// How many sides were looked at until now.
    looked: AtomicUsize,
}

impl Clone for Beside {
    fn clone(&self) -> Beside {
        Beside { lines: self.lines.clone(), looked: AtomicUsize::new(0) }
    }
}

#[derive(Clone, Debug)]
pub struct Lines {
    /// From left to right: where each is, and from which height on it is in which polygon.
    all: Vec<(Nm, Vec<(i64, u32)>)>,
}

impl Beside {
    /// The lines, once so much was looked at without them that they are worth it.
    pub fn lines(&self, edges: &[Segment], owners: &[u32], bounds: Rect) -> Option<&Lines> {
        if edges.len() < LEAST || i64::from(bounds.max.x) - i64::from(bounds.min.x) < NARROW {
            return None;
        }
        if self.lines.get().is_none() && self.looked.load(Ordering::Relaxed) < WORTH * edges.len() {
            return None;
        }
        Some(self.lines.get_or_init(|| Lines::new(edges, owners, bounds)))
    }

    pub fn looked_at(&self, count: usize) {
        self.looked.fetch_add(count, Ordering::Relaxed);
    }
}

/// Where a side is at a height, if it goes past it.
pub fn across(s: &Segment, y: Nm) -> Option<i64> {
    ((s.a.y >= y) != (s.b.y >= y)).then(|| at(s, i64::from(y)))
}

fn at(s: &Segment, y: i64) -> i64 {
    let (dx, dy) = (i64::from(s.b.x) - i64::from(s.a.x), i64::from(s.b.y) - i64::from(s.a.y));
    i64::from(s.a.x) + ecad_poly::rescale(dx, y - i64::from(s.a.y), dy)
}

/// The heights at which a side is to the right of a line, from the first to the one after the last.
fn right_of(s: &Segment, x: i64) -> Option<(i64, i64)> {
    let (low, high) = (i64::from(s.a.y.min(s.b.y)) + 1, i64::from(s.a.y.max(s.b.y)) + 1);
    if low == high || i64::from(s.a.x.max(s.b.x)) <= x {
        return None;
    }
    if i64::from(s.a.x.min(s.b.x)) > x {
        return Some((low, high));
    }
    // It leans one way, so there is one height where it changes.
    let is_right = |y: i64| at(s, y) > x;
    let first = is_right(low);
    let (mut same, mut other) = (low, high);
    while other - same > 1 {
        let middle = same.midpoint(other);
        if is_right(middle) == first { same = middle } else { other = middle }
    }
    if first { Some((low, other)) } else { (other < high).then_some((other, high)) }
}

impl Lines {
    fn new(edges: &[Segment], owners: &[u32], bounds: Rect) -> Lines {
        let count = (edges.len() / EACH).clamp(4, MOST) as i64;
        let (left, wide) = (i64::from(bounds.min.x), i64::from(bounds.max.x) - i64::from(bounds.min.x));
        let place = |i: i64| left + wide * i / count;
        // The sides that are not the same for a line and the next one to the right.
        let mut each: Vec<Vec<u32>> = vec![Vec::new(); count as usize];
        for (i, s) in edges.iter().enumerate() {
            let (from, to) = (i64::from(s.a.x.min(s.b.x)), i64::from(s.a.x.max(s.b.x)));
            let line = |x: i64| if wide == 0 { 0 } else { ((x - left) * count / wide).clamp(0, count - 1) };
            let (first, last) = ((line(from) - 1).max(0), line(to));
            each[first as usize..=last as usize].iter_mut().for_each(|l| l.push(i as u32));
        }
        // Heights at which a polygon begins or ends on the line.
        let mut turns: BTreeSet<(i64, u32)> = BTreeSet::new();
        let mut all = Vec::with_capacity(each.len());
        for (line, sides) in each.iter().enumerate().rev() {
            let (x, next) = (place(line as i64), (line + 1 < each.len()).then(|| place(line as i64 + 1)));
            for &i in sides {
                let (s, owner) = (&edges[i as usize], owners[i as usize]);
                let before = next.and_then(|next| right_of(s, next));
                let now = right_of(s, x);
                if before == now {
                    continue;
                }
                for y in before.into_iter().chain(now).flat_map(|(from, to)| [from, to]) {
                    if !turns.remove(&(y, owner)) {
                        turns.insert((y, owner));
                    }
                }
            }
            let mut inside: Vec<u32> = Vec::new();
            let mut heights: Vec<(i64, u32)> = Vec::with_capacity(turns.len());
            for &(y, owner) in &turns {
                match inside.iter().position(|&o| o == owner) {
                    Some(i) => _ = inside.swap_remove(i),
                    None => inside.push(owner),
                }
                let now = match inside[..] {
                    [] => NONE,
                    [one] => one,
                    _ => SOME,
                };
                match heights.last_mut().filter(|l| l.0 == y) {
                    Some(last) => last.1 = now,
                    None => heights.push((y, now)),
                }
            }
            all.push((x as Nm, heights));
        }
        all.reverse();
        Lines { all }
    }

    /// The next line to the right of a place, and the polygon that it is in at this height.
    pub fn next(&self, x: Nm, y: Nm) -> Option<(Nm, u32)> {
        let (line, heights) = &self.all.get(self.all.partition_point(|l| l.0 < x))?;
        let at = heights.partition_point(|h| h.0 <= i64::from(y));
        Some((*line, if at == 0 { NONE } else { heights[at - 1].1 }))
    }
}

#[cfg(test)]
mod tests {
    use crate::Area;
    use ecad_geom::pt;
    use ecad_poly::{PolySet, Polygon};

    /// Crumpled rings over each other, asked with and without the lines, also right at their corners.
    #[test]
    fn lines_say_the_same_as_all_sides() {
        let mut seed = 1_u64;
        let mut random = |below: i32| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % below as u64) as i32
        };
        for size in [300, 5_000, 2_000_000] {
            let mut ring = |x: i32, y: i32, count: usize| -> Vec<_> {
                (0..count).map(|_| pt(x + random(100 * size), y + random(100 * size))).collect()
            };
            let mut set = PolySet::new();
            set.push(ring(0, 0, 150));
            set.polygons.push(Polygon { outline: ring(90 * size, 0, 90), holes: vec![ring(100 * size, 10 * size, 50)] });
            set.push(ring(300 * size, 20 * size, 4));
            let corners: Vec<_> = set.rings().flatten().copied().collect();
            let quick = Area::from(set.clone());
            let points = (0..3000).map(|_| pt(random(420 * size) - 5 * size, random(130 * size) - 5 * size));
            let points: Vec<_> = points.chain(corners).collect();
            points.iter().for_each(|&p| _ = quick.contains(p));
            for p in points {
                // A new one goes through all sides.
                assert_eq!(quick.polygon_at(p), Area::from(set.clone()).polygon_at(p), "{p:?} {size}");
            }
        }
    }
}
