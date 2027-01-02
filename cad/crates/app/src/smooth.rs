//! Surfaces that go over into others: blends, nets of lines, edges that are moved, and what a click means to them.
use ecad_say::{Said, say, word};
use crate::tools::{Slot, Tool, running};
use crate::work::{Picked, Sel, Under, Work};
use app_ui::geom::Pt;
use app_doc::steps::*;
use app_doc::{Edge, Part};
use kern_math::Vec3;

/// What a field of these tools asks for.
pub fn asks(id: &str, s: Option<Slot>) -> Option<&'static str> {
    Some(match (id, s?) {
        ("blendsurface", Slot::From) => word!("Click the edge or the line where it begins"),
        ("blendsurface", Slot::By) => word!("Click the edge or the line where it ends"),
        ("blendsurface", Slot::Through) => word!("Click lines that lead it from one end to the other"),
        ("boundary", _) => word!("Click the lines around it and through it, in any order"),
        ("matchedge", Slot::Edges) => word!("Click the open edge that should move"),
        ("matchedge", _) => word!("Click the edge or the line it should meet"),
        ("untrim", _) => word!("Click the edge of a hole, or a surface for all that was cut away"),
        ("patch", Slot::Through) => word!("Click sketches or curves that it runs through"),
        ("loft", Slot::From) => word!("Click the edges where it begins"),
        ("loft", Slot::By) => word!("Click the edges where it ends"),
        ("trim", Slot::Bodies) => word!("Click the surface to trim"),
        ("trim", _) => word!("Click what trims it: a sketch, a surface or a plane"),
        _ => return None,
    })
}
/// Whether a field takes lines that are drawn, besides edges.
pub fn takes_lines(t: &Tool) -> bool { matches!((t.id, t.slot), ("blendsurface" | "boundary", _) | ("matchedge", Some(Slot::By)) | ("patch", Some(Slot::Through)) | ("trim" | "split", Some(Slot::By))) }

/// How far two rows of points are from each other at their nearest.
fn apart(a: &[Vec3], b: &[Vec3]) -> f64 {
    let to = |p: Vec3, l: &[Vec3]| l.windows(2).map(|w| { let v = w[1] - w[0]; p.dist(w[0] + v * ((p - w[0]).dot(v) / v.dot(v).max(1e-18)).clamp(0.0, 1.0)) }).fold(f64::INFINITY, f64::min);
    a.iter().map(|p| to(*p, b)).chain(b.iter().map(|p| to(*p, a))).fold(f64::INFINITY, f64::min)
}

