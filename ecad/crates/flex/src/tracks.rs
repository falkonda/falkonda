//! Lays tracks where a board bends as they last longest: straight across the bend, beside those of the other layers and
//! not above them, and round where they turn.
//!
//! Only tracks that are there are moved, and only near the bend. Each change is looked at by the design rule check
//! before it is taken, and what finds no room stays as it was and is told.

use ecad_say::{Said, say, word};
use crate::change::{Plan, Step};
use crate::flex::{Area, Bend, Flex, cut, strip};
use crate::lanes::{Lane, Way, places, turns};
use ecad_board::{Board, Edit, EditError, Layer, NetId, Track};
use ecad_drc::Live;
use ecad_edit::values::quoted;
use ecad_geom::{Arc, MM, Nm, Pt, Vec2, format_mm};
use ecad_poly::{PolySet, Segment};
use ecad_rules::{Item, Kind as Rule, Rules};
use ecad_sexpr::NodeId;
use ecad_shape::Places;
use std::collections::{HashMap, HashSet};

/// Tracks begin to turn so far beyond the bend, so that also the round corner is outside of it.
const BESIDE: f64 = 0.45e6;
/// They are changed up to so far away from it.
const REACH: f64 = 15e6;
/// Corners get this radius if there is room, and else half of it, and so on.
const RADIUS: f64 = 1e6;
const LEAST_RADIUS: f64 = 0.05e6;
/// Tracks of two layers stay so far beside each other.
const ASIDE: f64 = 0.05e6;
/// A piece of this length counts as straight across, if it begins so soon after the bend.
const STRAIGHT: f64 = 0.3e6;
const SOON: f64 = 2e6;
/// Nearer than this is the same place.
const SAME: f64 = 2e3;
/// Around the bend corners become round up to this far.
const AROUND: f64 = 3e6;

/// A track, as it is or as it shall be.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wire {
    start: Pt,
    end: Pt,
    mid: Option<Pt>,
    width: Nm,
    layer: Layer,
    net: NetId,
    /// The track of the board that it still is.
    node: Option<NodeId>,
    /// Somebody fixed it, or it belongs to a pattern.
    is_fixed: bool,
}

impl Wire {
    fn points(&self) -> Vec<Pt> {
        self.mid.map_or_else(|| vec![self.start, self.end], |mid| Arc { start: self.start, mid, end: self.end }.points(1_000.0))
    }

    fn line(&self, start: Pt, end: Pt) -> Wire {
        Wire { start, end, mid: None, node: None, ..self.clone() }
    }

    /// As it stands in the file.
    pub(crate) fn add(&self, e: &mut Edit, net: &str) -> Result<NodeId, EditError> {
        let node = e.add(&self.text(&e.layer_name(self.layer)))?;
        e.set_net(node, net)?;
        Ok(node)
    }

    fn text(&self, layer: &str) -> String {
        let at = |p: Pt| format!("{} {}", format_mm(p.x), format_mm(p.y));
        let (head, mid) = self.mid.map_or(("segment", String::new()), |m| ("arc", format!(" (mid {})", at(m))));
        format!("({head} (start {}){mid} (end {}) (width {}) (layer {}))", at(self.start), at(self.end), format_mm(self.width), quoted(layer))
    }
}

/// All tracks. Those that are taken out leave a gap, so that the numbers of the others stay.
#[derive(Clone)]
struct Wires(Vec<Option<Wire>>);

impl Wires {
    fn of(board: &Board) -> Wires {
        let doc = &board.doc;
        let groups = doc.args(doc.root()).filter(|n| matches!(doc.head(*n), Some("group" | "generated")));
        let members: HashSet<String> = groups.filter_map(|g| doc.find(g, "members")).flat_map(|m| doc.args(m)).map(|m| doc.text(m).into_owned()).collect();
        let is_member = |t: &Track| {
            let id = doc.find(t.node, "uuid").or_else(|| doc.find(t.node, "tstamp")).and_then(|id| doc.arg(id, 0));
            id.is_some_and(|id| members.contains(&*doc.text(id)))
        };
        let wire = |t: &Track| Wire {
            start: t.start,
            end: t.end,
            mid: t.mid,
            width: t.width,
            layer: t.layer,
            net: t.net,
            node: Some(t.node),
            is_fixed: t.locked || t.mask_opening || is_member(t),
        };
        Wires(board.tracks.iter().map(|t| Some(wire(t))).collect())
    }

    fn iter(&self) -> impl Iterator<Item = (usize, &Wire)> {
        self.0.iter().enumerate().filter_map(|(i, w)| Some((i, w.as_ref()?)))
    }

    /// Which end in each place.
    fn ends(&self) -> HashMap<(NetId, Layer, Pt), Vec<usize>> {
        let mut out: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, w) in self.iter() {
            out.entry((w.net, w.layer, w.start)).or_default().push(i);
            out.entry((w.net, w.layer, w.end)).or_default().push(i);
        }
        out
    }

    /// The tracks that follow each other without a branch, from one end to the other.
    fn path(&self, ends: &HashMap<(NetId, Layer, Pt), Vec<usize>>, seed: usize) -> Path {
        let Some(first) = &self.0[seed] else { return Path::default() };
        let mut used = HashSet::from([seed]);
        let mut follow = |mut at: Pt| {
            let (mut from, mut out) = (seed, Vec::new());
            while let Some([a, b]) = ends.get(&(first.net, first.layer, at)).map(|v| &v[..]) {
                let next = if *a == from { *b } else { *a };
                let Some(wire) = self.0[next].as_ref().filter(|w| !w.is_fixed) else { break };
                if !used.insert(next) {
                    break;
                }
                let is_back = wire.start != at;
                at = if is_back { wire.start } else { wire.end };
                out.push((next, is_back));
                from = next;
            }
            out
        };
        let (ahead, behind) = (follow(first.end), follow(first.start));
        let order = behind.into_iter().rev().map(|(i, is_back)| (i, !is_back)).chain([(seed, false)]).chain(ahead);
        let mut path = Path::default();
        for (i, is_back) in order {
            let mut points = self.0[i].as_ref().map_or(Vec::new(), Wire::points);
            if is_back {
                points.reverse();
            }
            path.points.extend(&points[usize::from(!path.points.is_empty())..]);
            path.wires.resize(path.points.len() - 1, i);
        }
        path
    }
}

