//! Frames of profiles: the lines are collected here and the bars made solid. Where they are cut is worked out in `bars`.
use ecad_say::{Said, say};
use super::{Fault, Made, Mend, Run, at, no, number};
use crate::Did;
use crate::bars::{Bar, End, Even, Leg, Section, Trim, Wish, lay};
use crate::fault::Do;
use crate::knows::{Knows, Stretch};
use crate::shape::Shape;
use crate::store::Mix;
use app_doc::Step;
use app_doc::frames::{Cap, Frame as Wanted, Gusset, Seat, bar as key_of};
use app_doc::names::{Body as Name, Face, Side};
use app_doc::steps::Does;
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec3};
use kern_occt::show::{Sits, lies};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Ctx, EdgeKind, KResult, Path, Seg3};
use rayon::prelude::*;
use std::sync::Arc;

/// A plate that belongs to a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate { pub name: String, pub material: Option<&'static str> }

/// More bars than this take too long.
const MOST: usize = 2000;

/// A block on the side of a plane that is cut away, wide enough for what goes through it.
fn beyond(cx: &Ctx, o: Vec3, k: Vec3, wide: f64) -> KResult<Body> {
    let z = -k;
    let x = z.any_perp().unwrap_or(Vec3::X);
    let f = Frame::new(o, z, x).unwrap_or(Frame::WORLD);
    Occt.cuboid(cx, &f.with_origin(o - f.x() * wide - f.y() * wide), Vec3::new(2.0 * wide, 2.0 * wide, wide))
}
/// The flat piece of a drawing as it lies in space.
fn raised(p: &Piece, f: &Frame) -> Option<Vec<Seg3>> {
    let up = |p: Point2| f.to_world(Vec3::new(p.x, p.y, 0.0));
    Some(match p {
        Piece::Line { a, b } => vec![Seg3::Line { a: up(*a), b: up(*b) }],
        Piece::Arc { full: true, .. } => vec![Seg3::Arc { a: up(p.at(0.0).0), mid: up(p.at(0.25).0), b: up(p.at(0.5).0) }, Seg3::Arc { a: up(p.at(0.5).0), mid: up(p.at(0.75).0), b: up(p.at(1.0).0) }],
        Piece::Arc { .. } => vec![Seg3::Arc { a: up(p.at(0.0).0), mid: up(p.at(0.5).0), b: up(p.at(1.0).0) }],
        Piece::Free(_) => match crate::shape::way(f, std::slice::from_ref(p)) { q if q.segs.len() == 1 => q.segs, _ => return None },
    })
}

/// How odd an end is cut, to tell which one is worth a look.
fn odd(e: &End) -> usize { e.trims.len() + e.rounds().count() }

impl Bar {
    /// Whether a solid is as long as the cuts of this bar say, from its first point to its last. Only asked where more than one flat cut counts.
    fn measures(&self, body: &Body) -> KResult<bool> {
        let Some(ends) = self.ends.as_ref().filter(|_| self.is_straight()) else { return Ok(true) };
        let crossed = self.section.hull.iter().any(|p| ends[0].begins(*p) + ends[1].begins(*p) > self.len - 1e-6);
        if !crossed && ends.iter().all(|e| e.trims.len() < 2 && e.rounds().next().is_none()) { return Ok(true); }
        // something that should have gone at a round bar is still there. Less than it should be is a scrap of an open profile that fell off
        if ends.iter().any(|e| e.rounds().next().is_some()) { let want = self.filled(); if Occt.mass(body)?.volume > 1.002 * want + 20.0 { return Ok(false); } }
        let Some(f) = Frame::from_z(self.frame.origin(), self.frame.z()) else { return Ok(true) };
        let same = kern_occt::show::features(body).into_iter().map(|f| (f, f)).collect::<Vec<_>>();
        let m = Occt.bounds(&Occt.transform(&Ctx::new(1, Default::default()), body, &kern_math::Transform::from_frame(&f).inverse(), &same)?)?;
        Ok((m.max.z - m.min.z - self.cut().whole).abs() < 0.02)
    }
}

