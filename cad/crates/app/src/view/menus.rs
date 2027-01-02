//! What floats above everything: menus, the message at the foot of the stage, the ring around the pointer, hints.
use ecad_say::{Said, say};
use super::V;
use crate::app::*;
use crate::going::{bar, so_far};
use crate::kit::*;
use crate::theme::*;
use crate::work::Sel;
use app_ui::el::{Cursor, Is, Loud, Put, Raw, Side, To, col, draw, icon, rich, row, span, text};
use app_ui::geom::{Color, Pt, pt};
use app_ui::scene::Brush;
use std::f32::consts::TAU;

pub fn menu(v: &mut V<'_>) -> Vec<El> {
    let Some(m) = &v.a.menu else { return vec![] };
    let cover = row().cover().solid().raw(|r, _| matches!(r, Raw::Down(_)).then(|| act(|a| a.menu = None)));
    vec![cover, menu_list(v.t, &m.list).id("menu").scroll().max_h(v.a.size.y - 24.0).hang(m.to.clone(), m.side, if matches!(m.side, Side::After | Side::Before) { 6.0 } else { 5.0 })]
}

pub fn say(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let long = a.longest().map(|(s, ms)| so_far(s, ms));
    if a.say.is_none() && long.is_none() { return None; }
    let r = if a.here.is_some() { a.stage() } else { app_ui::geom::rect(0.0, BAR, a.size.x, a.size.y - BAR) };
    let plate = || row().pad(14.0, 8.0).gap(16.0).max_w((r.w - 40.0).min(620.0)).round(R2).fill(t.main).shadow(0.0, 6.0, 22.0, app_ui::geom::rgba(0, 0, 0, if t.dark { 0.5 } else { 0.22 })).solid();
    // what takes long stays until it is over, above what is told by the way
    let long = long.map(|s| plate().is(Is::Said).named(s.clone()).loud(Loud::Soon).kid(col().gap(6.0).min_w(200.0).shrink(1.0).kid(para(s, body(), t.main_ink)).kid(bar(a, None, true, t.main_ink.fade(0.22), t.main_ink))));
    let said = a.say.as_ref().map(|s| { let does = s.act.as_ref().map(|(name, d)| { let d = d.clone(); rich(vec![span(name, bold()).color(t.main_ink).under(t.main_ink.fade(0.45))]).cursor(Cursor::Hand).round(3.0).shrink(0.0).click(act(move |a| { a.say = None; (d.0)(a); })) }); plate().is(Is::Said).named(s.text.clone()).loud(Loud::Soon).kid(para(s.text.clone(), body(), t.main_ink).shrink(1.0)).maybe(does) });
    Some(row().abs(Some(r.x), None, Some(a.size.x - r.right()), Some(a.size.y - r.bottom() + 14.0)).justify(Put::Center).through().kid(col().align(Put::Center).gap(8.0).through().maybe(long).maybe(said)))
}

pub fn tip(v: &mut V<'_>) -> Option<El> {
    let a = v.a;
    let (q, k) = a.tip.as_ref()?;
    if a.menu.is_some() || a.live.is_some() || a.held.is_some() || !a.set.hints && q.text.is_empty() && q.key.is_empty() { return None; }
    Some(hint(v.t, q).mute().hang(To::Key(*k), Side::BelowMid, 8.0))
}

// ---- the ring ----

