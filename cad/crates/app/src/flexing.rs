//! Bending, twisting, tapering and stretching a finished body, in the window: what the tool begins with, its card, the two planes on the
//! stage and the arrows that pull them.
use ecad_say::{Said, say};
use crate::kit::*;
use crate::num::{N, doc};
use crate::theme::*;
use crate::tools::{Grip, grip};
use crate::view::V;
use crate::view::marks::{Mark, Word};
use crate::view::tool::set;
use crate::work::Work;
use app_doc::names::Body as Name;
use app_doc::steps::{Axis, Flex, Flexing, Keeps, Stays};
use app_doc::{Does, Key, Num};
use app_engine::Curled;
use app_ui::el::row;
use app_ui::geom::pt;
use kern_math::Vec3;
use kern_occt::Went;
use kern_script::kernel::Bow;
use std::sync::Arc;

impl Work {
    fn curled(&self, id: u32) -> Option<Arc<Curled>> { self.built.as_ref()?.step(id)?.did.curled.clone() }
    /// What the tool begins with: along the longest side, and bent over the thinnest one.
    pub fn flex_for(&self, picked: Vec<Name>) -> Option<Flex> {
        let can: Vec<Name> = self.shown.iter().map(|s| s.solid.id).collect();
        let bodies = if picked.is_empty() && can.len() == 1 { can } else { picked };
        let b = self.shown.iter().filter(|s| bodies.is_empty() || bodies.contains(&s.solid.id)).map(|s| s.seen.mesh.bounds).reduce(|a, b| a.union(b))?;
        let (axis, side, long) = best(b.size());
        let more = if long >= 100.0 { 10.0 } else if long >= 10.0 { (long / 10.0).round() } else { long / 10.0 };
        Some(Flex { bodies, axis, side: side.into(), more: Num::from(app_doc::sums::round4(more)), ..Flex::default() })
    }
}
/// The axis along the longest side, the angle about it that leads across the thinnest one, and how long it is. Where two are the same it
/// is the upright one.
fn best(s: Vec3) -> (Axis, f64, f64) {
    let l = s.x.max(s.y).max(s.z) * (1.0 - 1e-6);
    // the angle counts from X, or from Z for what lies along X
    let pick = |a: f64, b: f64, turn: f64| if a <= b * (1.0 + 1e-6) { 0.0 } else { turn };
    if s.z >= l { (Axis::Z, pick(s.x, s.y, 90.0), s.z) } else if s.x >= l { (Axis::X, pick(s.z, s.y, 90.0), s.x) } else { (Axis::Y, pick(s.x, s.z, -90.0), s.y) }
}

/// A place in the frame of the step, where the body is now.
struct Spots { c: Arc<Curled>, w: Went }
impl Spots {
    fn of(c: Arc<Curled>) -> Option<Self> { Some(Self { w: Went::new(&c.flex).ok()?, c }) }
    fn at(&self, x: f64, y: f64, z: f64) -> Vec3 { self.w.there(self.c.flex.at.to_world(Vec3::new(x, y, z))) }
    /// The middle of the body across its length.
    fn mid(&self) -> Vec3 { self.c.reach.center() }
    /// How far the frames of the planes stand out around the body.
    fn room(&self) -> f64 { let s = self.c.reach.size(); 0.12 * s.x.max(s.y).max(0.25 * s.z) }
    /// Which way the body goes on at a height.
    fn along(&self, z: f64, down: bool) -> Vec3 {
        let h = 1e-3 * self.c.flex.len * if down { -1.0 } else { 1.0 };
        ((self.at(0.0, 0.0, z + h) - self.at(0.0, 0.0, z)) * h.signum()).normalized().unwrap_or(self.c.flex.at.z())
    }
}

