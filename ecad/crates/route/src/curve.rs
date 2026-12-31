//! Rounds the corners of tracks. All tools lay tracks with corners, as that is what pushing and
//! tidying is good at, and in the end each new corner gets an arc in its place, as large as wanted
//! or as there is room for. Lines side by side get arcs around one middle, so the gap between them
//! stays the same. What was round before it was pushed or moved is round again after it.

use crate::bent::Bent;
use crate::chain::Chain;
use crate::circle::minor_arc;
use crate::hash::{FastMap, FastSet};
use crate::item::{Item, Kinds, Net, Origin};
use crate::line::Line;
use crate::places::Place;
use crate::router::Router;
use crate::seg::{distance, distance_sq, seg};
use crate::world::{Along, ItemId, NodeId, ROOT, Search, World};
use ecad_geom::{Nm, Pt, Rect, Vec2};
use ecad_shape::{ArcLine, Shape};

/// How new tracks are rounded.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Curves {
    /// Of the middle of the track. Where there is less room, it is smaller. If not given, it goes
    /// by the width.
    pub radius: Option<Nm>,
}

/// Radius of the arcs if nobody says another one, and at least so many widths.
const USUAL: Nm = 2_000_000;
const WIDTHS: Nm = 3;
/// Corners that turn less or more degrees have no arc.
const TURNS: std::ops::Range<f64> = 2.0..150.0;
/// How far a point may be off after all the rounding.
const OFF: Nm = 3;
/// Two arcs are around one middle if it is as far from both sides of a corner, give or take this.
const ONE_MIDDLE: f64 = 2_000.0;
/// Without room, the next smaller radius is this part of it.
const SMALLER: f64 = 0.75;

impl Curves {
    pub fn radius_for(&self, width: Nm) -> Nm {
        self.radius.unwrap_or(USUAL.max(WIDTHS * width))
    }
}

/// A line as its corners, and the tracks that its sides are.
#[derive(Debug)]
struct Way {
    /// How its tracks look.
    like: Line,
    points: Vec<Pt>,
    /// The tracks on each side, and where they start and end next to the arcs.
    sides: Vec<Side>,
    /// How far from each corner its arc begins. None if that is not known yet.
    far: Vec<Option<f64>>,
    /// The radius that each corner should get.
    wanted: Vec<Option<f64>>,
}

#[derive(Debug, Default)]
struct Side {
    tracks: Vec<ItemId>,
    from: Pt,
    to: Pt,
    is_stiff: bool,
}

/// Which way a corner turns.
#[derive(Clone, Copy, Debug)]
struct Turning {
    u: Vec2,
    v: Vec2,
    /// Half of the angle, as its tangent.
    half: f64,
}

impl Turning {
    fn of(a: Pt, corner: Pt, b: Pt) -> Option<Turning> {
        let unit = |v: Vec2| (v.length() > 0.0).then(|| v.scaled(1.0 / v.length()));
        let (u, v) = (unit(corner.vec() - a.vec())?, unit(b.vec() - corner.vec())?);
        let turn = u.cross(v).abs().atan2(u.dot(v));
        TURNS.contains(&turn.to_degrees()).then(|| Turning { u, v, half: (turn / 2.0).tan() })
    }

    /// Towards the middle of the arc.
    fn inwards(&self) -> Vec2 {
        let v = self.v - self.u;
        v.scaled(1.0 / v.length())
    }

    /// How far a point is from the two sides, if it is on the inside of both.
    fn from_sides(&self, corner: Pt, p: Pt) -> Option<(f64, f64)> {
        let side = self.u.cross(self.v).signum();
        let to = p.vec() - corner.vec();
        let (a, b) = (self.u.cross(to) * side, self.v.cross(to) * side);
        (a > 0.0 && b > 0.0).then_some((a, b))
    }

    /// The arc that begins `far` from the corner.
    fn arc(&self, corner: Pt, far: f64, width: Nm) -> ArcLine {
        let start = (corner.vec() - self.u.scaled(far)).round();
        let end = (corner.vec() + self.v.scaled(far)).round();
        let side = self.u.cross(self.v).signum();
        let across = Vec2::new(-self.u.y * side, self.u.x * side);
        let center = (start.vec() + across.scaled(far / self.half)).round();
        minor_arc(start, end, center, width)
    }
}

/// Says which corner of a line is to get which radius: the line, the corner, and the tracks on
/// both sides of it.
pub type Wanted<'a> = dyn Fn(&World, &Line, Pt, [&[ItemId]; 2]) -> Option<Nm> + 'a;