impl Run<'_> {
    /// The lines of all that a frame is drawn with, each with the number of its bar.
    fn frame_lines(&self, s: &Step, q: &Wanted) -> Do<Vec<(u32, Path)>> {
        let mut out: Vec<(u32, Path)> = vec![];
        for id in &q.of {
            let skip = |line: u32| q.skip.contains(&(*id, line));
            match self.part.step(*id).map(|s| &s.does) {
                Some(Does::Sketch(_)) => {
                    let flat = self.flat(*id)?;
                    let mut bad = false;
                    for (n, p) in flat.plan.lines.iter() {
                        if crate::lettering::is_letter(*n) || skip(*n) { continue; }
                        match raised(p, &flat.frame) { Some(segs) => out.push((key_of(*id, *n), Path { segs })), None => bad = true }
                    }
                    if bad { self.remark(Fault::new(say!("One of its lines cannot get a bar"))); }
                }
                _ => match (self.nets.get(id), self.ways.get(id)) {
                    (Some(l), _) => out.extend(l.iter().filter(|l| !skip(l.0)).map(|(n, a, b)| (key_of(*id, *n), Path { segs: vec![Seg3::Line { a: *a, b: *b }] }))),
                    (_, Some(w)) => {
                        if w.path.segs.iter().any(|s| matches!(s, Seg3::Helix { .. })) { return no(say!("Bars cannot go along a helix. Sweep a shape along it")); }
                        out.extend(w.path.segs.iter().enumerate().filter(|(i, _)| !skip(number(*i) + 1)).map(|(i, g)| (key_of(*id, number(i) + 1), Path { segs: vec![g.clone()] })));
                    }
                    _ => return no(say!("The lines it was made from are gone")),
                },
            }
        }
        let mut lost = vec![];
        for (k, e) in q.edges.iter().enumerate() {
            let Ok((b, i)) = self.edge(e) else { lost.push(k); continue };
            let w = &self.bodies[b].body.edges()?[i];
            let EdgeKind::Line { dir } = w.kind else { return no(say!("Only straight edges get a bar")) };
            let by = dir * (w.len / 2.0);
            out.push((app_doc::frames::mixed(crate::knows::mark(&[&e.a, &e.b]), number(k)), Path { segs: vec![Seg3::Line { a: w.mid - by, b: w.mid + by }] }));
        }
        if !lost.is_empty() { self.remark(Fault::new(if lost.len() == 1 { say!("One of its edges is gone") } else { say!("{} of its edges are gone", lost.len()) }).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(s.id, lost))); }
        out.retain(|(_, p)| p.segs.iter().any(|s| !matches!(s, Seg3::Line { a, b } if a.dist(*b) < 1e-3)));
        if out.is_empty() { return no(say!("There is no line for a bar yet. Pick a drawing or lines in space")); }
        if out.len() > MOST { return no(say!("{} lines are too many for one frame. {MOST} is the most", out.len())); }
        Ok(out)
    }
    fn section(&self, s: &Step, q: &Wanted, bar: u32) -> Do<Section> {
        if q.own != 0 {
            let flat = self.flat(q.own)?;
            let r = crate::shape::usual(&flat.plan.regions);
            let [r] = &r[..] else { return no(if r.is_empty() { say!("The drawing of the profile has no closed shape") } else { say!("The drawing of the profile has more than one closed shape") }) };
            let name = self.part.step(q.own).map_or_else(String::new, |s| s.name.clone());
            return Ok(Section::new(name, "", "", None, Shape::of(r), Even::No));
        }
        let Some(f) = q.family() else { return no(say!("There is no such profile")) };
        let size = q.size_of(bar);
        let Some((shape, even)) = f.make(size).and_then(super::norm::profile) else { return Err(Fault::new(say!("There is no {} {size}", Said::known(f.name).inside())).fix(say!("Use {}", f.usual), Mend::Size(s.id, f.usual.into())).into()) };
        Ok(Section::new(app_doc::frames::named(f, size).english().into(), f.id, size, Some(f.material), shape, even))
    }

    /// Makes a bar solid in the first way in which it comes out as its cuts say, and tells if none does.
    fn tried(&self, b: &Bar, f: u32) -> Do<(Bar, Made)> {
        let first = match self.bar_body(b, f, true, None) { Err(crate::fault::Stop::Fault(e)) => e, r => return r.map(|m| (b.clone(), m)) };
        let coped = b.ends.iter().flatten().any(|e| e.rounds().next().is_some());
        // round bars that touch along a line are hard for the kernel. With a hair of room between them, or cut off a hair behind the middle, they do not
        if coped { for (room, back) in [(0.0, Some(0.05)), (0.01, None), (0.01, Some(0.05)), (0.03, None), (0.1, None), (0.1, Some(0.2))] {
            let mut b = b.clone();
            for t in b.ends.iter_mut().flatten().flat_map(|e| &mut e.trims) { if let Trim::Round { r, .. } = t { *r += room; } }
            match self.bar_body(&b, f, true, back) { Ok(m) => return Ok((b, m)), Err(crate::fault::Stop::Fault(_)) => {} Err(x) => return Err(x) }
        } }
        // perhaps a round bar really takes nothing away from this one
        let m = match self.bar_body(b, f, false, None) {
            Ok(m) => m,
            Err(crate::fault::Stop::Fault(_)) if coped => return Err(crate::fault::Stop::Fault(Box::new(Fault { why: say!("One round bar cannot be cut to the shape of the others here. Switch \"Cut to the round shape\" off"), at: Some(b.frame.origin().lerp(b.ends.as_ref().map_or(b.frame.origin(), |e| e[1].at), 0.5)), ..*first }))),
            Err(x) => return Err(x),
        };
        let mut b = b.clone();
        if !b.measures(&m.body)? {
            b.doubt = true;
            let at = b.ends.as_ref().map(|e| if odd(&e[1]) > odd(&e[0]) { e[1].at } else { e[0].at });
            self.remark(Fault::new(say!("The cuts at this corner cross each other in the bar, so its length is not certain. Join this corner in another way, or measure the bar there")).at(at.unwrap_or(b.frame.origin())));
        }
        Ok((b, m))
    }

    pub(super) fn frame_of(&mut self, s: &Step, q: &Wanted) -> Do<()> {
        let lines = self.frame_lines(s, q)?;
        let turn = self.num(&q.turn)?;
        let gap = self.num(&q.gap)?;
        if gap < 0.0 { return Err(Fault::new(say!("The gap cannot be less than nothing")).fix(say!("Use no gap"), Mend::Set(at(s.id, "gap"), 0.0)).into()); }
        let usual = Arc::new(self.section(s, q, 0)?);
        let mut kinds: Vec<Arc<Section>> = vec![usual.clone()];
        let mut legs = vec![];
        for (key, path) in lines {
            let (mut section, mut by) = (usual.clone(), turn);
            if let Some(u) = q.unlike(key) {
                by += self.num(&u.turn)?;
                if !u.size.is_empty() && u.size != q.size { let k = self.section(s, q, key)?; section = kinds.iter().find(|q| ***q == k).cloned().unwrap_or_else(|| { let k = Arc::new(k); kinds.push(k.clone()); k }); }
            }
            legs.push(Leg { key, path, section, turn: by.to_radians() });
        }
        let there: Vec<&Bar> = self.bodies.iter().filter_map(|b| self.bars.get(&b.id)).map(|b| &**b).collect();
        let w = Wish { spot: q.spot, meet: &q.meet, gap, cope: q.cope, whole: q.whole, joints: &q.joints, there: &there };
        let (bars, corners, notes) = lay(legs, &w).map_err(|n| Fault::new(n.why).at(n.at))?;
        drop(there);
        for n in notes { self.remark(Fault::new(n.why).at(n.at)); }
        self.did = Did { corners, ..Did::default() };
        let marks: Vec<u32> = bars.iter().map(|b| { let f = self.eng.own(s.id, b.key); self.know(f, Knows::bar(b)); f }).collect();
        let made = bars.par_iter().zip(&marks).map(|(b, f)| self.tried(b, *f)).collect::<Do<Vec<(Bar, Made)>>>()?;
        for (b, m) in made {
            let b_ = self.solid(Name { step: s.id, piece: b.key }, m)?;
            self.bars.insert(b_.id, Arc::new(b));
            self.bodies.push(b_);
        }
        Ok(())
    }

    /// A bar as something solid. The kernel sometimes leaves a bar as it is at a round one of the same size, or a scrap of it, and does not say so.
    /// With `strict` that is a fault. `back` cuts the scrap off this far behind the middle of a round bar.
    fn bar_body(&self, b: &Bar, f: u32, strict: bool, back: Option<f64>) -> Do<Made> {
        let s = &b.section;
        let Some(ends) = &b.ends else {
            let mix = path_mix(s.shape.mix(Mix::new("ring").frame(&b.frame).int(f)), &b.path);
            return self.one(mix.done(), f, |cx| Occt.sweep(cx, &s.shape.profile(b.frame), &b.path));
        };
        // how far before its line the bar begins, and the planes that cut it then
        let start = |e: &End| -> (f64, Vec<(Vec3, Vec3)>) {
            if e.trims.is_empty() { return (0.0, vec![]); }
            let flats = e.flats(s);
            if let [(o, k)] = flats[..] && e.rounds().next().is_none() && k.dot(e.into) > 1.0 - 1e-12 { return ((o - e.at).dot(e.into), vec![]); }
            let mut lo = f64::INFINITY;
            // two cuts meet in a point that lies between the corners, so each of them counts by itself
            for (o, k) in &flats { for p in &s.hull { lo = lo.min(e.cut(&Trim::Flat { o: *o, k: *k }, *p)); } }
            // at a round bar it begins at the middle of that
            for (o, axis, _) in e.rounds() {
                let k = (e.into - axis * axis.dot(e.into)).normalized().unwrap_or(e.into);
                for p in &s.hull { lo = lo.min(e.cut(&Trim::Flat { o, k }, *p)); }
                if flats.is_empty() && e.trims.len() == 1 && k.dot(e.into) > 1.0 - 1e-12 { return (lo, flats); }
            }
            (lo - 1.0, flats)
        };
        let (a, b_) = (start(&ends[0]), start(&ends[1]));
        let wide = |e: &End, k: Vec3| 4.0 * s.reach() / k.dot(e.into).abs().max(0.05) + 20.0;
        let whole = if b.is_straight() {
            let base = b.frame.with_origin(b.frame.origin() + b.frame.z() * a.0);
            let dir = b.frame.z() * (b.len - a.0 - b_.0);
            if a.0 + b_.0 > b.len - 1e-3 { return Err(Fault::new(say!("A bar is too short for its corners")).at(b.frame.origin()).into()); }
            self.one(s.shape.mix(Mix::new("pull").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.extrude(cx, &s.shape.profile(base), dir))?
        } else {
            // a bend cannot begin before its line does, so a straight piece leads there; where it ends later, the piece that is too much is cut off
            let mut segs = vec![];
            let (lo, hi) = (a.0.min(0.0), b_.0.min(0.0));
            if lo < -1e-9 { segs.push(Seg3::Line { a: ends[0].at + ends[0].into * lo, b: ends[0].at }); }
            segs.extend(b.path.segs.iter().cloned());
            if hi < -1e-9 { segs.push(Seg3::Line { a: ends[1].at, b: ends[1].at + ends[1].into * hi }); }
            let (path, from) = (Path { segs }, b.frame.with_origin(b.frame.origin() + b.frame.z() * lo));
            self.one(path_mix(s.shape.mix(Mix::new("led").frame(&from).int(f)), &path).done(), f, |cx| Occt.sweep(cx, &s.shape.profile(from), &path))?
        };
        let mut planes: Vec<(Vec3, Vec3, f64)> = vec![];
        let mut rounds: Vec<(Vec3, Vec3, f64, f64)> = vec![];
        for (e, (lo, flats)) in ends.iter().zip([&a, &b_]) {
            for (o, k) in flats { let on = e.at + e.into * ((*o - e.at).dot(*k) / k.dot(e.into)); planes.push((on, *k, wide(e, *k))); }
            if !b.is_straight() && flats.is_empty() && *lo > 1e-9 { planes.push((e.at + e.into * *lo, e.into, wide(e, e.into))); }
            for (o, axis, r) in e.rounds() {
                let mid = o + axis * (e.at - o).dot(axis);
                let lean = (1.0 - axis.dot(e.into).powi(2)).max(0.0).sqrt();
                rounds.push((mid, axis, r, (3.0 * s.reach() + 2.0 * r) / lean.max(0.05) + 20.0));
                // what would stand out behind the middle of the round bar
                if let Some(k) = (e.into - axis * axis.dot(e.into)).normalized().filter(|k| {
                    // one that is no wider than the round one falls apart there by itself
                    let side = k.cross(axis);
                    let wide_ = s.hull.iter().map(|p| (e.at + e.x * p.x + e.y * p.y - o).dot(side).abs()).fold(0.0, f64::max);
                    (back.is_some() || wide_ > r + 1e-6) && (lean < 1.0 - 1e-12 || !b.is_straight() || !flats.is_empty() || e.trims.len() > 1)
                }) { let on = e.at + e.into * (((o - e.at).dot(k) - back.unwrap_or(0.0)) / k.dot(e.into)); planes.push((on, k, wide(e, k))); }
            }
        }
        if planes.is_empty() && rounds.is_empty() { return Ok(whole); }
        let mix = planes.iter().fold(Mix::new("trimmed").key(whole.key).int(f).int(u32::from(strict)).num(back.unwrap_or(-1.0)), |m, (o, k, w)| m.vec(*o).vec(*k).num(*w));
        let mix = rounds.iter().fold(mix, |m, (o, k, r, l)| m.vec(*o).vec(*k).num(*r).num(*l));
        self.one(mix.done(), f, |cx| {
            let mut tools = vec![];
            for (o, k, w) in &planes { tools.push(beyond(cx, *o, *k, *w)?); }
            for (o, axis, r, l) in &rounds { let x = Frame::from_z(*o - *axis * *l, *axis).ok_or_else(|| kern_script::KernelError::failed(say!("a bar has no direction")))?; tools.push(Occt.cylinder(cx, &x, *r, 2.0 * l)?); }
            // the flat cuts first: one of them goes through the middle of a round one
            let (flat, round) = tools.split_at(planes.len());
            let less = |b: &Body, t: &[Body]| Occt.boolean(cx, BoolOp::Difference, &[b], &t.iter().collect::<Vec<_>>());
            let mut out = if flat.is_empty() { vec![whole.body.clone()] } else { less(&whole.body, flat)? };
            if !round.is_empty() {
                let sum = |l: &[Body]| -> KResult<f64> { Ok(l.iter().map(|b| Ok(Occt.mass(b)?.volume)).collect::<KResult<Vec<f64>>>()?.iter().sum()) };
                // one after the other, so that none is left out unseen
                let mut was = sum(&out)?;
                for t in round.chunks(if strict { 1 } else { round.len() }) {
                    out = out.iter().map(|b| less(b, t)).collect::<KResult<Vec<_>>>()?.concat();
                    let now = sum(&out)?;
                    if strict && was - now < 1e-6 * was.max(1.0) { return Err(kern_script::KernelError::failed(say!("a round bar took nothing away"))); }
                    was = now;
                }
            }
            // what is left over behind a round bar goes
            let mut v = out.iter().map(|b| Ok(Occt.mass(b)?.volume)).collect::<KResult<Vec<f64>>>()?;
            while out.len() > 1 { let i = if v[0] < v[1] { 0 } else { 1 }; out.remove(i); v.remove(i); }
            let out = out.pop().ok_or_else(|| kern_script::KernelError::failed(say!("nothing is left of a bar between its corners")))?;
            if strict && !b.measures(&out)? { return Err(kern_script::KernelError::failed(say!("a bar is not as long as its cuts say"))); }
            Ok(out)
        })
    }

    /// The bar and the end of it that a face closes.
    fn bar_end(&self, f: &Face) -> Do<(usize, usize, Arc<Bar>)> {
        let (b, i) = self.face(f)?;
        let is = self.bodies[b].faces[i];
        let bar = self.bars.get(&self.bodies[b].id).filter(|q| q.ends.is_some() && is.step == self.bodies[b].id.step && is.copy == q.key);
        match (bar, is.side) { (Some(q), Side::Start(_)) => Ok((b, 0, q.clone())), (Some(q), Side::End(_)) => Ok((b, 1, q.clone())), _ => no(say!("A cap closes the end of a bar of a frame. Click the cut face of one")) }
    }
    pub(super) fn cap(&mut self, s: &Step, q: &Cap) -> Do<()> {
        if q.ends.is_empty() { return no(say!("Click the open ends of bars")); }
        let t = self.size(s.id, "t", &q.t, 3.0)?;
        let back = self.num(&q.back)?;
        if back < 0.0 { return Err(Fault::new(say!("This cannot be less than nothing")).fix(say!("Use 0 mm"), Mend::Set(at(s.id, "back"), 0.0)).into()); }
        let (mut change, mut new, mut lost): (Vec<(usize, Vec<Made>)>, Vec<Made>, _) = (vec![], vec![], vec![]);
        let mut plates = vec![];
        for (n, f) in q.ends.iter().enumerate() {
            let (b, side, bar) = match self.bar_end(f) { Ok(x) => x, Err(crate::fault::Stop::Fault(e)) if e.why.contains("is gone") => { lost.push(n); continue; } Err(e) => return Err(e) };
            let Some(ends) = &bar.ends else { continue };
            let (e, sec) = (&ends[side], &bar.section);
            let flats = e.flats(sec);
            if flats.len() > 1 || e.rounds().next().is_some() { return Err(Fault::new(say!("This end is not one flat face, so no plate closes it")).at(e.at).into()); }
            let (o, k) = flats.first().copied().unwrap_or((e.at, e.into));
            let shape = match q.seat {
                Seat::In => {
                    if sec.of == "slots" { return Err(Fault::new(say!("This profile is not hollow. Put the cap on its end")).at(e.at).into()); }
                    let hole = sec.shape.holes.iter().max_by(|a, b| { let w = |h: &[(u32, Piece)]| h.iter().map(|p| p.1.at(0.5).0.dist(sec.core)).fold(0.0, f64::max); w(a).total_cmp(&w(b)) });
                    let Some(h) = hole else { return Err(Fault::new(say!("This profile is not hollow. Put the cap on its end")).at(e.at).into()) };
                    Shape { outer: super::circuit::round(h.clone(), true), holes: vec![] }
                }
                _ => {
                    let (w, l) = { let (lo, hi) = crate::shape::extent(&[sec.shape.moved(1.0, |p| { let (k, c) = (-sec.turn).sin_cos(); let d = p - sec.core; Point2::new(d.x * c - d.y * k, d.x * k + d.y * c) })]); (hi.x - lo.x - 2.0 * back, hi.y - lo.y - 2.0 * back) };
                    if w.min(l) < 0.5 { return Err(Fault::new(say!("So far back nothing is left of the cap")).fix(say!("Use 0 mm"), Mend::Set(at(s.id, "back"), 0.0)).into()); }
                    let r = app_doc::norms::family(&sec.of).and_then(|f| f.make(&sec.size)).map_or(0.0, |m| if let app_doc::norms::Make::Box { t, .. } = m { (2.0 * t - back).max(0.0) } else { 0.0 });
                    sec.along(&if sec.round.is_some() { Shape::circle(Point2::ZERO, w) } else { Shape::rect(Point2::ZERO, w, l, r) })
                }
            };
            // between these two depths under the cut
            let (lo, hi) = match q.seat { Seat::Flush => (0.0, t), Seat::On => (-t, 0.0), Seat::In => (back, back + t) };
            let plate = Bar {
                key: number(n), section: Arc::new(Section::new(String::new(), "", "", None, shape, Even::No)), path: Path { segs: vec![Seg3::Line { a: e.at + e.into * lo, b: e.at + e.into * hi }] },
                frame: Frame::new(e.at, e.into, e.x).unwrap_or(Frame::WORLD), len: 0.0, ends: None, doubt: false,
            };
            new.push(self.slab(s, n, &plate, (o, k), (lo, hi))?);
            let (lo, hi) = crate::shape::extent(std::slice::from_ref(&plate.section.shape));
            let r = app_doc::sums::number;
            let two = |v: f64| r((v * 100.0).round() / 100.0);
            plates.push(Plate { name: if sec.round.is_some() { format!("End cap ⌀{} × {}", two(hi.x - lo.x), two(t)) } else { let (a, b) = (hi.x - lo.x, hi.y - lo.y); format!("End cap {} × {} × {}", two(a.max(b)), two(a.min(b)), two(t)) }, material: sec.material });
            let mut b2 = (*bar).clone();
            if let Some(ends) = &mut b2.ends {
                let e = &mut ends[side];
                e.free = false;
                if q.seat == Seat::Flush {
                    let trim = Trim::Flat { o: o + k * t, k };
                    e.trims = vec![trim];
                    let on = e.at + e.into * ((o + k * t - e.at).dot(k) / k.dot(e.into));
                    let wide = 4.0 * sec.reach() / k.dot(e.into).max(0.05) + 20.0;
                    let g = self.eng.own(s.id, 4096 + number(n));
                    self.know(g, Knows::Slice { n: k });
                    let i = change.iter().position(|c| c.0 == b);
                    let was = i.map_or_else(|| Made { body: self.bodies[b].body.clone(), key: self.bodies[b].key }, |i| change[i].1[0].clone());
                    let m = self.op(Mix::new("shorter").key(was.key).vec(on).vec(k).num(wide).int(g).done(), g, |cx| { let block = beyond(cx, on, k, wide)?; Occt.boolean(cx, BoolOp::Difference, &[&was.body], &[&block]) })?;
                    match i { Some(i) => change[i].1 = m, None => change.push((b, m)) }
                    // the same block for the script, no wider than it has to be, as it goes through all that lies there
                    let r = (sec.reach() + 1.0) / k.dot(e.into);
                    if let Some(frame) = Frame::new(on, -k, k.any_perp().unwrap_or(Vec3::X)) { self.did.prisms.push((self.bodies[b].id, super::metal::Prism { frame, shape: Shape::rect(Point2::ZERO, 2.0 * r, 2.0 * r, 0.0), lo: 0.0, hi: t + 1.0, how: app_doc::steps::Blend::Cut })); }
                }
            }
            self.bars.insert(self.bodies[b].id, Arc::new(b2));
        }
        if new.is_empty() { return Err(Fault::new(say!("The ends it closed are gone")).fix(say!("Delete this step"), Mend::Delete(s.id)).into()); }
        if !lost.is_empty() { self.remark(Fault::new(say!("{n} of the ends it closed is gone|{n} of the ends it closed are gone", n = lost.len())).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(s.id, lost))); }
        self.settle(s.id, change, new)?;
        for (i, p) in plates.into_iter().enumerate() { self.plates.insert(Name { step: s.id, piece: number(i) }, p); }
        Ok(())
    }
    /// The piece of a bar between two planes that are parallel to a cut.
    fn slab(&mut self, s: &Step, n: usize, p: &Bar, (o, k): (Vec3, Vec3), (lo, hi): (f64, f64)) -> Do<Made> {
        let d = p.frame.z();
        let c = k.dot(d);
        if c > 1.0 - 1e-12 { let z = (o - p.frame.origin()).dot(d); return self.bar(s, number(n), p.frame, &p.section.shape, z + lo, z + hi); }
        let f = self.eng.own(s.id, number(n));
        let hit = |h: f64| -> Vec<f64> { p.section.hull.iter().map(|q| (o + k * h - p.frame.to_world(Vec3::new(q.x, q.y, 0.0))).dot(k) / c).collect() };
        let (a, b) = (hit(lo).into_iter().fold(f64::INFINITY, f64::min) - 1.0, hit(hi).into_iter().fold(f64::NEG_INFINITY, f64::max) + 1.0);
        let (from, to) = (p.frame.origin() + d * a, p.frame.origin() + d * b);
        let e = |at: Vec3, into: Vec3, o: Vec3, k: Vec3| End { at, into, x: p.frame.x(), y: p.frame.y(), trims: vec![Trim::Flat { o, k }], free: false };
        let q = Bar { path: Path { segs: vec![Seg3::Line { a: from, b: to }] }, frame: p.frame.with_origin(from), len: b - a, ends: Some([e(from, d, o + k * lo, k), e(to, -d, o + k * hi, -k)]), ..p.clone() };
        self.know(f, Knows::bar(&q));
        self.bar_body(&q, f, false, None)
    }

    pub(super) fn gusset(&mut self, s: &Step, q: &Gusset) -> Do<()> {
        if q.at.is_empty() { return no(say!("Click two flat faces that meet in a corner")); }
        let (w, h, t) = (self.size(s.id, "w", &q.w, 80.0)?, self.size(s.id, "h", &q.h, 80.0)?, self.size(s.id, "t", &q.t, 5.0)?);
        let (tip, nick, off) = (self.num(&q.tip)?.max(0.0), self.num(&q.nick)?.max(0.0), self.num(&q.off)?);
        if tip >= w.min(h) { return Err(Fault::new(say!("The blunt points are wider than the plate")).fix(say!("Make them sharp"), Mend::Set(at(s.id, "tip"), 0.0)).into()); }
        if nick >= w.min(h) { return Err(Fault::new(say!("The cut in the corner is larger than the plate")).fix(say!("Leave it out"), Mend::Set(at(s.id, "nick"), 0.0)).into()); }
        let (mut new, mut lost, mut plates) = (vec![], vec![], vec![]);
        for (n, (a, b)) in q.at.iter().enumerate() {
            let (Ok((i, k)), Ok((j, l))) = (self.face(a), self.face(b)) else { lost.push(n); continue };
            let (fa, fb) = (lies(&self.bodies[i].body)?[k].clone(), lies(&self.bodies[j].body)?[l].clone());
            let (Sits::Plane { o: pa, n: na }, Sits::Plane { o: pb, n: nb }) = (fa.sits, fb.sits) else { return no(say!("A gusset stands between two flat faces")) };
            let Some(e) = na.cross(nb).normalized() else { return no(say!("These two faces are parallel. A gusset stands in a corner")) };
            // along each face, away from the other one's inside
            let (ua, ub) = ((nb - na * na.dot(nb)).normalized().unwrap_or(nb), (na - nb * na.dot(nb)).normalized().unwrap_or(na));
            let c = na.dot(nb);
            let (da, db) = (pa.dot(na), pb.dot(nb));
            let p = na * ((da - c * db) / (1.0 - c * c)) + nb * ((db - c * da) / (1.0 - c * c));
            let span = |l: &kern_occt::show::Lie| l.rim.iter().map(|q| q.dot(e)).fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
            let (sa, sb) = (span(&fa), span(&fb));
            let (lo, hi) = (sa.0.max(sb.0), sa.1.min(sb.1));
            if hi - lo < 1e-3 { return Err(Fault::new(say!("These two faces do not stand side by side")).at(p + e * lo).into()); }
            let p = p + e * ((lo + hi) / 2.0 + off);
            if t > hi - lo + 1e-6 || off.abs() + t / 2.0 > (hi - lo) / 2.0 + 1e-6 { self.remark(Fault::new(say!("The gusset stands out beside the bars")).at(p)); }
            let Some(f) = Frame::new(p, e, ua) else { return no(say!("The corner has no direction")) };
            let at = |v: Vec3| Point2::new(v.dot(f.x()), v.dot(f.y()));
            let mut c: Vec<Point2> = vec![];
            for v in [ua * nick, ua * w, ua * w + na * tip, ub * h + nb * tip, ub * h, ub * nick] { let v = at(v); if c.last().is_none_or(|l| l.dist(v) > 1e-6) { c.push(v); } }
            if c.len() > 1 && c[0].dist(c[c.len() - 1]) < 1e-6 { c.pop(); }
            let area: f64 = (0..c.len()).map(|i| c[i].cross(c[(i + 1) % c.len()])).sum();
            if area < 0.0 { c.reverse(); }
            let shape = Shape { outer: (0..c.len()).map(|i| (number(i) + 1, Piece::Line { a: c[i], b: c[(i + 1) % c.len()] })).collect(), holes: vec![] };
            new.push(self.bar(s, number(n), f, &shape, -t / 2.0, t / 2.0)?);
            self.did.prisms.push((Name { step: s.id, piece: number(n) }, super::metal::Prism { frame: f, shape, lo: -t / 2.0, hi: t / 2.0, how: app_doc::steps::Blend::New }));
            let two = |v: f64| app_doc::sums::number((v * 100.0).round() / 100.0);
            plates.push(Plate { name: format!("Gusset {} × {} × {}", two(w.max(h)), two(w.min(h)), two(t)), material: self.bars.get(&self.bodies[i].id).and_then(|b| b.section.material) });
        }
        if new.is_empty() { return Err(Fault::new(say!("The faces it stood between are gone")).fix(say!("Delete this step"), Mend::Delete(s.id)).into()); }
        if !lost.is_empty() { self.remark(Fault::new(say!("{n} of its corners is gone|{n} of its corners are gone", n = lost.len())).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(s.id, lost))); }
        self.settle(s.id, vec![], new)?;
        for (i, p) in plates.into_iter().enumerate() { self.plates.insert(Name { step: s.id, piece: number(i) }, p); }
        Ok(())
    }
}

