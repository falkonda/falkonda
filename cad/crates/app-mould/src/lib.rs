//! Moulds. See `Cargo.toml`.
//!
//! The halves are never drawn: they are what is left of a block when the part is taken out of it. So nothing can overlap and nothing can be missing.
//! What has to be found is only where they come apart. Everything below is seen along the way the mould opens, which is `z` there.
pub mod check;
pub mod extras;
mod line;
mod outline;
mod part;
mod pull;
mod see;
mod slide;

pub use line::Line;
pub use outline::Outline;
pub use part::{Clash, Parting};
pub use pull::Trap;
pub use see::{Skin, View};
pub use slide::{Column, Slide};

use kern_math::{Frame, Vec2, Vec3};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Ctx, KResult, KernelError};

#[derive(Clone, Copy, Debug)]
pub struct Ask {
    /// The direction the upper half leaves in, if somebody chose one.
    pub pull: Option<Vec3>,
    /// Steel around the part: at the sides, above and below.
    pub side: f64, pub over: f64,
    /// No more slides than this.
    pub slides: usize,
}

/// Why there is no mould.
#[derive(Clone, Debug)]
pub enum Stop {
    /// Held from all sides at these places, mm³ in all.
    Held { at: Vec<Vec3>, room: f64 },
    /// It could come out from there, but no slide was found that fits through.
    Slide { at: Vec3, way: Vec3 },
    /// The line between the halves would not be level.
    Line(Clash),
    /// A piece of the mould would hang in the air or belong to both halves.
    Loose(Vec3),
    /// The part has gaps or faces that lie wrong.
    Part(String),
    Kernel(KernelError),
}
impl Ask {
    /// What is usual for a part of this size.
    pub fn usual(size: f64, kind: extras::Kind) -> Self { let side = match kind { extras::Kind::Inject => (0.25 * size).clamp(16.0, 50.0), _ => (0.15 * size).clamp(10.0, 30.0) }; Self { pull: None, side, over: if kind == extras::Kind::Inject { side } else { side * 0.8 }, slides: 4 } }
}
impl From<KernelError> for Stop { fn from(e: KernelError) -> Self { Self::Kernel(e) } }

/// How it is going to come apart.
#[derive(Clone, Debug)]
pub struct Plan { pub f: Frame, pub slides: Vec<Slide>, pub parting: Parting, /** Cells of this size were looked at. */ pub px: f64 }

/// The pieces of a mould around a part.
#[derive(Clone)]
pub struct Mould { pub plan: Plan, pub block: Body, pub upper: Body, pub lower: Body, pub slides: Vec<Body> }

/// Looks for a way to open it and makes the pieces. Where the best direction does not work out, the next ones are tried.
pub fn make(cx: &Ctx, part: &Body, ask: &Ask) -> Result<(Mould, Skin), Stop> {
    let s = Skin::new(part)?;
    let usual = (s.bounds.size().norm() / 360.0).max(0.01);
    let (m, good) = with(cx, part, &s, ask, usual, usual)?;
    // an undercut that is thinner than the grid is wide shows only when it is tried out: looked at once more, closer, unless that takes minutes
    if !good && s.tri.len() < 15_000 && let Ok((n, true)) = with(cx, part, &s, ask, 0.35 * usual, usual) { return Ok((n, s)); }
    Ok((m, s))
}
/// The first one that opens without touching anything, else the first one at all.
fn with(cx: &Ctx, part: &Body, s: &Skin, ask: &Ask, px: f64, proof: f64) -> Result<(Mould, bool), Stop> {
    let lines = pull::lines(s);
    let ups: Vec<Vec3> = match ask.pull { Some(d) => vec![d], None => pull::best(s, &lines, 2.0 * px).into_iter().map(|c| c.line).collect() };
    let (mut first, mut touches) = (None, None);
    for up in ups.into_iter().take(3) {
        match along(cx, part, s, up, &lines, px, ask).and_then(|p| build(cx, part, &p, s, ask)) {
            Ok(m) => if prove(part, &m, proof)?.hits.is_empty() { return Ok((m, true)) } else { touches.get_or_insert(m); },
            Err(Stop::Kernel(e)) if e.kind == kern_script::kernel::ErrorKind::Cancelled => return Err(Stop::Kernel(e)),
            Err(e) => { first.get_or_insert(e); }
        }
    }
    if let Some(m) = touches { return Ok((m, false)); }
    let wrong = Occt.check(part)?;
    if !wrong.is_empty() { return Err(Stop::Part(wrong.join(", "))); }
    Err(first.unwrap_or_else(|| KernelError::failed("no direction was found in which a mould can open").into()))
}

