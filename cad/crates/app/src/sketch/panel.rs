//! The panels beside an open drawing. Left: its sizes and rules. Right: the tool in the hand, what is picked, or what can still move.
use ecad_say::{Said, say};
use super::alter::{corners, half_axes};
use super::curves;
use super::rules::{self, Rule, area, cap, long_name, members, spot, there, thing, touches};
use super::sizes::{is_angle, is_size, kind_name, sizes};
use super::tool::SIDES;
use super::view::{points_at, rule_buttons, soft_num};
use super::ways::{self, HELD};
use super::{Session, Thing, Tool, pencil};
use crate::app::{App, Named};
use crate::kit::*;
use crate::num::{How, N};
use crate::theme::*;
use crate::view::V;
use crate::view::left::naming;
use crate::view::right::{frame, title};
use crate::work::Work;
use app_doc::app_sketch::{Axis, ConId, ConKind, Constraint, Entity, EntityId, Gap, PointId, Region};
use app_engine::Is;
use app_ui::el::{Cursor, Put, Side, To, col, draw, icon, key, row, space, text};
use app_ui::geom::pt;
use app_ui::scene::Inks as Tint;
use kern_math::Vec2;
use std::collections::{BTreeMap, HashMap};

// ---- right ----

pub fn right(v: &mut V<'_>, w: &Work, s: &Session) -> El {
    let t = v.t;
    let shapes = !s.know.regions.list.is_empty();
    let done = |main: bool| btn(t, None, say!("Done"), if main { Look::Main } else { Look::Plain }, act(|a| a.leave_sketch(true))).id("sk done").tip(say!("Done"), "Enter", say!("Back to the part"));
    // what is solid already needs no second pull, unless another shape of it is picked
    let new = w.part.users(s.step).is_empty() || s.sel.iter().any(|q| q.solid());
    let both = || {
        if !new { return row().kid(done(true).grow(1.0)); }
        let pull = btn(t, Some("extrude"), say!("Extrude"), if shapes { Look::Main } else { Look::Plain }, act(|a| a.pull_up())).id("sk extrude").tip(say!("Extrude"), "E", if shapes { say!("Pulls the shape up into a solid, or cuts with it") } else { say!("Needs a closed shape") });
        if shapes { row().kid(pull.grow(1.0)).kid(done(false)) } else if s.lines() {
            // lines alone can still carry a wall
            row().kid(done(true).grow(1.0)).kid(btn(t, None, say!("Make a wall"), Look::Plain, act(|a| a.wall_up())).id("sk wall").tip(say!("Make a wall"), "", say!("Gives the lines a thickness and pulls them up")))
        } else { row().kid(off(pull, true)).kid(done(!s.empty()).grow(1.0)) }
    };
    let (id, mut list, foot) = if s.tool.is_some() { (ecad_say::code("sk tool"), tool_card(v, s), super::bring::foot(t, s).or_else(|| super::moving::foot(t, s)).or_else(|| super::many::foot(t, s)).unwrap_or_else(|| row().kid(done(false)))) }
        else if !s.sel.is_empty() { (ecad_say::code("sk picked"), picked(v, w, s), both()) }
        else if s.empty() { (ecad_say::code("sk empty"), empty(v, w, s), row().kid(done(false))) }
        else { (ecad_say::code("sk whole"), whole(v, w, s), both()) };
    // the sketch itself has lost what it stands on, or a size that comes from outside does not work
    if let Some(Is::Fails(f)) = w.built.as_ref().and_then(|b| b.step(s.step)).map(|d| &d.is) && w.have == w.no {
        let fixes = f.fixes.iter().take(3).map(|q| { let g = q.clone(); chip(t, None, &q.say, act(move |a| a.mend(&g))) }).collect();
        list.insert(0, col().pads(6.0, 16.0, 6.0, 16.0).kid(note(t, Mood::Bad, &f.why, fixes)));
    }
    frame(t, id, list, Some(foot))
}

fn says(t: T, s: impl ecad_say::Say) -> Option<El> { Some(para(s, body(), t.ink2)) }
pub fn small_para(t: T, s: impl ecad_say::Say) -> El { para(s, small(), t.ink3) }
fn list(t: T) -> El { col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2) }
fn free_words(n: usize) -> Said { if n == 1 { say!("One thing can still move") } else { say!("{n} things can still move") } }
/// A line that reaches a little over both edges, so that its words stay in line with the rest.
fn wide_row(h: f32) -> El { row().margin(0.0, -8.0, 0.0, -8.0).pads(2.0, 4.0, 2.0, 8.0).min_h(h).gap(9.0).round(R2).cursor(Cursor::Hand) }
/// Pale while the pointer is on it here or on the drawing, blue when it is picked.
fn lit(e: El, t: T, hot: bool, sel: bool) -> El { if sel { e.fill(t.blue_soft) } else if hot { e.fill(t.hover) } else { e.hover(t.hover) } }
fn trash(t: T, id: ConId, say: impl ecad_say::Say) -> El { ib_small(t, "trash", false, act(move |a| a.wipe(Some(vec![id])))).id(("out", id.number())).tip(say, "", "") }

