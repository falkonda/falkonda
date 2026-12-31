//! Closed areas: what the drawn lines, arcs and curves go round, and where an outline is still open.
//!
//! All of them cut each other into edges between nodes; helper lines stay out. Every edge is walked both ways, and always
//! taking the next one to the left at a node goes round each closed area once.

use crate::geom::{Free, Piece, area, crossings, inside, level, meets, rank};
use crate::model::{Entity, EntityId, PointId, Sketch};
use kern_math::{Point2, Vec2};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt;

/// One piece of an outline and what it was drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub piece: Piece,
    pub from: EntityId,
    /// Others that lie in the same place, and those it runs on into where areas were merged.
    pub also: Vec<EntityId>,
}

/// A closed row of pieces. Each begins exactly where the one before it ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub sides: Vec<Side>,
    /// More than zero when it runs counter-clockwise, below zero when it runs clockwise.
    pub area: f64,
}

/// A closed area. It is to the left of every piece of its outline and its holes.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// Counter-clockwise.
    pub outline: Outline,
    /// Clockwise.
    pub holes: Vec<Outline>,
    /// Without the holes.
    pub area: f64,
    /// Everything that bounds it, the oldest first. This is what an area is known by when the sketch has changed.
    pub ents: Vec<EntityId>,
}

/// A place where an outline is still open. Reads `The outline is open here.`
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    /// The end that meets nothing.
    pub end: PointId,
    /// The end it should meet. `None` when a line or a circle would be met somewhere on its way.
    pub other: Option<PointId>,
    /// Where the end is, and where it should be.
    pub a: Point2,
    pub b: Point2,
    /// How far these two are apart.
    pub width: f64,
    /// What is drawn there.
    pub ents: Vec<EntityId>,
}

impl fmt::Display for Gap { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("The outline is open here.") } }

/// The closed areas of a sketch, and its open places.
#[derive(Clone, Debug)]
pub struct Regions {
    /// The largest first.
    pub list: Vec<Region>,
    /// The narrowest first.
    pub gaps: Vec<Gap>,
    /// Areas that belong together under a number of their own, by their places in the list: the letters of a text.
    pub sets: Vec<(u32, Vec<usize>)>,
    net: Net,
    /// The half-edges round each area.
    walks: Vec<Vec<u32>>,
}

impl Sketch {
    /// A drawn thing as a piece, the way it runs. `None` for a dot and for the axes.
    pub fn piece(&self, id: EntityId) -> Option<Piece> { self.piece_of(&self.entity(id)?) }

    pub(crate) fn piece_of(&self, e: &Entity) -> Option<Piece> {
        match *e {
            Entity::Line { a, b } => Some(Piece::Line { a: self.pt(a), b: self.pt(b) }),
            Entity::Circle { c, r } => Some(Piece::circle(self.pt(c), r)),
            Entity::Arc { c, a, b } => Some(Piece::Arc { a: self.pt(a), b: self.pt(b), c: self.pt(c), r: self.radius_of(e), left: true, full: a == b }),
            Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_) => self.free_of(e).map(Piece::Free),
            Entity::Dot { .. } | Entity::Axis(_) => None,
        }
    }

    /// The diagonal of a box around everything drawn and the origin, but at least 1.
    pub(crate) fn size(&self) -> f64 {
        let (mut lo, mut hi) = (Point2::ZERO, Point2::ZERO);
        for e in &self.ents {
            let r = if let Entity::Circle { r, .. } = e.what { r } else { 0.0 };
            for p in e.what.points() {
                let (p, r) = (self.pt(p), Vec2::new(r, r));
                (lo, hi) = (lo.min(p - r), hi.max(p + r));
            }
        }
        lo.dist(hi).max(1.0)
    }

    /// All closed areas and all open places. Quick enough to be asked for in every frame.
    pub fn regions(&self) -> Regions {
        let net = Net::new(self);
        net.regions()
    }

    /// The same with lines that do not belong to the sketch itself, such as those of its texts.
    pub fn regions_with(&self, more: &[(u32, Piece)]) -> Regions {
        if more.is_empty() { return self.regions(); }
        let (lo, hi) = more.iter().map(|p| p.1.bounds()).fold((Point2::ZERO, Point2::ZERO), |(a, b), (c, d)| (a.min(c), b.max(d)));
        let own = self.ents.iter().filter(|e| !e.help).filter_map(|e| Some((e.id, self.piece_of(&e.what)?, e.what.ends())));
        Net::of(own.chain(more.iter().map(|(n, p)| (EntityId(*n), if matches!(p, Piece::Arc { left: false, .. }) { p.flip() } else { p.clone() }, None))), self.size().max(lo.dist(hi))).regions()
    }

    /// The places where an outline is still open.
    pub fn gaps(&self) -> Vec<Gap> { self.regions().gaps }
}

