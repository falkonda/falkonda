//! What a person would call each thing: by what it is, and by where it sits among its kind.

use crate::geom::{Piece, area, inside, round};
use crate::model::{Entity, EntityId, PointId, Sketch};
use ecad_say::{Said, say, word};
use kern_math::{Point2, Vec2};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::FRAC_PI_4;

/// Names for everything in a sketch as it stands. Without a capital and without `the`.
#[derive(Clone, Debug, Default)]
pub struct Names {
    word: HashMap<EntityId, Said>,
    /// Sides and corners without the shape they belong to, where the name says that too.
    part: HashMap<EntityId, Said>,
    /// Names of places, by the first of all points that are held there.
    spot: HashMap<u32, Said>,
    /// Of what such a place is the centre, where its name says so.
    hub: HashMap<u32, EntityId>,
    root: Vec<u32>,
    pub(crate) rows: Vec<Row>,
    /// Which row a line or an arc belongs to.
    pub(crate) row: HashMap<EntityId, usize>,
}

/// Lines and arcs that run on from end to end, and what their shape is called if they close.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub ids: Vec<EntityId>,
    segs: Vec<Piece>,
    pub closed: bool,
    /// Middle and diagonal of the box around it.
    pub mid: Point2,
    pub size: f64,
    pub kind: &'static str,
    pub name: Said,
    /// 1 if what is outside is to the right, else -1.
    out: f64,
}

impl Names {
    /// `rectangle`, `left hole`, `top side of the slot`, `X axis`.
    pub fn of(&self, id: EntityId) -> Said { match id { EntityId::X => say!("X axis"), EntityId::Y => say!("Y axis"), _ => self.word.get(&id).cloned().unwrap_or(say!("line")) } }
    /// The same without the shape it is a part of: `top side`.
    pub(crate) fn part(&self, id: EntityId) -> Said { self.part.get(&id).cloned().unwrap_or_else(|| self.of(id)) }
    /// `top right corner`, `centre of the hole`, `origin`.
    pub fn at(&self, p: PointId) -> Said { if p == PointId::ORIGIN { say!("origin") } else { self.root.get(p.0 as usize).and_then(|r| self.spot.get(r)).cloned().unwrap_or(say!("point")) } }
    /// The same, but a centre is called like the thing it is the centre of.
    pub fn brief(&self, p: PointId) -> Said { self.root.get(p.0 as usize).filter(|_| p != PointId::ORIGIN).and_then(|r| self.hub.get(r)).map_or_else(|| self.at(p), |e| self.of(*e)) }
}

/// The word for a direction.
pub(crate) fn toward(v: Vec2) -> Said {
    const SIDES: [Said; 8] = [say!("right", as "place"), say!("top right", as "place"), say!("top", as "place"), say!("top left", as "place"), say!("left", as "place"), say!("bottom left", as "place"), say!("bottom", as "place"), say!("bottom right", as "place")];
    SIDES[(round(v.y.atan2(v.x) / FRAC_PI_4) as i64).rem_euclid(8) as usize].clone()
}

/// The thing that is number `i` among others of its kind, and where it sits: only its name when it is alone, left or right of two, a
/// corner of the field of more.
fn among(all: &[Point2], i: usize, thing: &Said) -> Said {
    let Some(&first) = all.first().filter(|_| all.len() > 1) else { return thing.clone() };
    let (lo, hi) = all.iter().fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let (w, h, u, v) = (hi.x - lo.x, hi.y - lo.y, all[i].x - lo.x, all[i].y - lo.y);
    let third = |t: f64, l: f64| if t < l * 0.3 { -1 } else if t > l * 0.7 { 1 } else { 0 };
    let (up, right) = if all.len() == 2 { if w >= h { (0, if u > w / 2.0 { 1 } else { -1 }) } else { (if v > h / 2.0 { 1 } else { -1 }, 0) } }
        else { (if h > 0.2 * w { third(v, h) } else { 0 }, if w > 0.2 * h { third(u, w) } else { 0 }) };
    match (up, right) {
        (1, 1) => say!("top right {thing}"), (1, 0) => say!("top {thing}"), (1, _) => say!("top left {thing}"),
        (0, 1) => say!("right {thing}"), (0, 0) => say!("middle {thing}"), (0, _) => say!("left {thing}"),
        (_, 1) => say!("bottom right {thing}"), (_, 0) => say!("bottom {thing}"), _ => say!("bottom left {thing}"),
    }
}