impl Way {
    fn of(world: &World, node: NodeId, track: ItemId, wanted: &Wanted) -> Option<Way> {
        let along = Along { one_width: true, ..Along::default() };
        let line = world.line_with(node, track, &along).0;
        let bent = Bent::of(&line.chain);
        let points = bent.points().to_vec();
        let count = bent.sides();
        let is_folded = |p: &[Pt]| {
            let (u, v) = (p[1].vec() - p[0].vec(), p[2].vec() - p[1].vec());
            u.dot(v) < 0.0 && u.cross(v).abs() < 0.1 * u.length() * v.length()
        };
        // What goes back on itself has tracks on top of each other.
        if points.windows(3).any(is_folded) {
            return None;
        }
        let side = |i: usize| Side {
            tracks: Vec::new(),
            from: points[i],
            to: points[i + 1],
            is_stiff: bent.is_stiff(i),
        };
        let mut sides: Vec<Side> = (0..count).map(side).collect();
        let mut far = vec![None; points.len()];
        for &id in &line.links {
            let item = world.item(id);
            match &item.shape {
                Shape::Arc(arc) => {
                    let Some(corner) = bent.corner_with(&arc.arc) else { continue };
                    let ends = item.ends();
                    let is_first = distance_sq(ends.a, points[corner - 1])
                        <= distance_sq(ends.b, points[corner - 1]);
                    let (a, b) = if is_first { (ends.a, ends.b) } else { (ends.b, ends.a) };
                    (sides[corner - 1].to, sides[corner].from) = (a, b);
                    far[corner] = Some(distance(a, points[corner]) as f64);
                }
                Shape::Track { line, .. } => sides[bent.side_with(line)?].tracks.push(id),
                _ => {}
            }
        }
        let like = Line { chain: Default::default(), links: Vec::new(), ..line };
        let mut goals = vec![None; points.len()];
        for i in 1..points.len().saturating_sub(1) {
            let is_free = !sides[i - 1].is_stiff && !sides[i].is_stiff;
            if far[i].is_none()
                && is_free
                && Turning::of(points[i - 1], points[i], points[i + 1]).is_some()
            {
                let beside = [&*sides[i - 1].tracks, &*sides[i].tracks];
                goals[i] = wanted(world, &like, points[i], beside).map(f64::from);
            }
            if goals[i].is_none() {
                far[i] = far[i].or(Some(0.0));
            }
        }
        Some(Way { like, points, sides, far, wanted: goals })
    }

    fn turning(&self, i: usize) -> Option<Turning> {
        Turning::of(self.points[i - 1], self.points[i], self.points[i + 1])
    }

    /// How far from a corner its arc may begin on a side, if it should be `far`.
    fn room(&self, corner: usize, other: usize, far: f64) -> f64 {
        let long = f64::from(distance(self.points[corner], self.points[other]));
        if other == 0 || other + 1 == self.points.len() {
            // An arc right at the end would hide in a pad or a via.
            return far.min(long - f64::from(self.like.width)).max(0.0);
        }
        match self.far[other] {
            Some(taken) => far.min(long - taken).max(0.0),
            None => {
                let half = self.turning(other).map_or(0.0, |t| t.half);
                let theirs = self.wanted[other].unwrap_or(0.0) * half;
                if far + theirs <= long { far } else { long * far / (far + theirs) }
            }
        }
    }

    /// Puts an arc in the place of a corner, if there is room for one.
    fn round(&mut self, world: &mut World, node: NodeId, i: usize) -> bool {
        self.far[i].get_or_insert(0.0);
        let (Some(turning), Some(wanted)) = (self.turning(i), self.wanted[i]) else { return false };
        let at = self.points[i];
        let width = f64::from(self.like.width);
        let radius = beside(world, node, &self.like, at, &turning, wanted).unwrap_or(wanted);
        let far = radius * turning.half;
        let mut far = self.room(i, i - 1, far).min(self.room(i, i + 1, far));
        // One that is tighter than half of the width is no use.
        while far / turning.half >= width / 2.0 && far > 1000.0 {
            let arc = turning.arc(at, far, self.like.width);
            if self.is_free(world, node, i, &arc) {
                self.put(world, node, i, arc);
                self.far[i] = Some(far);
                return true;
            }
            far *= SMALLER;
        }
        false
    }