/// Tracks one after the other, with curves as short lines.
#[derive(Clone, Debug, Default)]
struct Path {
    points: Vec<Pt>,
    /// Of which track each line is.
    wires: Vec<usize>,
}

/// The place of a bend: along its line, and across it.
struct Frame {
    from: Vec2,
    along: Vec2,
    across: Vec2,
    long: f64,
    /// Half of the bend, and what tracks need beside it.
    half: f64,
}

impl Frame {
    fn new(b: &Bend) -> Frame {
        let [along, across] = b.ways();
        Frame { from: b.line[0].vec(), along, across, long: b.line[0].distance(b.line[1]), half: f64::from(b.width) / 2.0 + BESIDE }
    }

    fn own(&self, p: Pt) -> Vec2 {
        let far = p.vec() - self.from;
        Vec2::new(far.dot(self.along), far.dot(self.across))
    }

    fn back(&self, u: f64, v: f64) -> Pt {
        (self.from + self.along.scaled(u) + self.across.scaled(v)).round()
    }
}

/// A track on one side of the bend, from its middle outwards.
#[derive(Clone, Debug)]
struct Arm {
    /// Where the way goes: the place, the same in the bend's frame with the distance from its middle, and the track that led
    /// there.
    way: Vec<(Pt, [f64; 2], usize)>,
    /// How far along the bend it is where it leaves it.
    leaves: f64,
}

/// Where the old way begins again.
#[derive(Clone, Copy, Debug)]
struct Entry {
    at: Pt,
    own: [f64; 2],
    /// The place in [`Arm::way`] to which the piece leads that is cut, or its end.
    step: usize,
}

impl Arm {
    /// The first place at least so far from the bend, or the last one before something is joined to the track.
    fn entry(&self, far: f64, is_curved: impl Fn(usize) -> bool) -> Option<Entry> {
        let end = |i: usize| self.way.get(i).map(|(at, own, _)| Entry { at: *at, own: *own, step: i });
        for (i, w) in self.way.windows(2).enumerate() {
            let ((_, a, _), (_, b, wire)) = (&w[0], &w[1]);
            if b[1] < far {
                continue;
            }
            if is_curved(*wire) {
                // Curves stay whole.
                let next = self.way[i + 1..].iter().position(|w| w.2 != *wire);
                return end(next.map_or(self.way.len() - 1, |n| i + n));
            }
            let part = ((far - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0);
            let at = (w[0].0.vec() + (w[1].0.vec() - w[0].0.vec()).scaled(part)).round();
            return Some(Entry { at, own: [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part], step: i + 1 });
        }
        end(self.way.len() - 1)
    }
}

/// A track that goes over a bend.
#[derive(Clone, Debug)]
struct Over {
    /// One of its pieces.
    wire: usize,
    layer: usize,
    net: NetId,
    width: f64,
    /// Before the line of the bend and after it.
    arms: [Arm; 2],
}

/// Why a track stays as it is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Reason {
    Fixed,
    Joined,
    Back,
}

impl Reason {
    /// What is told of the tracks of these nets, if they have names.
    fn told(self, of: Option<Said>) -> Said {
        match (self, of) {
            (Reason::Fixed, None) => say!("The tracks are locked, or part of a group, so they stay as they are"),
            (Reason::Fixed, Some(of)) => say!("The tracks of {of} are locked, or part of a group, so they stay as they are"),
            (Reason::Joined, None) => say!("The tracks are joined to something in the bend, so they stay as they are"),
            (Reason::Joined, Some(of)) => say!("The tracks of {of} are joined to something in the bend, so they stay as they are"),
            (Reason::Back, None) => say!("The tracks are turned round in the bend, so they stay as they are"),
            (Reason::Back, Some(of)) => say!("The tracks of {of} are turned round in the bend, so they stay as they are"),
        }
    }
}

struct Work<'a> {
    board: &'a Board,
    rules: Rules,
    live: Live,
    /// What was wrong before.
    before: Vec<String>,
}

/// What the check says about new tracks: which of them are in the way of something.
struct Looked {
    is_fine: bool,
    /// By their numbers in [`Wires`].
    bad: Vec<usize>,
    says: Option<Said>,
}

fn change(e: &mut Edit, wires: &Wires, old: &[NodeId], names: &[String]) -> Result<Vec<(NodeId, usize)>, EditError> {
    let kept: HashSet<NodeId> = wires.iter().filter_map(|(_, w)| w.node).collect();
    let gone: Vec<NodeId> = old.iter().copied().filter(|n| !kept.contains(n)).collect();
    let mut out = Vec::new();
    for (i, w) in wires.iter().filter(|(_, w)| w.node.is_none()) {
        out.push((w.add(e, names.get(w.net.0 as usize).map_or("", String::as_str))?, i));
    }
    e.delete(&gone)?;
    Ok(out)
}

