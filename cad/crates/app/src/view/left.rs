//! The steps of the part, and below them its bodies, parameters and planes.
use ecad_say::{Said, say};
use super::V;
use crate::about;
use crate::app::*;
use crate::kit::*;
use crate::num::{How, N, param};
use crate::sight::Goal;
use crate::theme::*;
use crate::work::{Sel, Work, dot_of};
use app_doc::steps::{Does, Fit, On};
use app_doc::{At, Step};
use app_engine::Is;
use app_ui::el::{Cursor, Drag, Field, Phase, Put, col, draw, field, icon, row, text};
use app_ui::geom::{Color, Pt, pt, rect};
use std::collections::HashSet;
use std::rc::Rc;

/// A step that is dragged to another place.
#[derive(Clone, Debug)]
pub struct StepDrag { pub id: u32, from: usize, pub to: usize, why: Option<Said>, first: usize, now: usize }

const ROW: f32 = 32.0;

pub fn panel(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    if let Some(s) = &w.sketch { return crate::sketch::panel::left(v, w, s); }
    if let Some(p) = a.page() { return if p.script { super::script::films(v, w) } else { super::picture::left(v) }; }
    if a.paper().is_some() { return super::paper::left(v); }
    if a.test().is_some() { return super::trial::left(v); }
    if a.cloths().is_some() { return super::cloth::left(v); }
    if a.makes().is_some() { return super::make::left(v); }
    if a.prints().is_some() { return super::print::left(v); }
    if a.mills().is_some() { return super::mill::left(v); }
    if a.nests().is_some() { return super::nest::left(v); }
    if a.differs().is_some() { return super::differ::left(v); }
    if let Some(q) = &w.asm { return crate::asm::left::panel(v, q); }
    if a.script { return super::script::panel(v, w); }
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    e = e.kid(row().min_h(40.0).pads(6.0, 10.0, 6.0, 16.0).gap(2.0).kid(line(say!("Steps"), size(16.0).weight(600), t.ink).grow(1.0))
        .kid(play(v, w)).kid(flip(v)));
    if w.part.steps.is_empty() { e = e.kid(para(say!("Every tool you use becomes a step here. You can change any of them later."), body(), t.ink3).margin(2.0, 16.0, 12.0, 16.0)); }
    else { e = e.kid(steps(v, w)); }
    if w.shown.len() > 1 { e = e.kid(bodies(v, w)); }
    if !w.part.steps.is_empty() || !w.part.params.is_empty() { e = e.kid(params(v, w)); }
    e.kid(planes(v, w))
}

/// Shows how the part came to be, step by step.
pub fn play(v: &V<'_>, w: &Work) -> El {
    if w.part.steps.is_empty() { return row(); }
    let on = w.film.is_some();
    off(ib_small(v.t, if on { "halt" } else { "play" }, false, act(|a| a.play(2600.0))).tip(if on { say!("Stop") } else { say!("Watch it being built") }, "", ""), !on && !w.can_play())
}
/// From the list of steps to the script and back.
pub fn flip(v: &V<'_>) -> El {
    let on = v.a.script;
    ib_small(v.t, "script", on, act(move |a| if on { a.script = false; a.sized(); } else { a.show_script(true); })).id("flip").tip(if on { say!("Back to the list") } else { say!("Show it as a script") }, "", if on { Said::default() } else { say!("The same steps as text. Both stay in step.") })
}

/// The field a name is typed into, wherever that is.
pub fn naming(v: &V<'_>) -> El {
    let t = v.t;
    let Some(n) = &v.a.naming else { return row() };
    field(Field { text: n.first.clone(), hint: Said::default(), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(Rc::new(|s| act(move |a| { if let Some(n) = &mut a.naming { n.now = s.clone(); } a.still = true; }))), enter: Some(Rc::new(|s| act(move |a| a.named_by_enter(s.clone())))), leave: Some(Rc::new(|s| act(move |a| { let new = a.naming.as_ref().is_some_and(|n| n.what == Named::Project(None)); a.named(!new, Some(s.clone())); }))), cancel: Some(act(|a| a.named(false, None))) })
        .id("naming").named(say!("Name")).h(26.0).pad(7.0, 0.0).round(R1).fill(t.field).ring(1.5, t.blue).grow(1.0)
}

