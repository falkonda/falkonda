//! IGES and its like have a solid as a heap of faces, each with edges of its own. Here the edges that lie on each other become one, before the
//! kernel sees any of it: a line that is one long edge on this side and two short ones on the other is divided first. Faces that then hang together
//! without an open edge are a solid, once all of them look outwards.
//!
//! The kernel can sew too, but it gives up on many curves that such files have, and round faces that meet themselves lose their seam in it.
use crate::sketch::{point3, vec3};
use crate::spline::Rows;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::analytic::{CircleCurve, LineCurve};
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry as Solved, SolvedSurfaceGeometry as Flat};
use cadmpeg_ir::ids::{BodyId, CoedgeId, CurveId, EdgeId, FaceId, LoopId, PointId, RegionId, ShellId, VertexId};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::scalar::{FinitePoint3, ParameterInterval};
use cadmpeg_ir::topology::{BodyKind, Coedge, Edge, EdgeCarrier, EdgeEnds, Point, Region, Sense, Shell, Vertex};
use kern_math::Vec3;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::TAU;

/// How far apart two edges may lie that belong together, in millimetres.
const GAPS: [f64; 4] = [0.001, 0.01, 0.05, 0.2];
/// More open edges than this are left as they are.
const MOST: usize = 60_000;

/// A curve that can be asked for its points.
enum Way { Line(Vec3, Vec3), Round(Vec3, Vec3, Vec3), Rows(Rows) }
impl Way {
    fn at(&self, t: f64) -> Vec3 { match self { Self::Line(o, d) => *o + *d * t, Self::Round(o, x, y) => *o + *x * t.cos() + *y * t.sin(), Self::Rows(r) => r.at(t, 0) } }
}
/// An open edge with all that is needed to compare it.
struct Side { edge: usize, use_: usize, body: usize, way: Way, a: f64, b: f64, ends: Option<[usize; 2]>, pts: Vec<Vec3>, low: Vec3, high: Vec3 }
impl Side {
    fn new(edge: usize, use_: usize, body: usize, way: Way, a: f64, b: f64, ends: Option<[usize; 2]>) -> Self {
        let n = match &way { Way::Line(..) => 1, Way::Round(..) => 48, Way::Rows(r) => (4 * r.rows()).clamp(32, 400) };
        let pts: Vec<Vec3> = (0..=n).map(|i| way.at(a + (b - a) * i as f64 / n as f64)).collect();
        let (low, high) = pts.iter().fold((pts[0], pts[0]), |(l, h), p| (Vec3::new(l.x.min(p.x), l.y.min(p.y), l.z.min(p.z)), Vec3::new(h.x.max(p.x), h.y.max(p.y), h.z.max(p.z))));
        // between two of its points a curve can stand out a little
        let out = pts.windows(2).map(|w| w[0].dist(w[1])).fold(0.0, f64::max) * if n == 1 { 0.0 } else { 0.25 };
        let o = Vec3::new(out, out, out);
        Self { edge, use_, body, way, a, b, ends, pts, low: low - o, high: high + o }
    }
    fn part(&self, f: f64) -> Vec3 { self.way.at(self.a + (self.b - self.a) * f) }
    fn has(&self, p: Vec3, gap: f64) -> bool { p.x > self.low.x - gap && p.y > self.low.y - gap && p.z > self.low.z - gap && p.x < self.high.x + gap && p.y < self.high.y + gap && p.z < self.high.z + gap }
    /// The place on it closest to a point, as a part of its length, and how far that is.
    fn near(&self, p: Vec3) -> (f64, f64) {
        if let Way::Line(o, d) = &self.way { let f = ((((p - *o).dot(*d) / d.dot(*d)) - self.a) / (self.b - self.a)).clamp(0.0, 1.0); return (f, self.part(f).dist(p)); }
        let n = self.pts.len() - 1;
        let i = (0..=n).min_by(|i, j| self.pts[*i].dist(p).total_cmp(&self.pts[*j].dist(p))).unwrap_or(0);
        let (mut l, mut h) = (i.saturating_sub(1) as f64 / n as f64, (i + 1).min(n) as f64 / n as f64);
        const G: f64 = 0.618_033_988_749_894_9;
        let of = |f: f64| self.part(f).dist(p);
        let (mut x, mut y) = (h - G * (h - l), l + G * (h - l));
        let (mut dx, mut dy) = (of(x), of(y));
        for _ in 0..44 {
            if dx < dy { h = y; (y, dy) = (x, dx); x = h - G * (h - l); dx = of(x); } else { l = x; (x, dx) = (y, dy); y = l + G * (h - l); dy = of(y); }
        }
        // the ends count too
        [(x, dx), (0.0, of(0.0)), (1.0, of(1.0)), (i as f64 / n as f64, self.pts[i].dist(p))].into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((x, dx))
    }
    /// How far the other one strays from this one in between their ends.
    fn off(&self, o: &Self, gap: f64) -> Option<f64> {
        let mut most: f64 = 0.0;
        for f in [0.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875] { let d = self.near(o.part(f)).1; if d > gap { return None; } most = most.max(d); }
        for f in [0.5, 0.3, 0.7] { let d = o.near(self.part(f)).1; if d > gap { return None; } most = most.max(d); }
        Some(most)
    }
}

