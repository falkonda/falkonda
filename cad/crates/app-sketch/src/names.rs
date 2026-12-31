//! What a person would call each thing: by what it is, and by where it sits among its kind.

use crate::geom::{Piece, area, inside, round};
use crate::model::{Entity, EntityId, PointId, Sketch};
use crate::words::cap;
use kern_math::{Point2, Vec2};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::FRAC_PI_4;

/// Names for everything in a sketch as it stands. Without a capital and without `the`.
#[derive(Clone, Debug, Default)]
pub struct Names {
    word: HashMap<EntityId, String>,
    /// Names of places, by the first of all points that are held there.
    spot: HashMap<u32, String>,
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
    pub name: String,
    /// 1 if what is outside is to the right, else -1.
    out: f64,
}

impl Names {
    /// `rectangle`, `left hole`, `top side of the slot`, `X axis`.
    pub fn of(&self, id: EntityId) -> &str { match id { EntityId::X => "X axis", EntityId::Y => "Y axis", _ => self.word.get(&id).map_or("line", String::as_str) } }
    /// `top right corner`, `centre of the hole`, `origin`.
    pub fn at(&self, p: PointId) -> &str { if p == PointId::ORIGIN { "origin" } else { self.root.get(p.0 as usize).and_then(|r| self.spot.get(r)).map_or("point", String::as_str) } }
}

/// The word for a direction.
pub(crate) fn toward(v: Vec2) -> &'static str {
    const SIDES: [&str; 8] = ["right", "top right", "top", "top left", "left", "bottom left", "bottom", "bottom right"];
    SIDES[(round(v.y.atan2(v.x) / FRAC_PI_4) as i64).rem_euclid(8) as usize]
}

/// Where number `i` sits among others of its kind: nothing when it is alone, left or right of two, a corner of the field of more.
fn among(all: &[Point2], i: usize) -> String {
    let Some(&first) = all.first().filter(|_| all.len() > 1) else { return String::new() };
    let (lo, hi) = all.iter().fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let (w, h, u, v) = (hi.x - lo.x, hi.y - lo.y, all[i].x - lo.x, all[i].y - lo.y);
    if all.len() == 2 { return if w >= h { if u > w / 2.0 { "right " } else { "left " } } else if v > h / 2.0 { "top " } else { "bottom " }.into(); }
    let third = |t: f64, l: f64, low: &'static str, high: &'static str| if t < l * 0.3 { low } else if t > l * 0.7 { high } else { "" };
    let (a, b) = (if h > 0.2 * w { third(v, h, "bottom ", "top ") } else { "" }, if w > 0.2 * h { third(u, w, "left ", "right ") } else { "" });
    if a.is_empty() && b.is_empty() { "middle ".into() } else { format!("{a}{b}") }
}

/// What is to get a name of one kind.
enum Of { Row(usize), Thing(EntityId), Dot(EntityId, u32) }

impl Sketch {
    /// Names for everything drawn and for every point.
    pub fn names(&self) -> Names {
        let mut n = Names { word: HashMap::new(), spot: HashMap::new(), root: self.roots(), rows: vec![], row: HashMap::new() };
        let node = self.rows_of(&mut n);
        self.shapes(&mut n);

        // everything of one kind, told apart by where it is
        let mut kinds: BTreeMap<String, Vec<(Point2, Of)>> = BTreeMap::new();
        let mut file = |kind: &str, at: Point2, of: Of| kinds.entry(kind.into()).or_default().push((at, of));
        let middle = |e: EntityId| self.piece(e).map_or(Point2::ZERO, |g| g.at(0.5).0);
        for (i, r) in n.rows.iter().enumerate() {
            if r.closed { file(r.kind, r.mid, Of::Row(i)); }
        }
        for e in &self.ents {
            let help = if e.help { "help " } else { "" };
            match e.what {
                Entity::Circle { c, .. } if !e.help => {
                    let hole = n.rows.iter().any(|r| r.closed && inside(r.segs.iter(), self.pt(c)));
                    file(if hole { "hole" } else { "circle" }, self.pt(c), Of::Thing(e.id));
                }
                Entity::Ellipse { ends: None, .. } | Entity::Spline(_) | Entity::Beside(_) if e.what.ends().is_none() && !e.help => {
                    let mid = self.piece_of(&e.what).map_or(Point2::ZERO, |g| { let (lo, hi) = g.bounds(); lo.lerp(hi, 0.5) });
                    let hole = n.rows.iter().any(|r| r.closed && inside(r.segs.iter(), mid));
                    file(if hole { "hole" } else { e.what.word() }, mid, Of::Thing(e.id));
                }
                Entity::Circle { c, .. } => file("help circle", self.pt(c), Of::Thing(e.id)),
                Entity::Line { .. } | Entity::Arc { .. } | Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_) => if e.help || !n.rows[n.row[&e.id]].closed { file(&format!("{help}{}", e.what.word()), middle(e.id), Of::Thing(e.id)); },
                Entity::Dot { p } if !e.help => file("point", self.pt(p), Of::Dot(e.id, n.root[p.0 as usize])),
                _ => {}
            }
            n.word.insert(e.id, e.what.word().into());
        }
        for (kind, l) in kinds {
            let all: Vec<Point2> = l.iter().map(|o| o.0).collect();
            for (i, (_, of)) in l.into_iter().enumerate() {
                let name = among(&all, i) + &kind;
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
            if !n.spot.contains_key(&c) { let name = format!("centre of the {}", n.of(e.id)); n.spot.insert(c, name); }
        }
        n
    }