fn along(cx: &Ctx, part: &Body, s: &Skin, up: Vec3, lines: &[Vec3], px: f64, ask: &Ask) -> Result<Plan, Stop> {
    if cx.cancel.is_cancelled() { return Err(KernelError::cancelled().into()); }
    let size = s.bounds.size().norm();
    let v = View::new(s, pull::frame(s, up), px, 3);
    let gaps = pull::sound(&v, 2.0 * s.chord + 1e-3);
    let traps = pull::traps(&v, &gaps);
    let (ways, held) = pull::slides(s, up, lines, traps, px, ask.slides);
    if held.len() > 3 { return Err(Stop::Held { at: some(&held), room: held.iter().map(|t| t.room).sum() }); }
    let room = (0.03 * size).clamp(0.5, 3.0);
    let mut slides = vec![];
    for w in &ways { match slide::columns(cx, part, &v, s, w, &ways, room)? { Some(l) => slides.push(l), None => return Err(Stop::Slide { at: some(&w.traps)[0], way: w.view.f.z() }) } }
    let parting = part::parting(&v, s, &slides, room).map_err(Stop::Line)?;
    Ok(Plan { f: v.f, slides, parting, px })
}
/// A few places that stand for many, the middle of them first.
fn some(t: &[Trap]) -> Vec<Vec3> {
    let m = t.iter().fold(Vec3::ZERO, |s, t| s + t.p) / t.len().max(1) as f64;
    let mut out: Vec<Vec3> = t.iter().min_by(|a, b| a.p.dist(m).total_cmp(&b.p.dist(m))).map(|t| t.p).into_iter().collect();
    while out.len() < 4 { let Some(p) = t.iter().map(|t| (out.iter().map(|o| o.dist(t.p)).fold(f64::INFINITY, f64::min), t.p)).max_by(|a, b| a.0.total_cmp(&b.0)).filter(|x| x.0 > 2.0) else { break }; out.push(p.1); }
    out
}

