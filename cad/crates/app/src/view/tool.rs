//! The card of the open tool: what it works on, its numbers, and OK.
use ecad_say::{Name, Said, say, word};
use super::V;
use super::right::{frame, title};
use crate::about;
use crate::app::App;
use crate::kit::*;
use crate::num::{How, N, doc};
use crate::table;
use crate::theme::*;
use crate::tools::{Filled, Slot, blank, filled, ink_of, asks, waits, wants};
use crate::curve::law_key;
use crate::words::line_key;
use crate::work::Work;
use app_doc::app_sketch::EntityId;
use app_doc::names;
use app_doc::metal::{Convert, Corner, Curl, Flange, Fold, Form, Hem, Plate, Press, Relief, Rule, Seat, Stamp};
use app_doc::steps::*;
use app_doc::tables::{Pipe, Screw, pipe, screw};
use app_engine::thread::Kind;
use super::helper;
use app_doc::Step;
use app_engine::Is;
use app_ui::el::{Cursor, Field, Put, col, field, icon, row, text};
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
            "sketch" => { l.push(head_of(t, q.icon, &q.name, say!("Click a plane or a flat face to draw on"))); l.push(planes(v, w)); }
            "measure" => { l.push(head_of(t, q.icon, &q.name, if tool.ends.is_empty() { say!("Point at a face or an edge") } else { say!("Now point at the second one") })); l.push(measure(v, w)); }
            "section" => { l.push(head_of(t, q.icon, &q.name, &q.say)); l.push(section_card(v, w)); }
            "extrude" => {
                l.push(head_of(t, q.icon, &q.name, say!("Click a drawn shape, or press and drag on a flat face to draw one")));
                let b = |ic: &'static str, name: Said, s: Outline| { let on = tool.shape == s; (Some(ic), name, on, act(move |a: &mut App| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.shape = s.clone(); })) };
                l.push(section(t, true).kid(label(t, say!("Shape to draw"))).kid(seg(t, "shape", true, vec![b("rect", say!("Box"), Outline::Rect), b("circle", say!("Round"), Outline::Circle), b("slot", say!("Slot"), Outline::Slot)])));
            }
            "hole" => { l.push(head_of(t, q.icon, &q.name, say!("Click where the hole should be. It snaps to middles and to other holes."))); l.push(hole_kind(v, &a.last.hole)); l.push(section(t, false).kid(hole_from(t, false))); }
            "stamp" => { l.push(head_of(t, a.last.stamp.press.icon(), &q.name, say!("Choose a form and click where it should be. It snaps to middles and to other forms."))); l.push(section(t, true).kid(presses(t, &a.last.stamp.press))); l.push(section(t, false).kid(hole_from(t, false))); }
            "text3d" => { l.push(head_of(t, q.icon, &q.name, say!("Type the words, then click where they go. Around round faces they bend."))); l.push(words(v, w, None, &a.last.letters)); }
            id if let Some(k) = crate::plastic::kind_of(id) => l.push(head_of(t, q.icon, q.name.clone(), crate::plastic::asks(&k))),
            _ => l.push(head_of(t, q.icon, &q.name, say!("Click a face to move it"))),
        },
        Some(s) => {
            let empty = blank(&s.does);
            l.push(head_of(t, s.icon(), if tool.edit { Said::name(s.name.clone()) } else { q.name.clone() }, if empty && tool.id == "text3d" { say!("Type what it should say") } else if empty { waits(w, tool) } else if tool.id == "case" { say!("Posts, openings and lid follow the board.") } else if tool.edit { say!("Changed live. Cancel puts everything back.") } else { q.say.clone() }));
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
    let two = |ok: Said, can: bool, other: Said, x: Act| Some(row().kid(off(btn_key(t, ok, "Enter", act(|a| a.tool_done())).grow(1.0), !can)).kid(btn(t, None, other, Look::Plain, x).id("tool back")));
    let back = || act(|a: &mut App| a.leave_tool(false));
    let foot = match (tool.id, step.is_some()) {
        ("measure", _) => two(say!("Done"), true, say!("Start again"), act(|a| a.measure_again())),
        ("section", _) => two(say!("Keep open"), true, say!("Close cut"), back()),
        ("hole" | "stamp", on) => two(say!("Done"), on && ready, say!("Cancel"), back()),
        ("image", _) => Some(row().kid(btn_key(t, "OK", "Enter", act(|a| a.image_done(true))).grow(1.0)).kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| a.image_done(false))).id("tool back"))),
        (_, on) => two(Said::same("OK"), on && ready, say!("Cancel"), back()),
    };
    frame(t, ("tool", tool.turn), l, foot)
}
fn head_of(t: T, ic: &'static str, name: impl ecad_say::Say, say: impl ecad_say::Say) -> El { title(t, Some(ic), name, Some(para(say, body(), t.ink2))) }

/// Changes the step of the open tool.
pub fn set(f: impl Fn(&mut Does) + 'static) -> Act { act(move |a| a.alter_tool(|d| f(d))) }
/// The main number, large.
pub fn big(v: &V<'_>, name: impl ecad_say::Say, n: N, more: Option<El>) -> El { let t = v.t; row().min_h(40.0).gap(8.0).kid(line(name, mid(), t.ink).grow(1.0)).maybe(more).kid(v.a.num(n, "tool", How::Big)) }
pub fn small_num(v: &V<'_>, name: impl ecad_say::Say, n: N) -> El { kv(v.t, name, v.a.num(n, "tool", How::Plain)) }
/// Whether it goes to the end or stops before, and where: that number stands beside it, and only when it counts.
fn ends(v: &V<'_>, k: &'static str, name: impl ecad_say::Say, all: (Said, Act), whole: bool, stop: Act, n: N) -> El {
    let t = v.t;
    col().kid(label(t, name)).kid(row().min_h(34.0).gap(10.0).justify(Put::Between).kid(seg(t, k, false, vec![(None, all.0, whole, all.1), (None, say!("Stops at"), !whole, stop)])).maybe((!whole).then(|| v.a.num(n, "tool", How::Plain))))
}

pub fn axis_name(w: &Work, x: &Axis) -> Said {
    let step = |k: &u32| w.part.step(*k).map_or(say!("a sketch that is gone"), |s| Said::name(s.name.clone()));
    match x {
        Axis::X => say!("X axis"), Axis::Y => say!("Y axis"), Axis::Z => say!("Z axis, upright"),
        Axis::Face(f) => about::face_name(w, f).large(), Axis::Edge(e) => about::edge_name(w, e).large(),
        Axis::Step(k) => w.part.step(*k).map_or(say!("An axis that is gone"), |s| Said::name(s.name.clone())),
        Axis::Line((k, l)) => if *l == EntityId::Y.number() { say!("Y axis of {}", step(k)) } else if *l == EntityId::X.number() { say!("X axis of {}", step(k)) } else { say!("Line in {}", step(k)) },
    }
}
fn body_names(w: &Work, l: &[names::Body]) -> Option<Said> { match l { [] => None, l if l.len() < 3 => Some(Said::join(l.iter().map(|b| w.body_name(*b)), ", ")), l => Some(say!("{} bodies", l.len())) } }
/// Where a drawing goes when no face was picked for it.
const FIRST: Said = say!("What it meets first");
const EVERYTHING: Said = say!("Everything");
fn lines_of(k: usize, n: &str) -> Said { say!("{k} line of {n}|{k} lines of {n}") }
/// What stands in a field, if anything does.
fn holds(w: &Work, d: &Does, s: Slot) -> Option<Said> {
    let step = |k: u32| w.part.step(k).map(|s| s.name.clone());
    let faces = |n: usize| (n > 0).then(|| say!("{n} face|{n} faces"));
    match (s, d) {
        (Slot::Fixed, Does::Convert(q)) => q.face.map(|f| about::face_name(w, &f).large()),
        (Slot::Edges, Does::Convert(q)) => q.face.map(|_| if q.bends.is_empty() { say!("None") } else { say!("{n} bend|{n} bends", n = q.bends.len()) }),
        (Slot::From, Does::Morph(q)) => step(q.from).map(Said::name), (Slot::By, Does::Morph(q)) => step(q.to).map(Said::name),
        (Slot::Drawing, Does::Stamp(h)) => { let n = step(h.of)?; Some(if h.dots.is_empty() { say!("All of {n}") } else { say!("{k} point of {n}|{k} points of {n}", k = h.dots.len()) }) }
        (Slot::Edges, Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. })) => (!edges.is_empty()).then(|| say!("{n} edge|{n} edges", n = edges.len())),
        (Slot::Drawing, Does::Plate(Plate { of, lines, .. })) | (Slot::Folds, Does::Fold(Fold { of, lines, .. })) => { let n = step(*of)?; Some(if lines.is_empty() { say!("All of {n}") } else { lines_of(lines.len(), &n) }) }
        (Slot::Shapes, Does::Rib(e)) => { let n = step(e.of)?; Some(if e.lines.is_empty() { say!("All of {n}") } else { lines_of(e.lines.len(), &n) }) }
        (Slot::Shapes, Does::Extrude(Extrude { of, shapes, lines, .. }) | Does::Revolve(Revolve { of, shapes, lines, .. })) if crate::tools::is_thin(d) => { let n = step(*of)?; Some(if shapes.is_empty() && lines.is_empty() { say!("All of {n}") } else { lines_of(w.lines_of(*of, shapes, lines).len(), &n) }) }
        (Slot::Shapes, Does::Extrude(Extrude { of, shapes, .. }) | Does::Revolve(Revolve { of, shapes, .. }) | Does::Sweep(Sweep { of, shapes, .. }) | Does::Sheet(Sheet { of, shapes, .. }) | Does::Plate(Plate { of, shapes, .. })) => { let n = step(*of)?; Some(if shapes.is_empty() { say!("All of {n}") } else { say!("{k} shape of {n}|{k} shapes of {n}", k = shapes.len()) }) }
        (Slot::Drawing, Does::Project(Project { of, shapes, .. })) => { let n = step(*of)?; Some(if shapes.is_empty() { say!("All of {n}") } else { say!("{k} shape of {n}|{k} shapes of {n}", k = shapes.len()) }) }
        (_, Does::Frame(_) | Does::Cap(_) | Does::Gusset(_)) => w.holds_frame(d),
        (_, Does::Joinery(_) | Does::Banding(_)) => w.holds_wood(d),
        (Slot::Faces, Does::Project(e)) => faces(e.onto.len()).or(Some(FIRST)),
        (Slot::Line, Does::Revolve(e)) => Some(axis_name(w, &e.axis)),
        (Slot::Way, Does::Sweep(e)) => if e.along != 0 { step(e.along).map(Said::name) } else { (!e.edges.is_empty()).then(|| say!("{n} edge|{n} edges", n = e.edges.len())) },
        (Slot::From, Does::Span(Span { a: r, .. }) | Does::Loft(Loft { a: r, .. })) | (Slot::By, Does::Span(Span { b: r, .. }) | Does::Loft(Loft { b: r, .. }) | Does::Match(Match { to: r, .. })) => w.rail_says(r),
        (Slot::Through, Does::Span(Span { along: l, .. }) | Does::Net(Net { a: l, .. })) | (Slot::With, Does::Net(Net { b: l, .. })) => match &l[..] { [] => None, [r] => w.rail_says(r), l => Some(say!("{n} line|{n} lines", n = l.len())) },
        (Slot::Through, Does::Patch(q)) => (!q.through.is_empty()).then(|| Said::join(q.through.iter().filter_map(|k| step(*k)).map(Said::name), ", ")),
        (Slot::Edges, Does::Match(Match { edges, .. })) => (!edges.is_empty()).then(|| say!("{n} edge|{n} edges", n = edges.len())),
        (Slot::Edges, Does::Untrim(Untrim { edges, bodies })) => if edges.is_empty() { body_names(w, bodies).map(|n| say!("All of {n}")) } else { Some(say!("{n} edge|{n} edges", n = edges.len())) },
        (Slot::Through, Does::Loft(e)) => (!e.through.is_empty()).then(|| e.through.iter().filter_map(|k| step(*k)).collect::<Vec<_>>().join(", ")).map(Said::name),
        (Slot::Edges, Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. })) => { let e = at.iter().filter(|p| matches!(p, Pick::Edge(_))).count(); let f = at.len() - e; match (e, f) { (0, 0) => None, (e, 0) => Some(say!("{n} edge|{n} edges", n = e)), (0, f) => Some(say!("All edges of {n} face|All edges of {n} faces", n = f)), (e, f) => Some(say!("{} and {}", say!("{n} edge|{n} edges", n = e), say!("{n} face|{n} faces", n = f))) } }
        (Slot::Edges, Does::Extend(Extend { edges, bodies, .. }) | Does::Patch(Patch { edges, bodies, .. }) | Does::Ruled(Ruled { edges, bodies, .. })) => { let holes = matches!(d, Does::Patch(_)); match (edges.len(), body_names(w, bodies)) { (0, None) => None, (0, Some(b)) => Some(if holes { say!("All openings of {b}") } else { say!("All edges of {b}") }), (n, None) => Some(say!("{n} edge|{n} edges")), (n, Some(b)) => Some(if holes { say!("{n} edge, and all openings of {b}|{n} edges, and all openings of {b}") } else { say!("{n} edge, and all edges of {b}|{n} edges, and all edges of {b}") }) } }
        (Slot::Open, Does::Shell(e)) => faces(e.open.len()), (Slot::Faces, Does::Draft(Draft { faces: l, .. }) | Does::Erase(Erase { faces: l }) | Does::Swap(Swap { faces: l, .. }) | Does::Score(Score { faces: l, .. }) | Does::Push(Push { faces: l, .. }) | Does::Sheet(Sheet { faces: l, .. })) => match &l[..] { [f] if w.find_face(f).is_some() => Some(about::face_name(w, f).large()), l => faces(l.len()) },
        (Slot::Rounds, Does::Thread(e)) => match &e.on[..] { [] => None, [f] => Some(about::face_name(w, f).large()), l => Some(say!("{} round faces", l.len())) },
        (Slot::Fixed, Does::Draft(e)) => Some(about::plane_name(w, &e.from).large()),
        (Slot::What, Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. })) => { let mut l: Vec<Said> = what.iter().filter_map(|k| step(*k)).map(Said::name).collect(); l.extend(bodies.iter().map(|b| w.body_name(*b))); match l.len() { 0 => None, 1..3 => Some(Said::join(l, ", ")), n => Some(say!("{n} things")) } }
        (Slot::Dir, Does::Pattern(p)) => Some(axis_name(w, match &p.how { Array::Ring(r) => &r.axis, Array::Grid(g) => &g.a })),
        (Slot::Dir2, Does::Pattern(Pattern { how: Array::Grid(g), .. })) => Some(axis_name(w, &g.b)),
        (Slot::Dir, Does::Move(e)) => Some(axis_name(w, &e.axis)), (Slot::Dir, Does::Flex(e)) => Some(axis_name(w, &e.axis)), (Slot::Dir, Does::Plane(e)) => Some(axis_name(w, &e.about)), (Slot::Line, Does::Plane(e)) => (!e.at.is_empty() || !matches!(e.about, Axis::X)).then(|| axis_name(w, &e.about)), (Slot::Dir, Does::Ruled(e)) => e.dir.as_ref().map(|a| axis_name(w, a)),
        (Slot::About, Does::Mirror(e)) => Some(about::plane_name(w, &e.about).large()),
        (Slot::To, Does::Combine(e)) => body_names(w, &e.to), (Slot::With, Does::Combine(e)) => body_names(w, &e.with),
        (Slot::Bodies, Does::Mould(q)) => Some(q.of.map_or(say!("The largest body"), |b| w.body_name(b))),
        (Slot::Bodies, Does::Split(Split { bodies, .. })) => body_names(w, bodies).or(Some(EVERYTHING)), (Slot::Bodies, Does::Move(Move { bodies, .. }) | Does::Flex(app_doc::steps::Flex { bodies, .. }) | Does::Thicken(Thicken { bodies, .. }) | Does::Sew(Sew { bodies, .. }) | Does::Meshed(app_doc::steps::Meshed { bodies, .. })) => body_names(w, bodies),
        (Slot::By, Does::Split(e)) if e.of != 0 => step(e.of).map(Said::name), (Slot::By, Does::Split(e)) => Some(e.with.map_or_else(|| about::plane_name(w, &e.by).large(), |b| w.body_name(b))), (Slot::By, Does::Swap(e)) => e.by.as_ref().map(|o| about::plane_name(w, o).large()),
        (Slot::From | Slot::By, Does::Meet(e)) => { let p = if s == Slot::From { &e.a } else { &e.b }; if let Some(b) = p.with { Some(w.body_name(b)) } else if let Some(o) = &p.by { Some(about::plane_name(w, o).large()) } else if p.of != 0 { let n = step(p.of)?; Some(if p.lines.is_empty() { say!("All of {n}") } else { lines_of(p.lines.len(), &n) }) } else if let [f] = &p.faces[..] && w.find_face(f).is_some() { Some(about::face_name(w, f).large()) } else { faces(p.faces.len()) } }
        (Slot::From | Slot::By, Does::Bridge(e)) => { let p = if s == Slot::From { &e.a } else { &e.b }; if let Some(e) = &p.edge { Some(about::edge_name(w, e)) } else if p.of == 0 { None } else { let n = step(p.of)?; Some(if p.line == 0 { Said::name(n) } else { say!("Line of {n}") }) } }
        (Slot::By, Does::Score(e)) => if let Some(b) = e.with { Some(w.body_name(b)) } else if let Some(o) = &e.by { Some(about::plane_name(w, o).large()) } else { let n = step(e.of)?; Some(if e.lines.is_empty() { say!("All of {n}") } else { lines_of(e.lines.len(), &n) }) }, (Slot::From, Does::Plane(e)) => Some(about::plane_name(w, &e.from).large()),
        (Slot::By, Does::Plane(e)) => e.to.as_ref().map(|o| about::plane_name(w, o).large()), (Slot::Touch, Does::Plane(e)) => e.touch.as_ref().map(|f| about::face_name(w, f).large()),
        (Slot::Line, Does::Axle(Axle { of, .. }) | Does::Point(Point { of, .. })) => of.as_ref().map(|a| axis_name(w, a)),
        (Slot::From, Does::Axle(Axle { a: on, .. }) | Does::Point(Point { on, .. })) | (Slot::By, Does::Axle(Axle { b: on, .. })) => on.as_ref().map(|o| about::plane_name(w, o).large()),
        (Slot::Points, d) => match (crate::helpers::points_in(d), crate::helpers::points_of(d)) { ([], _) => matches!(d, Does::Point(_)).then(|| say!("Middle of the space")).filter(|_| crate::helpers::points_of(d) == 1), ([p], 1) => Some(about::spot_name(w, p)), (l, n) => (l.len() >= n).then(|| say!("{n} point|{n} points", n = n)) },
        (Slot::Drawing, Does::Hole(h)) => { let n = step(h.of)?; Some(if h.dots.is_empty() { say!("All of {n}") } else { say!("{} of {n}", say!("{n} point|{n} points", n = h.dots.len())) }) }
        (Slot::On, Does::Plastic(q)) if matches!(q.on, On::Face(_)) => Some(if q.what == app_doc::plastic::What::Lip { let l = w.worked_by(w.tool.as_ref()?.step?).map(|k| k.bodies.clone()).unwrap_or_default(); body_names(w, &l).unwrap_or_else(|| say!("The two halves")) } else { about::plane_name(w, &q.on).large() }),
        (Slot::On, Does::Image(e)) => Some(about::plane_name(w, &e.on).large()), (Slot::On, Does::Simple(Simple { on, .. }) | Does::Solid(Solid { on, .. }) | Does::Norm(app_doc::norms::Norm { on, .. }) | Does::Gear(app_doc::gears::Gear { on, .. }) | Does::Shaft(app_doc::machine::Bar { on, .. }) | Does::Spring(app_doc::machine::Coil { on, .. }) | Does::Curve(Curve { on, .. }) | Does::Plate(Plate { on, .. })) => Some(about::plane_name(w, on).large()),
        (Slot::Write, Does::Letters(l)) => Some(about::plane_name(w, &l.on).large()),
        (Slot::Until, Does::Extrude(Extrude { to: To::Face(f), .. }) | Does::Simple(Simple { to: To::Face(f), .. })) => Some(about::face_name(w, f).large()),
        _ => None,
    }
}
/// A name, and below it the field that takes what is clicked.
pub fn slot(v: &V<'_>, w: &Work, d: &Does, s: Slot, name: impl ecad_say::Say) -> El {
    let t = v.t;
    let has = holds(w, d, s);
    let on = w.tool.as_ref().and_then(|t| t.slot) == Some(s);
    // only lists can be emptied, a field for one thing is simply filled anew
    let list = matches!(s, Slot::Shapes | Slot::Drawing | Slot::Folds | Slot::Way | Slot::Through | Slot::Edges | Slot::Open | Slot::Faces | Slot::Rounds | Slot::What | Slot::To | Slot::With | Slot::Bodies) || matches!((s, d), (Slot::From | Slot::By, Does::Loft(_)));
    let clear = (list && has.is_some() && !has.as_ref().is_some_and(|h| *h == EVERYTHING || *h == FIRST) && !(matches!(s, Slot::Drawing | Slot::Folds) && has.as_ref().is_some_and(|h| h.starts_with("All of")))).then(|| act(move |a| a.clear_slot(s)));
    let empty = has.is_none();
    col().kid(label(t, name)).kid(pick_field(t, ("slot", s), ink_of(t, Some(s)), has.unwrap_or_else(|| w.tool.as_ref().map_or_else(|| wants(Some(s)), |t| asks(w, t, Some(s)))), empty, on, act(move |a| a.set_slot(s)), clear))
}