/// The curve of an edge with where it begins and ends on it.
fn way(t: &Topology, curves: &HashMap<&str, usize>, e: &Edge, ends: Option<[Vec3; 2]>) -> Option<(Way, f64, f64)> {
    let range = match &e.carrier { EdgeCarrier::Bounded(_, r) => Some(r.endpoints()), _ => None };
    let Some(c) = e.curve() else { let [a, b] = ends?; return Some((Way::Line(a, b - a), 0.0, 1.0)) };
    match t.curves[*curves.get(c.as_str())?].geometry.solved()? {
        Solved::Line(l) => {
            let (o, d) = (point3(l.origin()), vec3(l.direction().as_raw()));
            let [a, b] = range.or_else(|| ends.map(|e| e.map(|p| (p - o).dot(d))))?;
            Some((Way::Line(o, d), a, b))
        }
        Solved::Circle(c) => {
            let (o, z, x, r) = (point3(c.center()), vec3(c.frame().axis().as_raw()), vec3(c.frame().reference().as_raw()), c.radius().get());
            let y = z.cross(x);
            let turn = |p: Vec3| (p - o).dot(y).atan2((p - o).dot(x));
            let [a, b] = range.or_else(|| Some(match ends { None => [0.0, TAU], Some([p, q]) if p.dist(q) < 1e-9 => { let a = turn(p); [a, a + TAU] } Some([p, q]) => { let a = turn(p); [a, a + (turn(q) - a).rem_euclid(TAU)] } }))?;
            Some((Way::Round(o, x * r, y * r), a, b))
        }
        Solved::Nurbs(n) => { let r = Rows::curve(n)?; let [a, b] = range.unwrap_or(r.ends()); Some((Way::Rows(r), a, b)) }
        g => { let r = range?; let n = g.to_nurbs(r, 64).ok()?; let r = Rows::curve(&n)?; let [a, b] = r.ends(); Some((Way::Rows(r), a, b)) }
    }
}

/// Which of them are one, by the smallest number.
struct Sets(Vec<usize>);
impl Sets {
    fn new(n: usize) -> Self { Self((0..n).collect()) }
    fn of(&mut self, mut i: usize) -> usize { while self.0[i] != i { self.0[i] = self.0[self.0[i]]; i = self.0[i]; } i }
    fn join(&mut self, a: usize, b: usize) { let (a, b) = (self.of(a), self.of(b)); let (a, b) = (a.min(b), a.max(b)); self.0[b] = a; }
}
fn index<'a, T>(l: &'a [T], id: impl Fn(&'a T) -> &'a str) -> HashMap<&'a str, usize> { l.iter().enumerate().map(|(i, x)| (id(x), i)).collect() }

/// The body of every coedge, by their places in the lists.
fn bodies(t: &Topology) -> Vec<Option<usize>> {
    let b = index(&t.bodies, |b| b.id.as_str());
    let r: HashMap<&str, usize> = t.regions.iter().filter_map(|r| Some((r.id.as_str(), *b.get(r.body.as_str())?))).collect();
    let s: HashMap<&str, usize> = t.shells.iter().filter_map(|s| Some((s.id.as_str(), *r.get(s.region.as_str())?))).collect();
    let f: HashMap<&str, usize> = t.faces.iter().filter_map(|f| Some((f.id.as_str(), *s.get(f.shell.as_str())?))).collect();
    let l: HashMap<&str, usize> = t.loops.iter().filter_map(|l| Some((l.id.as_str(), *f.get(l.face.as_str())?))).collect();
    t.coedges.iter().map(|c| l.get(c.owner_loop.as_str()).copied()).collect()
}