fn empty(v: &mut V<'_>, w: &Work, s: &Session) -> Vec<El> {
    let t = v.t;
    let start = |id: &'static str, say: Said| {
        let q = pencil(id);
        row().id(("start", id)).h(54.0).pads(6.0, 12.0, 6.0, 10.0).gap(13.0).round(9.0).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.pencil(Some(id))))
            .kid(icon(q.icon, 29.0)).kid(col().grow(1.0).kid(line(&q.name, bold(), t.ink)).kid(line(say, small(), t.ink3))).kid(keys(t, &q.key()))
    };
    // on another part one mostly wants its lines
    let host = if let Some(f) = s.on_face() { w.beside_name(f.step) } else { None };
    vec![title(t, None, &w.part.step(s.step).map_or(Said::default(), |s| Said::name(s.name.clone())), says(t, say!("{}. Draw a closed shape, then pull it up.", v.a.sketch_host()))),
        col().pads(4.0, 8.0, 12.0, 8.0).maybe(host.map(|_| start("edges", say!("Its lines, and follow them")))).kid(start("line", say!("Point by point, with arcs"))).kid(start("circle", say!("Centre and size"))).kid(start("rect", say!("Corner to corner"))).kid(start("bring", say!("A DXF, DWG or SVG file"))),
        section(t, false).kid(head(t, say!("Good to know"))).kid(small_para(t, say!("Numbers can be typed at any time while you draw. What you type stays as a size.")))]
}

fn tool_card(v: &mut V<'_>, s: &Session) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(tool) = &s.tool else { return vec![] };
    let (name, about, hints) = match tool {
        Tool::Draw(d) => (pencil(d.id()).name.clone(), Said::default(), d.hints()),
        Tool::Alter(c) => (c.rule().map_or_else(|| pencil(c.id()).name.clone(), Rule::name), c.about(), c.hints()),
    };
    if let Some(b) = s.bring() { return super::bring::card(v, b); }
    let mut out = vec![row().min_h(44.0).pads(6.0, 10.0, 4.0, 16.0).kid(line(name, size(20.0).weight(600), t.ink).grow(1.0)).kid(ib(t, "close", false, act(|a| a.pencil(None))).id("sk close").tip(say!("Put it down"), "Esc", ""))];
    let mut e: Vec<El> = vec![];
    if !about.is_empty() { e.push(para(about, body(), t.ink2)); }
    let pick = |k: &'static str, l: [(Said, bool, fn(&mut App)); 2]| seg(t, k, true, l.into_iter().map(|(n, on, f)| (None, n, on, act(f))).collect());
    match tool.id() {
        "rect" => { e.push(label(t, say!("Start from"))); e.push(pick("from", [(say!("A corner"), !a.habits.middle, |a| { a.habits.middle = false; a.tool_renew(); }), (say!("The middle"), a.habits.middle, |a| { a.habits.middle = true; a.tool_renew(); })])); }
        "polygon" => {
            e.push(kv(t, say!("Sides"), a.num(N::Own(SIDES), "right", How::Plain)));
            e.push(label(t, say!("Size across the")));
            e.push(pick("across", [(say!("Flats"), a.habits.flats, |a| { a.habits.flats = true; a.tool_renew(); }), (say!("Corners"), !a.habits.flats, |a| { a.habits.flats = false; a.tool_renew(); })]));
        }
        "ellipse" => { e.push(label(t, say!("Draw"))); e.push(pick("part", [(say!("All of it"), !a.habits.part, |a| { a.habits.part = false; a.tool_renew(); }), (say!("A part"), a.habits.part, |a| { a.habits.part = true; a.tool_renew(); })])); }
        "spline" => { e.push(label(t, say!("The curve"))); e.push(pick("pulled", [(say!("Runs through"), !a.habits.pulled, |a| { a.habits.pulled = false; a.tool_renew(); }), (say!("Is pulled"), a.habits.pulled, |a| { a.habits.pulled = true; a.tool_renew(); })])); e.push(small_para(t, if a.habits.pulled { say!("The points pull the curve towards them. Only its ends lie on it.") } else { say!("The curve runs smoothly through every point you click.") })); }
        "edges" => {
            let none = matches!(tool, Tool::Alter(c) if matches!(&c.job, super::alter::Job::Edges(q) if q.all.is_empty()));
            e.push(label(t, say!("Lines of the part")));
            e.push(pick("cut", [(say!("Seen from above"), !a.habits.cut, |a| { a.habits.cut = false; a.pencil(Some("edges")); }), (say!("Cut through"), a.habits.cut, |a| { a.habits.cut = true; a.pencil(Some("edges")); })]));
            if none { e.push(small_para(t, if a.habits.cut { say!("This sketch does not cut through anything solid.") } else { say!("There is nothing solid, no curve and no other sketch before this one yet.") })); } else { e.push(label(t, say!("One click takes"))); e.push(pick("takes", [(say!("The whole outline"), a.habits.whole, |a| a.habits.whole = true), (say!("One line"), !a.habits.whole, |a| a.habits.whole = false)])); }
        }
        "move" => if let Some(m) = s.moving() { e.extend(super::moving::card(v, s, m)); },
        "repeat" => if let Tool::Alter(super::alter::Changer { job: super::alter::Job::Repeat(_), .. }) = tool { e.extend(super::many::choose_card(a, t, s)); },
        "chamfer" => e.extend(super::reach::slant_card(a, t)),
        _ => {}
    }
    let draws = matches!(tool, Tool::Draw(_)) || tool.id() == "edges";
    if draws { let e2 = kv(t, say!("Construction lines"), knob(t, s.help)).id("sk help").tip(say!("Construction lines"), "X", "").cursor(Cursor::Hand).click(act(|a| a.flip_helper())); e.push(if e.is_empty() { e2 } else { e2.margin(8.0, 0.0, 0.0, 0.0) }); }
    let first = e.is_empty();
    if !first { out.push(section(t, true).kids(e)); }
    if !hints.is_empty() {
        let ty = size(13.5).weight(600);
        // a key can have been moved, what the hand does is a word
        let now = |k: &Said| { let n = crate::keys::shown(k.english()); if *k == n { k.clone() } else { Said::name(n) } };
        let wide = hints.iter().map(|(k, _)| v.wide(now(k), ty)).fold(0.0, f32::max).ceil();
        out.push(section(t, first).pads(if first { 4.0 } else { 12.0 }, 16.0, 14.0, 16.0).gap(7.0).kids(hints.iter().map(|(k, say)| row().align(Put::Start).gap(13.0).kid(text(now(k), ty).ink(t.ink).w(wide).shrink(0.0)).kid(para(say, small(), t.ink2).grow(1.0)))));
    }
    if draws && !s.empty() { let n = s.know.state.free; out.push(section(t, false).pads(12.0, 16.0, 14.0, 16.0).kid(small_para(t, if n == 0 { say!("Everything is held.") } else { say!("{}. Put the tool down to see how.", free_words(n)) }))); }
    out
}