impl Regions {
    /// The closed areas between any pieces, each known by a number.
    pub(crate) fn between(pieces: Vec<(u32, Piece)>) -> Self {
        let (lo, hi) = pieces.iter().map(|p| p.1.bounds()).fold((Point2::ZERO, Point2::ZERO), |(a, b), (c, d)| (a.min(c), b.max(d)));
        // arcs run counter-clockwise, as in a sketch
        Net::of(pieces.into_iter().map(|(n, p)| (EntityId(n), if matches!(p, Piece::Arc { left: false, .. }) { p.flip() } else { p }, None)), lo.dist(hi).max(1.0)).regions()
    }
}

impl Net {
    fn regions(mut self) -> Regions {
        let net = &mut self;
        net.link();
        let groups = net.groups(|_| true);
        let (mut done, mut loops) = (vec![false; net.next.len()], vec![]);
        for h in 0..net.next.len() {
            if !net.edges[h / 2].live || done[h] { continue; }
            let (mut walk, mut q) = (vec![], h as u32);
            while !std::mem::replace(&mut done[q as usize], true) { walk.push(q); q = net.next[q as usize]; }
            let outline = net.outline(&walk, false);
            if outline.area.abs() > 1e-9 * net.size * net.size { loops.push(Loop { outline, group: groups[net.start(h as u32) as usize], walk }); }
        }
        let (list, walks): (Vec<_>, Vec<_>) = areas(loops).into_iter().unzip();
        let gaps = net.gaps(list.is_empty());
        Regions { list, gaps, sets: vec![], net: self, walks }
    }
}

impl Regions {
    /// Which area a place is in.
    pub fn at(&self, p: Point2) -> Option<usize> { self.list.iter().position(|r| r.contains(p)) }

    /// Some of the areas as one: where two of them touch, the line between them goes. What does not hang together stays apart,
    /// the largest first.
    pub fn merge(&self, picked: &[usize]) -> Vec<Region> {
        let net = &self.net;
        let walks = || picked.iter().filter_map(|&i| self.walks.get(i)).flatten().copied();
        let mut on = vec![false; net.next.len()];
        for h in walks() { on[h as usize] = true; }
        // only edges with an area on just one side are left
        let used = |h: u32| on[h as usize] && !on[(h ^ 1) as usize];
        let groups = net.groups(|e| used(2 * e) || used(2 * e + 1));
        let after = |h: u32| {
            let o = &net.nodes[net.start(h ^ 1) as usize].out;
            let i = o.iter().position(|&q| q == h ^ 1)?;
            (1..o.len()).map(|k| o[(i + o.len() - k) % o.len()]).find(|&q| used(q))
        };
        let (mut done, mut loops) = (vec![false; on.len()], vec![]);
        for h in walks() {
            if !used(h) || done[h as usize] { continue; }
            let (mut walk, mut q) = (vec![], Some(h));
            while let Some(h) = q.filter(|&h| !std::mem::replace(&mut done[h as usize], true)) { walk.push(h); q = after(h); }
            loops.push(Loop { outline: net.outline(&walk, true), group: groups[net.start(h) as usize], walk });
        }
        areas(loops).into_iter().map(|r| r.0).collect()
    }
}