    fn is_free(&self, world: &World, node: NodeId, i: usize, arc: &ArcLine) -> bool {
        let item = self.piece(arc);
        if !world.hits(node, &(&item).into(), &Search::any(Kinds::ANY)).is_empty() {
            return false;
        }
        // What the corner touched and the arc does not would not be connected any more.
        let corner = self.points[i];
        let (a, b) = (arc.arc.start, arc.arc.end);
        let rest = [seg(self.sides[i - 1].from, a), seg(b, self.sides[i].to)];
        let rest = rest.map(|s| self.like.track(s));
        [a, b].into_iter().all(|end| {
            let leg = self.like.track(seg(end, corner));
            world.touching(node, &leg).into_iter().all(|id| {
                let (other, layer) = (world.item(id), self.like.layer());
                if self.sides.iter().any(|s| s.tracks.contains(&id)) {
                    return true;
                }
                let shape = other.shape_on(layer);
                let kept = || rest.iter().map(|r| &r.shape).chain([&item.shape]);
                // A track is joined where one of its ends is.
                let ends = other.ends();
                let ends = [ends.a, ends.b].into_iter().filter(|_| other.is_track());
                let mut ends = ends.filter(|&p| leg.shape.contains(p));
                kept().any(|s| shape.touches(s, 0)) && ends.all(|p| kept().any(|s| s.contains(p)))
            })
        })
    }

    fn piece(&self, arc: &ArcLine) -> Item {
        let ends = seg(arc.arc.start, arc.arc.end);
        Item { kind: Kinds::ARC, shape: Shape::Arc(*arc), ..self.like.track(ends) }
    }

    fn put(&mut self, world: &mut World, node: NodeId, i: usize, arc: ArcLine) {
        let mut arc = arc;
        // Without tiny pieces between it and the arcs beside it, or the ends.
        let (before, after) = (self.sides[i - 1].from, self.sides[i].to);
        if distance(before, arc.arc.start) <= OFF || distance(after, arc.arc.end) <= OFF {
            let near = |p: Pt, q: Pt| if distance(p, q) <= OFF { p } else { q };
            let mut points = arc.arc;
            points.start = near(before, points.start);
            points.end = near(after, points.end);
            arc = ArcLine::new(points, arc.width);
        }
        self.sides[i - 1].to = arc.arc.start;
        self.sides[i].from = arc.arc.end;
        for side in [i - 1, i] {
            let side = &mut self.sides[side];
            let mut like = self.like.clone();
            for id in std::mem::take(&mut side.tracks) {
                let old = world.item(id);
                like.source = old.source.or(old.parent);
                world.remove(node, id);
            }
            if side.from != side.to {
                side.tracks.push(world.add(node, like.track(seg(side.from, side.to))));
            }
        }
        world.add(node, self.piece(&arc));
    }
}

/// The radius that has the same middle as an arc right beside a corner.
fn beside(
    world: &World,
    node: NodeId,
    like: &Line,
    at: Pt,
    turning: &Turning,
    wanted: f64,
) -> Option<f64> {
    let reach = 6 * like.width;
    // The arc is up to this far inside of its own corner.
    let deep = wanted * (turning.half.hypot(1.0) - 1.0);
    let area = Rect { min: at, max: at }.grown(reach + deep as Nm);
    let mut best: Option<(f64, f64)> = None;
    for id in world.around(node, &area, like.layer()) {
        if id.is_hole() || world.kind(id) != Kinds::ARC {
            continue;
        }
        let Shape::Arc(arc) = &world.item(id).shape else { continue };
        let turn = 2.0 * turning.half.atan().to_degrees();
        if (arc.sweep().0.abs() - turn).abs() > 3.0 {
            continue;
        }
        let Some((a, b)) = turning.from_sides(at, arc.center) else { continue };
        let radius = (a + b) / 2.0;
        let step = (radius - arc.radius).abs();
        let is_next = step > 0.0 && step <= f64::from(reach.min(3 * (like.width + arc.width)));
        if (a - b).abs() <= ONE_MIDDLE
            && is_next
            && radius >= wanted / 4.0
            && best.is_none_or(|(s, _)| step < s)
        {
            best = Some((step, radius));
        }
    }
    best.map(|b| b.1)
}