/// Joins the open edges of surfaces, with the smallest gap that closes them. Gives back the largest one that was used.
pub fn join(ir: &mut CadIr) -> f64 {
    crate::untrimmed::faces(ir);
    let mut used = 0.0;
    let mut no = 0;
    own_curves(&mut ir.geometry, &mut no);
    no_length(&mut ir.geometry);
    crate::known::plain(&mut ir.geometry);
    if !ir.geometry.bodies.iter().any(|b| b.kind == BodyKind::Sheet) { return 0.0; }
    let mut close = |ir: &mut CadIr, alone: bool| for gap in GAPS {
        let before = open(&ir.geometry);
        if before == 0 || before > MOST { break; }
        let mut t = ir.geometry.clone();
        round(&mut t, gap, alone, &mut no);
        let now = open(&t);
        // a wide gap only counts if it closes nearly everything
        if now < before && (gap < 0.02 || 10 * now < before) { ir.geometry = t; used = f64::max(used, gap); }
    };
    // each by itself first: parts that touch each other are not one
    close(ir, true);
    split(ir);
    close(ir, false);
    for _ in 0..3 { if twins(&mut ir.geometry) { close(ir, false); } else { break; } }
    merge(ir);
    split(ir);
    used
}
/// Two flat faces, or two round ones, that close with each other are the same face written twice. One of them goes, and the other is open again.
fn twins(t: &mut Topology) -> bool {
    let (of, shut) = bundles(t);
    let mut by: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, b) in of.iter().enumerate() { if shut.contains(b) { by.entry(*b).or_default().push(i); } }
    let kind = |f: usize| t.surfaces.iter().find(|s| s.id == t.faces[f].surface).and_then(|s| s.geometry.solved()).and_then(|g| match g { Flat::Plane(_) => Some(0), Flat::Cylinder(_) => Some(1), Flat::Cone(_) => Some(2), _ => None });
    let gone: HashSet<FaceId> = by.values().filter_map(|l| if let [a, b] = l[..] && kind(a).is_some() && kind(a) == kind(b) { Some(t.faces[b].id.clone()) } else { None }).collect();
    if gone.is_empty() { return false; }
    let loops: HashSet<LoopId> = t.loops.iter().filter(|l| gone.contains(&l.face)).map(|l| l.id.clone()).collect();
    t.faces.retain(|f| !gone.contains(&f.id));
    t.loops.retain(|l| !loops.contains(&l.id));
    let edges: HashSet<EdgeId> = t.coedges.iter().filter(|c| loops.contains(&c.owner_loop)).map(|c| c.edge.clone()).collect();
    t.coedges.retain(|c| !loops.contains(&c.owner_loop));
    for c in t.coedges.iter_mut().filter(|c| edges.contains(&c.edge)) { c.radial_next = c.id.clone(); }
    let used: HashSet<EdgeId> = t.coedges.iter().map(|c| c.edge.clone()).collect();
    t.edges.retain(|e| !edges.contains(&e.id) || used.contains(&e.id));
    true
}
/// How many edges of surfaces have a face on one side only.
fn open(t: &Topology) -> usize {
    let of = bodies(t);
    let mut n: HashMap<&str, usize> = HashMap::new();
    for (c, b) in t.coedges.iter().zip(&of) { if b.is_some_and(|b| t.bodies[b].kind == BodyKind::Sheet) { *n.entry(c.edge.as_str()).or_default() += 1; } }
    n.values().filter(|n| **n == 1).count()
}

/// The open edges of all surfaces.
fn sides(t: &Topology, at: &[Option<Vec3>], corners: &HashMap<&str, usize>) -> Vec<Side> {
    let (of, curves, edges) = (bodies(t), index(&t.curves, |c| c.id.as_str()), index(&t.edges, |e| e.id.as_str()));
    let mut uses: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, c) in t.coedges.iter().enumerate() { if let Some(e) = edges.get(c.edge.as_str()) { uses.entry(*e).or_default().push(i); } }
    uses.iter().filter(|u| u.1.len() == 1).filter_map(|(e, u)| {
        let body = of[u[0]].filter(|b| t.bodies[*b].kind == BodyKind::Sheet)?;
        let edge = &t.edges[*e];
        let ends = edge.ends.as_ref().and_then(|n| Some([*corners.get(n.start.as_str())?, *corners.get(n.end.as_str())?]));
        let places = ends.and_then(|e| Some([at[e[0]]?, at[e[1]]?]));
        let (w, a, b) = way(t, &curves, edge, places)?;
        (a != b).then(|| Side::new(*e, u[0], body, w, a, b, ends))
    }).collect()
}
fn places(t: &Topology) -> Vec<Option<Vec3>> { let p = index(&t.points, |p| p.id.as_str()); t.vertices.iter().map(|v| p.get(v.point.as_str()).map(|i| point3(t.points[*i].position()))).collect() }

