//! The curve where two things meet: two sketches seen from two sides, faces that go through each other, or what a plane cuts out.
use ecad_say::say;
use super::curve::{Way, length, seen};
use super::*;
use app_doc::steps::{Meet, Party};
use kern_occt::Body as Solid3;
use kern_script::kernel::{By, Path};

/// One of the two, as far as it is known before the other one.
enum Half {
    /// Faces of bodies.
    Faces(Vec<(Solid3, Key, Vec<usize>)>),
    /// Lines that are still to be pulled as far as the other one needs.
    Lines(Frame, Vec<(u32, Piece)>),
    Plane(Frame),
}

impl Half {
    /// Places that it does not reach beyond, apart from what lines are pulled to. A plane has none.
    fn corners(&self) -> Do<Vec<Vec3>> {
        Ok(match self {
            Half::Faces(l) => {
                let mut v = vec![];
                for (b, ..) in l { let b = Run::bounds(b)?; v.extend((0..8).map(|i| Vec3::new(if i & 1 == 0 { b.min.x } else { b.max.x }, if i & 2 == 0 { b.min.y } else { b.max.y }, if i & 4 == 0 { b.min.z } else { b.max.z }))); }
                v
            }
            Half::Lines(f, l) => l.iter().flat_map(|p| (0..=24).map(|i| p.1.at(i as f64 / 24.0).0)).map(|p| f.to_world(Vec3::new(p.x, p.y, 0.0))).collect(),
            Half::Plane(_) => vec![],
        })
    }
}

/// From where to where walls on these lines have to reach to go all the way through the other one.
fn reach(f: &Frame, own: &[Vec3], other: &Half) -> Do<(f64, f64)> {
    let z = f.z();
    let far = |v: Vec<f64>| { let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x))); let more = 1.0 + 0.05 * (hi - lo); (lo - more, hi + more) };
    Ok(match other {
        Half::Faces(_) => far(other.corners()?.into_iter().map(|p| (p - f.origin()).dot(z)).collect()),
        Half::Plane(p) => {
            let k = z.dot(p.z());
            if k.abs() < 1e-6 { return no(say!("The lines stand upright on this plane, so they meet it without an end. Pick a face, or another plane")); }
            far(own.iter().map(|q| (p.origin() - *q).dot(p.z()) / k).collect())
        }
        Half::Lines(g, _) => {
            // along both ways of looking every line is a wall, so it counts how far apart they are seen square to both
            let n = z.cross(g.z());
            if n.norm() < 1e-4 { return no(say!("Both sketches look the same way. The second one has to lie on another plane, for example upright to the first")); }
            let at = |p: Vec3| (p - f.origin()).cross(g.z()).dot(n) / n.norm2();
            let (a, b) = (own.iter().map(|p| at(*p)).collect::<Vec<_>>(), other.corners()?.into_iter().map(at).collect::<Vec<_>>());
            let ((lo, hi), (from, to)) = (far(a), far(b));
            (from - hi, to - lo)
        }
    })
}