/// Rounds corners of the lines that these tracks are a part of, on a branch. Gives how many.
pub fn round_corners(
    world: &mut World,
    node: NodeId,
    tracks: &[ItemId],
    wanted: &Wanted,
) -> (usize, usize) {
    let mut seen: FastSet<ItemId> = FastSet::default();
    let mut ways: Vec<Way> = Vec::new();
    for &id in tracks {
        if seen.contains(&id) || !world.item(id).is_track() || world.item(id).is_locked() {
            continue;
        }
        let along = Along { one_width: true, ..Along::default() };
        seen.extend(world.line_with(node, id, &along).0.links);
        ways.extend(Way::of(world, node, id, wanted));
    }
    // Those on the inside come first, so that the next ones can go around the same middle.
    let mut corners: Vec<((i64, i64, i64), usize, usize)> = Vec::new();
    for (w, way) in ways.iter().enumerate() {
        for i in (1..way.points.len().saturating_sub(1)).filter(|&i| way.wanted[i].is_some()) {
            let Some(turning) = way.turning(i) else { continue };
            let inwards = turning.inwards();
            let key = |v: f64| (v * 50.0).round() as i64;
            let deep = inwards.dot(way.points[i].vec());
            corners.push(((key(inwards.x), key(inwards.y), -(deep as i64)), w, i));
        }
    }
    corners.sort_unstable();
    let mut done = 0;
    for &(_, w, i) in &corners {
        done += usize::from(ways[w].round(world, node, i));
    }
    (done, corners.len() - done)
}

/// How things were before a change, to make them round again.
#[derive(Debug, Default)]
pub struct Lost {
    /// The corners there were, with their arcs if they were round.
    corners: FastMap<(Net, i16), Vec<(Pt, Option<Nm>)>>,
    has_arcs: bool,
}

impl Lost {
    pub fn of(world: &World, hidden: &[ItemId]) -> Lost {
        let mut out = Lost::default();
        let mut ends: FastMap<(Net, i16, Pt), Vec<Pt>> = FastMap::default();
        let tracks = || hidden.iter().filter(|id| !id.is_hole()).map(|&id| world.item(id));
        if !tracks().any(|i| i.kind == Kinds::ARC) {
            return out;
        }
        for item in tracks() {
            let place = (item.net, item.layers.start);
            match &item.shape {
                Shape::Arc(arc) => {
                    let round = (arc.arc.mid, Some(arc.radius as Nm));
                    out.corners.entry(place).or_default().push(round);
                    out.has_arcs = true;
                }
                Shape::Track { line, .. } => {
                    for (a, b) in [(line.a, line.b), (line.b, line.a)] {
                        ends.entry((place.0, place.1, a)).or_default().push(b);
                    }
                }
                _ => {}
            }
        }
        for ((net, layer, at), others) in ends {
            if let [a, b] = others[..]
                && Turning::of(a, at, b).is_some()
            {
                out.corners.entry((net, layer)).or_default().push((at, None));
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        !self.has_arcs
    }

    /// The radius of the nearest corner that there was, if it was round.
    pub fn radius(&self, line: &Line, near: Pt) -> Option<Nm> {
        let all = self.corners.get(&(line.net, line.layer()))?;
        all.iter().min_by_key(|c| (distance_sq(c.0, near), c.0))?.1
    }
}

/// The corners in the place of an arc: one, or if it turns by more than 60 degrees several, so that no
/// corner is sharp.
pub fn corners_of(arc: &ArcLine) -> Vec<Pt> {
    let sweep = arc.sweep().0.abs();
    let count = if sweep <= 60.0 { 1 } else { (sweep / 45.0).round().max(2.0) as usize };
    let step = sweep / count as f64;
    let sign = arc.sweep().0.signum();
    let far = arc.radius / (step.to_radians() / 2.0).cos();
    let from = arc.arc.start.vec() - arc.center.vec();
    let unit = from.scaled(1.0 / from.length().max(1.0));
    let turned = |angle: f64| {
        let (s, c) = angle.to_radians().sin_cos();
        Vec2::new(unit.x * c - unit.y * s, unit.x * s + unit.y * c)
    };
    // Which of the two ways round passes the middle.
    let is_near = |s: f64| {
        let p = (arc.center.vec() + turned(s * sweep / 2.0).scaled(arc.radius)).round();
        distance(p, arc.arc.mid) <= distance(p, arc.arc.start)
    };
    let sign = if is_near(sign) { sign } else { -sign };
    let at = |i: usize| turned(sign * step * (i as f64 + 0.5)).scaled(far) + arc.center.vec();
    (0..count).map(|i| at(i).round()).collect()
}

/// What came out of making corners round, or arcs into corners.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Curved {
    pub done: usize,
    /// So many had no room.
    pub left: usize,
}

impl Router<'_> {
    /// Rounds the corners at these tracks of the board, or at all of them if none are given.
    /// Locked tracks and length patterns stay as they are.
    pub fn round_off(&mut self, tracks: Option<&[Place]>, curves: Curves) -> Curved {
        let (node, chosen) = self.begin_curves(tracks);
        let is_chosen: FastSet<ItemId> = chosen.iter().copied().collect();
        // A track that is a part of what an earlier corner was cut from counts like that.
        let origins: FastSet<Origin> =
            chosen.iter().filter_map(|&id| self.world.item(id).parent).collect();
        let wanted = |world: &World, line: &Line, _: Pt, beside: [&[ItemId]; 2]| {
            let is_one = |id: &ItemId| {
                let source = world.item(*id).source;
                is_chosen.contains(id) || source.is_some_and(|o| origins.contains(&o))
            };
            beside.iter().any(|side| side.iter().any(is_one)).then(|| curves.radius_for(line.width))
        };
        let (done, left) = round_corners(&mut self.world, node, &chosen, &wanted);
        self.commit(node);
        Curved { done, left }
    }

