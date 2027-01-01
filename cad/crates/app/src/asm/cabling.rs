//! What the window says about cables: the panel of one, the panel while one is put in, their rows in the list, and what stands on the stage.
use super::cables::{Handle, icon as sign_of, say};
use super::nums::{ANum, CNum};
use super::{Asm, On};
use crate::app::*;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::left::naming;
use crate::view::marks::{Ink, Plate};
use crate::view::right::{frame, go, title};
use crate::view::stage::tag;
use app_cable::plan::across;
use app_doc::cables::{COLORS, Sort, Wire, looks, next_color};
use app_ui::el::{Cursor, Put, Side, To, col, icon, key, row, text};
use app_ui::geom::{Color, pt};

fn dot(c: [u8; 3]) -> Color { Color([f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0]) }
fn kinds(t: T, now: &Sort, does: impl Fn(Sort) -> Act) -> El { seg_words(t, "cable-sort", Sort::ALL.into_iter().map(|s| (None, s.name().to_string(), s == *now, does(s))).collect()) }

/// The panel while one is put in.
pub fn making(v: &V<'_>, a: &Asm) -> Option<El> {
    let t = v.t;
    let m = a.cables.making.as_ref()?;
    let step = |n: usize, now: bool, done: bool, name: &str, say: String| row().align(Put::Start).gap(11.0).pad(0.0, 8.0).kid(row().size(24.0, 24.0).round(12.0).justify(Put::Center).fill(if now { t.blue } else { t.well }).kid(if done { icon("check", 16.0).ink(t.green) } else { text(n.to_string(), mid()).ink(if now { t.main_ink } else { t.ink2 }) })).kid(col().grow(1.0).kid(line(name, mid(), t.ink)).kid(para(say, small(), t.ink3)));
    let hot = |on: bool| m.hot.as_ref().filter(|_| on).map(|s| a.stop_name(s));
    let what = match m.sort { Sort::Cable => "Wires in one jacket", Sort::Bundle => "Single wires that run side by side", Sort::Hose => "It bends, and something flows in it", Sort::Pipe => "Straight pieces with bends or elbows" };
    let (one, two) = (m.first.as_ref().map(|s| a.stop_name(s)), m.first.is_some());
    Some(frame(t, "cable-making", vec![title(t, Some(sign_of(&m.sort)), "Cable or pipe", Some(para("Click where it begins and where it ends. It finds its way by itself", body(), t.ink2))),
        section(t, true).kid(kinds(t, &m.sort, |s| act(move |a: &mut App| a.cable_sort(s.clone())))).kid(para(what, small(), t.ink3).margin(6.0, 0.0, 6.0, 0.0))
            .kid(step(1, !two, two, "Where it begins", one.or(hot(!two)).unwrap_or_else(|| "A plug, a hole, or any face".into())))
            .kid(step(2, two, false, "Where it ends", hot(two).unwrap_or_else(|| "The same on another part, or on the same one".into())))],
        Some(row().kid(btn(t, None, "Cancel", Look::Plain, act(|a| { a.asm_escape(); })).even()))))
}

fn wrongs(t: T, a: &Asm, k: u32, mut e: El) -> El {
    let Some(run) = a.cables.runs.get(&k) else { return e };
    for (i, w) in run.wrong.iter().enumerate() {
        e = e.kid(check(t, if w.bad() { Mood::Bad } else { Mood::Warn }, say(a, k, w), Some(link(t, "Show", act(move |a| a.cable_show(k, i))))));
    }
    e
}
/// Lines for the checks of the whole assembly.
pub fn checks(t: T, a: &Asm, mut e: El) -> El {
    if a.doc.cables.is_empty() { return e; }
    let (mut bad, mut open) = (0, false);
    for (k, c) in &a.doc.cables {
        let k = *k;
        if a.cables.lost.contains(&k) { e = e.kid(check(t, Mood::Warn, format!("{} lost a face it was on", c.name), Some(link(t, "Show", act(move |a| a.asm_pick(Some(On::Cable(k)), false)))))); }
        match a.cables.runs.get(&k) {
            None => open = true,
            Some(r) => if let Some(w) = r.wrong.first() { bad += 1; e = e.kid(check(t, if w.bad() { Mood::Bad } else { Mood::Warn }, format!("{}: {}", c.name, low(&say(a, k, w))), Some(link(t, "Show", act(move |a| a.cable_show(k, 0)))))); }
        }
    }
    if open || a.cables.waits() { e.kid(check(t, Mood::Plain, "The cables find their way", None)) } else if bad == 0 { e.kid(check(t, Mood::Good, if a.doc.cables.len() == 1 { "The cable is neither too short nor caught" } else { "No cable is too short or caught" }, None)) } else { e }
}
fn low(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect()) }