fn steps(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let n = w.part.steps.len();
    let mut e = col().pad(8.0, 0.0);
    let picked: HashSet<u32> = w.sel.iter().filter_map(|p| if let Sel::Step(id) = p.what { Some(id) } else { None }).collect();
    // what is picked on the part shines a little at the step it comes from
    let from: HashSet<u32> = w.sel.iter().filter(|p| !matches!(p.what, Sel::Step(_))).filter_map(|p| w.made_by(&p.what)).collect();
    let own = w.tool.as_ref().and_then(|t| t.step).or(w.sketch.as_ref().map(|s| s.step)).or(w.form.as_ref().map(|s| s.step));
    let now = w.part.now.min(n);
    for (i, s) in w.part.steps.iter().enumerate() {
        if i == now { e = e.kid(now_bar(t, now, n)); }
        if let Some(d) = &a.step_drag && d.to == i && d.to != d.from && d.to != d.from + 1 { e = e.kid(drop_mark(t, d)); }
        e = e.kid(step_row(v, w, s, i, picked.contains(&s.id), from.contains(&s.id), own == Some(s.id)));
        if let Some(b) = w.built.as_ref().and_then(|b| b.step(s.id)) && let Is::Fails(f) = &b.is && own != Some(s.id) && w.have == w.no {
            let fixes = w.mends.get(&s.id).cloned().unwrap_or_default();
            e = e.kid(col().margin(2.0, 4.0, 6.0, 37.0).gap(6.0).kid(para(f.why.clone(), size(14.0), t.red)).maybe((!fixes.is_empty()).then(|| row().wrap().gap(5.0).kids(fixes.iter().take(3).map(|f| { let g = f.clone(); chip(t, None, &f.say, act(move |a| a.mend(&g))) })))));
        }
    }
    if let Some(d) = &a.step_drag && d.to == n && d.from + 1 != n { e = e.kid(drop_mark(t, d)); }
    if now == n { e = e.kid(now_bar(t, now, n)); }
    e.maybe(threads(w, &picked, t, a))
}

fn drop_mark(t: T, d: &StepDrag) -> El {
    let c = if d.why.is_some() { t.red } else { t.blue };
    col().h(0.0).kid(row().abs(Some(4.0), Some(-1.0), Some(4.0), None).h(2.0).round(1.0).fill(c)).maybe(d.why.as_ref().map(|w| row().abs(None, Some(-13.0), Some(8.0), None).h(26.0).pad(8.0, 0.0).round(R2).floats(t).kid(text(w.clone(), small()).ink(t.red)))).through()
}