/// The arrows: one on each plane, and one that bends, twists, widens or stretches.
pub fn grips(w: &Work, id: u32, q: &Flex, val: impl Fn(&'static str) -> Option<(N, f64)>) -> Vec<Grip> {
    let Some(s) = w.curled(id).and_then(Spots::of) else { return vec![] };
    let (f, r, m, room) = (&s.c.flex, s.c.reach, s.mid(), s.room());
    let mut out = vec![];
    let x = r.min.x - room;
    if let Some((n, _)) = val("from") { out.push(grip(n, s.at(x, m.y, 0.0), s.along(0.0, true), 1.0, None)); }
    if let Some((n, _)) = val("upto") { out.push(grip(n, s.at(x, m.y, f.len), -s.along(f.len, false), 1.0, None)); }
    // the end that moves
    let end = if q.stays == Stays::End { r.min.z } else { r.max.z };
    let p = match q.how { Flexing::Bend | Flexing::Stretch => Vec3::new(m.x, m.y, end), _ => Vec3::new(r.max.x, m.y, end) };
    let turned = |how: Bow| Went::new(&kern_script::kernel::Flex { how, ..f.clone() }).ok().map(|w| w.there(f.at.to_world(p)));
    let now = s.at(p.x, p.y, p.z);
    let way = match f.how {
        // a hundredth of a degree further
        Bow::Bend { angle } => turned(Bow::Bend { angle: angle + 1e-2f64.to_radians() }).map(|q| ("turn", (q - now) * 100.0)),
        Bow::Twist { angle } => turned(Bow::Twist { angle: angle + 1e-2f64.to_radians() }).map(|q| ("turn", (q - now) * 100.0)),
        Bow::Taper { x, y } => turned(Bow::Taper { x: x + 1e-4, y: if q.one { y } else { y + 1e-4 } }).map(|q| ("wide", (q - now) * 100.0)),
        Bow::Stretch { .. } => Some(("more", s.along(f.len, false) * if q.stays == Stays::End { -1.0 } else { 1.0 })),
    };
    if let Some((k, v)) = way && let Some((n, _)) = val(k) && let Some(dir) = v.normalized() { out.push(grip(n, now, dir, 1.0 / v.norm().max(1e-3), None)); }
    out
}

/// The two planes, the line that goes through the body, and its numbers.
pub fn marks(w: &Work, t: T, id: u32, q: &Flex, val: impl Fn(&Num) -> f64) -> Vec<Mark> {
    let Some(s) = w.curled(id).and_then(Spots::of) else { return vec![] };
    let (f, r, m, room) = (&s.c.flex, s.c.reach, s.mid(), s.room());
    let mut out = vec![];
    let (lo, hi) = (r.min - Vec3::new(room, room, 0.0), r.max + Vec3::new(room, room, 0.0));
    for z in [0.0, f.len] {
        let pts = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y), (lo.x, lo.y)].iter().map(|(x, y)| s.at(*x, *y, z)).collect();
        out.push(Mark::Path { pts, dash: false, c: t.blue, w: 2.0 });
    }
    // the line that keeps its length, or that it turns about
    let line = (0..=96).map(|i| s.at(0.0, 0.0, r.min.z + (r.max.z - r.min.z) * f64::from(i) / 96.0)).collect();
    out.push(Mark::Path { pts: line, dash: true, c: t.orange, w: 1.5 });
    for (k, v, a, b) in [("from", val(&q.from), r.min.z, 0.0), ("upto", val(&q.upto), f.len, r.max.z)] {
        if v.abs() < 1e-6 { continue; }
        let (a, b) = (s.at(r.max.x, m.y, a), s.at(r.max.x, m.y, b));
        let away = s.at(r.max.x + 1.0, m.y, if k == "from" { 0.0 } else { f.len }) - s.at(r.max.x, m.y, if k == "from" { 0.0 } else { f.len });
        out.push(Mark::Dim { n: doc(id, Key::new(k)), a, b, out: away.normalized().unwrap_or(f.at.x()), px: 30.0, cut: false });
    }
    let end = if q.stays == Stays::End { r.min.z } else { r.max.z };
    out.push(Mark::Label { p: s.at(m.x, m.y, end), d: pt(44.0, -40.0), words: vec![Word::Num(doc(id, Key::new(match q.how { Flexing::Bend | Flexing::Twist => "turn", Flexing::Taper => "wide", Flexing::Stretch => "more" })))], cut: false });
    out
}

