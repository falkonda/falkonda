// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
use crate::beside::{Beside, NONE, SOME, across};
use crate::tree::Tree;
use crate::{Hit, Shape};
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_poly::{PolySet, Segment, edges};

/// Any number of polygons with holes, such as a zone fill, ready for fast distance queries.
#[derive(Clone, Debug, Default)]
pub struct Area {
    set: PolySet,
    edges: Vec<Segment>,
    /// The polygon each edge belongs to.
    owners: Vec<u32>,
    tree: Tree,
    bounds: Rect,
    beside: Beside,
}

fn turn(odd: &mut Vec<u32>, owner: u32) {
    match odd.iter().position(|&o| o == owner) {
        Some(n) => drop(odd.swap_remove(n)),
        None => odd.push(owner),
    }
}

impl PartialEq for Area {
    fn eq(&self, other: &Area) -> bool {
        self.set == other.set
    }
}

impl From<PolySet> for Area {
    fn from(set: PolySet) -> Area {
        let sides = set.polygons.iter().zip(0..);
        let sides = sides.flat_map(|(p, i)| p.rings().flat_map(|r| edges(r)).map(move |e| (e, i)));
        let (edges, owners): (Vec<Segment>, Vec<u32>) = sides.unzip();
        let boxes: Vec<Rect> = edges.iter().map(|e| Rect::of([e.a, e.b])).collect();
        let (tree, bounds) = (Tree::new(&boxes), set.bounds());
        Area { set, edges, owners, tree, bounds, beside: Beside::default() }
    }
}

impl Area {
    pub fn polygons(&self) -> &PolySet {
        &self.set
    }

    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The polygon a point lies in.
    pub fn polygon_at(&self, p: Pt) -> Option<usize> {
        if !self.bounds.contains(p) {
            return None;
        }
        if let Some(lines) = self.beside.lines(&self.edges, &self.owners, self.bounds)
            && let Some((x, own)) = lines.next(p.x, p.y)
            && own != SOME
        {
            let mut odd = self.odd_until(p, x).0;
            if own != NONE {
                turn(&mut odd, own);
            }
            // Where polygons lie over each other, the order of the sides decides.
            if odd.len() < 2 {
                return odd.first().map(|&i| i as usize);
            }
        }
        let (odd, looked) = self.odd_until(p, Nm::MAX);
        self.beside.looked_at(looked);
        odd.first().map(|&i| i as usize)
    }

    /// The polygons with an odd number of sides from a point to the right up to some place, and how many sides were
    /// looked at.
    fn odd_until(&self, p: Pt, x: Nm) -> (Vec<u32>, usize) {
        let (mut odd, mut looked) = (Vec::new(), 0);
        self.tree.visit(&Rect { min: p, max: pt(x, p.y) }, |i| {
            looked += 1;
            if across(&self.edges[i], p.y).is_some_and(|at| at > i64::from(p.x) && at <= i64::from(x)) {
                turn(&mut odd, self.owners[i]);
            }
            true
        });
        (odd, looked)
    }

    pub fn contains(&self, p: Pt) -> bool {
        self.polygon_at(p).is_some()
    }

    /// The sides within `distance` of a box, in their own order.
    pub fn edges_near(&self, near: &Rect, distance: Nm) -> impl Iterator<Item = Segment> + '_ {
        let near = near.grown(distance.max(0));
        self.tree.find(&near).into_iter().map(|i| self.edges[i])
    }

    fn hit_point(&self, p: Pt, clearance: Nm) -> Option<Hit> {
        if self.contains(p) {
            return Some(Hit { distance: 0, at: p });
        }
        let near = self.edges_near(&Rect::of([p]), clearance);
        let near = near.map(|e| (e.distance_sq_to(p), e));
        let (d, edge) = near.min_by_key(|n| n.0)?;
        crate::near_enough(d, clearance).then(|| crate::rounded_down(d, edge.nearest(p)))
    }

    fn hit_line(&self, s: &Segment, clearance: Nm) -> Option<Hit> {
        if let Some(a) = self.polygon_at(s.a)
            && self.polygon_at(s.b) == Some(a)
        {
            return Some(Hit { distance: 0, at: crate::line::halfway(s.a, s.b) });
        }
        let near = self.edges_near(&Rect::of([s.a, s.b]), clearance);
        let near = near.map(|e| (e.distance_sq(s), e));
        let (d, edge) = near.min_by_key(|n| n.0)?;
        let at = || crate::line::nearest_to(&edge, s);
        crate::near_enough(d, clearance).then(|| crate::rounded_down(d, at()))
    }

    /// Whether another shape touches it or is closer than `clearance`.
    pub fn touches(&self, other: &Shape, clearance: Nm) -> bool {
        match other {
            Shape::Group(parts) => parts.iter().any(|p| self.touches(p, clearance)),
            _ => self.hit(other, clearance).is_some(),
        }
    }

    /// Where another shape is closest, if it touches or is closer than `clearance`.
    pub fn hit(&self, other: &Shape, clearance: Nm) -> Option<Hit> {
        let less = |half: Nm, hit: Option<Hit>| hit.map(|h| h.less(half));
        match other {
            Shape::Group(parts) => crate::nearest(parts.iter().map(|p| self.hit(p, clearance))),
            Shape::Track { line, width } => {
                less(width / 2, self.hit_line(line, clearance + width / 2))
            }
            Shape::Circle { center, radius } => {
                less(*radius, self.hit_point(*center, clearance + radius))
            }
            // KiCad measures to each triangle of the area here. The distance is the same.
            _ => {
                let start = other.any_point()?;
                if self.contains(start) {
                    return Some(Hit { distance: 0, at: start });
                }
                let near = self.edges_near(&other.bounds(), clearance);
                let mut best = None;
                for e in near {
                    crate::keep_nearest(&mut best, other.hit(&Shape::track(e.a, e.b, 0), clearance));
                    if best.is_some_and(|b: Hit| b.distance == 0) {
                        return best;
                    }
                }
                // Nothing touches the sides, so the area is inside the other shape or outside.
                let inside = self.set.polygons.iter().filter_map(|p| p.outline.first());
                let inside = inside.copied().find(|&p| other.contains(p));
                inside.map(|at| Hit { distance: 0, at }).or(best)
            }
        }
    }
}

