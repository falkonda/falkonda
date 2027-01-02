//! A mould around a part. The work is done by `app-mould`; here it gets its numbers, and what does not work gets its words.
use super::{Made, Run};
use crate::fault::{Do, Fault, Mend, Stop, no};
use crate::store::Mix;
use app_doc::mould::{Cast, Mould, plastic};
use app_doc::{At, Key, Step};
use app_mould::extras::{Added, Extras, Kind, add, trays};
use app_mould::{Ask, Stop as Stuck, make, prove, volume};
use ecad_say::{Said, say};
use kern_math::{Frame, Transform, Vec3};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::Ctx;
use std::sync::Arc;

/// What is known of a mould besides its bodies.
#[derive(Clone, Debug)]
pub struct Molded {
    /// Which body it is for, and how its halves come apart: the upper one goes along `z`.
    pub part: Option<app_doc::Body>,
    pub f: Frame,
    /// The direction in which each slide leaves.
    pub slides: Vec<Vec3>,
    pub added: Added,
    /// The block without what stands in it.
    pub size: Vec3,
    /// The line between the halves goes up and down.
    pub bent: bool,
    pub shrink: f64,
    pub wall: f64,
    pub over: f64,
    /// How much the pieces and the part differ from the block, as a share of it, before channels and pins were made.
    pub off: f64,
    /// How many pieces touch something on their way out.
    pub hits: usize,
    /// Trays to cast the halves in.
    pub trays: bool,
    pub bodies: usize,
}
impl Molded {
    /// What a piece is called.
    pub fn name(&self, piece: u32) -> Said {
        let n = self.slides.len() as u32;
        match piece { 0 => say!("Upper half"), 1 => say!("Lower half"), p if p < 2 + n => if n == 1 { say!("Slide") } else { say!("Slide {}", p - 1) }, p if p == 2 + n => say!("Tray for the upper half"), _ => say!("Tray for the lower half") }
    }
    /// Where a piece goes when it opens by this much, in mm. What stands beside it stays.
    pub fn moves(&self, piece: u32, d: f64) -> Vec3 {
        // the slides leave first, or the halves would take them along
        match piece { 0 => self.f.z() * d, 1 => self.f.z() * -d, p => self.slides.get(p as usize - 2).map_or(Vec3::ZERO, |w| *w * d) }
    }
    /// How far it opens so that one sees into it.
    pub fn room(&self) -> f64 { 0.75 * self.size.z + 0.15 * self.size.x.max(self.size.y) }
}
/// The pieces, or why there are none.
pub(crate) type Cast3 = Result<(Vec<Body>, Molded), Fault>;

fn told(e: Stuck, id: u32, slides: u32) -> Fault {
    let more = |f: Fault| if slides < 8 { f.fix(say!("Allow {} slides", slides + 2), Mend::Set(At::Step(id, Key::new("slides")), (slides + 2) as f64)) } else { f };
    match e {
        Stuck::Held { at, .. } => { let f = Fault::new(say!("The part can't leave the mould. Here it holds on to both halves, and no slide gets there")); more(match at.first() { Some(p) => f.at(*p), None => f }) }
        Stuck::Slide { at, .. } => Fault::new(say!("Here a slide would have to come in from the side, and what it has to fill is wider inside than its opening")).at(at),
        Stuck::Line(c) if c.hole => Fault::new(say!("The halves can't close this hole against each other")).at(c.at),
        Stuck::Line(c) => Fault::new(say!("Around the part there is no line along which two halves could meet. Try another direction")).at(c.at),
        Stuck::Loose(p) => Fault::new(say!("A piece of the mould would be caught here. Try another direction")).at(p),
        Stuck::Part(w) => Fault::new(say!("The part itself is not sound, so no mould can be made of it: {w}")),
        Stuck::Kernel(e) => Fault::new(say!("The mould could not be cut: {}", e.message)),
    }
}