/// The numbers a step shows in the list: the ones people look for.
fn main_numbers(v: &V<'_>, w: &Work, s: &Step, ink: Color) -> Vec<El> {
    let a = v.a;
    let blue = |n: &N| if let N::Doc(at) = n && w.part.tied(at) { v.t.blue_ink } else { ink };
    let show = |n: N, say: Option<&dyn Fn(f64) -> Said>| quiet(a.num_as(n.clone(), "step", How::Plain, say, blue(&n)), v);
    match &s.does {
        Does::Hole(h) if h.fit != Fit::Plain => { let many = match &h.circle { Some(_) => None, None => Some(if h.of == 0 { h.spots.len() } else { w.taken(h).iter().filter(|d| d.2).count() }) }; let screw = h.screw.clone(); let pale = if ink == v.t.ink { v.t.ink3 } else { ink }; let kind = text(format!("× {screw}"), mid().even()).ink(pale); match many { None => vec![show(N::Doc(At::Step(s.id, app_doc::Key::new("n"))), None).margin(0.0, -10.0, 0.0, 0.0), kind.margin(0.0, 7.0, 0.0, 0.0)], Some(k) if k > 1 => vec![row().gap(4.0).margin(0.0, 7.0, 0.0, 0.0).kid(text(k.to_string(), mid().even()).ink(ink)).kid(kind)], Some(_) => vec![text(screw, mid()).ink(ink).margin(0.0, 7.0, 0.0, 0.0)] } }
        Does::Chamfer(c) if c.other.is_some() || c.angle.is_some() => { let second = if c.angle.is_some() { "angle" } else { "r2" }; let n = |k: &'static str| show(N::Doc(At::Step(s.id, app_doc::Key::new(k))), None); vec![n("r").margin(0.0, -7.0, 0.0, 0.0), text("×", mid().even()).ink(if ink == v.t.ink { v.t.ink3 } else { ink }), n(second).margin(0.0, 0.0, 0.0, -7.0)] }
        // what it says, and how high
        Does::Letters(l) => {
            let said = w.part.say(&w.vals, &l.words).unwrap_or_else(|_| l.words.clone());
            let one = said.lines().next().unwrap_or("").trim().to_string();
            let pale = if ink == v.t.ink { v.t.ink3 } else { ink };
            let mut e: Vec<El> = if one.is_empty() { vec![] } else { vec![line(one, body(), pale).max_w(96.0)] };
            e.push(show(N::Doc(At::Step(s.id, app_doc::Key::new("tall"))), None));
            e
        }
        Does::Sketch(_) => s.sketch().and_then(|k| about::main_size(w, k)).map(|c| show(N::Doc(At::Step(s.id, app_doc::Key("size", c.number()))), None)).into_iter().collect(),
        Does::Case(_) => w.fit_of(s.id).map(|(_, f)| { let q = f.size(); text(format!("{} × {} × {}", fmt(q[0], 1), fmt(q[1], 1), fmt(q[2], 1)), mid().even()).ink(if ink == v.t.ink { v.t.ink3 } else { ink }) }).into_iter().collect(),
        Does::Mould(_) => w.mould_of(s.id).map(|m| text(say!("{} piece|{} pieces", 2 + m.slides.len()), mid()).ink(if ink == v.t.ink { v.t.ink3 } else { ink })).into_iter().collect(),
        // a surface mostly lies right on its faces
        Does::Sheet(q) if q.d.0 == "0" => vec![],
        _ => s.main().map(|k| show(N::Doc(At::Step(s.id, k)), None)).into_iter().collect(),
    }
}
/// A number without its field around it, until the pointer comes.
fn quiet(mut e: El, v: &V<'_>) -> El {
    let t = v.t;
    if e.s.paint.fill == Some(t.field) && matches!(e.s.paint.ring, Some((w, _)) if w < 1.0) { e.s.paint.fill = None; e.s.paint.ring = None; e = e.hover(t.field); e.s.min = [0.0, 0.0]; }
    e
}

fn step_row(v: &mut V<'_>, w: &Work, s: &Step, i: usize, on: bool, from: bool, open: bool) -> El {
    let (a, t) = (v.a, v.t);
    let id = s.id;
    let is = w.built.as_ref().and_then(|b| b.step(id)).map(|d| &d.is);
    let later = i >= w.part.now || w.tool.as_ref().and_then(|t| t.step).or(w.sketch.as_ref().map(|s| s.step)).or(w.form.as_ref().map(|s| s.step)).or(w.film.as_ref().and_then(|f| f.step())).and_then(|o| w.part.index(o)).is_some_and(|o| i > o);
    let begun = w.unfilled() == Some(id);
    let bad = matches!(is, Some(Is::Fails(_))) && !later && !begun;
    let gone = w.built.as_ref().and_then(|b| b.left_out(id)).filter(|_| !later && !begun).map(|k| w.part.step(k).map_or("", |s| &s.name));
    let waits = matches!(is, Some(Is::Waits(_))) && !later && !begun;
    let ink = if bad { t.red } else if s.off || waits { t.ink3 } else if on || open { t.blue_ink } else { t.ink };
    let name = if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Step(k)) if *k == id) { naming(v) } else { let e = text(s.name.clone(), if on || open || bad { bold() } else { body() }).ink(ink).grow(1.0); if s.off { e.strike() } else { e } };
    let mut e = row().id(("step", id)).min_h(ROW).pads(0.0, 5.0, 0.0, 8.0).gap(7.0).round(R2).cursor(Cursor::Hand)
        .kid(row().size(22.0, 22.0).justify(Put::Center).kid(icon(s.icon(), 19.0).ink(if s.off || waits { t.ink3 } else { t.ink2 }))).kid(name);
    if bad { e = e.kid(icon("stop", 16.0).ink(t.red)); }
    if let Some(k) = gone { e = e.kid(icon("eyeoff", 16.0).ink(t.ink3).tip(say!("Left out with {k}"), "", say!("It stands on it, and that is switched off"))); } else if waits { e = e.kid(icon("wait", 16.0).ink(t.ink3).tip(match is { Some(Is::Waits(k)) => say!("Waits for {}", w.part.step(*k).map_or(say!("a step that is gone"), |s| Said::name(s.name.clone()))), _ => Said::default() }, "", "")); }
    if s.off { e = e.kid(icon("eyeoff", 16.0).ink(t.ink3)); }
    if !s.note.is_empty() { e = e.kid(icon("note", 16.0).ink(t.ink3).tip(s.note.clone(), "", "")); }
    e = e.kids(main_numbers(v, w, s, if s.off || waits { t.ink3 } else { t.ink }));
    e = e.click(act(move |a| { let add = false; a.pick(Sel::Step(id), add); })).double(act(move |a| a.edit_step(id))).menu(act(move |a| a.step_menu(id)))
        .enter(act(move |a| a.hover_step(Some(id)))).leave(act(move |a| a.hover_step(None))).drag(move |d| Some(act(move |a| a.drag_step(id, d))));
    if later { e = e.alpha(0.42); }
    if a.step_drag.as_ref().is_some_and(|d| d.id == id) { e = e.alpha(0.5); }
    if on || open { e.fill(t.blue_soft).when(open, |e| e.ring(1.5, t.blue_line)) } else if from { e.ring(1.5, t.blue_line).hover(t.hover) } else { e.hover(t.hover) }
}

