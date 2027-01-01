//! The page for assembly instructions: at the right the step that shows and the list of all of them, on the stage its arrows and a bar to go on.
use ecad_say::{Said, say};
use super::Asm;
use super::howto::{Page, Plan};
use super::howto_out::To;
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::marks::Plate;
use crate::view::right::{frame, title};
use app_build::art::Over;
use app_build::show::NEW;
use app_doc::howto::Did;
use app_ui::el::{Cursor, Drag, Field, Phase, Put, Side, To as At, col, draw, field, icon, row, text};
use app_ui::geom::{Color, Pt, pt, rect, rgba};
use std::rc::Rc;
use std::sync::atomic::Ordering;

/// How high a row of the list is.
const STEP: f32 = 38.0;
fn colour(i: usize) -> Color { let c = NEW[i % NEW.len()]; rgba(c[0], c[1], c[2], 1.0) }
fn dot(c: Color) -> El { draw(move |b, n| b.fill(n.r, 5.0, c)).size(10.0, 10.0).shrink(0.0) }

pub fn panel(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let Some(p) = &a.howto else { return row() };
    let foot = Some(files(t, p));
    let Some(plan) = &p.plan else {
        let n = p.done.load(Ordering::Relaxed);
        let say = if v.a.shapes_busy() > 0 { say!("Building the parts") } else if p.works() { say!("Working out what is in the way of what{}", if n > 0 { say!(", {n} done") } else { Said::default() }) } else { say!("There is no solid part to put together") };
        return frame(t, "right-howto", vec![title(t, Some("howto"), say!("Assembly instructions"), None), section(t, true).kid(check(t, Mood::Plain, say, None))], None);
    };
    let tools = plan.story().tools();
    let mut l = vec![title(t, Some("howto"), say!("Assembly instructions"), Some(para(Said::join([say!("{n} step|{n} steps", n = plan.steps()), say!("{n} part|{n} parts", n = plan.world.units.len())], ", "), body(), t.ink2)))];
    l.push(step(t, p, plan));
    if !tools.is_empty() { l.push(section(t, false).kid(head(t, say!("Tools"))).kid(para(tools.join(", "), body(), t.ink2))); }
    l.push(list(t, a, p, plan));
    if !a.doc.howto.none() { l.push(section(t, false).kid(check(t, Mood::Plain, say!("You changed this order"), Some(link(t, say!("Work it out anew"), act(|a| a.howto_anew())))))); }
    frame(t, "right-howto", l, foot)
}
/// The step that shows: what is put in, what is said about it, and what can be done with it.
fn step(t: T, p: &Page, plan: &Plan) -> El {
    let (part, s) = p.at;
    let Some(g) = p.page() else { return row() };
    let own = plan.own.get(&(g.chapter, g.step)).cloned().unwrap_or_default();
    let mut e = section(t, true).kid(head(t, &say!("Step {}", g.no)));
    for r in &g.rows {
        let c = NEW.iter().position(|c| *c == r.colour).unwrap_or(0);
        e = e.kid(row().min_h(30.0).gap(9.0).kid(dot(colour(c))).kid(line(format!("{} ×", r.count), mid(), t.ink)).kid(line(r.name.clone(), body(), t.ink).grow(1.0)).maybe(r.tool.clone().map(|q| line(q, small(), t.ink2))));
    }
    let bad = plan.trouble(part, s);
    if !bad.is_empty() {
        let who = bad.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        let more = if s > 0 { vec![chip(t, None, say!("Find a place for it"), act(move |a| a.howto_mend(part, s))).id("howto-mend")] } else { vec![] };
        e = e.kid(note(t, Mood::Bad, &if bad.len() == 1 { say!("It does not get in: {who} is in the way") } else { say!("It does not get in: {who} are in the way") }, more).margin(6.0, 0.0, 6.0, 0.0));
    }
    let said: Vec<&String> = g.words.iter().filter(|w| !w.starts_with("Careful") && **w != own.note).collect();
    if !said.is_empty() { e = e.kid(para(said.iter().map(|w| w.as_str()).collect::<Vec<_>>().join(" "), body(), t.ink2).margin(6.0, 0.0, 8.0, 0.0)); }
    e = e.kid(words(t, ("howto-title", g.no), part, s, &own.title, Said::name(g.title.clone()), |d, w| d.title = w)).kid(words(t, ("howto-note", g.no), part, s, &own.note, say!("A note, such as how tight a screw is"), |d, w| d.note = w));
    let kinds: Vec<(u64, String)> = { let st = plan.story(); g.rows.iter().map(|r| (st.key(r.put), if r.count > 1 { format!("{} × {}", r.count, r.name) } else { r.name.clone() })).collect() };
    let many: usize = g.rows.iter().map(|r| r.count).sum();
    e.kid(row().wrap().gap(6.0).margin(4.0, 0.0, 0.0, 0.0)
        .kid(chip(t, Some("view"), say!("Use this view"), act(|a| a.howto_view())).id("howto-view").tip(say!("Use this view"), "", say!("Turn the view as you like it first. The step is drawn from there, also in the files")))
        .maybe((s > 0).then(|| chip(t, Some("up"), say!("Join with the one before"), act(move |a| a.howto_join(part, s))).id("howto-join")))
        .maybe((many > 1).then(|| chip(t, Some("split"), say!("Split"), act(move |a| {
            let mut l: Vec<Entry> = if kinds.len() > 1 { kinds.iter().map(|(k, n)| { let k = *k; entry(None, say!("{n} in a step of its own"), act(move |a| a.howto_split(part, s, k))) }).collect() } else { vec![] };
            l.push(entry(None, say!("One step for each"), act(move |a| a.howto_single(part, s))));
            a.open_menu(At::Key(app_ui::el::key("howto-split")), Side::Below, l);
        })).id("howto-split"))))
}
/// A line of text that belongs to a step. It is kept when one leaves it.
fn words(t: T, id: (&'static str, usize), part: usize, s: usize, now: &str, hint: Said, set: fn(&mut Did, String)) -> El {
    let done = move |w: String| act(move |a: &mut App| { let w = w.trim().to_string(); a.howto_say(part, s, |d| set(d, w.clone())); });
    let f = field(Field { text: now.into(), hint, ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: None, enter: Some(Rc::new(done)), leave: Some(Rc::new(done)), cancel: Some(act(|a| a.focus = None)) }).h(32.0).grow(1.0);
    row().h(34.0).pad(9.0, 0.0).margin(0.0, 0.0, 6.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).kid(f.id(id))
}
fn list(t: T, a: &Asm, p: &Page, plan: &Plan) -> El {
    let mut e = col().pads(6.0, 8.0, 12.0, 8.0).line_top(t.line2).kid(head(t, say!("All steps")).pad(8.0, 0.0));
    if plan.steps() > 1 && a.doc.howto.none() { e = e.kid(para(say!("Drag a step to another place to change the order."), small(), t.ink3).margin(0.0, 8.0, 4.0, 8.0)); }
    let many = plan.parts.len() > 1;
    for (i, q) in plan.parts.iter().enumerate() {
        if many {
            let last = i + 1 == plan.parts.len();
            e = e.kid(row().min_h(32.0).pad(8.0, 0.0).gap(7.0).kid(icon(if last { "asm" } else { "group" }, 17.0).ink(t.ink2)).kid(line(if last { say!("All together") } else { Said::name(q.name.clone()) }, small().weight(600), t.ink2).grow(1.0)).maybe((q.times > 1).then(|| text(say!("{} of them", q.times), small()).ink(t.ink3))));
        }
        let n = q.pages.len();
        for (s, g) in q.pages.iter().enumerate() {
            let on = p.at == (i, s);
            let bad = !plan.trouble(i, s).is_empty();
            let held = p.drag.filter(|d| d.0 == i);
            let mut r = row().id(("howto-step", (i * 100_000 + s) as u64)).min_h(STEP).h(STEP).pads(0.0, 8.0, 0.0, 8.0).gap(9.0).round(R2).cursor(Cursor::Hand)
                .kid(row().w(24.0).shrink(0.0).justify(Put::End).kid(text(g.no.to_string(), body().even()).ink(if on { t.blue_ink } else { t.ink3 })))
                .kid(line(g.title.clone(), if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink }).grow(1.0))
                .maybe(bad.then(|| icon("warn", 16.0).ink(t.red).tip(say!("Something is in its way here"), "", "")))
                .kid(row().gap(3.0).shrink(0.0).kids(g.rows.iter().take(3).map(|r| dot(colour(NEW.iter().position(|c| *c == r.colour).unwrap_or(0))))))
                .click(act(move |a| a.howto_go((i, s), false))).drag(move |d| Some(act(move |a| a.howto_drag(i, s, n, d))));
            if held.is_some_and(|d| d.1 == s) { r = r.alpha(0.45); }
            // a line where it would go
            let mark = held.filter(|d| d.2 == s && d.2 != d.1).map(|d| d.2 < d.1);
            let r = if on { r.fill(t.blue_soft) } else { r.hover(t.hover) };
            let bar = || row().h(3.0).round(1.5).fill(t.blue).margin(-1.5, 8.0, -1.5, 8.0);
            if mark == Some(true) { e = e.kid(bar()); }
            e = e.kid(r);
            if mark == Some(false) { e = e.kid(bar()); }
        }
    }
    e
}
fn files(t: T, p: &Page) -> El {
    if let Some(s) = &p.saving {
        let f = s.share();
        return col().gap(8.0).kid(row().gap(8.0).kid(line(Said::join([s.to.name(), Said::measure(format!("{} %", (f * 100.0) as u32))], ", "), body(), t.ink2).grow(1.0)).kid(link(t, say!("Stop"), act(|a| a.howto_stop()))))
            .kid(draw(move |b, n| { let y = n.r.mid().y; b.fill(rect(n.r.x, y - 1.5, n.r.w, 3.0), 1.5, t.line); b.fill(rect(n.r.x, y - 1.5, n.r.w * f, 3.0), 1.5, t.blue); }).h(8.0));
    }
    let ok = p.plan.is_some() && !p.works();
    let one = |ic: &'static str, name: Said, look: Look, to: To, say: Said| off(btn(t, Some(ic), match to { To::Pdf => name.clone(), To::Film => say!("Film"), To::Html => say!("Browser") }, look, act(move |a| a.howto_save(to))).id(("howto-save", to.end())).even().tip(name, "", say), !ok);
    col().gap(8.0)
        .kid(row().kid(one("drawing", say!("Save as PDF"), Look::Main, To::Pdf, say!("One page for each step, to print"))))
        .kid(row().gap(8.0).kid(one("play", say!("Save as film"), Look::Plain, To::Film, say!("Every part goes in by itself, as MP4"))).kid(one("computer", say!("Save for the browser"), Look::Plain, To::Html, say!("One file for a phone or a tablet at the bench. Steps can be ticked off"))))
        .kid(switch(t, say!("With the film in it"), p.with_film, act(|a| { if let Some(p) = a.howto_mut() { p.with_film = !p.with_film; } a.dirty = true; })).id("howto-with-film"))
}