impl<'a> Work<'a> {
    fn new(board: &'a Board, moving: &[NodeId]) -> Work<'a> {
        let rules = Rules::load(board, &Places::new(board));
        let mut live = Live::new(board.clone(), &[], moving);
        let found = live.check(|_| Ok(())).unwrap_or_default();
        let before = found.iter().map(|f| key(f, &moving.iter().copied().collect())).collect();
        Work { board, rules, live, before }
    }

    fn look(&mut self, wires: &Wires, old: &[NodeId]) -> Looked {
        let mut new = Vec::new();
        let names = &self.board.nets;
        let found = self.live.check(|e| {
            new = change(e, wires, old, names)?;
            Ok(())
        });
        let Ok(found) = found else { return Looked { is_fine: false, bad: Vec::new(), says: None } };
        let own: HashSet<NodeId> = new.iter().map(|n| n.0).chain(old.iter().copied()).collect();
        let mut before = self.before.clone();
        let mut out = Looked { is_fine: true, bad: Vec::new(), says: None };
        for f in &found {
            let key = key(f, &own);
            if let Some(i) = before.iter().position(|b| *b == key) {
                before.swap_remove(i);
                continue;
            }
            out.is_fine = false;
            out.says.get_or_insert_with(|| match &f.items[..] {
                [one] => Said::from(one.name.clone()),
                [one, other] => say!("{} and {}", Said::from(one.name.clone()), Said::from(other.name.clone())),
                all => Said::join(all.iter().map(|i| Said::from(i.name.clone())), ", "),
            });
            out.bad.extend(new.iter().filter(|(n, _)| f.items.iter().any(|i| i.node == *n)).map(|n| n.1));
        }
        out
    }

    /// How far the edges of two tracks have to be from each other.
    fn apart(&self, checker: &ecad_rules::Checker, layer: Layer, a: &Over, b: &Over) -> f64 {
        // Any track of a net on a layer has the same rules.
        let track = |o: &Over| self.board.tracks.iter().find(|t| t.net == o.net && t.layer == layer);
        // Two of one net may touch, but then they are one.
        const SAME_NET: f64 = 0.1e6;
        let (Some(a), Some(b)) = (track(a), track(b)) else { return SAME_NET };
        let limit = checker.eval(Rule::Clearance, Item::Track(a), Some(Item::Track(b)), Some(a.layer));
        if a.net == b.net { SAME_NET } else { limit.map_or(0.0, |l| f64::from(l.min())) + 1_000.0 }
    }
}

/// A finding without what is changed, so that one can tell whether it is new.
fn key(f: &ecad_drc::Finding<ecad_drc::Kind>, moving: &HashSet<NodeId>) -> String {
    let mut others: Vec<&str> = f.items.iter().filter(|i| !moving.contains(&i.node)).map(|i| i.uuid.as_str()).collect();
    others.sort_unstable();
    format!("{:?} {}", f.kind, others.join(" "))
}

/// What is joined to a track besides the pieces of its own way, as places on it.
fn joined(board: &Board, wires: &Wires, path: &Path, net: NetId, layer: Layer, width: Nm) -> Vec<(usize, Pt)> {
    let own: HashSet<usize> = path.wires.iter().copied().collect();
    let lines: Vec<Segment> = path.points.windows(2).map(|w| Segment { a: w[0], b: w[1] }).collect();
    let mut out = Vec::new();
    let near = |to: &Segment, far: Nm, out: &mut Vec<(usize, Pt)>| {
        let all = lines.iter().enumerate().map(|(i, l)| (l.distance_sq(to), i));
        if let Some((d, i)) = all.min()
            && d < i64::from(far).pow(2)
        {
            let ends = [lines[i].nearest(to.a), lines[i].nearest(to.b)];
            out.push((i, if to.distance_sq_to(ends[0]) <= to.distance_sq_to(ends[1]) { ends[0] } else { ends[1] }));
        }
    };
    let spot = |p: Pt| Segment { a: p, b: p };
    for v in board.vias.iter().filter(|v| v.net == net && v.layers().contains(layer)) {
        near(&spot(v.position), v.size_on(layer) / 2, &mut out);
    }
    for p in board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.net == net && p.layers.contains(layer)) {
        let size = p.stack.on(layer).size;
        near(&spot(p.position), size.x.max(size.y) / 2, &mut out);
    }
    for (_, w) in wires.iter().filter(|(i, w)| w.net == net && w.layer == layer && !own.contains(i)) {
        let points = w.points();
        points.windows(2).for_each(|p| near(&Segment { a: p[0], b: p[1] }, (width + w.width) / 2, &mut out));
    }
    out
}

/// The tracks on some layers that go from one side of a bend to the other, and those that can't be moved.
fn over(board: &Board, wires: &Wires, frame: &Frame, kept: &[Layer], far: [f64; 2]) -> (Vec<Over>, Vec<(NetId, Reason)>) {
    let ends = wires.ends();
    let (mut out, mut left) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    for (i, w) in wires.iter() {
        let Some(layer) = kept.iter().position(|l| *l == w.layer) else { continue };
        let is_inside = |p: &[Pt]| {
            let [a, b] = [frame.own(p[0]), frame.own(p[1])];
            // Where it goes over the line.
            (a.y < 0.0) != (b.y < 0.0) && {
                let u = a.x + (b.x - a.x) * a.y / (a.y - b.y);
                (0.0..=frame.long).contains(&u)
            }
        };
        if seen.contains(&i) || !w.points().windows(2).any(is_inside) {
            continue;
        }
        if w.is_fixed {
            left.push((w.net, Reason::Fixed));
            continue;
        }
        let path = wires.path(&ends, i);
        let joined = joined(board, wires, &path, w.net, w.layer, w.width);
        for (k, line) in path.points.windows(2).enumerate().filter(|(_, line)| is_inside(line)) {
            seen.insert(path.wires[k]);
            let [a, b] = [frame.own(line[0]), frame.own(line[1])];
            let part = a.y / (a.y - b.y);
            let middle = (line[0].vec() + (line[1].vec() - line[0].vec()).scaled(part)).round();
            let ahead = arm(&path, frame, k, middle, true, &joined, far);
            let behind = arm(&path, frame, k, middle, false, &joined, far);
            let ((before, side), (after, other)) = match (behind, ahead) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(why), _) | (_, Err(why)) => {
                    left.push((w.net, why));
                    continue;
                }
            };
            if side == other {
                left.push((w.net, Reason::Back));
                continue;
            }
            let arms = if side { [after, before] } else { [before, after] };
            out.push(Over { wire: i, layer, net: w.net, width: f64::from(w.width), arms });
        }
    }
    left.sort_unstable();
    left.dedup();
    (out, left)
}

