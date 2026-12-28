//! Lines of a drawing that are edges of the part: they go where the edges go.
use crate::fault::{Do, Fault, Mend};
use crate::run::Run;
use crate::{Plan, Solid};
use app_doc::names::Edge;
use app_sketch::{Ask, ConKind, Entity, EntityId, Piece, Point2, PointId, Refusal, Sketch};
use kern_math::{Frame, Vec3};
use kern_occt::show::trace;
use kern_script::kernel::{EdgeKind, KResult};
use std::sync::Arc;

/// An edge as it is seen straight from above on a flat place, and how far above it lies on average. `None` for one that is
/// neither straight nor round there.
pub fn on_paper(s: &Solid, edge: usize, f: &Frame) -> KResult<Option<(Piece, f64)>> {
    let Some(e) = s.body.edges()?.get(edge) else { return Ok(None) };
    let p = trace(&s.body, edge);
    let (Some(first), Some(last)) = (p.first(), p.last()) else { return Ok(None) };
    let tidy = |v: f64| (v * 1e9).round() / 1e9 + 0.0;
    let flat = |q: Vec3| { let q = f.to_local(q); Point2::new(tidy(q.x), tidy(q.y)) };
    let high = (f.to_local(*first).z + f.to_local(*last).z) / 2.0;
    let (a, b) = (flat(*first), flat(*last));
    Ok(match e.kind {
        EdgeKind::Line { .. } => (a.dist(b) > 1e-6).then_some((Piece::Line { a, b }, high)),
        EdgeKind::Circle { center, axis, r } if axis.cross(f.z()).norm() < 1e-7 => {
            let c = flat(center);
            let full = first.dist(*last) < 1e-7;
            // a short way along it tells which way round it goes
            let left = (a - c).cross(flat(p[p.len() / 6]) - c) > 0.0;
            Some((if full { Piece::circle(c, r) } else { Piece::Arc { a, b, c, r, left, full } }, high))
        }
        _ => None,
    })
}

/// Takes an edge into a drawing. Its ends stay where they are put, and move only when the edge does.
pub fn take(sk: &mut Sketch, g: &Piece, help: bool) -> Result<EntityId, Refusal> {
    // where neighbours meet they share a point
    let at = |sk: &mut Sketch, p: Point2| -> Result<PointId, Refusal> {
        if let Some(q) = sk.fixed().iter().copied().find(|q| *q != PointId::ORIGIN && sk.point(*q).is_some_and(|x| x.dist(p) < 1e-6)) { return Ok(q); }
        let q = sk.add_point(p)?;
        sk.set_fixed(q, true);
        Ok(q)
    };
    let id = match *g {
        Piece::Line { a, b } => { let (a, b) = (at(sk, a)?, at(sk, b)?); sk.line(a, b)? }
        Piece::Arc { c, r, full: true, .. } => { let c = at(sk, c)?; let id = sk.circle(c, r)?; sk.tie(Ask::from(ConKind::Dia(id)).value(2.0 * r).quiet())?; id }
        Piece::Arc { a, b, c, left, .. } => { let (a, b) = if left { (a, b) } else { (b, a) }; let (c, a, b) = (at(sk, c)?, at(sk, a)?, at(sk, b)?); sk.arc(c, a, b)? }
    };
    sk.set_help(id, help);
    Ok(id)
}

/// Moves a line to where its edge is now. `None` if the edge is of another kind now, else whether anything moved. Ends that
/// were cut off or drawn on are not those of the edge any more, and stay.
fn lead(sk: &mut Sketch, e: EntityId, g: &Piece) -> Option<bool> {
    let go = |sk: &mut Sketch, p: PointId, to: Point2| p != PointId::ORIGIN && sk.fixed().contains(&p) && sk.point(p).is_some_and(|q| q.dist(to) > 1e-7) && sk.move_point(p, to).is_ok();
    Some(match (sk.entity(e)?, *g) {
        (Entity::Line { a, b }, Piece::Line { a: p, b: q }) => {
            // the same way round as before
            let (p, q) = if (sk.point(b)? - sk.point(a)?).dot(q - p) < 0.0 { (q, p) } else { (p, q) };
            go(sk, a, p) | go(sk, b, q)
        }
        (Entity::Circle { c, r: old }, Piece::Arc { c: to, r, full: true, .. }) => {
            let wide = (old - r).abs() > 1e-7;
            if wide {
                sk.set_radius(e, r).ok()?;
                let own = sk.constraints().iter().find(|k| k.quiet && k.kind == ConKind::Dia(e)).map(|k| k.id);
                if let Some(k) = own { sk.set_value(k, 2.0 * r).ok()?; }
            }
            go(sk, c, to) | wide
        }
        (Entity::Arc { c, a, b }, Piece::Arc { a: p, b: q, c: m, left, full: false, .. }) => { let (p, q) = if left { (p, q) } else { (q, p) }; go(sk, c, m) | go(sk, a, p) | go(sk, b, q) }
        _ => return None,
    })
}

impl Run<'_> {
    /// The drawing of a sketch with all lines that are edges of the part where these are now.
    pub fn follow(&self, id: u32, ties: &[(u32, Edge)], f: &Frame, plan: Arc<Plan>) -> Do<Arc<Plan>> {
        let mut sk = plan.sketch.clone();
        let (mut lost, mut moved) = (vec![], false);
        for (i, (line, edge)) in ties.iter().enumerate() {
            let e = EntityId::new(*line);
            if sk.entity(e).is_none() { continue; }
            let now = match self.edge(edge) { Ok((b, k)) => on_paper(&self.bodies[b], k, f)?, Err(_) => None };
            match now.and_then(|g| lead(&mut sk, e, &g.0)) { Some(m) => moved |= m, None => lost.push(i) }
        }
        if !lost.is_empty() { self.remark(Fault::new(if lost.len() == 1 { "An edge that it follows is gone".into() } else { format!("{} edges that it follows are gone", lost.len()) }).fix(if lost.len() == 1 { "Keep the line, let go of the edge" } else { "Keep the lines, let go of the edges" }, Mend::Drop(id, lost))); }
        if !moved { return Ok(plan); }
        if !sk.solve().ok { self.remark(Fault::new("The drawing cannot follow the part any further: its sizes and rules do not allow it")); return Ok(plan); }
        Ok(Arc::new(Plan::of(sk)))
    }
}