/// What is to get a name of one kind.
enum Of { Row(usize), Thing(EntityId), Dot(EntityId, u32) }

impl Sketch {
    /// Names for everything drawn and for every point.
    pub fn names(&self) -> Names {
        let mut n = Names { word: HashMap::new(), part: HashMap::new(), spot: HashMap::new(), hub: HashMap::new(), root: self.roots(), rows: vec![], row: HashMap::new() };
        let node = self.rows_of(&mut n);
        self.shapes(&mut n);

        // everything of one kind, told apart by where it is
        let mut kinds: BTreeMap<Said, Vec<(Point2, Of)>> = BTreeMap::new();
        let mut file = |kind: Said, at: Point2, of: Of| kinds.entry(kind).or_default().push((at, of));
        let middle = |e: EntityId| self.piece(e).map_or(Point2::ZERO, |g| g.at(0.5).0);
        for (i, r) in n.rows.iter().enumerate() {
            if r.closed { file(Said::known(r.kind), r.mid, Of::Row(i)); }
        }
        for e in &self.ents {
            let word = || Said::known(e.what.word());
            match e.what {
                Entity::Circle { c, .. } if !e.help => {
                    let hole = n.rows.iter().any(|r| r.closed && inside(r.segs.iter(), self.pt(c)));
                    file(if hole { say!("hole") } else { say!("circle") }, self.pt(c), Of::Thing(e.id));
                }
                Entity::Ellipse { ends: None, .. } | Entity::Spline(_) | Entity::Beside(_) if e.what.ends().is_none() && !e.help => {
                    let mid = self.piece_of(&e.what).map_or(Point2::ZERO, |g| { let (lo, hi) = g.bounds(); lo.lerp(hi, 0.5) });
                    let hole = n.rows.iter().any(|r| r.closed && inside(r.segs.iter(), mid));
                    file(if hole { say!("hole") } else { word() }, mid, Of::Thing(e.id));
                }
                Entity::Circle { c, .. } => file(say!("help circle"), self.pt(c), Of::Thing(e.id)),
                Entity::Line { .. } | Entity::Arc { .. } | Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_) => if e.help || !n.rows[n.row[&e.id]].closed { file(if e.help { say!("help {}", word()) } else { word() }, middle(e.id), Of::Thing(e.id)); },
                Entity::Dot { p } if !e.help => file(say!("point"), self.pt(p), Of::Dot(e.id, n.root[p.0 as usize])),
                _ => {}
            }
            n.word.insert(e.id, word());
        }
        for (kind, l) in kinds {
            let all: Vec<Point2> = l.iter().map(|o| o.0).collect();
            for (i, (_, of)) in l.into_iter().enumerate() {
                let name = among(&all, i, &kind);
                match of {
                    Of::Row(r) => n.rows[r].name = name,
                    Of::Thing(e) => { n.word.insert(e, name); }
                    Of::Dot(e, p) => { n.spot.insert(p, name.clone()); n.word.insert(e, name); }
                }
            }
        }
        self.sides(&mut n);
        self.open_ends(&mut n, &node);
        for e in &self.ents {
            let Some(c) = e.what.centre().map(|c| n.root[c.0 as usize]) else { continue };
            if !n.spot.contains_key(&c) { n.spot.insert(c, say!("centre of the {}", n.of(e.id))); n.hub.insert(c, e.id); }
        }
        n
    }

    /// The name of a drawn thing or an axis, with a capital.
    pub fn label(&self, id: EntityId) -> Said { self.names().of(id).large() }
    /// The name of a point, with a capital.
    pub fn label_point(&self, p: PointId) -> Said { self.names().at(p).large() }

    /// Follows lines and arcs from end to end. Gives what comes to each place.
    fn rows_of(&self, n: &mut Names) -> HashMap<u32, Vec<usize>> {
        let ends = |i: usize| self.ents[i].what.ends().filter(|_| !self.ents[i].help).map(|l| l.map(|p| n.root[p.0 as usize]));
        let mut node: HashMap<u32, Vec<usize>> = HashMap::new();
        for i in 0..self.ents.len() { for p in ends(i).into_iter().flatten() { node.entry(p).or_default().push(i); } }
        // what goes on where thing `i` comes to `p`, if it is clear what that is
        let next = |i: usize, p: u32| match node[&p][..] { [a, b] if a != b => Some(if a == i { b } else { a }), _ => None };
        for first in 0..self.ents.len() {
            let Some([start, end]) = ends(first) else { continue };
            if n.row.contains_key(&self.ents[first].id) { continue; }
            let mut r = Row { ids: vec![], segs: vec![], closed: false, mid: Point2::ZERO, size: 0.0, kind: word!("shape"), name: Said::default(), out: 1.0 };
            let at = n.rows.len();
            let take = |row: &mut HashMap<EntityId, usize>, r: &mut Row, i: usize, back: bool| {
                let id = self.ents[i].id;
                row.insert(id, at);
                r.ids.push(id);
                if let Some(g) = self.piece(id) { r.segs.push(if back { g.flip() } else { g }); }
            };
            take(&mut n.row, &mut r, first, false);
            // on from its end, and if that does not close also on from its beginning
            for mut p in [end, start] {
                let mut i = first;
                while let Some(j) = next(i, p) {
                    if j == first { r.closed = r.ids.len() > 1; break; }
                    let (Some([a, b]), false) = (ends(j), n.row.contains_key(&self.ents[j].id)) else { break };
                    let back = a != p;
                    take(&mut n.row, &mut r, j, back);
                    (i, p) = (j, if back { a } else { b });
                }
                if r.closed { break; }
            }
            let (mut lo, mut hi) = (Point2::new(f64::INFINITY, f64::INFINITY), Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
            for p in r.segs.iter().flat_map(|g| [0.0, 0.5, 1.0].map(|t| g.at(t).0)) { (lo, hi) = (lo.min(p), hi.max(p)); }
            (r.mid, r.size) = (lo.lerp(hi, 0.5), lo.dist(hi));
            n.rows.push(r);
        }
        node
    }

    /// Says what shape each closed row has. The biggest is the outline if others are in it.
    fn shapes(&self, n: &mut Names) {
        for r in n.rows.iter_mut().filter(|r| r.closed) { (r.kind, r.out) = (shape(&r.segs), if area(r.segs.iter()) > 0.0 { 1.0 } else { -1.0 }); }
        let closed = (0..n.rows.len()).filter(|&i| n.rows[i].closed);
        let Some(big) = closed.reduce(|a, b| if n.rows[b].size > n.rows[a].size { b } else { a }) else { return };
        let r = &n.rows[big];
        let holds = |p: Point2| inside(r.segs.iter(), p);
        let outline = r.kind == "shape" || n.rows.iter().enumerate().any(|(i, o)| i != big && o.closed && holds(o.mid))
            || self.ents.iter().any(|e| !e.help && matches!(e.what, Entity::Circle { c, .. } if holds(self.pt(c))));
        if outline { n.rows[big].kind = word!("outline"); }
    }

    /// Sides, rounds and corners of closed shapes, by the way they face.
    fn sides(&self, n: &mut Names) {
        let closed = n.rows.iter().filter(|r| r.closed).count();
        for r in n.rows.iter().filter(|r| r.closed) {
            let of = if closed < 2 || r.kind == "outline" { None } else { Some(r.name.clone()) };
            let (s, k) = (&r.segs, r.segs.len());
            let face = |g: &Piece, t: f64| g.at(t).1.perp() * -r.out;
            let soft = |a: &Piece, b: &Piece| a.at(1.0).1.dot(b.at(0.0).1) > 0.9999;
            let mut said: Vec<(Said, Vec<(EntityId, f64)>)> = vec![];
            for (i, g) in s.iter().enumerate() {
                let (f, before, after) = (face(g, 0.5), &s[(i + k - 1) % k], &s[(i + 1) % k]);
                let round = !g.is_line() && !g.is_free() && before.is_line() && after.is_line() && soft(before, g) && soft(g, after) && r.kind != "slot";
                let place = toward(if round && g.bend(0.5) * r.out < 0.0 { -f } else { f });
                let name = if g.is_line() { say!("{place} side") } else if round { say!("{place} round") } else if r.kind == "slot" { say!("{place} end") } else if g.is_free() { say!("{place} curve") } else { say!("{place} arc") };
                let one = (r.ids[i], g.at(0.5).0.dot(f));
                match said.iter_mut().find(|o| o.0 == name) { Some(o) => o.1.push(one), None => said.push((name, vec![one])) }
            }
            for (name, mut l) in said { // of two that face the same way one is further in
                l.sort_by(|a, b| b.1.total_cmp(&a.1));
                for (i, &(id, out)) in l.iter().enumerate() {
                    let part = if i > 0 && l.len() == 2 && l[0].1 - out > 0.02 * r.size { say!("inner {name}") } else { name.clone() };
                    n.word.insert(id, match &of { Some(shape) => say!("{part} of the {shape}"), None => part.clone() });
                    if of.is_some() { n.part.insert(id, part); }
                }
            }
            for (i, g) in s.iter().enumerate() {
                let Some([a, b]) = self.entity(r.ids[i]).and_then(|e| e.ends()) else { continue };
                let (v, end) = (face(g, 1.0) + face(&s[(i + 1) % k], 0.0), g.end());
                let p = if self.pt(a).dist(end) < self.pt(b).dist(end) { a } else { b };
                let way = toward(if v.x.abs() + v.y.abs() > 1e-3 { v } else { end - r.mid });
                n.spot.insert(n.root[p.0 as usize], match &of { Some(shape) => say!("{way} corner of the {shape}"), None => say!("{way} corner") });
            }
        }
    }

    /// Corners and ends of rows that do not close.
    fn open_ends(&self, n: &mut Names, node: &HashMap<u32, Vec<usize>>) {
        let open: Vec<EntityId> = n.rows.iter().filter(|r| !r.closed).flat_map(|r| r.ids.iter().copied()).collect();
        for &id in &open {
            let Some([a, b]) = self.entity(id).and_then(|e| e.ends()) else { continue };
            for (p, q) in [(a, b), (b, a)] {
                let r = n.root[p.0 as usize];
                if n.spot.contains_key(&r) { continue; }
                let v = self.pt(p) - self.pt(q);
                let way = if v.y.abs() < 1.5 * v.x.abs() { Vec2::new(v.x, 0.0) } else { Vec2::new(0.0, v.y) };
                let name = if node[&r].len() > 1 { say!("corner") } else if open.len() > 1 { say!("{} end of the {}", toward(way), n.of(id)) } else { say!("{} end", toward(way)) };
                n.spot.insert(r, name);
            }
        }
    }
}