pub struct Slice { pub icon: &'static str, pub name: Said, pub off: bool, pub does: Act }

/// What the ring holds depends on what is picked. The same thing always lies in the same direction.
pub fn slices(a: &App) -> Vec<Slice> {
    let Some(w) = a.work() else { return vec![] };
    let s = |icon: &'static str, name: Said, does: Act| Slice { icon, name, off: false, does };
    let tool = |id: &'static str| { let q = crate::table::tool(id); Slice { off: a.lacks(id).is_some(), ..s(q.icon, q.name.clone(), act(move |a| a.start(id))) } };
    let look = || s("straight", say!("Look at it"), act(|a| a.look_at_it()));
    let fit = || s("fit", say!("Fit", as "the view"), act(|a| a.see_all()));
    let all = || s("all", say!("All tools"), act(|a| a.open_tools()));
    let own = || s("steps", say!("Its step"), act(|a| { let id = a.work().and_then(|w| w.made_by(&w.sel.first()?.what)); if let Some(id) = id { a.pick(Sel::Step(id), false); } }));
    if let Some(q) = &w.asm {
        if q.joining.is_some() { return vec![s("close", say!("Cancel"), act(|a| { a.asm_escape(); })), fit()]; }
        if q.want.is_some() || q.swap.is_some() || q.cables.making.is_some() { return vec![s("close", say!("Cancel"), act(|a| { a.asm_escape(); })), fit()]; }
        let undo = || Slice { off: !w.past.can_undo(), ..s("undo", say!("Undo"), act(|a| a.undo())) };
        let asm = |icon, name, off: bool, does: Act| Slice { off, ..s(icon, name, does) };
        let few = q.doc.mech.components().len() < 2;
        return match q.sel[..] {
            [crate::asm::On::Cable(_)] => vec![s("cable", say!("One more"), act(|a| a.cable_start(app_doc::cables::Sort::Cable))), fit(), s("trash", say!("Delete"), act(|a| a.asm_delete())), undo()],
            [crate::asm::On::Joint(j)] => vec![s("play", say!("Show it"), act(move |a| a.show_joint(j))), s("angle", say!("Quarter"), act(move |a| a.joint_quarter(j))), s("flip", say!("Turn over"), act(move |a| a.joint_flip(j))), fit(), s("trash", say!("Delete"), act(|a| a.asm_delete())), undo()],
            [crate::asm::On::Link(l)] => vec![s("play", say!("Show it"), act(move |a| a.show_link(l))), s("flip", say!("Other way"), act(move |a| a.link_turn(l))), fit(), s("trash", say!("Delete"), act(|a| a.asm_delete())), undo()],
            [crate::asm::On::Many(id)] => vec![fit(), s("trash", say!("Delete"), act(move |a| a.many_delete(id))), undo()],
            [crate::asm::On::Comp(c)] => vec![asm("joint", say!("Joint"), few, act(|a| a.join_start())), s("inplace", say!("Edit in place"), act(move |a| a.edit_in_place(c))), s("copy", say!("One more"), act(move |a| a.copy_comp(c))), s("eyeoff", say!("Hide"), act(move |a| a.show_comp(c))), s("trash", say!("Delete"), act(|a| a.asm_delete())), fit(), undo(), s("group", say!("Group"), act(|a| a.group()))],
            _ => vec![asm("joint", say!("Joint"), few, act(|a| a.join_start())), asm("explode", say!("Exploded view"), few, act(|a| a.explode())), fit(), tool("section"), s("list", say!("Parts list"), act(|a| a.show_list(true))), undo()],
        };
    }
    if w.sketch.is_some() { return crate::sketch::view::slices(a); }
    if w.form.is_some() { return crate::form::view::slices(a); }
    if w.tool.is_some() { return vec![Slice { off: !a.tool_ready(), ..s("check", Said::same("OK"), act(|a| a.image_done(true))) }, fit(), s("close", say!("Cancel"), act(|a| a.image_done(false))), look()]; }
    match w.sel.first().map(|p| &p.what) {
        Some(Sel::Face(f)) if f.is_beside() => { let k = f.step; vec![tool("sketch"), s("inplace", say!("Go to it"), act(move |a| a.go_beside(k))), fit(), tool("plane"), look()] }
        Some(Sel::Face(f)) if w.is_flat(f) => vec![tool("sketch"), tool("hole"), tool("round"), tool("section"), look(), tool("measure"), own(), tool("extrude")],
        Some(Sel::Face(_)) => vec![look(), tool("round"), tool("chamfer"), tool("section"), all(), tool("measure"), own(), tool("draft")],
        Some(Sel::Edge(_)) => vec![tool("round"), tool("chamfer"), tool("section"), tool("measure"), all(), tool("sweep"), own(), tool("plane")],
        _ => vec![tool("sketch"), tool("hole"), fit(), tool("section"), all(), tool("measure"), Slice { off: !w.past.can_undo(), ..s("undo", say!("Undo"), act(|a| a.undo())) }, tool("extrude")],
    }
}
/// The ring stays inside the window.
fn middle(a: &App) -> Option<Pt> { let p = a.ring?; let m = 150.0; Some(pt(p.x.clamp(m, (a.size.x - m).max(m)), p.y.clamp(m, (a.size.y - m).max(m)))) }
fn at(a: &App, p: Pt, n: usize) -> Option<usize> {
    let d = p - middle(a)?;
    if d.len() < 24.0 || n == 0 { return None; }
    let k = TAU / n as f32;
    Some(((d.x.atan2(-d.y) + TAU + k / 2.0) % TAU / k) as usize % n)
}

pub fn ring(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let m = middle(a)?;
    let list = slices(a);
    let n = list.len();
    let hot = at(a, a.pointer, n);
    let k = TAU / n.max(1) as f32;
    let off: Vec<bool> = list.iter().map(|s| s.off).collect();
    let paint = draw(move |b: &mut Brush<'_>, _| {
        b.shadow(app_ui::geom::rect(m.x - 134.0, m.y - 134.0, 268.0, 268.0), 134.0, pt(0.0, 8.0), 30.0, app_ui::geom::rgba(0, 0, 0, if t.dark { 0.42 } else { 0.16 }));
        b.disc(m, 134.0, Color::NONE, 94.0, t.float);
        if let Some(i) = hot.filter(|i| !off[*i]) {
            let (a0, a1) = (i as f32 * k - k / 2.0, i as f32 * k + k / 2.0);
            let mut r = 41.2;
            while r < 133.0 { let l: Vec<Pt> = (0..=14).map(|j| { let q = a0 + (a1 - a0) * j as f32 / 14.0; m + pt(q.sin() * r, -q.cos() * r) }).collect(); b.lines(&l, 3.0, t.blue_soft); r += 2.0; }
        }
        for i in 0..n { let q = i as f32 * k + k / 2.0; let d = pt(q.sin(), -q.cos()); b.line(m + d * 40.5, m + d * 133.5, 1.0, t.line2); }
        b.ring(app_ui::geom::rect(m.x - 134.0, m.y - 134.0, 268.0, 268.0), 134.0, 0.5, t.line);
        b.disc(m, 40.0, Color::NONE, 0.75, t.line);
    }).cover().through();
    let mut e = row().cover().solid().cursor(if hot.is_some() { Cursor::Hand } else { Cursor::Arrow }).raw(move |r, _| match r { Raw::Move(..) | Raw::Drag(_) => Some(act(|a| a.dirty = true)), Raw::Up(d) => Some(act(move |a| a.ring_let(d.at))), Raw::Wheel(..) => None, _ => None }).kid(paint);
    for (i, s) in list.iter().enumerate() {
        let q = i as f32 * k;
        let p = m + pt(q.sin(), -q.cos()) * 88.0;
        let on = hot == Some(i) && !s.off;
        let c = if on { t.blue_ink } else { t.ink };
        let wide = v.wide(&s.name, small());
        // for the keyboard alone: the mouse goes by the direction
        let does = s.does.clone();
        let here = row().id(("slice", i)).is(Is::Entry).named(&s.name).size(72.0, 54.0).round(R2).abs(Some(p.x - 36.0), Some(p.y - 29.0), None, None).through().click(act(move |a| { a.ring = None; (does.0)(a); }));
        e = e.kid(crate::kit::off(here, s.off));
        e = e.kid(icon(s.icon, 23.0).ink(c).abs(Some(p.x - 11.5), Some(p.y - 21.0), None, None).alpha(if s.off { 0.4 } else { 1.0 }).through()).kid(text(&s.name, small()).ink(c).abs(Some(p.x - wide / 2.0), Some(p.y + 4.0), None, None).alpha(if s.off { 0.4 } else { 1.0 }).through());
    }
    Some(e)
}

impl App {
    /// The button came up over the ring: what lies in that direction is done.
    pub fn ring_let(&mut self, p: Pt) {
        let mut l = slices(self);
        let i = at(self, p, l.len());
        self.ring = None;
        self.dirty = true;
        if let Some(i) = i { let s = l.swap_remove(i); if !s.off { (s.does.0)(self); } }
    }
}