/// Nothing is picked: what is still open, what can still move, and the shapes there are.
fn whole(v: &mut V<'_>, w: &Work, s: &Session) -> Vec<El> {
    let t = v.t;
    let st = &s.know.state;
    let mut out = vec![];
    let gaps = &s.know.regions.gaps;
    if !gaps.is_empty() { out.push(col().margin(6.0, 16.0, 8.0, 16.0).kids(gaps.iter().take(4).enumerate().map(|(i, g)| gap_row(t, i, g, s))).kid(row().h(1.0).margin(8.0, 0.0, 0.0, 0.0).fill(t.line2))); }
    let big = |s: Said, c| para(s, size(21.0).weight(600), c);
    let head2 = |a: El, b: Said| col().pads(10.0, 16.0, 8.0, 16.0).gap(1.0).kid(a).kid(para(b, body(), t.ink2));
    if let Some(r) = &st.clash {
        out.push(head2(big(say!("Some constraints conflict"), t.red), say!("They cannot all be true at once.")));
        out.push(section(t, true).kids(r.clash.iter().filter_map(|id| s.con(*id)).map(|c| rule_row(v, s, c, None)).collect::<Vec<_>>()));
    } else if st.free == 0 {
        out.push(row().align(Put::Start).pads(10.0, 16.0, 16.0, 16.0).gap(12.0).kid(row().size(30.0, 30.0).justify(Put::Center).round(15.0).fill(t.green.fade(0.16)).kid(icon("check", 20.0).thick(2.2).inks(Tint::one(t.green))))
            .kid(col().grow(1.0).gap(1.0).kid(big(say!("Everything is held"), t.ink)).kid(para(say!("Nothing can move by accident. Change a size and the rest follows."), body(), t.ink2))));
    } else {
        out.push(head2(big(free_words(st.free), t.ink), if st.free == 1 { say!("Point at it to see how.") } else { say!("Point at one to see how.") }));
        let mut l = col().pads(0.0, 8.0, 4.0, 8.0).gap(1.0);
        match &s.ways.list {
            None => l = l.kid(small_para(t, say!("Looking how they move")).margin(6.0, 9.0, 10.0, 9.0)),
            Some(q) => {
                l = l.kids(q.iter().take(HELD.len()).enumerate().map(|(i, w)| way_row(v, s, i, w)).collect::<Vec<_>>());
                if q.len() > HELD.len() { l = l.kid(small_para(t, say!("and {} more. Hold some of these first.", q.len() - HELD.len())).margin(6.0, 9.0, 6.0, 47.0)); }
            }
        }
        out.push(l);
        if let Some(q) = s.ways.list.as_ref().filter(|q| q.len() > 1) {
            let e = match s.ways.left() { Some(n) => text(if n == 0 { say!("Holding them") } else { say!("Holding them, {n} left") }, body()).ink(t.ink3), None => link(t, &if q.len() == 2 { say!("Hold both here") } else { say!("Hold all {} here", q.len()) }, act(|a| a.hold_all_ways())).id("hold all") };
            out.push(row().pads(4.0, 16.0, 14.0, 55.0).kid(e));
        }
    }
    out.extend(super::text::list(v, s));
    out.extend(super::many::list(v, s));
    let l: Vec<(usize, &Region)> = s.know.regions.list.iter().enumerate().filter(|q| !super::text::of_letters(q.1) && !super::many::of_copies(q.1)).collect();
    if !l.is_empty() {
        let n = l.len();
        let mut e = section(t, false).kid(head(t, &if n > 1 { say!("{n} closed shapes") } else { say!("Closed shape") }));
        for (i, r) in l.iter().copied().take(7) {
            let Some(m) = s.know.keys.get(i).cloned() else { continue };
            let q = Thing::Shape(m);
            let (hot, k) = (s.hot.as_ref() == Some(&q), q.clone());
            let holes = match r.holes.len() { 0 => Said::default(), 1 => say!("With 1 hole"), n => say!("With {n} holes") };
            e = e.kid(points_at(lit(wide_row(40.0).id(("shape", i)).pads(3.0, 8.0, 3.0, 8.0).gap(10.0).click(act(move |a| { let add = a.mods.shift; a.pick_thing(Some(k.clone()), add, None); })).kid(picture(t, s, i, r)).kid(line(holes, body(), t.ink2).grow(1.0)).kid(text(area(r.area), mid()).ink(t.ink)), t, hot, false), q));
        }
        if n > 7 { e = e.kid(small_para(t, say!("and {} more", n - 7)).margin(4.0, 0.0, 0.0, 42.0)); }
        out.push(e);
    } else if s.know.regions.list.is_empty() && gaps.is_empty() && s.sk.entities().iter().any(|d| !d.help && !matches!(d.what, Entity::Dot { .. })) {
        out.push(section(t, false).pads(12.0, 16.0, 14.0, 16.0).kid(small_para(t, say!("No closed shape yet. Only closed shapes can become solid."))));
    }
    let used: Vec<Said> = w.part.users(s.step).into_iter().filter_map(|id| w.part.step(id)).map(|s| Said::name(s.name.clone())).collect();
    if !used.is_empty() { out.push(section(t, false).kid(head(t, say!("Used by"))).kid(para(Said::join(used, ", "), body(), t.ink2).margin(0.0, 0.0, 6.0, 0.0))); }
    out
}
fn gap_row(t: T, i: usize, g: &Gap, s: &Session) -> El {
    let far = g.width > 0.12 * s.extent();
    let e = row().id(("gap", i)).align(Put::Start).gap(9.0).pad(0.0, 8.0).kid(row().size(11.0, 11.0).round(5.5).ring(2.0, t.amber).margin(5.0, 2.0, 0.0, 4.0))
        .kid(col().grow(1.0).align(Put::Start).kid(para(say!("The outline is open"), size(15.0).weight(550), t.ink)).kid(para(if g.width < 1e-3 { say!("The ends touch but are not joined") } else { say!("{} mm apart", wide(g.width)) }, size(13.0), t.ink2))
            .kid(btn(t, None, if far { say!("Close with a line") } else { say!("Join them") }, Look::Plain, act(move |a| a.close_gap(i))).h(30.0).pad(11.0, 0.0).margin(7.0, 0.0, 0.0, 0.0)));
    points_at(e, Thing::Point(g.end))
}
fn way_row(v: &V<'_>, s: &Session, i: usize, w: &app_doc::app_sketch::Way) -> El {
    let (a, t) = (v.a, v.t);
    let on = s.ways.shown().is_some_and(|q| q.0 == i);
    let hold = s.ways.hold(i);
    let mut l = row().gap(7.0).min_h(28.0).kid(off(link(t, say!("Hold it here"), act(move |a| a.hold_way(i))).id(("hold", i)), !matches!(hold, Some(Some(_)))));
    if let Some(Some(k)) = hold { l = if k.is_size() { l.kid(text(say!("at", as "hold it at this size"), body()).ink(t.ink2)).kid(soft_num(a, N::Own(HELD[i]), "right").h(24.0)) } else { l.kid(small_para(t, Rule::of(&k).map_or(Said::default(), |r| r.name().inside()))) }; }
    let c = col().grow(1.0).kid(para(w.say.clone(), body(), t.ink).high(1.32)).maybe((!w.also.is_empty()).then(|| para(w.also.clone(), small(), if on { t.ink2 } else { t.ink3 }).margin(1.0, 0.0, 0.0, 0.0))).kid(l);
    row().id(("way", i)).align(Put::Start).gap(9.0).pads(9.0, 9.0, 9.0, 8.0).round(9.0).when(on, |e| e.fill(t.teal_soft))
        .enter(act(move |a| a.show_way(Some(i)))).leave(act(move |a| if a.session().and_then(|s| s.ways.shown().map(|q| q.0)).is_none_or(|k| k == i) { a.show_way(None); } else { a.still = true; }))
        .kid(icon(ways::icon(w), 26.0).margin(-2.0, 2.0, 0.0, 2.0).inks(Tint { ink: t.ink, new: t.teal, gone: t.orange })).kid(c)
}

