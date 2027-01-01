//! Cables as true bodies: for a STEP file, a print or a drawing.
use super::{Asm, cables};
use app_cable::plan::Run;
use app_cable::tube;
use app_doc::cables::{Cable, Sort};
use kern_math::{Frame, Point2, Vec3};
use kern_occt::{Body, Occt};
use kern_script::kernel::{Cancel, Ctx, Kernel, Path, Profile, Seg2, Seg3};

pub struct Made { pub cable: u32, pub name: String, pub color: [u8; 3], pub body: Body }

/// A round body along a way, hollow if `inner` is more than nothing.
fn round(way: Vec<Seg3>, at: Vec3, along: Vec3, r: f64, inner: f64) -> Option<Body> {
    let ring = |r: f64, ccw| { let (a, b) = (Point2::new(r, 0.0), Point2::new(-r, 0.0)); vec![Seg2::Arc { a, b, center: Point2::ZERO, ccw }, Seg2::Arc { a: b, b: a, center: Point2::ZERO, ccw }] };
    let frame = Frame::from_z(at, along)?;
    let p = Profile { frame, outer: ring(r, true), holes: if inner > 1e-3 { vec![ring(inner, false)] } else { vec![] } };
    Occt.sweep(&Ctx::new(0, Cancel::default()), &p, &Path { segs: way }).ok()
}
/// Straight pieces and true arcs, as the pipe is bent.
fn pipe(c: &Cable, run: &Run, at: &[kern_math::Transform]) -> Vec<(String, Body)> {
    let (Some(p), Some(b)) = (run.corners(at), run.bends()) else { return vec![] };
    let q = app_cable::pipe::Pipe::new(&p, run.allowed);
    let l = q.bends().bends;
    let (r, inner) = (run.d / 2.0, (run.d / 2.0 - c.wall).max(0.05 * run.d));
    let mut segs = vec![];
    let mut from = p[0];
    let arc = |i: usize| { let (e, k) = (&l[i], p[i + 1]); let (u, v) = ((e.from - k).normalized()?, (e.to - k).normalized()?); let h = (e.angle.to_radians() / 2.0).cos(); let mid = k + (u + v).normalized()? * (run.allowed / h - run.allowed); Some(Seg3::Arc { a: e.from, mid, b: e.to }) };
    for (i, e) in l.iter().enumerate() { if from.dist(e.from) > 1e-6 { segs.push(Seg3::Line { a: from, b: e.from }); } segs.extend(arc(i)); from = e.to; }
    let end = p[p.len() - 1];
    if from.dist(end) > 1e-6 { segs.push(Seg3::Line { a: from, b: end }); }
    let mut out: Vec<(String, Body)> = round(segs, p[0], p[1] - p[0], r, inner).map(|b| (String::new(), b)).into_iter().collect();
    // an elbow sits on the pipe around it
    if c.elbows { for i in 0..b.bends.len().min(l.len()) { let e = &l[i]; if let (Some(s), Some(u)) = (arc(i), (p[i + 1] - e.from).normalized()) { out.extend(round(vec![s], e.from, u, 1.16 * r, r).map(|b| (format!(", elbow {}", i + 1), b))); } } }
    out
}
/// The bodies as they were made last, and from what.
#[derive(Default)]
pub struct Kept(std::cell::RefCell<Option<(Vec<(u32, Cable, usize)>, Vec<kern_math::Transform>, std::sync::Arc<Vec<Made>>, u64)>>);

impl Asm {
    /// Every cable that shows, as it runs now, and a number that is another one each time they are made anew.
    pub fn cable_bodies(&self) -> (std::sync::Arc<Vec<Made>>, u64) {
        let at = app_cable::travel::groups(&self.doc.mech);
        let of: Vec<(u32, Cable, usize)> = self.doc.cables.iter().filter(|c| !c.1.hide).filter_map(|(k, c)| Some((*k, c.clone(), std::sync::Arc::as_ptr(self.cables.runs.get(k)?) as usize))).collect();
        if let Some(k) = &*self.cables.kept.0.borrow() && k.0 == of && k.1 == at { return (k.2.clone(), k.3); }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (made, no) = (std::sync::Arc::new(self.cable_made()), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        *self.cables.kept.0.borrow_mut() = Some((of, at, made.clone(), no));
        (made, no)
    }
    /// A bundle is one body here.
    fn cable_made(&self) -> Vec<Made> {
        let at = app_cable::travel::groups(&self.doc.mech);
        self.doc.cables.iter().filter(|(_, c)| !c.hide).filter_map(|(k, c)| Some((*k, c, self.cables.runs.get(k)?))).flat_map(|(k, c, run)| {
            let l = if c.sort == Sort::Pipe { pipe(c, run, &at) } else {
                let l = tube::thin(&run.line(&at), 0.01 * run.d);
                let r = run.d / 2.0;
                let inner = if c.sort == Sort::Hose { (r - c.wall).max(0.1 * r) } else { 0.0 };
                // the way it leaves its plug is told by its first piece
                match l[..] { [a, b] => round(vec![Seg3::Line { a, b }], a, b - a, r, inner), [a, b, ..] => { let z = run.line(&at); let _ = b; round(vec![Seg3::Spline(l.clone())], a, z[1] - z[0], r, inner) } _ => None }.map(|b| vec![(String::new(), b)]).unwrap_or_default()
            };
            l.into_iter().map(move |(n, body)| Made { cable: k, name: format!("{}{n}", c.name), color: cables::color(c), body })
        }).collect()
    }
}
