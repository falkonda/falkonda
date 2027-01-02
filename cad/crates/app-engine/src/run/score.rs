//! Faces that are divided by lines, a plane or a surface. The body stays as it is.
use ecad_say::{Said, say};
use super::*;
use app_doc::steps::Score;
use app_sketch::Point2;
use kern_occt::Body as Solid3;
use kern_occt::show::{borders, called};

/// How far a line may be from another one to count as touching it.
const TOUCH: f64 = 1e-6;

/// Lines whose free ends go on straight until they meet another one, or for `far`. `None` if none has a free end.
fn led_on(lines: &[(u32, Piece)], far: f64) -> Option<Vec<(u32, Piece)>> {
    let mut out = lines.to_vec();
    for (i, (n, p)) in lines.iter().enumerate().filter(|l| !l.1.1.is_full()) {
        for (t, way) in [(0.0, -1.0), (1.0, 1.0)] {
            let (end, u) = p.at(t);
            let other = |j: usize| j != i;
            if lines.iter().enumerate().any(|(j, l)| other(j) && l.1.distance(end) < TOUCH) || p.start().dist(p.end()) < TOUCH { continue; }
            let Some(u) = u.normalized() else { continue };
            let ray = Piece::Line { a: end, b: end + u * (way * far) };
            let stop = lines.iter().flat_map(|l| app_sketch::meets(&ray, &l.1, 1e-7).collect::<Vec<Point2>>()).map(|q| q.dist(end)).filter(|d| *d > 10.0 * TOUCH).fold(far, f64::min);
            out.push((*n, Piece::Line { a: end, b: end + u * (way * stop) }));
        }
    }
    (out.len() > lines.len()).then_some(out)
}