impl Region {
    pub fn contains(&self, p: Point2) -> bool { self.outline.contains(p) && !self.holes.iter().any(|h| h.contains(p)) }

    /// All pieces, first round it and then round its holes.
    pub fn sides(&self) -> impl Iterator<Item = &Side> + Clone { self.outline.sides.iter().chain(self.holes.iter().flat_map(|h| &h.sides)) }

    /// A place that is certainly inside, and well away from every side.
    pub fn point_inside(&self) -> Point2 {
        // between two heights where something begins, ends or turns, a level line cuts the outline in a plain row of places
        let mut heights: Vec<f64> = vec![];
        for s in self.sides() {
            heights.push(s.piece.start().y);
            // only where the arc itself turns: a flat one belongs to a circle that reaches far beyond the area
            match s.piece {
                Piece::Arc { c, r, .. } => heights.extend([c.y - r, c.y + r].into_iter().filter(|y| s.piece.within(Point2::new(c.x, *y), 0.0))),
                Piece::Free(ref f) => heights.extend(f.turns()),
                Piece::Line { .. } => {}
            }
        }
        heights.sort_by(f64::total_cmp);
        let mut bands: Vec<(f64, f64)> = heights.windows(2).map(|w| (w[1] - w[0], (w[0] + w[1]) / 2.0)).collect();
        bands.sort_by(|a, b| b.0.total_cmp(&a.0));
        // two sides that begin at the same height leave no room between them: a place there would lie level with a side
        let most = bands.first().map_or(0.0, |b| b.0);
        bands.retain(|b| b.0 > 1e-6 * most);
        let mut best = (-1.0, self.outline.sides.first().map_or(Point2::ZERO, |s| s.piece.start()));
        let mut cuts = vec![];
        for &(_, y) in bands.iter().take(16) {
            cuts.clear();
            for s in self.sides() { level(&s.piece, y, |x| cuts.push(x)); }
            cuts.sort_by(f64::total_cmp);
            for [a, b] in cuts.as_chunks::<2>().0 {
                let p = Point2::new((a + b) / 2.0, y);
                let room = self.sides().map(|s| s.piece.distance(p)).fold(f64::INFINITY, f64::min);
                if room > best.0 { best = (room, p); }
            }
        }
        best.1
    }
}

impl Outline {
    /// Whether a place is inside. Exact for arcs and free curves too.
    pub fn contains(&self, p: Point2) -> bool {
        inside(self.sides.iter().map(|s| &s.piece), p)
    }
    pub fn length(&self) -> f64 { self.sides.iter().map(|s| s.piece.length()).sum() }
}

struct Loop { outline: Outline, group: u32, walk: Vec<u32> }

/// Loops that run counter-clockwise each bound an area. Every other one is a hole in the smallest area around it.
fn areas(loops: Vec<Loop>) -> Vec<(Region, Vec<u32>)> {
    let (outer, inner): (Vec<Loop>, Vec<Loop>) = loops.into_iter().partition(|l| l.outline.area > 0.0);
    let mut holes: Vec<Vec<Loop>> = outer.iter().map(|_| vec![]).collect();
    for h in inner {
        let Some(first) = h.outline.sides.first() else { continue };
        let (p, size) = (first.piece.at(0.37).0, h.outline.area.abs());
        let around = (0..outer.len()).filter(|&i| { let r = &outer[i]; r.group != h.group && r.outline.area > size * (1.0 - 1e-9) && r.outline.contains(p) });
        if let Some(i) = around.reduce(|a, b| if outer[b].outline.area < outer[a].outline.area { b } else { a }) { holes[i].push(h); }
    }
    let mut out: Vec<(Region, Vec<u32>)> = outer.into_iter().zip(holes).map(|(r, holes)| {
        let mut walk = r.walk;
        for h in &holes { walk.extend_from_slice(&h.walk); }
        let holes: Vec<Outline> = holes.into_iter().map(|h| h.outline).collect();
        let area = holes.iter().fold(r.outline.area, |s, h| s + h.area);
        let mut region = Region { outline: r.outline, holes, area, ents: vec![] };
        let mut ents: Vec<EntityId> = region.sides().flat_map(|s| std::iter::once(s.from).chain(s.also.iter().copied())).collect();
        ents.sort_unstable();
        ents.dedup();
        region.ents = ents;
        (region, walk)
    }).collect();
    let most = out.iter().fold(0.0, |m: f64, r| m.max(r.0.area));
    out.sort_by_key(|r| Reverse(rank(r.0.area, 1e-9 * most)));
    out
}