impl Run<'_> {
    pub(super) fn mould(&mut self, s: &Step, q: &Mould) -> Do<()> {
        let solid = |i: &usize| !self.bodies[*i].body.sheet;
        let at = match q.of {
            Some(b) => self.bodies.iter().position(|x| x.id == b).ok_or_else(|| Fault::new(say!("The body it was made for is gone")))?,
            None => {
                let size = |i: &usize| self.bodies[*i].body.mass().map_or(0.0, |m| m.volume);
                match (0..self.bodies.len()).filter(solid).max_by(|a, b| size(a).total_cmp(&size(b))) { Some(i) => i, None => return no(say!("There is nothing to make a mould of yet")) }
            }
        };
        if !solid(&at) { return no(say!("A surface has nothing to mould. Give it a thickness first")); }
        let (part, key, name) = (self.bodies[at].body.clone(), self.bodies[at].key, self.bodies[at].id);
        let opt = |n: &Option<app_doc::Num>| n.as_ref().map(|n| self.num(n)).transpose();
        let shrink = opt(&q.shrink)?.unwrap_or(q.usual_shrink());
        if !(-5.0..=10.0).contains(&shrink) { return Err(Fault::new(say!("Plastic shrinks between 0 and 10 percent")).fix(say!("Use {} %", q.usual_shrink()), Mend::Set(At::Step(s.id, Key::new("shrink")), q.usual_shrink())).into()); }
        let kind = match q.cast { Cast::Inject => Kind::Inject, Cast::Silicone => Kind::Silicone, Cast::Print => Kind::Print };
        let usual = Ask::usual(part.bounds()?.size().norm(), kind);
        let mut thick = [usual.side, usual.over];
        for (i, (k, n)) in [("wall", &q.wall), ("over", &q.over)].into_iter().enumerate() { if let Some(n) = n { thick[i] = self.size(s.id, k, n, usual.side)?; } }
        let slides = self.num(&q.slides)?.round().clamp(0.0, 12.0) as u32;
        let way = |t: &app_doc::mould::Toward| t.way().map(|[x, y, z]| Vec3::new(x, y, z));
        let ask = Ask { pull: way(&q.open), side: thick[0], over: thick[1], slides: slides as usize };
        let extras = Extras { kind, pins: q.pins, feed: q.feed, vents: q.vents, from: way(&q.fill), vent: plastic(&q.resin).vent };
        let cast = kind == Kind::Silicone && q.trays;
        let f = self.eng.own(s.id, 0);
        let v = |m: Mix, p: Option<Vec3>| m.vec(p.unwrap_or(Vec3::ZERO));
        let key = v(v(Mix::new("mould").key(key).nums([shrink, ask.side, ask.over, extras.vent]).int(slides).int(f).int(kind as u32).int([q.pins, q.feed, q.vents, cast].iter().fold(0u32, |a, b| a * 2 + u32::from(*b))), ask.pull), extras.from).done();

        if self.how.cancel.is_cancelled() { return Err(Stop::Cancelled); }
        if self.only_kept && !self.eng.store.has(key) { return Err(Stop::New); }
        let cx = Ctx::new(f, self.how.cancel.clone());
        let got = self.eng.store.cast(key, || {
            let work = || -> Result<(Vec<Body>, Molded), Stuck> {
                let b = part.bounds()?;
                let mid = (b.min + b.max) / 2.0;
                let k = 1.0 / (1.0 - shrink / 100.0);
                let big = if shrink.abs() < 1e-9 { part.clone() } else { Occt.scale(&cx, &part, mid, Vec3::new(k, k, k))? };
                let (mut m, skin) = make(&cx, &big, &ask)?;
                let all = volume(&m.block);
                let off = (volume(&big) + volume(&m.upper) + volume(&m.lower) + m.slides.iter().map(volume).sum::<f64>()) / all - 1.0;
                let added = add(&cx, &skin, &mut m, &extras)?;
                let hits = prove(&big, &m, m.plan.px)?.hits.len();
                let f = m.plan.f;
                let s = app_mould::Skin::new(&m.block)?;
                let (lo, hi) = s.at.iter().map(|p| f.to_local(*p)).fold((Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY), Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY)), |a, p| (a.0.min(p), a.1.max(p)));
                let size = hi - lo;
                let mut bodies = vec![m.upper.clone(), m.lower.clone()];
                bodies.extend(m.slides.iter().cloned());
                if cast {
                    // beside the mould, both with their open side up and on one table, so that they can be looked at
                    let wall = (0.03 * size.norm()).clamp(1.6, 3.0);
                    let t = trays(&cx, &m, wall)?;
                    let floor = |b: &Body| -> Result<f64, Stuck> { Ok(app_mould::Skin::new(b)?.reach(f.z()).0) };
                    let low = floor(&t[0])?;
                    for (i, t) in t.iter().enumerate() {
                        let mut same: Vec<(u32, u32)> = t.face_tags.iter().chain(&t.edge_tags).flatten().map(|f| (*f, *f)).collect();
                        same.sort_unstable();
                        same.dedup();
                        let b = t.bounds()?;
                        let turn = if i == 0 { Transform::IDENTITY } else { Transform::rotation((b.min + b.max) / 2.0, f.x(), std::f64::consts::PI).unwrap_or(Transform::IDENTITY) };
                        let to = f.x() * ((i + 1) as f64 * (size.x + 2.0 * wall + 10.0)) + f.z() * (low - floor(t)?);
                        bodies.push(Occt.transform(&cx, t, &turn.then(&Transform::translation(to)), &same)?);
                    }
                }
                let info = Molded { part: Some(name), f, slides: m.plan.slides.iter().map(|s| s.way()).collect(), added, size, bent: !m.plan.parting.line.is_level(), shrink, wall: ask.side, over: ask.over, off, hits, trays: cast, bodies: bodies.len() };
                Ok((bodies, info))
            };
            match work() { Ok(x) => Some(Ok(x)), Err(_) if self.how.cancel.is_cancelled() => None, Err(e) => Some(Err(told(e, s.id, slides))) }
        }).ok_or(Stop::Cancelled)?;
        let (bodies, info) = match &*got { Ok(x) => x, Err(e) => return Err(e.clone().into()) };
        let mut info = info.clone();
        info.part = Some(name);
        for (what, p) in &info.added.missed {
            self.remark(Fault::new(match *what { "gate" => say!("There is no place beside the part where it could be filled along the line between the halves. Make the sides thicker, or cut a channel yourself"), _ => say!("There is no room for a pin in this corner. Thicker sides make room") }).at(*p));
        }
        if info.hits > 0 { self.remark(Fault::new(say!("Something touches when it opens. Look at it closely before you make it"))); }
        let all = bodies.iter().enumerate().map(|(i, b)| Made { body: b.clone(), key: Mix::new("of").key(key).int(super::number(i)).done() }).collect();
        self.moulds.insert(s.id, Arc::new(info));
        self.settle(s.id, vec![], all)
    }
}
