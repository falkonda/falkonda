//! What a mould needs besides its cavity: pins that line the halves up, a way in for the material, a way out for the air, and trays in which
//! halves of silicone are cast.
use crate::line::rims;
use crate::see::{Skin, View};
use crate::{Mould, Plan, Stop, volume};
use kern_math::{Aabb3, Frame, Vec2, Vec3};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Ctx, KResult};

/// What the mould is made of and how it is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { /** Steel or aluminium, and hot plastic under pressure. */ Inject, /** Halves of silicone, cast in trays, and resin that is poured in. */ Silicone, /** Printed halves, and resin that is poured in. */ Print }

/// What to add.
#[derive(Clone, Copy, Debug)]
pub struct Extras { pub kind: Kind, pub pins: bool, pub feed: bool, pub vents: bool, /** From which side it is filled, one of the sides of the block; else the best one. */ pub from: Option<Vec3>, /** How deep a vent may be before plastic gets into it. */ pub vent: f64 }

/// What was added and where.
#[derive(Clone, Debug, Default)]
pub struct Added {
    /// Middle of each pin where it stands on the lower half, and its diameter.
    pub pins: Vec<(Vec3, f64)>,
    /// Where the material comes into the part, and where it comes into the mould.
    pub gate: Option<(Vec3, Vec3)>,
    pub vents: Vec<Vec3>,
    /// Places where nothing could be put, and why.
    pub missed: Vec<(&'static str, Vec3)>,
    /// How much of the block became channels and play.
    pub room: f64,
}

/// A place at the edge of the part from which a straight way leads out along the line between the halves.
#[derive(Clone, Copy)]
struct Out { p: Vec2, d: Vec2, h: f64, /** How thick the part is there. */ thick: f64, /** How far it is to the side of the block. */ far: f64 }

struct Site<'a> { v: View, plan: &'a Plan, lo: Vec3, hi: Vec3, outs: Vec<Out> }

const WAYS: [Vec2; 4] = [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)];

impl<'a> Site<'a> {
    fn new(part: &Skin, m: &'a Mould) -> KResult<Self> {
        let plan = &m.plan;
        let v = View::new(part, plan.f, plan.px, 3);
        let b = Skin::new(&m.block)?;
        let b = Aabb3::from_points(b.at.iter().map(|p| plan.f.to_local(*p)));
        let empty: Vec<bool> = (0..v.len()).map(|c| v.on(c).is_empty()).collect();
        let (of, n) = v.groups(&empty);
        let rim = rims(&v, part, &of, n, &[]).swap_remove(of[0] as usize);
        let mut s = Self { v, plan, lo: b.min, hi: b.max, outs: vec![] };
        for r in rim {
            let h = plan.parting.line.at(r.p);
            // the line has to meet the part itself here, and not the steel over or under it
            let inside = s.v.stands(r.p);
            let _ = inside;
            for d in WAYS {
                let t = s.v.stands(r.p - d * (2.0 * part.chord + 1e-3));
                let (Some(a), Some(b)) = (t.first(), t.last()) else { continue };
                if h < a[0] - 1e-3 || h > b[1] + 1e-3 { continue; }
                let far = s.side(r.p, d);
                if s.open(r.p + d * (1.5 * s.v.px), d, far - 1.5 * s.v.px, 0.0) { s.outs.push(Out { p: r.p, d, h, thick: b[1] - a[0], far }); }
            }
        }
        Ok(s)
    }
    fn side(&self, p: Vec2, d: Vec2) -> f64 { if d.x > 0.5 { self.hi.x - p.x } else if d.x < -0.5 { p.x - self.lo.x } else if d.y > 0.5 { self.hi.y - p.y } else { p.y - self.lo.y } }
    fn world(&self, p: Vec2, h: f64) -> Vec3 { self.plan.f.to_world(Vec3::new(p.x, p.y, h)) }
    /// Nothing but the two halves, which meet level, lies along this way and `wide` beside it.
    fn open(&self, p: Vec2, d: Vec2, far: f64, wide: f64) -> bool {
        let n = Vec2::new(-d.y, d.x);
        let h = self.plan.parting.line.at(p);
        let steps = ((far / (2.0 * self.v.px)).ceil() as usize).clamp(2, 60);
        (0..=steps).all(|i| [0.0, wide, -wide].iter().all(|w| self.clear(p + d * (far * i as f64 / steps as f64) + n * *w, h)))
    }
    fn clear(&self, q: Vec2, h: f64) -> bool { (self.plan.parting.line.at(q) - h).abs() < 1e-6 && self.v.stands(q).is_empty() && !self.plan.slides.iter().any(|s| s.holds(self.world(q, h))) && !self.plan.parting.own.iter().any(|o| o.0.holds(q)) }
    /// A round place in which only the halves are.
    fn round(&self, q: Vec2, r: f64) -> bool { let h = self.plan.parting.line.at(q); (0..16).all(|i| { let a = i as f64 * std::f64::consts::TAU / 16.0; let d = Vec2::new(a.cos(), a.sin()); self.clear(q + d * r, h) && self.clear(q + d * (r / 2.0), h) && [-r, r].iter().all(|z| !self.plan.slides.iter().any(|s| s.holds(self.world(q + d * r, h + z)))) }) }
    /// Round stock along `d` from `p`, with its radius at both ends.
    fn rod(&self, cx: &Ctx, p: Vec3, d: Vec3, r: (f64, f64), len: f64) -> KResult<Body> {
        let f = Frame::from_z(p, d).unwrap_or(Frame::WORLD);
        if (r.0 - r.1).abs() < 1e-9 { Occt.cylinder(cx, &f, r.0, len) } else { Occt.cone(cx, &f, r.0, r.1, len) }
    }
    fn way(&self, d: Vec2) -> Vec3 { self.plan.f.x() * d.x + self.plan.f.y() * d.y }
}