impl Work {
    /// The sketches and curves that a surface could run through.
    pub fn rail_under(&self, p: Pt, step: Option<u32>) -> Option<Under> {
        let mut of: Vec<u32> = self.free_sketches(false);
        of.extend(self.free_sketches(true));
        if let Some(s) = step.and_then(|id| self.part.step(id)) { for k in s.uses() { if self.part.step(k).is_some_and(|s| s.sketch().is_some()) && !of.contains(&k) { of.push(k); } } }
        self.line_under(p, &of, true).or_else(|| self.trail_under(p, step))
    }
    fn line_step(&self, s: &Sel) -> Option<u32> {
        let (Sel::Line(id, _) | Sel::Shape(id, _) | Sel::Step(id)) = s else { return None };
        (self.part.step(*id)?.sketch().is_some() || self.trails(*id).is_some()).then_some(*id)
    }
    /// What a click means as a line of a surface: a sketch, or an edge with those that run on from it. `now` takes the bodies as they stand,
    /// else as they were before the step in hand.
    pub fn rail_of(&self, s: &Sel, now: bool) -> Option<Rail> {
        if let Some(of) = self.line_step(s) { return Some(Rail { of, ..Default::default() }); }
        let Sel::Edge(e) = s else { return None };
        let edges = if now { let (n, i) = self.find_edge(e)?; running(&self.shown[n], i) } else { let (n, i) = self.edge_was(e)?; running(&self.before[n], i) };
        (!edges.is_empty()).then(|| Rail { edges, ..Default::default() })
    }
    fn on_body(&self, r: &Rail) -> Option<usize> { r.edges.first().and_then(|e| self.was(e)).map(|x| x.0) }
    /// Puts a line into a field for one: edges of the same body come together, a second click takes them out, anything else takes the place.
    pub fn put_rail(&self, had: &mut Rail, s: &Sel) -> Option<()> {
        let new = self.rail_of(s, false)?;
        if new.of != 0 { if had.of == new.of { *had = Rail { how: had.how.clone(), ..Default::default() }; } else { (had.edges, had.of) = (vec![], new.of); } return Some(()); }
        if had.of != 0 || self.on_body(had) != self.on_body(&new) { (had.of, had.edges) = (0, new.edges); return Some(()); }
        if new.edges.iter().all(|e| had.edges.contains(e)) { had.edges.retain(|e| !new.edges.contains(e)); } else { for e in new.edges { if !had.edges.contains(&e) { had.edges.push(e); } } }
        Some(())
    }
    /// The points of a line, one row for each piece of it.
    pub fn rail_pts(&self, r: &Rail) -> Vec<Vec<Vec3>> {
        if r.of != 0 {
            if let Some(t) = self.trails(r.of) { return t.iter().map(|t| t.1.clone()).collect(); }
            let Some(f) = self.built.as_ref().and_then(|b| b.flats.get(&r.of)) else { return vec![] };
            return self.lines_of(r.of, &[], &[]).iter().map(|l| l.1.trace(0.0, 1.0).into_iter().map(|p| f.frame.to_world(Vec3::new(p.x, p.y, 0.0))).collect()).collect();
        }
        r.edges.iter().filter_map(|e| self.was(e).or_else(|| self.find_edge(e))).filter_map(|(b, i)| self.before.get(b).or_else(|| self.shown.get(b))?.seen.mesh.edges.get(i).map(|e| e.pts.clone())).collect()
    }
    fn touches(&self, r: &Rail, l: &[Rail]) -> bool {
        let own = self.rail_pts(r);
        l.iter().any(|x| self.rail_pts(x).iter().any(|a| own.iter().any(|b| apart(a, b) < 0.1)))
    }
    /// A line of a net finds its family by itself: it crosses the lines of the other one. A second click takes it out.
    pub fn put_net(&self, q: &mut Net, slot: Slot, new: Rail) {
        for l in [&mut q.a, &mut q.b] {
            if let Some(i) = l.iter().position(|r| if new.of != 0 { r.of == new.of } else { new.edges.iter().any(|e| r.edges.contains(e)) }) { l.remove(i); return; }
        }
        let first = match (self.touches(&new, &q.a), self.touches(&new, &q.b)) { (true, false) => false, (false, true) => true, _ => slot != Slot::With };
        if first { q.a.push(new); } else { q.b.push(new); }
    }
    /// The lines that a step of this kind runs through, as points, for the stage.
    pub fn rail_lines(&self, d: &Does) -> Option<Vec<Vec<Vec3>>> {
        let all: Vec<Rail> = match d {
            Does::Span(q) => [&q.a, &q.b].into_iter().chain(&q.along).cloned().collect(),
            Does::Net(q) => q.a.iter().chain(&q.b).cloned().collect(),
            Does::Match(q) => vec![Rail { edges: q.edges.clone(), ..Default::default() }, q.to.clone()],
            Does::Loft(q) => vec![q.a.clone(), q.b.clone()],
            Does::Untrim(q) => vec![Rail { edges: q.edges.clone(), ..Default::default() }],
            _ => return None,
        };
        Some(all.iter().filter(|r| r.of == 0).flat_map(|r| self.rail_pts(r)).collect())
    }
    /// What stands in a field for a line.
    pub fn rail_says(&self, r: &Rail) -> Option<Said> {
        if r.of != 0 { return Some(Said::name(self.part.step(r.of)?.name.clone())); }
        match &r.edges[..] { [] => None, [e] => Some(crate::about::edge_name(self, e)), l => Some(say!("{} edges", l.len())) }
    }
    /// All edges of a patch, also those that came with a whole surface.
    pub fn patch_edges(&self, q: &Patch) -> Vec<Edge> {
        let mut v = q.edges.clone();
        for b in self.before.iter().filter(|b| q.bodies.contains(&b.solid.id)) { for i in (0..b.seen.mesh.edges.len()).filter(|i| b.is_rim(*i)) { if let Some(Pick::Edge(e)) = app_engine::pick_edge(&b.solid, i) { v.push(e); } } }
        v
    }