#[derive(Clone, Debug)]
struct Node {
    p: Point2,
    /// The point of the sketch that is there, if an end is.
    pt: Option<PointId>,
    /// The half-edges that leave it, counter-clockwise.
    out: Vec<u32>,
}

/// What runs from one node to the next. Half-edge `2k` goes along edge `k`, `2k + 1` against it.
#[derive(Clone, Debug)]
struct Edge {
    a: u32,
    b: u32,
    piece: Piece,
    /// The curve it is cut from.
    src: u32,
    ids: Vec<EntityId>,
    mid: Point2,
    len: f64,
    /// It still bounds something.
    live: bool,
}

/// One drawn thing, and those that are the same circle or closed curve once more.
struct Strand {
    piece: Piece,
    ids: Vec<EntityId>,
    ends: Option<[u32; 2]>,
    /// Where it is cut, from 0 to 1, and the node there.
    cuts: Vec<(f64, u32)>,
    lo: Point2,
    hi: Point2,
}

#[derive(Clone, Debug, Default)]
struct Net {
    size: f64,
    /// What is nearer than this is at the same place.
    tol: f64,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    /// The half-edge that follows on the left.
    next: Vec<u32>,
    /// Nodes that only one edge comes to.
    open: Vec<u32>,
}

/// Finds the node at a place again.
struct Finder { grid: HashMap<(i64, i64), Vec<u32>>, cell: f64 }

impl Finder {
    /// The node at a place, shared by everything within the tolerance.
    fn node(&mut self, nodes: &mut Vec<Node>, p: Point2, pt: Option<PointId>) -> u32 {
        let key = |v: f64| (v / self.cell).floor() as i64;
        let (i, j) = (key(p.x), key(p.y));
        for a in -1..=1 {
            for b in -1..=1 {
                for &n in self.grid.get(&(i.saturating_add(a), j.saturating_add(b))).into_iter().flatten() {
                    let node = &mut nodes[n as usize];
                    if node.p.dist(p) <= self.cell / 2.0 { node.pt = node.pt.or(pt); return n; }
                }
            }
        }
        let n = nodes.len() as u32;
        self.grid.entry((i, j)).or_default().push(n);
        nodes.push(Node { p, pt, out: vec![] });
        n
    }
}

impl Net {
    /// Cuts everything where it meets something else.
    fn new(sk: &Sketch) -> Self {
        Self::of(sk.ents.iter().filter(|e| !e.help).filter_map(|e| Some((e.id, sk.piece_of(&e.what)?, e.what.ends()))), sk.size())
    }
    fn of(drawn: impl Iterator<Item = (EntityId, Piece, Option<[PointId; 2]>)>, size: f64) -> Self {
        let tol = 2e-7 * size;
        let mut net = Self { size, tol, ..Self::default() };
        let mut find = Finder { grid: HashMap::new(), cell: 4.0 * tol };
        let mut curves: Vec<Strand> = vec![];
        for (id, g, own) in drawn {
            if !(g.length() >= 2.0 * tol) { continue; }
            let (lo, hi) = g.bounds();
            if let Piece::Free(f) = &g && f.full && let Some(twin) = curves.iter_mut().find(|h| f.is_same(&h.piece)) { twin.ids.push(id); continue; }
            if let Piece::Arc { c, r, full, .. } = g {
                if !(r > tol) { continue; }
                let same = |h: &&mut Strand| matches!(h.piece, Piece::Arc { c: o, r: s, full: true, .. } if o.dist(c) < tol && (s - r).abs() < tol);
                if full && let Some(twin) = curves.iter_mut().find(same) { twin.ids.push(id); continue; }
            }
            let ends = (!g.is_full()).then(|| { let [a, b] = own.map_or([None; 2], |o| o.map(Some)); [find.node(&mut net.nodes, g.start(), a), find.node(&mut net.nodes, g.end(), b)] });
            curves.push(Strand { piece: g, ids: vec![id], ends, cuts: ends.map_or(vec![], |[a, b]| vec![(0.0, a), (1.0, b)]), lo, hi });
        }
        for c in curves.iter_mut().filter(|c| c.piece.is_free()) {
            for (t, s, p) in c.piece.crosses_itself(tol) { let n = find.node(&mut net.nodes, p, None); c.cuts.extend([(t, n), (s, n)]); }
        }
        for j in 1..curves.len() {
            let (before, rest) = curves.split_at_mut(j);
            for g in before { net.cross(&mut find, g, &mut rest[0]); }
        }
        net.cut_up(&mut curves);
        net
    }

