//! Does it hold?
use crate::{Answer, Drawn, Job, Lack, Place, add, heat, len};
use app_doc::trial::{Grip as Holds, Push};
use app_solve::cells::{P, Skin, cross, dot, sub, unit};
use app_solve::strength::{self as solve, Faces, Field, Hold, Load, Near, Solid, Stress, Task, Warm, mises};
use app_solve::system::Grip;

/// How far the number at the hardest place can be trusted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trust {
    /// Only a quick look so far.
    Rough,
    /// Looking closer changed it by this share only.
    Settled(f64),
    /// It grows the closer one looks: a sharp inside corner. The number is for a corner rounded by [`ROUND`].
    Sharp,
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
    /// N that each hold takes, by its number, and N mm around the middle of its faces.
    pub taken: Vec<(u32, P, P)>,
    /// So close to a hold, mm, nothing was counted: there the numbers only show how the hold was drawn.
    pub beside: f64,
}

/// The faces of a skin alone.
fn only(s: &Skin, faces: &[u32]) -> Skin { let l: Vec<usize> = (0..s.tri.len()).filter(|t| faces.contains(&s.face[*t])).collect(); Skin { pts: s.pts.clone(), tri: l.iter().map(|t| s.tri[*t]).collect(), face: l.iter().map(|t| s.face[*t]).collect() } }

/// What a pin with this force presses into the faces, all together, against what was asked for.
fn pin_fits(solids: &[Solid], on: &[Faces], force: P) -> bool {
    let way = unit(force);
    let (mut sum, mut all) = ([0.0; 3], 0.0);
    for f in on { let s = &solids[f.body].skin; for t in (0..s.tri.len()).filter(|t| f.faces.contains(&s.face[*t])) { let [a, b, c] = s.corners(t); let n = cross(sub(b, a), sub(c, a)); let w = len(n) / 2.0; let q = (-dot(unit(n), way)).max(0.0); sum = add(sum, unit(n), -w * q); all += w * q * q; } }
    all > 0.0 && len(sub(sum.map(|v| v / all), way)) < 0.03
}