fn one(mut v: Vec<Body>) -> Result<Body, Stop> {
    v.sort_by(|a, b| volume(b).total_cmp(&volume(a)));
    let small = v.iter().skip(1).map(volume).sum::<f64>();
    let first = v.into_iter().next().ok_or(Stop::Loose(Vec3::ZERO))?;
    if small > 1e-6 * volume(&first) { return Err(Stop::Loose(first.mass()?.center)); }
    Ok(first)
}
fn cut(cx: &Ctx, b: &Body, t: &[Body]) -> Result<Body, Stop> { if t.is_empty() { return Ok(b.clone()); } one(Occt.boolean(cx, BoolOp::Difference, &[b], &t.iter().collect::<Vec<_>>())?) }

/// Adds all of it to a mould.
pub fn add(cx: &Ctx, part: &Skin, m: &mut Mould, x: &Extras) -> Result<Added, Stop> {
    let mut a = Added::default();
    let site = Site::new(part, m)?;
    let size = part.bounds.size().norm();
    let before = volume(&m.upper) + volume(&m.lower);
    let (up, f) = (site.plan.f.z(), site.plan.f);
    let (mut upper, mut lower) = (m.upper.clone(), m.lower.clone());

    // the way in first, so that the pins stay out of it
    let mut keep: Vec<(Vec2, Vec2, f64)> = vec![];
    let (mut from_both, mut from_low, mut from_up) = (vec![], vec![], vec![]);
    let mid = f.to_local((part.bounds.min + part.bounds.max) / 2.0);
    if x.feed || x.vents {
        let wanted = |d: Vec2| x.from.is_none_or(|w| site.way(d).dot(w) > 0.7);
        if x.kind == Kind::Inject {
            let gate = site.outs.iter().filter(|o| wanted(o.d)).filter_map(|o| {
                let r = (0.012 * size + 1.2).clamp(1.5, 4.0);
                let near = (2.0 * r + 3.0).max(0.35 * o.far);
                if o.thick < 0.3 || o.far < near + 2.0 * r || !site.open(o.p + o.d * (1.5 * site.v.px).max(0.3), o.d, near + 2.0 * r, 2.2 * r) { return None; }
                // where the plastic has the shortest way to the farthest corner, and where it does not have to go through a thin place
                let far = site.outs.iter().map(|q| q.p.dist(o.p)).fold(0.0, f64::max);
                Some((far * (1.0 + 0.6 / o.thick.min(4.0)), *o, r, near))
            }).min_by(|a, b| a.0.total_cmp(&b.0));
            match gate {
                Some((_, o, r, near)) => {
                    let g = (0.3 * o.thick).clamp(0.3, 0.6 * r);
                    let (p, d) = (site.world(o.p, o.h), site.way(o.d));
                    let foot = p + d * near;
                    let tall = site.hi.z - o.h + 1.0;
                    if x.feed {
                        // a thin neck that breaks off, the channel, and a cone that the plastic is pressed into from above
                        from_both.push(site.rod(cx, p - d * (0.3f64).min(0.25 * o.thick), d, (g, g), 2.0 + 0.3f64.min(0.25 * o.thick))?);
                        from_both.push(site.rod(cx, p + d * 1.5, d, (r, r), near - 1.5)?);
                        from_both.push(Occt.sphere(cx, &f.with_origin(foot), r)?);
                        let wide = (r * 1.15, (r * 1.15 - tall * 0.0262).max(1.25));
                        from_up.push(site.rod(cx, foot, up, wide, tall)?);
                        keep.push((o.p, o.p + o.d * near, 2.2 * r));
                        a.gate = Some((p, foot + up * (tall - 1.0)));
                    }
                    if x.vents {
                        // the air is pressed to the places that fill last
                        let n = ((site.outs.len() as f64 * site.v.px) / 50.0).ceil().clamp(2.0, 8.0) as usize;
                        let mut at = vec![o.p];
                        for _ in 0..n {
                            let Some((d, q)) = site.outs.iter().filter(|q| site.open(q.p + q.d * (1.5 * site.v.px), q.d, q.far - 1.5 * site.v.px, 3.0)).map(|q| (at.iter().map(|p| p.dist(q.p)).fold(f64::INFINITY, f64::min), *q)).max_by(|a, b| a.0.total_cmp(&b.0)) else { break };
                            if d < 8.0 { break; }
                            at.push(q.p);
                            let way = site.way(q.d);
                            let w = (0.2 * size).clamp(2.0, 5.0);
                            let t = Frame::new(site.world(q.p, q.h) - f.z() * x.vent, f.z(), way).unwrap_or(f);
                            let side = t.y() * (-w / 2.0);
                            // thin right at the part, and deeper once the air is through
                            from_low.push(Occt.cuboid(cx, &t.with_origin(t.origin() + side), Vec3::new(2.5, w, x.vent + 1.0))?);
                            from_low.push(Occt.cuboid(cx, &t.with_origin(t.origin() + side + way * 2.0 - f.z() * 0.3), Vec3::new(q.far, w, x.vent + 1.3))?);
                            keep.push((q.p, q.p + q.d * q.far, w));
                            a.vents.push(site.world(q.p, q.h));
                        }
                    }
                }
                None => a.missed.push(("gate", site.world(Vec2::new(mid.x, mid.y), mid.z))),
            }
        } else {
            pour(cx, &site, x, size, &wanted, &mut a, &mut from_both, &mut keep)?;
        }
    }

    if x.pins {
        // as thick as there is room for between the part and the corner
        let (w, l) = (site.hi.x - site.lo.x, site.hi.y - site.lo.y);
        let b = f.to_local(part.bounds.min);
        let c = f.to_local(part.bounds.max);
        let steel = [b.x.min(c.x) - site.lo.x, site.hi.x - b.x.max(c.x), b.y.min(c.y) - site.lo.y, site.hi.y - b.y.max(c.y)].into_iter().fold(f64::INFINITY, f64::min);
        let r = (0.16 * steel).clamp(1.0, 8.0);
        let free = |q: Vec2| site.round(q, 1.6 * r) && keep.iter().all(|(a, b, w)| { let d = *b - *a; let t = ((q - *a).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0); q.dist(*a + d * t) > w + 1.6 * r });
        let e = 0.5 * steel;
        let mut there: Vec<Vec2> = vec![];
        for (sx, sy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let corner = Vec2::new(if sx > 0.5 { site.hi.x - e } else { site.lo.x + e }, if sy > 0.5 { site.hi.y - e } else { site.lo.y + e });
            // the last one never closes the rectangle, so that the halves only go together one way
            let even = if let [a, b, c] = there[..] { Some(b + (c - a)) } else { None };
            let (ax, ay) = (if sx > 0.5 { -1.0 } else { 1.0 }, if sy > 0.5 { -1.0 } else { 1.0 });
            let spot = (0..14).flat_map(|k| { let d = k as f64 * r; [Vec2::new(corner.x + ax * d, corner.y), Vec2::new(corner.x, corner.y + ay * d)] }).find(|q| (q.x - corner.x).abs() < 0.45 * w && (q.y - corner.y).abs() < 0.45 * l && even.is_none_or(|e| q.dist(e) > 2.0 * r) && free(*q));
            let Some(q) = spot else { a.missed.push(("pin", site.world(corner, site.plan.parting.line.at(corner)))); continue };
            there.push(q);
            let h = site.plan.parting.line.at(q);
            let p = site.world(q, h);
            if x.kind == Kind::Silicone {
                let s = Occt.sphere(cx, &f.with_origin(p), r)?;
                lower = one(Occt.boolean(cx, BoolOp::Union, &[&lower], &[&s])?)?;
                upper = cut(cx, &upper, &[s])?;
            } else {
                let play = if x.kind == Kind::Print { 0.2 } else { 0.05 };
                let tall = (2.5 * r).min(0.6 * (site.hi.z - h));
                let root = (1.5 * r).min(0.6 * (h - site.lo.z));
                // the end is a cone, so that it finds its hole
                let body = one(Occt.boolean(cx, BoolOp::Union, &[&site.rod(cx, p - up * root, up, (r, r), root + tall - 0.5 * r)?], &[&site.rod(cx, p + up * (tall - 0.5 * r), up, (r, 0.6 * r), 0.5 * r)?])?)?;
                lower = one(Occt.boolean(cx, BoolOp::Union, &[&lower], &[&body])?)?;
                upper = cut(cx, &upper, &[site.rod(cx, p - up * root, up, (r + play, r + play), root + tall + 0.5)?])?;
            }
            a.pins.push((p, 2.0 * r));
        }
    }
    lower = cut(cx, &lower, &from_both)?;
    lower = cut(cx, &lower, &from_low)?;
    upper = cut(cx, &upper, &from_both)?;
    upper = cut(cx, &upper, &from_up)?;
    a.room = before - volume(&upper) - volume(&lower);
    m.upper = upper;
    m.lower = lower;
    Ok(a)
}