    /// Cuts two curves where they meet.
    fn cross(&mut self, find: &mut Finder, g: &mut Strand, h: &mut Strand) {
        let tol = self.tol;
        if g.lo.x > h.hi.x + tol || h.lo.x > g.hi.x + tol || g.lo.y > h.hi.y + tol || h.lo.y > g.hi.y + tol { return; }
        // an end of one that lies on the other
        let mut ends = [None; 4];
        let mut seen = ends.iter_mut();
        for flip in [false, true] {
            let (k, l) = if flip { (&*h, &mut *g) } else { (&*g, &mut *h) };
            for n in k.ends.into_iter().flatten() {
                let p = self.nodes[n as usize].p;
                if l.piece.foot(p).dist(p) <= 2.0 * tol && l.piece.within(p, tol) {
                    l.cuts.push((l.piece.nearest(p), n));
                    if let Some(slot) = seen.next() { *slot = Some(p); }
                }
            }
        }
        for p in meets(&g.piece, &h.piece, tol) {
            // where they run almost alongside, the place that comes out is loose: an end that is there already is meant
            if ends[0].is_some() {
                let (t, r) = (g.piece.nearest(p), h.piece.nearest(p));
                let (u, v) = (g.piece.at(t).1, h.piece.at(r).1);
                let (s, k) = (u.cross(v).abs(), (g.piece.bend(t) - h.piece.bend(r) * if u.dot(v) < 0.0 { -1.0 } else { 1.0 }).abs());
                let near = (20.0 * tol / s.max(1e-6)).max(if k > 1e-9 { 4.0 * (2.0 * tol / k).sqrt() } else { 0.0 }).min(0.02 * self.size);
                if ends.iter().flatten().any(|&q: &Point2| p.dist(q) < near) { continue; }
            }
            let n = find.node(&mut self.nodes, p, None);
            for c in [&mut *g, &mut *h] { c.cuts.push((c.piece.nearest(p), n)); }
        }
    }

    /// Makes the edges between neighbouring cuts.
    fn cut_up(&mut self, curves: &mut [Strand]) {
        let mut seen: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for (i, c) in curves.iter_mut().enumerate() {
            let len = c.piece.length();
            c.cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut l: Vec<(f64, u32)> = Vec::with_capacity(c.cuts.len());
            for (k, &(t, n)) in c.cuts.iter().enumerate() { if k == 0 || n != c.cuts[k - 1].1 || (t - c.cuts[k - 1].0) * len > 10.0 * self.tol { l.push((t, n)); } }
            if c.piece.is_full() {
                if let ([(t, n), .., (u, m)], true) = (&l[..], l.len() > 1) && n == m && (t + 1.0 - u) * len < 10.0 * self.tol { l.pop(); }
                if l.is_empty() { // nothing meets this circle: it gets a node of its own
                    l.push((0.0, self.nodes.len() as u32));
                    self.nodes.push(Node { p: c.piece.start(), pt: None, out: vec![] });
                }
                let one = l.len() == 1;
                for k in 0..l.len() { self.edge(&mut seen, i, c, [l[k], l[(k + 1) % l.len()]], one); }
            } else {
                for w in l.windows(2) { self.edge(&mut seen, i, c, [w[0], w[1]], false); }
            }
        }
        self.next = vec![0; 2 * self.edges.len()];
    }