/// One round with one gap.
fn round(t: &mut Topology, gap: f64, alone: bool, no: &mut usize) {
    // corners that lie on each other are one
    let at = places(t);
    let names: Vec<VertexId> = t.vertices.iter().map(|v| v.id.clone()).collect();
    let corners: HashMap<&str, usize> = names.iter().enumerate().map(|(i, v)| (v.as_str(), i)).collect();
    let l = sides(t, &at, &corners);
    let mut own: Vec<(usize, usize)> = l.iter().flat_map(|s| s.ends.into_iter().flatten().map(|v| (v, s.body))).collect();
    own.sort_unstable();
    own.dedup();
    own.retain(|v| at[v.0].is_some());
    let x = |v: usize| at[v].map_or(0.0, |p| p.x);
    own.sort_by(|a, b| x(a.0).total_cmp(&x(b.0)));
    let short: HashSet<[usize; 2]> = l.iter().filter_map(|s| s.ends).flat_map(|[a, b]| [[a, b], [b, a]]).collect();
    let mut sets = Sets::new(names.len());
    for (i, (v, b)) in own.iter().enumerate() {
        for (w, c) in &own[i + 1..] {
            if x(*w) - x(*v) > gap { break; }
            if v == w || alone && b != c || short.contains(&[*v, *w]) { continue; }
            if let (Some(p), Some(q)) = (at[*v], at[*w]) && p.dist(q) <= gap { sets.join(*v, *w); }
        }
    }
    let one: Vec<usize> = (0..names.len()).map(|i| sets.of(i)).collect();

    // an edge is divided where the corner of another one lies on it
    let mut cuts: Vec<(usize, Vec<(f64, usize)>)> = vec![];
    for (i, s) in l.iter().enumerate() {
        let Some(ends) = s.ends else { continue };
        let (p, q) = (s.part(0.0), s.part(1.0));
        let from = own.partition_point(|v| x(v.0) < s.low.x - gap);
        let mut here: Vec<(f64, usize)> = vec![];
        for (v, b) in own[from..].iter().take_while(|v| x(v.0) <= s.high.x + gap) {
            let Some(c) = at[*v] else { continue };
            if alone && *b != s.body || !s.has(c, gap) || ends.iter().any(|e| one[*e] == one[*v]) || c.dist(p) <= 2.0 * gap || c.dist(q) <= 2.0 * gap || here.iter().any(|h| h.1 == one[*v]) { continue; }
            let (f, d) = s.near(c);
            if d <= gap && f > 1e-9 && f < 1.0 - 1e-9 { here.push((f, one[*v])); }
        }
        here.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !here.is_empty() { cuts.push((i, here)); }
    }
    for e in &mut t.edges { if let Some(n) = &mut e.ends { for v in [&mut n.start, &mut n.end] { if let Some(i) = corners.get(v.as_str()) && one[*i] != *i { *v = names[one[*i]].clone(); } } } }
    for (i, here) in cuts {
        let s = &l[i];
        let at: Vec<(f64, VertexId)> = here.iter().map(|(f, v)| (s.a + (s.b - s.a) * f, names[*v].clone())).collect();
        divide(t, s.edge, [s.a, s.b], &at, no);
    }

    // what is the same is one
    let at = places(t);
    let corners: HashMap<&str, usize> = names.iter().enumerate().map(|(i, v)| (v.as_str(), i)).collect();
    let l = sides(t, &at, &corners);
    let mut by: BTreeMap<[usize; 2], Vec<usize>> = BTreeMap::new();
    for (i, s) in l.iter().enumerate() { let k = s.ends.map_or([usize::MAX; 2], |[a, b]| [a.min(b), a.max(b)]); by.entry(k).or_default().push(i); }
    // Where parts touch, more than two edges lie on each other. A file writes one part after the other, so faces that are near each
    // other in it belong together.
    let mut pairs: Vec<(usize, f64, usize, usize)> = vec![];
    for g in by.values() {
        for (k, i) in g.iter().enumerate() { for j in &g[k + 1..] {
            let (s, o) = (&l[*i], &l[*j]);
            if alone && s.body != o.body || !s.has(o.part(0.5), gap) { continue; }
            if let Some(d) = s.off(o, gap) { pairs.push((s.body.abs_diff(o.body), d, *i, *j)); }
        } }
    }
    pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)));
    let mut gone = vec![false; l.len()];
    let mut out: HashSet<EdgeId> = HashSet::new();
    let mut touched: HashSet<LoopId> = HashSet::new();
    for (_, _, i, j) in pairs {
        if gone[i] || gone[j] { continue; }
        (gone[i], gone[j]) = (true, true);
        // the plainer curve stays
        let (i, j) = if matches!(l[i].way, Way::Rows(_)) && !matches!(l[j].way, Way::Rows(_)) { (j, i) } else { (i, j) };
        let (s, o) = (&l[i], &l[j]);
        let along = match (s.ends, o.ends) { (Some([a, b]), Some([c, _])) if a != b => a == c, _ => { let (x, y) = (s.near(o.part(0.3)).0, s.near(o.part(0.4)).0); y > x && y - x < 0.5 || x - y > 0.5 } };
        let (kept, lost) = (t.edges[s.edge].id.clone(), t.edges[o.edge].id.clone());
        let (a, b) = (t.coedges[s.use_].id.clone(), t.coedges[o.use_].id.clone());
        let c = &mut t.coedges[o.use_];
        (c.edge, c.radial_next) = (kept, a);
        if !along { c.sense = turned(c.sense); }
        t.coedges[s.use_].radial_next = b;
        for u in [s.use_, o.use_] { touched.insert(t.coedges[u].owner_loop.clone()); }
        out.insert(lost);
    }
    t.edges.retain(|e| !out.contains(&e.id));
    // where the edges run on the faces is worked out anew
    for c in &mut t.coedges { if touched.contains(&c.owner_loop) { c.pcurves.clear(); c.use_curve = None; } }
}
fn turned(s: Sense) -> Sense { if s == Sense::Forward { Sense::Reversed } else { Sense::Forward } }

