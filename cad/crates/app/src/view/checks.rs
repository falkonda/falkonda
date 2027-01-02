//! What stands on the stage while surfaces are looked over: the scale of the colours, the lines on the edges, and the numbers for all joins.
use ecad_say::{Said, say, word};
use super::*;
use crate::joins::{self, Asks, CORNER, Check, Kind};
use app_stage::Mode;
use app_ui::el::{col, draw, row, text};
use app_ui::geom::{Color, rect};
use super::marks::Plate;

/// Good is calm, a corner is only a corner, a gap is wrong.
fn ink(t: T, k: Kind) -> Color { match k { Kind::Bend => t.teal, Kind::Flow => t.blue, Kind::Corner => t.orange, Kind::Open => t.red } }
/// Small numbers with as many places as they need, and none that say nothing.
pub fn tiny(v: f64, unit: &str) -> Said { Said::measure(if v < 5e-5 { format!("0{unit}") } else if v < 0.01 { format!("{}{unit}", fmt(v, 4)) } else { format!("{}{unit}", fmt(v, if v < 1.0 { 3 } else { 2 })) }) }
/// The bend as a radius. Beyond `flat` nobody would call it one.
fn radius(k: f64) -> Said { if k.abs() < 1e-7 { say!("flat", as "a surface that does not bend") } else { Said::measure(format!("R {}", fmt(1.0 / k.abs(), if k.abs() > 0.1 { 2 } else { usize::from(k.abs() > 0.01) }))) } }

fn card(plate: &mut Plate, t: T, wide: f32, high: f32, e: El) {
    let room = plate.room;
    let wide = wide.min(room.w - 24.0);
    let r = rect(room.mid().x - wide / 2.0, room.bottom() - high - 12.0, wide, high);
    plate.set(r, e.w(wide).h(high).pad(14.0, 9.0).round(R3).fill(t.float.fade(0.94)).ring(0.5, t.line).solid());
}
fn off_btn(t: T) -> El { ib_small(t, "close", false, act(|a: &mut App| { a.set_check(None); })).id("check off").tip(say!("Back to solid"), "Esc", "") }

pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    if w.scene.mode == Mode::Lines {
        let (now, n) = (w.scene.lamps, w.scene.lines);
        let along = |name: Said, k: u8| (None, name, now == k, act(move |a: &mut App| if let Some(w) = a.work_mut() { w.scene.lamps = k; w.moved = true; }));
        let many = |ic: &'static str, tip: &'static str, k: u32| { let to = if k == 0 { n / 2 } else { n * 2 }; off(ib_small(t, ic, false, act(move |a: &mut App| if let Some(w) = a.work_mut() { w.scene.lines = to; w.moved = true; })).tip(tip, "", ""), !(2..=64).contains(&to)) };
        let e = col().gap(4.0)
            .kid(row().gap(8.0).kid(line(say!("Lamps along"), body(), t.ink)).kid(seg(t, "lamps", false, vec![along(Said::same("X"), 0), along(Said::same("Y"), 1), along(Said::same("Z"), 2)])).kid(gap()).kid(many("minus", word!("Fewer lines"), 0)).kid(many("plus", word!("More lines"), 1)).kid(off_btn(t)))
            .kid(text(say!("A break is a corner, a kink is a jump in curvature."), small()).ink(t.ink2));
        card(plate, t, 560.0, 70.0, e);
        return;
    }
    let Some(c) = a.check() else { return };
    match c.asks { Asks::Bends => bends(v, plate, c), Asks::Joins => seams(v, plate, c) }
}

