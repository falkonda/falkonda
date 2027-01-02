//! Does it hold?
use crate::join::{Bolt, Pair, stands};
use crate::tired::{Tire, Tires};
use crate::{Answer, Drawn, Job, Size, Lack, Place, add, heat, len};
use app_doc::trial::{Comes, Grip as Holds, Push};
use app_solve::cells::{P, Skin, cross, dot, sub, unit};
use app_solve::strength::{self as solve, Faces, Field, Hold, Load, Near, Solid, Stress, Task, Warm, mises};
use app_solve::meet::Between;
use app_solve::sway::gives_way;

use app_solve::system::Grip;
use rayon::prelude::*;

/// How far the number at the hardest place can be trusted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trust {
    /// Only a quick look so far.
    Rough,
    /// Looking closer changed it by this share only.
    Settled(f64),
    /// It grows the closer one looks: a sharp inside corner. The number is for a corner rounded by [`ROUND`].
    Sharp,
    /// It grows the closer one looks, where another part presses on this one: there the stress changes within a hair's breadth.
    Pressed,
}
/// What a sharp inside corner is taken for, mm: no tool leaves less.
pub const ROUND: f64 = 0.5;
/// How much harder the round is worked than the ball around the sharp corner, half as large as the round (`tests/ask.rs`).
const BALL: f64 = 1.77;
/// Looking closer that changes the number by less than this is the end of it.
const STAYS: f64 = 0.08;

/// The place that gives way first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak { pub place: Place, /** N/mm² */ pub stress: f64, /** Pulled apart rather than pressed together. */ pub pulled: bool, pub trust: Trust }

#[derive(Clone, Debug)]
pub struct Strain {
    pub peak: Peak,
    /// How many times this load it stands until the hardest place gives way.
    pub holds: f64,
    /// Where it moves most, and how far, mm.
    pub far: (Place, f64),
    /// How far the pushed faces move, mm.
    pub pushed: f64,
    /// N/mm² where the body with the hardest place gives way. The colours of the others are scaled to it.
    pub limit: f64,
    /// N/mm² that show right at a hold or a screw and do not count, if that is clearly more than the highest that does; else 0.
    pub edge: f64,
    /// N that each hold takes, by its number, and N mm around the middle of its faces.
    pub taken: Vec<(u32, P, P)>,
    /// So close to a hold, mm, nothing was counted: there the numbers only show how the hold was drawn.
    pub beside: f64,
    /// When something thin bends out of its way, long before it breaks. None: not looked at, or it could not be said.
    pub gives: Option<Gives>,
    /// Where each body gets tired first, if the load comes again and again.
    pub tires: Tires,
}
/// How many times this load it takes, without end if none does it, and the bodies as they bend then; the largest movement is 1.
#[derive(Clone, Debug)]
pub struct Gives { pub times: f64, pub drawn: Vec<Option<Drawn>> }

/// The faces of a skin alone.
pub(crate) fn only(s: &Skin, faces: &[u32]) -> Skin { let l: Vec<usize> = (0..s.tri.len()).filter(|t| faces.contains(&s.face[*t])).collect(); Skin { pts: s.pts.clone(), tri: l.iter().map(|t| s.tri[*t]).collect(), face: l.iter().map(|t| s.face[*t]).collect() } }

/// What a pin with this force presses into the faces, all together, against what was asked for.
fn pin_fits(solids: &[Solid], on: &[Faces], force: P) -> bool {
    let way = unit(force);
    let (mut sum, mut all) = ([0.0; 3], 0.0);
    for f in on { let s = &solids[f.body].skin; for t in (0..s.tri.len()).filter(|t| f.faces.contains(&s.face[*t])) { let [a, b, c] = s.corners(t); let n = cross(sub(b, a), sub(c, a)); let w = len(n) / 2.0; let q = (-dot(unit(n), way)).max(0.0); sum = add(sum, unit(n), -w * q); all += w * q * q; } }
    all > 0.0 && len(sub(sum.map(|v| v / all), way)) < 0.03
}