/// Divides an edge at the corners that lie on it, given by their place on its curve, in every face it belongs to.
fn divide(t: &mut Topology, edge: usize, [a, b]: [f64; 2], at: &[(f64, VertexId)], no: &mut usize) -> Option<()> {
    let old = t.edges[edge].clone();
    let (curve, ends) = (old.curve()?.clone(), old.ends.clone()?);
    // other curves were written anew to be asked, so their numbers are not those of the file
    if !matches!(t.curves.iter().find(|c| c.id == curve)?.geometry.solved()?, Solved::Line(_) | Solved::Circle(_) | Solved::Nurbs(_)) { return None; }
    let marks: Vec<f64> = std::iter::once(a).chain(at.iter().map(|a| a.0)).chain([b]).collect();
    let tips: Vec<VertexId> = std::iter::once(ends.start).chain(at.iter().map(|a| a.1.clone())).chain([ends.end]).collect();
    let mut edges = vec![];
    for i in 0..marks.len() - 1 {
        *no += 1;
        let id = if i == 0 { old.id.clone() } else { EdgeId::mint(format!("exchange:join:edge#{no}")).ok()? };
        edges.push(Edge { id, carrier: EdgeCarrier::Bounded(curve.clone(), ParameterInterval::new([marks[i], marks[i + 1]]).ok()?), ends: Some(EdgeEnds::new(tips[i].clone(), tips[i + 1].clone())), tolerance: old.tolerance });
    }
    // each of its uses becomes as many, and the first ones of all of them belong together, and so on
    let uses: Vec<usize> = t.coedges.iter().enumerate().filter(|c| c.1.edge == old.id).map(|c| c.0).collect();
    let mut ids: Vec<Vec<CoedgeId>> = vec![];
    for u in &uses { let mut l = vec![t.coedges[*u].id.clone()]; for _ in 1..edges.len() { *no += 1; l.push(CoedgeId::mint(format!("exchange:join:use#{no}")).ok()?); } ids.push(l); }
    let mut new = vec![];
    for (k, u) in uses.iter().enumerate() {
        let c = t.coedges[*u].clone();
        let next = uses.iter().position(|w| t.coedges[*w].id == c.radial_next).unwrap_or(k);
        let l = t.loops.iter_mut().find(|l| l.id == c.owner_loop)?;
        let mut ring = l.coedges().to_vec();
        let i = ring.iter().position(|x| *x == c.id)?;
        let mut own = ids[k].clone();
        if c.sense == Sense::Reversed { own.reverse(); }
        ring.splice(i..=i, own);
        l.replace_ring(ring, vec![]).ok()?;
        for (i, e) in edges.iter().enumerate() { new.push((*u, i, Coedge { id: ids[k][i].clone(), edge: e.id.clone(), radial_next: ids[next][i].clone(), pcurves: vec![], use_curve: None, ..c.clone() })); }
    }
    for (u, i, c) in new { if i == 0 { t.coedges[u] = c; } else { t.coedges.push(c); } }
    let mut edges = edges.into_iter();
    t.edges[edge] = edges.next()?;
    t.edges.extend(edges);
    Some(())
}