/// Follows a path outwards from where it goes over the middle of a bend, up to what is joined to it. Tells also on which
/// side it leaves, `true` for the one that the frame points to.
fn arm(path: &Path, frame: &Frame, k: usize, middle: Pt, is_ahead: bool, joined: &[(usize, Pt)], far: [f64; 2]) -> Result<(Arm, bool), Reason> {
    let own = |p: Pt| frame.own(p);
    let mut way = vec![(middle, own(middle), path.wires[k])];
    let steps: Vec<usize> = if is_ahead { (k..path.wires.len()).collect() } else { (0..=k).rev().collect() };
    let mut side = None;
    let mut leaves = 0.0;
    'steps: for s in steps {
        let to = path.points[if is_ahead { s + 1 } else { s }];
        let from = way.last().map_or(middle, |w| w.0);
        // The nearest thing on this piece that is joined to it and lies ahead.
        let ahead = |p: &Pt| s != k || (*p - middle).vec().dot((to - middle).vec()) > 0.0;
        let stop = joined.iter().filter(|j| j.0 == s).map(|j| j.1).filter(ahead).min_by(|a, b| from.distance(*a).total_cmp(&from.distance(*b)));
        let is_curve = path.wires.iter().filter(|w| **w == path.wires[s]).count() > 1;
        if stop.is_some() && is_curve {
            // Cutting into a curve is not worth it: the way ends where that begins.
            while way.len() > 1 && way.last().is_some_and(|w| w.2 == path.wires[s]) {
                way.pop();
            }
            break;
        }
        let to = stop.unwrap_or(to);
        let (a, b) = (own(from), own(to));
        if side.is_none() && b.y.abs() >= frame.half {
            let is_after = b.y > 0.0;
            let edge = if is_after { frame.half } else { -frame.half };
            leaves = a.x + (b.x - a.x) * (edge - a.y) / (b.y - a.y);
            side = Some(is_after);
        }
        way.push((to, b, path.wires[s]));
        if stop.is_some() || side.is_some_and(|s| b.y.abs() > far[usize::from(s)]) {
            break 'steps;
        }
    }
    let is_after = side.ok_or(Reason::Joined)?;
    let sign = if is_after { 1.0 } else { -1.0 };
    let way: Vec<_> = way.into_iter().map(|(at, own, wire)| (at, [own.x, own.y * sign], wire)).collect();
    // A track that is about to go straight across best does that where it does so by itself.
    let is_across = |a: &[f64; 2], b: &[f64; 2]| b[1] - a[1] > STRAIGHT && (b[0] - a[0]).abs() < (b[1] - a[1]) * 0.02;
    let near = way.windows(2).take_while(|w| w[0].1[1] < frame.half + SOON).find(|w| w[1].1[1] > frame.half && is_across(&w[0].1, &w[1].1));
    let leaves = near.map_or(leaves, |w| w[1].1[0]);
    // What is popped above may have taken it back into the bend.
    if way.last().is_none_or(|w| w.1[1] < frame.half) {
        return Err(Reason::Joined);
    }
    Ok((Arm { way, leaves }, is_after))
}

/// Tracks that were laid anew, among all others.
struct Laid {
    wires: Wires,
    /// How far from the middle of the bend they were changed.
    far: f64,
    /// To compare it with others.
    cost: f64,
}

/// Lanes for some tracks, by their places in `all`.
struct Lined {
    order: Vec<usize>,
    at: Vec<f64>,
}

/// Which place each track would like best.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Wish {
    Before,
    After,
    Between,
}

struct Bending<'a> {
    frame: Frame,
    all: Vec<Over>,
    /// How far the edges of any two have to be apart.
    apart: Vec<Vec<f64>>,
    /// The other one of a pair, and how far their middles are apart.
    mates: Vec<Option<(usize, f64)>>,
    ends: [f64; 2],
    far: [f64; 2],
    wires: &'a Wires,
}