/// Lines in the margin: from a step to what it needs, and to what needs it.
fn threads(w: &Work, picked: &HashSet<u32>, t: T, a: &App) -> Option<El> {
    if a.step_drag.is_some() { return None; }
    let id = w.hot_step.or_else(|| picked.iter().next().copied())?;
    let me = w.part.index(id)?;
    let now = w.part.now.min(w.part.steps.len());
    let at = move |i: usize| i as f32 * ROW + if i >= now { 13.0 } else { 0.0 } + ROW / 2.0;
    let needs: Vec<usize> = w.part.step(id)?.uses().into_iter().filter_map(|k| w.part.index(k)).collect();
    let users: Vec<usize> = w.part.users(id).into_iter().filter_map(|k| w.part.index(k)).collect();
    if needs.is_empty() && users.is_empty() { return None; }
    // a list with reasons between the rows has other heights
    if w.built.as_ref().is_some_and(|b| b.failed() > 0) { return None; }
    let c = t.blue;
    Some(draw(move |b, n| {
        let mut arc = |i: usize, x: f32, dash: bool| {
            let (y0, y1) = (n.r.y + at(me.min(i)), n.r.y + at(me.max(i)));
            let (x0, x1, r) = (n.r.x + 15.0, n.r.x + x, 5.0f32.min((y1 - y0) / 2.0));
            let mut p = vec![pt(x0, y0)];
            for k in 0..=6 { let a = k as f32 / 6.0 * std::f32::consts::FRAC_PI_2; p.push(pt(x1 + r - r * a.sin(), y0 + r - r * a.cos())); }
            for k in 0..=6 { let a = k as f32 / 6.0 * std::f32::consts::FRAC_PI_2; p.push(pt(x1 + r - r * a.cos(), y1 - r + r * a.sin())); }
            p.push(pt(x0, y1));
            if dash { b.dashes(&p, 1.5, [3.0, 3.0], c); } else { b.lines(&p, 1.5, c); }
        };
        for i in &needs { arc(*i, 3.0, false); }
        for i in &users { arc(*i, 6.5, true); }
    }).abs(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).through())
}

fn now_bar(t: T, now: usize, n: usize) -> El {
    let live = now < n;
    draw(move |b, k| {
        let y = k.r.y + 6.0;
        let on = k.hover || live;
        b.fill(rect(k.r.x + 6.0, y, k.r.w - 12.0, 2.0), 1.0, if on { t.blue } else { t.line });
        let g = rect(k.r.mid().x - 17.0, y - 3.0, 34.0, 8.0);
        b.panel(g, 4.0, t.case, 1.5, if on { t.blue } else { t.ink3 });
    }).id("now").h(13.0).cursor(Cursor::SlideUp).tip(if live { say!("Built up to here, {now} of {n}") } else { say!("Built up to here") }, "", say!("Drag to travel through the steps"))
        .drag(move |d| Some(act(move |a| a.drag_now(d, now, n))))
}