/// The shape itself, small.
fn picture(t: T, s: &Session, i: usize, r: &Region) -> El {
    let runs: Vec<Vec<Vec2>> = std::iter::once(&r.outline).chain(&r.holes).map(super::view::ring).collect();
    let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for p in runs.iter().flatten() { (lo, hi) = (lo.min(*p), hi.max(*p)); }
    let k = 26.0 / (hi.x - lo.x).max(hi.y - lo.y).max(1e-6);
    let at = move |p: Vec2| { let d = (p - (lo + hi) * 0.5) * k; pt(16.0 + d.x as f32, 16.0 - d.y as f32) };
    let fill: Vec<[app_ui::geom::Pt; 3]> = s.meshes().get(i).map(|l| l.iter().map(|q| q.map(at)).collect()).unwrap_or_default();
    let runs: Vec<Vec<app_ui::geom::Pt>> = runs.iter().map(|l| l.iter().chain(l.first()).map(|p| at(*p)).collect()).collect();
    draw(move |b, now| {
        let o = pt(now.r.x, now.r.y);
        for q in &fill { b.triangle(o + q[0], o + q[1], o + q[2], t.blue.fade(0.16)); }
        for l in &runs { b.lines(&l.iter().map(|p| o + *p).collect::<Vec<_>>(), 1.3, t.blue); }
    }).size(32.0, 32.0).shrink(0.0)
}

