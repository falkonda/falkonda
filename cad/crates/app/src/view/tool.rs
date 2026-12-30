//! The card of the open tool: what it works on, its numbers, and OK.
use super::V;
use super::right::{frame, title};
use crate::about::{self, up};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, N, doc};
use crate::table;
use crate::theme::*;
use crate::tools::{Slot, blank, ink_of, wants};
use crate::words::line_key;
use crate::work::Work;
use app_doc::app_sketch::EntityId;
use app_doc::names;
use app_doc::steps::*;
use app_doc::tables::{SCREWS, Screw, screw};
use app_doc::Step;
use app_engine::Is;
use app_ui::el::{Cursor, Field, Put, Side, col, field, key, row, text};
use kern_script::kernel::Bend;
use std::rc::Rc;

pub fn card(v: &mut V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let Some(tool) = &w.tool else { return row() };
    let q = table::tool(tool.id);
    let step = tool.step.and_then(|id| w.part.step(id)).map(|s| &**s);
    let mut l = vec![];
    match step {
        None => match tool.id {
            "sketch" => { l.push(head_of(t, q.icon, q.name, "Click a plane or a flat face to draw on")); l.push(planes(v, w)); }
            "measure" => { l.push(head_of(t, q.icon, q.name, if tool.ends.is_empty() { "Point at a face or an edge" } else { "Now point at the second one" })); l.push(measure(v, w)); }
            "section" => { l.push(head_of(t, q.icon, q.name, q.say)); l.push(section_card(v, w)); }
            "extrude" => {
                l.push(head_of(t, q.icon, q.name, "Click a drawn shape, or press and drag on a flat face to draw one"));
                let b = |ic: &'static str, name: &str, s: Outline| { let on = tool.shape == s; (Some(ic), name.to_string(), on, act(move |a: &mut App| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.shape = s.clone(); })) };
                l.push(section(t, true).kid(label(t, "Shape to draw")).kid(seg(t, "shape", true, vec![b("rect", "Box", Outline::Rect), b("circle", "Round", Outline::Circle), b("slot", "Slot", Outline::Slot)])));
            }
            "hole" => { l.push(head_of(t, q.icon, q.name, "Click where the hole should be. It snaps to middles and to other holes.")); l.push(hole_kind(v, &a.last.hole)); }
            "text3d" => { l.push(head_of(t, q.icon, q.name, "Type the words, then click where they go. Around round faces they bend.")); l.push(words(v, w, None, &a.last.letters)); }
            _ => l.push(head_of(t, q.icon, q.name, "Click a face to move it")),
        },
        Some(s) => {
            let empty = blank(&s.does);
            l.push(head_of(t, s.icon(), if tool.edit { &s.name } else { q.name }, if empty && tool.id == "text3d" { "Type what it should say" } else if empty { wants(tool.slot) } else if tool.id == "case" { "Posts, openings and lid follow the board." } else if tool.edit { "Changed live. Cancel puts everything back." } else { q.say }));
            if !empty && let Some(d) = w.built.as_ref().filter(|_| w.have == w.no).and_then(|b| b.step(s.id)) {
                let own = |n: El| col().pads(0.0, 16.0, 10.0, 16.0).kid(n);
                if let Is::Fails(f) = &d.is {
                    let fixes = w.mends.get(&s.id).cloned().unwrap_or_default();
                    l.push(own(note(t, Mood::Bad, &f.why, fixes.iter().take(4).map(|f| { let g = f.clone(); chip(t, None, &f.say, act(move |a| a.mend(&g))) }).collect())));
                } else { for r in &d.remarks { l.push(own(note(t, Mood::Warn, &r.why, r.fixes.iter().map(|f| { let g = f.clone(); chip(t, None, &f.say, act(move |a| a.mend(&g))) }).collect()))); } }
            }
            l.push(fields(v, w, s));
        }
    }
    let ready = a.tool_ready();
    // what comes next stands first and wide, with its key; the way back beside it
    let two = |ok: &str, can: bool, other: &str, x: Act| Some(row().kid(off(btn_key(t, ok, "Enter", act(|a| a.leave_tool(true))).grow(1.0), !can)).kid(btn(t, None, other, Look::Plain, x).id("tool back")));
    let back = || act(|a: &mut App| a.leave_tool(false));
    let foot = match (tool.id, step.is_some()) {
        ("measure", _) => two("Done", true, "Start again", act(|a| a.measure_again())),
        ("section", _) => two("Keep open", true, "Close cut", back()),
        ("hole", on) => two("Done", on && ready, "Cancel", back()),
        (_, on) => two("OK", on && ready, "Cancel", back()),
    };
    frame(t, ("tool", tool.turn), l, foot)
}
fn head_of(t: T, ic: &'static str, name: &str, say: &str) -> El { title(t, Some(ic), name, Some(para(say, body(), t.ink2))) }

/// Changes the step of the open tool.
pub fn set(f: impl Fn(&mut Does) + 'static) -> Act { act(move |a| a.alter_tool(|d| f(d))) }
/// The main number, large.
pub fn big(v: &V<'_>, name: &str, n: N, more: Option<El>) -> El { let t = v.t; row().min_h(40.0).gap(8.0).kid(line(name, mid(), t.ink).grow(1.0)).maybe(more).kid(v.a.num(n, "tool", How::Big)) }
pub fn small_num(v: &V<'_>, name: &str, n: N) -> El { kv(v.t, name, v.a.num(n, "tool", How::Plain)) }
/// Whether it goes to the end or stops before, and where: that number stands beside it, and only when it counts.
fn ends(v: &V<'_>, k: &'static str, name: &str, all: (&str, Act), whole: bool, stop: Act, n: N) -> El {
    let t = v.t;
    col().kid(label(t, name)).kid(row().min_h(34.0).gap(10.0).justify(Put::Between).kid(seg(t, k, false, vec![(None, all.0.to_string(), whole, all.1), (None, "Stops at".into(), !whole, stop)])).maybe((!whole).then(|| v.a.num(n, "tool", How::Plain))))
}

pub fn axis_name(w: &Work, x: &Axis) -> String {
    let step = |k: &u32| w.part.step(*k).map_or("a sketch that is gone".to_string(), |s| s.name.clone());
    match x {
        Axis::X => "X axis".into(), Axis::Y => "Y axis".into(), Axis::Z => "Z axis, upright".into(),
        Axis::Face(f) => up(&about::face_name(w, f)), Axis::Edge(e) => up(&about::edge_name(w, e)),
        Axis::Line((k, l)) => if *l == EntityId::Y.number() { format!("Y axis of {}", step(k)) } else if *l == EntityId::X.number() { format!("X axis of {}", step(k)) } else { format!("Line in {}", step(k)) },
    }
}
fn body_names(w: &Work, l: &[names::Body]) -> Option<String> { match l { [] => None, l if l.len() < 3 => Some(l.iter().map(|b| w.body_name(*b)).collect::<Vec<_>>().join(", ")), l => Some(format!("{} bodies", l.len())) } }
/// Where a drawing goes when no face was picked for it.
const FIRST: &str = "What it meets first";
/// What stands in a field, if anything does.
fn holds(w: &Work, d: &Does, s: Slot) -> Option<String> {
    let step = |k: u32| w.part.step(k).map(|s| s.name.clone());
    let faces = |n: usize| (n > 0).then(|| count(n, "face", "faces"));
    match (s, d) {
        (Slot::Shapes, Does::Extrude(Extrude { of, shapes, .. }) | Does::Revolve(Revolve { of, shapes, .. }) | Does::Sweep(Sweep { of, shapes, .. })) => { let n = step(*of)?; Some(if shapes.is_empty() { format!("All of {n}") } else { format!("{} of {n}", count(shapes.len(), "shape", "shapes")) }) }
        (Slot::Drawing, Does::Project(Project { of, shapes, .. })) => { let n = step(*of)?; Some(if shapes.is_empty() { format!("All of {n}") } else { format!("{} of {n}", count(shapes.len(), "shape", "shapes")) }) }
        (Slot::Faces, Does::Project(e)) => faces(e.onto.len()).or(Some(FIRST.into())),
        (Slot::Line, Does::Revolve(e)) => Some(axis_name(w, &e.axis)),
        (Slot::Way, Does::Sweep(e)) => if e.along != 0 { step(e.along) } else { (!e.edges.is_empty()).then(|| count(e.edges.len(), "edge", "edges")) },
        (Slot::Through, Does::Loft(e)) => (!e.through.is_empty()).then(|| e.through.iter().filter_map(|k| step(*k)).collect::<Vec<_>>().join(", ")),
        (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) => { let e = at.iter().filter(|p| matches!(p, Pick::Edge(_))).count(); let f = at.len() - e; match (e, f) { (0, 0) => None, (e, 0) => Some(count(e, "edge", "edges")), (0, f) => Some(format!("All edges of {}", count(f, "face", "faces"))), (e, f) => Some(format!("{} and {}", count(e, "edge", "edges"), count(f, "face", "faces"))) } }
        (Slot::Open, Does::Shell(e)) => faces(e.open.len()), (Slot::Faces, Does::Draft(e)) => faces(e.faces.len()),
        (Slot::Rounds, Does::Thread(e)) => match &e.on[..] { [] => None, [f] => Some(up(&about::face_name(w, f))), l => Some(format!("{} round faces", l.len())) },
        (Slot::Fixed, Does::Draft(e)) => Some(up(&about::plane_name(w, &e.from))),
        (Slot::What, Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. })) => { let mut l: Vec<String> = what.iter().filter_map(|k| step(*k)).collect(); l.extend(bodies.iter().map(|b| w.body_name(*b))); match l.len() { 0 => None, 1..3 => Some(l.join(", ")), n => Some(format!("{n} things")) } }
        (Slot::Dir, Does::Pattern(p)) => Some(axis_name(w, match &p.how { Array::Ring(r) => &r.axis, Array::Grid(g) => &g.a })),
        (Slot::Dir2, Does::Pattern(Pattern { how: Array::Grid(g), .. })) => Some(axis_name(w, &g.b)),
        (Slot::Dir, Does::Move(e)) => Some(axis_name(w, &e.axis)), (Slot::Dir, Does::Plane(e)) => Some(axis_name(w, &e.about)),
        (Slot::About, Does::Mirror(e)) => Some(up(&about::plane_name(w, &e.about))),
        (Slot::To, Does::Combine(e)) => body_names(w, &e.to), (Slot::With, Does::Combine(e)) => body_names(w, &e.with),
        (Slot::Bodies, Does::Split(Split { bodies, .. })) => body_names(w, bodies).or(Some("Everything".into())), (Slot::Bodies, Does::Move(Move { bodies, .. })) => body_names(w, bodies),
        (Slot::By, Does::Split(e)) => Some(up(&about::plane_name(w, &e.by))), (Slot::From, Does::Plane(e)) => Some(up(&about::plane_name(w, &e.from))),
        (Slot::On, Does::Simple(Simple { on, .. }) | Does::Solid(Solid { on, .. }) | Does::Norm(app_doc::norms::Norm { on, .. }) | Does::Curve(Curve { on, .. })) => Some(up(&about::plane_name(w, on))),
        (Slot::Write, Does::Letters(l)) => Some(up(&about::plane_name(w, &l.on))),
        (Slot::Until, Does::Extrude(Extrude { to: To::Face(f), .. }) | Does::Simple(Simple { to: To::Face(f), .. })) => Some(up(&about::face_name(w, f))),
        _ => None,
    }
}
/// A name, and below it the field that takes what is clicked.
fn slot(v: &V<'_>, w: &Work, d: &Does, s: Slot, name: &str) -> El {
    let t = v.t;
    let has = holds(w, d, s);
    let on = w.tool.as_ref().and_then(|t| t.slot) == Some(s);
    // only lists can be emptied, a field for one thing is simply filled anew
    let list = matches!(s, Slot::Shapes | Slot::Drawing | Slot::Way | Slot::Through | Slot::Edges | Slot::Open | Slot::Faces | Slot::Rounds | Slot::What | Slot::To | Slot::With | Slot::Bodies);
    let clear = (list && has.is_some() && !matches!(has.as_deref(), Some("Everything" | FIRST)) && !(s == Slot::Drawing && has.as_deref().is_some_and(|h| h.starts_with("All of")))).then(|| act(move |a| a.clear_slot(s)));
    let empty = has.is_none();
    col().kid(label(t, name)).kid(pick_field(t, ("slot", s), ink_of(t, Some(s)), has.as_deref().unwrap_or(wants(Some(s))), empty, on, act(move |a| a.set_slot(s)), clear))
}

fn result(v: &V<'_>, w: &Work, now: &Blend) -> Option<El> {
    // with nothing solid before it there is nothing to choose
    if w.before.is_empty() && !matches!(now, Blend::Cut | Blend::Common) { return None; }
    let b = |name: &str, r: Blend| { let on = *now == r; (None, name.to_string(), on, set(move |d| { if let Some(x) = d.blend_mut() { *x = r.clone(); } })) };
    Some(col().kid(label(v.t, "Result")).kid(seg(v.t, "result", true, vec![b("Join", Blend::Join), b("Cut", Blend::Cut), b("Overlap", Blend::Common), b("New body", Blend::New)])))
}
/// How far something is pulled.
fn far(v: &V<'_>, w: &Work, s: &Step, to: &To, cut: bool) -> El {
    let t = v.t;
    let until = w.tool.as_ref().and_then(|t| t.slot) == Some(Slot::Until) && !matches!(to, To::Face(_));
    let mut e = col();
    if matches!(to, To::Far | To::Both | To::Two(_)) && !until {
        let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip("Other way", "", "");
        e = e.kid(big(v, s.about(Key::new("h")).0, doc(s.id, Key::new("h")), (!matches!(to, To::Both)).then_some(flip)));
        if matches!(to, To::Two(_)) { e = e.kid(small_num(v, s.about(Key::new("h2")).0, doc(s.id, Key::new("h2")))); }
    }
    let go = |to: To| act(move |a: &mut App| { let q = to.clone(); a.alter_tool(|d| if let Some(x) = d.to_mut() { *x = q; }); let k = a.tool_step().map(|s| crate::tools::slots(&s.does)).and_then(|l| l.first().copied()); if let Some(k) = k { a.set_slot(k); } });
    let c = |name: &str, on: bool, does: Act| (None, name.to_string(), on && !until, does);
    let mut l = vec![c("One side", matches!(to, To::Far), go(To::Far)), c("Both", matches!(to, To::Both | To::Two(_)), go(To::Both))];
    if cut || matches!(to, To::Through) { l.push(c("Through", matches!(to, To::Through), go(To::Through))); }
    l.push((None, "Up to".into(), until || matches!(to, To::Face(_)), act(|a| a.set_slot(Slot::Until))));
    e = e.kid(label(t, "Direction")).kid(seg(t, "far", true, l));
    if until || matches!(to, To::Face(_)) { e = e.kid(slot(v, w, &s.does, Slot::Until, "Up to this face")); }
    if matches!(to, To::Both) { e = e.kid(row().margin(7.0, 0.0, 0.0, 2.0).kid(link(t, "A distance for each side", go(To::Two(Num::from(5.0)))))); }
    if matches!(to, To::Two(_)) { e = e.kid(row().margin(7.0, 0.0, 0.0, 2.0).kid(link(t, "The same on both sides", go(To::Both)))); }
    e
}

fn fields(v: &mut V<'_>, w: &Work, s: &Step) -> El {
    let (a, t) = (v.a, v.t);
    let v = &*v;
    let d = &s.does;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let mut e = section(t, true);
    // a number has the same name here as in the panel and in the table
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let main = |k: &'static str, more: Option<El>| big(v, s.about(Key::new(k)).0, n(k), more).margin(8.0, 0.0, 0.0, 0.0);
    let place = |e: El, three: bool| e.kid(label(t, "Middle")).kid(row().gap(8.0).kids(["x", "y", "z"].into_iter().take(if three { 3 } else { 2 }).map(|k| row().even().gap(6.0).kid(text(k.to_uppercase(), size(14.0)).ink(t.ink3)).kid(a.num(n(k), "tool", How::Plain).grow(1.0)))));
    match d {
        Does::Extrude(x) => { e = e.kid(slot(v, w, d, Slot::Shapes, "Shapes")).kid(col().margin(8.0, 0.0, 0.0, 0.0).kid(far(v, w, s, &x.to, s.cuts()))); e = e.kid(num("taper").margin(8.0, 0.0, 0.0, 0.0)).maybe(result(v, w, &x.result)); }
        Does::Revolve(x) => { let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip("Other way", "", ""); e = e.kid(slot(v, w, d, Slot::Shapes, "Shapes")).kid(slot(v, w, d, Slot::Line, "Axis")).kid(main("angle", (w.vals.num(&x.angle).unwrap_or(360.0) < 360.0).then_some(flip))).maybe(result(v, w, &x.result)); }
        Does::Sweep(x) => {
            let (wire, tube) = (x.wire.is_some(), x.wall.is_some());
            let b = |name: &str, on: bool, q: (bool, bool)| (None, name.to_string(), on, act(move |a: &mut App| a.sweep_what(q.0, q.1)));
            e = e.kid(seg(t, "what", true, vec![b("Sketch", !wire, (false, false)), b("Wire", wire && !tube, (true, false)), b("Tube", tube, (true, true))]).margin(8.0, 0.0, 0.0, 0.0));
            if wire { e = e.kid(main("d", None)); if tube { e = e.kid(num("t")); } } else { e = e.kid(slot(v, w, d, Slot::Shapes, "Shape")); }
            e = e.kid(slot(v, w, d, Slot::Way, "Path"));
            if !wire { let on = x.put; e = e.kid(switch(t, "Put it at the start of the path", on, set(move |d| if let Does::Sweep(x) = d { x.put = !on; })).margin(8.0, 0.0, 0.0, 0.0)); }
            e = e.maybe(result(v, w, &x.result));
        }
        Does::Curve(c) => e = curve(v, w, s, c),
        Does::Project(x) => {
            let b = |name: &str, q: Print| { let on = x.how == q; (None, name.to_string(), on, set(move |d| if let Does::Project(x) = d { x.how = q.clone(); })) };
            let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip("Other way", "", "");
            e = e.kid(slot(v, w, d, Slot::Drawing, "Sketch")).kid(row().gap(8.0).align(Put::End).kid(slot(v, w, d, Slot::Faces, "Onto").grow(1.0)).kid(flip));
            e = e.kid(label(t, "Leaves")).kid(seg(t, "print", true, vec![b("Lines", Print::Lines), b("Engraved", Print::In), b("Raised", Print::Out)]));
            if x.how != Print::Lines { e = e.kid(main("h", None)); }
        }
        Does::Loft(x) => { let on = x.ruled; e = e.kid(slot(v, w, d, Slot::Through, "Shapes in order")).kid(switch(t, "Straight walls", on, set(move |d| if let Does::Loft(l) = d { l.ruled = !on; })).margin(8.0, 0.0, 0.0, 0.0)).maybe(result(v, w, &x.result)); }
        Does::Simple(x) => {
            e = e.kid(slot(v, w, d, Slot::On, "Placed on")).kid(col().margin(8.0, 0.0, 0.0, 0.0).kid(far(v, w, s, &x.to, s.cuts())));
            let b = |ic: &'static str, name: &str, q: Outline| { let on = x.shape == q; (Some(ic), name.to_string(), on, set(move |d| if let Does::Simple(x) = d { x.shape = q.clone(); })) };
            e = e.kid(label(t, "Shape")).kid(seg(t, "shape", true, vec![b("rect", "Box", Outline::Rect), b("circle", "Round", Outline::Circle), b("slot", "Slot", Outline::Slot)])).kid(col().h(6.0));
            e = match x.shape { Outline::Rect => e.kid(num("w")).kid(num("l")).kid(num("r")), Outline::Circle => e.kid(num("d")), Outline::Slot => e.kid(num("l")).kid(num("d")) };
            e = place(e, false).maybe(result(v, w, &x.result));
        }
        Does::Solid(x) => {
            e = e.kid(slot(v, w, d, Slot::On, "Placed on")).kid(main("d", None));
            if x.shape == Round3::Cone { e = e.kid(num("d2")).kid(num("h")); }
            if x.shape == Round3::Ring { e = e.kid(num("d2")); }
            e = place(e, true).maybe(result(v, w, &x.result));
        }
        Does::Hole(h) => { e = col().kid(hole_kind(v, h)).kid(hole_places(v, w, s, h)); }
        Does::Round(_) | Does::Chamfer(_) => {
            e = e.kid(slot(v, w, d, Slot::Edges, "Edges"));
            let many = |name: &str, out: bool| low(t, name, act(move |a: &mut App| a.all_edges(out)));
            e = e.kid(row().wrap().gap(2.0).margin(6.0, -8.0, 2.0, -8.0).kid(many("All outside edges", true)).kid(many("All inside edges", false)));
            if let Does::Round(q) = d {
                let kind = |name: &str, smooth: bool| (None, name.to_string(), q.smooth == smooth, set(move |d| if let Does::Round(q) = d { q.smooth = smooth; }));
                e = e.kid(seg(t, "curve", true, vec![kind("Round", false), kind("Smooth", true)]).margin(8.0, 0.0, 0.0, 0.0));
                if q.smooth { e = e.kid(para("Reflections run across it without a break. The size is how far it reaches from the edge.", size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
            }
            e = e.kid(main("r", None).margin(4.0, 0.0, 0.0, 0.0));
            if let Does::Chamfer(c) = d {
                let on = c.other.is_some();
                e = e.kid(switch(t, "Two sizes", on, set(move |d| if let Does::Chamfer(c) = d { c.other = if on { None } else { Some(c.r.clone()) }; })));
                if on { e = e.kid(num("r2")).kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), "Swap sides", set(|d| if let Does::Chamfer(c) = d && let Some(o) = &mut c.other { std::mem::swap(&mut c.r, o); })))); }
            }
        }
        Does::Shell(_) => e = e.kid(slot(v, w, d, Slot::Open, "Open faces")).kid(main("t", None)),
        Does::Draft(_) => e = e.kid(slot(v, w, d, Slot::Faces, "Faces")).kid(slot(v, w, d, Slot::Fixed, "Fixed at")).kid(main("angle", None)),
        Does::Thread(q) => e = thread(v, w, s, q),
        Does::Letters(l) => e = words(v, w, Some(s), l),
        Does::Pattern(p) => {
            let ring = matches!(p.how, Array::Ring(_));
            e = e.kid(slot(v, w, d, Slot::What, "Steps or bodies")).kid(label(t, "Arrangement")).kid(seg(t, "how", true, vec![(Some("circlepattern"), "In a circle".into(), ring, set(|d| if let Does::Pattern(p) = d && !matches!(p.how, Array::Ring(_)) { p.how = Array::Ring(Ring::default()); })), (Some("pattern"), "In rows".into(), !ring, set(|d| if let Does::Pattern(p) = d && !matches!(p.how, Array::Grid(_)) { p.how = Array::Grid(Grid::default()); }))]));
            if ring { e = e.kid(slot(v, w, d, Slot::Dir, "Axis")).kid(main("n", None)).kid(num("turn")); }
            else { e = e.kid(slot(v, w, d, Slot::Dir, "Direction")).kid(main("n", None)).kid(num("gap")).kid(slot(v, w, d, Slot::Dir2, "Second direction")).kid(num("m").margin(8.0, 0.0, 0.0, 0.0)).kid(num("gap2")); }
        }
        Does::Mirror(m) => { let on = m.join; e = e.kid(slot(v, w, d, Slot::What, "Steps or bodies")).kid(slot(v, w, d, Slot::About, "Mirror plane")); if !m.bodies.is_empty() { e = e.kid(switch(t, "Join with the original", on, set(move |d| if let Does::Mirror(m) = d { m.join = !on; })).margin(8.0, 0.0, 0.0, 0.0)); } }
        Does::Combine(c) => {
            let (now, on) = (c.result.clone(), c.keep);
            let b = |name: &str, r: Blend| { let on = now == r; (None, name.to_string(), on, set(move |d| if let Does::Combine(c) = d { c.result = r.clone(); })) };
            e = e.kid(slot(v, w, d, Slot::To, "Body")).kid(slot(v, w, d, Slot::With, "Tool bodies")).kid(label(t, "Result")).kid(seg(t, "result", true, vec![b("Join", Blend::Join), b("Cut", Blend::Cut), b("Overlap", Blend::Common)])).kid(switch(t, "Keep the tool bodies", on, set(move |d| if let Does::Combine(c) = d { c.keep = !on; })).margin(8.0, 0.0, 0.0, 0.0));
        }
        Does::Split(x) => {
            let one = x.one;
            e = e.kid(slot(v, w, d, Slot::Bodies, "Body")).kid(slot(v, w, d, Slot::By, "Cut with")).kid(label(t, "Keep")).kid(seg(t, "keep", true, vec![(None, "Both".into(), !one, set(|d| if let Does::Split(x) = d { x.one = false; })), (None, "One side".into(), one, set(|d| if let Does::Split(x) = d { x.one = true; }))]));
            if one { e = e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), "The other side", set(|d| if let Does::Split(x) = d { x.flip = !x.flip; })))); }
        }
        Does::Move(m) => { let on = m.copy; e = e.kid(slot(v, w, d, Slot::Bodies, "Bodies")).kid(col().h(8.0)).kid(num("x")).kid(num("y")).kid(num("z")).kid(slot(v, w, d, Slot::Dir, "Axis")).kid(num("turn").margin(6.0, 0.0, 0.0, 0.0)).kid(num("scale")).kid(switch(t, "Leave a copy", on, set(move |d| if let Does::Move(m) = d { m.copy = !on; }))); }
        Does::Plane(_) => e = e.kid(slot(v, w, d, Slot::From, "From")).kid(main("d", None)).kid(slot(v, w, d, Slot::Dir, "Axis")).kid(num("angle").margin(6.0, 0.0, 0.0, 0.0)),
        Does::Case(c) => e = super::case::fields(v, w, s, c),
        Does::Norm(n) => { let len = w.vals.num(&n.len).unwrap_or(0.0); e = crate::norms::fields(v, s, n, len, slot(v, w, d, Slot::On, "On")); }
        Does::Sketch(_) | Does::File(_) | Does::Circuit(_) => {}
    }
    e
}