/// The panel of one that is picked.
pub fn panel(v: &mut V<'_>, a: &Asm, k: u32) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(c) = a.doc.cables.get(&k) else { return (vec![], None) };
    let run = a.cables.runs.get(&k);
    let n = |q: CNum| app.anum(ANum::Cable(k, q), "panel");
    let ends = match (c.stops.first(), c.stops.last()) { (Some(x), Some(y)) => format!("{} to {}", a.stop_name(x), a.stop_name(y)), _ => String::new() };
    let mut l = vec![title(t, Some(sign_of(&c.sort)), &c.name, Some(para(ends, body(), t.ink2)))];

    let auto = c.long.is_none();
    let mut e = section(t, true);
    let mm = |v: f64| format!("{} mm", fmt(v, 1));
    e = match (run, auto) {
        (None, _) => e.kid(check(t, Mood::Plain, "It finds its way", None)),
        (Some(r), true) if !r.found() => e.kid(row().min_h(38.0).justify(Put::Between).kid(line("Length", mid(), t.ink)).kid(text("not known", mid()).ink(t.ink3).id("cable-length"))),
        (Some(r), true) => e.kid(row().min_h(38.0).justify(Put::Between).kid(line("Length", mid(), t.ink)).kid(text(mm(r.length), size(20.0).weight(600).even()).ink(t.ink).id("cable-length"))),
        (Some(_), false) => e.kid(row().min_h(38.0).justify(Put::Between).kid(line("Length", mid(), t.ink)).kid(app.num(super::nums::n(ANum::Cable(k, CNum::Long)), "big", crate::num::How::Big))),
    };
    if let Some(r) = run {
        // what it is bent to is wrong at any length: then the shortest one that keeps the bend says nothing
        let bent = r.wrong.iter().any(|w| w.bad() && !matches!(w.what, app_cable::plan::Trouble::Short(_)));
        let why = if !r.found() { "Only shown from point to point, as it finds no way".to_string() } else if c.sort == Sort::Pipe { "Along its middle, bends and all".to_string() } else if bent && !auto { "You chose it".to_string() } else if bent { "The best there is, but something is wrong at every length".to_string() } else if !auto { format!("You chose it. It needs {} at least", mm(r.least)) } else if r.moves() { let j: Vec<String> = r.travel.ways.iter().filter(|w| w.pulls).map(|w| w.name.clone()).collect(); format!("Enough for every position of {}. The shortest that reaches is {}", j.join(", "), mm(r.least)) } else { "As short as it goes with its bends".into() };
        e = e.kid(para(why, small(), t.ink3).margin(0.0, 0.0, 6.0, 0.0));
        let long = r.length.ceil();
        if c.sort != Sort::Pipe { e = e.kid(switch(t, "Fixed length", !auto, act(move |a| a.cable_edit(k, |c| c.long = if c.long.is_some() { None } else { Some(long) }))).id("cable-fixed")); }
    }
    l.push(e);

    let mut e = section(t, false).kid(head(t, "Checks"));
    if a.cables.lost.contains(&k) { e = e.kid(check(t, Mood::Warn, "A face it was on is not there any more. It stays where it was", None)); }
    e = wrongs(t, a, k, e);
    if let Some(r) = run {
        if r.wrong.is_empty() {
            let moves = r.travel.ways.iter().map(|w| w.name.clone()).collect::<Vec<_>>();
            e = e.kid(check(t, Mood::Good, if moves.is_empty() { "It fits".into() } else { format!("Neither too short nor caught, in {} positions of {}", r.travel.moves.spots.len(), moves.join(", ")) }, None));
        }
        for w in r.travel.ways.iter().filter(|w| w.open) {
            let id = w.val.joint;
            let u = if w.unit == app_doc::app_joint::Unit::Degrees { "°" } else { " mm" };
            e = e.kid(check(t, Mood::Plain, format!("{} has no limits. It was tried from {}{u} to {}{u}, until something touches", w.name, fmt(w.lo, 0), fmt(w.hi, 0)), Some(link(t, "Set limits", act(move |a| a.asm_pick(Some(On::Joint(id)), false))))));
        }
        if r.wrong.is_empty() && c.bend.is_none() && r.usual > 1.05 * r.allowed { e = e.kid(check(t, Mood::Warn, format!("There is only room for R {}. R {} is usual{}, so it wears sooner", fmt(r.allowed, 1), fmt(r.usual, 1), if r.moves() { " where it moves" } else { "" }), None)); }
        if r.bend.is_finite() { e = e.kid(kv(t, "Tightest bend", value(t, format!("R {}", fmt(r.bend, 1))))); }
    }
    l.push(e);

    let moves = run.is_some_and(|r| r.travel.ways.iter().any(|w| w.pulls));
    let usual = run.map_or_else(|| app_cable::plan::usual(c, moves), |r| r.allowed);
    let as_usual = run.is_none_or(|r| r.usual <= 1.05 * r.allowed);
    let mut e = section(t, false).kid(head(t, "What it is")).kid(kinds(t, &c.sort, |s| act(move |a: &mut App| { a.cable_becomes(k, s.clone()); }))).kid(row().h(6.0));
    let thick = if c.d.is_some() { n(CNum::D) } else { let d = across(c); link(t, &mm(d), act(move |a| a.cable_edit(k, move |c| c.d = Some(d)))) };
    e = e.kid(kv(t, "Thickness", thick).tip("Thickness", "", "From outside. A cable with wires in it is as thick as they make it, until you say it"));
    if !c.sort.wired() { e = e.kid(kv(t, "Wall", n(CNum::Wall))); }
    let bend = if c.bend.is_some() { n(CNum::Bend) } else { link(t, &format!("R {}, {}", fmt(usual, 1), if as_usual { "usual" } else { "what fits" }), act(move |a| a.cable_edit(k, move |c| c.bend = Some(usual)))) };
    e = e.kid(kv(t, "Smallest bend", bend).tip("Smallest bend", "", "The radius of its middle. The usual one is a rule of thumb for its kind and thickness, larger where it moves. The data sheet knows better"));
    e = e.kid(kv(t, "Distance to parts", n(CNum::Gap)));
    if c.sort == Sort::Pipe { let on = c.elbows; e = e.kid(switch(t, "With elbows", on, act(move |a| a.cable_edit(k, |c| c.elbows = !c.elbows)))); }
    e = e.kid(kv(t, "More for the plugs", n(CNum::Spare)).tip("More for the plugs", "", "So much more is cut off, for both ends together. It counts in the parts list and on the drawing"));
    l.push(e);

    if c.sort.wired() { l.push(wires(v, a, k)); }

    // the points it is held by
    let mut e = section(t, false).kid(head(t, "Held at"));
    let many = c.stops.len();
    for (i, s) in c.stops.iter().enumerate() {
        let id = s.id;
        let on = a.cables.point == Some(id);
        let name = if i == 0 || i + 1 == many { a.stop_name(s) } else { format!("Point on {}", a.stop_name(s)) };
        let mut r = row().id(("cable-stop", id)).min_h(32.0).pads(0.0, 2.0, 0.0, 6.0).gap(8.0).round(R2).cursor(Cursor::Hand).click(act(move |a| { if let Some(q) = a.asm_mut() { q.cables.point = Some(id); } a.dirty = true; }))
            .kid(icon(if s.tie.is_some() { "branch" } else if i == 0 || i + 1 == many { "plug" } else { "pin" }, 17.0).ink(t.ink2)).kid(line(name, body(), if on { t.blue_ink } else { t.ink }).grow(1.0));
        if i > 0 && i + 1 < many { r = r.kid(ib_small(t, "close", false, act(move |a| a.cable_drop_point(k, id))).tip("Let go of it here", "Del", "")); }
        e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    if let Some(s) = a.cables.point.and_then(|p| c.stop(p)) {
        let id = s.id;
        for (q, name) in [(CNum::X(id), "X"), (CNum::Y(id), "Y"), (CNum::Z(id), "Z")] { e = e.kid(kv(t, name, n(q))); }
        if !c.is_end(id) && c.sort != Sort::Pipe { e = e.kid(btn(t, Some("branch"), "Branch off here", Look::Plain, act(move |a| a.cable_branch(k, id))).margin(6.0, 0.0, 0.0, 0.0)); }
    } else if c.sort != Sort::Pipe || many < 4 { e = e.kid(para("Pull it anywhere, and it is held there. Let the point lie on a part, and it goes along with that.", small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    // a point somebody took comes to the top, with what can be done there
    if a.cables.point.is_some_and(|p| c.stop(p).is_some()) { l.insert(3.min(l.len()), e); } else { l.push(e); }

    if let Some(b) = run.and_then(|r| r.bends()) && !b.bends.is_empty() {
        let mut e = section(t, false).kid(head(t, if c.elbows { "Pieces and elbows" } else { "How to bend it" }));
        for (i, q) in b.bends.iter().enumerate() { e = e.kid(kv(t, format!("{}  straight {}", i + 1, fmt(q.straight, 1)), value(t, format!("turn {}°, bend {}°", fmt(q.turn, 1), fmt(q.angle, 1))))); }
        l.push(e.kid(kv(t, "Last piece", value(t, fmt(b.last, 1)))));
    }
    let foot = row().kid(crate::kit::off(btn(t, Some("drawing"), "Laid flat", Look::Plain, act(move |a| a.cable_flat(Some(k)))), !run.is_some_and(|r| r.found())).id("cable-flat").tip("Laid flat", "", "A drawing for the bench: lengths, wires and where they go, as PDF or DXF").even()).kid(btn(t, Some("trash"), "Delete", Look::Plain, act(|a| { if let Some(q) = a.asm_mut() { q.cables.point = None; } a.cable_delete(); })).even()).gap(8.0);
    (l, Some(foot))
}

fn wires(v: &V<'_>, a: &Asm, k: u32) -> El {
    let (t, app) = (v.t, v.a);
    let Some(c) = a.doc.cables.get(&k) else { return row() };
    let mut e = section(t, false).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 0.0).kid(line("Wires", size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "plus", false, act(move |a| a.cable_edit(k, |c| { let w = c.wires.last().cloned().unwrap_or_default(); let color = next_color(&c.wires).to_string(); c.wires.push(Wire { name: format!("{}", c.wires.len() + 1), color, mm2: w.mm2, ..Wire::default() }); }))).id("add-wire").tip("One more wire", "", "")));
    if c.wires.is_empty() { return e.kid(para("Nobody has said yet what is in it. With its wires it knows how thick it is, and the drawing shows which goes where.", small(), t.ink3)); }
    for (i, w) in c.wires.iter().enumerate() {
        let menu = act(move |a: &mut App| {
            let now = a.asm().and_then(|a| a.doc.cables.get(&k)).and_then(|c| c.wires.get(i)).map(|w| w.color.clone()).unwrap_or_default();
            let l = COLORS.iter().map(|q| entry(None, crate::about::up(q.1), act(move |a| a.cable_edit(k, |c| if let Some(w) = c.wires.get_mut(i) { w.color = q.0.into(); }))).swatch(dot(q.2)).value(q.0).on(now == q.0)).collect();
            a.open_menu(To::Key(key(("wire", i))), Side::BelowEnd, l);
        });
        let ends = match (w.from.is_empty(), w.to.is_empty()) { (true, true) => String::new(), _ => format!("{} to {}", w.from, w.to) };
        let name = if matches!(app.naming.as_ref().map(|n| &n.what), Some(Named::Wire(q, j)) if *q == k && *j == i) { naming(v) } else { line(w.name.clone(), body(), t.ink).grow(1.0) };
        e = e.kid(row().id(("wire-row", i)).min_h(32.0).gap(8.0).round(R2).hover(t.hover).double(act(move |a| a.rename(Named::Wire(k, i)))).tip(if ends.is_empty() { "Double-click gives it a name" } else { &ends }, "", "")
            .kid(row().id(("wire", i)).size(20.0, 20.0).round(10.0).fill(dot(looks(&w.color))).rim(1.0, t.line).cursor(Cursor::Hand).click(menu).tip("Colour", "", &w.color)).kid(name).kid(app.anum(ANum::Cable(k, CNum::Mm2(i as u16)), "panel")).kid(line("mm²", small(), t.ink3))
            .kid(ib_small(t, "close", false, act(move |a| a.cable_edit(k, |c| { c.wires.remove(i); }))).tip("Take it out", "", "")));
    }
    e
}

/// The rows of all cables in the list at the left.
pub fn list(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 8.0).kid(line("Cables and pipes", size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "plus", a.cables.making.is_some(), act(|a| a.cable_start(Sort::Cable))).id("add-cable").tip("Cable or pipe", "", "Click where it begins, then where it ends")));
    for (k, c) in &a.doc.cables {
        let k = *k;
        let (on, hot) = (a.sel.contains(&On::Cable(k)), a.hot == Some(On::Cable(k)));
        let run = a.cables.runs.get(&k);
        let ink = if on { t.blue_ink } else if c.hide { t.ink3 } else { t.ink };
        let name = if matches!(v.a.naming.as_ref().map(|n| &n.what), Some(Named::Cable(q)) if *q == k) { naming(v) } else { text(c.name.clone(), if on { bold() } else { body() }).ink(ink).grow(1.0) };
        let mut r = row().id(("cable", k)).min_h(32.0).pads(0.0, 5.0, 0.0, 8.0).gap(7.0).round(R2).cursor(Cursor::Hand).kid(row().size(22.0, 22.0).justify(Put::Center).kid(icon(sign_of(&c.sort), 18.0).ink(if c.hide { t.ink3 } else { t.ink2 }))).kid(name);
        if let Some(q) = run { if q.wrong.iter().any(|w| w.bad()) || a.cables.lost.contains(&k) { r = r.kid(row().size(8.0, 8.0).round(4.0).fill(t.orange).tip("Something is wrong with it", "", "")); } r = r.kid(text(if q.found() { format!("{} mm", fmt(q.length, 0)) } else { "no way".into() }, small().even()).ink(t.ink3)); }
        r = r.kid(ib_small(t, if c.hide { "eyeoff" } else { "eye" }, false, act(move |a| a.cable_edit(k, |c| c.hide = !c.hide))).alpha(if c.hide || on || hot { 1.0 } else { 0.35 }).tip(if c.hide { "Show" } else { "Hide" }, "V", ""))
            .click(act(move |a| a.asm_pick(Some(On::Cable(k)), false))).double(act(move |a| a.rename(Named::Cable(k)))).menu(act(move |a| a.cable_menu(k))).enter(act(move |a| a.asm_point(Some(On::Cable(k))))).leave(act(|a| a.asm_point(None)));
        e = e.kid(if on { r.fill(t.blue_soft) } else if hot { r.fill(t.hover) } else { r.hover(t.hover) });
    }
    e
}