fn bodies(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(head(t, say!("Bodies")).pads(8.0, 0.0, 4.0, 8.0));
    // a click on the part picks a face or an edge: the body it belongs to shines, as the step it comes from does
    let from: Vec<_> = w.sel.iter().filter(|p| !matches!(p.what, Sel::Body(_))).filter_map(|p| w.body_of(&p.what)).collect();
    // the parts on a board are told in its step, hundreds of lines help nobody here
    for s in w.shown.iter().filter(|s| s.solid.id.piece == 0 || w.part.circuit(s.solid.id).is_none()) {
        let b = s.solid.id;
        let l = w.part.look(b);
        let on = w.sel.iter().any(|p| matches!(p.what, Sel::Body(q) if q == b));
        let lit = on || from.contains(&b);
        let name = if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Body(k)) if *k == b) { naming(v) } else { line(w.body_name(b), if lit { bold() } else { body() }, if lit { t.blue_ink } else if l.hide { t.ink3 } else { t.ink }).grow(1.0) };
        let r = row().id(("body", b)).min_h(ROW).pads(0.0, 5.0, 0.0, 8.0).gap(9.0).round(R2).cursor(Cursor::Hand).kid(row().size(22.0, 22.0).justify(Put::Center).kid(row().size(13.0, 13.0).round(6.5).fill(dot_of(w, b)).rim(1.0, app_ui::geom::rgba(0, 0, 0, 0.22)))).kid(name)
            .kid(ib_small(t, if l.hide { "eyeoff" } else { "eye" }, false, act(move |a| a.show_body(b))).tip(if l.hide { say!("Show") } else { say!("Hide") }, "V", ""))
            .click(act(move |a| { a.pick(Sel::Body(b), false); a.find_on_stage(Goal::Body(b)); })).double(act(move |a| { a.pick(Sel::Body(b), false); a.rename(Named::Body(b)); })).menu(act(move |a| a.body_menu(b)));
        e = e.kid(if on { r.fill(t.blue_soft) } else if lit { r.ring(1.5, t.blue_line).hover(t.hover) } else { r.hover(t.hover) });
    }
    e
}

fn params(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 8.0).kid(line(say!("Parameters"), size(14.0).weight(600), t.ink2).grow(1.0)).kid({ let on = w.table.open; ib_small(t, "table", on, act(move |a| a.show_table(!on))).tip(say!("Variants"), "", say!("One part in several sizes")) }).kid(ib_small(t, "plus", false, act(|a| a.new_param(None))).tip(say!("New parameter"), "", say!("A name for a number that several steps use"))));
    if w.part.params.is_empty() { return e.kid(para(say!("Give a number a name and use it in several places."), size(14.0), t.ink3).margin(0.0, 8.0, 0.0, 8.0)); }
    for p in &w.part.params {
        let (n, at) = (p.id.clone(), At::Param(p.id.clone()));
        let users = w.part.users_of(&p.id).len();
        let name = if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Param(k)) if *k == p.id) { naming(v) } else { line(p.id.clone(), body(), t.ink).grow(1.0) };
        let bad = w.vals.bad.contains_key(&p.id);
        let (n1, n2) = (n.clone(), n.clone());
        let r = row().id(("param", &p.id)).min_h(ROW).pads(0.0, 5.0, 0.0, 8.0).gap(9.0).round(R2).hover(t.hover).kid(name).maybe(bad.then(|| icon("stop", 16.0).ink(t.red).tip(say!("This sum cannot be worked out. It counts as 0 until then."), "", ""))).kid(a.num(N::Doc(at), "param", How::Plain))
            .double(act(move |a| a.rename(Named::Param(n1.clone())))).menu(act(move |a| a.param_menu(&n2))).keys();
        e = e.kid(r.tip(if users == 0 { say!("No step uses it yet") } else { say!("Used by {n} step|Used by {n} steps", n = users) }, "", if p.note.is_empty() { String::new() } else { p.note.clone() }));
    }
    e
}