    /// Puts corners in the place of arcs, at these tracks or at all.
    pub fn square_off(&mut self, tracks: Option<&[Place]>) -> Curved {
        let (node, chosen) = self.begin_curves(tracks);
        let mut left: Vec<ItemId> =
            chosen.into_iter().filter(|&id| self.world.kind(id) == Kinds::ARC).collect();
        let mut out = Curved::default();
        // Those on the outside have to make way first.
        let radius = |world: &World, id: ItemId| match &world.item(id).shape {
            Shape::Arc(a) => a.radius as i64,
            _ => 0,
        };
        left.sort_by_key(|&id| -radius(&self.world, id));
        loop {
            let before = out.done;
            left.retain(|&id| {
                let is_done = square_corner(&mut self.world, node, id);
                out.done += usize::from(is_done);
                !is_done
            });
            if out.done == before {
                break;
            }
        }
        out.left = left.len();
        self.commit(node);
        out
    }

    fn begin_curves(&mut self, tracks: Option<&[Place]>) -> (NodeId, Vec<ItemId>) {
        self.cancel();
        let ids = match tracks {
            Some(places) => self.items_of(places),
            None => self.world.placed().collect(),
        };
        let is_free = |id: &ItemId| {
            let item = self.world.item(*id);
            !id.is_hole() && item.is_track() && !item.is_locked()
        };
        let mut chosen: Vec<ItemId> = ids.into_iter().filter(is_free).collect();
        chosen.sort_unstable();
        (self.world.branch(ROOT), chosen)
    }
}

/// Puts corners in the place of one arc, and lets the straight tracks beside it run up to them.
fn square_corner(world: &mut World, node: NodeId, id: ItemId) -> bool {
    let along = Along { one_width: true, ..Along::default() };
    let mut line = world.line_with(node, id, &along).0;
    let own = world.item(id).ends();
    let Some(arc) = line.chain.arcs().iter().copied().find(|a| {
        let ends = (a.arc.start, a.arc.end);
        ends == (own.a, own.b) || ends == (own.b, own.a)
    }) else {
        return false;
    };
    let mut points = vec![arc.arc.start];
    points.extend(corners_of(&arc));
    points.push(arc.arc.end);
    let is_free = points.windows(2).all(|w| {
        let leg = line.track(seg(w[0], w[1]));
        world.hits(node, &(&leg).into(), &Search::any(Kinds::ANY)).is_empty()
    });
    if !is_free {
        return false;
    }
    let mut chain = Chain::default();
    let mut i = 0;
    while i < line.chain.sides() {
        let next = line.chain.next_shape(i).unwrap_or(line.chain.sides());
        if !line.chain.is_arc_side(i) {
            chain.push(line.chain.points()[i]);
        } else if let Some(other) = line.chain.arc_at(i).copied() {
            if other.arc == arc.arc {
                points.iter().for_each(|&p| chain.push(p));
            } else {
                chain.push_arc(&other);
            }
        }
        i = next;
    }
    chain.push(line.chain.last());
    // The straight parts run into their corners, but were cut to whole nanometres.
    chain.simplify(OFF);
    let mut new = Line { links: Vec::new(), ..line.clone() };
    new.chain = chain;
    world.replace_line(node, &mut line, &mut new, false);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::{Arc, pt};

    #[test]
    fn corners_stand_for_arcs() {
        let quarter = Arc { start: pt(1_000_000, 0), mid: pt(707_107, 707_107), end: pt(0, 1_000_000) };
        let corners = corners_of(&ArcLine::new(quarter, 100));
        assert_eq!(corners, [pt(1_000_000, 414_214), pt(414_214, 1_000_000)]);
        let back = Arc { start: quarter.end, end: quarter.start, ..quarter };
        let back = corners_of(&ArcLine::new(back, 100));
        assert_eq!(back, [pt(414_214, 1_000_000), pt(1_000_000, 414_214)]);
    }
}