/// How a surface goes over at an edge.
fn joints(t: T, key: &'static str, now: &Joint, to: impl Fn(Joint) -> Act) -> El {
    let mut e = seg(t, key, true, crate::smooth::JOINTS.iter().map(|(j, name, _)| (None, Said::known(*name), now == j, to(j.clone()))).collect()).margin(8.0, 0.0, 0.0, 0.0);
    for (k, j) in e.kids.iter_mut().zip(crate::smooth::JOINTS) { let x = std::mem::replace(k, row()); *k = x.tip(j.2, "", ""); }
    e
}
/// The same for one of both ends, and how strongly it follows the face there.
fn over(v: &V<'_>, id: u32, second: bool, r: &Rail) -> El {
    let to = move |how: Joint| set(move |d| if let Some(r) = crate::smooth::end_of(d, second) { r.how = how.clone(); });
    let k = if second && !matches!(v.a.tool_step().map(|s| &s.does), Some(Does::Match(_))) { "pull2" } else { "pull" };
    col().kid(joints(v.t, if second { "joint2" } else { "joint" }, &r.how, to)).maybe((r.how != Joint::Touch).then(|| small_num(v, say!("Strength"), crate::num::doc(id, Key::new(k))).margin(6.0, 0.0, 0.0, 0.0)))
}
/// Whether it becomes one with the surfaces around it, where there are any.
fn sewn(v: &V<'_>, w: &Work, on: bool) -> Option<El> {
    w.before.iter().any(|b| b.solid.body.sheet).then(|| switch(v.t, say!("Sew it in"), on, set(move |d| if let Does::Span(Span { sew, .. }) | Does::Net(Net { sew, .. }) = d { *sew = !on; })).margin(8.0, 0.0, 0.0, 0.0))
}