/// A text by its first words. Red if it does not work.
pub fn text_row(t: T, s: &Session, q: Thing, sign: &'static str, words: impl ecad_say::Say, bad: bool) -> El {
    let (hot, sel, k) = (s.hot.as_ref() == Some(&q), s.is_picked(&q), q.clone());
    points_at(lit(wide_row(36.0).id((sign, q.text().or(if let Thing::Repeat(id) = &q { Some(*id) } else { None }))).click(act(move |a| { let add = a.mods.shift; a.pick_thing(Some(k.clone()), add, None); })).kid(icon(sign, 18.0).ink(if bad { t.red } else { t.ink2 })).kid(line(words, body(), if bad { t.red } else { t.ink }).grow(1.0)), t, hot, sel), q)
}
fn rule_row(v: &V<'_>, s: &Session, c: &Constraint, with: Option<&Thing>) -> El {
    let t = v.t;
    let id = c.id;
    let q = Thing::Con(id);
    let (hot, sel) = (s.hot.as_ref() == Some(&q), s.is_picked(&q));
    let (ic, name) = match Rule::of(&c.kind).filter(|_| !is_size(c)) { Some(r) => (r.icon(), r.holds()), None => (if is_angle(&c.kind) { "angle" } else { "size" }, long_name(&s.sk, &s.know.names, c)) };
    let e = wide_row(36.0).id(("rule row", id.number())).click(act(move |a| { let add = a.mods.shift; a.pick_thing(Some(Thing::Con(id)), add, None); })).kid(icon(ic, 18.0).ink(t.ink2))
        .kid(col().grow(1.0).kid(line(name, body(), t.ink)).kid(line(members(&s.know.names, c, with), small(), t.ink3))).kid(if hot || sel { trash(t, id, say!("Take it out")) } else { space().size(26.0, 26.0) });
    points_at(lit(e, t, hot, sel), q)
}
/// A size with its name and its number.
fn size_row(v: &V<'_>, s: &Session, c: &Constraint, name: impl ecad_say::Say, at: &'static str, more: bool) -> El {
    let (a, t) = (v.a, v.t);
    let id = c.id;
    let q = Thing::Con(id);
    let me = s.hot.as_ref() == Some(&q);
    let sel = s.is_picked(&q);
    // it also lights up when the line it holds is meant
    let near = more && (s.hot.iter().chain(&s.sel).any(|q| !matches!(q, Thing::Con(_) | Thing::Cons(_) | Thing::Shape(_)) && touches(&s.sk, c, q)) || a.pulled_size() == Some(id));
    let k = key((at, "size", id.number()));
    let n = a.num_as(a.size_n(id), at, How::Plain, None, if c.driven { t.ink3 } else { t.ink });
    let e = wide_row(33.0).id((at, "size", id.number())).gap(6.0).cursor(Cursor::Arrow).click(act(move |a| { let add = a.mods.shift; a.pick_thing(Some(Thing::Con(id)), add, None); })).double(act(move |a| a.name_size(id, k))).menu(act(move |a| a.size_menu(id, k)))
        .kid(para(name, body(), t.ink).high(1.25).grow(1.0))
        // it comes before the number, so that the number never moves away from under the pointer
        .maybe((more && (me || sel)).then(|| trash(t, id, say!("Delete")))).kid(n);
    points_at(lit(e, t, me || near, sel), q)
}