/// What stands on the stage. True if nothing else should.
pub fn overlay(v: &mut V<'_>, plate: &mut Plate) -> bool {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return false };
    let Some(q) = &w.asm else { return false };
    if let Some(m) = &q.cables.making {
        let size = w.scene.bounds().size().norm().max(1.0);
        let mut put = |s: &app_doc::cables::Stop, c: Color| { let p = q.stop_at(s); let z = s.w().map(|z| q.doc.mech.world(app_doc::app_joint::CompId::new(s.on)).transform().direction(z)); if let Some(z) = z { plate.line(vec![w.seen_at(p), w.seen_at(p + z * (size * 0.05))], 2.5, c, false); } plate.inks.push(Ink::Dot(w.seen_at(p), 5.5, c)); };
        if let Some(s) = &m.first { put(s, t.blue); }
        if let Some(s) = &m.hot { put(s, t.orange); }
        if let (Some(x), Some(y)) = (&m.first, &m.hot) { plate.line(vec![w.seen_at(q.stop_at(x)), w.seen_at(q.stop_at(y))], 1.25, t.orange, true); }
        if let Some(s) = &m.hot { tag(v, plate, a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0), &q.stop_name(s)); }
        return true;
    }
    let Some(k) = q.cable() else { return false };
    let Some(c) = q.doc.cables.get(&k).filter(|c| !c.hide && q.apart <= 0.0) else { return true };
    if q.cables.hand.is_none_or(|h| !h.moved) { for (i, p) in w.middles() { let hot = q.cables.hot == Some(Handle::Between(i)); plate.inks.push(Ink::Dot(w.seen_at(p), if hot { 7.0 } else { 5.0 }, t.field)); plate.inks.push(Ink::Dot(w.seen_at(p), if hot { 5.0 } else { 3.5 }, t.teal)); } }
    for s in &c.stops {
        let (p, on) = (w.seen_at(q.stop_at(s)), q.cables.point == Some(s.id) || q.cables.hot == Some(Handle::Stop(s.id)));
        plate.inks.push(Ink::Dot(p, if on { 8.5 } else { 7.0 }, t.field));
        plate.inks.push(Ink::Dot(p, if on { 6.5 } else { 5.0 }, t.blue));
    }
    if let Some(r) = q.cables.runs.get(&k) {
        let by = a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0);
        if q.cables.hand.is_some_and(|h| h.moved) { tag(v, plate, by, &format!("{} mm long", fmt(r.length, 1))); }
        else if matches!(q.cables.hot, Some(Handle::Between(_))) { tag(v, plate, by, "Pull it to hold it here"); }
    }
    true
}
pub fn hint(a: &Asm) -> Option<String> {
    if let Some(m) = &a.cables.making { return Some(if m.first.is_none() { "**Click** a plug, a hole or a face where it begins, **Alt** takes the very spot, **Esc** to leave".into() } else { "**Click** where it ends, **Alt** takes the very spot, **Esc** to leave".into() }); }
    a.cable().map(|_| "**Pull** it anywhere to lead it along there, **Alt** lets the point hang in the air, **Del** takes a point or the cable away".into())
}
/// For the list of what to go on with.
pub fn offer(t: T, a: &Asm) -> El {
    let own = go(t, "cable", "Cable or pipe", "Click both ends, and it finds its way", "", act(|a| a.cable_start(Sort::Cable))).id("go-cable");
    if a.cables.looms.file.is_none() { return own; }
    col().kid(own).kid(go(t, "bundle", "Cables from the board app", "Which plug goes where is known there already", "", act(|a| a.bring_looms())).id("go-looms"))
}