/// Arrows from the new parts to where they go.
pub fn overlay(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    let Some(p) = w.asm.as_ref().and_then(|q| q.howto.as_ref()) else { return };
    if p.time > 0.0 || w.flight.is_some() { return; }
    let (Some(plan), Some(sc)) = (&p.plan, p.scene()) else { return };
    let e = w.eye();
    let mm = 2.0 * w.scene.cam.h / f64::from(w.room.h).max(1.0);
    let at = |q: kern_math::Vec3| { let s = w.seen_at(q); [f64::from(s.x), f64::from(s.y)] };
    let to = |q: [f64; 2]| -> Pt { pt(q[0] as f32, q[1] as f32) };
    for o in plan.story().arrows_on(sc, e.z, mm, 0.62, &at) {
        match o {
            Over::Line(a, b, _, _, dash) => plate.line(vec![to(a), to(b)], 1.75, t.blue, dash),
            Over::Shape(l, ..) => plate.inks.push(crate::view::marks::Ink::Fill(l.into_iter().map(to).collect(), t.ink, t.case)),
        }
    }
}
/// The bar at the foot of the stage: where one is, and on to the next.
pub fn bar(v: &V<'_>, p: &Page) -> Option<El> {
    let t = v.t;
    let g = p.page()?;
    let n = p.plan.as_ref()?.steps();
    let plays = p.play.is_some();
    Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(46.0).pad(10.0, 0.0).gap(6.0).round(R3).floats(t).solid()
        .kid(off(ib(t, "left", false, act(|a| a.howto_next(-1))).id("howto-back").tip(say!("The step before"), say!("Left"), ""), g.no == 1))
        .kid(ib(t, if plays { "pause" } else { "play" }, false, act(|a| a.howto_play(true))).id("howto-play").tip(if plays { say!("Stop here") } else { say!("Watch it go together") }, say!("Space"), ""))
        .kid(off(ib(t, "right", false, act(|a| a.howto_next(1))).id("howto-on").tip(say!("The next step"), say!("Right"), ""), g.no == n))
        .kid(row().pads(0.0, 8.0, 0.0, 6.0).gap(10.0).kid(text(say!("Step {} of {n}", g.no), mid().even()).ink(t.ink)).kid(line(g.title.clone(), body(), t.ink2).max_w(320.0)))
        .kid(btn(t, None, say!("Close"), Look::Quiet, act(|a| { a.close_howto(); })))))
}
pub fn hint(p: &Page) -> Said { if p.play.is_some() { say!("**Space** stops it, **Esc** leaves") } else { say!("**Right** goes on, **Space** plays it, **click** a part to see its step, **Esc** leaves") } }

impl App {
    fn howto_drag(&mut self, part: usize, s: usize, n: usize, d: Drag) {
        let Some(p) = self.howto_mut() else { return };
        match d.phase {
            Phase::Start => p.drag = Some((part, s, s)),
            Phase::Move => { let by = ((d.at.y - d.r.mid().y) / STEP).round() as isize; p.drag = Some((part, s, s.saturating_add_signed(by).min(n - 1))); }
            Phase::End => if let Some((part, from, to)) = p.drag.take() && from != to { self.howto_shift(part, from, to); },
            Phase::Stop => p.drag = None,
        }
        self.dirty = true;
    }
    pub fn howto_escape(&mut self) -> bool { if self.howto().is_some_and(|p| p.play.is_some()) { if let Some(p) = self.howto_mut() { p.play = None; } self.dirty = true; return true; } self.close_howto() }
}