fn picked(v: &mut V<'_>, w: &Work, s: &Session) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let n = &s.know.names;
    let st = &s.know.state;
    let mut out: Vec<El> = vec![];
    let mut acts: Vec<El> = vec![];
    let state = |loose: bool| if loose { say!("It can still move.") } else { say!("It is held.") };
    let bin = |name: Said| action(t, "trash", name, "Del", act(|a| a.wipe(None)));
    let tool = |name: Said, id: &'static str| { let q = pencil(id); action(t, q.icon, name, q.key(), act(move |a| a.pencil(Some(id)))) };
    // a size that is there, or the number it would have, ready to be held
    let sized = |k: ConKind, own: &'static str| match there(&s.sk, &k) { Some(c) => a.num_as(a.size_n(c.id), "right", How::Plain, None, if c.driven { t.ink3 } else { t.ink }), None => soft_num(a, N::Own(own), "right") };
    let from_zero = |p: PointId, words: [Said; 2]| -> Vec<El> {
        let Some(q) = s.sk.point(p) else { return vec![] };
        let [side, up] = words;
        [(Axis::X, q.x, ecad_say::code("sk x"), side), (Axis::Y, q.y, ecad_say::code("sk y"), up)].into_iter().filter(|l| l.1.abs() > 1e-6).map(|(x, _, own, say)| kv(t, say, sized(ConKind::Dist { p: PointId::ORIGIN, q: p, along: Some(x) }, own))).collect()
    };
    let parts = |v: &V<'_>, q: &Thing, not: Option<ConId>, name: Said| -> Vec<El> {
        let all: Vec<&Constraint> = s.sk.constraints().iter().filter(|c| touches(&s.sk, c, q)).collect();
        let mut out = vec![];
        let l: Vec<El> = all.iter().filter(|c| is_size(c) && !c.quiet && Some(c.id) != not).map(|c| size_row(v, s, c, long_name(&s.sk, n, c), "right", false)).collect();
        if !l.is_empty() { out.push(section(t, false).kid(head(t, name)).kids(l)); }
        let l: Vec<El> = all.iter().filter(|c| rules::is_rule(&s.sk, c)).map(|c| rule_row(v, s, c, Some(q))).collect();
        if !l.is_empty() { out.push(section(t, false).kid(head(t, say!("Constraints"))).kids(l)); }
        out
    };
    match &s.sel[..] {
        [q @ Thing::Ent(e)] => {
            if let Some(x) = e.axis() {
                out.push(title(t, Some("line"), if x == Axis::X { say!("The X axis") } else { say!("The Y axis") }, says(t, say!("It is always there and never moves."))));
                out.extend(parts(v, q, None, say!("Dimensions")));
            } else if let Some(d) = s.sk.drawn(*e) {
                let round = d.what.is_round();
                let ic = if d.help { "helper" } else { match d.what { Entity::Dot { .. } => "fix", Entity::Circle { .. } => "circle", Entity::Arc { .. } => "arc", Entity::Ellipse { .. } => "ellipse", Entity::Beside(_) => "offset", Entity::Spline(_) => if s.sk.rho(*e).is_some() { "conic" } else { "spline" }, _ => "line" } };
                let tied = s.is_tied(*e);
                out.push(title(t, Some(ic), &thing(n, *e), says(t, Said::join([if d.help { say!("Construction line.") } else { Said::default() }, curves::sort(&s.sk, *e), if tied { say!("Projected. It goes where the original goes.") } else { state(st.loose.contains(e)) }], " "))));
                let mut l: Vec<El> = vec![];
                let own = rules::size_of(&s.sk, *e).map(|c| c.id);
                if let Some(k) = rules::as_size(&s.sk, *e) { l.push(kv(t, kind_name(&k), sized(k, ecad_say::code("sk loose")))); }
                if let Some(h) = half_axes(&s.sk, *e) { for (l2, (name, own)) in h.into_iter().zip([(say!("Half length"), curves::HALF[0]), (say!("Half width"), curves::HALF[1])]) { l.push(kv(t, name, sized(ConKind::Len(l2), own))); } }
                if s.sk.rho(*e).is_some() { l.push(kv(t, say!("Fullness"), soft_num(a, N::Own(curves::FULLNESS), "right"))); }
                let free = curves::spline(&s.sk, *e);
                if let Some(q) = free.as_ref().filter(|_| s.sk.rho(*e).is_none()) { l.push(kv(t, say!("Points"), value(t, q.count().to_string()))); }
                if s.comb && d.what.is_curve() && let Some(r) = s.sk.piece(*e).and_then(|g| super::comb::tightest(&g)) { l.push(kv(t, say!("Tightest radius"), value(t, crate::trial::mm(r)))); }
                let straight = s.sk.constraints().iter().any(|c| matches!(c.kind, ConKind::Level(_) | ConKind::Upright(_)) && touches(&s.sk, c, q));
                if matches!(d.what, Entity::Line { .. }) && !straight { l.push(kv(t, say!("Angle to level"), sized(ConKind::Angle(EntityId::X, *e), ecad_say::code("sk level")))); }
                if (round || d.what.is_curve()) && let Some(c) = d.what.centre() { l.extend(from_zero(c, [say!("Centre, sideways"), say!("Centre, up")])); }
                if let Entity::Dot { p } = d.what { l.extend(from_zero(p, [say!("From zero, sideways"), say!("From zero, up")])); }
                if !l.is_empty() { out.push(section(t, true).kids(l)); }
                out.extend(parts(v, q, own, say!("Other sizes")));
                acts = vec![action(t, "helper", if d.help { say!("Make it a real line") } else { say!("Make it a construction line") }, "X", act(|a| a.flip_helper())), tool(say!("Copy at a distance"), "offset"), tool(say!("Move or copy"), "move"), tool(say!("Repeat it"), "repeat"), tool(say!("Mirror"), "mirror"), bin(say!("Delete"))];
                if d.what.is_curve() { acts.insert(0, action(t, "curvature", if s.comb { say!("Hide the curvature comb") } else { say!("Show the curvature comb") }, "", act(|a| { if let Some(s) = a.session_mut() { s.comb = !s.comb; } }))); }
                if free.is_some_and(|q| q.is_through()) && !tied { acts.insert(0, action(t, "plus", say!("Add a point here"), "", act(|a| a.add_curve_point()))); }
                if matches!(d.what, Entity::Dot { .. }) { acts.drain(0..2); }
                if tied { acts.insert(0, action(t, "takeover", say!("Let go of the original"), "", act(|a| a.untie()))); }
            }
        }
        [q @ Thing::Point(p)] => {
            let zero = *p == PointId::ORIGIN;
            out.push(title(t, Some("fix"), &spot(n, *p), says(t, if zero { say!("Zero in both directions. It never moves.") } else { state(st.loose_points.contains(p)) })));
            if !zero { let l = from_zero(*p, [say!("From zero, sideways"), say!("From zero, up")]); if !l.is_empty() { out.push(section(t, true).kids(l)); } }
            out.extend(parts(v, q, None, say!("Dimensions")));
            if let Some((c, through)) = curves::curve_of(&s.sk, *p) {
                let has = curves::spline(&s.sk, c).is_some_and(|q| q.handle(*p).is_some());
                if through { acts.push(action(t, "tangent", if has { say!("Let the direction go") } else { say!("Set the direction here") }, "", act(|a| a.flip_direction()))); }
                if let Some(q) = curves::spline(&s.sk, c).filter(|q| through && !q.is_closed() && [0, q.count() - 1].iter().any(|&i| q.pts[i] == *p)) {
                    acts.push(action(t, "curvature", if q.bend(*p).is_some() { say!("Let the bend go") } else { say!("Set the bend here") }, "", act(|a| a.flip_bend())));
                }
                if s.sk.rho(c).is_none() { acts.push(bin(say!("Take it off the curve"))); }
            } else if curves::handle_of(&s.sk, *p).is_some() { acts.push(bin(if curves::bend_of(&s.sk, *p).is_some() { say!("Let the bend go") } else { say!("Let the direction go") })); }
            let at = s.sk.point(*p);
            if corners(&s.sk).iter().any(|c| c.p == *p || s.sk.point(c.p).zip(at).is_some_and(|(a, b)| a.dist(b) < 1e-4)) { acts.push(tool(say!("Fillet this corner"), "round")); acts.push(tool(say!("Chamfer this corner"), "chamfer")); }
        }
        [Thing::Con(id)] => if let Some(c) = s.con(*id) {
            let id = *id;
            if is_size(c) {
                out.push(title(t, Some(if is_angle(&c.kind) { "angle" } else { "size" }), cap(long_name(&s.sk, n, c)), says(t, if c.driven { say!("It only measures and follows the others.") } else { say!("A size that holds.") })));
                let k = key("size name row");
                let mut e = section(t, true).kid(kv(t, say!("Now"), a.num_as(a.size_n(id), "right", How::Plain, None, if c.driven { t.ink3 } else { t.ink }))).kid(kv(t, say!("Name"), link(t, c.name.clone().map_or(say!("Give it a name"), Said::name), act(move |a| a.name_size(id, k))).id("size name row")));
                if let Some(q) = &c.name { e = e.kid(small_para(t, say!("Use {q} in any number of this sketch and of later steps."))); }
                out.push(e);
                acts.push(action(t, "measure", if c.driven { say!("Let it hold") } else { say!("Let it only measure") }, "", act(move |a| a.flip_follow(id))));
                acts.push(bin(say!("Delete")));
            } else if let Some(r) = Rule::of(&c.kind) {
                out.push(title(t, Some(r.icon()), r.holds(), says(t, members(n, c, None))));
                acts.push(bin(say!("Take it out")));
            }
        },
        [Thing::Text(id)] => out.extend(super::text::card(v, w, s, *id)),
        [Thing::Repeat(id)] => out.extend(super::many::card(v, s, *id)),
        l if l.iter().all(Thing::solid) && l.iter().any(|q| q.text().is_some()) => {
            out.push(title(t, None, &say!("{} shapes and texts", l.len()), says(t, say!("Pull them up, or cut with them."))));
        }
        l if l.iter().all(|q| q.shape().is_some()) => {
            let l: Vec<(usize, &Region)> = l.iter().filter_map(|q| { let i = s.know.shape(q.shape()?)?; Some((i, s.know.regions.list.get(i)?)) }).collect();
            let many = l.len() > 1;
            out.push(row().align(Put::Start).pads(6.0, 16.0, 10.0, 16.0).gap(11.0).maybe(l.first().map(|(i, r)| picture(t, s, *i, r).margin(-2.0, 0.0, 0.0, -2.0))).kid(col().grow(1.0).gap(1.0).kid(para(if many { say!("{} closed shapes", l.len()) } else { say!("Closed shape") }, size(20.0).weight(600), t.ink)).kid(para(say!("Pull it up, or cut with it."), body(), t.ink2))));
            let mut e = section(t, true).kid(kv(t, if many { say!("Areas together") } else { say!("Area") }, value(t, area(l.iter().map(|q| q.1.area).sum()))));
            if let [(_, r)] = &l[..] && !r.holes.is_empty() { e = e.kid(kv(t, say!("Holes"), value(t, r.holes.len().to_string()))); }
            out.push(e);
        }
        l => {
            let kind = |q: &Thing| match q { Thing::Point(_) => 'p', Thing::Ent(e) => match s.sk.entity(*e) { Some(Entity::Circle { .. }) => 'c', Some(Entity::Arc { .. }) => 'a', Some(Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_)) => 'f', Some(Entity::Dot { .. }) => 'p', _ => 'l' }, _ => ' ' };
            let (first, n) = (kind(&l[0]), l.len());
            let name = match first { _ if l.iter().any(|q| kind(q) != first) => say!("{n} things"), 'p' => say!("{n} points"), 'c' => say!("{n} circles"), 'a' => say!("{n} arcs"), 'f' => say!("{n} curves"), 'l' => say!("{n} lines"), _ => say!("{n} things") };
            out.push(title(t, None, name, says(t, say!("What should be true for them?"))));
            let mut e = section(t, true);
            let q = rule_buttons(v, s, true);
            if q.is_empty() { e = e.kid(small_para(t, say!("No constraint fits all of these at once."))); } else {
                let mut g = col().gap(4.0).margin(0.0, -6.0, 0.0, -6.0);
                let mut q = q.into_iter().peekable();
                while q.peek().is_some() { let l: Vec<El> = q.by_ref().take(3).collect(); let miss = 3 - l.len(); g = g.kid(row().align(Put::Fill).gap(4.0).kids(l.into_iter().map(|e| e.even().min_w(0.0))).kids((0..miss).map(|_| space().even()))); }
                e = e.kid(g);
            }
            out.push(e);
            if l.iter().any(|q| q.ent().is_some_and(|e| s.sk.drawn(e).is_some())) { acts = vec![action(t, "helper", say!("Construction lines"), "X", act(|a| a.flip_helper())), tool(say!("Move or copy"), "move"), tool(say!("Repeat it"), "repeat"), tool(say!("Mirror"), "mirror"), bin(say!("Delete"))]; }
            else if l.iter().all(|q| q.con().is_some()) { acts = vec![bin(say!("Delete"))]; }
        }
    }
    if !acts.is_empty() { out.push(list(t).kids(acts)); }
    out
}