fn build(cx: &Ctx, part: &Body, plan: &Plan, s: &Skin, ask: &Ask) -> Result<Mould, Stop> {
    let f = plan.f;
    let b = kern_math::Aabb3::from_points(s.at.iter().map(|p| f.to_local(*p)));
    let (lo, hi) = (b.min - Vec3::new(ask.side, ask.side, ask.over), b.max + Vec3::new(ask.side, ask.side, ask.over));
    let bar = |a: Vec3, b: Vec3| Occt.cuboid(cx, &f.with_origin(f.to_world(a)), b - a);
    let block = bar(lo, hi)?;
    let mut rest = Occt.boolean(cx, BoolOp::Difference, &[&block], &[part])?;
    // a hollow inside of the part is no piece of the mould
    let corner = f.to_world(lo);
    rest.retain(|b| b.bounds().is_ok_and(|x| x.inflate(1e-3).contains(corner)) || f.z().dot(Vec3::Z).abs() < 0.9999);
    let mut slides = vec![];
    for l in &plan.slides {
        // as far out as the block reaches on this side
        let far = (0..8).map(|i| f.to_world(Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })).dot(l.way())).fold(f64::NEG_INFINITY, f64::max);
        let all = l.columns.iter().map(|c| c.out.column(cx, &l.f, c.foot, far + 1.0)).collect::<KResult<Vec<_>>>()?;
        let tool = if all.len() == 1 { all } else { Occt.boolean(cx, BoolOp::Union, &[&all[0]], &all[1..].iter().collect::<Vec<_>>())? };
        let (r, t): (Vec<&Body>, Vec<&Body>) = (rest.iter().collect(), tool.iter().collect());
        let mine = Occt.boolean(cx, BoolOp::Intersection, &r, &t)?;
        let left = Occt.boolean(cx, BoolOp::Difference, &r, &t)?;
        let mut mine = mine;
        mine.sort_by(|a, b| volume(b).total_cmp(&volume(a)));
        let mut mine = mine.into_iter();
        let Some(first) = mine.next() else { return Err(Stop::Slide { at: corner, way: l.way() }) };
        slides.push(first);
        rest = left;
        // crumbs that don't hang on the slide are the halves' again
        rest.extend(mine);
    }
    // what is left in a hollow that only opens to a slide goes with it
    if plan.slides.iter().any(|s| s.columns.iter().any(|c| c.deep)) {
        let mut stay = vec![];
        for b in rest { if b.bounds()?.inflate(1e-3).contains(corner) || !given(cx, part, plan, &mut slides, &b, true)? { stay.push(b); } }
        rest = stay;
    }
    // what lies below the line between the halves
    let line = &plan.parting.line;
    let (floor, roof) = (lo.z - 1.0, hi.z + 1.0);
    let mut low = vec![if line.is_level() { bar(lo - Vec3::new(1.0, 1.0, 1.0), Vec3::new(hi.x + 1.0, hi.y + 1.0, line.pts[0].y))? } else {
        // the path as the upper side of a flat shape, pushed through the whole block
        let u = f.x() * line.along.x + f.y() * line.along.y;
        let w = f.z().cross(u);
        let far = (Vec2::new(lo.x, lo.y).norm().max(Vec2::new(hi.x, hi.y).norm()).max(Vec2::new(lo.x, hi.y).norm()).max(Vec2::new(hi.x, lo.y).norm())) + 2.0;
        let mut p: Vec<Vec2> = line.pts.iter().copied().filter(|p| p.x > -far && p.x < far).collect();
        p.insert(0, Vec2::new(-far, line.pts[0].y));
        p.push(Vec2::new(far, line.pts[line.pts.len() - 1].y));
        let flat = Frame::new(f.origin() - w * far, -w, u).ok_or_else(|| KernelError::failed("no plane for the line between the halves"))?;
        // `flat` looks the other way, so its second axis is checked and not assumed
        let up = flat.y().dot(f.z()).signum();
        let mut all: Vec<Vec2> = [Vec2::new(-far, floor), Vec2::new(far, floor)].into_iter().chain(p.into_iter().rev()).map(|p| Vec2::new(p.x, p.y * up)).collect();
        if up < 0.0 { all.reverse(); }
        all.dedup_by(|a, b| a.dist(*b) < 1e-7);
        let outer = (0..all.len()).map(|i| kern_script::kernel::Seg2::Line { a: all[i], b: all[(i + 1) % all.len()] }).collect();
        Occt.extrude(cx, &kern_script::kernel::Profile { frame: flat, outer, holes: vec![] }, w * (2.0 * far))?
    }];
    for (o, h) in &plan.parting.own {
        let (a, b) = line.span();
        if *h < b { let c = o.column(cx, &f, *h, if line.is_level() { b } else { roof })?; low = Occt.boolean(cx, BoolOp::Difference, &low.iter().collect::<Vec<_>>(), &[&c])?; }
        if *h > a { let c = o.column(cx, &f, if line.is_level() { a } else { floor }, *h)?; low = Occt.boolean(cx, BoolOp::Union, &low.iter().collect::<Vec<_>>(), &[&c])?; }
    }
    let (r, t): (Vec<&Body>, Vec<&Body>) = (rest.iter().collect(), low.iter().collect());
    let under = Occt.boolean(cx, BoolOp::Intersection, &r, &t)?;
    let above = Occt.boolean(cx, BoolOp::Difference, &r, &t)?;
    let v = View::new(s, f, plan.px, 3);
    let mut halves = [vec![], vec![]];
    for (side, b) in under.into_iter().map(|b| (0, b)).chain(above.into_iter().map(|b| (1, b))) {
        match belongs(&v, s, &b, side) { Ok(to) => halves[to].push(b), Err(Stop::Loose(at)) => if !given(cx, part, plan, &mut slides, &b, false)? { return Err(Stop::Loose(at)); }, Err(e) => return Err(e) }
    }
    let mut whole = vec![];
    for h in halves {
        let v: Vec<&Body> = h.iter().collect();
        let mut all = match v[..] { [] => return Err(Stop::Loose(corner)), [b] => vec![b.clone()], [a, ref more @ ..] => Occt.boolean(cx, BoolOp::Union, &[a], more)? };
        all.sort_by(|a, b| volume(b).total_cmp(&volume(a)));
        // what hangs on nothing may leave with a slide
        for b in &all[1..] { if !given(cx, part, plan, &mut slides, b, false)? { return Err(Stop::Loose(b.mass()?.center)); } }
        whole.extend(all.into_iter().next());
    }
    let [lower, upper] = <[Body; 2]>::try_from(whole).map_err(|_| Stop::Loose(corner))?;
    let m = Mould { plan: plan.clone(), block, upper, lower, slides };
    // whatever a cut of solids got wrong shows in the sum
    let off = [part, &m.upper, &m.lower].into_iter().chain(&m.slides).map(volume).sum::<f64>() / volume(&m.block) - 1.0;
    if off.abs() > 1e-6 { return Err(KernelError::failed(format!("the pieces of the mould don't fill their block: {off:.1e} of it is wrong")).into()); }
    Ok(m)
}
/// Joins a piece to a slide that it can leave with. False if there is none.
fn given(cx: &Ctx, part: &Body, plan: &Plan, slides: &mut [Body], b: &Body, deep: bool) -> Result<bool, Stop> {
    let s = Skin::new(b)?;
    let p = Skin::new(part)?;
    for (l, body) in plan.slides.iter().zip(slides.iter_mut()) {
        if deep && !l.columns.iter().any(|c| c.deep) || check::moves(&s, l.way(), &[&p], plan.px).is_some() { continue; }
        let mut one = Occt.boolean(cx, BoolOp::Union, &[body], &[b])?;
        if one.len() == 1 && let Some(o) = one.pop() { *body = o; return Ok(true); }
    }
    Ok(false)
}
pub fn volume(b: &Body) -> f64 { b.mass().map_or(0.0, |m| m.volume) }