/// The mould stands on one of its sides and is filled from above along the line between the halves. Air stays wherever the edge of the part has a top of its own.
#[allow(clippy::too_many_arguments)]
fn pour(cx: &Ctx, site: &Site<'_>, x: &Extras, size: f64, wanted: &dyn Fn(Vec2) -> bool, a: &mut Added, tools: &mut Vec<Body>, keep: &mut Vec<(Vec2, Vec2, f64)>) -> Result<(), Stop> {
    let mut best: Option<(f64, Vec<(Out, f64)>)> = None;
    for d in WAYS.into_iter().filter(|d| wanted(*d)) {
        let n = Vec2::new(-d.y, d.x);
        let mut l: Vec<Out> = site.outs.iter().filter(|o| o.d.dot(d) > 0.9).copied().collect();
        l.sort_by(|a, b| a.p.dot(n).total_cmp(&b.p.dot(n)));
        // the highest place of each strip
        let mut top: Vec<Out> = vec![];
        for o in l { match top.last_mut() { Some(t) if (o.p.dot(n) - t.p.dot(n)).abs() < site.v.px => if o.p.dot(d) > t.p.dot(d) { *t = o; }, _ => top.push(o) } }
        // runs that no neighbour is higher than
        let rise = 0.01 * size + 0.2;
        let mut tops: Vec<(Out, f64)> = vec![];
        let mut i = 0;
        while i < top.len() {
            let j = (i..top.len()).take_while(|k| (top[*k].p.dot(d) - top[i].p.dot(d)).abs() < 0.05).last().unwrap_or(i);
            let h = top[i].p.dot(d);
            let falls = |mut it: Box<dyn Iterator<Item = &Out>>| it.find_map(|o| { let e = o.p.dot(d) - h; if e > 0.05 { Some(false) } else if e < -rise { Some(true) } else { None } }).unwrap_or(true);
            if falls(Box::new(top[..i].iter().rev())) && falls(Box::new(top[j + 1..].iter())) { tops.push((top[i + (j - i) / 2], top[j].p.dot(n) - top[i].p.dot(n))); }
            i = j + 1;
        }
        // tops that lie next to each other at one height are one
        tops.dedup_by(|b, a| (a.0.p.dot(d) - b.0.p.dot(d)).abs() < 0.1 && a.0.p.dist(b.0.p) < 3.0 * site.v.px);
        if tops.is_empty() { continue; }
        // few tops, and a thick place to pour into
        let thick = tops.iter().map(|t| t.0.thick).fold(0.0, f64::max);
        let cost = tops.len() as f64 + 1.0 / thick.max(0.1);
        if best.as_ref().is_none_or(|b| cost < b.0 - 1e-9) { best = Some((cost, tops)); }
    }
    let Some((_, mut tops)) = best else { a.missed.push(("gate", site.world(Vec2::new((site.lo.x + site.hi.x) / 2.0, (site.lo.y + site.hi.y) / 2.0), site.plan.parting.line.pts[0].y))); return Ok(()) };
    tops.sort_by(|a, b| (b.0.thick * b.1.max(1.0).min(20.0)).total_cmp(&(a.0.thick * a.1.max(1.0).min(20.0))));
    let (main, wide) = tops[0];
    let n = Vec2::new(-main.d.y, main.d.x);
    let r = (0.02 * size + 1.0).clamp(1.5, 5.0).min((0.6 * main.thick).max(1.2));
    let mouth = (2.5 * r).min(0.35 * (site.hi.z - main.h).min(main.h - site.lo.z).max(r)).max(r);
    if x.feed {
        let (p, d) = (site.world(main.p, main.h), site.way(main.d));
        let neck = 0.3 * main.far;
        tools.push(site.rod(cx, p - d * (0.3 * r), d, (r, r), neck + 0.3 * r + 0.01)?);
        tools.push(site.rod(cx, p + d * neck, d, (r, mouth), main.far - neck + 0.5)?);
        keep.push((main.p, main.p + main.d * main.far, mouth));
        a.gate = Some((p, p + d * main.far));
    }
    if x.vents {
        let v = (0.3 * r).clamp(0.5, 1.0);
        let mut at: Vec<Out> = tops[1..].iter().map(|t| t.0).collect();
        // a wide level top also has one at each end
        if wide > 2.0 * mouth + 5.0 * v + 1.0 { for s in [-1.0, 1.0] { let want = main.p + n * (s * (wide / 2.0 - 1.5 * v)); if let Some(o) = site.outs.iter().filter(|o| o.d.dot(main.d) > 0.9 && (o.p.dot(main.d) - main.p.dot(main.d)).abs() < 0.05).min_by(|a, b| a.p.dist(want).total_cmp(&b.p.dist(want))) { at.push(*o); } } }
        for o in at {
            let side = (o.p - main.p).dot(n).abs();
            if side < mouth + v + 0.5 || a.vents.len() > 11 { continue; }
            let (p, d) = (site.world(o.p, o.h), site.way(o.d));
            tools.push(site.rod(cx, p - d * (0.5 * v), d, (v, v), o.far + 0.5 * v + 0.5)?);
            keep.push((o.p, o.p + o.d * o.far, v));
            a.vents.push(p);
        }
    }
    Ok(())
}

/// A tray to cast each half in: open at the back of the half, with everything inside that the half has to become hollow at. Upper one first.
pub fn trays(cx: &Ctx, m: &Mould, wall: f64) -> Result<[Body; 2], Stop> {
    let f = m.plan.f;
    let tray = |half: &Body, up: bool| -> Result<Body, Stop> {
        let s = Skin::new(half)?;
        let b = Aabb3::from_points(s.at.iter().map(|p| f.to_local(*p)));
        let (lo, hi) = (b.min - Vec3::new(wall, wall, if up { wall } else { 0.0 }), b.max + Vec3::new(wall, wall, if up { 0.0 } else { wall }));
        cut(cx, &Occt.cuboid(cx, &f.with_origin(f.to_world(lo)), hi - lo)?, std::slice::from_ref(half))
    };
    Ok([tray(&m.upper, true)?, tray(&m.lower, false)?])
}