    /// How these tools begin, by what is picked.
    pub fn smooth_start(&self, id: &str, sel: &[Picked]) -> Option<Does> {
        let skins = self.skins();
        let body = |p: &Picked| self.body_of(&p.what).filter(|b| skins.contains(b));
        // each run of edges and each sketch once
        let mut rails: Vec<Rail> = vec![];
        for r in sel.iter().filter_map(|p| self.rail_of(&p.what, true)) { if !rails.iter().any(|q| q.of == r.of && (r.of != 0 || r.edges.iter().any(|e| q.edges.contains(e)))) { rails.push(r); } }
        Some(match id {
            "blendsurface" => {
                let mut l = rails.into_iter();
                Does::Span(Span { a: l.next().unwrap_or_default(), b: l.next().unwrap_or_default(), along: l.map(|r| Rail { how: Joint::Touch, ..r }).collect(), ..Default::default() })
            }
            "boundary" => { let mut q = Net::default(); for r in rails { self.put_net(&mut q, Slot::Through, r); } Does::Net(q) }
            "matchedge" => {
                let mut q = Match::default();
                for r in rails { let open = r.edges.first().and_then(|e| self.find_edge(e)).is_some_and(|(b, i)| self.shown[b].is_rim(i)); if q.edges.is_empty() && open { q.edges = r.edges; } else if q.to.is_empty() { q.to = r; } }
                Does::Match(q)
            }
            "untrim" => {
                let mut q = Untrim::default();
                for p in sel { match &p.what { Sel::Edge(e) => if let Some((n, i)) = self.find_edge(e).filter(|(n, i)| self.shown[*n].is_rim(*i)) { q.edges.extend(crate::tools::opening(&self.shown, n, i)); }, _ => if let Some(b) = body(p) && !q.bodies.contains(&b) { q.bodies.push(b); } } }
                if q.edges.is_empty() && q.bodies.is_empty() && skins.len() == 1 { q.bodies = skins; }
                Does::Untrim(q)
            }
            // the first surface is trimmed: by the sketch or the surface that is picked too, else by what can only be meant
            "trim" => {
                let mut l: Vec<app_doc::Body> = vec![];
                for b in sel.iter().filter_map(body) { if !l.contains(&b) { l.push(b); } }
                let of = sel.iter().find_map(|p| self.line_step(&p.what));
                let free = || { let mut l = self.free_sketches(false); l.extend(self.free_sketches(true)); l.into_iter().max_by_key(|k| self.part.index(*k)) };
                let mut q = Split { one: true, ..Default::default() };
                q.with = l.get(1).copied().filter(|_| of.is_none());
                q.of = of.or_else(|| q.with.is_none().then(free).flatten()).unwrap_or(0);
                if q.with.is_none() && q.of == 0 && l.len() == 1 && skins.len() == 2 { q.with = skins.iter().copied().find(|b| *b != l[0]); }
                q.bodies = l.first().copied().or_else(|| (skins.len() == 1).then(|| skins[0])).into_iter().collect();
                Does::Split(q)
            }
            _ => return None,
        })
    }
}

/// Changes how the surface goes over at one of its lines.
pub fn end_of(d: &mut Does, second: bool) -> Option<&mut Rail> {
    match d { Does::Span(Span { a, b, .. }) | Does::Loft(Loft { a, b, .. }) => Some(if second { b } else { a }), Does::Match(q) => Some(&mut q.to), _ => None }
}
/// The lines of a net that lie outside, as they stand: which family, which place in it.
pub fn outer(p: &Part, id: u32, order: &[Vec<usize>; 2]) -> Vec<(bool, usize)> {
    let Some(Does::Net(q)) = p.step(id).map(|s| &s.does) else { return vec![] };
    let mut v = vec![];
    for (second, l, o) in [(false, &q.a, &order[0]), (true, &q.b, &order[1])] {
        let o: Vec<usize> = if o.len() == l.len() { o.clone() } else { (0..l.len()).collect() };
        for i in o.first().into_iter().chain(o.last().filter(|_| o.len() > 1)) { if !l[*i].edges.is_empty() { v.push((second, *i)); } }
    }
    v
}
/// What each kind of join means, for those who know the other words.
pub const JOINTS: [(Joint, &str, &str); 3] = [(Joint::Touch, word!("Position"), word!("They only touch: G0")), (Joint::Flow, word!("Tangent"), word!("The same direction: G1, tangent")), (Joint::Bend, word!("Curvature"), word!("Also the same curvature, so that reflections run across: G2"))];