fn volume_of(s: &Skin) -> f64 { (0..s.tri.len()).map(|t| { let [a, b, c] = s.corners(t); a.dot(b.cross(c)) }).sum::<f64>() / 6.0 }

/// Which half a piece goes with: what has the part above it can only go down. 1 is the upper one. `side` holds for what is free to go both ways.
fn belongs(v: &View, part: &Skin, b: &Body, side: usize) -> Result<usize, Stop> {
    let s = Skin::like(b, part.chord)?;
    let slack = 2.0 * (s.chord + part.chord) + 2e-3;
    let (mut up, mut down, mut both, mut at) = (0.0, 0.0, 0.0, Vec3::ZERO);
    for t in 0..s.tri.len() {
        let [a, b, c] = s.corners(t);
        let x = (b - a).cross(c - a);
        let Some(n) = x.normalized() else { continue };
        let size = x.norm() / 2.0;
        for m in [(a + b + c) / 3.0, (a * 4.0 + b + c) / 6.0, (a + b * 4.0 + c) / 6.0, (a + b + c * 4.0) / 6.0] {
            let p = m - n * slack;
            match (v.free(p), v.clear(p)) { (true, false) => up += size, (false, true) => down += size, (false, false) => { if size > 1e-3 { at = p; } both += size } _ => {} }
        }
    }
    let all = up + down + both;
    if all < 1e-9 { return Ok(side); }
    let crumb = volume(b) < 1e-6 * volume_of(part);
    if !crumb && (up.min(down) > 0.01 * all || both > 0.05 * all) { return Err(Stop::Loose(if both > 0.0 { at } else { b.mass()?.center })); }
    Ok(usize::from(up > down))
}