fn result(v: &V<'_>, w: &Work, now: &Blend) -> Option<El> {
    // with nothing solid before it there is nothing to choose
    if !w.solid_before() && !matches!(now, Blend::Cut | Blend::Common) || *now == Blend::Skin { return None; }
    let b = |name: Said, r: Blend| { let on = *now == r; (None, name, on, set(move |d| { if let Some(x) = d.blend_mut() { *x = r.clone(); } })) };
    Some(col().kid(label(v.t, say!("Result"))).kid(seg(v.t, "result", true, vec![b(say!("Join"), Blend::Join), b(say!("Cut"), Blend::Cut), b(say!("Intersect"), Blend::Common), b(say!("New body"), Blend::New)])))
}
/// Whether what is drawn is filled, gets a wall along its lines, or leaves only a surface.
fn makes(t: T, d: &Does) -> El {
    let now = filled(d);
    let b = |name: Said, q: Filled| (None, name, now == q, act(move |a: &mut App| a.fill(q)));
    let mut l = vec![b(say!("Solid"), Filled::Solid), b(say!("Surface"), Filled::Skin)];
    if matches!(d, Does::Extrude(_) | Does::Revolve(_)) { l.insert(1, b(say!("Wall"), Filled::Wall)); }
    seg(t, "filled", true, l).margin(8.0, 0.0, 0.0, 0.0)
}
/// On which side of its lines a wall stands.
fn stands(t: T, say: impl ecad_say::Say, now: &Stands) -> El {
    let b = |name: Said, q: Stands| { let on = *now == q; (None, name, on, set(move |d| if let Does::Extrude(Extrude { stands, .. }) | Does::Revolve(Revolve { stands, .. }) | Does::Rib(Rib { stands, .. }) | Does::Thicken(Thicken { stands, .. }) = d { *stands = q.clone(); })) };
    col().kid(label(t, say)).kid(seg(t, "stands", true, vec![b(say!("Middle"), Stands::Middle), b(say!("Inside"), Stands::In), b(say!("Outside"), Stands::Out)]))
}
/// How far something is pulled.
fn far(v: &V<'_>, w: &Work, s: &Step, to: &To, cut: bool) -> El {
    let t = v.t;
    let until = w.tool.as_ref().and_then(|t| t.slot) == Some(Slot::Until) && !matches!(to, To::Face(_));
    let mut e = col();
    if matches!(to, To::Far | To::Both | To::Two(_)) && !until {
        let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip(say!("Other way"), "", "");
        e = e.kid(big(v, s.about(Key::new("h")).0, doc(s.id, Key::new("h")), (!matches!(to, To::Both)).then_some(flip)));
        if matches!(to, To::Two(_)) { e = e.kid(small_num(v, s.about(Key::new("h2")).0, doc(s.id, Key::new("h2")))); }
    }
    let go = |to: To| act(move |a: &mut App| { let q = to.clone(); a.alter_tool(|d| if let Some(x) = d.to_mut() { *x = q; }); let k = a.tool_step().map(|s| crate::tools::slots(&s.does)).and_then(|l| l.first().copied()); if let Some(k) = k { a.set_slot(k); } });
    let c = |name: Said, on: bool, does: Act| (None, name, on && !until, does);
    let mut l = vec![c(say!("One side"), matches!(to, To::Far), go(To::Far)), c(say!("Both"), matches!(to, To::Both | To::Two(_)), go(To::Both))];
    if cut || matches!(to, To::Through) { l.push(c(say!("Through"), matches!(to, To::Through), go(To::Through))); }
    l.push((None, say!("Up to"), until || matches!(to, To::Face(_)), act(|a| a.set_slot(Slot::Until))));
    e = e.kid(label(t, say!("Direction"))).kid(seg(t, "far", true, l));
    if until || matches!(to, To::Face(_)) { e = e.kid(slot(v, w, &s.does, Slot::Until, say!("Up to this face"))); }
    if matches!(to, To::Both) { e = e.kid(row().margin(7.0, 0.0, 0.0, 2.0).kid(link(t, say!("A distance for each side"), go(To::Two(Num::from(5.0)))))); }
    if matches!(to, To::Two(_)) { e = e.kid(row().margin(7.0, 0.0, 0.0, 2.0).kid(link(t, say!("The same on both sides"), go(To::Both)))); }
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
    let place = |e: El, three: bool| e.kid(label(t, say!("Middle"))).kid(row().gap(8.0).kids(["x", "y", "z"].into_iter().take(if three { 3 } else { 2 }).map(|k| row().even().gap(6.0).kid(text(Said::name(k.to_uppercase()), size(14.0)).ink(t.ink3)).kid(a.num(n(k), "tool", How::Plain).grow(1.0)))));
    match d {
        Does::Extrude(x) => { let skin = filled(d) == Filled::Skin; e = e.kid(makes(t, d)).kid(slot(v, w, d, Slot::Shapes, if x.thin.is_some() || skin { say!("Lines") } else { say!("Shapes") })); e = e.kid(col().margin(8.0, 0.0, 0.0, 0.0).kid(far(v, w, s, &x.to, s.cuts()))); if x.thin.is_some() { e = e.kid(num("t").margin(8.0, 0.0, 0.0, 0.0)).kid(stands(t, say!("Side of the line"), &x.stands)); } e = e.kid(num("start").margin(8.0, 0.0, 0.0, 0.0)); if !skin { e = e.kid(num("taper")); } e = e.maybe(result(v, w, &x.result)); }
        Does::Revolve(x) => { let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip(say!("Other way"), "", ""); e = e.kid(makes(t, d)).kid(slot(v, w, d, Slot::Shapes, if x.thin.is_some() || filled(d) == Filled::Skin { say!("Lines") } else { say!("Shapes") })); e = e.kid(slot(v, w, d, Slot::Line, say!("Axis"))).kid(main("angle", (w.vals.num(&x.angle).unwrap_or(360.0) < 360.0).then_some(flip))); if x.thin.is_some() { e = e.kid(num("t").margin(8.0, 0.0, 0.0, 0.0)).kid(stands(t, say!("Side of the line"), &x.stands)); } e = e.maybe(result(v, w, &x.result)); }
        Does::Sweep(x) => {
            let (wire, tube) = (x.wire.is_some(), x.wall.is_some());
            let b = |name: Said, on: bool, q: (bool, bool)| (None, name, on, act(move |a: &mut App| a.sweep_what(q.0, q.1)));
            e = e.kid(seg(t, "what", true, vec![b(say!("Sketch"), !wire, (false, false)), b(say!("Wire"), wire && !tube, (true, false)), b(say!("Tube"), tube, (true, true))]).margin(8.0, 0.0, 0.0, 0.0));
            // a tube has a thickness, so it is never only a surface
            if !tube { e = e.kid(makes(t, d)); }
            if wire { e = e.kid(main("d", None)); if tube { e = e.kid(num("t")); } } else { e = e.kid(slot(v, w, d, Slot::Shapes, if filled(d) == Filled::Skin { say!("Lines") } else { say!("Shape") })); }
            e = e.kid(slot(v, w, d, Slot::Way, say!("Path")));
            if !wire { let on = x.put; e = e.kid(switch(t, say!("Put it at the start of the path"), on, set(move |d| if let Does::Sweep(x) = d { x.put = !on; })).margin(8.0, 0.0, 0.0, 0.0)); }
            if x.edges.is_empty() && w.winds(x.along) { let on = x.axial; e = e.kid(switch(t, say!("In the plane of the axis"), on, set(move |d| if let Does::Sweep(x) = d { x.axial = !on; })).margin(8.0, 0.0, 0.0, 0.0)); }
            e = e.maybe(result(v, w, &x.result));
        }
        Does::Curve(c) if c.how == Bow::Net => {
            let long = w.built.as_ref().filter(|_| w.have == w.no).and_then(|b| b.trails.get(&s.id)).map(|l| l.iter().map(|l| l.1[0].dist(l.1[1])).sum::<f64>()).map(|l| kv(t, say!("All lines together"), value(t, say!("{} mm", fmt(l, 1)))).margin(6.0, 0.0, 0.0, 0.0));
            return crate::bars::net(v, w, s, c, slot(v, w, d, Slot::On, say!("Measured from")), long);
        }
        Does::Frame(f) => return crate::bars::frame(v, w, s, f, slot(v, w, d, Slot::Drawing, say!("Lines"))),
        Does::Cap(c) => return crate::bars::cap(v, w, s, c, slot(v, w, d, Slot::Faces, say!("Ends"))),
        Does::Gusset(g) => return crate::bars::gusset(v, w, s, g, slot(v, w, d, Slot::Faces, say!("Corners"))),
        Does::Cabinet(c) => return crate::wood::cabinet(v, w, s, c, slot(v, w, d, Slot::On, say!("Placed on"))),
        Does::Chest(c) => return crate::wood::chest(v, w, s, c, slot(v, w, d, Slot::On, say!("Placed on"))),
        Does::Joinery(j) => return crate::wood::joinery(v, w, s, j, slot(v, w, d, Slot::Bodies, say!("Boards"))),
        Does::Banding(b) => return crate::wood::banding(v, w, s, b, slot(v, w, d, Slot::Faces, say!("Edges"))),
        Does::Curve(c) => e = curve(v, w, s, c),
        Does::Rib(x) => {
            let b = |name: Said, q: Grows| { let on = x.grows == q; (None, name, on, set(move |d| if let Does::Rib(x) = d { x.grows = q.clone(); })) };
            let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip(say!("Other way"), "", "");
            e = e.kid(slot(v, w, d, Slot::Shapes, say!("Lines"))).kid(main("t", None)).kid(stands(t, say!("Side of the line"), &x.stands));
            e = e.kid(label(t, say!("Grows"))).kid(row().gap(8.0).kid(seg(t, "grows", true, vec![b(say!("In the sketch"), Grows::Along), b(say!("Away from it"), Grows::Down)]).grow(1.0)).kid(flip));
            e = e.kid(num("taper").margin(8.0, 0.0, 0.0, 0.0));
        }
        Does::Project(x) => {
            let b = |name: Said, q: Print| { let on = x.how == q; (None, name, on, set(move |d| if let Does::Project(x) = d { x.how = q.clone(); })) };
            let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip(say!("Other way"), "", "");
            e = e.kid(slot(v, w, d, Slot::Drawing, say!("Sketch"))).kid(row().gap(8.0).align(Put::End).kid(slot(v, w, d, Slot::Faces, say!("Onto")).grow(1.0)).kid(flip));
            e = e.kid(label(t, say!("Leaves"))).kid(seg(t, "print", true, vec![b(say!("Lines"), Print::Lines), b(say!("Engraved"), Print::In), b(say!("Embossed"), Print::Out)]));
            if x.how != Print::Lines { e = e.kid(main("h", None)); }
        }
        Does::Loft(x) => {
            let on = x.ruled; e = e.kid(makes(t, d)).kid(slot(v, w, d, Slot::Through, if filled(d) == Filled::Skin { say!("Lines in order") } else { say!("Shapes in order") })).kid(switch(t, say!("Straight walls"), on, set(move |d| if let Does::Loft(l) = d { l.ruled = !on; })).margin(8.0, 0.0, 0.0, 0.0));
            // with something there already it can begin and end at edges of that
            if !w.before.is_empty() {
                for (second, at, name) in [(false, Slot::From, say!("Begins at edges")), (true, Slot::By, say!("Ends at edges"))] {
                    let r = if second { &x.b } else { &x.a };
                    e = e.kid(slot(v, w, d, at, name)).maybe((!r.is_empty()).then(|| over(v, s.id, second, r)));
                }
            }
            e = e.maybe(result(v, w, &x.result));
        }
        Does::Span(q) => {
            for (second, at, name, r) in [(false, Slot::From, say!("From"), &q.a), (true, Slot::By, say!("To"), &q.b)] { e = e.kid(slot(v, w, d, at, name)).maybe((!r.edges.is_empty()).then(|| over(v, s.id, second, r))); }
            e = e.kid(slot(v, w, d, Slot::Through, say!("Lines along it"))).maybe(sewn(v, w, q.sew));
        }
        Does::Net(q) => {
            e = e.kid(slot(v, w, d, Slot::Through, say!("Lines one way"))).kid(slot(v, w, d, Slot::With, say!("Lines across")));
            let order = w.built.as_ref().and_then(|b| b.step(s.id)).map(|b| b.did.order.clone()).unwrap_or_default();
            for (second, i) in crate::smooth::outer(&w.part, s.id, &order) {
                let r = if second { &q.b[i] } else { &q.a[i] };
                let key: &'static str = ["net a", "net b", "net c", "net d"][(2 * usize::from(second) + usize::from(i > 0)).min(3)];
                let to = move |how: Joint| set(move |d| if let Does::Net(q) = d && let Some(r) = (if second { &mut q.b } else { &mut q.a }).get_mut(i) { r.how = how.clone(); });
                e = e.kid(label(t, &w.rail_says(r).unwrap_or_default())).kid(joints(t, key, &r.how, to));
                if r.how != Joint::Touch { e = e.kid(small_num(v, say!("Strength"), crate::num::doc(s.id, Key(if second { "pull2" } else { "pull" }, i as u32)))); }
            }
            e = e.maybe(sewn(v, w, q.sew));
        }
        Does::Match(q) => {
            e = e.kid(slot(v, w, d, Slot::Edges, say!("Edge that moves"))).kid(slot(v, w, d, Slot::By, say!("Meets")));
            if !q.to.edges.is_empty() { e = e.kid(over(v, s.id, true, &q.to)); }
            e = e.kid(num("reach").margin(8.0, 0.0, 0.0, 0.0)).kid(para(say!("How far the bend reaches back. The rest of the surface stays as it is."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
            if !q.to.edges.is_empty() { let on = q.sew; e = e.kid(switch(t, say!("Sew them together"), on, set(move |d| if let Does::Match(q) = d { q.sew = !on; })).margin(8.0, 0.0, 0.0, 0.0)); }
        }
        Does::Untrim(_) => e = e.kid(slot(v, w, d, Slot::Edges, say!("Edges or surface"))).kid(para(say!("Holes close and borders go back to where the surface ends by itself."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)),
        Does::Simple(x) => {
            e = e.kid(slot(v, w, d, Slot::On, say!("Placed on"))).kid(col().margin(8.0, 0.0, 0.0, 0.0).kid(far(v, w, s, &x.to, s.cuts())));
            let b = |ic: &'static str, name: Said, q: Outline| { let on = x.shape == q; (Some(ic), name, on, set(move |d| if let Does::Simple(x) = d { x.shape = q.clone(); })) };
            e = e.kid(label(t, say!("Shape"))).kid(seg(t, "shape", true, vec![b("rect", say!("Box"), Outline::Rect), b("circle", say!("Round"), Outline::Circle), b("slot", say!("Slot"), Outline::Slot)])).kid(col().h(6.0));
            e = match x.shape { Outline::Rect => e.kid(num("w")).kid(num("l")).kid(num("r")), Outline::Circle => e.kid(num("d")), Outline::Slot => e.kid(num("l")).kid(num("d")) };
            e = place(e, false).maybe(result(v, w, &x.result));
        }
        Does::Solid(x) => {
            e = e.kid(slot(v, w, d, Slot::On, say!("Placed on"))).kid(main("d", None));
            if x.shape == Round3::Cone { e = e.kid(num("d2")).kid(num("h")); }
            if x.shape == Round3::Ring { e = e.kid(num("d2")); }
            e = place(e, true).maybe(result(v, w, &x.result));
        }
        Does::Plastic(q) => e = super::plastic::card(v, w, s, q),
        Does::Hole(h) => { e = col().kid(hole_kind(v, h)).kid(hole_places(v, w, s, h)); }
        Does::Round(_) | Does::Chamfer(_) => {
            e = e.kid(slot(v, w, d, Slot::Edges, say!("Edges")));
            let many = |name: Said, out: bool| low(t, name, act(move |a: &mut App| a.all_edges(out)));
            e = e.kid(row().wrap().gap(2.0).margin(6.0, -8.0, 2.0, -8.0).kid(many(say!("All outside edges"), true)).kid(many(say!("All inside edges"), false)));
            if let Does::Round(q) = d {
                let kind = |name: Said, smooth: bool| (None, name, q.vary.is_none() && q.smooth == smooth, set(move |d| if let Does::Round(q) = d { q.smooth = smooth; q.vary = None; }));
                e = e.kid(seg(t, "curve", true, vec![kind(say!("Constant"), false), kind(say!("Smooth"), true), (None, say!("Variable"), q.vary.is_some(), act(|a: &mut App| a.round_varies()))]).margin(8.0, 0.0, 0.0, 0.0));
                if q.smooth { e = e.kid(para(say!("Reflections run across it without a break. The size is how far it reaches from the edge."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
            }
            e = e.kid(main("r", None).margin(4.0, 0.0, 0.0, 0.0));
            if let Does::Round(Round { at, vary: Some(q), .. }) = d { e = changing(e, v, w, s.id, at, q); }
            if let Does::Chamfer(c) = d {
                let kind = |name: Said, on: bool, f: fn(&mut Chamfer)| (None, name, on, set(move |d| if let Does::Chamfer(c) = d { f(c); }));
                e = e.kid(seg(t, "slant", true, vec![
                    kind(say!("One size"), c.other.is_none() && c.angle.is_none(), |c| (c.other, c.angle, c.turn) = (None, None, false)),
                    kind(say!("Two"), c.other.is_some(), |c| if c.other.is_none() { (c.other, c.angle, c.turn) = (Some(c.r.clone()), None, false); }),
                    kind(say!("Angle"), c.angle.is_some(), |c| if c.angle.is_none() { (c.other, c.angle) = (None, Some(Num::from(30.0))); }),
                ]).margin(8.0, 0.0, 8.0, 0.0));
                let swap = |e: El| e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), say!("Swap sides"), set(|d| if let Does::Chamfer(c) = d { if c.angle.is_some() { c.turn = !c.turn; } else if let Some(o) = &mut c.other { std::mem::swap(&mut c.r, o); } }))));
                if c.other.is_some() { e = swap(e.kid(num("r2"))); }
                if c.angle.is_some() { e = swap(e.kid(num("angle"))); }
            }
            if let Does::Round(Round { at, ends, smooth: false, vary: None, .. }) | Does::Chamfer(Chamfer { at, ends, .. }) = d && (*ends || w.goes_on(at)) {
                let ends = *ends;
                e = e.kid(switch(t, say!("Tangent chain"), !ends, set(move |d| if let Does::Round(Round { ends: e, .. }) | Does::Chamfer(Chamfer { ends: e, .. }) = d { *e = !ends; })).margin(8.0, 0.0, 0.0, 0.0));
            }
        }
        Does::Shell(_) => e = e.kid(slot(v, w, d, Slot::Open, say!("Open faces"))).kid(main("t", None)),
        Does::Draft(_) => e = e.kid(slot(v, w, d, Slot::Faces, say!("Faces"))).kid(slot(v, w, d, Slot::Fixed, say!("Fixed at"))).kid(main("angle", None)),
        Does::Erase(_) => e = e.kid(slot(v, w, d, Slot::Faces, say!("Faces"))),
        Does::Swap(_) => e = e.kid(slot(v, w, d, Slot::Faces, say!("Faces"))).kid(slot(v, w, d, Slot::By, say!("Replace with"))),
        Does::Score(q) => {
            let (one, drawn) = (q.one, q.of != 0);
            e = e.kid(slot(v, w, d, Slot::Faces, say!("Faces"))).kid(slot(v, w, d, Slot::By, say!("Divide with")));
            if drawn {
                e = e.kid(label(t, say!("Lines go"))).kid(seg(t, "ways", true, vec![(None, say!("Both ways"), !one, set(|d| if let Does::Score(q) = d { q.one = false; })), (None, say!("One way"), one, set(|d| if let Does::Score(q) = d { q.one = true; }))]));
                if one { e = e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), say!("The other way"), set(|d| if let Does::Score(q) = d { q.flip = !q.flip; })))); }
            }
            e = e.kid(para(say!("The shape stays as it is. Each part can then be chosen by itself, to move it, to colour it or to draw on it."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
        }
        Does::Meet(q) => {
            e = e.kid(slot(v, w, d, Slot::From, say!("First"))).kid(slot(v, w, d, Slot::By, say!("Second")));
            let (n, now) = (w.built.as_ref().and_then(|b| b.step(s.id)).map_or(0, |b| b.did.choice.len()), q.which as usize);
            let pick = |i: usize| set(move |d| if let Does::Meet(q) = d { q.which = i as u32; });
            if n > 1 {
                e = e.kid(label(t, &say!("They meet in {n} curves")));
                e = e.kid(if n < 7 { seg(t, "which", true, (0..n).map(|i| (None, Said::name((i + 1).to_string()), i == now.min(n - 1), pick(i))).collect()) } else { row().gap(10.0).kid(line(&say!("Number {}", now.min(n - 1) + 1), body(), t.ink).grow(1.0)).kid(chip(t, None, say!("Next one"), pick((now + 1) % n))) });
            }
            // it helps before something is picked, and with what it is about
            if crate::tools::blank(d) || q.a.of != 0 && q.b.of != 0 { e = e.kid(para(say!("Two sketches count as two views of the curve, one from above and one from the side, for example."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
        }
        Does::Bridge(q) => {
            let both = !crate::tools::blank(d);
            for (first, p) in [(true, &q.a), (false, &q.b)] {
                let to = move |f: fn(&mut Tip)| set(move |d| if let Does::Bridge(q) = d { f(if first { &mut q.a } else { &mut q.b }) });
                e = e.kid(slot(v, w, d, if first { Slot::From } else { Slot::By }, if first { say!("First") } else { say!("Second") }));
                if both {
                    let k = |name: Said, how: Joint, f: fn(&mut Tip)| (None, name, p.how == how, to(f));
                    e = e.kid(seg(t, if first { "joint" } else { "joint2" }, true, vec![k(say!("Position"), Joint::Touch, |p| p.how = Joint::Touch), k(say!("Tangent"), Joint::Flow, |p| p.how = Joint::Flow), k(say!("Curvature"), Joint::Bend, |p| p.how = Joint::Bend)]).margin(8.0, 0.0, 0.0, 0.0));
                    if p.how != Joint::Touch { e = e.kid(num(if first { "pull" } else { "pull2" }).margin(6.0, 0.0, 0.0, 0.0)); }
                    e = e.kid(row().margin(6.0, 0.0, 6.0, 0.0).kid(chip(t, Some("flip"), say!("The other end"), to(|p| p.last = !p.last))));
                }
            }
            let on = q.whole;
            e = if both { e.kid(switch(t, say!("One curve with both"), on, set(move |d| if let Does::Bridge(q) = d { q.whole = !on; })).margin(4.0, 0.0, 0.0, 0.0)) } else { e.kid(para(say!("Both ends of the same curve close it."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)) };
        }
        Does::Push(_) => e = e.kid(slot(v, w, d, Slot::Faces, say!("Faces"))).kid(main("d", None)).kid(para(say!("Below zero they move inwards. Fillets beside them keep their radius."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)),
        Does::Sheet(_) => e = e.kid(slot(v, w, d, Slot::Faces, say!("Faces"))).kid(slot(v, w, d, Slot::Shapes, say!("Closed shapes"))).kid(num("d").margin(8.0, 0.0, 0.0, 0.0)),
        Does::Thicken(q) => e = e.kid(slot(v, w, d, Slot::Bodies, say!("Surfaces"))).kid(main("t", None)).kid(stands(t, say!("Side"), &q.stands)).maybe(result(v, w, &q.result)),
        Does::Sew(_) => e = e.kid(slot(v, w, d, Slot::Bodies, say!("Surfaces"))).kid(num("gap").margin(8.0, 0.0, 0.0, 0.0)).kid(para(say!("What closes all round becomes solid."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)),
        Does::Flex(q) => { let (s1, s2, m, n) = (slot(v, w, d, Slot::Bodies, say!("Body")), slot(v, w, d, Slot::Dir, say!("Along")), &main, &num); e = crate::flexing::fields(v, w, e, s.id, q, s1, s2, |k| m(k, None), |k| n(k)); }
        Does::Meshed(q) => { let s1 = slot(v, w, d, Slot::Bodies, if q.act == app_doc::steps::Netting::Make { say!("Bodies") } else { say!("Meshes") }); let (m, n) = (&main, &num); e = crate::nets::fields(v, w, e, q, s1, |k| m(k, None), |k| n(k)); }
        Does::Extend(_) => e = e.kid(slot(v, w, d, Slot::Edges, say!("Open edges"))).kid(main("d", None)).kid(para(say!("Below zero it ends that much earlier."), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)),
        Does::Patch(q) => {
            let each = !q.odd.is_empty();
            let kind = |name: Said, how: Joint| (None, name, !each && q.usual() == how, set(move |d| if let Does::Patch(q) = d { (q.smooth, q.bend) = (how != Joint::Touch, how == Joint::Bend); q.odd.clear(); }));
            e = e.kid(slot(v, w, d, Slot::Edges, say!("Opening"))).kid(seg(t, "meets", true, vec![kind(say!("Position"), Joint::Touch), kind(say!("Tangent"), Joint::Flow), kind(say!("Curvature"), Joint::Bend)]).margin(8.0, 0.0, 0.0, 0.0));
            // each edge in a way of its own
            let edges = w.patch_edges(q);
            if edges.len() > 1 && edges.len() < 25 {
                if each {
                    for (i, x) in edges.iter().enumerate() {
                        let (x, now) = (*x, q.how(x));
                        let (name, next) = match now { Joint::Touch => (say!("Position"), Joint::Flow), Joint::Flow => (say!("Tangent"), Joint::Bend), Joint::Bend => (say!("Curvature"), Joint::Touch) };
                        e = e.kid(row().min_h(34.0).gap(8.0).kid(line(Said::join([Said::name((i + 1).to_string()), about::edge_name(w, &x)], ". "), body(), t.ink).shrink(1.0).grow(1.0)).kid(chip(t, None, name, set(move |d| if let Does::Patch(q) = d { q.odd.retain(|o| o.0 != x); q.odd.push((x, next.clone())); })).id(("each edge", i))));
                    }
                } else {
                    let all = edges.clone();
                    e = e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(low(t, say!("Each edge its own way"), set(move |d| if let Does::Patch(q) = d { let how = q.usual(); q.odd = all.iter().map(|e| (*e, how.clone())).collect(); }))));
                }
            }
            if q.follows() { e = e.kid(main("bulge", None).margin(8.0, 0.0, 0.0, 0.0)); }
            e = e.kid(para(if q.follows() { if q.bend && !each { say!("It bends like the faces around it, so that reflections run across. More bulge makes it higher.") } else { say!("It runs on from the faces around it without a kink. More bulge makes it higher.") } } else { say!("Like a skin of soap: flat where the edges lie in one plane.") }, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
            if !q.through.is_empty() || !w.free_sketches(false).is_empty() || !w.free_curves().is_empty() { e = e.kid(slot(v, w, d, Slot::Through, say!("Runs through"))); }
            let on = q.sew;
            if w.before.iter().any(|b| b.solid.body.sheet) { e = e.kid(switch(t, say!("Sew it in"), on, set(move |d| if let Does::Patch(q) = d { q.sew = !on; })).margin(8.0, 0.0, 0.0, 0.0)); }
        }
        Does::Ruled(q) => {
            let led = q.dir.is_some();
            let (between, open) = w.stands_on(q);
            let flip = ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip(say!("Other way"), "", "");
            e = e.kid(slot(v, w, d, Slot::Edges, say!("Edges"))).kid(main("d", None));
            e = e.kid(label(t, say!("Goes by"))).kid(seg(t, "goes", true, vec![(None, say!("The face"), !led, act(|a: &mut App| { a.alter_tool(|d| if let Does::Ruled(q) = d { q.dir = None; q.flip = false; }); a.set_slot(Slot::Edges); })), (None, say!("A direction"), led, act(|a: &mut App| { a.alter_tool(|d| if let Does::Ruled(q) = d { q.dir.get_or_insert(Axis::Z); }); a.set_slot(Slot::Dir); }))]));
            if led { e = e.kid(row().gap(8.0).align(Put::End).kid(slot(v, w, d, Slot::Dir, say!("Direction")).grow(1.0)).kid(flip)); }
            e = e.kid(num("angle").margin(8.0, 0.0, 0.0, 0.0)).kid(para(if led { say!("At 0° it goes straight that way. More makes it lean outward.") } else { say!("At 0° it goes on like the face beside it, at 90° it stands upright on that.") }, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
            let (other, sew) = (q.other, q.sew);
            if between { e = e.kid(switch(t, say!("Take the other face"), other, set(move |d| if let Does::Ruled(q) = d { q.other = !other; })).margin(8.0, 0.0, 0.0, 0.0)); }
            if open { e = e.kid(switch(t, say!("Sew it on"), sew, set(move |d| if let Does::Ruled(q) = d { q.sew = !sew; })).margin(8.0, 0.0, 0.0, 0.0)); }
        }
        Does::Thread(q) => e = thread(v, w, s, q),
        Does::Letters(l) => e = words(v, w, Some(s), l),
        Does::Pattern(p) => {
            let ring = matches!(p.how, Array::Ring(_));
            e = e.kid(slot(v, w, d, Slot::What, say!("Steps or bodies"))).kid(label(t, say!("Arrangement"))).kid(seg(t, "how", true, vec![(Some("circlepattern"), say!("Circular"), ring, set(|d| if let Does::Pattern(p) = d && !matches!(p.how, Array::Ring(_)) { p.how = Array::Ring(Ring::default()); })), (Some("pattern"), say!("Rectangular"), !ring, set(|d| if let Does::Pattern(p) = d && !matches!(p.how, Array::Grid(_)) { p.how = Array::Grid(Grid::default()); }))]));
            if ring { e = e.kid(slot(v, w, d, Slot::Dir, say!("Axis"))).kid(main("n", None)).kid(num("turn")); }
            else { e = e.kid(slot(v, w, d, Slot::Dir, say!("Direction"))).kid(main("n", None)).kid(num("gap")).kid(slot(v, w, d, Slot::Dir2, say!("Second direction"))).kid(num("m").margin(8.0, 0.0, 0.0, 0.0)).kid(num("gap2")); }
            // a copy that was clicked comes first: on a small screen it would be out of sight below the others
            if !w.copies().is_empty() { let own = helper::copies(v, w, s, p); e = if w.copy_now().is_some() { col().kid(own).kid(e) } else { col().kid(e).kid(own) }; }
        }
        Does::Mirror(m) => { let on = m.join; e = e.kid(slot(v, w, d, Slot::What, say!("Steps or bodies"))).kid(slot(v, w, d, Slot::About, say!("Mirror plane"))); if !m.bodies.is_empty() { e = e.kid(switch(t, say!("Join with the original"), on, set(move |d| if let Does::Mirror(m) = d { m.join = !on; })).margin(8.0, 0.0, 0.0, 0.0)); } }
        Does::Combine(c) => {
            let (now, on) = (c.result.clone(), c.keep);
            let b = |name: Said, r: Blend| { let on = now == r; (None, name, on, set(move |d| if let Does::Combine(c) = d { c.result = r.clone(); })) };
            e = e.kid(slot(v, w, d, Slot::To, say!("Body"))).kid(slot(v, w, d, Slot::With, say!("Tool bodies"))).kid(label(t, say!("Result"))).kid(seg(t, "result", true, vec![b(say!("Join"), Blend::Join), b(say!("Cut"), Blend::Cut), b(say!("Intersect"), Blend::Common)])).kid(switch(t, say!("Keep the tool bodies"), on, set(move |d| if let Does::Combine(c) = d { c.keep = !on; })).margin(8.0, 0.0, 0.0, 0.0));
        }
        Does::Split(x) => {
            let one = x.one;
            let trim = w.tool.as_ref().is_some_and(|t| t.id == "trim");
            e = e.kid(slot(v, w, d, Slot::Bodies, if trim { say!("Surface") } else { say!("Body") })).kid(slot(v, w, d, Slot::By, if trim { say!("Trim with") } else { say!("Cut with") })).kid(label(t, say!("Keep"))).kid(seg(t, "keep", true, vec![(None, say!("Both"), !one, set(|d| if let Does::Split(x) = d { x.one = false; })), (None, say!("One side"), one, set(|d| if let Does::Split(x) = d { x.one = true; }))]));
            if one { e = e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), say!("The other side"), set(|d| if let Does::Split(x) = d { x.flip = !x.flip; })))); }
        }
        Does::Move(m) => { let (on, each) = (m.copy, m.each); e = e.kid(slot(v, w, d, Slot::Bodies, say!("Bodies"))).kid(col().h(8.0)).kid(num("x")).kid(num("y")).kid(num("z")).kid(slot(v, w, d, Slot::Dir, say!("Axis"))).kid(num("turn").margin(6.0, 0.0, 0.0, 0.0)).kid(seg(t, "sizes", true, vec![
            (None, say!("One size"), !each, set(|d| if let Does::Move(m) = d { if m.each { m.each = false; m.size = m.sx.clone(); } })),
            (None, say!("Each direction"), each, set(|d| if let Does::Move(m) = d { if !m.each { m.each = true; (m.sx, m.sy, m.sz) = (m.size.clone(), m.size.clone(), m.size.clone()); } })),
        ]).margin(8.0, 0.0, 4.0, 0.0)); e = if each { e.kid(num("sx")).kid(num("sy")).kid(num("sz")) } else { e.kid(num("scale")) }; e = e.kid(switch(t, say!("Leave a copy"), on, set(move |d| if let Does::Move(m) = d { m.copy = !on; }))); }
        Does::Plane(p) => e = helper::plane(v, w, s, p),
        Does::Axle(q) => e = helper::axle(v, w, s, q),
        Does::Point(q) => e = helper::point(v, w, s, q),
        Does::Image(q) => {
            let (id, flip, over) = (s.id, q.flip, q.over);
            let file = row().min_h(34.0).gap(10.0).kid(line(Name(&q.name), mid(), t.ink).grow(1.0)).kid(chip(t, None, say!("Another"), act(move |a| crate::dialog::base(a, move |a, p| a.bring_image(p, Some(id))))));
            let size = crate::base::size_card(v, w);
            let mut f = section(t, false).kid(slot(v, w, d, Slot::On, say!("Lies on"))).kid(num("w").margin(8.0, 0.0, 0.0, 0.0)).kid(small_num(v, say!("Height"), N::Own(crate::base::HIGH)));
            f = place(f, false).kid(num("turn").margin(6.0, 0.0, 0.0, 0.0)).kid(switch(t, say!("Mirrored"), flip, set(move |d| if let Does::Image(q) = d { q.flip = !flip; })));
            f = f.kid(label(t, say!("See-through"))).kid(crate::base::clear_seg(t, q.clear)).kid(switch(t, say!("In front of the part"), over, set(move |d| if let Does::Image(q) = d { q.over = !over; })).margin(6.0, 0.0, 0.0, 0.0));
            let trace = section(t, false).kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(btn(t, Some("sketch"), say!("Trace it"), Look::Plain, act(move |a| a.trace_image(id))).id("base trace"))).kid(para(say!("Its outlines become a sketch, with exact lines, arcs and curves."), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
            e = col().kid(e.kid(file)).kid(size).kid(trace).kid(f);
        }
        Does::Case(c) => e = super::case::fields(v, w, s, c),
        Does::Mould(q) => e = super::mould::fields(v, w, s, q, slot(v, w, d, Slot::Bodies, say!("Part"))),
        Does::Norm(n) => { let len = w.vals.num(&n.len).unwrap_or(0.0); e = crate::norms::fields(v, s, n, len, slot(v, w, d, Slot::On, say!("On"))); }
        Does::Shaft(q) => { let f = place(section(t, false).kid(slot(v, w, d, Slot::On, say!("On"))), false); e = col().kid(crate::asm::machines_view::bar_fields(v, q, num("bore"))).kid(f); }
        Does::Spring(q) => { let f = place(section(t, false).kid(slot(v, w, d, Slot::On, say!("On"))), false); e = col().kid(crate::asm::machines_view::coil_fields(t, q, &num)).kid(f); }
        Does::Gear(g) => e = crate::asm::gearing::fields(v, s, g, slot(v, w, d, Slot::On, say!("On"))),
        Does::Plate(q) => e = sheet(v, w, s, q),
        Does::Flange(q) => {
            e = e.kid(slot(v, w, d, Slot::Edges, say!("Edges"))).kid(row().margin(6.0, -8.0, 2.0, -8.0).kid(low(t, say!("All sides"), act(|a| a.all_sides()))));
            e = e.kid(main("h", Some(turned(t)))).kid(num("angle"));
            let b = |name: Said, k: Seat| (None, name, q.seat == k, set(move |d| if let Does::Flange(q) = d { q.seat = k.clone(); }));
            e = e.kid(label(t, say!("Bend position"))).kid(seg(t, "seat", true, vec![b(say!("Inside"), Seat::Inside), b(say!("Outside"), Seat::Outside), b(say!("Adjacent"), Seat::Beyond)]));
            e = e.kid(small_words(t, match q.seat { Seat::Inside => say!("The part stays as long as it is"), Seat::Outside => say!("The inner face stands where the edge was"), Seat::Beyond => say!("The bend begins at the edge") }));
            if q.edges.len() > 1 {
                let b = |name: Said, k: Corner| (None, name, q.corner == k, set(move |d| if let Does::Flange(q) = d { q.corner = k.clone(); }));
                e = e.kid(label(t, say!("Corners"))).kid(seg(t, "corner", true, vec![b(say!("Intersect"), Corner::Over), b(say!("Mitred"), Corner::Mitre), b(say!("Open", as "not closed"), Corner::Open)]));
            }
            e = e.kid(num("from").margin(8.0, 0.0, 0.0, 0.0)).kid(num("upto"));
            let own = q.r.is_some();
            e = e.kid(own_radius(v, w, own)).maybe(own.then(|| num("r")));
        }
        Does::Hem(q) => {
            e = e.kid(slot(v, w, d, Slot::Edges, say!("Edges"))).kid(row().margin(6.0, -8.0, 2.0, -8.0).kid(low(t, say!("All sides"), act(|a| a.all_sides()))));
            let b = |name: Said, k: Curl| (None, name, q.curl == k, set(move |d| if let Does::Hem(q) = d { q.curl = k.clone(); }));
            e = e.kid(seg(t, "curl", true, vec![b(say!("Closed"), Curl::Closed), b(say!("Open", as "not closed"), Curl::Open), b(say!("Teardrop"), Curl::Drop), b(say!("Rolled"), Curl::Rolled)]).margin(8.0, 0.0, 0.0, 0.0));
            e = e.kid(small_words(t, match q.curl { Curl::Closed => say!("Folded flat onto the sheet"), Curl::Open => say!("Folded back with a gap"), Curl::Drop => say!("Round, with its end on the sheet"), Curl::Rolled => say!("Rolled up like a tube") }));
            e = match q.curl { Curl::Rolled => e.kid(main("d", Some(turned(t)))).kid(num("angle")), Curl::Closed => e.kid(main("l", Some(turned(t)))), _ => e.kid(main("l", Some(turned(t)))).kid(num("d")) };
        }
        Does::Convert(q) => e = converted(v, w, s, q),
        Does::Morph(_) => {
            e = e.kid(slot(v, w, d, Slot::From, say!("Begins at"))).kid(slot(v, w, d, Slot::By, say!("Ends at"))).kid(small_words(t, say!("Two sketches with one open line each. Leave a gap in both, where the sheet is closed later")));
            e = e.kid(main("t", Some(turned(t)))).kid(num("n"));
            e = e.kid(row().min_h(30.0).gap(10.0).justify(Put::Between).kid(line(say!("K factor"), body(), t.ink2)).kid(a.num(n("k"), "tool", How::Plain)).tip(say!("K factor"), "", say!("How the metal stretches in a bend. 0.44 fits most steel and aluminium. Unfold finds it from a test strip")));
        }
        Does::Stamp(q) => e = stamped(v, w, s, q),
        Does::Fold(q) => {
            let step = q.jog.is_some();
            e = e.kid(slot(v, w, d, Slot::Folds, say!("Lines")));
            let b = |name: Said, on: bool| (None, name, step == on, set(move |d| if let Does::Fold(q) = d && q.jog.is_some() != on { q.jog = on.then(|| Num::from(10.0)); }));
            e = e.kid(seg(t, "fold", true, vec![b(say!("Bend"), false), b(say!("Jog"), true)]).margin(8.0, 0.0, 0.0, 0.0));
            let over = ib(t, "flip", false, set(|d| if let Does::Fold(q) = d { q.down = !q.down; })).tip(say!("Bend the other way"), "", "");
            e = if step { e.kid(main("jog", Some(over))).kid(num("angle")) } else { e.kid(main("angle", Some(over))) };
            let own = q.r.is_some();
            e = e.kid(own_radius(v, w, own)).maybe(own.then(|| num("r"))).kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), say!("Move the other side"), set(|d| if let Does::Fold(q) = d { q.flip = !q.flip; }))));
        }
        Does::Sketch(_) | Does::Beside(_) | Does::Clay(_) | Does::File(_) | Does::Circuit(_) => {}
    }
    e
}

// ---- sheet metal ----

pub fn small_words(t: T, s: Said) -> El { para(s, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0) }
fn turned(t: T) -> El { ib(t, "flip", false, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; })).tip(say!("Other way"), "", "") }
/// A bend that is rounder or sharper than the others of its sheet.
fn own_radius(v: &V<'_>, w: &Work, on: bool) -> El {
    // it begins with what the sheet has, so that nothing jumps
    let now = w.built.as_ref().and_then(|b| b.metals.values().next()).map_or(2.0, |m| m.r);
    switch(v.t, say!("Its own bend radius"), on, set(move |d| if let Does::Flange(Flange { r, .. }) | Does::Fold(Fold { r, .. }) = d { *r = (!on).then(|| Num::from(now)); }))
}
fn sheet(v: &V<'_>, w: &Work, s: &Step, q: &Plate) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let form = |name: Said, f: Form| (None, name, q.form == f, act(move |a: &mut App| {
        let f = f.clone();
        a.alter_tool(|d| if let Does::Plate(q) = d && q.form != f { q.form = f; (q.shapes, q.lines) = (vec![], vec![]); });
        if let Some(k) = a.tool_step().and_then(|s| crate::tools::slots(&s.does).first().copied()) { a.set_slot(k); }
    }));
    let mut e = section(t, true).kid(seg(t, "form", true, vec![form(say!("Rectangle"), Form::Rect), form(say!("Sketch"), Form::Drawn), form(say!("Bent line"), Form::Path)]).margin(8.0, 0.0, 0.0, 0.0));
    e = match q.form {
        Form::Rect => e.kid(slot(v, w, &s.does, Slot::On, say!("Placed on"))),
        Form::Drawn => e.kid(slot(v, w, &s.does, Slot::Shapes, say!("Shapes"))),
        Form::Path => e.kid(slot(v, w, &s.does, Slot::Drawing, say!("Open line"))).kid(small_words(t, say!("Every corner of the line becomes a bend"))),
    };
    e = e.kid(big(v, s.about(Key::new("t")).0, n("t"), Some(turned(t))).margin(8.0, 0.0, 0.0, 0.0));
    e = match q.form {
        Form::Rect => e.kid(num("w")).kid(num("l")).kid(label(t, say!("Middle"))).kid(row().gap(8.0).kids(["x", "y"].into_iter().map(|k| row().even().gap(6.0).kid(text(Said::name(k.to_uppercase()), size(14.0)).ink(t.ink3)).kid(v.a.num(n(k), "tool", How::Plain))))),
        Form::Path => e.kid(num("wide")), Form::Drawn => e,
    };
    col().kid(e).kid(for_bends(v, w, s, &q.rule, true))
}
/// What holds for all bends of a sheet.
fn for_bends(v: &V<'_>, w: &Work, s: &Step, r: &Rule, radius: bool) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    fn rule(d: &mut Does) -> Option<&mut Rule> { match d { Does::Plate(q) => Some(&mut q.rule), Does::Convert(q) => Some(&mut q.rule), _ => None } }
    let b = |name: Said, k: Relief| (None, name, r.relief == k, set(move |d| if let Some(r) = rule(d) { r.relief = k.clone(); }));
    let own = r.slot.is_some();
    let thick = w.vals.num(&r.t).unwrap_or(2.0);
    section(t, false).kid(head(t, say!("For all bends"))).maybe(radius.then(|| num("r")))
        .kid(row().min_h(30.0).gap(10.0).justify(Put::Between).kid(line(say!("K factor"), body(), t.ink2)).kid(v.a.num(n("k"), "tool", How::Plain)).tip(say!("K factor"), "", say!("How the metal stretches in a bend. 0.44 fits most steel and aluminium. Unfold finds it from a test strip")))
        .kid(num("gap"))
        .kid(label(t, say!("Relief beside a bend"))).kid(seg(t, "relief", true, vec![b(say!("Round"), Relief::Round), b(say!("Square"), Relief::Square), b(say!("Tear"), Relief::Tear)]))
        .maybe((r.relief != Relief::Tear).then(|| switch(t, say!("Its own width"), own, set(move |d| if let Some(r) = rule(d) { r.slot = (!own).then(|| Num::from(thick)); }))))
        .maybe((own && r.relief != Relief::Tear).then(|| num("slot")))
}
/// A solid that becomes a sheet: what stays, what is bent, and how thick it gets.
fn converted(v: &V<'_>, w: &Work, s: &Step, q: &Convert) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let mut e = section(t, true).kid(slot(v, w, &s.does, Slot::Fixed, say!("Stays where it is")));
    // a file of another program may be a sheet already: then it only learns how it bends
    if q.face.is_some_and(|f| w.is_sheet_already(&f).is_some()) {
        return col().kid(e.kid(small_words(t, say!("This is a sheet already. It keeps its shape, and now it can have flanges, forms and a flat pattern.")))).kid(for_bends(v, w, s, &q.rule, false));
    }
    e = e.kid(slot(v, w, &s.does, Slot::Edges, say!("Bends")));
    if q.face.is_some() {
        e = e.kid(small_words(t, say!("Blue edges are bent, orange ones are torn open. Click one to change it. A face that no bend leads to stays open.")));
        e = e.kid(row().margin(6.0, -8.0, 2.0, -8.0).kid(low(t, say!("All around the face"), act(|a| a.bend_around()))));
    }
    e = e.kid(big(v, s.about(Key::new("t")).0, n("t"), None).margin(8.0, 0.0, 0.0, 0.0)).kid(small_num(v, s.about(Key::new("r")).0, n("r")));
    let b = |name: Said, out: bool| (None, name, q.flip == out, set(move |d| if let Does::Convert(q) = d { q.flip = out; }));
    e = e.kid(label(t, say!("The metal lies"))).kid(seg(t, "lies", true, vec![b(say!("Inside"), false), b(say!("Around it"), true)]));
    let b = |name: Said, k: Corner| (None, name, q.corner == k, set(move |d| if let Does::Convert(q) = d { q.corner = k.clone(); }));
    e = e.kid(label(t, say!("Torn edges"))).kid(seg(t, "corner", true, vec![b(say!("Overlap"), Corner::Over), b(say!("Mitred"), Corner::Mitre), b(say!("Open"), Corner::Open)]));
    col().kid(e).kid(for_bends(v, w, s, &q.rule, false))
}
/// The six forms, each with its picture.
fn presses(t: T, now: &Press) -> El {
    let two = |l: &[Press]| row().gap(6.0).kids(l.iter().map(|p| { let (on, q) = (p == now, p.clone()); let e = row().even().min_h(34.0).pad(5.0, 2.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.stamp_as(q.clone()))).id(("press", p.name())).kid(icon(p.icon(), 20.0)).kid(line(Said::known(p.name()), size(14.0), t.ink)); if on { e.fill(t.blue_soft) } else { e.fill(t.well).hover(t.hover).press(t.press) } }).collect::<Vec<_>>());
    col().gap(6.0).margin(8.0, 0.0, 0.0, 0.0).kids(Press::ALL.chunks(2).map(two).collect::<Vec<_>>()).kid(small_words(t, Said::known(crate::forming::good_for(now))))
}
/// A form pressed into the sheet: which one, its sizes and where.
fn stamped(v: &V<'_>, w: &Work, s: &Step, q: &Stamp) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let main = if matches!(q.press, Press::Dimple | Press::Collar) { "d" } else { "l" };
    let mut e = section(t, true).kid(presses(t, &q.press)).kid(big(v, s.about(Key::new(main)).0, n(main), Some(turned(t))).margin(8.0, 0.0, 0.0, 0.0));
    for k in match q.press { Press::Dimple => &["w"][..], Press::Collar => &["h"], _ => &["w", "h"] } { e = e.kid(num(k)); }
    if !matches!(q.press, Press::Dimple | Press::Collar) { e = e.kid(num("turn")); }
    let (own, half) = (q.r.is_some(), w.built.as_ref().and_then(|b| b.metals.values().next()).map_or(1.0, |m| 0.5 * m.t));
    e = e.kid(switch(t, say!("Its own bend radius"), own, set(move |d| if let Does::Stamp(q) = d { q.r = (!own).then(|| Num::from(half)); }))).maybe(own.then(|| num("r")));
    let drawn = q.of != 0 || w.tool.as_ref().is_some_and(|t| t.slot == Some(Slot::Drawing));
    let mut p = section(t, false).kid(hole_from(t, drawn));
    if drawn {
        p = p.kid(slot(v, w, &s.does, Slot::Drawing, say!("Sketch")));
        if let Some(h) = crate::forming::places(&s.does) { let some = w.taken(&h).iter().filter(|d| d.2).count(); if some > 0 { p = p.kid(small_words(t, say!("{n} form. Click a point to leave it out or to add it. New points in the sketch get a form by themselves.|{n} forms. Click a point to leave it out or to add it. New points in the sketch get a form by themselves.", n = some))); } }
        return col().kid(e).kid(p);
    }
    col().kid(e).kid(spots(p.kid(label(t, say!("Measured on the face"))), v, w, s, q.spots.len()))

}