fn planes(v: &mut V<'_>, w: &Work) -> El {
    let t = v.t;
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(head(t, say!("Planes")).pads(8.0, 0.0, 4.0, 8.0));
    for (o, name) in [(On::Top, say!("Top plane")), (On::Front, say!("Front plane")), (On::Right, say!("Right plane"))] {
        let seen = w.planes.contains(&o);
        let on = w.sel.iter().any(|p| matches!(&p.what, Sel::Plane(q) if *q == o));
        let (o1, o2, o3) = (o.clone(), o.clone(), o.clone());
        let r = row().id(("plane", &name)).min_h(ROW).pads(0.0, 5.0, 0.0, 8.0).gap(7.0).round(R2).cursor(Cursor::Hand).kid(line(&name, if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink2 }).grow(1.0))
            .kid(ib_small(t, if seen { "eye" } else { "eyeoff" }, false, act(move |a| if let Some(w) = a.work_mut() { if let Some(i) = w.planes.iter().position(|p| *p == o1) { w.planes.remove(i); } else { w.planes.push(o1.clone()); } w.moved = true; })).tip(if seen { say!("Hide") } else { say!("Show") }, "V", ""))
            .click(act(move |a| a.on_plane(o2.clone()))).enter(act({ let o = o3.clone(); move |a| if let Some(w) = a.work_mut() { w.hot_plane = Some(o.clone()); w.moved = true; } })).leave(act(|a| if let Some(w) = a.work_mut() { w.hot_plane = None; w.moved = true; }));
        e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    e
}