pub(crate) fn loads(job: &Job) -> Vec<Load> {
    let mut out = vec![];
    let Some(c) = job.ask.trial.case() else { return out };
    let one = job.ask.times() != 1.0;
    for l in &c.loads {
        let on = job.on(&l.faces);
        let Some(seat) = job.ask.seat(&l.faces) else { continue };
        let size = if one { 1.0 } else { l.size };
        let way = job.ask.way(l);
        match l.push {
            Push::Pressure => out.push(Load::Pressure { on, much: size }),
            Push::Twist => out.push(Load::Twist { on, at: seat.round.map_or(seat.mid, |r| r.o), along: way, much: size * 1000.0 }),
            Push::Force => {
                let force = way.map(|v| v * size);
                if let Some(r) = seat.round.filter(|_| !l.even) {
                    // a pin can only push across; what goes along the bore is spread evenly
                    let along = r.axis.map(|v| v * dot(force, r.axis));
                    let across = sub(force, along);
                    if len(across) > 1e-9 * size && pin_fits(&job.solids, &on, across) {
                        if len(along) > 1e-6 * size { out.push(Load::Push { on: on.clone(), force: along }); }
                        out.push(Load::Pin { on, force: across });
                        continue;
                    }
                }
                out.push(Load::Push { on, force });
            }
        }
    }
    if c.weight { out.push(Load::Weight { pull: [0.0, 0.0, -9.81] }); }
    out
}

type Hit = (usize, P, P, u32, Stress);
fn around(at: P, d: f64) -> Option<(P, P)> { Some((at.map(|v| v - d), at.map(|v| v + d))) }
/// Looks closer and closer at the hardest place.
struct Look<'l> { task: &'l Task<'l, 'l>, hardest: &'l dyn Fn(&solve::Answer, Option<(P, P)>) -> Option<Hit>, /** Share of what the material stands. */ worked: &'l dyn Fn(usize, &Stress) -> f64 }
impl Look<'_> {
    /// `a` has cubes of `size` around the place `was`. Gives the place, its stress (as a share of what the material stands if it is sharp) and how far to trust it.
    fn deeper(&self, a: &solve::Answer, was: Hit, size: f64, more: u32, from: f64, hear: &mut dyn FnMut(f64) -> bool) -> Result<(Hit, f64, Trust), solve::No> {
        let (fine, end) = (size / 3.0, (from + 1.0) / 2.0);
        let r = ROUND / 2.0;
        a.closer(self.task, was.1, size * 2.4, fine, &mut |p| hear(from + p * (end - from)), |b, hear| {
            let Some(hit) = (self.hardest)(b, around(was.1, size * 1.2)) else { return Ok((was, mises(&was.4), Trust::Rough)) };
            let v = mises(&hit.4);
            // the hardest place may only have moved on to where it was as hard before
            let grows = v / mises(&was.4).max(mises(&a.at(hit.0, hit.1, hit.2).1)).max(1e-12) - 1.0;
            if std::env::var("LOUD").is_ok() { println!("  closer: cubes of {fine:.3}, {:.2?} {:.2} then {:.2?} {v:.2}", was.1, mises(&was.4), hit.1); }
            if grows < STAYS { return Ok((hit, v, Trust::Settled(grows.abs()))); }
            if fine > r * 0.45 && more > 0 { return self.deeper(b, hit, fine, more - 1, end, hear); }
            // the stress in a sharp corner has no end, but the ball around it does not care how small the cubes are
            let ball = |r: f64| if r > size * 2.0 { a.around(was.1, r, self.worked) } else { b.around(hit.1, r, self.worked) };
            let sees = r.max(fine * 2.2);
            let one = ball(sees);
            let steep = if sees > r { ((one / ball(sees * 1.6).max(1e-12)).ln() / 1.6f64.ln()).clamp(0.0, 0.6) } else { 0.0 };
            Ok((hit, BALL * one * (sees / r).powf(steep), Trust::Sharp))
        })?
    }
}