/// A button that stays in the background.
fn low(t: T, name: impl ecad_say::Say, does: Act) -> El { row().h(28.0).pad(8.0, 0.0).round(R2).kid(text(name, size(14.0).weight(500))).ink(t.ink2).hover(t.hover).hover_ink(t.ink).press(t.press).cursor(Cursor::Hand).click(does) }

// ---- curves in space ----

/// The radii of a round that changes its size: at the end and between, each with its place.
fn changing(mut e: El, v: &V<'_>, w: &Work, id: u32, at: &[Pick], q: &Vary) -> El {
    let (t, a) = (v.t, v.a);
    let to = |f: fn(&mut Round)| set(move |d| if let Does::Round(q) = d { f(q); });
    let end = w.has_end(at);
    if end { e = e.kid(small_num(v, say!("At the end"), doc(id, Key::new("r2")))); }
    let now = w.tool.as_ref().and_then(|t| t.spot);
    if !q.by.is_empty() { e = e.kid(label(t, say!("Between: place, radius"))); }
    for i in 0..q.by.len() {
        let k = |x: &'static str| doc(id, Key(x, i as u32));
        let r = row().id(("wide", i)).min_h(32.0).pads(0.0, 0.0, 0.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
            .kid(text((i + 1).to_string(), small().even()).ink(t.ink3).w(16.0)).kids(["at", "wide"].map(|x| a.num(k(x), "tool", How::Plain).grow(1.0)))
            .kid(ib_small(t, "close", false, act(move |a| { a.alter_tool(|d| if let Does::Round(Round { vary: Some(q), .. }) = d && i < q.by.len() { q.by.remove(i); }); if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } })).tip(say!("Take it out"), "Del", ""));
        e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    let on = q.soft;
    e = e.kid(row().wrap().gap(6.0).margin(6.0, 0.0, 2.0, 0.0).kid(chip(t, None, say!("One more radius"), act(|a: &mut App| a.round_more()))).maybe(end.then(|| chip(t, Some("flip"), say!("Other way"), to(crate::rounds::turned)))));
    e = e.kid(switch(t, say!("Soft changes"), on, if on { to(|q| if let Some(v) = &mut q.vary { v.soft = false; }) } else { to(|q| if let Some(v) = &mut q.vary { v.soft = true; }) }));
    if end { e } else { e.kid(para(say!("A rim comes back to its start, so it has no end. Tell the radii between."), size(13.0), t.ink3).margin(4.0, 0.0, 0.0, 0.0)) }
}
/// What only the point in hand has: how the line goes on from it, a corner of its own, and what it holds on to.
fn more_of(v: &V<'_>, s: &Step, c: &Curve, i: usize) -> Option<El> {
    let t = v.t;
    let to = |f: fn(&mut Stop)| set(move |d| if let Does::Curve(c) = d && let Some(s) = c.stops.get_mut(i) { f(s) });
    let mut e = col().pads(2.0, 0.0, 6.0, 20.0);
    let was = e.kids.len();
    if i < c.legs() && c.legs() > 1 {
        let on = c.is_straight(i);
        e = e.kid(line(say!("From here on"), small(), t.ink3).margin(4.0, 0.0, 4.0, 0.0)).kid(seg(t, "leg", true, vec![(None, say!("Smooth"), !on, to(|s| s.leg = Some(Leg::Smooth))), (None, say!("Straight"), on, to(|s| s.leg = Some(Leg::Straight)))]));
    }
    if c.is_corner(i) {
        if c.stops[i].round.is_some() {
            let k = Key("round", i as u32);
            e = e.kid(row().margin(4.0, 0.0, 0.0, 0.0).gap(6.0).kid(small_num(v, s.about(k).0, doc(s.id, k)).grow(1.0)).kid(ib_small(t, "close", false, to(|s| s.round = None)).tip(say!("Like the other corners"), "", "")));
        } else {
            let r = c.r.clone();
            e = e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(chip(t, None, say!("Its own corner"), set(move |d| if let Does::Curve(c) = d && let Some(s) = c.stops.get_mut(i) { s.round = Some(r.clone()); }))));
        }
    }
    if c.stops[i].tie.is_some() {
        e = e.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(chip(t, Some("link"), say!("Let go"), act(move |a: &mut App| a.stop_free(i))))).kid(para(say!("It holds on to an end here and goes with it. X, Y and Z count from there."), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0));
    }
    (e.kids.len() > was).then_some(e)
}
fn curve(v: &V<'_>, w: &Work, s: &Step, c: &Curve) -> El {
    let (a, t) = (v.a, v.t);
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let num = |k: &'static str| small_num(v, s.about(Key::new(k)).0, n(k));
    let to = |f: fn(&mut Curve)| set(move |d| if let Does::Curve(c) = d { f(c) });
    let kind = |name: Said, how: Bow| { let on = c.how == how; (None, name, on, act(move |a: &mut App| a.bend_as(how.clone()))) };
    let mut e = section(t, true).kid(seg(t, "bow", true, vec![kind(say!("Helix"), Bow::Helix), kind(say!("Spiral"), Bow::Spiral), kind(say!("Points"), Bow::Through), kind(say!("Formula"), Bow::Formula)]).margin(4.0, 0.0, 0.0, 0.0)).kid(slot(v, w, &s.does, Slot::On, if matches!(c.how, Bow::Through | Bow::Formula) { say!("Measured from") } else { say!("Around the middle of") }));
    // how long it is, once it is there
    let long = w.built.as_ref().filter(|_| w.have == w.no).and_then(|b| b.step(s.id)).filter(|d| d.is == Is::Fine).and_then(|d| d.did.way.as_ref()).map(app_engine::length);
    let long = long.map(|l| kv(t, say!("Length"), value(t, say!("{} mm", fmt(l, 2)))));
    if c.how == Bow::Formula {
        e = e.kid(row().justify(Put::Between).align(Put::End).kid(label(t, say!("Where it is for every t"))).kid(chip(t, None, say!("Examples"), act(|a: &mut App| a.laws_menu())).id("laws")));
        for (i, (name, n)) in s.laws().into_iter().enumerate() {
            let typed = field(Field {
                text: n.0.clone(), hint: say!("A sum with t"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start,
                change: Some(Rc::new(move |s| act(move |a| a.write_law(i, &s)))), enter: Some(Rc::new(|_| act(|a| { a.tool_key("Enter"); }))),
                leave: None, cancel: Some(nothing()),
            }).id(law_key(i)).h(32.0).grow(1.0);
            let more = ib_small(t, "params", false, act(move |a| a.law_menu(i))).id(("law more", i)).no_focus().tip(say!("Put something in"), "", say!("t, a parameter, or something to work out"));
            e = e.kid(row().h(34.0).pads(0.0, 4.0, 0.0, 10.0).gap(6.0).margin(if i == 0 { 4.0 } else { 6.0 }, 0.0, 0.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).hover_ring(1.0, t.blue_line).cursor(Cursor::Text)
                .click(act(move |a| { a.focus = Some(law_key(i)); a.dirty = true; })).no_focus().kid(text(Name(name), size(14.0)).ink(t.ink3)).kid(typed).kid(more));
        }
        e = e.kid(num("low").margin(8.0, 0.0, 0.0, 0.0)).kid(num("high"));
        return e.kid(para(say!("t is an angle in sin and cos, in degrees."), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)).maybe(long);
    }
    if c.how == Bow::Through {
        e = e.kid(label(t, say!("Between them"))).kid(seg(t, "straight", true, {
            // each point may go on in its own way, and this sets all of them
            let all = |s: bool| (0..c.legs()).all(|i| c.is_straight(i) == s) && (c.legs() > 0 || c.straight == s);
            let put = |s: bool| set(move |d| if let Does::Curve(c) = d { c.straight = s; for q in &mut c.stops { q.leg = None; } });
            vec![(None, say!("Smooth"), all(false), put(false)), (None, say!("Straight"), all(true), put(true))]
        }));
        if c.straight || c.stops.iter().any(|s| s.leg == Some(Leg::Straight)) { e = e.kid(num("r").margin(4.0, 0.0, 0.0, 0.0)); }
        let on = c.closed;
        e = e.kid(switch(t, say!("Closed"), on, if on { to(|c| c.closed = false) } else { to(|c| c.closed = true) })).kid(label(t, say!("Points: X, Y, Z")));
        let now = w.tool.as_ref().and_then(|t| t.spot);
        for i in 0..c.stops.len() {
            let k = |x: &'static str| doc(s.id, Key(x, i as u32));
            let r = row().id(("stop", i)).min_h(32.0).pads(0.0, 0.0, 0.0, 6.0).margin(0.0, -6.0, 0.0, -6.0).gap(4.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
                .kid(if c.stops[i].tie.is_some() { app_ui::el::icon("link", 16.0).ink(t.teal) } else { text((i + 1).to_string(), small().even()).ink(t.ink3).w(16.0) }).kids(["x", "y", "z"].map(|x| a.num(k(x), "tool", How::Plain).grow(1.0)))
                .kid(ib_small(t, "close", false, act(move |a| { a.alter_tool(|d| if let Does::Curve(c) = d && i < c.stops.len() { c.stops.remove(i); }); if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } })).tip(say!("Take it out"), "Del", ""));
            e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
            if now == Some(i) && let Some(m) = more_of(v, s, c, i) { e = e.kid(m); }
        }
        if c.stops.len() < 2 { e = e.kid(para(say!("Click where it goes: in the empty space, on the part, or on a corner. Close to an axis through the last point it goes straight along it. Drag a point to move it, and use its arrows for the height."), body(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
        return e.kid(row().margin(6.0, 0.0, 2.0, 0.0).kid(chip(t, None, say!("One more point"), act(|a: &mut App| a.stop_more())))).maybe(long);
    }
    let flip = ib(t, "flip", false, to(|c| c.flip = !c.flip)).tip(say!("Other way"), "", "");
    e = e.kid(big(v, s.about(Key::new("d")).0, n("d"), None).margin(8.0, 0.0, 0.0, 0.0));
    if c.how == Bow::Helix {
        if c.d2.is_some() { e = e.kid(num("d2")); }
        e = e.kid(row().gap(6.0).kid(num("h").grow(1.0)).kid(flip));
        e = e.kid(label(t, say!("Wound by"))).kid(seg(t, "counted", true, vec![(None, say!("Pitch"), !c.counted, to(|c| c.counted = false)), (None, say!("Turns"), c.counted, to(|c| c.counted = true))]));
        e = e.kid(num(if c.counted { "n" } else { "pitch" }).margin(4.0, 0.0, 0.0, 0.0));
        let on = c.d2.is_some();
        // half as wide, so that it is one at once
        let half = w.vals.num(&c.d).map_or_else(|_| c.d.clone(), |v| crate::tools::whole(v / 2.0));
        e = e.kid(switch(t, say!("Cone"), on, set(move |d| if let Does::Curve(c) = d { c.d2 = if on { None } else { Some(half.clone()) }; })));
    } else { e = e.kid(num("pitch")).kid(num("n")); }
    let on = c.left;
    e = e.kid(switch(t, say!("Left-handed"), on, if on { to(|c| c.left = false) } else { to(|c| c.left = true) })).kid(num("turn"));
    e.kid(label(t, say!("Middle"))).kid(row().gap(8.0).kids(["x", "y"].map(|k| row().even().gap(6.0).kid(text(Said::name(k.to_uppercase()), size(14.0)).ink(t.ink3)).kid(a.num(n(k), "tool", How::Plain).grow(1.0))))).maybe(long)
}

// ---- holes ----

/// Another screw or pipe: what the hole is for stays, as far as there is such a hole for it.
fn take_size(h: &mut Hole, name: &str) {
    h.screw = name.into();
    h.taper = None;
    match (&h.fit, screw(name)) { (_, None) => h.fit = Fit::Pipe, (Fit::Plain, _) => h.fit = Fit::Clear, (Fit::Pipe, _) => h.fit = Fit::Thread, (Fit::Insert, Some(s)) if s.insert.is_none() => h.fit = Fit::Thread, _ => {} }
}
/// What is drilled for a pipe, in a sentence.
fn piped(p: &Pipe) -> Said { if p.tapers() { say!("Drilled ⌀{} and reamed to a taper of 1 in 16, with the thread of {}. It needs a depth of {} mm. {}", fmt(p.tap, 2), p.sort.norm(), fmt(p.deep, 1), helper::pipe_told(p)) } else { say!("Drilled ⌀{}, with the thread of {}. {}", fmt(p.tap, 2), p.sort.norm(), helper::pipe_told(p)) } }
/// What is drilled, in a sentence.
fn drilled(h: &Hole, s: &Screw) -> Said {
    let d = |v: f64| Said::measure(format!("⌀{}", fmt(v, 2)));
    match (&h.fit, &h.head) {
        (Fit::Thread, _) => say!("Drilled {}, with a thread for {}.", d(s.tap), s.name),
        (Fit::Insert, _) => s.insert.map_or(Said::default(), |(w, t)| say!("Hole {} for a melt-in brass insert, which needs a depth of {} mm.", d(w), fmt(t, 1))),
        (_, Head::Sunk) => say!("Hole {} lets it through, head pocket {} × {} for {}.", d(s.clear), d(s.sunk.0), fmt(s.sunk.1, 1), if s.is_inch() { "ASME B18.3" } else { "ISO 4762" }),
        (_, Head::Cone) => say!("Hole {} lets it through, {}° cone {} for a flat head.", d(s.clear), s.lean(), d(s.cone)),
        _ => say!("Hole {} lets it through.", d(s.clear)),
    }
}

/// Writes into the hole of the open tool, or into the one the next click makes.
fn hole_set(f: impl Fn(&mut Hole) + 'static) -> Act { act(move |a| if a.tool_step().is_some() { a.alter_tool(|d| if let Does::Hole(h) = d { f(h) }); } else { f(&mut a.last.hole); }) }
fn hole_kind(v: &V<'_>, h: &Hole) -> El {
    let t = v.t;
    let own = h.fit == Fit::Plain;
    // the hole each screw would get, of the kind that is chosen
    let bore = |n: &str| match (screw(n), pipe(n)) { (Some(s), _) => match h.fit { Fit::Thread => Some(s.tap), Fit::Insert => s.insert.map(|i| i.0), _ => Some(s.clear) }.map_or(say!("no insert"), |d| Said::name(format!("⌀{}", fmt(d, 2)))), (_, Some(p)) => Said::name(format!("⌀{}", fmt(p.tap, 2))), _ => Said::default() };
    let mut e = section(t, true).kid(helper::sizes(v, &h.screw, Some((word!("Own size"), own, hole_set(|h| h.fit = Fit::Plain))), bore, |n| hole_set(move |h| take_size(h, n))));
    let c = |name: Said, on: bool, does: Act| (None, name, on, does);
    if !own && h.fit != Fit::Pipe {
        let mut l = vec![c(say!("Clearance"), h.fit == Fit::Clear, hole_set(|h| h.fit = Fit::Clear)), c(say!("Threaded"), h.fit == Fit::Thread, hole_set(|h| h.fit = Fit::Thread))];
        if screw(&h.screw).is_some_and(|s| s.insert.is_some()) { l.push(c(say!("Insert"), h.fit == Fit::Insert, hole_set(|h| h.fit = Fit::Insert))); }
        e = e.kid(label(t, say!("Hole"))).kid(seg(t, "fit", true, l));
    }
    // before the first click the numbers are those the next hole gets
    let n = |k: &'static str, own: &'static str| v.a.tool_step().map_or(N::Own(own), |s| doc(s.id, Key::new(k)));
    let name = |n: &N| v.a.info(n).map_or(Said::default(), |i| i.name);
    if own {
        let k = n("d", "hole d");
        e = e.kid(big(v, &name(&k), k, None).margin(6.0, 0.0, 0.0, 0.0));
        let on = h.taper.is_some();
        e = e.kid(switch(t, say!("Tapered"), on, hole_set(move |h| h.taper = (!on).then(|| Num::from(app_doc::sums::round4(2.0 * (0.01f64).atan().to_degrees()))))).tip(say!("Tapered"), "", say!("It gets narrower on its way in, for a taper pin or a cone")));
        if let Some(a) = &h.taper {
            let k = n("taper", word!("hole taper"));
            e = e.kid(small_num(v, &name(&k), k));
            // the ones that a reamer is made for, by how much narrower they get on their length
            let now = w_num(v, a);
            let quick = |say: Said, by: f64| { let x = app_doc::sums::round4(2.0 * (0.5 / by).atan().to_degrees()); (None, say, now.is_some_and(|n| (n - x).abs() < 1e-3), hole_set(move |h| h.taper = Some(Num::from(x)))) };
            e = e.kid(seg(t, "tapers", true, vec![quick(say!("Pin 1:50"), 50.0), quick(Said::same("1:16"), 16.0), quick(Said::same("1:10"), 10.0), quick(Said::same("1:5"), 5.0)]).margin(2.0, 0.0, 0.0, 0.0));
            let small_ = h.small;
            e = e.kid(label(t, say!("Measured at"))).kid(seg(t, "small", true, vec![c(say!("The wide end"), !small_, hole_set(|h| h.small = false)), c(say!("The narrow end"), small_, hole_set(|h| h.small = true))]));
        }
    }
    if matches!(h.fit, Fit::Plain | Fit::Clear) {
        let head = |name: Said, q: Head| { let on = h.head == q; c(name, on, hole_set(move |h| h.head = q.clone())) };
        e = e.kid(label(t, say!("Hole type"))).kid(seg_words(t, "head", vec![head(say!("Simple"), Head::None), head(say!("Counterbore"), Head::Sunk), head(say!("Countersink"), Head::Cone)]));
        if h.head != Head::None { e = e.kid(small_words(t, if h.head == Head::Sunk { say!("A step that the head sinks into") } else { say!("A cone for a flat head") })); }
        if own && h.head != Head::None { e = e.kid(col().h(4.0)); }
        for k in [(own && h.head != Head::None).then(|| n("seat", "hole seat")), (own && h.head == Head::Sunk).then(|| n("deep", "hole deep"))].into_iter().flatten() { e = e.kid(small_num(v, &name(&k), k)); }
    }
    e = e.kid(ends(v, "deep", say!("Depth"), (say!("Through"), hole_set(|h| h.h = None)), h.h.is_none(), hole_set(|h| if h.h.is_none() { h.h = Some(Num::from(10.0)); }), n("h", "hole h")));
    let says = if own { None } else { screw(&h.screw).map(|s| drilled(h, s)).or(pipe(&h.screw).map(piped)) };
    match says { Some(s) => col().kid(e).kid(section(t, false).pads(10.0, 16.0, 12.0, 16.0).kid(para(s, small(), t.ink2))), _ => e }
}
fn w_num(v: &V<'_>, n: &Num) -> Option<f64> { v.a.work()?.vals.num(n).ok() }
/// Whether holes stand where one clicks or where a sketch has its points.
fn hole_from(t: T, drawn: bool) -> El {
    col().kid(label(t, say!("Places"))).kid(seg(t, "places", true, vec![(None, say!("Where I click"), !drawn, act(|a: &mut App| a.hole_places(false))), (None, say!("Points of a sketch"), drawn, act(|a: &mut App| a.hole_places(true)))]))
}
fn hole_places(v: &V<'_>, w: &Work, s: &Step, h: &Hole) -> El {
    let t = v.t;
    let on = h.circle.is_some();
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let drawn = h.of != 0 || w.tool.as_ref().is_some_and(|t| t.slot == Some(Slot::Drawing));
    let mut e = section(t, false).kid(hole_from(t, drawn));
    if drawn {
        e = e.kid(slot(v, w, &s.does, Slot::Drawing, say!("Sketch")));
        let all = w.taken(h);
        let some = all.iter().filter(|d| d.2).count();
        if some > 0 { e = e.kid(para(say!("{}. Click a point to leave it out or to add it. New points in the sketch get a hole by themselves.", say!("{n} hole|{n} holes", n = some)), size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
        if h.of != 0 { e = e.kid(row().margin(8.0, 0.0, 2.0, 0.0).kid(chip(t, Some("flip"), say!("The other way"), hole_set(|h| h.flip = !h.flip)))); }
    }
    e = e.kid(switch(t, if drawn { say!("A circle of holes at each") } else { say!("On a circle") }, on, hole_set(move |h| h.circle = if on { None } else { Some(Circle::default()) })).margin(6.0, 0.0, 0.0, 0.0));
    if on { for k in ["n", "circle", "turn"] { e = e.kid(small_num(v, s.about(Key::new(k)).0, n(k))); } }
    if drawn { return e; }
    spots(e.kid(label(t, if on { say!("Middle of the circle") } else { say!("Measured on the face") })), v, w, s, h.spots.len())
}
/// The places that were clicked, each with its two numbers.
fn spots(mut e: El, v: &V<'_>, w: &Work, s: &Step, many: usize) -> El {
    let (a, t) = (v.a, v.t);
    let now = w.tool.as_ref().and_then(|t| t.spot);
    for i in 0..many {
        let k = |c: &'static str| doc(s.id, Key(c, i as u32));
        let r = row().id(("spot", i)).min_h(32.0).pads(0.0, 2.0, 0.0, 6.0).margin(0.0, -4.0, 0.0, -6.0).gap(6.0).round(R2).cursor(Cursor::Hand).click(act(move |a| if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }))
            .kid(text((i + 1).to_string(), small().even()).ink(t.ink3).w(16.0)).kid(a.num(k("x"), "tool", How::Plain).grow(1.0)).kid(a.num(k("y"), "tool", How::Plain).grow(1.0))
            .kid(ib_small(t, "close", false, act(move |a| { a.alter_tool(|d| if let Does::Hole(Hole { spots, .. }) | Does::Stamp(Stamp { spots, .. }) = d && i < spots.len() { spots.remove(i); }); if let Some(t) = a.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = None; } })).tip(say!("Take it out"), "Del", ""));
        e = e.kid(if now == Some(i) { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    if many == 0 { e = e.kid(para(say!("Click on the part. Each click makes one more."), body(), t.ink3)); }
    e
}

// ---- threads ----

fn thread(v: &V<'_>, w: &Work, s: &Step, q: &Thread) -> El {
    let t = v.t;
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let to = |f: fn(&mut Thread)| set(move |d| if let Does::Thread(q) = d { f(q) });
    let known = Kind::named(&q.size);
    let turns = |n: &str| match (screw(n), pipe(n)) { (Some(s), _) if !s.is_inch() => Said::measure(format!("× {}", fmt(s.pitch, 2))), (Some(s), _) => Said::measure(format!("⌀{}", fmt(s.d, 2))), (_, Some(p)) => Said::measure(format!("⌀{}", fmt(p.d, 2))), _ => Said::default() };
    let mut e = section(t, true).kid(slot(v, w, &s.does, Slot::Rounds, say!("Round face")));
    e = e.kid(helper::sizes(v, &q.size, None, turns, |name| set(move |d| if let Does::Thread(q) = d { q.size = name.into(); q.pitch = None; })));
    if let Some(p) = pipe(&q.size) { e = e.kid(small_words(t, helper::pipe_told(p))); }
    let c = |name: Said, on: bool, does: Act| (None, name, on, does);
    let whole = q.len.is_none();
    let room = w.built.as_ref().and_then(|b| b.step(s.id)).and_then(|d| d.did.threads.first()).map(|x| (x.len, x.open));
    let long = room.map_or(10.0, |r| (r.0 / 2.0).round().max(1.0));
    e = e.kid(ends(v, "long", say!("Length"), (say!("Full"), to(|q| q.len = None)), whole, set(move |d| if let Does::Thread(q) = d && q.len.is_none() { q.len = Some(Num::from(long)); }), n("len")));
    // where both ends are open it can begin at either
    if !whole || q.flip { e = e.kid(row().margin(4.0, 0.0, 2.0, 0.0).kid(chip(t, Some("flip"), say!("From the other end"), to(|q| q.flip = !q.flip)))); }
    let usual = known.map_or(1.0, |s| s.pitch);
    // inches are counted in turns
    let per = screw(&q.size).filter(|s| s.is_inch()).map(Screw::turns).or(pipe(&q.size).map(|p| say!("{} on an inch", fmt(25.4 / p.pitch, 1)))).unwrap_or_default();
    e = e.kid(label(t, say!("Hand"))).kid(seg(t, "hand", true, vec![c(say!("Right"), !q.left, to(|q| q.left = false)), c(say!("Left"), q.left, to(|q| q.left = true))]));
    e = match &q.pitch {
        Some(_) => e.kid(small_num(v, say!("Pitch"), n("pitch")).margin(8.0, 0.0, 0.0, 0.0)).kid(row().margin(4.0, 0.0, 0.0, 2.0).kid(link(t, &say!("Back to the standard {} mm", fmt(usual, 2)), to(|q| q.pitch = None)))),
        None => e.kid(kv(t, say!("Pitch"), link(t, Said::join([Said::measure(format!("{} mm", fmt(usual, 2))), if per.is_empty() { say!("standard") } else { per }], ", "), set(move |d| if let Does::Thread(q) = d { q.pitch = Some(Num::from(usual)); })).tip(say!("Another pitch"), "", say!("Fine threads have a smaller one"))).margin(8.0, 0.0, 0.0, 0.0)),
    };
    let real = q.real;
    col().kid(e).kid(section(t, false).pads(8.0, 16.0, 12.0, 16.0).kid(switch(t, say!("Cut the real thread"), real, set(move |d| if let Does::Thread(q) = d { q.real = !real; }))).kid(para(if real { say!("Every groove is there, ready for a 3D printer. It takes a moment to work out.") } else { say!("Only drawn, which is quick. A machine shop needs no more, a 3D printer does.") }, small(), t.ink3)))
}

// ---- letters ----

/// Writes into the text of the open tool, or into the one the next click puts down.
fn write(f: impl Fn(&mut Letters) + 'static) -> Act { act(move |a| a.write(|l| f(l))) }
/// What a text says: a field for every line, and what sums in it come to.
pub fn word_lines(v: &V<'_>, w: &Work, words: &str) -> El {
    let t = v.t;
    let lines: Vec<&str> = words.split('\n').collect();
    let many = lines.len() > 1;
    let mut e = section(t, true).kid(label(t, if many { say!("Lines") } else { say!("Words") }));
    for (i, q) in lines.iter().enumerate() {
        let typed = field(Field {
            text: q.to_string(), hint: if i == 0 { say!("Type the words") } else { say!("Next line") }, ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start,
            change: Some(Rc::new(move |s| act(move |a| a.write_line(i, &s)))),
            enter: Some(Rc::new(|_| act(|a| if a.mods.shift { a.more_lines() } else if a.session().is_some() { a.words_done(); a.focus = Some(app_ui::el::key("stage")); } else { a.tool_key("Enter"); }))),
            // Esc leaves the field first, and only then the tool
            leave: Some(Rc::new(|_| act(|a| a.words_done()))), cancel: Some(nothing()),
        }).id(line_key(i)).h(32.0).grow(1.0);
        let more = ib_small(t, "params", false, act(move |a| a.words_menu(i))).id(("values", i)).no_focus().tip(say!("Put in a value"), "", say!("The name of the part, the variant or a parameter. The letters follow when it changes."));
        let out = many.then(|| ib_small(t, "close", false, act(move |a| a.drop_line(i))).no_focus().tip(say!("Take it out"), "", ""));
        e = e.kid(row().h(34.0).pads(0.0, 4.0, 0.0, 10.0).gap(2.0).margin(if i == 0 { 0.0 } else { 6.0 }, 0.0, 0.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).hover_ring(1.0, t.blue_line).cursor(Cursor::Text)
            .click(act(move |a| { a.focus = Some(line_key(i)); a.dirty = true; })).no_focus().kid(typed).kid(more).maybe(out));
    }
    // a sum in braces shows what it comes to
    if words.contains('{') {
        let (say, c) = match w.part.say(&w.vals, &words) { Ok(q) => (say!("Reads \u{201c}{}\u{201d}", q.replace('\n', " / ")), t.ink2), Err(e) => (e, t.red) };
        e = e.kid(para(say, small(), c).margin(6.0, 0.0, 0.0, 0.0));
    }
    e.kid(row().margin(8.0, 0.0, 2.0, 0.0).kid(link(t, say!("Add a line"), act(|a| a.more_lines())).tip(say!("Add a line"), "Shift Enter", "")))
}
fn words(v: &V<'_>, w: &Work, s: Option<&Step>, l: &Letters) -> El {
    let (a, t) = (v.a, v.t);
    let n = |k: &'static str, own: &'static str| s.map_or(N::Own(own), |s| doc(s.id, Key::new(k)));
    let c = |name: Said, on: bool, does: Act| (None, name, on, does);
    // what it says comes first
    let mut e = word_lines(v, w, &l.words);
    if let Some(s) = s { e = e.kid(slot(v, w, &s.does, Slot::Write, say!("Placed on"))); }
    e = e.kid(big(v, say!("Letter height"), n("tall", "tall"), None).margin(8.0, 0.0, 6.0, 0.0));
    // with nothing solid beside it there is nothing to engrave
    let own = s.map_or(0, |s| s.id);
    let cut = l.result == Blend::Cut;
    if w.shown.iter().any(|b| b.solid.id.step != own) || cut && s.is_some() {
        let b = |name: Said, r: Blend| c(name, l.result == r, write(move |l| l.result = r.clone()));
        e = e.kid(label(t, say!("Result"))).kid(seg(t, "result", true, vec![b(say!("Engrave"), Blend::Cut), b(say!("Emboss"), Blend::Join), b(say!("New body"), Blend::New)]));
    }
    e = e.kid(small_num(v, if cut { say!("Depth") } else { say!("Height") }, n("h", "deep")).margin(6.0, 0.0, 0.0, 0.0));
    let b = |name: Said, q: Stroke| c(name, l.stroke == q, write(move |l| l.stroke = q.clone()));
    e = e.kid(label(t, say!("Strokes"))).kid(seg(t, "stroke", true, vec![b(say!("Thin"), Stroke::Thin), b(say!("Normal"), Stroke::Normal), b(say!("Bold"), Stroke::Bold)]));
    // a printer or a cutter has to get through the lines
    let wide = app_engine::letters::stroke(&l.stroke, w.vals.num(&l.tall).unwrap_or(0.0));
    if wide > 0.0 { let fine = wide < 0.4; e = e.kid(para(if fine { say!("Lines {} mm wide, finer than a 0.4 mm nozzle", fmt(wide, 2)) } else { say!("Lines {} mm wide", fmt(wide, 2)) }, small(), if fine { t.amber } else { t.ink3 }).margin(6.0, 0.0, 0.0, 0.0)); }
    let Some(s) = s else { return e };
    let b = |name: Said, q: Stand| { let on = l.stand == q; c(name, on, act(move |a| a.stand(q.clone()))) };
    let k = |k: &'static str| a.num(doc(s.id, Key::new(k)), "tool", How::Plain);
    col().kid(e).kid(section(t, false).kid(label(t, say!("Alignment"))).kid(seg(t, "stand", true, vec![b(say!("Left"), Stand::Left), b(say!("Middle"), Stand::Middle), b(say!("Right"), Stand::Right)]))
        .kid(row().gap(8.0).margin(8.0, 0.0, 0.0, 0.0).kids(["x", "y"].into_iter().map(|q| row().even().gap(6.0).kid(text(Said::name(q.to_uppercase()), size(14.0)).ink(t.ink3)).kid(k(q).grow(1.0)))))
        .kid(kv(t, s.about(Key::new("turn")).0, k("turn")).margin(4.0, 0.0, 0.0, 0.0)))
}

// ---- tools that only look ----

fn planes(v: &V<'_>, w: &Work) -> El {
    let t = v.t;
    let mut e = col().pads(0.0, 7.0, 10.0, 7.0);
    for (o, name, k) in [(On::Top, say!("Top plane"), "1"), (On::Front, say!("Front plane"), "2"), (On::Right, say!("Right plane"), "3")] { let q = o.clone(); e = e.kid(action(t, "plane", name, k, act(move |a| a.on_plane(o.clone()))).enter(act(move |a| if let Some(w) = a.work_mut() { w.hot_plane = Some(q.clone()); w.moved = true; })).leave(act(|a| if let Some(w) = a.work_mut() { w.hot_plane = None; w.moved = true; }))); }
    let old: Vec<&Step> = w.part.steps.iter().take(w.part.now).filter(|s| s.sketch().is_some()).map(|s| &**s).collect();
    if old.is_empty() { return e; }
    e = e.kid(row().pads(12.0, 9.0, 4.0, 9.0).kid(line(say!("Or open a sketch"), size(14.0).weight(600), t.ink2)));
    for s in old { let id = s.id; e = e.kid(action(t, "sketch", Name(&s.name), "", act(move |a| a.draw_in(id)))); }
    e
}

fn measure(v: &V<'_>, w: &Work) -> El {
    let (a, t) = (v.a, v.t);
    let Some(tool) = &w.tool else { return row() };
    let r = a.reading();
    let mut e = section(t, true);
    let end = |i: usize, name: Said| {
        let p = tool.ends.get(i);
        let words = p.map(|p| about::name(w, &p.what).large()).or_else(|| if i == 1 && !tool.ends.is_empty() { w.hot.as_ref().map(|h| about::name(w, &h.what).large()) } else { None });
        let s = if i == 0 { None } else { Some(Slot::Second) };
        col().kid(label(t, name)).kid(pick_field(t, ("end", i), ink_of(t, s), words.clone().unwrap_or(if i == 0 { say!("Click a face or an edge") } else { say!("Point at the second one") }), words.is_none(), tool.ends.len() == i, nothing(), None))
    };
    e = e.kid(end(0, say!("From"))).kid(end(1, say!("To")));
    if let Some(r) = r {
        e = e.kid(row().min_h(46.0).margin(10.0, 0.0, 0.0, 0.0).gap(10.0).justify(Put::Between).kid(line(r.say.large(), mid(), t.ink)).kid(text(Said::measure(if r.unit == "°" { format!("{}°", fmt(r.value, 3)) } else { format!("{} {}", fmt(r.value, 3), r.unit) }), size(22.0).weight(600).even()).ink(t.ink)));
        for (k, s) in r.rows { e = e.kid(kv(t, k, value(t, s))); }
    } else if let [p] = &tool.ends[..] {
        e = e.kid(col().h(8.0));
        for (k, s) in crate::measure::alone(w, &p.what) { e = e.kid(kv(t, k, value(t, s))); }
    }
    e
}

/// A large number with its unit, mm to a power, with no more digits than anybody reads.
fn power(v: f64, n: u32) -> String { let v = if v.abs() < 1e-9 { 0.0 } else { v }; let s = if v.abs() >= 1000.0 { wide(crate::trial::about5(v)) } else { fmt(v, if v.abs() < 10.0 { 3 } else { 1 }) }; match n { 4 => format!("{s} mm⁴"), 3 => format!("{s} mm³"), _ => s } }
fn section_card(v: &V<'_>, w: &Work) -> El {
    let t = v.t;
    let c = w.cut;
    let b = |name: Said, i: usize| (None, name, c.axis == i, act(move |a: &mut App| a.cut_across(i)));
    // along the part is along its longer side, whichever way it lies
    let s = w.bounds().size();
    let (along, across) = if s.x >= s.y { (1, 0) } else { (0, 1) };
    // as a beam that has this cut all along
    let stiff = w.sliced.as_ref().filter(|_| w.asm.is_none()).and_then(|s| s.stiff(c.dir())).map(|s| {
        let name = |i: usize| ["X", "Y", "Z"][i];
        let at = [s.center.x, s.center.y, s.center.z];
        let row = |k: Said, x: Said, tip: Said| kv(t, k.clone(), value(t, x)).tip(k, "", tip);
        let turned = (s.most - s.least) > 1e-6 * s.most && s.iuv.abs() > 1e-6 * s.most;
        section(t, false).kid(head(t, say!("As the section of a beam")))
            .kid(row(say!("Centre, {} and {}", name(s.u), name(s.v)), say!("{}, {}", fmt(at[s.u], 2), fmt(at[s.v], 2)), say!("The centre of area. A beam bends around lines through it.")))
            .kid(row(say!("Stiffness around {}, I", name(s.u)), power(s.iu, 4).into(), say!("Second moment of area. Twice as much bends half as far.")))
            .kid(row(say!("Stiffness around {}, I", name(s.v)), power(s.iv, 4).into(), say!("Second moment of area. Twice as much bends half as far.")))
            .maybe(turned.then(|| row(say!("Most, least"), say!("{}, {}", power(s.most, 0), power(s.least, 4)), say!("The principal ones. The stiffest axis is turned by {}° from {} to {}.", fmt(s.turn, 1), name(s.u), name(s.v)))))
            .kid(row(say!("Strength around {}, W", name(s.u)), power(s.wu, 3).into(), say!("Section modulus: the bending moment divided by it is the stress at the border.")))
            .kid(row(say!("Strength around {}, W", name(s.v)), power(s.wv, 3).into(), say!("Section modulus: the bending moment divided by it is the stress at the border.")))
            .kid(row(say!("Polar, both together"), power(s.polar(), 4).into(), say!("Polar second moment of area. It tells about twisting only for round sections.")))
    });
    let found = |f: &dyn Fn(&crate::cutting::Sliced) -> Option<Said>| value(t, w.sliced.as_ref().and_then(f).unwrap_or(Said::same("–")));
    col().kid(section(t, true).kid(label(t, say!("Direction"))).kid(seg(t, "axis", true, vec![b(say!("Along"), along), b(say!("Across"), across), b(say!("Level"), 2)]))
        .kid(big(v, say!("Position"), N::Own("cut"), None).margin(8.0, 0.0, 0.0, 0.0)))
        .kid(section(t, false).kid(kv(t, say!("Thinnest here"), found(&|s| s.thin.map(|w| say!("{} mm", fmt(w.t, 2)))))).kid(kv(t, say!("Material in the cut"), found(&|s| Some(Said::measure(format!("{} mm²", wide(s.area)))))))
        .maybe(stiff))
        .kid(section(t, false).pads(14.0, 16.0, 14.0, 16.0).kid(btn(t, None, say!("Look straight at it"), Look::Plain, act(|a| { let Some(w) = a.work() else { return }; let d = w.cut.cut().n; a.look_along(d); })))
            .kid(btn(t, None, say!("See the other side"), Look::Plain, act(|a| a.cut_other_side())).margin(8.0, 0.0, 0.0, 0.0)))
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
        if l.is_empty() { self.tell(if out { say!("There are no outside edges") } else { say!("There are no inside edges") }, None); return; }
        self.alter_tool(|d| if let Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) = d { *at = l; });
    }
}