impl App {
    pub fn drag_now(&mut self, d: Drag, now: usize, n: usize) {
        match d.phase {
            Phase::Start => self.still = true,
            Phase::Move | Phase::End => {
                // one row for one step; the bar itself moves with it
                let by = ((d.at.y - d.r.mid().y) / ROW).round() as i64;
                let to = (now as i64 + by).clamp(0, n as i64) as usize;
                if to != now { self.go_to_step(to, false); }
                if d.phase == Phase::End { self.settle(); }
            }
            Phase::Stop => { let was = self.work().and_then(|w| w.past.before().map(|s| s.part.clone())); if let Some(p) = was { self.give_back(p); } }
        }
    }
    pub fn drag_step(&mut self, id: u32, d: Drag) {
        if self.tool().is_some() { self.still = true; return; }
        match d.phase {
            Phase::Start => { let Some(i) = self.work().and_then(|w| w.part.index(id)) else { return }; self.step_drag = Some(StepDrag { id, from: i, to: i, why: None, first: i, now: i }); }
            Phase::Move => {
                let Some(mut q) = self.step_drag.take() else { return };
                let Some(w) = self.work() else { return };
                let by = ((d.at.y - d.r.mid().y) / ROW).round() as i64;
                let n = w.part.steps.len();
                let at = (q.first as i64 + by).clamp(0, n as i64 - 1) as usize;
                // the mark stands between two rows
                q.now = at;
                q.to = if at > q.first { at + 1 } else { at };
                let (lo, hi, before, after) = w.part.span(id);
                let name = |k: Option<u32>| k.and_then(|k| w.part.step(k)).map_or(String::new(), |s| s.name.clone());
                q.why = if at < lo { Some(say!("Needs {}", name(before))) } else if at > hi { Some(say!("{} needs it", name(after))) } else { None };
                self.step_drag = Some(q);
            }
            Phase::End => { if let Some(q) = self.step_drag.take() { if let Some(w) = &q.why { self.tell(w, None); } else if q.now != q.from { self.alter(|p| { p.move_step(id, q.now); }); } } }
            Phase::Stop => self.step_drag = None,
        }
    }
    pub fn step_menu(&mut self, id: u32) {
        if self.tool().is_some() { return; }
        self.pick(Sel::Step(id), false);
        let Some(w) = self.work() else { return };
        let Some(s) = w.part.step(id) else { return };
        let i = w.part.index(id).unwrap_or(0) + 1;
        let is_now = w.part.now == i;
        let (sk, file) = (matches!(s.does, Does::Sketch(_)), matches!(s.does, Does::File(_) | Does::Circuit(_) | Does::Beside(_)));
        // it is there for what is taken from that part, and goes with it
        if matches!(s.does, Does::Beside(_)) { self.open_here(vec![entry(Some("inplace"), say!("Edit {} in place", s.name), act(move |a| a.go_beside(id))).key("Enter"), entry(Some("lock"), say!("Follow it no more"), act(move |a| a.free_from(id)))]); return; }
        let mut l = vec![];
        if !file { l.push(entry(Some(if sk { "sketch" } else { "settings" }), if sk { say!("Open the sketch") } else { say!("Edit") }, act(move |a| a.edit_step(id))).key("Enter")); }
        if sk { l.push(entry(Some("extrude"), say!("Pull it up"), act(|a| a.start("extrude"))).key("E")); if !w.shown.is_empty() { l.push(entry(Some("project"), say!("Put it onto a face"), act(|a| a.start("project"))).key("Shift P")); } }
        l.push(entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Step(id)))).key("F2"));
        l.push(entry(Some("copy"), say!("Duplicate"), act(|a| a.copy_step())).key("Ctrl D"));
        l.push(if is_now && i < w.part.steps.len() { entry(Some("history"), say!("Go to the end"), act(|a| a.go_to_step(usize::MAX, true))) } else { entry(Some("history"), say!("Go back to here"), act(move |a| a.go_to_step(i, true))).off(i >= w.part.steps.len()) });
        l.push(divider());
        l.push(entry(Some(if s.off { "eye" } else { "eyeoff" }), if s.off { say!("Switch on") } else { say!("Switch off") }, act(move |a| a.switch_step(id))).key("V"));
        if !w.part.switched(id) { l.push(entry(Some("table"), say!("Only in some sizes"), act(move |a| a.step_by_row(id))).hint(say!("Variants"))); }
        l.push(entry(Some("trash"), say!("Delete"), act(|a| a.delete_picked())).key("Del"));
        self.open_here(l);
    }
    pub fn body_menu(&mut self, b: app_doc::names::Body) {
        self.pick(Sel::Body(b), false);
        let hide = self.work().is_some_and(|w| w.part.look(b).hide);
        let step = b.step;
        let bar = self.work().and_then(|w| w.built.as_ref()).is_some_and(|q| q.bars.contains_key(&b) || q.plates.contains_key(&b));
        let mut l = vec![entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Body(b)))).key("F2"), entry(Some(if hide { "eye" } else { "eyeoff" }), if hide { say!("Show") } else { say!("Hide") }, act(move |a| a.show_body(b))).key("V"), entry(Some("material"), say!("Appearance"), act(App::open_wear)), entry(Some("move"), say!("Move"), act(|a| a.start("move"))).key("M"), entry(Some("steps"), say!("Pick the step that made it"), act(move |a| a.pick(Sel::Step(step), false)))];
        if bar { l.extend([divider(), entry(Some("gusset"), say!("Gusset"), act(|a| a.start("gusset"))), entry(Some("endcap"), say!("End cap"), act(|a| a.start("endcap"))), entry(Some("cutlist"), say!("Cut list"), act(|a| a.start("cutlist")))]); }
        self.open_here(l);
    }
    pub fn param_menu(&mut self, p: &str) {
        let (n1, n2, n3) = (p.to_string(), p.to_string(), p.to_string());
        let users = self.work().map_or(0, |w| w.part.users_of(p).len());
        self.open_here(vec![entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Param(n1.clone())))), entry(Some("measure"), say!("Type a number or a sum"), act(move |a| { let n = param(&n2); let k = crate::num::place("param", &n); a.type_into(n, k, None); })), divider(), entry(Some("trash"), say!("Delete"), act(move |a| { let n = n3.clone(); if let Err(e) = a.edit(|p| p.remove_param(&n).map_err(Said::from)) { a.tell(&e, None); } })).hint(if users > 0 { say!("{n} step uses it and keeps its value|{n} steps use it and keep its value", n = users) } else { Said::default() })]);
    }
    /// A menu where the pointer is.
    pub fn open_here(&mut self, l: Vec<Entry>) { let p: Pt = self.pointer; self.menu_at(p, l); }
}