    /// Adds an edge. Two on top of each other count once.
    fn edge(&mut self, seen: &mut HashMap<(u32, u32), Vec<u32>>, src: usize, of: &Strand, [(t0, a), (t1, b)]: [(f64, u32); 2], full: bool) {
        // a curve can come back to where it crosses itself
        if a == b && !full && !of.piece.is_free() { return; }
        let (p, q) = (self.nodes[a as usize].p, self.nodes[b as usize].p);
        let piece = match of.piece { Piece::Line { .. } => Piece::Line { a: p, b: q }, Piece::Arc { c, r, left, .. } => Piece::Arc { a: p, b: q, c, r, left, full }, Piece::Free(_) => of.piece.part(t0, t1, p, q) };
        let len = piece.length();
        if a == b && !full && len < 20.0 * self.tol { return; }
        let mid = piece.at(0.5).0;
        let there = seen.entry((a.min(b), a.max(b))).or_default();
        if let Some(&k) = there.iter().find(|&&k| {
            let e = &self.edges[k as usize];
            if piece.is_free() || e.piece.is_free() { piece.distance(e.mid).max(e.piece.distance(mid)) < 20.0 * self.tol } else { e.mid.dist(mid) < 20.0 * self.tol }
        }) {
            let ids = &mut self.edges[k as usize].ids;
            for id in &of.ids { if !ids.contains(id) { ids.push(*id); } }
            return;
        }
        there.push(self.edges.len() as u32);
        self.edges.push(Edge { a, b, piece, src: src as u32, ids: of.ids.clone(), mid, len, live: true });
    }

    /// The node a half-edge leaves from.
    fn start(&self, h: u32) -> u32 { let e = &self.edges[h as usize / 2]; if h & 1 == 0 { e.a } else { e.b } }
    /// The piece the way a half-edge runs.
    fn piece(&self, h: u32) -> Piece { let g = &self.edges[h as usize / 2].piece; if h & 1 == 0 { g.clone() } else { g.flip() } }

    /// Writes down at every node which half-edges leave it.
    fn leave(&mut self) {
        for n in &mut self.nodes { n.out.clear(); }
        for (k, e) in self.edges.iter().enumerate().filter(|(_, e)| e.live) {
            self.nodes[e.a as usize].out.push(2 * k as u32);
            self.nodes[e.b as usize].out.push(2 * k as u32 + 1);
        }
    }

    /// Sorts the half-edges round their nodes and links each to the next on its left. What bounds nothing is left out.
    fn link(&mut self) {
        let (mut pos, mut face) = (vec![0u32; self.next.len()], vec![]);
        let alone = |s: &Self| -> Vec<u32> { (0..s.nodes.len() as u32).filter(|&n| s.nodes[n as usize].out.len() == 1).collect() };
        self.leave();
        self.open = alone(self);
        loop {
            // ends that lead nowhere cannot close anything
            let mut ends = alone(self);
            while let Some(n) = ends.pop() {
                let [h] = self.nodes[n as usize].out[..] else { continue };
                self.nodes[n as usize].out.clear();
                self.edges[h as usize / 2].live = false;
                let m = self.start(h ^ 1);
                let out = &mut self.nodes[m as usize].out;
                out.retain(|&q| q != h ^ 1);
                if out.len() == 1 { ends.push(m); }
            }
            self.sort_round(&mut pos);
            for h in 0..self.next.len() as u32 {
                if !self.edges[h as usize / 2].live { continue; }
                let o = &self.nodes[self.start(h ^ 1) as usize].out;
                self.next[h as usize] = o[(pos[h as usize ^ 1] as usize + o.len() - 1) % o.len()];
            }
            // an edge with the same area on both sides only joins two outlines
            face.clear();
            face.resize(self.next.len(), u32::MAX);
            for h in 0..self.next.len() {
                let mut q = h;
                while self.edges[h / 2].live && face[q] == u32::MAX { face[q] = h as u32; q = self.next[q] as usize; }
            }
            let mut more = false;
            for (k, e) in self.edges.iter_mut().enumerate() { if e.live && face[2 * k] == face[2 * k + 1] { e.live = false; more = true; } }
            if !more { return; }
            self.leave();
        }
    }