impl Run<'_> {
    pub(super) fn score(&mut self, s: &Step, q: &Score) -> Do<()> {
        if q.faces.is_empty() { return no(say!("Pick the faces first")); }
        if q.of == 0 && q.by.is_none() && q.with.is_none() { return no(say!("Pick what divides them: lines of a sketch, a plane, a face or a surface")); }
        let found = self.faces(s.id, &q.faces)?;
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        if q.of != 0 {
            let flat = self.flat(q.of)?;
            let lines = self.along(s.id, &flat.plan, &[], &q.lines)?;
            let (z, up) = (flat.frame.z(), if q.flip { 1.0 } else { -1.0 });
            let (down, above) = (self.far(&flat.frame, -z)? + 1.0, self.far(&flat.frame, z)? + 1.0);
            // a little before the sketch, so that it counts as being on the face it is drawn on
            let span = if !q.one { (-down, above) } else if up > 0.0 { (-0.01, above) } else { (-down, 0.01) };
            let size = self.bodies.iter().map(|b| Self::bounds(&b.body)).collect::<Do<Vec<_>>>()?.iter().map(|b| b.size().norm() + (b.center() - flat.frame.origin()).norm()).fold(0.0, f64::max);
            let reach = (size / 10.0).ceil() * 20.0 + 10.0;
            let shapes = |l: Vec<(u32, Piece)>| -> Vec<Shape> { l.into_iter().map(|p| Shape { outer: vec![p], holes: vec![] }).collect() };
            let mut drawn = shapes(lines.clone());
            let mut done = self.scored(s, &found, &self.curtain(s, &flat.frame, &drawn, span)?, None);
            // a line that ends inside a face goes on straight
            if matches!(&done, Err(Stop::Fault(f)) if f.why.contains("ends inside")) && let Some(l) = led_on(&lines, reach) {
                drawn = shapes(l);
                done = self.scored(s, &found, &self.curtain(s, &flat.frame, &drawn, span)?, None);
            }
            let beside = |at: Vec3, into: Vec3, n: Vec3| {
                let p = flat.frame.to_local(at);
                let (q, d) = (Point2::new(p.x, p.y), flat.frame.dir_to_local(into));
                let Some((k, l)) = lines.iter().min_by(|a, b| a.1.distance(q).total_cmp(&b.1.distance(q))) else { return (0, false, false) };
                let (_, t) = l.at(l.nearest(q));
                (*k, t.x * d.y - t.y * d.x > 0.0, n.dot(z) < 0.0)
            };
            let done = done.and_then(|c| self.parted(s, c, beside));
            (self.did.frame, self.did.span, self.did.shapes) = (Some(flat.frame), Some(span), drawn);
            let change = done.map_err(|e| told(e, say!("The lines do not cross these faces"), say!("Close it, or lead it over the border")).map_or_else(|e| e, |f| if q.one { f.fix(say!("Other way"), Mend::Flip(s.id)).into() } else { f.into() }))?;
            return self.settle(s.id, change, vec![]);
        }
        let (blade, plane) = if let Some(b) = &q.with {
            let [o] = self.sheets(&[*b], say!("Pick a surface, a plane or a face to divide with"))?[..] else { return no(say!("The surface to divide with is gone")) };
            if found.contains_key(&o) { return no(say!("A surface cannot divide its own faces. Pick another one")); }
            (Some((o, (0..self.bodies[o].faces.len()).collect::<Vec<_>>())), None)
        } else if let Some(On::Face(f)) = &q.by && let (o, i) = self.face(f)? && !matches!(lies(&self.bodies[o].body)?[i].sits, Sits::Plane { .. }) {
            if found.get(&o).is_some_and(|l| l.contains(&i)) { return no(say!("A face cannot divide itself. Pick another one")); }
            (Some((o, vec![i])), None)
        } else { (None, Some(self.frame(q.by.as_ref().unwrap_or(&On::Top))?)) };
        self.did.frame = plane;
        self.did.sides = blade.iter().map(|(o, l)| (self.bodies[*o].id, l.clone())).collect();
        let by: Vec<(Solid3, Key, Vec<usize>)> = blade.into_iter().map(|(o, l)| (self.bodies[o].body.clone(), self.bodies[o].key, l)).collect();
        let what = if plane.is_some() { say!("The plane does not cross these faces") } else { say!("The surface does not cross these faces") };
        let skins: Vec<Sits> = by.iter().map(|(b, _, l)| Ok(lies(b)?.iter().enumerate().filter(|f| l.contains(&f.0)).map(|f| f.1.sits).collect::<Vec<_>>())).collect::<Do<Vec<_>>>()?.concat();
        let change = self.scored(s, &found, &by, plane).map_err(|e| told(e, what, say!("Make the surface larger with Extend")).map_or_else(|e| e, Stop::from))?;
        let change = self.parted(s, change, |at, into, _| {
            let n = plane.map(|p| p.z()).or_else(|| skins.iter().filter_map(|k| straight(k, at)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|a| a.0 < 1e-3).map(|a| a.1));
            (0, n.is_some_and(|n| n.dot(into) > 0.0), false)
        })?;
        self.settle(s.id, change, vec![])
    }

    /// Gives the parts of each face names of their own, so that they can be chosen one by one. The part that reaches the old border keeps
    /// the name the face had; the others are called after the lines around them and the side of these they lie on. `beside` says that for
    /// a place on a line, the way into the part there and the normal of the face.
    fn parted(&mut self, s: &Step, change: Vec<(usize, Vec<Made>)>, beside: impl Fn(Vec3, Vec3, Vec3) -> (u32, bool, bool)) -> Do<Vec<(usize, Vec<Made>)>> {
        let mut out = vec![];
        for (i, all) in change {
            let mut done = vec![];
            for m in all { let m = self.apart(s, m, &beside)?; done.push(m); }
            out.push((i, done));
        }
        Ok(out)
    }

    fn apart(&mut self, s: &Step, m: Made, beside: &impl Fn(Vec3, Vec3, Vec3) -> (u32, bool, bool)) -> Do<Made> {
        let (lies, info) = (lies(&m.body)?, m.body.faces()?);
        // lines of an earlier step have faces with different names on their sides, or lie between others
        let lines: Vec<_> = borders(&m.body).into_iter().filter(|b| lies[b.sides[0].0].from.first() == lies[b.sides[1].0].from.first()).collect();
        let mut of: Vec<usize> = (0..lies.len()).collect();
        for b in &lines { let (x, y) = (of[b.sides[0].0], of[b.sides[1].0]); if x != y { for o in &mut of { if *o == y { *o = x; } } } }
        let mut parts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (f, o) in of.iter().enumerate() { parts.entry(*o).or_default().push(f); }
        let mut map = vec![];
        for all in parts.into_values().filter(|l| l.len() > 1) {
            let was = lies[all[0]].from.first().copied().unwrap_or(0);
            let (step, copy) = self.eng.name(was);
            let side = |f: usize| self.knows.get(&was).map_or(app_doc::Side::Piece(0), |k| k.side(&lies[f]));
            let base = mark(&[&Face { step, side: all.iter().map(|f| side(*f)).min().unwrap_or(app_doc::Side::Piece(0)), copy, comp: 0, near: [0.0; 3] }]);
            // which lines are around it, on which side, and whether it reaches the border the face had
            let mut told: Vec<(bool, Vec<(u32, bool, bool)>, [f64; 3], usize)> = all.iter().map(|&f| {
                let mut l: Vec<_> = lines.iter().flat_map(|b| b.sides.iter().filter(|x| x.0 == f).map(|x| {
                    let n = match lies[f].sits { Sits::Plane { n, .. } => n, q => straight(&q, b.at).map_or(Vec3::ZERO, |n| if lies[f].hollow { -n.1 } else { n.1 }) };
                    beside(b.at, x.1, n)
                }).collect::<Vec<_>>()).collect();
                let within = l.len() == lies[f].rim.len();
                l.sort_unstable();
                l.dedup();
                (within, l, pos(info[f].mid), f)
            }).collect();
            told.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)).then_with(|| (0..3).map(|k| a.2[k].total_cmp(&b.2[k])).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal)));
            for k in 1..told.len() {
                let twin = told[..k].iter().filter(|t| t.1 == told[k].1).count() as u32;
                let mut say = vec![base, twin];
                for (n, left, back) in &told[k].1 { say.extend([*n, u32::from(*left) + 2 * u32::from(*back)]); }
                let tag = self.eng.own(s.id, hash(&say).max(1));
                if let Some(k) = self.knows.get(&was).cloned() { self.know(tag, Knows::Copy { of: k, back: Transform::IDENTITY }); }
                map.push((told[k].3, tag));
            }
        }
        if map.is_empty() { return Ok(m); }
        let key = map.iter().fold(Mix::new("called").key(m.key), |k, (f, t)| k.int(number(*f)).int(*t)).done();
        self.one(key, 0, |_| Ok(called(&m.body, &map)))
    }

    /// A wall on the lines of a sketch, through all of these bodies. Where the lines end it goes on straight, so that it cuts right through.
    pub(super) fn blade(&mut self, s: &Step, of: u32, which: &[usize]) -> Do<((Solid3, Key, Vec<usize>), Frame, (f64, f64), Shape)> {
        let flat = self.flat(of)?;
        let lines = self.along(s.id, &flat.plan, &[], &[])?;
        let size = which.iter().map(|i| Self::bounds(&self.bodies[*i].body)).collect::<Do<Vec<_>>>()?.iter().map(|b| b.size().norm() + (b.center() - flat.frame.origin()).norm()).fold(0.0, f64::max);
        let reach = (size / 10.0).ceil() * 20.0 + 10.0;
        let name = || self.part.step(of).map_or(say!("the sketch"), |s| Said::name(s.name.clone()));
        let Some(row) = crate::shape::rows(&led_on(&lines, reach).unwrap_or(lines)) else { return no(say!("The lines of {} branch, so they do not say what to cut", name())) };
        let one = row.len() < 2 || row.windows(2).all(|w| w[0].1.end().dist(w[1].1.start()) < 1e-6);
        if row.is_empty() || !one { return no(say!("The lines of {} do not form one way. Cut with one after the other", name())); }
        let shape = Shape { outer: row, holes: vec![] };
        let z = flat.frame.z();
        let span = (-(self.far(&flat.frame, -z)? + 1.0), self.far(&flat.frame, z)? + 1.0);
        let wall = self.curtain(s, &flat.frame, std::slice::from_ref(&shape), span)?.remove(0);
        Ok((wall, flat.frame, span, shape))
    }

    /// Walls that stand on lines, square to their sketch.
    pub(super) fn curtain(&self, s: &Step, frame: &Frame, lines: &[Shape], (lo, hi): (f64, f64)) -> Do<Vec<(Solid3, Key, Vec<usize>)>> {
        let f = self.eng.own(s.id, 0);
        let (base, dir) = (frame.with_origin(frame.origin() + frame.z() * lo), frame.z() * (hi - lo));
        lines.par_iter().map(|q| {
            let m = self.one(q.mix(Mix::new("pull skin").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.pull(cx, &q.line(&base), dir))?;
            let all = (0..lies(&m.body)?.len()).collect();
            Ok((m.body, m.key, all))
        }).collect()
    }

    fn scored(&self, s: &Step, found: &BTreeMap<usize, Vec<usize>>, by: &[(Solid3, Key, Vec<usize>)], plane: Option<Frame>) -> Do<Vec<(usize, Vec<Made>)>> {
        let f = self.eng.own(s.id, 0);
        found.par_iter().map(|(b, faces)| {
            let q = &self.bodies[*b];
            let mut key = Mix::new("score").key(q.key).int(f);
            for i in faces { key = key.int(number(*i)); }
            for (_, k, l) in by { key = key.key(*k); for i in l { key = key.int(number(*i)); } }
            if let Some(p) = &plane { key = key.frame(p); }
            let by: Vec<By<'_, Solid3>> = by.iter().map(|(o, _, l)| By::Faces(o, l)).chain(plane.map(By::Plane)).collect();
            Ok((*b, vec![self.one(key.done(), f, |cx| Occt.score(cx, &q.body, faces, &by))?]))
        }).collect()
    }
}