impl Bending<'_> {
    /// Gives all tracks of some layers their lanes.
    fn line_up(&self, layers: &[usize], wish: Wish, is_staggered: bool) -> Option<Lined> {
        let want = |i: usize| {
            let [a, b] = [self.all[i].arms[0].leaves, self.all[i].arms[1].leaves];
            match wish {
                Wish::Before => a,
                Wish::After => b,
                Wish::Between => (a + b) / 2.0,
            }
        };
        // Pairs count as one.
        let mut lanes: Vec<(Lane, Vec<usize>)> = Vec::new();
        for i in (0..self.all.len()).filter(|i| layers.contains(&self.all[*i].layer)) {
            let own = &self.all[i];
            match self.mates[i] {
                Some((other, _)) if other < i => {}
                Some((other, gap)) => {
                    let mut both = vec![i, other];
                    both.sort_by(|a, b| want(*a).total_cmp(&want(*b)));
                    let half = gap / 2.0 + own.width / 2.0;
                    lanes.push((Lane { layer: own.layer, want: (want(i) + want(other)) / 2.0, half }, both));
                }
                None => lanes.push((Lane { layer: own.layer, want: want(i), half: own.width / 2.0 }, vec![i])),
            }
        }
        lanes.sort_by(|a, b| a.0.want.total_cmp(&b.0.want).then(a.0.layer.cmp(&b.0.layer)));
        let only: Vec<Lane> = lanes.iter().map(|l| l.0).collect();
        let apart = |i: usize, j: usize| {
            let (a, b) = (&lanes[i], &lanes[j]);
            let between = match (a.0.layer == b.0.layer, a.1.last(), b.1.first()) {
                (true, Some(a), Some(b)) => self.apart[*a][*b],
                _ if is_staggered => ASIDE,
                _ => 0.0,
            };
            a.0.half + b.0.half + between
        };
        let found = places(&only, self.ends, apart)?;
        let mut out = Lined { order: Vec::new(), at: Vec::new() };
        for ((_, tracks), at) in lanes.iter().zip(found) {
            let gap = tracks.first().and_then(|t| self.mates[*t]).map_or(0.0, |m| m.1);
            let first = at - if tracks.len() == 2 { gap / 2.0 } else { 0.0 };
            for (n, t) in tracks.iter().enumerate() {
                out.order.push(*t);
                // Whole micrometres, as people draw them.
                out.at.push(((first + n as f64 * gap) / 1e3).round() * 1e3);
            }
        }
        Some(out)
    }

    /// The ways from the lanes back to the tracks on one side, of one layer. `skip` leaves out the nearest places where that
    /// is possible.
    fn lead_back(&self, lined: &Lined, layer: usize, side: usize, degrees: f64, skip: usize) -> Option<Vec<(usize, Entry, f64)>> {
        const STEP: f64 = 0.25e6;
        let own: Vec<(usize, f64)> = lined.order.iter().copied().zip(lined.at.iter().copied()).filter(|(i, _)| self.all[*i].layer == layer).collect();
        let is_curved = |w: usize| self.wires.0[w].as_ref().is_some_and(|w| w.mid.is_some());
        let mut far = self.frame.half + STEP;
        let mut left = skip;
        while far <= self.far[side] {
            let entries: Vec<Entry> = own.iter().map(|(i, _)| self.all[*i].arms[side].entry(far, is_curved)).collect::<Option<_>>()?;
            let ways: Vec<Way> = own.iter().zip(&entries).map(|((_, at), e)| {
                // A hair's breadth is no way to go.
                let from = if (e.own[0] - at).abs() < SAME / 2.0 { *at } else { e.own[0] };
                Way { at: *at, from: [from, e.own[1]] }
            }).collect();
            let is_in_order = ways.windows(2).all(|w| w[0].from[0] < w[1].from[0]);
            let apart = |n: usize| {
                let (a, b) = (own[n].0, own[n + 1].0);
                let needed = (self.all[a].width + self.all[b].width) / 2.0 + self.apart[a][b];
                needed.min(ways[n + 1].at - ways[n].at)
            };
            if is_in_order && let Some(found) = turns(&ways, self.frame.half, degrees, apart) {
                if left == 0 {
                    return Some(own.iter().zip(entries).zip(found).map(|(((i, _), e), turn)| (*i, e, turn)).collect());
                }
                left -= 1;
            }
            far += STEP;
        }
        None
    }

    /// Lays the tracks of some layers. Gives them with all others.
    fn lay(&self, layers: &[usize], wish: Wish, is_staggered: bool, skip: usize) -> Option<Laid> {
        let lined = self.line_up(layers, wish, is_staggered)?;
        let mut out = self.wires.clone();
        let mut furthest = self.frame.half;
        let mut cost = 0.0;
        // Each turn less is worth so much way.
        const TURN: f64 = 1e6;
        for &layer in layers {
            let widest = lined.order.iter().zip(&lined.at).filter(|(i, _)| self.all[**i].layer == layer);
            let widest = widest.flat_map(|(i, at)| self.all[*i].arms.iter().map(move |a| (a.leaves - at).abs())).fold(0.0, f64::max);
            // Small steps are taken gently, for large ones there is no room for that.
            let angles = if widest < 0.5e6 { [20.0, 45.0] } else { [45.0, 30.0] };
            let sides: Vec<_> = (0..2)
                .map(|side| angles.iter().find_map(|a| Some((self.lead_back(&lined, layer, side, *a, skip)?, *a))))
                .collect::<Option<_>>()?;
            for (n, (i, ..)) in sides[0].0.iter().enumerate() {
                let at = lined.order.iter().position(|o| o == i).map(|p| lined.at[p])?;
                let ends = [0, 1].map(|s| (sides[s].0[n].1, sides[s].0[n].2, sides[s].1));
                let aside = ends.iter().map(|e| (e.0.own[0] - at).abs()).filter(|a| *a >= SAME);
                cost += aside.map(|a| a + TURN).sum::<f64>();
                if let Some(far) = self.replace(&mut out, *i, at, ends) {
                    furthest = furthest.max(far);
                }
            }
        }
        Some(Laid { wires: out, far: furthest, cost })
    }

    /// Puts the new way of a track in the place of the old one. Tells how far from the bend it goes, or `None` if it was there
    /// already.
    fn replace(&self, out: &mut Wires, i: usize, at: f64, ends: [(Entry, f64, f64); 2]) -> Option<f64> {
        let own = &self.all[i];
        let is_there = own.arms.iter().zip(&ends).all(|(arm, (e, ..))| {
            arm.way[..e.step].iter().all(|w| (w.1[0] - at).abs() < SAME) && (e.own[0] - at).abs() < SAME
        });
        if is_there {
            return None;
        }
        let like = self.wires.0[own.wire].clone()?;
        let mut points: Vec<Pt> = Vec::new();
        for (side, (entry, turn, degrees)) in ends.iter().enumerate() {
            let sign = if side == 1 { 1.0 } else { -1.0 };
            let aside = entry.own[0] - at;
            let mut some = vec![entry.at];
            if aside.abs() >= SAME / 2.0 {
                let end = turn + aside.abs() / degrees.to_radians().tan();
                if entry.own[1] - end > SAME {
                    some.push(self.frame.back(entry.own[0], sign * end));
                }
                some.push(self.frame.back(at, sign * turn));
            } else {
                // Right in line, whatever was rounded.
                some.push(self.frame.back(at, sign * self.frame.half));
            }
            if side == 1 {
                some.reverse();
            }
            points.extend(some);
        }
        // Between the two sides it goes straight on.
        let is_in_line = |a: Pt, b: Pt, c: Pt| {
            let (p, q) = ((b - a).vec(), (c - b).vec());
            p.dot(q) > 0.0 && p.cross(q).abs() < p.length() * q.length() * 1e-4 && p.cross(q).abs() / (p.length() + q.length()) < 1_000.0
        };
        points.dedup();
        let mut i = 1;
        while i + 1 < points.len() {
            if is_in_line(points[i - 1], points[i], points[i + 1]) { points.remove(i); } else { i += 1 }
        }
        for (arm, (entry, ..)) in own.arms.iter().zip(&ends) {
            arm.way[..=entry.step].iter().for_each(|w| out.0[w.2] = None);
            // What is left of the last one goes on from there: where it was cut, or where something is joined to it.
            let last = arm.way[entry.step].2;
            if let Some(old) = self.wires.0[last].as_ref().filter(|o| o.mid.is_none()) {
                let inner = arm.way[entry.step - 1].0;
                let is_outward = (old.end - old.start).vec().dot((arm.way[entry.step].0 - inner).vec()) > 0.0;
                let outer = if is_outward { old.end } else { old.start };
                if outer != entry.at {
                    out.0.push(Some(old.line(entry.at, outer)));
                }
            }
        }
        out.0.extend(points.windows(2).map(|p| Some(like.line(p[0], p[1]))));
        Some(ends.iter().map(|e| e.0.own[1]).fold(0.0, f64::max))
    }
}