/// The card of the tool.
pub fn fields(v: &V<'_>, w: &Work, e: El, id: u32, q: &Flex, bodies: El, along: El, main: impl Fn(&'static str) -> El, num: impl Fn(&'static str) -> El) -> El {
    let t = v.t;
    let say = |s: Said| para(s, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0);
    let how = |name: Said, ic: &'static str, h: Flexing| { let on = q.how == h; (Some(ic), name, on, set(move |d| if let Does::Flex(q) = d { q.how = h.clone(); })) };
    let mut e = e.kid(seg(t, "flex how", true, vec![how(say!("Bend"), "flex", Flexing::Bend), how(say!("Twist"), "twist", Flexing::Twist)]))
        .kid(seg(t, "flex how 2", true, vec![how(say!("Taper"), "taper", Flexing::Taper), how(say!("Stretch"), "stretch", Flexing::Stretch)]).margin(4.0, 0.0, 6.0, 0.0))
        .kid(bodies).kid(along);
    e = e.kid(main(match q.how { Flexing::Bend | Flexing::Twist => "turn", Flexing::Taper => "wide", Flexing::Stretch => "more" }));
    if q.how == Flexing::Taper {
        let one = q.one;
        e = e.kid(seg(t, "flex one", true, vec![
            (None, say!("All around"), !one, set(|d| if let Does::Flex(q) = d { q.one = false; })),
            (None, say!("One direction"), one, set(|d| if let Does::Flex(q) = d { q.one = true; })),
        ]).margin(6.0, 0.0, 0.0, 0.0));
    }
    if q.how == Flexing::Bend || q.how == Flexing::Taper && q.one {
        let side = w.vals.num(&q.side).unwrap_or(0.0);
        let next = app_doc::sums::round4((side + 90.0).rem_euclid(360.0));
        e = e.kid(num("side").margin(6.0, 0.0, 0.0, 0.0)).kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(chip(t, Some("turn"), say!("A quarter further"), set(move |d| if let Does::Flex(q) = d { q.side = next.into(); }))));
    }
    e = e.kid(label(t, say!("Between the planes"))).kid(num("from")).kid(num("upto"));
    if [&q.from, &q.upto].iter().any(|n| w.vals.num(n).is_ok_and(|v| v.abs() > 1e-6)) { e = e.kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(chip(t, None, say!("The whole body"), set(|d| if let Does::Flex(q) = d { (q.from, q.upto) = (0.0.into(), 0.0.into()); })))); }
    if q.how == Flexing::Bend {
        let k = |name: Said, h: Keeps| { let on = q.keeps == h; (None, name, on, set(move |d| if let Does::Flex(q) = d { q.keeps = h.clone(); })) };
        e = e.kid(label(t, say!("Keeps its length"))).kid(seg(t, "flex keeps", true, vec![k(say!("Inside"), Keeps::Inner), k(say!("Middle"), Keeps::Middle), k(say!("Outside"), Keeps::Outer)]));
    }
    let k = |name: Said, h: Stays| { let on = q.stays == h; (None, name, on, set(move |d| if let Does::Flex(q) = d { q.stays = h.clone(); })) };
    e = e.kid(label(t, if q.how == Flexing::Taper { say!("Keeps its width") } else { say!("Stays in place") })).kid(seg(t, "flex stays", true, vec![k(say!("Start"), Stays::Start), k(say!("Middle"), Stays::Middle), k(say!("End"), Stays::End)]));
    // it says whether this is the exact form
    let fine = w.built.as_ref().and_then(|b| b.step(id)).is_some_and(|d| matches!(d.is, app_engine::Is::Fine));
    match w.curled(id).filter(|_| fine) {
        Some(c) => match c.off {
            None => e.kid(note(t, Mood::Good, say!("Exact: every face is precisely the form it should be."), vec![]).margin(10.0, 0.0, 0.0, 0.0)),
            Some(off) => e.kid(note(t, Mood::Good, say!("Smooth: less than {} mm from the exact form.", Said::measure(near(off))), vec![]).margin(10.0, 0.0, 0.0, 0.0)),
        },
        None => e.kid(say(say!("Pull the two blue planes to where it begins and ends. What lies outside of them stays as it is."))),
    }
}
/// The next larger power of ten, so that it is never said to be better than it is.
fn near(off: f64) -> String { let n = (-off.max(1e-12).log10()).floor().clamp(0.0, 6.0) as usize; format!("{:.n$}", 10f64.powi(-(n as i32))) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_begins_along_the_longest_side() {
        assert_eq!(best(Vec3::new(10.0, 20.0, 100.0)), (Axis::Z, 0.0, 100.0));
        assert_eq!(best(Vec3::new(30.0, 20.0, 100.0)), (Axis::Z, 90.0, 100.0));
        assert_eq!(best(Vec3::new(100.0, 20.0, 5.0)), (Axis::X, 0.0, 100.0));
        assert_eq!(best(Vec3::new(20.0, 100.0, 5.0)), (Axis::Y, -90.0, 100.0));
        assert_eq!(best(Vec3::new(10.0, 10.0, 10.0)), (Axis::Z, 0.0, 10.0));
        assert_eq!((near(2e-8).as_str(), near(1e-7).as_str(), near(0.03).as_str()), ("0.000001", "0.000001", "0.1"));
    }
}