/// How far a place is from a surface, and the way out of it there.
fn straight(s: &Sits, p: Vec3) -> Option<(f64, Vec3)> {
    let out = |o: Vec3, axis: Vec3| { let d = p - o; (d.dot(axis), d - axis * d.dot(axis)) };
    match *s {
        Sits::Plane { o, n } => Some(((p - o).dot(n).abs(), n)),
        Sits::Cylinder { o, axis, r } => { let d = out(o, axis).1; Some(((d.norm() - r).abs(), d.normalized()?)) }
        Sits::Cone { tip, axis, half } => { let (h, d) = out(tip, axis); let n = d.normalized()? * half.cos() - axis * half.sin(); Some(((p - tip).dot(n).abs() + (-h).max(0.0), n)) }
        Sits::Sphere { o, r } => Some((((p - o).norm() - r).abs(), (p - o).normalized()?)),
        Sits::Torus { o, axis, major, minor } => { let d = p - o - out(o, axis).1.normalized()? * major; Some(((d.norm() - minor).abs(), d.normalized()?)) }
        Sits::Other => None,
    }
}

/// A number that stays the same for ever, as it is written into files.
fn hash(of: &[u32]) -> u32 { of.iter().flat_map(|v| v.to_le_bytes()).fold(0x811c_9dc5, |h: u32, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) & 0x7fff_ffff }