/// How far from the middle of a bend others begin, before it and after it.
fn room(flex: &Flex, bend: usize, frame: &Frame) -> [f64; 2] {
    let mut out = [REACH; 2];
    for other in flex.bends.iter().enumerate().filter(|(i, o)| *i != bend && o.area == flex.bends[bend].area).map(|(_, o)| o) {
        let far: Vec<f64> = other.strip().iter().map(|p| frame.own(*p).y).collect();
        let (low, high) = far.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(*v), h.max(*v)));
        if low > 0.0 {
            out[1] = out[1].min(low - BESIDE);
        } else if high < 0.0 {
            out[0] = out[0].min(-high - BESIDE);
        }
    }
    out
}

/// "A, B and 3 more", if they have names.
fn named(board: &Board, nets: &[NetId]) -> Option<Said> {
    let names: Vec<String> = nets.iter().filter_map(|n| board.nets.get(n.0 as usize).filter(|n| !n.is_empty()).cloned()).collect();
    (!names.is_empty()).then(|| crate::check::listed(&names))
}

/// Moves the tracks over one bend. Gives how far from it they were changed.
fn straighten(work: &mut Work, wires: &mut Wires, old: &[NodeId], flex: &Flex, bend: usize, notes: &mut Vec<Said>) -> Option<f64> {
    let b = &flex.bends[bend];
    let area = &flex.areas[b.area?];
    let frame = Frame::new(b);
    let far = room(flex, bend, &frame);
    let (all, left) = over(work.board, wires, &frame, &area.kept, far);
    for why in [Reason::Fixed, Reason::Joined, Reason::Back] {
        let nets: Vec<NetId> = left.iter().filter(|l| l.1 == why).map(|l| l.0).collect();
        if !nets.is_empty() {
            notes.push(why.told(named(work.board, &nets)));
        }
    }
    if all.is_empty() {
        return None;
    }
    let places = Places::new(work.board);
    let checker = work.rules.on(work.board, &places);
    let apart = all.iter().map(|a| all.iter().map(|b| if a.layer == b.layer { work.apart(&checker, area.kept[a.layer], a, b) } else { 0.0 }).collect()).collect();
    let mates = (0..all.len()).map(|i| mate(&work.rules, &all, i)).collect();
    let shape = cut(&PolySet::from(strip(b.line, b.width)), &area.area);
    let along = shape.rings().flatten().map(|p| frame.own(*p).x);
    let (low, high) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), u| (l.min(u), h.max(u)));
    let used = |f: fn(f64, f64) -> f64, side: f64, start: f64| {
        all.iter().flat_map(|o| o.arms.iter().map(move |a| a.leaves + side * o.width / 2.0)).fold(start, f)
    };
    const FROM_EDGE: f64 = 0.2e6;
    let ends = [used(f64::min, -1.0, low + FROM_EDGE), used(f64::max, 1.0, high - FROM_EDGE)];
    drop(checker);
    drop(places);
    let start = wires.clone();
    let bending = Bending { frame, all, apart, mates, ends, far, wires: &start };
    let mut layers: Vec<usize> = bending.all.iter().map(|o| o.layer).collect();
    layers.sort_unstable();
    layers.dedup();
    let mut says = None;
    let attempt = |work: &mut Work, wires: &mut Wires, says: &mut Option<Said>, layers: &[usize], is_staggered: bool| {
        for skip in [0, 3, 8] {
            let wishes = [Wish::Before, Wish::After, Wish::Between];
            let mut laid: Vec<Laid> = wishes.iter().filter_map(|w| bending.lay(layers, *w, is_staggered, skip)).collect();
            laid.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            for Laid { wires: found, far, .. } in laid {
                // Other layers may have been changed since.
                let mut next = wires.clone();
                for (i, w) in found.0.iter().enumerate() {
                    let was = start.0.get(i).cloned().flatten();
                    if *w != was {
                        if i < start.0.len() { next.0[i] = w.clone() } else { next.0.push(w.clone()) }
                    }
                }
                let looked = work.look(&next, old);
                if looked.is_fine {
                    *wires = next;
                    return Some(far);
                }
                *says = says.take().or(looked.says);
            }
        }
        None
    };
    if let Some(far) = attempt(work, wires, &mut says, &layers, layers.len() > 1) {
        return Some(far);
    }
    if layers.len() > 1 {
        notes.push(say!("There is no room in {} to lay the tracks of all layers beside each other", b.name()));
    }
    let mut furthest: Option<f64> = None;
    for layer in layers {
        match attempt(work, wires, &mut says, &[layer], false) {
            Some(far) => furthest = Some(furthest.unwrap_or(0.0).max(far)),
            None => {
                let what = say!("There is no room to lay the tracks on {} straight over {}", area.kept[layer].name(), b.name());
                notes.push(if bending.line_up(&[layer], Wish::Between, false).is_none() {
                    say!("{what}, as there are too many for its width")
                } else if says.is_none() {
                    say!("{what}, as something is joined to them right beside it")
                } else {
                    what
                });
            }
        }
    }
    if let Some(says) = says {
        notes.push(say!("In the way: {says}"));
    }
    furthest
}