/// What a closed row of pieces is called.
fn shape(s: &[Piece]) -> &'static str {
    if s.iter().any(Piece::is_free) { return word!("shape"); }
    let same = |v: &[f64], t: f64| v.iter().all(|x| (x - v[0]).abs() < t * v[0].abs());
    let lines: Vec<&Piece> = s.iter().filter(|g| g.is_line()).collect();
    let radii: Vec<f64> = s.iter().filter_map(|g| match *g { Piece::Arc { r, .. } => Some(r), _ => None }).collect();
    let n = lines.len();
    let turn: Vec<f64> = (0..n).map(|i| lines[i].at(0.0).1.dot(lines[(i + 1) % n].at(0.0).1)).collect();
    let by_turns = s.windows(2).all(|w| w[0].is_line() != w[1].is_line());
    if s.len() == 4 && n == 2 && by_turns && same(&radii, 1e-4) && (turn[0].abs() - 1.0).abs() < 1e-6 { return word!("slot"); }
    if radii.len() > n { return word!("shape"); }
    match n {
        3 => word!("triangle"),
        4 if turn.iter().all(|c| c.abs() < 1e-4) => word!("rectangle"),
        5.. if same(&lines.iter().map(|g| g.length()).collect::<Vec<_>>(), 1e-4) && same(&turn, 1e-3) => match n { 5 => word!("pentagon"), 6 => word!("hexagon"), 8 => word!("octagon"), _ => word!("polygon") },
        _ => word!("shape"),
    }
}