/// What holds and what pushes. `of`: whose each hold is.
pub(crate) struct Set { pub holds: Vec<Hold>, pub of: Vec<u32>, pub loads: Vec<Load> }
pub(crate) fn set(job: &Job) -> Set {
    // each hold as what it keeps from moving
    let (mut holds, mut of) = (vec![], vec![]);
    for h in &job.ask.trial.holds {
        let on = job.on(&h.faces);
        if on.is_empty() { continue; }
        let mut put = |grip| { holds.push(Hold { on: on.clone(), grip }); of.push(h.id); };
        match (h.grip, job.ask.seat(&h.faces).and_then(|s| s.round)) {
            (Holds::Fixed, _) => put(Grip::All),
            (Holds::Turns, Some(r)) => { put(Grip::Slides); put(Grip::Along(r.axis)); }
            _ => put(Grip::Slides),
        }
    }
    Set { holds, of, loads: loads(job) }
}
pub(crate) fn work<'j>(job: &'j Job, task: &Task<'_, 'j>, warm: Option<Warm<'j>>, hear: &mut dyn FnMut(f64) -> bool) -> Result<solve::Answer<'j>, Lack> { solve::solve(task, warm, hear).map_err(|n| job.lack(n)) }
/// Where bodies only lie on each other, larger cells find out quickly what touches. The small ones begin with that.
pub(crate) fn begun<'j>(job: &'j Job, task: &Task<'_, 'j>, warm: Option<Warm<'j>>, hear: &mut dyn FnMut(f64) -> bool) -> Result<solve::Answer<'j>, Lack> {
    if job.rough || job.touches.iter().all(|t| !matches!(t.how, Between::Rubs { .. })) || warm.is_some() { return work(job, task, warm, hear); }
    let first = Job::new(job.ask, Size::Next)?;
    if first.count() * 2 > job.count() { return work(job, task, warm, hear); }
    let Set { holds, loads, .. } = set(&first);
    let task1 = Task { calm: 0.01, ..first.task(&holds, &loads) };
    let like = work(&first, &task1, None, &mut |p| hear(p * 0.3))?;
    solve::solve_like(task, warm, &like, &mut |p| hear(0.3 + p * 0.7)).map_err(|n| job.lack(n))
}
impl Job<'_> {
    pub(crate) fn task<'t>(&'t self, holds: &'t [Hold], loads: &'t [Load]) -> Task<'t, 't> { Task { solids: &self.solids, cells: &self.cells, holds, loads, touches: &self.touches, screws: &self.screws, calm: if self.rough { 0.03 } else { solve::CALM } } }

    /// N/mm² where a body stays bent. A screw is as strong as its class, not as the steel it is drawn with.
    fn yields(&self, b: usize) -> f64 { let q = self.which[b]; self.joined.bolts.iter().find(|s| s.body == q).map_or(self.ask.bodies[q].material.yields, |s| stands(s.class)) }
    /// The pairs and the screws with what they do.
    pub(crate) fn told(&self, a: Option<&solve::Answer>) -> (Vec<Pair>, Vec<Bolt>) {
        let (mut pairs, mut bolts) = (self.joined.pairs.clone(), self.joined.bolts.clone());
        let Some(a) = a else { return (pairs, bolts) };
        let mut slips = vec![(false, true); pairs.len()];
        for (t, of) in a.told.iter().zip(&self.of) {
            let Some(p) = of.map(|p| &mut pairs[p]) else { continue };
            p.presses += t.presses; p.holds += t.holds; p.could += t.could; p.area += t.area; p.before += t.before;
            p.slid = p.slid.max(t.slid); p.opened = p.opened.max(t.opened);
            let s = &mut slips[of.unwrap_or(0)];
            if t.area > 0.0 { *s = (true, s.1 && t.slips); }
        }
        for (p, s) in pairs.iter_mut().zip(slips) { p.slips = s.0 && s.1; }
        for ((s, i), (tight, pulls)) in self.screws.iter().zip(&self.bolts).zip(a.tight.iter().zip(&a.pulls)) {
            let b = &mut bolts[*i];
            (b.tight, b.pulls) = (*tight, *pulls);
            // what the load adds around the shank, bending included
            let x = unit(cross(s.z, if s.z[0].abs() < 0.7 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
            let y = cross(s.z, x);
            let r = (b.area / std::f64::consts::PI).sqrt();
            for h in [0.1, 0.5, 0.9] { for k in 0..16 {
                let w = f64::from(k) * std::f64::consts::TAU / 16.0;
                let n = add(x.map(|v| v * w.cos()), y, w.sin());
                let p = add(add(s.o, n, r), s.z, s.from + h * (s.to - s.from));
                let along = |t: &Stress| { let m = [[t[0], t[3], t[5]], [t[3], t[1], t[4]], [t[5], t[4], t[2]]]; dot(s.z, m.map(|m| dot(m, s.z))) };
                b.sways = b.sways.max((along(&a.at(s.body, p, n).1) - a.first_at(s.body, p, n).map_or(0.0, |t| along(&t))).abs());
            } }
        }
        (pairs, bolts)
    }
}
/// The share of the load that is reached when a place that has the stress `s` under it gives way, turned around: 1 gives way just now, less holds.
/// `before`: what was there already when the screws had been tightened. That part does not grow with the load.
fn share(before: Option<Stress>, s: &Stress, yields: f64) -> f64 {
    let Some(b) = before else { return mises(s) / yields };
    let both = |a: &Stress, b: &Stress| 0.5 * ((a[0] - a[1]) * (b[0] - b[1]) + (a[1] - a[2]) * (b[1] - b[2]) + (a[2] - a[0]) * (b[2] - b[0])) + 3.0 * (a[3] * b[3] + a[4] * b[4] + a[5] * b[5]);
    let d: Stress = std::array::from_fn(|c| s[c] - b[c]);
    let (x, y, z) = (both(&d, &d), both(&b, &d), both(&b, &b) - yields * yields);
    if z >= 0.0 { return 1e3; }
    // z + 2 k y + k² x = 0; 1/k is the larger root of z u² + 2 y u + x = 0
    (-y - (y * y - z * x).sqrt()) / z
}

pub fn answer(job: &Job, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
    let clock = std::time::Instant::now();
    let say = |w: &str| if std::env::var("LOUD").is_ok() { println!("  {w} {:.2} s", clock.elapsed().as_secs_f64()); };
    let t = &job.ask.trial;
    let warm_too = job.ask.warm_too();
    let warmth = if warm_too { Some(heat::warmth(job, &mut |p| hear(p * 0.3))?) } else { None };
    let from = if warm_too { 0.3 } else { 0.0 };
    let Set { holds, of, loads } = set(job);
    let task = job.task(&holds, &loads);
    let warm = warmth.as_ref().map(|w| Warm { field: Field::Heat(w), calm: heat::ROOM });
    let end = if job.rough { 1.0 } else { 0.6 };
    let a = begun(job, &task, warm, &mut |p| hear(from + p * (end - from)))?;

    say("solved");
    let yields: Vec<f64> = (0..job.which.len()).map(|b| job.yields(b)).collect();
    // what is right beside a hold, a head or a thread is left out
    let held: Vec<Option<Skin>> = job.solids.iter().enumerate().map(|(b, s)| { let l: Vec<u32> = holds.iter().flat_map(|h| &h.on).filter(|f| f.body == b).flat_map(|f| f.faces.iter().copied()).collect(); (!l.is_empty()).then(|| only(&s.skin, &l)) }).collect();
    let near: Vec<Option<Near>> = held.iter().map(|s| s.as_ref().map(Near::new)).collect();
    // screws and bearings are judged by what they carry, not by the stress in the simple shape they are taken for
    let plain: Vec<bool> = job.which.iter().map(|b| job.joined.plain[*b]).collect();
    let some = plain.contains(&false);
    let left_out = |b: usize, p: P| some && plain[b] || job.joined.beside.iter().any(|s| s.has(p)) || near.iter().flatten().any(|n| n.nearest(p, job.size[b]).is_some_and(|q| q.2 <= job.size[b]));


    let counts = |b: usize, p: P, s: &Stress| { let v = mises(s) / yields[b]; if v > 0.0 && left_out(b, p) { 0.0 } else { v } };
    let whole = |a: &solve::Answer, b: usize, p: P, s: &Stress| if a.screws.is_empty() { counts(b, p, s) } else if left_out(b, p) { 0.0 } else { share(a.first_at(b, p, [0.0; 3]), s, yields[b]) };
    let hardest = |a: &solve::Answer, within: Option<(P, P)>| a.hardest(&job.solids, within, counts);
    // the same place again and again with smaller cubes, until the number stays: what it comes to, and how much more than in the first look
    let refine = |was: Hit, hear: &mut dyn FnMut(f64) -> bool| -> Result<(Hit, f64, f64, Trust), Lack> {
        let h = job.size[was.0];
        let none = (was, mises(&was.4), 1.0, Trust::Rough);
        let look = Look { task: &task, hardest: &hardest, worked: &|b, s| mises(s) / yields[b] };
        match a.closer(&task, was.1, h * 2.0, h / 4.0, &mut |p| hear(p * 0.4), |a, hear| Some(look.deeper(a, hardest(a, around(was.1, h))?, h / 4.0, 3, 0.4, hear))) {
            Ok(Some(Ok((hit, stress, trust)))) => { let v = stress * if trust == Trust::Sharp { yields[hit.0] } else { 1.0 };
                let first = mises(&a.at(hit.0, hit.1, hit.2).1);
                Ok((hit, v, if first > 0.0 { v / first } else { 1.0 }, trust))
            }
            Ok(Some(Err(solve::No::Stopped))) | Err(solve::No::Stopped) => Err(Lack::Stopped),
            _ => Ok(none),
        }
    };
    let coarse = a.hardest(&job.solids, None, |b, p, s| whole(&a, b, p, s)).ok_or(Lack::Empty)?;
    let sum = |s: &Stress| s[0] + s[1] + s[2] >= 0.0;
    if std::env::var("LOUD").is_ok() { println!("  hardest at first: cubes of {:.3}, {:.2?} {:.2}, when only tightened {:?}", job.size[coarse.0], coarse.1, mises(&coarse.4), a.first_at(coarse.0, coarse.1, coarse.2).map(|s| mises(&s))); }
    let (hit, stress, more, trust) = if job.rough { (coarse, mises(&coarse.4), 1.0, Trust::Rough) } else { refine(coarse, &mut |p| hear(end + p * 0.15))? };
    // what looks like a corner may be the rim of where two parts press on each other
    let trust = if trust == Trust::Sharp && job.touches.iter().any(|m| matches!(m.how, Between::Rubs { .. }) && (m.a == hit.0 && Near::new(&job.solids[m.b].skin).nearest(hit.1, ROUND).is_some() || m.b == hit.0 && Near::new(&job.solids[m.a].skin).nearest(hit.1, ROUND).is_some())) { Trust::Pressed } else { trust };
    say("closer");
    let peak = Peak { place: Place { body: hit.0, at: hit.1, out: hit.2, face: hit.3 }, stress, pulled: sum(&hit.4), trust };
    // a corner that works the material harder there does so for the screws and for the load
    let used = if a.screws.is_empty() { stress / yields[hit.0] } else {
        // where the load adds most, and where the stress is highest near that
        let there = |h: &Hit| share(a.first_at(h.0, h.1, h.2), &a.at(h.0, h.1, h.2).1, yields[h.0] / more.max(1e-9));
        there(&coarse).max(there(&hit))
    };
    let limit = yields[peak.place.body];
    let drawn: Vec<Drawn> = job.which.iter().enumerate().map(|(i, b)| Drawn::new(&job.ask.bodies[*b].mesh, job.size[i] * if job.rough { 0.7 } else { 0.5 }, |p, n| { let (u, s) = a.at(i, p, n); (mises(&s) * limit / yields[i], u) })).collect();
    let mut far = (peak.place, 0.0);
    let mut pushed = 0.0f64;
    let on: Vec<Faces> = t.case().map_or(vec![], |c| c.loads.iter().flat_map(|l| job.ask.on(&l.faces)).collect());
    for (body, d) in drawn.iter().enumerate() { for (c, v) in d.mesh.v.iter().zip(&d.bent.v) {
        let m = len([v[1] as f64, v[2] as f64, v[3] as f64]);
        let face = c[6].to_bits();
        if m > far.1 { far = (Place { body, at: [c[0] as f64, c[1] as f64, c[2] as f64], out: [c[3] as f64, c[4] as f64, c[5] as f64], face }, m); }
        if m > pushed && on.iter().any(|f| f.body == job.which[body] && f.faces.contains(&face)) { pushed = m; }
    } }
    // what shows right at the holds and the screws, where it does not count
    let mut edge = 0.0f64;
    for (b, d) in drawn.iter().enumerate() { for (c, v) in d.mesh.v.iter().zip(&d.bent.v) {
        let much = v[0] as f64 * yields[b] / limit;
        if v[0] as f64 > 1.2 * stress && much > edge && left_out(b, [c[0] as f64, c[1] as f64, c[2] as f64]) { edge = much; }
    } }
    // where each body gets tired first
    let mut tires: Tires = vec![];
    if t.case().is_some_and(|c| c.comes != Comes::Once) {
        let signed = |s: &Stress| if sum(s) { mises(s) } else { -mises(s) };
        let hits: Vec<(f64, Hit, Tire)> = drawn.par_iter().enumerate().filter(|(b, _)| !plain[*b]).filter_map(|(b, d)| {
            let breaks = job.ask.bodies[job.which[b]].material.tires().map_or(yields[b], |t| t.breaks);
            d.mesh.v.iter().filter_map(|c| {
                let (p, n) = ([c[0] as f64, c[1] as f64, c[2] as f64], [c[3] as f64, c[4] as f64, c[5] as f64]);
                if left_out(b, p) { return None; }
                let s = a.at(b, p, n).1;
                let f = a.first_at(b, p, n).unwrap_or([0.0; 6]);
                let moves = mises(&std::array::from_fn(|c| s[c] - f[c]));
                let face = c[6].to_bits();
                let tire = Tire { place: Place { body: b, at: p, out: n, face }, moves, before: signed(&f), during: signed(&s) };
                Some((moves / breaks / (1.0 - (tire.before + tire.during).max(0.0) / 2.0 / breaks).max(0.05), (b, p, n, face, s), tire))
            }).max_by(|a, b| a.0.total_cmp(&b.0))
        }).collect();
        let most = hits.iter().map(|h| h.0).fold(0.0, f64::max);
        for (v, hit, mut tire) in hits {
            // the first of all is looked at as closely as the hardest place
            let more = if job.rough { 1.0 } else if hit.0 == coarse.0 && len(sub(hit.1, coarse.1)) < job.size[hit.0] * 2.0 { stress / mises(&hit.4).max(1e-12) } else if v == most { refine(hit, &mut |p| hear(end + 0.15 + p * 0.05))?.2 } else { 1.0 };
            (tire.moves, tire.before, tire.during) = (tire.moves * more, tire.before * more, tire.during * more);
            tire.place.body = job.which[tire.place.body];
            tires.push(tire);
        }
    }
    say("drawn");
    let gives = if job.rough { None } else {
        match gives_way(&task, &a, 1, 1e-2, 10.0 / used.max(1e-12), &mut |p| hear(end + 0.2 + p * (0.95 - end - 0.2))) {
            Ok(w) => { let mut like = Some(drawn.clone()); Some(match w.ways.first() { Some(f) => Gives { times: f.much, drawn: crate::sway::drawn(job, &w, 0, &mut like) }, None => Gives { times: f64::INFINITY, drawn: vec![] } }) }
            Err(solve::No::Stopped) => return Err(Lack::Stopped),
            Err(_) => None,
        }
    };
    say("buckled");
    let mut taken: Vec<(u32, P, P)> = vec![];
    for ((f, m), id) in a.taken.iter().zip(&of) { match taken.iter_mut().find(|t| t.0 == *id) { Some(t) => { t.1 = add(t.1, *f, 1.0); t.2 = add(t.2, *m, 1.0); } None => taken.push((*id, *f, *m)) } }
    // around the middle of the faces instead of the corner of the drawing
    for (id, f, m) in &mut taken { if let Some(s) = t.hold(*id).and_then(|h| job.ask.seat(&h.faces)) { *m = sub(*m, cross(s.mid, *f)); } }
    let beside = job.size[peak.place.body];
    let named = |mut p: Place| { p.body = job.which[p.body]; p };
    let warmed = warmth.as_ref().map(|w| heat::told(job, w).0);
    let (pairs, bolts) = job.told(Some(&a));
    Ok(Answer {
        rough: job.rough, key: job.ask.key(), drawn: job.all(drawn), warmed, flowed: None, swung: None, pairs, bolts, cells: job.count(), size: beside, grams: job.grams(), seconds: 0.0,
        strain: Some(Strain { peak: Peak { place: named(peak.place), ..peak }, holds: if used > 0.0 { 1.0 / used } else { f64::INFINITY }, far: (named(far.0), far.1), pushed, limit, taken, beside, edge, gives, tires }),
    })
}