/// Edges that only stand at one place, as at the tip of a rounding, are left out: a loop goes on at the same corner without them.
fn no_length(t: &mut Topology) {
    let curves: HashMap<&str, usize> = t.curves.iter().enumerate().map(|(i, c)| (c.id.as_str(), i)).collect();
    let idle: HashSet<EdgeId> = t.edges.iter().filter(|e| {
        let Some(Solved::Nurbs(c)) = e.curve().and_then(|c| curves.get(c.as_str())).and_then(|i| t.curves[*i].geometry.solved()) else { return false };
        let Some(r) = Rows::curve(c) else { return false };
        let [a, b] = match &e.carrier { EdgeCarrier::Bounded(_, i) => i.endpoints(), _ => r.ends() };
        let p = r.at(a, 0);
        (1..=12).all(|i| r.at(a + (b - a) * f64::from(i) / 12.0, 0).dist(p) < 1e-5)
    }).map(|e| e.id.clone()).collect();
    if idle.is_empty() { return; }
    let uses: HashSet<CoedgeId> = t.coedges.iter().filter(|c| idle.contains(&c.edge)).map(|c| c.id.clone()).collect();
    let mut gone = HashSet::new();
    for l in &mut t.loops {
        let ring: Vec<CoedgeId> = l.coedges().iter().filter(|c| !uses.contains(*c)).cloned().collect();
        if ring.len() == l.coedges().len() || ring.is_empty() { continue; }
        let out: Vec<CoedgeId> = l.coedges().iter().filter(|c| uses.contains(*c)).cloned().collect();
        if l.replace_ring(ring, vec![]).is_ok() { gone.extend(out); }
    }
    // the corners at their ends are one from now on
    let place = |v: &VertexId, t: &Topology| t.vertices.iter().position(|x| x.id == *v);
    let mut same = Sets((0..t.vertices.len()).collect());
    for e in t.edges.iter().filter(|e| idle.contains(&e.id)) { if let Some(n) = &e.ends && let (Some(a), Some(b)) = (place(&n.start, t), place(&n.end, t)) { same.join(a, b); } }
    let first: HashMap<VertexId, VertexId> = (0..t.vertices.len()).filter_map(|i| { let k = same.of(i); (k != i).then(|| (t.vertices[i].id.clone(), t.vertices[k].id.clone())) }).collect();
    for e in &mut t.edges { if let Some(n) = &e.ends { let to = |v: &VertexId| first.get(v).unwrap_or(v).clone(); e.ends = Some(EdgeEnds::new(to(&n.start), to(&n.end))); } }
    let kept: HashSet<EdgeId> = t.coedges.iter().filter(|c| !gone.contains(&c.id)).map(|c| c.edge.clone()).collect();
    t.coedges.retain(|c| !gone.contains(&c.id));
    t.edges.retain(|e| !idle.contains(&e.id) || kept.contains(&e.id));
}

/// Files of surfaces like to have a whole border as one curve with corners in it, and an edge is only a stretch of that. Here every edge is
/// divided at such corners and gets a curve of its own, a straight line or a circle where it is one.
fn own_curves(t: &mut Topology, no: &mut usize) {
    let rows = |t: &Topology, curves: &HashMap<String, usize>, e: &Edge| -> Option<(Rows, [f64; 2])> {
        let Solved::Nurbs(c) = t.curves[*curves.get(e.curve()?.as_str())?].geometry.solved()? else { return None };
        let r = Rows::curve(c)?;
        let [a, b] = match &e.carrier { EdgeCarrier::Bounded(_, i) => i.endpoints().map(|t| r.snap(t)), _ => r.ends() };
        (b > a).then_some((r, [a, b]))
    };
    let curves: HashMap<String, usize> = t.curves.iter().enumerate().map(|(i, c)| (c.id.as_str().to_string(), i)).collect();
    for i in 0..t.edges.len() {
        let Some((r, [a, b])) = rows(t, &curves, &t.edges[i]) else { continue };
        let gap = 1e-7 * (b - a);
        let mut at = vec![];
        for k in r.corners().into_iter().filter(|k| *k > a + gap && *k < b - gap) {
            *no += 1;
            let p = r.at(k, 0);
            let (Ok(point), Ok(vertex)) = (PointId::mint(format!("exchange:join:point#{no}")), VertexId::mint(format!("exchange:join:vertex#{no}"))) else { continue };
            let Some(q) = FinitePoint3::new(Point3 { x: p.x, y: p.y, z: p.z }) else { continue };
            t.points.push(Point::new(point.clone(), q, None));
            t.vertices.push(Vertex { id: vertex.clone(), point, tolerance: None });
            at.push((k, vertex));
        }
        if !at.is_empty() { divide(t, i, [a, b], &at, no); }
    }
    // what IGES says about the way of an edge on its surface is coarse, and not needed
    let coarse = t.bodies.iter().any(|b| b.id.as_str().starts_with("iges"));
    let mut changed = HashSet::new();
    for i in 0..t.edges.len() {
        let Some((r, [a, b])) = rows(t, &curves, &t.edges[i]) else { continue };
        let made = match plain(&r, a, b) {
            Some(p) => Some(p),
            None if [a, b] == r.ends() => continue,
            None => r.cut(a, b).lane().map(|c| (Solved::Nurbs(c), [a, b])),
        };
        *no += 1;
        let (Some((g, range)), Ok(id)) = (made, CurveId::mint(format!("exchange:own:curve#{no}"))) else { continue };
        let Ok(range) = ParameterInterval::new(range) else { continue };
        t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(g), parameter_range: None, source_object: None });
        t.edges[i].carrier = EdgeCarrier::Bounded(id, range);
        changed.insert(t.edges[i].id.clone());
    }
    for c in t.coedges.iter_mut().filter(|c| coarse || changed.contains(&c.edge)) { c.pcurves.clear(); c.use_curve = None; }
}
/// A stretch of a spline as a straight line or an arc, if it is one to the last digit that files have.
fn plain(r: &Rows, a: f64, b: f64) -> Option<(Solved, [f64; 2])> {
    const LOOSE: f64 = 2e-5;
    let n = (4 * r.rows()).clamp(24, 400);
    let l: Vec<Vec3> = (0..=n).map(|i| r.at(a + (b - a) * i as f64 / n as f64, 0)).collect();
    let (p, q) = (l[0], l[n]);
    if let Some(d) = (q - p).normalized() && l.iter().all(|x| (*x - p - d * (*x - p).dot(d)).norm() < LOOSE) && l.windows(2).all(|w| (w[1] - w[0]).dot(d) > -LOOSE) {
        let line = LineCurve::try_new(Point3 { x: p.x, y: p.y, z: p.z }, Vector3 { x: d.x, y: d.y, z: d.z }).ok()?;
        return (p.dist(q) > 1e-9).then_some((Solved::Line(line), [0.0, p.dist(q)]));
    }
    let (u, v) = (l[n / 3] - p, l[2 * n / 3] - p);
    let w = u.cross(v);
    let z = w.normalized()?;
    let o = p + (w.cross(u) * v.dot(v) + v.cross(w) * u.dot(u)) / (2.0 * w.dot(w));
    let radius = p.dist(o);
    if !(1e-3..1e5).contains(&radius) || l.iter().any(|x| (x.dist(o) - radius).abs() > LOOSE || (*x - o).dot(z).abs() > LOOSE) { return None; }
    let steps: Vec<f64> = l.windows(2).map(|p| { let (x, y) = (p[0] - o, p[1] - o); x.cross(y).dot(z).atan2(x.dot(y)) }).collect();
    let (sum, way) = (steps.iter().sum::<f64>(), steps.iter().sum::<f64>().signum());
    if sum.abs() > TAU + 1e-6 || steps.iter().any(|s| s * way < -1e-6) { return None; }
    let (z, x) = (z * way, (p - o).normalized()?);
    let c = CircleCurve::try_new(Point3 { x: o.x, y: o.y, z: o.z }, Vector3 { x: z.x, y: z.y, z: z.z }, Vector3 { x: x.x, y: x.y, z: x.z }, radius).ok()?;
    Some((Solved::Circle(c), [0.0, if (sum.abs() - TAU).abs() < 1e-6 { TAU } else { sum.abs() }]))
}