    /// Sorts the half-edges at each node by the way they leave it, and writes down where each one stands.
    fn sort_round(&mut self, pos: &mut [u32]) {
        let mut by: Vec<(f64, u32)> = vec![];
        for n in &mut self.nodes {
            if n.out.len() < 2 { continue; }
            // compared a small way out, so that curves which start alike still have an order
            let rho = n.out.iter().fold(f64::INFINITY, |m, &h| { let e = &self.edges[h as usize / 2]; m.min(0.1 * e.len).min(match e.piece { Piece::Arc { r, .. } => 0.1 * r, Piece::Free(_) => 0.1 / e.piece.bend(f64::from(h & 1)).abs(), Piece::Line { .. } => m }) });
            by.clear();
            for &h in &n.out {
                let back = h & 1 == 1;
                let w = match self.edges[h as usize / 2].piece {
                    Piece::Free(ref f) => { let u = f.leaving(back, rho); u.y.atan2(u.x) }
                    Piece::Line { a, b } => { let u = if back { a - b } else { b - a }; u.y.atan2(u.x) }
                    Piece::Arc { c, r, .. } => { let turn = if back { -1.0 } else { 1.0 }; (n.p.y - c.y).atan2(n.p.x - c.x) + turn * FRAC_PI_2 + (turn / r * rho / 2.0).asin() }
                };
                by.push((w - TAU * (w / TAU).floor(), h));
            }
            by.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (i, &(_, h)) in by.iter().enumerate() { n.out[i] = h; pos[h as usize] = i as u32; }
        }
    }

