//! Ribs: a line becomes a wall that grows until the part stops it. Its ends run on to the part by themselves.
use ecad_say::say;
use super::*;
use app_doc::steps::{Grows, Rib, Stands};
use app_sketch::rib::{beside, next_to, run_on};

impl Run<'_> {
    pub(super) fn rib(&mut self, s: &Step, e: &Rib) -> Do<()> {
        if self.bodies.is_empty() { return no(say!("There is nothing solid yet that a rib could hold on to")); }
        let flat = self.flat(e.of)?;
        let frame = flat.frame;
        let lines = self.along(s.id, &flat.plan, &[], &e.lines)?;
        let t = self.size(s.id, "t", &e.t, 2.0)?;
        let taper = self.num(&e.taper)?;
        if !(0.0..=45.0).contains(&taper) { return Err(Fault::new(say!("The draft of a rib has to be between 0° and 45°")).fix(say!("Use 1°"), Mend::Set(at(s.id, "taper"), 1.0)).into()); }
        // how far everything reaches, seen from the sketch
        let (mut near, mut room) = (Aabb3::EMPTY, Aabb3::EMPTY);
        for b in &self.bodies {
            let b = Self::bounds(&b.body)?;
            room = room.union(b);
            for i in 0..8 { let p = frame.to_local(Vec3::new(if i & 1 == 0 { b.min.x } else { b.max.x }, if i & 2 == 0 { b.min.y } else { b.max.y }, if i & 4 == 0 { b.min.z } else { b.max.z })); near = near.include(p); }
        }
        for (_, l) in &lines { let (a, b) = l.bounds(); for q in [a, b] { let p = Vec3::new(q.x, q.y, 0.0); near = near.include(p); room = room.include(frame.to_world(p)); } }
        let (lo, hi) = (near.min, near.max);
        // in steps, so that it stays the same while the part only grows a little
        let step = |v: f64| (v / 10.0).round() * 10.0;
        let (centre, r) = (Point2::new(step((lo.x + hi.x) / 2.0), step((lo.y + hi.y) / 2.0)), ((lo.dist(hi) + t) / 10.0).ceil() * 10.0 + 20.0);
        let turned = |why: ecad_say::Said| -> Stop { Fault::new(why).fix(say!("Other way"), Mend::Flip(s.id)).into() };
        let (tools, spots) = match e.grows {
            Grows::Down => {
                let dir: f64 = if e.flip { 1.0 } else { -1.0 };
                let deep = if e.flip { hi.z } else { -lo.z };
                if deep < 1e-6 { return Err(turned(say!("There is nothing on this side for the rib to stand on"))); }
                let far = (deep / 10.0).ceil() * 10.0 + 20.0;
                let shapes = self.wall(s.id, &run_on(&lines, 4.0 * r), t, &e.stands)?;
                let tools = self.pull(s, &frame, &shapes, ((dir * far).min(0.0), (dir * far).max(0.0)), -taper, 0.0)?;
                let side = match e.stands { Stands::Middle => 0.0, _ => t / 2.0 };
                // the wall of a row that was turned round stands on the other side
                let l = if e.stands == Stands::Middle { lines.clone() } else { crate::shape::rows(&lines).unwrap_or_else(|| lines.clone()) };
                let spots = beside(&l, e.stands == Stands::In, side).into_iter().map(|p| frame.to_world(Vec3::new(p.x, p.y, dir * 1e-3))).collect::<Vec<_>>();
                self.did = Did { frame: Some(frame), shapes, span: Some((0.0, dir * far)), ..Did::default() };
                (tools, spots)
            }
            Grows::Along => {
                let row = crate::shape::rows(&lines).ok_or_else(|| Fault::new(say!("Lines that branch have no side to grow to")).fix(say!("Grow it away from the sketch"), Mend::Grow(s.id, Grows::Down)))?;
                let cells = next_to(&row, !e.flip, centre, r).ok_or_else(|| Fault::new(say!("A closed line has no side to grow to")).fix(say!("Grow it away from the sketch"), Mend::Grow(s.id, Grows::Down)))?;
                let shapes: Vec<Shape> = cells.iter().map(Shape::of).collect();
                let span = match e.stands { Stands::Middle => (-t / 2.0, t / 2.0), Stands::In => (0.0, t), Stands::Out => (-t, 0.0) };
                let mut tools = self.pull(s, &frame, &shapes, span, 0.0, 0.0)?;
                if taper > 1e-9 {
                    // thinnest at its line, thicker towards the part
                    let ends = (row[0].1.start(), row[row.len() - 1].1.end());
                    let u = (ends.1 - ends.0).normalized().ok_or_else(|| Fault::new(say!("Draft needs a line with two ends")).fix(say!("Leave the draft away"), Mend::Set(at(s.id, "taper"), 0.0)))?;
                    let g = u.perp() * if e.flip { -1.0 } else { 1.0 };
                    let top = row.iter().flat_map(|l| l.1.trace(0.0, 1.0)).map(|p| (p - ends.0).dot(g)).fold(f64::MAX, f64::min);
                    let o = ends.0 + g * top;
                    let rest = Frame::new(frame.to_world(Vec3::new(o.x, o.y, 0.0)), frame.dir_to_world(Vec3::new(g.x, g.y, 0.0)), frame.z()).ok_or_else(|| Fault::new(say!("This draft cannot be made here")))?;
                    let f = self.eng.own(s.id, 0);
                    tools = tools.into_iter().map(|m| self.sized(Mix::new("rib draft").key(m.key).num(taper).frame(&rest).done(), f, s.id, "taper", |_| None, |cx| {
                        let sides: Vec<usize> = lies(&m.body)?.iter().enumerate().filter(|(_, l)| matches!(l.sits, Sits::Plane { n, .. } if n.cross(frame.z()).norm() < 1e-6)).map(|l| l.0).collect();
                        Occt.draft(cx, &m.body, &sides, &rest, -taper.to_radians())
                    })).collect::<Do<Vec<_>>>()?;
                }
                let mid = (span.0 + span.1) / 2.0;
                let spots = beside(&row, !e.flip, 1e-3).into_iter().map(|p| frame.to_world(Vec3::new(p.x, p.y, mid))).collect();
                self.did = Did { frame: Some(frame), shapes, span: Some(span), ..Did::default() };
                (tools, spots)
            }
        };
        let kept = self.held(s, tools, &spots, lines.len(), &room.inflate(t + 1e-2 * r))?;
        self.blend(s, kept, &Blend::Join)
    }

    /// What is left of a rib between its lines and the part. Pieces that run past the part are not held by it, and pieces behind
    /// a wall were not meant.
    fn held(&mut self, s: &Step, tools: Vec<Made>, spots: &[Vec3], lines: usize, room: &Aabb3) -> Do<Vec<Made>> {
        let f = self.eng.own(s.id, 0);
        let solids: Vec<(Body, Key)> = self.bodies.iter().map(|b| (b.body.clone(), b.key)).collect();
        let mut out = vec![];
        let (mut loose, mut any) = (0, false);
        for m in tools {
            let key = solids.iter().fold(Mix::new("rib").key(m.key), |k, b| k.key(b.1)).int(f).done();
            for p in self.op(key, f, |cx| Occt.boolean(cx, BoolOp::Difference, &[&m.body], &solids.iter().map(|b| &b.0).collect::<Vec<_>>()))? {
                let hit = kern_occt::inside(&p.body, spots)?;
                if !hit.contains(&true) { continue; }
                any = true;
                let b = Self::bounds(&p.body)?;
                if !b.is_empty() && room.include(b.min).include(b.max) == *room { out.push(p); continue; }
                // a line that is drawn on past the edge of the part is no loss, a whole one is
                loose += hit.chunks(spots.len() / lines.max(1)).filter(|l| l.iter().filter(|h| **h).count() * 2 > l.len()).count();
            }
        }
        if out.is_empty() { return Err(if any { Fault::new(say!("The rib runs past the part and finds no hold on this side")) } else { Fault::new(say!("The rib lies inside the part and adds nothing")) }.fix(say!("Other way"), Mend::Flip(s.id)).into()); }
        if loose > 0 { self.remark(Fault::new(say!("One of its lines finds no hold and was left out|{loose} of its lines find no hold and were left out"))); }
        Ok(out)
    }
}
