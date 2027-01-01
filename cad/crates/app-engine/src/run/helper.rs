//! What others are built on: flat places, axes and points that go by something of the part. Nothing solid comes out of them.
use ecad_say::{say, word};
use super::bridge::ends;
use super::{Run, at};
use crate::fault::{Do, Fault, Mend, no};
use crate::place::{flat, upward, vec};
use app_doc::Step;
use app_doc::names::Edge;
use app_doc::steps::{Axis, Axle, Lies, Mark, On, Plane, Point, Rod, Spot3};
use kern_math::{Frame, Transform, Vec3};
use kern_occt::show::{Sits, lies, trace};
use kern_script::kernel::EdgeKind;

/// Two points this close are one.
const SAME: f64 = 1e-6;

/// A flat place that begins at a point, drawn on like all others.
fn from(p: Vec3, n: Vec3) -> Frame { flat(p, n).with_origin(p) }

/// The line where two flat places meet, by its point nearest to the middle of the space.
fn meet(a: &Frame, b: &Frame) -> Option<(Vec3, Vec3)> {
    let (m, n) = (a.z(), b.z());
    let d = m.cross(n);
    if d.norm() < 1e-9 { return None; }
    let (h, k) = (m.dot(a.origin()), n.dot(b.origin()));
    Some(((n.cross(d) * h + d.cross(m) * k) / d.norm2(), upward(d / d.norm())))
}