// ---- left ----

pub fn left(v: &mut V<'_>, w: &Work, s: &Session) -> El {
    let (a, t) = (v.a, v.t);
    let id = s.step;
    let again = act(move |a| a.rename(Named::Step(id)));
    let name = if a.naming.as_ref().is_some_and(|n| n.what == Named::Step(id)) { row().margin(0.0, 0.0, 3.0, -7.0).kid(naming(v)) } else { line(w.part.step(id).map_or(Said::default(), |s| Said::name(s.name.clone())), size(16.0).weight(600), t.ink).id("sk name").double(again.clone()).keys() };
    let top = row().min_h(52.0).pads(6.0, 10.0, 6.0, 16.0).gap(8.0).kid(col().grow(1.0).gap(1.0).kid(name).kid(line(a.sketch_host(), small(), t.ink3))).kid(ib(t, "text", false, again).id("sk rename").tip(say!("Rename"), "", ""));

    let mut seen: HashMap<Said, u32> = HashMap::new();
    let mut once = |q: Said| { let n = seen.entry(q.clone()).or_default(); *n += 1; if *n > 1 { q.then(Said::name(n.to_string()), " ") } else { q } };
    // a size that is a parameter goes by the name of it
    let tied = |c: &Constraint| c.text.as_deref().map(str::trim).filter(|q| c.name.is_none() && w.part.params.iter().any(|p| p.id == *q)).map(|q| Said::name(q.to_string()));
    let rows: Vec<El> = sizes(&s.sk).map(|c| { let name = once(tied(c).unwrap_or_else(|| long_name(&s.sk, &s.know.names, c))); size_row(v, s, c, name, "sizes", true) }).collect();
    let mut l = section(t, true).kid(head(t, say!("Dimensions")).kid(ib_small(t, "plus", false, act(|a| a.pencil(Some("size")))).id("add size").tip(say!("Add a dimension"), "D", "")));
    l = if rows.is_empty() { l.kid(small_para(t, say!("None yet. Type while you draw, or press D and click a line."))) } else { l.kids(rows) };

    let mut g: BTreeMap<Rule, Vec<&Constraint>> = BTreeMap::new();
    for c in rules::rules(&s.sk) { if let Some(r) = Rule::of(&c.kind) { g.entry(r).or_default().push(c); } }
    let eye = (!g.is_empty()).then(|| ib_small(t, if s.marks { "eye" } else { "eyeoff" }, s.marks, act(|a| { if let Some(s) = a.session_mut() { s.marks = !s.marks; } a.dirty = true; })).id("sk marks").tip(if s.marks { say!("Show only what I point at") } else { say!("Show all on the drawing") }, "V", ""));
    let mut r = section(t, false).kid(head(t, say!("Constraints")).maybe(eye).kid(ib_small(t, "plus", false, act(|a| a.rule_menu())).id("add rule").tip(say!("Add a constraint"), "", "")));
    if g.is_empty() { r = r.kid(small_para(t, say!("Constraints come by themselves while you draw. Or pick two things."))); }
    let meant: Vec<&Thing> = s.hot.iter().chain(&s.sel).collect();
    let touched = |c: &Constraint| meant.iter().any(|q| match q { Thing::Con(id) => *id == c.id, Thing::Cons(_) | Thing::Shape(_) => false, q => touches(&s.sk, c, q) });
    for (rule, list) in g {
        let open = s.open_rule == Some(rule);
        let ids: Vec<ConId> = list.iter().map(|c| c.id).collect();
        let all = Thing::Cons(ids);
        let hot = s.hot.as_ref() == Some(&all) || list.iter().any(|c| touched(c));
        let e = wide_row(34.0).id(("rules", rule.icon())).pads(2.0, 8.0, 2.0, 8.0).click(act(move |a| { if let Some(s) = a.session_mut() { s.open_rule = if s.open_rule == Some(rule) { None } else { Some(rule) }; } a.dirty = true; }))
            .kid(icon(rule.icon(), 18.0).ink(t.ink2)).kid(line(rule.holds(), body(), t.ink).grow(1.0)).kid(text(list.len().to_string(), size(14.0).even()).ink(t.ink3)).kid(icon(if open { "down" } else { "right" }, 14.0).ink(t.ink3));
        r = r.kid(points_at(lit(e, t, hot, false), all));
        if !open { continue; }
        for c in list {
            let id = c.id;
            let q = Thing::Con(id);
            let (me, sel) = (s.hot.as_ref() == Some(&q), s.is_picked(&q));
            let e = wide_row(32.0).id(("rule in", id.number())).pads(3.0, 4.0, 3.0, 35.0).click(act(move |a| { let add = a.mods.shift; a.pick_thing(Some(Thing::Con(id)), add, None); }))
                .kid(para(members(&s.know.names, c, None), body(), t.ink2).high(1.25).grow(1.0)).kid(if me || sel { trash(t, id, say!("Take it out")) } else { space().size(26.0, 26.0) });
            r = r.kid(points_at(lit(e, t, me || touched(c), sel), q));
        }
    }
    col().id("left sketch").scroll().pads(0.0, 0.0, 16.0, 0.0).kid(top).kid(l).kid(r)
}

impl App {
    /// All the rules there are, for whoever wants to name the rule first and the things after it.
    pub fn rule_menu(&mut self) {
        let one = |r: Rule| entry(Some(r.icon()), match r { Rule::Together => say!("Join two points"), Rule::On => say!("Point on a line or circle"), Rule::Middle => say!("Point in the middle"), r => r.name() }, act(move |a| a.rule_tool(r)));
        let mut l: Vec<Entry> = [Rule::Level, Rule::Upright, Rule::Parallel, Rule::Square, Rule::Inline].map(one).into();
        l.push(divider());
        l.extend([Rule::Equal, Rule::Tangent, Rule::Bend, Rule::Same, Rule::Alike].map(one));
        l.push(divider());
        l.extend([Rule::Together, Rule::On, Rule::Middle, Rule::Fix].map(one));
        self.open_menu(To::Key(key("add rule")), Side::BelowEnd, l);
    }
}
