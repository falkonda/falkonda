//! Surfaces that go over into others: from line to line, through nets of lines, edges that are moved onto others, and borders that come back.
use ecad_say::{code, Said, say, word};
use super::*;
use app_doc::steps::{Joint, Match, Net, Pick, Rail, Span, Untrim};
use kern_script::kernel::{Join, Line, Rail as Led};

/// A line to begin at: edges of a body, by its place in the list, or a path.
enum Lead { Edges(usize, Vec<usize>), Path(Path) }

pub(super) fn join(j: &Joint) -> Join { match j { Joint::Touch => Join::Touch, Joint::Flow => Join::Tangent, Joint::Bend => Join::Curved } }
/// Where the number for how far it keeps a direction stands.
type Pull = (&'static str, u32);

/// In which order lines stand along another one that crosses them.
fn standing(l: &[Vec<Vec3>], along: &[Vec3]) -> Vec<usize> {
    // the nearest place of a row of points to a piece of a line, as (distance, part of the piece)
    let near = |p: Vec3, a: Vec3, b: Vec3| { let d = b - a; let t = ((p - a).dot(d) / d.norm2().max(1e-18)).clamp(0.0, 1.0); (p.dist(a + d * t), t) };
    let at = |row: &Vec<Vec3>| {
        let mut best = (f64::INFINITY, 0.0);
        for (k, w) in along.windows(2).enumerate() {
            for p in row { let (d, t) = near(*p, w[0], w[1]); if d < best.0 { best = (d, k as f64 + t); } }
            for r in row.windows(2) { for (q, x) in [(w[0], 0.0), (w[1], 1.0)] { let (d, _) = near(q, r[0], r[1]); if d < best.0 { best = (d, k as f64 + x); } } }
        }
        best.1
    };
    let v: Vec<f64> = l.iter().map(at).collect();
    let mut o: Vec<usize> = (0..l.len()).collect();
    o.sort_by(|a, b| v[*a].total_cmp(&v[*b]));
    // the way round in which they were picked
    if o.first() > o.last() { o.reverse(); }
    o
}

impl Run<'_> {
    /// All lines of a sketch as one way, a curve in space, or lines that were projected.
    pub(super) fn one_way(&self, id: u32, of: u32) -> Do<Path> {
        if let Some(w) = self.ways.get(&of) { return Ok(w.path.clone()); }
        let name = || self.part.step(of).map_or(say!("a step that is gone"), |s| Said::name(s.name.clone()));
        if let Some(t) = self.trails.get(&of) {
            let [(_, l)] = &t[..] else { return no(say!("The lines of {} do not form one way", name())) };
            return Ok(Path { segs: vec![if let [a, b] = l[..] { Seg3::Line { a, b } } else { Seg3::Spline(l.clone()) }] });
        }
        let flat = self.flat(of)?;
        let mut l = self.threads(id, &flat.plan, &[], &[])?;
        if l.len() != 1 { return no(if l.is_empty() { say!("There is no line in {}", name()) } else { say!("The lines of {} do not form one way", name()) }); }
        Ok(l.remove(0).line(&flat.frame))
    }

    fn lead(&mut self, id: u32, q: &Rail, what: &str) -> Do<Lead> {
        if q.edges.is_empty() { return if q.of == 0 { no(say!("Pick {what}: edges, a sketch or a curve")) } else { let p = self.one_way(id, q.of)?; self.did.leads.push(p.clone()); Ok(Lead::Path(p)) }; }
        let on = self.edges(id, &q.edges.iter().map(|e| Pick::Edge(*e)).collect::<Vec<_>>())?;
        self.did.on.extend(on.iter().map(|(i, e)| (self.bodies[*i].id, e.clone())));
        let mut on = on.into_iter();
        let (Some((i, e)), None) = (on.next(), on.next()) else { return no(say!("The edges for {what} belong to different bodies. Stitch these first, or pick edges of one")) };
        Ok(Lead::Edges(i, e))
    }

    fn pulled(&self, id: u32, q: &Rail, (name, i): Pull) -> Do<f64> {
        if q.edges.is_empty() || q.how == Joint::Touch { return Ok(1.0); }
        let v = self.num(&q.pull)?;
        if (5.0..=1000.0).contains(&v) { return Ok(v / 100.0); }
        Err(Fault::new(say!("The pull goes from 5 % to 1000 %")).fix(say!("Use 100 %"), Mend::Set(At::Step(id, Which(name, i)), 100.0)).into())
    }

    fn led<'a>(&'a self, l: &'a Lead, q: &Rail, full: f64) -> Led<'a, Body> {
        match l {
            Lead::Edges(i, e) => Led { line: Line::Edges(&self.bodies[*i].body, e), join: join(&q.how), full },
            Lead::Path(p) => Led { line: Line::Path(p), join: Join::Touch, full },
        }
    }
    fn blended(&self, m: Mix, l: &Lead, q: &Rail, full: f64) -> Mix {
        match l {
            Lead::Edges(i, e) => e.iter().fold(m.key(self.bodies[*i].key).int(join(&q.how) as u32).num(full).int(number(e.len())), |m, e| m.int(number(*e))),
            Lead::Path(p) => m.text(&format!("{p:?}")),
        }
    }

    /// A surface through two families of lines, each with its place among the numbers of the step.
    fn webbed(&mut self, s: &Step, a: &[(&Rail, Pull, &str)], b: &[(&Rail, Pull, &str)]) -> Do<(Made, Vec<usize>)> {
        let mut all = [vec![], vec![]];
        for (l, out) in [a, b].into_iter().zip(&mut all) {
            for (i, (q, k, what)) in l.iter().enumerate() {
                let lead = self.lead(s.id, q, what)?;
                // only the first and the last one can go over into something
                let inner = i > 0 && i + 1 < l.len();
                let q = if inner { Rail { how: Joint::Touch, ..(*q).clone() } } else { (*q).clone() };
                out.push((lead, self.pulled(s.id, &q, *k)?, q));
            }
        }
        let f = self.eng.own(s.id, 0);
        let mut key = Mix::new("net").int(f);
        for v in &all { key = key.int(number(v.len())); for (l, full, q) in v { key = self.blended(key, l, q, *full); } }
        let made = {
            let across: Vec<Led<'_, Body>> = all[0].iter().map(|(l, full, q)| self.led(l, q, *full)).collect();
            let along: Vec<Led<'_, Body>> = all[1].iter().map(|(l, full, q)| self.led(l, q, *full)).collect();
            self.one(key.done(), f, |cx| Occt.net(cx, &across, &along))?
        };
        // the surfaces whose open edges it stands on
        let mut beside: Vec<usize> = vec![];
        for (l, ..) in all.iter().flatten() {
            if let Lead::Edges(i, e) = l && self.bodies[*i].body.sheet && !beside.contains(i) {
                let info = self.bodies[*i].body.edges()?;
                if e.iter().all(|e| info.get(*e).is_some_and(|e| e.faces[0] == e.faces[1])) { beside.push(*i); }
            }
        }
        beside.sort_unstable();
        Ok((made, beside))
    }

    /// Makes one of a new surface and those beside it. What closes becomes solid.
    fn sewn(&mut self, s: &Step, made: Vec<Made>, beside: &[usize]) -> Do<()> {
        if beside.is_empty() { return self.blend(s, made, &Blend::Skin); }
        let f = self.eng.own(s.id, 0);
        let key = made.iter().map(|m| m.key).chain(beside.iter().map(|i| self.bodies[*i].key)).fold(Mix::new("sewn").int(f), Mix::key).done();
        let out = {
            let all: Vec<&Body> = beside.iter().map(|i| &self.bodies[*i].body).chain(made.iter().map(|m| &m.body)).collect();
            self.op(key, f, |cx| Occt.sew(cx, &all, 0.01))?
        };
        let mut out = Some(out);
        self.settle(s.id, beside.iter().map(|i| (*i, out.take().unwrap_or_default())).collect(), vec![])
    }

    pub(super) fn span(&mut self, s: &Step, q: &Span) -> Do<()> {
        let along: Vec<(&Rail, Pull, &str)> = q.along.iter().map(|r| (r, ("", 0), word!("the lines along it"))).collect();
        let (made, beside) = self.webbed(s, &[(&q.a, ("pull", 0), word!("where it begins")), (&q.b, ("pull2", 0), word!("where it ends"))], &along)?;
        self.know_pieces(self.eng.own(s.id, 0), std::slice::from_ref(&made))?;
        self.sewn(s, vec![made], if q.sew { &beside } else { &[] })
    }

    pub(super) fn net(&mut self, s: &Step, q: &Net) -> Do<()> {
        // lines that all go one way are enough, whichever list they stand in
        let rows = |l: &'static str, v: &'_ [Rail]| -> Vec<(Rail, Pull)> { v.iter().enumerate().map(|(i, r)| (r.clone(), (l, i as u32))).collect() };
        let (mut a, mut b) = (rows("pull", &q.a), rows("pull2", &q.b));
        if a.is_empty() { std::mem::swap(&mut a, &mut b); }
        if a.len() < 2 && b.len() < 2 { return no(say!("Pick two lines or more that go the same way, and those that cross them")); }
        if a.len() < 2 { std::mem::swap(&mut a, &mut b); }
        // as they stand, and not as they were picked
        if !b.is_empty() {
            let way = |r: &mut Self, l: &[(Rail, Pull)]| l.iter().map(|q| r.seen_along(s.id, &q.0)).collect::<Do<Vec<_>>>();
            let (p, q) = (way(self, &a)?, way(self, &b)?);
            let (i, j) = (standing(&p, &q[0]), standing(&q, &p[0]));
            let put = |l: Vec<(Rail, Pull)>, o: &[usize]| -> Vec<(Rail, Pull)> { o.iter().map(|k| l[*k].clone()).collect() };
            (a, b) = (put(a, &i), put(b, &j));
        }
        fn named(l: &[(Rail, Pull)]) -> Vec<(&Rail, Pull, &'static str)> { l.iter().map(|(r, k)| (r, *k, word!("each line"))).collect() }
        let place = |l: &[(Rail, Pull)]| l.iter().map(|r| r.1.1 as usize).collect::<Vec<_>>();
        self.did.order = if a.first().is_some_and(|r| r.1.0 == "pull") { [place(&a), place(&b)] } else { [place(&b), place(&a)] };
        let (made, beside) = self.webbed(s, &named(&a), &named(&b))?;
        self.know_pieces(self.eng.own(s.id, 0), std::slice::from_ref(&made))?;
        self.sewn(s, vec![made], if q.sew { &beside } else { &[] })
    }

    /// The places along a line, roughly.
    fn seen_along(&mut self, id: u32, q: &Rail) -> Do<Vec<Vec3>> {
        let on = std::mem::take(&mut self.did);
        let l = self.lead(id, q, word!("each line"));
        self.did = on;
        Ok(match l? {
            Lead::Path(p) => crate::run::curve::seen(&p),
            Lead::Edges(i, e) => {
                let mut left: Vec<Vec<Vec3>> = e.iter().map(|e| trace(&self.bodies[i].body, *e)).filter(|l| l.len() > 1).collect();
                let mut row = left.pop().unwrap_or_default();
                while !left.is_empty() && !row.is_empty() {
                    let (a, b) = (row[0], row[row.len() - 1]);
                    let far = |l: &Vec<Vec3>| [l[0].dist(b), l[l.len() - 1].dist(b), l[l.len() - 1].dist(a), l[0].dist(a)];
                    let Some((k, w, _)) = left.iter().enumerate().flat_map(|(k, l)| far(l).into_iter().enumerate().map(move |(w, d)| (k, w, d))).min_by(|x, y| x.2.total_cmp(&y.2)) else { break };
                    let mut l = left.swap_remove(k);
                    if w % 2 == 1 { l.reverse(); }
                    if w < 2 { row.extend(l); } else { l.extend(row); row = l; }
                }
                row
            }
        })
    }

    /// A loft whose first or last line are edges of what is there already.
    pub(super) fn joined(&mut self, s: &Step, e: &Loft) -> Do<()> {
        let mid: Vec<Rail> = e.through.iter().map(|k| Rail { of: *k, ..Default::default() }).collect();
        let mut all: Vec<(&Rail, Pull, &str)> = vec![];
        if !e.a.is_empty() { all.push((&e.a, ("pull", 0), word!("where it begins"))); }
        all.extend(mid.iter().map(|r| (r, ("", 0), word!("its lines"))));
        if !e.b.is_empty() { all.push((&e.b, ("pull2", 0), word!("where it ends"))); }
        if all.len() < 2 { return no(say!("Pick a second one: a sketch, or edges that it ends at")); }
        let (skin, _) = self.webbed(s, &all, &[])?;
        let f = self.eng.own(s.id, 0);
        if s.skin() { self.know_pieces(f, std::slice::from_ref(&skin))?; return self.blend(s, vec![skin], &e.result); }
        // both ends are closed flat, or as tightly as their lines allow
        let open: Vec<usize> = skin.body.edges()?.iter().enumerate().filter(|(_, e)| e.faces[0] == e.faces[1]).map(|e| e.0).collect();
        let lids = self.op(Mix::new("lids").key(skin.key).int(f).done(), f, |cx| Occt.patch(cx, &[(&skin.body, &open, Join::Touch)], &[], &[], 1.0)).ok();
        let key = Mix::new("lidded").key(skin.key).int(f).done();
        let solid = match lids { Some(l) => self.op(key, f, |cx| Occt.sew(cx, &std::iter::once(&skin.body).chain(l.iter().map(|m| &m.body)).collect::<Vec<_>>(), 0.01)).ok(), None => None };
        let Some([m]) = solid.as_deref().filter(|m| m.iter().all(|m| !m.body.sheet)) else { return Err(Fault::new(say!("Its lines are open, so nothing solid can lie between them")).fix(say!("Make it a surface"), Mend::Result(s.id, Blend::Skin)).into()) };
        let m = m.clone();
        self.know_pieces(f, std::slice::from_ref(&m))?;
        self.blend(s, vec![m], &e.result)
    }

    pub(super) fn matched(&mut self, s: &Step, q: &Match) -> Do<()> {
        let why = || say!("Pick an open edge of a surface");
        if q.edges.is_empty() { return no(why()); }
        let Lead::Edges(i, edges) = self.lead(s.id, &Rail { edges: q.edges.clone(), ..Default::default() }, word!("the edge that moves"))? else { return no(why()) };
        self.sheets(&[self.bodies[i].id], say!("Only the open edge of a surface can move"))?;
        let to = self.lead(s.id, &q.to, word!("what it should meet"))?;
        let full = self.pulled(s.id, &q.to, ("pull", 0))?;
        let reach = self.num(&q.reach)?;
        if !(1.0..=100.0).contains(&reach) { return Err(Fault::new(say!("It reaches back over 1 % to 100 % of the face")).fix(say!("Use all of it"), Mend::Set(at(s.id, "reach"), 100.0)).into()); }
        let f = self.eng.own(s.id, 0);
        let key = edges.iter().fold(self.blended(Mix::new("match").key(self.bodies[i].key).num(reach).int(f), &to, &q.to, full), |m, e| m.int(number(*e))).done();
        let made = self.one(key, f, |cx| Occt.fit(cx, &self.bodies[i].body, &edges, &self.led(&to, &q.to, full), reach / 100.0))?;
        let other = match &to { Lead::Edges(o, _) if *o != i && q.sew && self.bodies[*o].body.sheet => Some(*o), _ => None };
        let Some(o) = other else { return self.settle(s.id, vec![(i, vec![made])], vec![]) };
        let key = Mix::new(code("match sewn")).key(made.key).key(self.bodies[o].key).int(f).done();
        let out = self.op(key, f, |cx| Occt.sew(cx, &[&made.body, &self.bodies[o].body], 0.01))?;
        self.settle(s.id, vec![(i, out), (o, vec![])], vec![])
    }

    pub(super) fn untrim(&mut self, s: &Step, q: &Untrim) -> Do<()> {
        if q.edges.is_empty() && q.bodies.is_empty() { return no(say!("Pick a surface, or the edges where something was cut away")); }
        let why = || say!("A solid has no open edges. Copy its faces with Surface first");
        let mut on: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if !q.edges.is_empty() { on = self.edges(s.id, &q.edges.iter().map(|e| Pick::Edge(*e)).collect::<Vec<_>>())?; }
        if !q.bodies.is_empty() { for i in self.sheets(&q.bodies, why())? { on.insert(i, vec![]); } }
        self.sheets(&on.keys().map(|i| self.bodies[*i].id).collect::<Vec<_>>(), why())?;
        self.did.on = on.iter().map(|(i, e)| (self.bodies[*i].id, e.clone())).collect();
        let f = self.eng.own(s.id, 0);
        let change = on.par_iter().map(|(i, e)| {
            let b = &self.bodies[*i];
            let key = e.iter().fold(Mix::new("untrim").key(b.key).int(f), |m, i| m.int(number(*i))).done();
            Ok((*i, vec![self.one(key, f, |cx| Occt.untrim(cx, &b.body, (!e.is_empty()).then_some(&e[..])))?]))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }
}
