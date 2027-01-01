//! Surfaces: along lines, out of faces and flat shapes, sewn together, and made solid.
use ecad_say::{Said, say};
use kern_script::kernel::Join;
use super::*;
use super::net::join;
use app_doc::steps::{Extend, Patch, Pick, Ruled, Sew, Sheet, Thicken};

impl Run<'_> {
    /// Every way that lines of a sketch form, open or closed, as if it were the outline of a shape.
    pub(super) fn threads(&self, id: u32, plan: &Plan, wanted: &[app_doc::steps::Region], lines: &[u32]) -> Do<Vec<Shape>> {
        let list = self.along(id, plan, wanted, lines)?;
        let Some(rows) = crate::shape::rows(&list) else { return no(say!("Its lines branch. Pick the lines that form one way")) };
        let mut out: Vec<Vec<(u32, Piece)>> = vec![];
        for (n, p) in rows {
            match out.last_mut() {
                // a new one begins where the last one is closed or does not go on
                Some(l) if !p.is_full() && l[l.len() - 1].1.end().dist(p.start()) < 1e-6 && (l.len() == 1 && !l[0].1.is_full() || l[l.len() - 1].1.end().dist(l[0].1.start()) >= 1e-6) => l.push((n, p)),
                _ => out.push(vec![(n, p)]),
            }
        }
        Ok(out.into_iter().map(|outer| Shape { outer, holes: vec![] }).collect())
    }

    pub(super) fn skin(&mut self, s: &Step, q: &Sheet) -> Do<()> {
        if q.of == 0 && q.faces.is_empty() { return no(say!("Pick faces, or a closed shape of a sketch")); }
        let mut from = 0;
        let d = self.num(&q.d)?;
        if !q.faces.is_empty() {
            let found = self.faces(s.id, &q.faces)?;
            self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
            for (b, faces) in &found {
                let (body, key) = (self.bodies[*b].body.clone(), self.bodies[*b].key);
                let key = faces.iter().fold(Mix::new("take").key(key), |m, i| m.int(number(*i))).done();
                let mut of = self.op(key, 0, |cx| Occt.take(cx, &body, faces))?;
                if d.abs() > 1e-9 { of = of.iter().map(|m| self.aside(m, d, 0)).collect::<Do<_>>()?; }
                // with names of their own, so that they are not mixed up with the faces they were taken from
                let new = self.copies(s.id, &of, &[Transform::IDENTITY], &mut from)?.into_iter().flatten().collect();
                self.blend(s, new, &Blend::Skin)?;
            }
        }
        if q.of != 0 {
            let flat = self.flat(q.of)?;
            let shapes = self.shapes(s.id, &flat.plan, &q.shapes)?;
            let f = self.eng.own(s.id, 0);
            let new = shapes.iter().map(|x| self.one(x.mix(Mix::new("flat").frame(&flat.frame).int(f)).done(), f, |cx| Occt.flat(cx, &x.profile(flat.frame)))).collect::<Do<Vec<_>>>()?;
            let new = if d.abs() > 1e-9 { new.iter().map(|m| self.aside(m, d, f)).collect::<Do<_>>()? } else { new };
            self.know_pieces(f, &new)?;
            self.did.frame = Some(flat.frame);
            self.did.shapes = shapes;
            self.blend(s, new, &Blend::Skin)?;
        }
        Ok(())
    }

    fn aside(&self, m: &Made, d: f64, f: u32) -> Do<Made> { self.one(Mix::new("aside").key(m.key).num(d).int(f).done(), f, |cx| Occt.offset(cx, &m.body, d)) }

    /// Surfaces go on beyond their open edges. Their faces keep their names.
    pub(super) fn extend(&mut self, s: &Step, q: &Extend) -> Do<()> {
        if q.edges.is_empty() && q.bodies.is_empty() { return no(say!("Pick open edges, or a surface for all of its edges")); }
        let d = self.num(&q.d)?;
        if d.abs() < 1e-6 { return Err(Fault::new(say!("The distance has to be more or less than zero")).fix(say!("Use 10"), Mend::Set(at(s.id, "d"), 10.0)).into()); }
        let why = say!("Its faces are moved with Extrude");
        let mut on: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if !q.edges.is_empty() { on = self.edges(s.id, &q.edges.iter().map(|e| Pick::Edge(*e)).collect::<Vec<_>>())?; }
        if !q.bodies.is_empty() { for i in self.sheets(&q.bodies, why.clone())? { on.insert(i, vec![]); } }
        self.sheets(&on.keys().map(|i| self.bodies[*i].id).collect::<Vec<_>>(), why)?;
        self.did.on = on.iter().map(|(i, e)| (self.bodies[*i].id, e.clone())).collect();
        let f = self.eng.own(s.id, 0);
        let change = on.par_iter().map(|(i, e)| {
            let b = &self.bodies[*i];
            let key = e.iter().fold(Mix::new("extend").key(b.key).num(d).int(f), |m, i| m.int(number(*i))).done();
            Ok((*i, vec![self.one(key, f, |cx| Occt.extend(cx, &b.body, e, d))?]))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    /// The edges that were picked, and all open edges of these surfaces, by the body they are on.
    fn rims(&mut self, id: u32, edges: &[app_doc::Edge], bodies: &[Name], why: Said) -> Do<BTreeMap<usize, Vec<usize>>> {
        let mut on: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if !edges.is_empty() { on = self.edges(id, &edges.iter().map(|e| Pick::Edge(*e)).collect::<Vec<_>>())?; }
        let mut said: Vec<(Name, Vec<usize>)> = on.iter().map(|(i, e)| (self.bodies[*i].id, e.clone())).collect();
        if !bodies.is_empty() {
            for i in self.sheets(bodies, why.clone())? {
                let open: Vec<usize> = self.bodies[i].body.edges()?.iter().enumerate().filter(|(_, e)| e.faces[0] == e.faces[1]).map(|e| e.0).collect();
                if open.is_empty() { return no(say!("This surface has no opening")); }
                on.insert(i, open);
                let id = self.bodies[i].id;
                said.retain(|x| x.0 != id);
                said.push((id, vec![]));
            }
        }
        self.did.on = said;
        Ok(on)
    }

    /// Strips of straight lines along edges. On open edges of a surface they are sewn to it if they should be.
    pub(super) fn ruled(&mut self, s: &Step, q: &Ruled) -> Do<()> {
        if q.edges.is_empty() && q.bodies.is_empty() { return no(say!("Pick edges, or a surface for all of its open edges")); }
        let d = self.num(&q.d)?;
        if !(d > 1e-6) { return Err(Fault::new(say!("The length has to be more than zero")).fix(say!("Use 10"), Mend::Set(at(s.id, "d"), 10.0)).into()); }
        let angle = self.num(&q.angle)?;
        if angle.abs() > 180.0 { return Err(Fault::new(say!("The angle can be half a turn at most")).fix(say!("Use 90°"), Mend::Set(at(s.id, "angle"), 90.0)).into()); }
        let way = match &q.dir { Some(a) => { let v = self.axis(a, Vec3::ZERO)?.1; Some(if q.flip { -v } else { v }) } None => None };
        let on = self.rims(s.id, &q.edges, &q.bodies, say!("Pick its edges"))?;
        self.did.axes = way.iter().map(|v| (Vec3::ZERO, *v)).collect();
        let f = self.eng.own(s.id, 0);
        let made = on.par_iter().map(|(i, e)| {
            let b = &self.bodies[*i];
            let m = Mix::new("ruled").key(b.key).nums([d, angle]).int(u32::from(q.other)).int(f);
            let m = m.nums(way.iter().flat_map(|v| [v.x, v.y, v.z]));
            let key = e.iter().fold(m, |m, i| m.int(number(*i))).done();
            let out = self.op(key, f, |cx| Occt.ruled(cx, &b.body, e, way, d, angle.to_radians(), q.other)).map_err(|e| {
                let Stop::Fault(mut f) = e else { return e };
                if let Some(m) = self.eng.store.why(key).and_then(|e| crate::fault::most(&e)) { *f = f.clone().fix(say!("Use {}", mm(m)), Mend::Set(at(s.id, "d"), m)); }
                Stop::Fault(f)
            })?;
            Ok((*i, key, out))
        }).collect::<Do<Vec<_>>>()?;
        self.know_pieces(f, &made.iter().flat_map(|m| m.2.iter().cloned()).collect::<Vec<_>>())?;
        let (mut change, mut alone) = (vec![], vec![]);
        for (i, key, out) in made {
            let b = &self.bodies[i].body;
            // a third face at an edge would not be a surface any more
            let open = b.sheet && { let all = b.edges()?; on[&i].iter().all(|e| all.get(*e).is_some_and(|e| e.faces[0] == e.faces[1])) };
            if !q.sew || !open { alone.extend(out); continue; }
            let key = Mix::new("edged").key(key).int(f).done();
            let all: Vec<&Body> = std::iter::once(b).chain(out.iter().map(|m| &m.body)).collect();
            change.push((i, self.op(key, f, |cx| Occt.sew(cx, &all, 0.01))?));
        }
        self.settle(s.id, change, vec![])?;
        self.blend(s, alone, &Blend::Skin)
    }

    /// A surface over openings, sewn to the surfaces around them if it should be.
    pub(super) fn patch(&mut self, s: &Step, q: &Patch) -> Do<()> {
        if q.edges.is_empty() && q.bodies.is_empty() { return no(say!("Pick the open edges around an opening, or a surface for all of its openings")); }
        let bulge = if q.follows() { self.num(&q.bulge)? / 100.0 } else { 1.0 };
        if !(bulge > 1e-3) { return Err(Fault::new(say!("The bulge has to be more than zero")).fix(say!("Use 100"), Mend::Set(at(s.id, "bulge"), 100.0)).into()); }
        let on = self.rims(s.id, &q.edges, &q.bodies, say!("Pick the edges of an opening in it"))?;
        // the edges that go over in a way of their own
        let mut odd: BTreeMap<(usize, usize), Join> = BTreeMap::new();
        for (e, how) in &q.odd { odd.insert(self.edge(e)?, join(how)); }
        let usual = join(&q.usual());
        let how = |i: usize, e: usize| odd.get(&(i, e)).copied().unwrap_or(usual);
        let mut inner = vec![];
        for of in &q.through { inner.push(self.one_way(s.id, *of)?); }
        self.did.leads.clone_from(&inner);
        for (i, e) in &on {
            let all = self.bodies[*i].body.edges()?;
            if e.iter().any(|k| all.get(*k).is_some_and(|e| e.faces[0] != e.faces[1]) && how(*i, *k) != Join::Touch) { return no(say!("Two faces meet in this edge, so a smooth patch cannot know which one to follow. Choose Position")); }
        }
        self.did.joins = on.iter().flat_map(|(i, e)| {
            let of = |j: Join| e.iter().copied().filter(|e| how(*i, *e) == j).collect::<Vec<_>>();
            [(Join::Touch, app_doc::steps::Joint::Touch), (Join::Tangent, app_doc::steps::Joint::Flow), (Join::Curved, app_doc::steps::Joint::Bend)].map(|(j, w)| (self.bodies[*i].id, of(j), w))
        }).filter(|w| !w.1.is_empty()).collect();
        let f = self.eng.own(s.id, 0);
        let key = on.iter().fold(Mix::new("patch").num(bulge).int(f), |m, (i, e)| e.iter().fold(m.key(self.bodies[*i].key).int(number(e.len())), |m, e| m.int(number(*e)).int(how(*i, *e) as u32)));
        let key = inner.iter().fold(key, |m, p| m.text(&format!("{p:?}"))).done();
        let made = {
            let ways: Vec<(usize, Vec<usize>, Join)> = on.iter().flat_map(|(i, e)| [Join::Touch, Join::Tangent, Join::Curved].map(|j| (*i, e.iter().copied().filter(|e| how(*i, *e) == j).collect::<Vec<_>>(), j))).filter(|w| !w.1.is_empty()).collect();
            let rims: Vec<(&Body, &[usize], Join)> = ways.iter().map(|(i, e, j)| (&self.bodies[*i].body, &e[..], *j)).collect();
            self.op(key, f, |cx| Occt.patch(cx, &rims, &[], &inner, bulge))?
        };
        self.know_pieces(f, &made)?;
        let around: Vec<usize> = on.keys().copied().filter(|i| self.bodies[*i].body.sheet).collect();
        if !q.sew || around.is_empty() { return self.blend(s, made, &Blend::Skin); }
        let key = Mix::new("patched").key(key).int(f).done();
        let out = {
            let all: Vec<&Body> = around.iter().map(|i| &self.bodies[*i].body).chain(made.iter().map(|m| &m.body)).collect();
            self.op(key, f, |cx| Occt.sew(cx, &all, 0.01))?
        };
        let mut out = Some(out);
        self.settle(s.id, around.iter().map(|i| (*i, out.take().unwrap_or_default())).collect(), vec![])
    }

    /// The surfaces with these names. What is solid already is refused, and `why` says what it would need instead.
    pub(super) fn sheets(&self, all: &[Name], why: Said) -> Do<Vec<usize>> {
        let v = self.named(all)?;
        if v.is_empty() { return no(if self.bodies.iter().any(|b| b.body.sheet) { say!("Pick the surfaces first") } else { say!("There is no surface yet. Make one first, for example an extrude with the result Surface") }); }
        if let Some(i) = v.iter().find(|i| !self.bodies[**i].body.sheet) { let n = self.part.look(self.bodies[*i].id).name; return no(if n.trim().is_empty() { say!("This body is solid already") } else { say!("{n} is solid already") }.sentence().then(why, " ")); }
        Ok(v)
    }

    pub(super) fn thicken(&mut self, s: &Step, q: &Thicken) -> Do<()> {
        let on = self.sheets(&q.bodies, say!("Only a surface gets a thickness, a solid is hollowed with Shell"))?;
        let t = self.size(s.id, "t", &q.t, 2.0)?;
        let (front, back) = match q.stands { Stands::Out => (t, 0.0), Stands::In => (0.0, t), Stands::Middle => (t / 2.0, t / 2.0) };
        self.did.on = on.iter().map(|i| (self.bodies[*i].id, vec![])).collect();
        let f = self.eng.own(s.id, 0);
        let made = on.par_iter().map(|i| {
            let b = &self.bodies[*i];
            self.one(Mix::new("thicken").key(b.key).nums([front, back]).int(f).done(), f, |cx| Occt.thicken(cx, &b.body, front, back)).map_err(|e| {
                let Stop::Fault(f) = e else { return e };
                if !f.why.contains("too tightly") { return Stop::Fault(f); }
                // on the other side there may be room
                let other = match q.stands { Stands::Out => Stands::In, Stands::In => Stands::Out, Stands::Middle => return Stop::Fault(f) };
                Stop::Fault(Box::new(f.fix(say!("Put it on the other side"), Mend::Stand(s.id, other))))
            })
        }).collect::<Do<Vec<_>>>()?;
        self.know_pieces(f, &made)?;
        if q.result != Blend::New && q.result != Blend::Skin {
            self.settle(s.id, on.iter().map(|i| (*i, vec![])).collect(), vec![])?;
            return self.blend(s, made, &q.result);
        }
        self.tools.entry(s.id).or_default().extend(made.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: Blend::New }));
        self.settle(s.id, on.into_iter().zip(made).map(|(i, m)| (i, vec![m])).collect(), vec![])
    }

    pub(super) fn sew(&mut self, s: &Step, q: &Sew) -> Do<()> {
        let on = self.sheets(&q.bodies, say!("Solids are joined with Combine"))?;
        let gap = self.size(s.id, "gap", &q.gap, 0.01)?;
        self.did.on = on.iter().map(|i| (self.bodies[*i].id, vec![])).collect();
        let f = self.eng.own(s.id, 0);
        let key = on.iter().fold(Mix::new("sew").num(gap).int(f), |m, i| m.key(self.bodies[*i].key)).done();
        let of: Vec<&Body> = on.iter().map(|i| &self.bodies[*i].body).collect();
        let out = self.op(key, f, |cx| Occt.sew(cx, &of, gap))?;
        if out.iter().all(|m| m.body.sheet) && on.len() == 1 { return no(say!("It is still open: a surface becomes solid by itself only where it is closed all round. Pick the surfaces that close it, or give it a thickness")); }
        let mut out = Some(out);
        self.settle(s.id, on.iter().map(|i| (*i, out.take().unwrap_or_default())).collect(), vec![])
    }
}