impl Run<'_> {
    fn half(&mut self, s: &Step, q: &Party, first: bool) -> Do<Half> {
        if q.of != 0 {
            let flat = self.flat(q.of)?;
            return Ok(Half::Lines(flat.frame, self.along(s.id, &flat.plan, &[], &q.lines)?));
        }
        if let Some(b) = &q.with {
            let o = self.named(&[*b])?[0];
            return Ok(Half::Faces(vec![(self.bodies[o].body.clone(), self.bodies[o].key, (0..self.bodies[o].faces.len()).collect())]));
        }
        if let Some(On::Face(f)) = &q.by { return self.half(s, &Party { faces: vec![*f], ..Party::default() }, first); }
        if let Some(on) = &q.by { return Ok(Half::Plane(self.frame(on)?)); }
        if q.faces.is_empty() { return no(if first { say!("Pick the first one first: lines of a sketch, faces, a surface or a plane") } else { say!("Pick the second one first: lines of a sketch, faces, a surface or a plane") }); }
        let found = self.faces(s.id, &q.faces)?;
        self.did.on.extend(found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())));
        Ok(Half::Faces(found.into_iter().map(|(b, l)| (self.bodies[b].body.clone(), self.bodies[b].key, l)).collect()))
    }

    /// Its faces, with walls on what is only drawn.
    fn stood(&self, s: &Step, h: &Half, other: &Half) -> Do<Vec<(Solid3, Key, Vec<usize>)>> {
        Ok(match h {
            Half::Faces(l) => l.clone(),
            Half::Plane(_) => vec![],
            Half::Lines(f, l) => {
                let span = reach(f, &h.corners()?, other)?;
                let shapes: Vec<Shape> = l.iter().map(|p| Shape { outer: vec![p.clone()], holes: vec![] }).collect();
                self.curtain(s, f, &shapes, span)?
            }
        })
    }

    pub(super) fn meet(&mut self, s: &Step, q: &Meet) -> Do<()> {
        let (a, b) = (self.half(s, &q.a, true)?, self.half(s, &q.b, false)?);
        if let (Half::Plane(_), Half::Plane(_)) = (&a, &b) { return no(say!("Two planes meet in a line without an end. Pick a face or a sketch for one of them")); }
        if q.a.of != 0 && q.a.of == q.b.of { return no(say!("Both are the same sketch. Pick another one for the second")); }
        let (x, y) = (self.stood(s, &a, &b)?, self.stood(s, &b, &a)?);
        let mut key = Mix::new("meet");
        for (h, l) in [(&a, &x), (&b, &y)] {
            key = key.int(number(l.len()));
            for (_, k, f) in l { key = key.key(*k).int(number(f.len())); for i in f { key = key.int(number(*i)); } }
            if let Half::Plane(f) = h { key = key.frame(f); }
        }
        let key = key.done();
        if self.how.cancel.is_cancelled() { return Err(Stop::Cancelled); }
        if self.only_kept && !self.eng.store.has(key) { return Err(Stop::New); }
        fn by<'a>(h: &Half, l: &'a [(Solid3, Key, Vec<usize>)]) -> Vec<By<'a, Solid3>> { if let Half::Plane(f) = h { vec![By::Plane(*f)] } else { l.iter().map(|(o, _, l)| By::Faces(o, l)).collect() } }
        let all = self.eng.store.ways(key, || kern_occt::meet(&by(&a, &x), &by(&b, &y)).map(sorted)).map_err(|e| {
            if !e.message.contains("do not meet") { return Stop::from(e); }
            let drawn = matches!((&a, &b), (Half::Lines(..), Half::Lines(..)));
            Fault::new(if drawn { say!("The two sketches do not meet. Seen from the side they have to lie at the same height, at least in part") } else { say!("They do not meet. One has to go through the other, or touch it") }).into()
        })?;
        let n = (q.which as usize).min(all.len() - 1);
        if n < q.which as usize { self.remark(Fault::new(say!("They meet in only one curve now|They meet in only {} curves now, so it is the last of them", n + 1))); }
        let path = all[n].clone();
        // something led along it stands as the first sketch looks
        let up = [&a, &b].into_iter().find_map(|h| match h { Half::Lines(f, _) | Half::Plane(f) => Some(f.z()), _ => None }).unwrap_or(Vec3::Z);
        (self.did.way, self.did.choice) = (Some(path.clone()), Arc::new(all.iter().map(|p| seen(p)).collect()));
        self.trails.insert(s.id, Arc::new(vec![(0, seen(&path))]));
        self.ways.insert(s.id, Arc::new(Way { path, up, out: None }));
        Ok(())
    }
}

/// The longest first. Among those of one length the order goes by their places, so that it stays the same from one time to the next.
fn sorted(all: Vec<Path>) -> Vec<Path> {
    let mut all: Vec<(f64, [f64; 3], Path)> = all.into_iter().map(|p| {
        let l = seen(&p);
        let (lo, hi) = l.iter().fold((l[0], l[0]), |(a, b), p| (Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)), Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z))));
        // rounded, so that noise decides nothing
        (length(&p), pos((lo + hi) / 2.0).map(|v| (v * 1e4).round() / 1e4), p)
    }).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Path> = vec![];
    while !all.is_empty() {
        let n = all.iter().take_while(|q| q.0 > all[0].0 * (1.0 - 1e-5)).count();
        let mut same: Vec<_> = all.drain(..n).collect();
        same.sort_by(|a, b| a.1.iter().zip(&b.1).map(|(x, y)| y.total_cmp(x)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
        out.extend(same.into_iter().map(|q| q.2));
    }
    out
}