/// A button that stays in the background.
fn low(t: T, name: &str, does: Act) -> El { row().h(28.0).pad(8.0, 0.0).round(R2).kid(text(name, size(14.0).weight(500))).ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press).cursor(Cursor::Hand).click(does) }

// ---- curves in space ----

fn curve(v: &V<'_>, w: &Work, s: &Step, c: &Curve) -> El {
    let (a, t) = (v.a, v.t);
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let to = |f: fn(&mut Curve)| set(move |d| if let Does::Curve(c) = d { f(c) });
    let kind = |name: &str, how: Bow| { let on = c.how == how; (None, name.to_string(), on, act(move |a: &mut App| a.bend_as(how.clone()))) };
    let mut e = section(t, true).kid(seg(t, "bow", true, vec![kind("Helix", Bow::Helix), kind("Spiral", Bow::Spiral), kind("Points", Bow::Through)]).margin(4.0, 0.0, 0.0, 0.0)).kid(slot(v, w, &s.does, Slot::On, if c.how == Bow::Through { "Measured from" } else { "Around the middle of" }));
    // how long it is, once it is there
    let long = w.built.as_ref().filter(|_| w.have == w.no).and_then(|b| b.step(s.id)).filter(|d| d.is == Is::Fine).and_then(|d| d.did.way.as_ref()).map(app_engine::length);
    let long = long.map(|l| kv(t, "Length", value(t, format!("{} mm", fmt(l, 2)))));
    if c.how == Bow::Through {
        e = e.kid(label(t, "Between them")).kid(seg(t, "straight", true, vec![(None, "Smooth".into(), !c.straight, to(|c| c.straight = false)), (None, "Straight".into(), c.straight, to(|c| c.straight = true))]));
        if c.straight { e = e.kid(num("r").margin(4.0, 0.0, 0.0, 0.0)); }
        let on = c.closed;
        e = e.kid(switch(t, "Closed", on, if on { to(|c| c.closed = false) } else { to(|c| c.closed = true) })).kid(label(t, "Points: X, Y, Z"));
        let now = w.tool.as_ref().and_then(|t| t.spot);
        for i in 0..c.stops.len() {
            let k = |x: &'static str| doc(s.id, Key(x, i as u32));
            let r = row().id(("stop", i)).min_h(32.0).pads(0.0, 0.0, 0.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
                .kid(text((i + 1).to_string(), small().even()).ink(t.ink3).w(16.0)).kids(["x", "y", "z"].map(|x| a.num(k(x), "tool", How::Plain).grow(1.0)))
                .kid(ib_small(t, "close", false, act(move |a| { a.alter_tool(|d| if let Does::Curve(c) = d && i < c.stops.len() { c.stops.remove(i); }); if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } })).tip("Take it out", "Del", ""));
            e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
        }
        if c.stops.len() < 2 { e = e.kid(para("Click where it goes: in the empty space, on the part, or on a corner. Drag a point to move it, and use its arrows for the height.", body(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
        return e.kid(row().margin(6.0, 0.0, 2.0, 0.0).kid(chip(t, None, "One more point", act(|a: &mut App| a.stop_more())))).maybe(long);
    }
    let flip = ib(t, "flip", false, to(|c| c.flip = !c.flip)).tip("Other way", "", "");
    e = e.kid(big(v, s.about(Key::new("d")).0, n("d"), None).margin(8.0, 0.0, 0.0, 0.0));
    if c.how == Bow::Helix {
        if c.d2.is_some() { e = e.kid(num("d2")); }
        e = e.kid(row().gap(6.0).kid(num("h").grow(1.0)).kid(flip));
        e = e.kid(label(t, "Wound by")).kid(seg(t, "counted", true, vec![(None, "Pitch".into(), !c.counted, to(|c| c.counted = false)), (None, "Turns".into(), c.counted, to(|c| c.counted = true))]));
        e = e.kid(num(if c.counted { "n" } else { "pitch" }).margin(4.0, 0.0, 0.0, 0.0));
        let on = c.d2.is_some();
        // half as wide, so that it is one at once
        let half = w.vals.num(&c.d).map_or_else(|_| c.d.clone(), |v| crate::tools::whole(v / 2.0));
        e = e.kid(switch(t, "Cone", on, set(move |d| if let Does::Curve(c) = d { c.d2 = if on { None } else { Some(half.clone()) }; })));
    } else { e = e.kid(num("pitch")).kid(num("n")); }
    let on = c.left;
    e = e.kid(switch(t, "Winds to the left", on, if on { to(|c| c.left = false) } else { to(|c| c.left = true) })).kid(num("turn"));
    e.kid(label(t, "Middle")).kid(row().gap(8.0).kids(["x", "y"].map(|k| row().even().gap(6.0).kid(text(k.to_uppercase(), size(14.0)).ink(t.ink3)).kid(a.num(n(k), "tool", How::Plain).grow(1.0))))).maybe(long)
}

// ---- holes ----

/// Another screw: what the hole is for stays, as far as there is such a hole for it.
fn take_screw(h: &mut Hole, s: &Screw) { h.screw = s.name.into(); match h.fit { Fit::Plain => h.fit = Fit::Clear, Fit::Insert if s.insert.is_none() => h.fit = Fit::Thread, _ => {} } }
/// Four sizes stand side by side, and the chosen one is always among them. They stay where they are while one of them is chosen.
fn four(name: &str) -> &'static [Screw] {
    let i = SCREWS.iter().position(|s| s.name == name).unwrap_or(4);
    let from = match i { 0..3 => 0, 3..7 => 3, 7..11 => 7, _ => SCREWS.len() - 4 };
    &SCREWS[from..from + 4]
}
/// What is drilled, in a sentence.
fn drilled(h: &Hole, s: &Screw) -> String {
    let d = |v: f64| format!("⌀{}", fmt(v, 2));
    match (&h.fit, &h.head) {
        (Fit::Thread, _) => format!("Drilled {}, with a thread for {}.", d(s.tap), s.name),
        (Fit::Insert, _) => s.insert.map_or(String::new(), |(w, t)| format!("Hole {} for a melt-in brass insert, which needs a depth of {} mm.", d(w), fmt(t, 1))),
        (_, Head::Sunk) => format!("Hole {} lets it through, head pocket {} × {} for ISO 4762.", d(s.clear), d(s.sunk.0), fmt(s.sunk.1, 1)),
        (_, Head::Cone) => format!("Hole {} lets it through, 90° cone {} for a flat head.", d(s.clear), d(s.cone)),
        _ => format!("Hole {} lets it through.", d(s.clear)),
    }
}

/// Writes into the hole of the open tool, or into the one the next click makes.
fn hole_set(f: impl Fn(&mut Hole) + 'static) -> Act { act(move |a| if a.tool_step().is_some() { a.alter_tool(|d| if let Does::Hole(h) = d { f(h) }); } else { f(&mut a.last.hole); }) }
fn hole_kind(v: &V<'_>, h: &Hole) -> El {
    let t = v.t;
    let own = h.fit == Fit::Plain;
    let mut list: Vec<_> = four(&h.screw).iter().map(|s| (None, s.name.to_string(), !own && h.screw == s.name, hole_set(move |h| take_screw(h, s)))).collect();
    list.push((None, "⌀".into(), own, hole_set(|h| h.fit = Fit::Plain)));
    let (now, k) = (if own { String::new() } else { h.screw.clone() }, key("all sizes"));
    // the hole each screw would get, of the kind that is chosen
    let fit = h.fit.clone();
    let all = link(t, "All sizes", act(move |a: &mut App| {
        let bore = |s: &Screw| match fit { Fit::Thread => Some(s.tap), Fit::Insert => s.insert.map(|i| i.0), _ => Some(s.clear) };
        let l = SCREWS.iter().map(|s| entry(None, s.name, hole_set(move |h| take_screw(h, s))).value(bore(s).map_or("no insert".into(), |d| format!("⌀{}", fmt(d, 2)))).on(s.name == now)).collect();
        a.open_menu(app_ui::el::To::Key(k), Side::BelowEnd, l);
    })).id("all sizes").margin(5.0, 0.0, 0.0, 0.0);
    let mut e = section(t, true).kid(row().justify(Put::Between).kid(label(t, "For a screw")).kid(all)).kid(seg(t, "screw", true, list));
    let c = |name: &str, on: bool, does: Act| (None, name.to_string(), on, does);
    if !own {
        let mut l = vec![c("Clearance", h.fit == Fit::Clear, hole_set(|h| h.fit = Fit::Clear)), c("Threaded", h.fit == Fit::Thread, hole_set(|h| h.fit = Fit::Thread))];
        if screw(&h.screw).is_some_and(|s| s.insert.is_some()) { l.push(c("Insert", h.fit == Fit::Insert, hole_set(|h| h.fit = Fit::Insert))); }
        e = e.kid(label(t, "Hole")).kid(seg(t, "fit", true, l));
    }
    // before the first click the numbers are those the next hole gets
    let n = |k: &'static str, own: &'static str| v.a.tool_step().map_or(N::Own(own), |s| doc(s.id, Key::new(k)));
    let name = |n: &N| v.a.info(n).map_or(String::new(), |i| i.name);
    if own { let k = n("d", "hole d"); e = e.kid(big(v, &name(&k), k, None).margin(6.0, 0.0, 0.0, 0.0)); }
    if matches!(h.fit, Fit::Plain | Fit::Clear) {
        let head = |name: &str, q: Head| { let on = h.head == q; c(name, on, hole_set(move |h| h.head = q.clone())) };
        e = e.kid(label(t, "Head")).kid(seg(t, "head", true, vec![head("On top", Head::None), head("Sunk", Head::Sunk), head("Cone", Head::Cone)]));
        if own && h.head != Head::None { e = e.kid(col().h(4.0)); }
        for k in [(own && h.head != Head::None).then(|| n("seat", "hole seat")), (own && h.head == Head::Sunk).then(|| n("deep", "hole deep"))].into_iter().flatten() { e = e.kid(small_num(v, &name(&k), k)); }
    }
    e = e.kid(ends(v, "deep", "Depth", ("Through", hole_set(|h| h.h = None)), h.h.is_none(), hole_set(|h| if h.h.is_none() { h.h = Some(Num::from(10.0)); }), n("h", "hole h")));
    match screw(&h.screw) { Some(s) if !own => col().kid(e).kid(section(t, false).pads(10.0, 16.0, 12.0, 16.0).kid(para(drilled(h, s), small(), t.ink2))), _ => e }
}
fn hole_places(v: &V<'_>, w: &Work, s: &Step, h: &Hole) -> El {
    let (a, t) = (v.a, v.t);
    let on = h.circle.is_some();
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let mut e = section(t, false).kid(switch(t, "On a circle", on, hole_set(move |h| h.circle = if on { None } else { Some(Circle::default()) })));
    if on { for k in ["n", "circle", "turn"] { e = e.kid(small_num(v, s.about(Key::new(k)).0, n(k))); } }
    e = e.kid(label(t, if on { "Middle of the circle" } else { "Places" }));
    let now = w.tool.as_ref().and_then(|t| t.spot);
    for i in 0..h.spots.len() {
        let k = |c: &'static str| doc(s.id, Key(c, i as u32));
        let r = row().id(("spot", i)).min_h(32.0).pads(0.0, 2.0, 0.0, 6.0).margin(0.0, -4.0, 0.0, -6.0).gap(6.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
            .kid(text((i + 1).to_string(), small().even()).ink(t.ink3).w(16.0)).kid(a.num(k("x"), "tool", How::Plain).grow(1.0)).kid(a.num(k("y"), "tool", How::Plain).grow(1.0))
            .kid(ib_small(t, "close", false, act(move |a| { a.alter_tool(|d| if let Does::Hole(h) = d && i < h.spots.len() { h.spots.remove(i); }); if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } })).tip("Take it out", "Del", ""));
        e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    if h.spots.is_empty() { e = e.kid(para("Click on the part. Each click makes one more.", body(), t.ink3)); }
    e
}

// ---- threads ----

fn thread(v: &V<'_>, w: &Work, s: &Step, q: &Thread) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let to = |f: fn(&mut Thread)| set(move |d| if let Does::Thread(q) = d { f(q) });
    let size = |name: &'static str| set(move |d| if let Does::Thread(q) = d { q.size = name.into(); q.pitch = None; });
    let mut e = section(t, true).kid(slot(v, w, &s.does, Slot::Rounds, "Round face"));
    let list = four(&q.size).iter().map(|s| (None, s.name.to_string(), q.size == s.name, size(s.name))).collect();
    let (now, k) = (q.size.clone(), key("thread sizes"));
    let all = link(t, "All sizes", act(move |a: &mut App| {
        let l = SCREWS.iter().map(|s| entry(None, s.name, set(move |d| if let Does::Thread(q) = d { q.size = s.name.into(); q.pitch = None; })).value(format!("× {}", fmt(s.pitch, 2))).on(s.name == now)).collect();
        a.open_menu(app_ui::el::To::Key(k), Side::BelowEnd, l);
    })).id("thread sizes").margin(5.0, 0.0, 0.0, 0.0);
    e = e.kid(row().justify(Put::Between).kid(label(t, "Size")).kid(all)).kid(seg(t, "thread", true, list));
    let c = |name: &str, on: bool, does: Act| (None, name.to_string(), on, does);
    let whole = q.len.is_none();
    let room = w.built.as_ref().and_then(|b| b.step(s.id)).and_then(|d| d.did.threads.first()).map(|x| (x.len, x.open));
    let long = room.map_or(10.0, |r| (r.0 / 2.0).round().max(1.0));
    e = e.kid(ends(v, "long", "Length", ("Full", to(|q| q.len = None)), whole, set(move |d| if let Does::Thread(q) = d && q.len.is_none() { q.len = Some(Num::from(long)); }), n("len")));
    // where both ends are open it can begin at either
    if !whole || q.flip { e = e.kid(row().margin(4.0, 0.0, 2.0, 0.0).kid(chip(t, Some("flip"), "From the other end", to(|q| q.flip = !q.flip)))); }
    let usual = screw(&q.size).map_or(1.0, |s| s.pitch);
    e = e.kid(label(t, "Hand")).kid(seg(t, "hand", true, vec![c("Right", !q.left, to(|q| q.left = false)), c("Left", q.left, to(|q| q.left = true))]));
    e = match &q.pitch {
        Some(_) => e.kid(small_num(v, "Pitch", n("pitch")).margin(8.0, 0.0, 0.0, 0.0)).kid(row().margin(4.0, 0.0, 0.0, 2.0).kid(link(t, &format!("Back to the standard {} mm", fmt(usual, 2)), to(|q| q.pitch = None)))),
        None => e.kid(kv(t, "Pitch", link(t, &format!("{} mm, standard", fmt(usual, 2)), set(move |d| if let Does::Thread(q) = d { q.pitch = Some(Num::from(usual)); })).tip("Another pitch", "", "Fine threads have a smaller one")).margin(8.0, 0.0, 0.0, 0.0)),
    };
    let real = q.real;
    col().kid(e).kid(section(t, false).pads(8.0, 16.0, 12.0, 16.0).kid(switch(t, "Cut the real thread", real, set(move |d| if let Does::Thread(q) = d { q.real = !real; }))).kid(para(if real { "Every groove is there, ready for a 3D printer. It takes a moment to work out." } else { "Only drawn, which is quick. A machine shop needs no more, a 3D printer does." }, small(), t.ink3)))
}

// ---- letters ----

/// Writes into the text of the open tool, or into the one the next click puts down.
fn write(f: impl Fn(&mut Letters) + 'static) -> Act { act(move |a| a.write(|l| f(l))) }
fn words(v: &V<'_>, w: &Work, s: Option<&Step>, l: &Letters) -> El {
    let (a, t) = (v.a, v.t);
    let n = |k: &'static str, own: &'static str| s.map_or(N::Own(own), |s| doc(s.id, Key::new(k)));
    let c = |name: &str, on: bool, does: Act| (None, name.to_string(), on, does);
    // what it says comes first, with a field for every line
    let lines: Vec<&str> = l.words.split('\n').collect();
    let many = lines.len() > 1;
    let mut e = section(t, true).kid(label(t, if many { "Lines" } else { "Words" }));
    for (i, q) in lines.iter().enumerate() {
        let typed = field(Field {
            text: q.to_string(), hint: if i == 0 { "Type the words" } else { "Next line" }.into(), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start,
            change: Some(Rc::new(move |s| act(move |a| a.write_line(i, &s)))),
            enter: Some(Rc::new(|_| act(|a| if a.mods.shift { a.more_lines() } else { a.tool_key("Enter"); }))),
            // Esc leaves the field first, and only then the tool
            leave: None, cancel: Some(nothing()),
        }).id(line_key(i)).h(32.0).grow(1.0);
        let more = ib_small(t, "params", false, act(move |a| a.words_menu(i))).id(("values", i)).no_focus().tip("Put in a value", "", "The name of the part, the variant or a parameter. The letters follow when it changes.");
        let out = many.then(|| ib_small(t, "close", false, act(move |a| a.drop_line(i))).no_focus().tip("Take it out", "", ""));
        e = e.kid(row().h(34.0).pads(0.0, 4.0, 0.0, 10.0).gap(2.0).margin(if i == 0 { 0.0 } else { 6.0 }, 0.0, 0.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).hover_ring(1.0, t.blue_line).cursor(Cursor::Text)
            .click(act(move |a| { a.focus = Some(line_key(i)); a.dirty = true; })).no_focus().kid(typed).kid(more).maybe(out));
    }
    // a sum in braces shows what it comes to
    if l.words.contains('{') {
        let (say, c) = match w.part.say(&w.vals, &l.words) { Ok(q) => (format!("Reads \u{201c}{}\u{201d}", q.replace('\n', " / ")), t.ink2), Err(e) => (e, t.red) };
        e = e.kid(para(say, small(), c).margin(6.0, 0.0, 0.0, 0.0));
    }
    e = e.kid(row().margin(8.0, 0.0, 2.0, 0.0).kid(link(t, "Add a line", act(|a| a.more_lines())).tip("Add a line", "Shift Enter", "")));
    if let Some(s) = s { e = e.kid(slot(v, w, &s.does, Slot::Write, "Placed on")); }
    e = e.kid(big(v, "Letter height", n("tall", "tall"), None).margin(8.0, 0.0, 6.0, 0.0));
    // with nothing solid beside it there is nothing to engrave
    let own = s.map_or(0, |s| s.id);
    let cut = l.result == Blend::Cut;
    if w.shown.iter().any(|b| b.solid.id.step != own) || cut && s.is_some() {
        let b = |name: &str, r: Blend| c(name, l.result == r, write(move |l| l.result = r.clone()));
        e = e.kid(label(t, "Result")).kid(seg(t, "result", true, vec![b("Engrave", Blend::Cut), b("Raise", Blend::Join), b("New body", Blend::New)]));
    }
    e = e.kid(small_num(v, if cut { "Depth" } else { "Height" }, n("h", "deep")).margin(6.0, 0.0, 0.0, 0.0));
    let b = |name: &str, q: Stroke| c(name, l.stroke == q, write(move |l| l.stroke = q.clone()));
    e = e.kid(label(t, "Strokes")).kid(seg(t, "stroke", true, vec![b("Thin", Stroke::Thin), b("Normal", Stroke::Normal), b("Bold", Stroke::Bold)]));
    // a printer or a cutter has to get through the lines
    let wide = app_engine::letters::stroke(&l.stroke, w.vals.num(&l.tall).unwrap_or(0.0));
    if wide > 0.0 { let fine = wide < 0.4; e = e.kid(para(format!("Lines {} mm wide{}", fmt(wide, 2), if fine { ", finer than a 0.4 mm nozzle" } else { "" }), small(), if fine { t.amber } else { t.ink3 }).margin(6.0, 0.0, 0.0, 0.0)); }
    let Some(s) = s else { return e };
    let b = |name: &str, q: Stand| { let on = l.stand == q; c(name, on, act(move |a| a.stand(q.clone()))) };
    let k = |k: &'static str| a.num(doc(s.id, Key::new(k)), "tool", How::Plain);
    col().kid(e).kid(section(t, false).kid(label(t, "Alignment")).kid(seg(t, "stand", true, vec![b("Left", Stand::Left), b("Middle", Stand::Middle), b("Right", Stand::Right)]))
        .kid(row().gap(8.0).margin(8.0, 0.0, 0.0, 0.0).kids(["x", "y"].into_iter().map(|q| row().even().gap(6.0).kid(text(q.to_uppercase(), size(14.0)).ink(t.ink3)).kid(k(q).grow(1.0)))))
        .kid(kv(t, s.about(Key::new("turn")).0, k("turn")).margin(4.0, 0.0, 0.0, 0.0)))
}

// ---- tools that only look ----

fn planes(v: &V<'_>, w: &Work) -> El {
    let t = v.t;
    let mut e = col().pads(0.0, 7.0, 10.0, 7.0);
    for (o, name, k) in [(On::Top, "Top plane", "1"), (On::Front, "Front plane", "2"), (On::Right, "Right plane", "3")] { let q = o.clone(); e = e.kid(action(t, "plane", name, k, act(move |a| a.on_plane(o.clone()))).enter(act(move |a| if let Some(w) = a.work_mut() { w.hot_plane = Some(q.clone()); w.moved = true; })).leave(act(|a| if let Some(w) = a.work_mut() { w.hot_plane = None; w.moved = true; }))); }
    let old: Vec<&Step> = w.part.steps.iter().take(w.part.now).filter(|s| s.sketch().is_some()).map(|s| &**s).collect();
    if old.is_empty() { return e; }
    e = e.kid(row().pads(12.0, 9.0, 4.0, 9.0).kid(line("Or open a sketch", size(14.0).weight(600), t.ink2)));
    for s in old { let id = s.id; e = e.kid(action(t, "sketch", s.name.clone(), "", act(move |a| a.draw_in(id)))); }
    e
}

fn measure(v: &V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let Some(tool) = &w.tool else { return row() };
    let r = a.reading();
    let mut e = section(t, true);
    let end = |i: usize, name: &str| {
        let p = tool.ends.get(i);
        let words = p.map(|p| up(&about::name(w, &p.what))).or_else(|| if i == 1 && !tool.ends.is_empty() { w.hot.as_ref().map(|h| up(&about::name(w, &h.what))) } else { None });
        let s = if i == 0 { None } else { Some(Slot::Second) };
        col().kid(label(t, name)).kid(pick_field(t, ("end", i), ink_of(t, s), words.as_deref().unwrap_or(if i == 0 { "Click a face or an edge" } else { "Point at the second one" }), words.is_none(), tool.ends.len() == i, nothing(), None))
    };
    e = e.kid(end(0, "From")).kid(end(1, "To"));
    if let Some(r) = r {
        e = e.kid(row().min_h(46.0).margin(10.0, 0.0, 0.0, 0.0).gap(10.0).justify(Put::Between).kid(line(up(&r.say), mid(), t.ink)).kid(text(if r.unit == "°" { format!("{}°", fmt(r.value, 3)) } else { format!("{} {}", fmt(r.value, 3), r.unit) }, size(22.0).weight(600).even()).ink(t.ink)));
        for (k, s) in r.rows { e = e.kid(kv(t, k, value(t, s))); }
    } else if let [p] = &tool.ends[..] {
        e = e.kid(col().h(8.0));
        for (k, s) in crate::measure::alone(w, &p.what) { e = e.kid(kv(t, k, value(t, s))); }
    }
    e
}

fn section_card(v: &V<'_>, w: &Work) -> El {
    let t = v.t;
    let c = w.cut;
    let b = |name: &str, i: usize| (None, name.to_string(), c.axis == i, act(move |a: &mut App| a.cut_across(i)));
    // along the part is along its longer side, whichever way it lies
    let s = w.bounds().size();
    let (along, across) = if s.x >= s.y { (1, 0) } else { (0, 1) };
    let found = |f: &dyn Fn(&crate::cutting::Sliced) -> Option<String>| value(t, w.sliced.as_ref().and_then(f).unwrap_or_else(|| "–".into()));
    col().kid(section(t, true).kid(label(t, "Direction")).kid(seg(t, "axis", true, vec![b("Along", along), b("Across", across), b("Level", 2)]))
        .kid(big(v, "Position", N::Own("cut"), None).margin(8.0, 0.0, 0.0, 0.0)))
        .kid(section(t, false).kid(kv(t, "Thinnest here", found(&|s| s.thin.map(|w| format!("{} mm", fmt(w.t, 2)))))).kid(kv(t, "Material in the cut", found(&|s| Some(format!("{} mm²", wide(s.area)))))))
        .kid(section(t, false).pads(14.0, 16.0, 14.0, 16.0).kid(btn(t, None, "Look straight at it", Look::Plain, act(|a| { let Some(w) = a.work() else { return }; let d = w.cut.cut().n; a.look_along(d); })))
            .kid(btn(t, None, "See the other side", Look::Plain, act(|a| a.cut_other_side())).margin(8.0, 0.0, 0.0, 0.0)))
}

impl App {
    /// Adds every edge that points outwards, or every one that lies in a corner.
    pub fn all_edges(&mut self, out: bool) {
        let Some(w) = self.work() else { return };
        let mut l: Vec<Pick> = vec![];
        for s in &w.before {
            let Ok(all) = s.solid.body.edges() else { continue };
            for (i, e) in all.iter().enumerate() { if e.bend == if out { Bend::Convex } else { Bend::Concave } && let Some(p) = app_engine::pick_edge(&s.solid, i) && !l.contains(&p) { l.push(p); } }
        }
        if l.is_empty() { self.tell(if out { "There are no outside edges" } else { "There are no inside edges" }, None); return; }
        self.alter_tool(|d| if let Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) = d { *at = l; });
    }
}