impl Run<'_> {
    /// Where a point is.
    pub fn spot(&self, p: &Spot3) -> Do<Vec3> {
        let end = |e: &Edge, last: usize| -> Do<Vec3> { let (b, i) = self.edge(e)?; ends(&self.bodies[b].body, i).map(|l| l[last]).ok_or_else(|| Fault::new(say!("This edge goes all the way round, so it has no end")).into()) };
        match p {
            Spot3::Zero => Ok(Vec3::ZERO),
            Spot3::Start(e) => end(e, 0),
            Spot3::End(e) => end(e, 1),
            Spot3::Middle(e) => { let (b, i) = self.edge(e)?; Ok(self.bodies[b].body.edges()?[i].mid) }
            Spot3::Centre(e) => { let (b, i) = self.edge(e)?; match self.bodies[b].body.edges()?[i].kind { EdgeKind::Circle { center, .. } => Ok(center), _ => no(say!("The edge whose middle it took is not round any more")) } }
            Spot3::Face(f) => {
                let (b, i) = self.face(f)?;
                match lies(&self.bodies[b].body)?[i].sits { Sits::Sphere { o, .. } | Sits::Torus { o, .. } => Ok(o), Sits::Plane { .. } => Ok(self.bodies[b].body.faces()?[i].mid), _ => Ok(vec(self.bodies[b].faces[i].near)) }
            }
            Spot3::Dot((s, no_)) => { let f = self.flat(*s)?; let Some(p) = crate::points::at(&f.plan, *no_) else { return no(say!("The point it goes by is gone from its sketch")) }; Ok(f.frame.to_world(Vec3::new(p.x, p.y, 0.0))) }
            Spot3::Step(s) => self.dots.get(s).copied().ok_or_else(|| Fault::new(say!("The point it goes by is gone")).into()),
        }
    }
    fn spots(&self, all: &[Spot3], n: usize) -> Do<Vec<Vec3>> {
        if all.len() < n { return no(match (n, n - all.len()) { (1, _) => say!("Pick a point first"), (_, 1) if n > 1 && !all.is_empty() => say!("Pick one more point"), (_, k) => say!("Pick {k} points") }); }
        all[..n].iter().map(|p| self.spot(p)).collect()
    }

    /// Which way a line goes at one of its places. A bent one is asked there and not as a whole.
    fn course(&self, a: &Axis, at: &Spot3, p: Vec3) -> Do<Vec3> {
        match (a, at) {
            (Axis::Edge(e), Spot3::Start(q) | Spot3::End(q) | Spot3::Middle(q)) if e == q => {
                let (b, i) = self.edge(e)?;
                let body = &self.bodies[b].body;
                match body.edges()?[i].kind {
                    EdgeKind::Line { dir } => Ok(upward(dir)),
                    EdgeKind::Circle { center, axis, .. } => axis.cross(p - center).normalized().ok_or_else(|| Fault::new(say!("This edge has no direction")).into()),
                    EdgeKind::Other => {
                        // as fine as it is drawn, and at the ends by itself
                        if let Some(d) = super::bridge::course(body, i, p) { return Ok(d); }
                        let l = trace(body, i);
                        let k = (0..l.len()).min_by(|a, b| l[*a].dist(p).total_cmp(&l[*b].dist(p))).unwrap_or(0);
                        (l[(k + 1).min(l.len() - 1)] - l[k.saturating_sub(1)]).normalized().ok_or_else(|| Fault::new(say!("This edge has no direction")).into())
                    }
                }
            }
            (Axis::Line((s, l)), Spot3::Dot((q, (m, which)))) if s == q && l == m && *which > 0 => {
                let f = self.flat(*s)?;
                let Some((_, piece)) = f.plan.every.iter().find(|p| p.0 == *l) else { return no(say!("The line it goes by is gone")) };
                let d = piece.at(match which { 1 => 0.0, 2 => 1.0, _ => 0.5 }).1;
                f.frame.dir_to_world(Vec3::new(d.x, d.y, 0.0)).normalized().ok_or_else(|| Fault::new(say!("The line it goes by has no length")).into())
            }
            _ => Ok(self.axis(a, Vec3::ZERO)?.1),
        }
    }

    pub(super) fn plane(&mut self, s: &Step, p: &Plane) -> Do<()> {
        let f = match p.how {
            Lies::Off => {
                let f = self.frame(&p.from)?;
                let f = f.with_origin(f.origin() + f.z() * self.num(&p.d)?);
                let w = self.num(&p.angle)?;
                if w.abs() < 1e-9 { f } else {
                    let (o, d) = self.axis(&p.about, f.origin())?;
                    let t = Transform::rotation(o, d, w.to_radians()).unwrap_or(Transform::IDENTITY);
                    flat(t.point(f.origin()), t.direction(f.z()))
                }
            }
            Lies::Three => {
                let l = self.spots(&p.at, 3)?;
                let (u, v) = (l[1] - l[0], l[2] - l[0]);
                let (Some(a), Some(b)) = (u.normalized(), v.normalized()) else { return no(say!("Two of its points are at the same place. Pick others")) };
                if u.norm() < SAME || v.norm() < SAME || (l[2] - l[1]).norm() < SAME { return no(say!("Two of its points are at the same place. Pick others")); }
                let n = a.cross(b);
                let Some(n) = n.normalized().filter(|_| n.norm() > 1e-6) else { return no(say!("Its three points are in one line, and many planes go through that. Pick another point")) };
                // looks up, whichever was picked first
                let n = upward(n);
                from(l[0], if p.flip { -n } else { n })
            }
            Lies::Touch => {
                let Some(face) = &p.touch else { return no(say!("Pick a round face first")) };
                let (b, i) = self.face(face)?;
                let by = self.frame(&p.from)?;
                let lie = &lies(&self.bodies[b].body)?[i];
                let turn = self.num(&p.angle)?.to_radians();
                // the way out from an axis that comes nearest to the normal of the place it lies along
                let out = |axis: Vec3| -> Vec3 {
                    let n = [by.z(), by.y(), by.x()].into_iter().map(|n| n - axis * n.dot(axis)).find(|n| n.norm() > 1e-6).and_then(|n| n.normalized()).unwrap_or(Vec3::Z);
                    let n = Transform::rotation(Vec3::ZERO, axis, turn).map_or(n, |t| t.vector(n));
                    if p.flip { -n } else { n }
                };
                match lie.sits {
                    Sits::Cylinder { o, axis, r } => { let n = out(upward(axis)); flat(o + n * r, n) }
                    Sits::Cone { tip, axis, half } => {
                        let wide = if lie.rim.iter().map(|p| (*p - tip).dot(axis)).sum::<f64>() < 0.0 { -axis } else { axis };
                        let n = out(upward(axis)) * half.cos() - wide * half.sin();
                        flat(tip, n)
                    }
                    Sits::Sphere { o, r } => { let n = Transform::rotation(Vec3::ZERO, by.x(), turn).map_or(by.z(), |t| t.vector(by.z())); let n = if p.flip { -n } else { n }; from(o + n * r, n) }
                    Sits::Torus { o, axis, major, minor } => if axis.cross(by.z()).norm() < 1e-6 { let n = if p.flip { -by.z() } else { by.z() }; from(o + n * minor, n) } else { let n = out(upward(axis)); from(o + n * (major + minor), n) },
                    _ => return no(say!("A plane can touch a cylinder, a cone, a sphere or a torus, and this face is none of them")),
                }
            }
            Lies::Midway => {
                let Some(to) = &p.to else { return no(say!("Pick the second place first")) };
                let (a, b) = (self.frame(&p.from)?, self.frame(to)?);
                match meet(&a, &b) {
                    None => {
                        let k = (b.origin() - a.origin()).dot(a.z());
                        if k.abs() < SAME { return no(say!("Both are the same plane, so there is nothing between them")); }
                        flat(a.origin() + a.z() * (k / 2.0), if p.flip { -a.z() } else { a.z() })
                    }
                    // what looks out of a wedge on both sides comes to lie on its other half when it is mirrored there
                    Some((o, _)) => { let n = if p.flip { a.z() + b.z() } else { a.z() - b.z() }; flat(o, upward(n.normalized().unwrap_or(Vec3::Z))) }
                }
            }
            Lies::Square => {
                let [o] = self.spots(&p.at, 1)?[..] else { return no(say!("Pick a point first")) };
                let n = self.course(&p.about, &p.at[0], o)?;
                from(o, if p.flip { -n } else { n })
            }
        };
        self.planes.insert(s.id, f);
        Ok(())
    }

    pub(super) fn axle(&mut self, s: &Step, q: &Axle) -> Do<()> {
        let on = |o: &Option<On>, what: &str| -> Do<Frame> { match o { Some(o) => self.frame(o), None => no(say!("Pick the {what} first")) } };
        let (o, d) = match q.how {
            Rod::Along => { let Some(of) = &q.of else { return no(say!("Pick something round, an edge or a line first")) }; self.axis(of, Vec3::ZERO)? }
            Rod::Two => { let l = self.spots(&q.at, 2)?; let Some(d) = (l[1] - l[0]).normalized().filter(|_| l[1].dist(l[0]) > SAME) else { return no(say!("Both points are at the same place. Pick another one")) }; (l[0], d) }
            Rod::Cross => { let (a, b) = (on(&q.a, word!("first plane"))?, on(&q.b, word!("second plane"))?); meet(&a, &b).ok_or_else(|| Fault::new(say!("These two are parallel, so they never meet")))? }
            Rod::Square => { let l = self.spots(&q.at, 1)?; (l[0], on(&q.a, word!("plane it stands on"))?.z()) }
        };
        self.did.axes = vec![(o, d)];
        self.axles.insert(s.id, (o, d));
        Ok(())
    }

    pub(super) fn point(&mut self, s: &Step, q: &Point) -> Do<()> {
        let p = match q.how {
            Mark::Off => q.at.first().map_or(Ok(Vec3::ZERO), |p| self.spot(p))? + Vec3::new(self.num(&q.x)?, self.num(&q.y)?, self.num(&q.z)?),
            Mark::Between => { let l = self.spots(&q.at, 2)?; l[0].lerp(l[1], 0.5) }
            Mark::Cross => {
                let (Some(of), Some(on)) = (&q.of, &q.on) else { return no(if q.of.is_none() { say!("Pick a line or something round first") } else { say!("Pick the plane it goes through") }) };
                let ((o, d), f) = (self.axis(of, Vec3::ZERO)?, self.frame(on)?);
                let k = d.dot(f.z());
                if k.abs() < 1e-9 { return no(say!("The line runs along this plane, so it never goes through it")); }
                o + d * ((f.origin() - o).dot(f.z()) / k)
            }
        };
        if p.norm() > 1e7 { return Err(Fault::new(say!("This is farther away than 10 km")).fix(say!("Put it in the middle"), Mend::Set(at(s.id, "x"), 0.0)).into()); }
        self.dots.insert(s.id, p);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_planes_meet_in_a_line() {
        let (a, b) = (flat(Vec3::Z * 3.0, Vec3::Z), flat(Vec3::X * 5.0, Vec3::X));
        let (o, d) = meet(&a, &b).unwrap();
        assert!(o.dist(Vec3::new(5.0, 0.0, 3.0)) < 1e-12 && d.dist(Vec3::Y) < 1e-12, "{o:?} {d:?}");
        assert!(meet(&a, &flat(Vec3::ZERO, -Vec3::Z)).is_none());
        let n = Vec3::new(1.0, 2.0, 3.0).normalized().unwrap();
        let (a, b) = (flat(n * 4.0, n), flat(Vec3::Y * -7.0, Vec3::new(0.3, -1.0, 0.1).normalized().unwrap()));
        let (o, d) = meet(&a, &b).unwrap();
        for t in [-10.0, 0.0, 25.0] { for f in [&a, &b] { assert!(f.to_local(o + d * t).z.abs() < 1e-9); } }
        assert!(o.dot(d).abs() < 1e-9);
    }
}