    /// The name of a drawn thing or an axis, with a capital.
    pub fn label(&self, id: EntityId) -> String { cap(self.names().of(id)) }
    /// The name of a point, with a capital.
    pub fn label_point(&self, p: PointId) -> String { cap(self.names().at(p)) }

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
            let mut r = Row { ids: vec![], segs: vec![], closed: false, mid: Point2::ZERO, size: 0.0, kind: "shape", name: String::new(), out: 1.0 };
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
        if outline { n.rows[big].kind = "outline"; }
    }

    /// Sides, rounds and corners of closed shapes, by the way they face.
    fn sides(&self, n: &mut Names) {
        let closed = n.rows.iter().filter(|r| r.closed).count();
        for r in n.rows.iter().filter(|r| r.closed) {
            let tail = if closed < 2 || r.kind == "outline" { String::new() } else { format!(" of the {}", r.name) };
            let (s, k) = (&r.segs, r.segs.len());
            let face = |g: &Piece, t: f64| g.at(t).1.perp() * -r.out;
            let soft = |a: &Piece, b: &Piece| a.at(1.0).1.dot(b.at(0.0).1) > 0.9999;
            let mut said: Vec<(String, Vec<(EntityId, f64)>)> = vec![];
            for (i, g) in s.iter().enumerate() {
                let (f, before, after) = (face(g, 0.5), &s[(i + k - 1) % k], &s[(i + 1) % k]);
                let round = !g.is_line() && !g.is_free() && before.is_line() && after.is_line() && soft(before, g) && soft(g, after) && r.kind != "slot";
                let name = toward(if round && g.bend(0.5) * r.out < 0.0 { -f } else { f }).to_string() + if g.is_line() { " side" } else if round { " round" } else if r.kind == "slot" { " end" } else if g.is_free() { " curve" } else { " arc" };
                let one = (r.ids[i], g.at(0.5).0.dot(f));
                match said.iter_mut().find(|o| o.0 == name) { Some(o) => o.1.push(one), None => said.push((name, vec![one])) }
            }
            for (name, mut l) in said { // of two that face the same way one is further in
                l.sort_by(|a, b| b.1.total_cmp(&a.1));
                for (i, &(id, out)) in l.iter().enumerate() {
                    let inner = if i > 0 && l.len() == 2 && l[0].1 - out > 0.02 * r.size { "inner " } else { "" };
                    n.word.insert(id, format!("{inner}{name}{tail}"));
                }
            }
            for (i, g) in s.iter().enumerate() {
                let Some([a, b]) = self.entity(r.ids[i]).and_then(|e| e.ends()) else { continue };
                let (v, end) = (face(g, 1.0) + face(&s[(i + 1) % k], 0.0), g.end());
                let p = if self.pt(a).dist(end) < self.pt(b).dist(end) { a } else { b };
                let way = toward(if v.x.abs() + v.y.abs() > 1e-3 { v } else { end - r.mid });
                n.spot.insert(n.root[p.0 as usize], format!("{way} corner{tail}"));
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
                let name = if node[&r].len() > 1 { "corner".into() } else if open.len() > 1 { format!("{} end of the {}", toward(way), n.of(id)) } else { format!("{} end", toward(way)) };
                n.spot.insert(r, name);
            }
        }
    }
}

/// What a closed row of pieces is called.
fn shape(s: &[Piece]) -> &'static str {
    if s.iter().any(Piece::is_free) { return "shape"; }
    let same = |v: &[f64], t: f64| v.iter().all(|x| (x - v[0]).abs() < t * v[0].abs());
    let lines: Vec<&Piece> = s.iter().filter(|g| g.is_line()).collect();
    let radii: Vec<f64> = s.iter().filter_map(|g| match *g { Piece::Arc { r, .. } => Some(r), _ => None }).collect();
    let n = lines.len();
    let turn: Vec<f64> = (0..n).map(|i| lines[i].at(0.0).1.dot(lines[(i + 1) % n].at(0.0).1)).collect();
    let by_turns = s.windows(2).all(|w| w[0].is_line() != w[1].is_line());
    if s.len() == 4 && n == 2 && by_turns && same(&radii, 1e-4) && (turn[0].abs() - 1.0).abs() < 1e-6 { return "slot"; }
    if radii.len() > n { return "shape"; }
    match n {
        3 => "triangle",
        4 if turn.iter().all(|c| c.abs() < 1e-4) => "rectangle",
        5.. if same(&lines.iter().map(|g| g.length()).collect::<Vec<_>>(), 1e-4) && same(&turn, 1e-3) => match n { 5 => "pentagon", 6 => "hexagon", 8 => "octagon", _ => "polygon" },
        _ => "shape",
    }
}