    /// Which nodes hang together through some of the live edges: the same number for each of them.
    fn groups(&self, used: impl Fn(u32) -> bool) -> Vec<u32> {
        fn root(up: &mut [u32], mut i: u32) -> u32 {
            while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; }
            i
        }
        let mut up: Vec<u32> = (0..self.nodes.len() as u32).collect();
        for (k, e) in self.edges.iter().enumerate() {
            if e.live && used(k as u32) { let (a, b) = (root(&mut up, e.a), root(&mut up, e.b)); up[a as usize] = b; }
        }
        (0..up.len() as u32).map(|i| root(&mut up, i)).collect()
    }

    /// A closed walk as an outline: pieces of the same line or circle become one again. With `joined` also those of two
    /// things that run on in one line, so that merged areas get no needless seams.
    fn outline(&self, walk: &[u32], joined: bool) -> Outline {
        let src = |h: u32| self.edges[h as usize / 2].src;
        let same = |g: u32, h: u32| src(g) == src(h) && (g ^ h) & 1 == 0 && goes_on(&self.piece(g), &self.piece(h)) || joined && runs_on(&self.piece(g), &self.piece(h), self.tol);
        let n = walk.len();
        let first = (0..n).find(|&i| !same(walk[(i + n - 1) % n], walk[i]));
        let mut sides: Vec<Side> = vec![];
        for k in 0..n {
            let h = walk[(first.unwrap_or(0) + k) % n];
            let (g, ids) = (self.piece(h), &self.edges[h as usize / 2].ids);
            match sides.last_mut() {
                Some(s) if same(walk[(first.unwrap_or(0) + k - 1) % n], h) => {
                    s.piece.go_on(&g);
                    for id in ids { if *id != s.from && !s.also.contains(id) { s.also.push(*id); } }
                }
                _ => sides.push(Side { piece: g, from: ids[0], also: ids[1..].to_vec() }),
            }
        }
        // one circle all the way round
        if first.is_none() && let [Side { piece: Piece::Arc { a, b, full, .. } | Piece::Free(Free { a, b, full, .. }), .. }] = &mut sides[..] { *b = *a; *full = true; }
        let area = area(sides.iter().map(|s| &s.piece));
        Outline { sides, area }
    }

    /// Ends that nearly meet something but do not. When nothing is closed yet and only two ends are open, these two count
    /// however far apart they are.
    fn gaps(&self, nothing: bool) -> Vec<Gap> {
        /// An open end: its node, its edge, the node at the other side of that, and whether the same curve goes on there.
        struct End { n: u32, k: usize, far: u32, on: bool }
        let ends: Vec<End> = self.open.iter().filter_map(|&n| {
            let k = self.edges.iter().position(|e| e.a == n || e.b == n)?;
            let far = if self.edges[k].a == n { self.edges[k].b } else { self.edges[k].a };
            let on = self.edges.iter().enumerate().any(|(i, o)| i != k && o.src == self.edges[k].src && (o.a == far || o.b == far));
            Some(End { n, k, far, on })
        }).collect();
        let place = |n: u32| &self.nodes[n as usize];
        let reach = if nothing && ends.len() == 2 { f64::INFINITY } else { 0.04 * self.size };
        let (mut out, mut used) = (vec![], vec![]);
        for e in &ends {
            let p = place(e.n).p;
            let (mut best, mut to) = (reach, None);
            for o in ends.iter().filter(|o| o.n != e.n) {
                if o.far == e.far && (o.on || e.on) { continue; } // both only stick out past the place where they cross
                let d = p.dist(place(o.n).p);
                if d < best && !(o.k == e.k && self.edges[e.k].len < 3.0 * d) { (best, to) = (d, Some((place(o.n).p, Some(o)))); }
            }
            let mut ents = self.edges[e.k].ids.clone();
            match to {
                Some((_, Some(o))) => {
                    if used.contains(&(e.n, o.n)) { continue; }
                    used.push((o.n, e.n));
                    ents.extend(&self.edges[o.k].ids);
                }
                _ => for (k, g) in self.edges.iter().enumerate() { // an end that stops short of a line
                    if k == e.k { continue; }
                    let q = g.piece.at(g.piece.nearest(p)).0;
                    let d = q.dist(p);
                    // what it crosses already is no gap, unless it bends back and would be met once more
                    let again = |x: Point2| x.dist(p) < best && x.dist(place(e.far).p) > 10.0 * self.tol && g.piece.within(x, self.tol);
                    if (g.a == e.far || g.b == e.far) && !crossings(&self.edges[e.k].piece, &g.piece, self.tol).any(again) { continue; }
                    if d < best { (best, to) = (d, Some((q, None))); ents.truncate(self.edges[e.k].ids.len()); ents.extend(&g.ids); }
                },
            }
            let (Some((b, other)), Some(end)) = (to, place(e.n).pt) else { continue };
            ents.sort_unstable();
            ents.dedup();
            out.push(Gap { end, other: other.and_then(|o| place(o.n).pt), a: p, b, width: best, ents });
        }
        out.sort_by_key(|g| rank(g.width, 1e-9 * self.size));
        out
    }
}

/// Whether one piece goes straight on into another, so that there is no corner and no change of bend between them.
fn runs_on(g: &Piece, h: &Piece, tol: f64) -> bool {
    match (g, h) {
        (Piece::Line { .. }, Piece::Line { .. }) => { let (u, v) = (g.at(1.0).1, h.at(0.0).1); u.dot(v) > 0.0 && u.cross(v).abs() < 1e-7 }
        (&Piece::Arc { c, r, left, full: false, .. }, &Piece::Arc { c: o, r: s, left: l, full: false, .. }) => left == l && c.dist(o) < 10.0 * tol && (r - s).abs() < 10.0 * tol,
        _ => false,
    }
}

/// Whether the second of two pieces of the same thing begins where the first one ends. A curve that crosses itself can also turn off there.
fn goes_on(g: &Piece, h: &Piece) -> bool { match (g, h) { (Piece::Free(g), Piece::Free(h)) => g.goes_on(h), _ => true } }