/// How well the pieces fill their block, and the worst place at which one touches another when they come apart: slides first, then the halves.
#[derive(Clone, Debug)]
pub struct Proof { pub block: f64, pub filled: f64, pub hits: Vec<(String, check::Hit)> }
pub fn prove(part: &Body, m: &Mould, px: f64) -> KResult<Proof> {
    let p = Skin::new(part)?;
    let (u, l) = (Skin::like(&m.upper, p.chord)?, Skin::like(&m.lower, p.chord)?);
    let s = m.slides.iter().map(|b| Skin::like(b, p.chord)).collect::<KResult<Vec<_>>>()?;
    let mut hits = vec![];
    for (i, a) in s.iter().enumerate() {
        let rest: Vec<&Skin> = [&p, &u, &l].into_iter().chain(&s[i + 1..]).collect();
        if let Some(h) = check::moves(a, m.plan.slides[i].way(), &rest, px) { hits.push((format!("slide {}", i + 1), h)); }
    }
    if let Some(h) = check::moves(&u, m.plan.f.z(), &[&p, &l], px) { hits.push(("upper half".into(), h)); }
    if let Some(h) = check::moves(&l, -m.plan.f.z(), &[&p], px) { hits.push(("lower half".into(), h)); }
    Ok(Proof { block: volume(&m.block), filled: volume(part) + volume(&m.upper) + volume(&m.lower) + m.slides.iter().map(volume).sum::<f64>(), hits })
}
/// A place as a frame sees it, without its height.
pub fn flat(f: &Frame, p: Vec3) -> Vec2 { let q = f.to_local(p); Vec2::new(q.x, q.y) }
/// The same movement with the exact shapes, by another way than `prove`: every piece is moved in some steps, and what it shares with the pieces that
/// still stand is measured. Gives the largest volume, mm³. Slow, so it is for tests and for doubts.
pub fn pulled(cx: &Ctx, part: &Body, m: &Mould, steps: &[f64]) -> KResult<f64> {
    let mut worst = 0.0f64;
    let mut pull = |a: &Body, d: Vec3, rest: &[&Body]| -> KResult<()> {
        let mut same: Vec<(u32, u32)> = a.face_tags.iter().chain(&a.edge_tags).flatten().map(|f| (*f, *f)).collect();
        same.sort_unstable();
        same.dedup();
        for s in steps {
            let a = Occt.transform(cx, a, &kern_math::Transform::translation(d * *s), &same)?;
            for b in rest { worst = worst.max(Occt.boolean(cx, kern_script::kernel::BoolOp::Intersection, &[&a], &[*b])?.iter().map(volume).sum()); }
        }
        Ok(())
    };
    for (i, s) in m.slides.iter().enumerate() {
        let rest: Vec<&Body> = [part, &m.upper, &m.lower].into_iter().chain(&m.slides[i + 1..]).collect();
        pull(s, m.plan.slides[i].way(), &rest)?;
    }
    pull(&m.upper, m.plan.f.z(), &[part, &m.lower])?;
    pull(&m.lower, -m.plan.f.z(), &[part])?;
    Ok(worst)
}