fn path_mix(m: Mix, p: &Path) -> Mix {
    p.segs.iter().fold(m, |m, s| match s {
        Seg3::Line { a, b } => m.text("line").vec(*a).vec(*b), Seg3::Arc { a, mid, b } => m.text("arc").vec(*a).vec(*mid).vec(*b),
        Seg3::Spline(p) | Seg3::Through(p) => p.iter().fold(m.text("places"), |m, p| m.vec(*p)),
        Seg3::Nurbs(c) => c.poles.iter().fold(m.text("nurbs").int(c.degree as u32), |m, p| m.vec(*p)).nums(c.knots.iter().copied()).nums(c.weights.iter().copied()),
        Seg3::Helix { frame, r, pitch, turns, grow } => m.text("helix").frame(frame).nums([*r, *pitch, *turns, *grow]),
    })
}

/// The pieces of a bar, to find its faces again: where each begins and how it bends.
pub(crate) fn stretches(b: &Bar) -> Vec<Stretch> {
    let mut f = b.frame;
    let mut out = vec![];
    for s in &b.path.segs {
        let one = Path { segs: vec![s.clone()] };
        let (a, z) = super::path_end(&one, true);
        let bend = if let Seg3::Arc { a, mid, b } = s { let (c, x, y, w) = super::curve::round(*a, *mid, *b); x.cross(y).normalized().map(|n| (c, n, w)) } else { None };
        out.push(Stretch { from: f, len: super::curve::length(&one), bend, end: a });
        let x = crate::bars::carried(&one, f.x());
        f = Frame::new(a, z, x).unwrap_or(f);
    }
    out
}