fn loads(job: &Job) -> Vec<Load> {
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
            let grows = v / mises(&was.4).max(1e-12) - 1.0;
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

pub fn answer(job: &Job, hear: &mut dyn FnMut(f64) -> bool) -> Result<Answer, Lack> {
    let t = &job.ask.trial;
    let warm_too = job.ask.warm_too();
    let warmth = if warm_too { Some(heat::warmth(job, &mut |p| hear(p * 0.3))?) } else { None };
    let from = if warm_too { 0.3 } else { 0.0 };
    // each hold as what it keeps from moving, and whose it is
    let (mut holds, mut of) = (vec![], vec![]);
    for h in &t.holds {
        let on = job.on(&h.faces);
        if on.is_empty() { continue; }
        let mut put = |grip| { holds.push(Hold { on: on.clone(), grip }); of.push(h.id); };
        match (h.grip, job.ask.seat(&h.faces).and_then(|s| s.round)) {
            (Holds::Fixed, _) => put(Grip::All),
            (Holds::Turns, Some(r)) => { put(Grip::Slides); put(Grip::Along(r.axis)); }
            _ => put(Grip::Slides),
        }
    }
    let loads = loads(job);
    let task = Task { solids: &job.solids, cells: &job.cells, holds: &holds, loads: &loads, touches: &job.touches };
    let warm = warmth.as_ref().map(|w| Warm { field: Field::Heat(w), calm: heat::ROOM });
    let end = if job.rough { 1.0 } else { 0.75 };
    let a = solve::solve(&task, warm, &mut |p| hear(from + p * (end - from))).map_err(|n| job.lack(n))?;

    let yields: Vec<f64> = job.which.iter().map(|b| job.ask.bodies[*b].material.yields).collect();
    // what is right beside a hold is left out
    let beside = job.size;
    let held: Vec<Option<Skin>> = job.solids.iter().enumerate().map(|(b, s)| { let l: Vec<u32> = holds.iter().flat_map(|h| &h.on).filter(|f| f.body == b).flat_map(|f| f.faces.iter().copied()).collect(); (!l.is_empty()).then(|| only(&s.skin, &l)) }).collect();
    let near: Vec<Option<Near>> = held.iter().map(|s| s.as_ref().map(Near::new)).collect();
    let counts = |b: usize, p: P, s: &Stress| { let v = mises(s) / yields[b]; if v > 0.0 && near[b].as_ref().is_some_and(|n| n.nearest(p, beside).is_some()) { 0.0 } else { v } };
    let hardest = |a: &solve::Answer, within: Option<(P, P)>| a.hardest(&job.solids, within, counts);
    let (body, at, out, face, s) = hardest(&a, None).ok_or(Lack::Empty)?;
    let sum = |s: &Stress| s[0] + s[1] + s[2] >= 0.0;
    let mut peak = Peak { place: Place { body, at, out, face }, stress: mises(&s), pulled: sum(&s), trust: Trust::Rough };
    if !job.rough {
        // the same place again and again with smaller cubes, until the number stays
        let h = job.size;
        let look = Look { task: &task, hardest: &hardest, worked: &|b, s| mises(s) / yields[b] };
        match a.closer(&task, at, h * 2.0, h / 4.0, &mut |p| hear(0.75 + p * 0.1), |a, hear| Some(look.deeper(a, hardest(a, around(at, h))?, h / 4.0, 3, 0.85, hear))) {
            Ok(Some(Ok((hit, stress, trust)))) => peak = Peak { place: Place { body: hit.0, at: hit.1, out: hit.2, face: hit.3 }, stress: stress * if trust == Trust::Sharp { yields[hit.0] } else { 1.0 }, pulled: sum(&hit.4), trust },
            Ok(Some(Err(solve::No::Stopped))) | Err(solve::No::Stopped) => return Err(Lack::Stopped),
            _ => {}
        }
    }
    let limit = yields[peak.place.body];
    let drawn: Vec<Drawn> = job.which.iter().enumerate().map(|(i, b)| Drawn::new(&job.ask.bodies[*b].mesh, job.size * if job.rough { 0.7 } else { 0.5 }, |p, n| { let (u, s) = a.at(i, p, n); (mises(&s) * limit / yields[i], u) })).collect();
    let mut far = (peak.place, 0.0);
    let mut pushed = 0.0f64;
    let on: Vec<Faces> = t.case().map_or(vec![], |c| c.loads.iter().flat_map(|l| job.on(&l.faces)).collect());
    for (body, d) in drawn.iter().enumerate() { for (c, v) in d.mesh.v.iter().zip(&d.bent.v) {
        let m = len([v[1] as f64, v[2] as f64, v[3] as f64]);
        let face = c[6].to_bits();
        if m > far.1 { far = (Place { body, at: [c[0] as f64, c[1] as f64, c[2] as f64], out: [c[3] as f64, c[4] as f64, c[5] as f64], face }, m); }
        if m > pushed && on.iter().any(|f| f.body == body && f.faces.contains(&face)) { pushed = m; }
    } }
    let mut taken: Vec<(u32, P, P)> = vec![];
    for ((f, m), id) in a.taken.iter().zip(&of) { match taken.iter_mut().find(|t| t.0 == *id) { Some(t) => { t.1 = add(t.1, *f, 1.0); t.2 = add(t.2, *m, 1.0); } None => taken.push((*id, *f, *m)) } }
    // around the middle of the faces instead of the corner of the drawing
    for (id, f, m) in &mut taken { if let Some(s) = t.hold(*id).and_then(|h| job.ask.seat(&h.faces)) { *m = sub(*m, cross(s.mid, *f)); } }
    let whole = |mut p: Place| { p.body = job.which[p.body]; p };
    peak.place = whole(peak.place);
    let warmed = warmth.as_ref().map(|w| heat::told(job, w).0);
    Ok(Answer {
        rough: job.rough, key: job.ask.key(), drawn: job.all(drawn), warmed, cells: job.count(), size: job.size, grams: job.grams(), seconds: 0.0,
        strain: Some(Strain { peak, holds: if peak.stress > 0.0 { limit / peak.stress } else { f64::INFINITY }, far: (whole(far.0), far.1), pushed, limit, taken, beside }),
    })
}