/// The other track of a pair beside this one, and how far their middles are apart.
fn mate(rules: &Rules, all: &[Over], i: usize) -> Option<(usize, f64)> {
    let own = &all[i];
    let pair = rules.pair(own.net)?;
    let other = if pair[0] == own.net { pair[1] } else { pair[0] };
    let lies = |o: &Over| (o.arms[0].leaves + o.arms[1].leaves) / 2.0;
    let found: Vec<usize> = (0..all.len()).filter(|j| all[*j].net == other && all[*j].layer == own.layer).collect();
    let is_alone = all.iter().filter(|o| o.net == own.net && o.layer == own.layer).count() == 1;
    let &[j] = &found[..] else { return None };
    // Only if nothing goes between them.
    let (low, high) = (lies(own).min(lies(&all[j])), lies(own).max(lies(&all[j])));
    let is_between = |o: &Over| o.layer == own.layer && lies(o) > low && lies(o) < high;
    if !is_alone || all.iter().any(is_between) {
        return None;
    }
    // Between the slanted lines, not along the bend.
    let ends = |o: &Over| [o.arms[0].way[0].0, o.arms[0].way.get(1).map_or(o.arms[0].way[0].0, |w| w.0), o.arms[1].way.get(1).map_or(o.arms[0].way[0].0, |w| w.0)];
    let lines = |o: &Over| { let e = ends(o); [Segment { a: e[1], b: e[0] }, Segment { a: e[0], b: e[2] }] };
    let near = lines(own).iter().flat_map(|a| lines(&all[j]).map(|b| a.distance_sq(&b))).min()?;
    Some((j, (near as f64).sqrt()))
}

/// Makes the corners of tracks round that are in a shape.
fn round(work: &mut Work, wires: &mut Wires, old: &[NodeId], shape: &PolySet, kept: &[Layer]) -> usize {
    struct Corner {
        at: Pt,
        wires: [usize; 2],
        /// Half of how far it turns, as a tangent.
        tan: f64,
        room: f64,
        radius: f64,
    }
    let ends = wires.ends();
    let mut corners: Vec<Corner> = Vec::new();
    for ((net, layer, at), all) in &ends {
        let &[a, b] = &all[..] else { continue };
        if !kept.contains(layer) || !shape.contains(*at) || a == b {
            continue;
        }
        let (Some(p), Some(q)) = (&wires.0[a], &wires.0[b]) else { continue };
        if p.is_fixed || q.is_fixed || p.mid.is_some() || q.mid.is_some() || p.width != q.width {
            continue;
        }
        let away = |w: &Wire| ((if w.start == *at { w.end } else { w.start }) - *at).vec();
        let (u, v) = (away(p), away(q));
        let (u, v) = (u.scaled(1.0 / u.length().max(1.0)), v.scaled(1.0 / v.length().max(1.0)));
        // Straight on is no corner, and nothing makes a hairpin round.
        let turn = std::f64::consts::PI - u.cross(v).atan2(u.dot(v)).abs();
        if !(0.05..3.0).contains(&turn) {
            continue;
        }
        let path = Path { points: vec![(at.vec() + u.scaled(RADIUS.min(away(p).length()))).round(), *at, (at.vec() + v.scaled(RADIUS.min(away(q).length()))).round()], wires: vec![a, b] };
        let reach = |to: Pt| at.distance(to);
        let near = joined(work.board, wires, &path, *net, *layer, p.width).into_iter().map(|j| reach(j.1)).fold(f64::INFINITY, f64::min);
        if near < SAME {
            continue;
        }
        corners.push(Corner { at: *at, wires: [a, b], tan: (turn / 2.0).tan(), room: near.min(away(p).length()).min(away(q).length()), radius: RADIUS });
    }
    corners.sort_by_key(|c| (c.wires, c.at.x, c.at.y));
    // Two corners share what is between them.
    let mut count: HashMap<usize, usize> = HashMap::new();
    corners.iter().flat_map(|c| c.wires).for_each(|w| *count.entry(w).or_default() += 1);
    let long = |w: usize| wires.0[w].as_ref().map_or(0.0, |w| w.start.distance(w.end));
    for c in &mut corners {
        for w in c.wires {
            c.room = c.room.min(if count[&w] > 1 { long(w) / 2.0 } else { long(w) });
        }
        c.radius = c.radius.min(c.room / c.tan);
    }
    for _ in 0..8 {
        let mut next = wires.clone();
        let of_wires = next.0.len();
        let mut of: HashMap<usize, usize> = HashMap::new();
        for (n, c) in corners.iter().enumerate().filter(|(_, c)| c.radius >= LEAST_RADIUS) {
            let mut touch = [c.at; 2];
            for (side, w) in c.wires.into_iter().enumerate() {
                let Some(old) = next.0[w].clone() else { continue };
                let other = if old.start == c.at { old.end } else { old.start };
                let way = (other - c.at).vec();
                let to = (c.at.vec() + way.scaled((c.radius * c.tan / way.length().max(1.0)).min(1.0))).round();
                touch[side] = to;
                next.0[w] = Some(if old.start == c.at { old.line(to, other) } else { old.line(other, to) });
            }
            // The middle lies on the line that halves the corner.
            let chord = (touch[0].vec() + touch[1].vec()).scaled(0.5);
            let inward = chord - c.at.vec();
            let far = c.radius * ((1.0 + c.tan * c.tan).sqrt() - 1.0);
            let mid = (c.at.vec() + inward.scaled(far / inward.length().max(1.0))).round();
            let Some(like) = wires.0[c.wires[0]].as_ref() else { continue };
            of.insert(next.0.len(), n);
            next.0.push(Some(Wire { mid: Some(mid), ..like.line(touch[0], touch[1]) }));
        }
        // Nothing is left between two corners that touch.
        for n in 0..of_wires {
            let Some(w) = next.0[n].clone().filter(|w| w.mid.is_none() && w.node.is_none() && w.start.distance(w.end) < 10.0) else { continue };
            next.0[n] = None;
            for arc in next.0[of_wires..].iter_mut().flatten().filter(|a| (a.net, a.layer) == (w.net, w.layer)) {
                for end in [&mut arc.start, &mut arc.end].into_iter().filter(|e| **e == w.end) {
                    *end = w.start;
                }
            }
        }
        let looked = work.look(&next, old);
        if looked.is_fine {
            *wires = next;
            return of.len();
        }
        let bad: HashSet<usize> = looked.bad.iter().flat_map(|w| {
            let by_wire = corners.iter().enumerate().filter(|(_, c)| c.wires.contains(w)).map(|(n, _)| n);
            by_wire.chain(of.get(w).copied()).collect::<Vec<_>>()
        }).collect();
        if bad.is_empty() {
            return 0;
        }
        bad.into_iter().for_each(|n| corners[n].radius /= 2.5);
    }
    0
}

