//! The cards of the tools for plastic parts. Every size that follows by itself shows what it is, can be typed over, and can be let go again.
use ecad_say::{Said, say};
use super::V;
use super::tool::{set, slot, small_words};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, doc};
use crate::theme::*;
use crate::tools::Slot;
use crate::work::Work;
use app_doc::Step;
use app_doc::materials::{Group, MATERIALS};
use app_doc::plastic::{Catch, Hold, Holes, Plastic, Way, What, stuff};
use app_doc::steps::{Does, Key};
use app_doc::tables::SCREWS;
use app_engine::Good;
use app_ui::el::{Cursor, Put, Side, To, col, key, row, text};

fn put(f: impl Fn(&mut Plastic) + 'static) -> Act { set(move |d| if let Does::Plastic(q) = d { f(q) }) }

/// A size: what it is now, and the way back to the one that follows by itself.
fn size_of(v: &V<'_>, s: &Step, q: &Plastic, k: &'static str, large: bool) -> El {
    let t = v.t;
    let own = q.own(k).is_some();
    let n = doc(s.id, Key::new(k));
    // the same room with and without the way back, so that no number moves
    let back = if own { ib_small(t, "undo", false, put(move |q| q.free(k))).id(("free", k)).tip(say!("Work it out again"), "", "") } else { row().size(26.0, 26.0) };
    row().min_h(if large { 38.0 } else { 30.0 }).gap(4.0).kid(line(s.about(Key::new(k)).0, if large { mid() } else { body() }, if large { t.ink } else { t.ink2 }).grow(1.0)).kid(back).kid(v.a.num(n, "tool", if large { How::Big } else { How::Plain }))
}

/// The places it was put to, each with its numbers.
fn places(v: &V<'_>, w: &Work, s: &Step, n: usize, two: bool) -> El {
    let (a, t) = (v.a, v.t);
    let now = w.tool.as_ref().and_then(|t| t.spot);
    let mut e = col();
    for i in 0..n {
        let k = |c: &'static str| doc(s.id, Key(c, i as u32));
        let r = row().id(("spot", i)).min_h(32.0).pads(0.0, 2.0, 0.0, 6.0).margin(0.0, -4.0, 0.0, -6.0).gap(6.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
            .kid(text(Said::name((i + 1).to_string()), small().even()).ink(t.ink3).w(16.0));
        let r = if two { r.kid(a.num(k("x"), "tool", How::Plain).grow(1.0)).kid(a.num(k("y"), "tool", How::Plain).grow(1.0)) } else { r.kid(line(say!("From the middle"), body(), t.ink2).grow(1.0)).kid(a.num(k("along"), "tool", How::Plain)) };
        let r = r.kid(ib_small(t, "close", false, act(move |a| a.drop_place(i))).tip(say!("Take it out"), "Del", ""));
        e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    e
}

pub fn card(v: &V<'_>, w: &Work, s: &Step, q: &Plastic) -> El {
    let t = v.t;
    let d = &s.does;
    let c = |name: Said, on: bool, does: Act| (None, name, on, does);
    let low = |name: Said, does: Act| row().h(28.0).pad(8.0, 0.0).round(R2).kid(text(name, size(14.0).weight(500))).ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press).cursor(Cursor::Hand).click(does);
    let extra = |e: El| row().wrap().gap(2.0).margin(4.0, -8.0, 2.0, -8.0).kid(e);
    let way = |name: Said, k: Way| { let on = q.way == k; (None, name, on, act(move |a: &mut App| a.plastic_way(k.clone()))) };
    let mut e = section(t, true).kid(seg(t, "way", true, vec![way(say!("3D printed"), Way::Printed), way(say!("Moulded"), Way::Moulded)]));
    let blank = crate::tools::blank(d);
    // what is wanted comes first, what comes out of it right below, and where it stands at the end
    let mut z = section(t, false);
    let mut low_down = false;
    match q.what {
        What::Boss => {
            let now = q.screw.clone();
            let all = link(t, say!("All sizes"), act(move |a: &mut App| { let l = SCREWS.iter().map(|k| entry(None, Said::same(k.name), put(move |q| q.screw = k.name.into())).on(k.name == now)).collect(); a.open_menu(To::Key(key("boss sizes")), Side::BelowEnd, l); })).id("boss sizes").margin(5.0, 0.0, 0.0, 0.0);
            e = e.kid(row().justify(Put::Between).kid(label(t, say!("For a screw"))).kid(all)).kid(seg(t, "screw", true, super::helper::metric(&q.screw).iter().map(|k| c(Said::same(k.name), q.screw == k.name, put(move |q| q.screw = k.name.into()))).collect()));
            e = e.kid(label(t, say!("Held by"))).kid(seg(t, "hold", true, vec![c(say!("Brass insert"), q.hold == Hold::Insert, put(|q| q.hold = Hold::Insert)), c(say!("The plastic itself"), q.hold == Hold::Direct, put(|q| q.hold = Hold::Direct))]));
            if w.shown.len() > 1 { let on = q.mate; z = z.kid(switch(t, say!("Hole in the other half too"), on, put(move |q| q.mate = !on))); }
            low_down = true;
            if !blank { z = z.kid(label(t, say!("Places"))).kid(places(v, w, s, q.spots.len(), true)); e = e.kid(extra(low(say!("One in each corner"), act(|a| a.bosses_in_corners())))); }
        }
        What::Snap => {
            e = e.kid(label(t, say!("When it is pulled"))).kid(seg(t, "opens", true, vec![c(say!("Stays shut"), !q.opens, put(|q| q.opens = false)), c(say!("Opens again"), q.opens, put(|q| q.opens = true))]));
            low_down = true;
            z = z.kid(label(t, say!("Takes hold in"))).kid(seg(t, "catch", true, vec![c(say!("Automatic"), q.catch == Catch::Auto, put(|q| q.catch = Catch::Auto)), c(say!("Pocket"), q.catch == Catch::Pocket, put(|q| q.catch = Catch::Pocket)), c(say!("Window"), q.catch == Catch::Window, put(|q| q.catch = Catch::Window))]));
            let on = q.flip;
            z = z.kid(switch(t, say!("Hooks on the other half"), on, put(move |q| q.flip = !on)));
            z = z.kid(label(t, say!("Hooks"))).kid(places(v, w, s, q.seats.len(), false));
            e = e.kid(extra(low(say!("One on each side"), act(|a| a.hooks_all_round()))));
        }
        What::Lip => {
            e = e.kid(slot(v, w, d, Slot::On, say!("Between"))).kid(label(t, say!("The lip stands"))).kid(seg(t, "lip side", true, vec![c(say!("Inside"), !q.flip, put(|q| q.flip = false)), c(say!("Outside"), q.flip, put(|q| q.flip = true))]));
        }
        What::Hinge => {}
        What::Vent => { let b = |name: Said, k: Holes| { let on = q.holes == k; c(name, on, put(move |q| q.holes = k.clone())) }; e = e.kid(seg(t, "holes", true, vec![b(say!("Slots"), Holes::Slot), b(say!("Round"), Holes::Round), b(say!("Honeycomb"), Holes::Hex)]).margin(8.0, 0.0, 0.0, 0.0)); }
        What::Foot => { e = e.kid(slot(v, w, d, Slot::On, say!("On"))).kid(label(t, say!("Feet"))).kid(seg(t, "pit", true, vec![c(say!("Of the same plastic"), !q.pit, put(|q| q.pit = false)), c(say!("Stick-on"), q.pit, put(|q| q.pit = true))])); }
    }
    if blank { return if low_down { col().kid(e).kid(z) } else { e }; }
    let worked = w.worked_by(s.id);
    let (main, more) = q.keys();
    let open = w.tool.as_ref().is_some_and(|t| t.more) || more.iter().any(|k| q.own(k).is_some());
    let mut n = section(t, false);
    for k in main { n = n.kid(size_of(v, s, q, k, true)); }
    if matches!(q.what, What::Hinge | What::Vent) { for (k, name) in [("x", "X"), ("y", "Y")] { n = n.kid(kv(t, name, v.a.num(doc(s.id, Key(k, 0)), "tool", How::Plain))); } }
    if open { for k in more { n = n.kid(size_of(v, s, q, k, false)); } }
    else { n = n.kid(extra(low(say!("More sizes"), act(|a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.more = true; })))); }
    if q.sizes.is_empty() { n = n.kid(small_words(t, say!("All sizes follow from the wall and the plastic. Type one to set it yourself."))); }
    let mut e = col().kid(e);
    if let Some(k) = worked.filter(|k| !k.says.is_empty() || k.stuff.is_some()) {
        let mut f = section(t, false);
        for s in &k.says {
            let ink = match s.good { Good::Fine => t.ink, Good::Note => t.amber, Good::Bad => t.red };
            f = f.kid(row().min_h(28.0).pads(4.0, 0.0, 4.0, 0.0).gap(12.0).align(Put::Start).justify(Put::Between).kid(line(s.what.clone(), body(), t.ink2).shrink(0.0)).kid(text(s.is.clone(), mid()).ink(ink).wrap().shrink(1.0)));
        }
        if let Some((name, guessed)) = k.stuff.clone() {
            let way = q.way.clone();
            let pick = select(t, "plastic", None, name.clone(), 30.0, move |a, k| {
                let l = MATERIALS.iter().filter(|m| matches!(m.group, Group::Printed | Group::Plastic)).map(|m| { let id = m.id; entry(None, m.name, act(move |a: &mut App| a.plastic_is(id))).value(Said::measure(format!("{} %", fmt(stuff(id, &way).most * 100.0, 1)))).on(name == m.name) }).collect();
                a.open_menu(To::Key(k), Side::BelowEnd, l);
            }).max_w(190.0);
            f = f.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Plastic"), body(), t.ink2)).kid(pick));
            if guessed { f = f.kid(small_words(t, say!("The part is of no plastic yet, so this one is assumed. Choose the real one: it decides how far it may bend."))); }
        }
        e = e.kid(f);
    }
    e.kid(n).maybe(low_down.then_some(z))
}