/// What the kernel says about dividing, in the words of the window.
fn told(e: Stop, beside: Said, help: Said) -> Result<Fault, Stop> {
    match e {
        Stop::Fault(f) if f.why.contains("nothing divides") || f.why.contains("Nothing divides") => Ok(Fault { why: beside, ..*f }),
        Stop::Fault(f) if f.why.contains("ends inside") => Ok(Fault { why: say!("A line ends inside a face").sentence().then(help, " "), ..*f }),
        e => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
    fn line(a: Point2, b: Point2) -> (u32, Piece) { (1, Piece::Line { a, b }) }

    #[test]
    fn free_ends_go_on() {
        // alone both ends go on; a line that ends on another one goes on at its other end alone; a closed one stays
        assert_eq!(led_on(&[line(p(0.0, 0.0), p(1.0, 0.0))], 10.0).unwrap().len(), 3);
        let l = led_on(&[line(p(-1.0, 0.0), p(1.0, 0.0)), line(p(0.0, 0.0), p(0.0, 1.0))], 10.0).unwrap();
        assert_eq!(l.len(), 5);
        assert!(l[2..].iter().all(|l| (l.1.end().dist(l.1.start()) - 10.0).abs() < 1e-9));
        assert!(led_on(&[(1, Piece::circle(p(0.0, 0.0), 2.0))], 10.0).is_none());
        // it stops where it meets the next one
        let l = led_on(&[(1, Piece::circle(p(5.0, 0.0), 2.0)), line(p(0.0, 0.0), p(1.0, 0.0))], 50.0).unwrap();
        assert!(l.iter().any(|l| l.1.end().dist(p(3.0, 0.0)) < 1e-6) && l.iter().any(|l| l.1.end().dist(p(-50.0, 0.0)) < 1e-6), "{l:?}");
    }
}