fn bends(v: &mut V<'_>, plate: &mut Plate, c: &Check) {
    let t = v.t;
    if !c.done { card(plate, t, 300.0, 40.0, row().gap(8.0).kid(line(say!("Measuring the curvature"), body(), t.ink2).grow(1.0)).kid(off_btn(t))); return; }
    let bar = draw(move |b, n| { let (r, m) = (n.r, 80); for i in 0..m { b.part(rect(r.x + r.w * i as f32 / m as f32, r.y + 3.0, r.w / m as f32 + 0.5, 9.0), 0.0, 0, super::trial::ramp((i as f32 + 0.5) / m as f32)); } }).h(15.0);
    let (weak, zoom) = (c.weak, c.zoom);
    let kind = |name: Said, q: bool| (None, name, weak == q, act(move |a: &mut App| { if let Some(c) = &mut a.check { c.weak = q; } a.dirty = true; }));
    let scale = |ic: &'static str, tip: &'static str, k: f64| off(ib_small(t, ic, false, act(move |a: &mut App| { if let Some(c) = &mut a.check { c.zoom *= k; } a.dirty = true; })).tip(tip, "", ""), !(0.01..=1e4).contains(&(zoom * k)));
    let far = |sign: f64| if c.top > 0.0 { radius(sign * c.top) } else { Said::default() };
    let e = col().gap(3.0)
        .kid(row().gap(8.0).kid(seg(t, "bend", false, vec![kind(say!("Strongest bend"), false), kind(say!("Weakest bend"), true)])).kid(gap()).kid(scale("minus", word!("Only strong bends in colour"), 0.5)).kid(scale("plus", word!("Weak bends in colour too"), 2.0)).kid(off_btn(t)))
        .kid(bar)
        .kid(row().kid(text(say!("Hollow {}", far(-1.0)), small().even()).ink(t.ink2)).kid(gap()).kid(text(say!("Flat"), small()).ink(t.ink2)).kid(gap()).kid(text(say!("Outwards {}", far(1.0)), small().even()).ink(t.ink2)));
    card(plate, t, 460.0, 82.0, e);
}

fn seams(v: &mut V<'_>, plate: &mut Plate, c: &Check) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    if !c.done { card(plate, t, 300.0, 40.0, row().gap(8.0).kid(line(say!("Measuring the edges"), body(), t.ink2).grow(1.0)).kid(off_btn(t))); return; }
    for j in c.joins.iter().rev() {
        // one that ends in itself has no size on the screen
        if j.line.len() < 2 { continue; }
        plate.line(j.line.iter().map(|p| w.seen_at(*p)).collect(), 3.0, ink(t, joins::kind(&j.seam)), false);
    }
    let count = |k: Kind| c.joins.iter().filter(|j| joins::kind(&j.seam) == k).count();
    let mut top = row().gap(14.0);
    for k in [Kind::Bend, Kind::Flow, Kind::Corner, Kind::Open] { let n = count(k); if n > 0 { let q = ink(t, k); top = top.kid(row().gap(6.0).kid(row().size(9.0, 9.0).shrink(0.0).round(4.5).fill(q)).kid(text(format!("{n} {}", k.name()), body().even()).ink(t.ink))); } }
    if c.joins.is_empty() { top = top.kid(text(say!("No two faces meet here"), body()).ink(t.ink2)); }
    let mut e = col().gap(4.0).kid(top.kid(gap()).kid(off_btn(t)));
    if let Some(l) = joins::worst(&c.joins) {
        let bad = [l[0].0 > joins::GAP, l[1].0 > joins::KINK, l[2].0 > joins::JUMP];
        let say = [(say!("Gap"), tiny(l[0].0, " mm")), (say!("Angle"), tiny(l[1].0, "°")), (say!("Curvature"), tiny(l[2].0 * 100.0, " %"))];
        let mut r = row().gap(14.0).kid(text(say!("Worst up to {CORNER}°"), small()).ink(t.ink2));
        for (k, (name, s)) in say.into_iter().enumerate() {
            r = r.kid(text(Said::join([name, s], " "), small().even()).ink(if bad[k] { t.orange } else { t.ink }));
            // where it is, for what is not good
            if bad[k] { let p = w.seen_at(l[k].1); plate.inks.push(super::marks::Ink::Dot(p, 6.0, t.halo)); plate.inks.push(super::marks::Ink::Dot(p, 4.0, t.red)); }
        }
        e = e.kid(r);
    } else { e = e.kid(text(say!("No smooth edges: every join is a corner"), small()).ink(t.ink2)); }
    card(plate, t, 600.0, 66.0, e);
}