impl App {
    pub fn cable_menu(&mut self, k: u32) {
        self.asm_pick(Some(On::Cable(k)), false);
        let hide = self.asm().and_then(|a| a.doc.cables.get(&k)).is_some_and(|c| c.hide);
        let l = vec![entry(Some("text"), "Rename", act(move |a| a.rename(Named::Cable(k)))).key("F2"), entry(Some(if hide { "eye" } else { "eyeoff" }), if hide { "Show" } else { "Hide" }, act(move |a| a.cable_edit(k, |c| c.hide = !c.hide))).key("V"), divider(), entry(Some("trash"), "Delete", act(|a| { if let Some(q) = a.asm_mut() { q.cables.point = None; } a.cable_delete(); })).key("Del")];
        let at = self.pointer;
        self.menu_at(at, l);
    }
    /// Another one begins where this one is held. Its other end is clicked next.
    pub fn cable_branch(&mut self, k: u32, id: u32) {
        let Some(c) = self.asm().and_then(|a| a.doc.cables.get(&k)) else { return };
        let Some(s) = c.stop(id).cloned() else { return };
        let sort = c.sort.clone();
        let name = c.name.clone();
        self.cable_start(sort);
        if let Some(m) = self.asm_mut().and_then(|a| a.cables.making.as_mut()) { m.first = Some(app_doc::cables::Stop { id: 1, way: None, up: None, tie: Some((k, id)), name: format!("Branch of {name}"), grip: Default::default(), ..s }); }
    }
}