/// Faces that hang together, as numbers of their first one, and which of the bundles have no open edge.
fn bundles(t: &Topology) -> (Vec<usize>, HashSet<usize>) {
    let (faces, loops) = (index(&t.faces, |f| f.id.as_str()), index(&t.loops, |l| l.id.as_str()));
    let mut sets = Sets::new(t.faces.len());
    let mut by: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for c in &t.coedges { if let Some(f) = loops.get(c.owner_loop.as_str()).and_then(|l| faces.get(t.loops[*l].face.as_str())) { by.entry(c.edge.as_str()).or_default().push(*f); } }
    for l in by.values() { for f in &l[1..] { sets.join(l[0], *f); } }
    let of: Vec<usize> = (0..t.faces.len()).map(|f| sets.of(f)).collect();
    let mut shut: HashSet<usize> = by.values().map(|l| of[l[0]]).collect();
    for l in by.values() { if l.len() != 2 { shut.remove(&of[l[0]]); } }
    (of, shut)
}
/// Surfaces that were joined with each other become one body.
fn merge(ir: &mut CadIr) {
    let t = &mut ir.geometry;
    let (of, _) = bundles(t);
    let mut home: HashMap<usize, ShellId> = HashMap::new();
    let mut left: HashSet<ShellId> = HashSet::new();
    for (f, b) in t.faces.iter_mut().zip(&of) { let h = home.entry(*b).or_insert_with(|| f.shell.clone()); if f.shell != *h { left.insert(f.shell.clone()); f.shell = h.clone(); } }
    for f in &t.faces { left.remove(&f.shell); }
    // shells without a face and what is empty with them
    let empty: HashSet<BodyId> = t.shells.iter().filter(|s| left.contains(&s.id)).filter_map(|s| t.regions.iter().find(|r| r.id == s.region).map(|r| r.body.clone())).collect();
    let full: HashSet<BodyId> = t.shells.iter().filter(|s| !left.contains(&s.id)).filter_map(|s| t.regions.iter().find(|r| r.id == s.region).map(|r| r.body.clone())).collect();
    let gone: HashSet<BodyId> = empty.difference(&full).cloned().collect();
    if gone.is_empty() { return; }
    let regions: HashSet<RegionId> = t.regions.iter().filter(|r| gone.contains(&r.body)).map(|r| r.id.clone()).collect();
    t.shells.retain(|s| !regions.contains(&s.region));
    t.regions.retain(|r| !regions.contains(&r.id));
    t.bodies.retain(|b| !gone.contains(&b.id));
    for d in &mut ir.model.product_definitions { d.bodies.retain(|b| !gone.contains(b)); }
}
/// Every bundle of faces that closes becomes a solid of its own, and what is left of a surface stays one.
fn split(ir: &mut CadIr) {
    let (of, shut) = bundles(&ir.geometry);
    if shut.is_empty() { return; }
    let t = &mut ir.geometry;
    let regions: HashMap<ShellId, BodyId> = t.shells.iter().filter_map(|s| Some((s.id.clone(), t.regions.iter().find(|r| r.id == s.region)?.body.clone()))).collect();
    let mut all: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, b) in of.iter().enumerate() { all.entry(*b).or_default().push(i); }
    let mut new: Vec<(BodyId, BodyId)> = vec![];
    for (b, faces) in &all {
        if !shut.contains(b) { continue; }
        let Some(body) = regions.get(&t.faces[*b].shell).cloned() else { continue };
        if t.bodies.iter().find(|x| x.id == body).is_none_or(|x| x.kind != BodyKind::Sheet) || !align(t, faces) { continue; }
        // alone in its body, that becomes the solid
        if t.faces.iter().enumerate().all(|(i, f)| of[i] == *b || regions.get(&f.shell) != Some(&body)) && t.regions.iter().filter(|r| r.body == body).count() == 1 {
            if let Some(x) = t.bodies.iter_mut().find(|x| x.id == body) { x.kind = BodyKind::Solid; }
            continue;
        }
        let n = t.bodies.len();
        let (Ok(id), Ok(region), Ok(shell)) = (BodyId::mint(format!("exchange:join:body#{n}")), RegionId::mint(format!("exchange:join:region#{n}")), ShellId::mint(format!("exchange:join:shell#{n}"))) else { continue };
        let Some(old) = t.bodies.iter().find(|x| x.id == body).cloned() else { continue };
        t.bodies.push(cadmpeg_ir::topology::Body { id: id.clone(), kind: BodyKind::Solid, ..old });
        t.regions.push(Region::new(region.clone(), id.clone(), vec![shell.clone()]));
        t.shells.push(Shell::new(shell.clone(), region));
        for f in faces { t.faces[*f].shell = shell.clone(); }
        new.push((body, id));
    }
    for d in &mut ir.model.product_definitions { for (old, id) in &new { if d.bodies.contains(old) { d.bodies.push(id.clone()); } } }
}
/// Turns faces over until every edge runs one way on this side and the other way on that. False if there is no inside.
fn align(t: &mut Topology, faces: &[usize]) -> bool {
    let known: HashMap<&FaceId, usize> = faces.iter().enumerate().map(|(i, f)| (&t.faces[*f].id, i)).collect();
    let loops: HashMap<&LoopId, usize> = t.loops.iter().filter_map(|l| Some((&l.id, *known.get(&l.face)?))).collect();
    let mut by: HashMap<&EdgeId, Vec<(usize, Sense)>> = HashMap::new();
    for c in &t.coedges { if let Some(f) = loops.get(&c.owner_loop) { by.entry(&c.edge).or_default().push((*f, c.sense)); } }
    let mut next: Vec<Vec<(usize, bool)>> = vec![vec![]; faces.len()];
    for l in by.values() { if let [(f, a), (g, b)] = l[..] { if f == g { if a == b { return false; } continue; } next[f].push((g, a == b)); next[g].push((f, a == b)); } }
    let mut over: Vec<Option<bool>> = vec![None; faces.len()];
    over[0] = Some(false);
    let mut row = vec![0];
    while let Some(f) = row.pop() {
        let me = over[f] == Some(true);
        for (g, differs) in &next[f] { let it = me != *differs; match over[*g] { None => { over[*g] = Some(it); row.push(*g); } Some(o) if o != it => return false, _ => {} } }
    }
    let l: Vec<usize> = faces.iter().zip(&over).filter(|f| *f.1 == Some(true)).map(|f| *f.0).collect();
    over_all(t, &l);
    true
}
/// Turns faces over.
fn over_all(t: &mut Topology, faces: &[usize]) {
    let ids: HashSet<FaceId> = faces.iter().map(|f| t.faces[*f].id.clone()).collect();
    if ids.is_empty() { return; }
    for f in faces { t.faces[*f].sense = turned(t.faces[*f].sense); }
    let mut own: HashSet<LoopId> = HashSet::new();
    for l in &mut t.loops { if ids.contains(&l.face) { own.insert(l.id.clone()); let mut r = l.coedges().to_vec(); r.reverse(); let _ = l.replace_ring(r, vec![]); } }
    for c in &mut t.coedges { if own.contains(&c.owner_loop) { c.sense = turned(c.sense); } }
}
/// The same body inside out.
pub fn inside_out(t: &mut Topology) { let l: Vec<usize> = (0..t.faces.len()).collect(); over_all(t, &l); }