/// Lays the tracks over some bends straight across and beside each other, and makes them round around these bends and in
/// some of the flexible parts. Both by their places in [`Flex`].
pub fn lay_tracks(board: &Board, bends: &[usize], areas: &[usize]) -> Result<Plan, Said> {
    let flex = Flex::of(board);
    let mut wires = Wires::of(board);
    let kept: HashSet<Layer> = flex.areas.iter().flat_map(|a| a.kept.iter().copied()).collect();
    let old: Vec<NodeId> = wires.iter().filter(|(_, w)| kept.contains(&w.layer) && !w.is_fixed).filter_map(|(_, w)| w.node).collect();
    if old.is_empty() {
        return Err(say!("No tracks are there that could be moved"));
    }
    let first = wires.clone();
    let mut notes = Vec::new();
    // Only what is near can change, and the fewer they are the faster it is checked.
    let mut near = flex.board.bounds();
    let shapes = bends.iter().filter_map(|b| flex.bends.get(*b)).map(|b| PolySet::from(strip(b.line, b.width + 2 * (REACH as Nm))).bounds());
    let shapes = shapes.chain(areas.iter().filter_map(|a| flex.areas.get(*a)).map(|a| a.area.bounds()));
    if let Some(all) = shapes.reduce(|a, b| a.union(b)) {
        near = all.grown(MM);
    }
    let is_near: HashSet<NodeId> = board.tracks.iter().filter(|t| near.touches(&ecad_geom::Rect::of([t.start, t.end]))).map(|t| t.node).collect();
    let moving: Vec<NodeId> = old.iter().copied().filter(|n| is_near.contains(n)).collect();
    for w in wires.0.iter_mut().flatten() {
        w.is_fixed |= w.node.is_none_or(|n| !is_near.contains(&n));
    }
    let mut work = Work::new(board, &moving);
    let mut round_in: Vec<(PolySet, &Area)> = Vec::new();
    for &b in bends {
        let Some(bend) = flex.bends.get(b) else { continue };
        let Some(area) = bend.area.map(|a| &flex.areas[a]) else { continue };
        let far = straighten(&mut work, &mut wires, &moving, &flex, b, &mut notes);
        let far = far.unwrap_or(0.0).max(f64::from(bend.width) / 2.0 + AROUND);
        round_in.push((PolySet::from(strip(bend.line, (far * 2.0) as Nm + MM / 5)), area));
    }
    round_in.extend(areas.iter().filter_map(|a| flex.areas.get(*a)).map(|a| (a.area.clone(), a)));
    for (shape, area) in &round_in {
        round(&mut work, &mut wires, &moving, shape, &area.kept);
    }
    let is_changed = |(a, b): (&Option<Wire>, &Option<Wire>)| a.as_ref().map(|w| w.node) != b.as_ref().map(|w| w.node);
    if first.0.len() == wires.0.len() && !first.0.iter().zip(&wires.0).any(is_changed) {
        return Err(if notes.is_empty() { say!("The tracks there are laid well already") } else { Said::join(notes, ". ") });
    }
    let kept: HashSet<NodeId> = wires.iter().filter_map(|(_, w)| w.node).collect();
    let mut steps: Vec<Step> = moving.iter().filter(|n| !kept.contains(n)).map(|n| Step::Remove(*n)).collect();
    let name = |net: NetId| board.nets.get(net.0 as usize).cloned().unwrap_or_default();
    steps.extend(wires.iter().filter(|(_, w)| w.node.is_none()).map(|(_, w)| Step::Track(Box::new(w.clone()), name(w.net))));
    Ok(Plan { label: word!("Tracks where the board bends"), stack: None, notes, steps })
}

impl Flex {
    /// Whether tracks go over a bend.
    pub fn has_tracks_over(&self, board: &Board, bend: &Bend) -> bool {
        bend.area.is_some_and(|a| is_any_in(board, &cut(&PolySet::from(bend.strip()), &self.areas[a].area), &self.areas[a].kept))
    }

    /// Whether tracks go through a flexible part.
    pub fn has_tracks_in(&self, board: &Board, area: &Area) -> bool {
        is_any_in(board, &area.area, &area.kept)
    }
}

fn is_any_in(board: &Board, shape: &PolySet, kept: &[Layer]) -> bool {
    let bounds = shape.bounds();
    let is_in = |t: &Track| ecad_geom::Rect::of([t.start, t.end]).touches(&bounds) && shape.distance_sq(&Segment { a: t.start, b: t.end }) == 0;
    board.tracks.iter().any(|t| kept.contains(&t.layer) && is_in(t))
}

/// The same after tracks were laid by the program, over each bend where all that don't lie well are of these nets. It
/// becomes part of the last change. Tells whether it changed anything.
pub fn lay_new(board: &mut Board, new: &HashSet<NetId>) -> Result<bool, EditError> {
    let is_new = |n: &NodeId| board.tracks.iter().any(|t| t.node == *n && new.contains(&t.net));
    let found = crate::check(board);
    let bend = |f: &crate::Fault| match f.repair {
        Some(crate::Repair::Tracks(i)) => Some((i, f.nodes.iter().all(is_new))),
        _ => None,
    };
    let all: Vec<(usize, bool)> = found.iter().filter_map(bend).collect();
    let mut bends: Vec<usize> = all.iter().filter(|(i, _)| all.iter().all(|(j, is_new)| i != j || *is_new)).map(|(i, _)| *i).collect();
    bends.dedup();
    if bends.is_empty() {
        return Ok(false);
    }
    // What finds no room is found again when the board is checked, with its reasons.
    let Ok(plan) = lay_tracks(board, &bends, &[]) else { return Ok(false) };
    board.edit_along(plan.label, |e| plan.apply(e))?;
    Ok(true)
}
