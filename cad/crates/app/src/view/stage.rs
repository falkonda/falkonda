//! The lit stage with the part on it, and everything that floats above it.
use ecad_say::{Said, say};
use super::V;
use super::marks::{Ink, Mark, Plate, of_step};
use crate::about;
use crate::app::App;
use crate::joins::Asks;
use crate::kit::*;
use crate::going::{line_of, took};
use crate::num::{How, N};
use crate::theme::*;
use crate::work::{Picked, Sel, Work};
use crate::worker::SHOWING;
use app_doc::steps::{Does, On};
use app_engine::Is;
use app_stage::cam::DEEP;
use app_stage::{Mode, Tris};
use app_ui::el::{Cursor, Put, Side, To, col, draw, row, stack, text};
use app_ui::geom::{Color, Pt, Rect, pt, rect, rgba};
use kern_math::{Frame, Vec2, Vec3};


/// The stage itself, and what hangs beside things on it.
pub fn stage(v: &mut V<'_>) -> (El, Vec<El>) {
    let (a, t) = (v.a, v.t);
    let room = a.stage();
    let Some(w) = a.work() else { return (stack(), vec![]) };
    if a.paper().is_some() { return super::paper::stage(v); }
    if a.nests().is_some() { return super::nest::stage(v); }
    if a.cloths().is_some_and(|p| p.flat) && a.tool().is_none() { return super::cloth::stage(v); }
    let mut over = vec![];
    let page = a.page().is_some();
    // the picture; the frame around it lies above
    let under = if page { super::picture::stage(v, w).cover().through() } else { draw(|b, n| b.stage(n.r, R3)).cover().through() };
    let mut e = stack().round(R3).clip()
        .kid(under)
        .kid(row().cover().id("stage").cursor(cursor(a)).raw(|r, _| Some(act(move |a| a.on_stage(r)))).keys().named(say!("Your part")));
    // numbers first take the place of the view tools into account
    let cube = rect(room.right() - 116.0, room.y, 116.0, 124.0 + 31.0 * beside_cube(a, w).iter().filter(|b| **b).count() as f32);
    let mut plate = Plate::new(room, &[cube]);
    if page {
    } else if a.differs().is_some() {
    } else if w.asm.is_some() && w.tool.is_none() && a.test().is_none() {
        crate::asm::stage::overlay(v, &mut plate);
    } else if a.remarks_on() && w.tool.is_none() {
        crate::remark::overlay(v, w, &mut plate);
    } else if let Some(f) = &w.film {
        let list = f.lines().into_iter().map(|pts| Mark::Path { pts, dash: false, c: t.blue, w: 2.0 }).collect();
        plate.marks(v, list);
    } else if a.laid().is_some() {
        super::metal::over(v, &mut plate);
    } else if a.prints().is_some() {
        super::print::over(v, &mut plate);
    } else if a.mills().is_some() {
        super::mill::over(v, &mut plate);
    } else if w.sketch.is_some() {
        over.extend(crate::sketch::view::overlay(v, &mut plate));
    } else if w.form.is_some() {
        crate::form::view::overlay(v, &mut plate);
    } else {
        let test = a.test().is_some() || a.makes().is_some() || a.cloths().is_some();
        if !test { planes(v, &mut plate); helpers(v, &mut plate); drawn(v, &mut plate); crate::base::over(v, &mut plate); }
        let moving = w.flight.is_some();
        // while colours are chosen nothing lies over them
        let bare = w.bare;
        if !moving && !bare && (!test || w.tool.is_some()) { let grips = crate::tools::grips(a); for g in &grips { plate.grip(v, g); } }
        if !test && !bare { let list = marks(v); plate.marks(v, list); }
        if !bare && !test { let list = crate::nets::marks(a, t); plate.marks(v, list); }
        trouble(v, &mut plate);
        if !bare { measure(v, &mut plate); }
        opened(v, &mut plate);
        names_beside(v, &mut plate);
        if !test { super::checks::over(v, &mut plate); }
        if a.cloths().is_some() { super::cloth::over(v, &mut plate); } else if a.makes().is_some() { super::make::over(v, &mut plate); } else if test { super::trial::over(v, &mut plate); } else if !bare && let Some(m) = pick_menu(v, &plate) { over.push(m); }
    }
    e = e.kid(plate.strokes(t)).kids(std::mem::take(&mut plate.els));
    if a.differs().is_some() { e = e.maybe(super::differ::busy(v)); } else if w.asm.is_some() && a.test().is_none() { e = e.maybe(crate::asm::stage::bars(v)); } else if a.laid().is_some() { e = e.maybe(super::metal::bar(v)); } else if a.prints().is_some() { e = e.maybe(super::layers::scale(v)).maybe(super::print::busy(v)); } else if a.mills().is_some() { e = e.maybe(super::mill::scale(v)).maybe(super::mill::busy(v)); } else if w.part.steps.is_empty() && w.tool.is_none() && w.sketch.is_none() { e = e.maybe(begin(v)); }
    e = e.maybe(crate::within::banner(v));
    e = e.kid(cube_box(v)).maybe((!page).then(|| view_tools(v)));
    if a.worker.building() && a.clock - w.touched > 400.0 && !w.quick { e = e.maybe(building(v)); }
    if w.asm.as_ref().is_some_and(|q| q.list) { e = e.kid(crate::asm::list::page(v)); }
    e = e.maybe(crate::bars::page(v));
    e = e.maybe(crate::asm::flat::page(v));
    // the edge of the stage: a hair line and a soft shadow at the top, as if it were let into the case
    e = e.kid(draw(move |b, n| {
        let c = if t.dark { rgba(0, 0, 0, 0.32) } else { rgba(10, 14, 18, 0.13) };
        for i in 0..4 { b.part(rect(n.r.x, n.r.y + i as f32 * 0.75, n.r.w, 0.75), 0.0, 0, c.fade(0.55 - 0.14 * i as f32)); }
    }).cover().through()).kid(row().cover().round(R3).rim(0.5, t.line).through());
    (e, over)
}

fn cursor(a: &App) -> Cursor {
    if a.grab.is_some_and(|g| g.moved && !(g.tool && a.session().is_some())) { return if a.grab.is_some_and(|g| g.tool) { Cursor::Cross } else { Cursor::Grabbing }; }
    let Some(w) = a.work() else { return Cursor::Arrow };
    if w.sketch.is_some() { return a.sketch_cursor(); }
    if w.form.is_some() { return crate::form::view::cursor(a); }
    if let Some(p) = a.page() { return if p.hand.is_some() { Cursor::Cross } else if w.hot.is_some() { Cursor::Hand } else { Cursor::Arrow }; }
    if let Some(p) = a.test().filter(|_| w.tool.is_none()) { return if p.hand.is_some() { Cursor::Cross } else if w.hot.is_some() { Cursor::Hand } else { Cursor::Arrow }; }
    if a.cloths().is_some() && w.tool.is_none() { return if w.hot.is_some() || w.hot_line.is_some() { Cursor::Hand } else { Cursor::Arrow }; }
    if a.makes().is_some() && w.tool.is_none() { return if w.hot.is_some() { Cursor::Hand } else { Cursor::Arrow }; }
    if let Some(p) = a.prints() { return if p.points() { Cursor::Hand } else { Cursor::Arrow }; }
    if a.mills().is_some() { return Cursor::Arrow; }
    if a.differs().is_some() { return if a.differ_over() { Cursor::Hand } else { Cursor::Arrow }; }
    if let Some(p) = a.laid() { return if p.hand { Cursor::Cross } else if p.on_bend() { Cursor::Hand } else { Cursor::Arrow }; }
    if let Some(q) = w.asm.as_ref().filter(|_| w.tool.is_none()) { return if q.pull.as_ref().is_some_and(|p| p.moved) || q.cables.hand.is_some_and(|h| h.moved) { Cursor::Grabbing } else if q.joining.is_some() || q.want.is_some() || q.cables.making.is_some() || a.norms_aims() || a.fasten_on() || a.remarks_on() { Cursor::Cross } else if q.cables.hot.is_some() { Cursor::Grab } else if q.hot.is_some() { Cursor::Hand } else { Cursor::Arrow }; }
    if let Some(k) = w.tool.as_ref().filter(|t| t.id == "image" && t.slot.is_none()) { return if a.at.is_some_and(|p| w.base_grabs(p)) { Cursor::Grab } else if k.base.setting { Cursor::Cross } else { Cursor::Arrow }; }
    match w.tool.as_ref().map(|t| (t.id, t.step, t.spot)) { Some(("hole" | "stamp" | "text3d", _, Some(_))) => Cursor::Grab, Some(("curve" | "net", id, _)) if w.tool.as_ref().is_some_and(|t| t.slot == Some(crate::tools::Slot::Stops)) => if a.at.is_some_and(|p| w.stop_near(p, id).is_some()) { Cursor::Grab } else { Cursor::Cross }, Some(("pattern", ..)) if a.at.is_some_and(|p| w.copy_near(p).is_some()) => Cursor::Hand, Some(("hole" | "text3d" | "norm", ..) | ("extrude", None, _)) if w.tool.as_ref().is_none_or(|t| t.slot != Some(crate::tools::Slot::Drawing)) => Cursor::Cross, Some(("meet", ..)) if a.at.is_some_and(|p| w.meeting_near(p).is_some()) => Cursor::Hand, _ => if w.hot.is_some() || w.hot_plane.is_some() || w.table.hot.is_some() { Cursor::Hand } else { Cursor::Arrow } }
}

/// Which numbers stand on the part right now.
fn marks(v: &V<'_>) -> Vec<Mark> {
    let Some(w) = v.a.work() else { return vec![] };
    if let Some(t) = &w.tool { return t.step.map(|id| of_step(v, id)).unwrap_or_default(); }
    let Some(p) = w.one() else { return vec![] };
    match &p.what {
        Sel::Step(id) => of_step(v, *id),
        Sel::Shape(id, _) | Sel::Line(id, _) => of_step(v, *id),
        // of a face only the number that moves it
        Sel::Face(f) => {
            let Some(d) = about::drive(w, f) else { return vec![] };
            let N::Doc(app_doc::At::Step(id, _)) = &d.n else { return vec![] };
            of_step(v, *id).into_iter().filter(|m| match m { Mark::Dim { n, .. } | Mark::Round { n, .. } => *n == d.n, Mark::Label { words, .. } => words.iter().any(|x| matches!(x, super::marks::Word::Num(n) | super::marks::Word::Told(n, _) if *n == d.n)), Mark::Either(two) => matches!(&two[0], Mark::Dim { n, .. } if *n == d.n), Mark::Path { .. } | Mark::Told { .. } => false }).collect()
        }
        _ => vec![],
    }
}

// ---- planes and sketches ----

fn corners(w: &Work, on: &On) -> Option<(Frame, [Vec3; 4])> {
    let f = w.frame(on)?;
    let (h, c) = (w.plane_half(), w.plane_middle(on, &f));
    Some((f, [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| f.to_world(Vec3::new(c.x + x * h, c.y + y * h, 0.0)))))
}
fn shown_planes(w: &Work) -> Vec<On> {
    let mut l = w.planes.clone();
    let mut add = |o: On| if !l.contains(&o) { l.push(o); };
    if w.wants_plane() { [On::Top, On::Front, On::Right].into_iter().for_each(&mut add); }
    if let Some(b) = &w.built { for id in b.planes.keys() { let near = w.wants_plane() || w.step_picked() == Some(*id) || w.hot_step == Some(*id) || w.tool.as_ref().and_then(|t| t.step) == Some(*id); if near || w.part.users(*id).is_empty() { add(On::Plane(*id)); } } }
    for p in &w.sel { if let Sel::Plane(o) = &p.what { add(o.clone()); } }
    if let Some(o) = &w.hot_plane { add(o.clone()); }
    if let Some(o) = w.stops_on() { add(o); }
    l
}
fn is_on(w: &Work, o: &On) -> bool { w.sel.iter().any(|p| matches!(&p.what, Sel::Plane(q) if q == o) || matches!((&p.what, o), (Sel::Step(a), On::Plane(b)) if a == b)) || w.tool.as_ref().and_then(|t| t.step).and_then(|id| w.part.step(id)).is_some_and(|s| match &s.does { Does::Mirror(m) => m.about == *o, Does::Split(m) => m.with.is_none() && m.by == *o, Does::Swap(m) => m.by.as_ref() == Some(o), Does::Score(m) => m.by.as_ref() == Some(o), Does::Meet(m) => m.a.by.as_ref() == Some(o) || m.b.by.as_ref() == Some(o), Does::Plane(m) => crate::helpers::slots(&s.does).contains(&crate::tools::Slot::From) && m.from == *o || m.how == app_doc::steps::Lies::Midway && m.to.as_ref() == Some(o), Does::Axle(m) => matches!(m.how, app_doc::steps::Rod::Cross | app_doc::steps::Rod::Square) && m.a.as_ref() == Some(o) || m.how == app_doc::steps::Rod::Cross && m.b.as_ref() == Some(o), Does::Point(m) => m.how == app_doc::steps::Mark::Cross && m.on.as_ref() == Some(o), Does::Simple(m) => m.on == *o, Does::Solid(m) => m.on == *o, Does::Norm(m) => m.on == *o, Does::Letters(m) => m.on == *o, _ => false }) }
fn planes(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    for o in shown_planes(w) {
        let Some((_, c)) = corners(w, &o) else { continue };
        let on = is_on(w, &o) || w.hot_plane.as_ref() == Some(&o);
        let ink = if on { t.blue } else { t.ink3 };
        let p: Vec<Pt> = c.iter().chain([&c[0]]).map(|q| w.seen_at(*q)).collect();
        plate.line(p.clone(), if on { 1.5 } else { 1.0 }, ink.fade(if on { 1.0 } else { 0.7 }), false);
        // the name stands in the corner that is highest on the screen, turned to nobody
        let i = (0..4).min_by(|a, b| p[*a].y.total_cmp(&p[*b].y)).unwrap_or(0);
        let m = (p[0] + p[2]) * 0.5;
        let q = m + (p[i] - m) * 0.8;
        let name = about::plane_name(w, &o);
        let k = v.wide(&name, small());
        let r = plate.room;
        let does = o.clone();
        // a name that is half out of the view comes in whole; one that is all the way out stays there
        let whole = |at: f32, long: f32, room: f32| if at + long > 0.0 && at < room { at.clamp(4.0, (room - long - 4.0).max(4.0)) } else { at };
        let (x, y) = (whole(q.x - k / 2.0 - 7.0 - r.x, k + 14.0, r.w), whole(q.y - 11.0 - r.y, 22.0, r.h));
        let deaf = v.a.tool().is_some_and(|t| matches!(t.slot, Some(crate::tools::Slot::Touch | crate::tools::Slot::Points)));
        plate.els.push(row().abs(Some(x), Some(y), None, None).h(22.0).pad(7.0, 0.0).round(R1).fill(t.float.fade(0.86)).when(deaf, |e| e.through()).when(!deaf, |e| e.cursor(Cursor::Hand).click(act(move |a| a.on_plane(does.clone())))).kid(text(name, small()).ink(if on { t.blue_ink } else { t.ink2 }).when(deaf, |e| e.through())));
    }
}

/// Axes and points with steps of their own, each with its name, and the points that the tool in hand goes by.
fn helpers(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    if w.sketch.is_some() || w.asm.is_some() || w.pale { return; }
    // where a tool has no use for one, its name lets clicks through to the part behind it
    let slot = w.tool.as_ref().map(|t| t.slot);
    let name = |plate: &mut Plate, v: &mut V<'_>, id: u32, p: Pt, on: bool, line: bool| {
        use crate::tools::Slot::{Dir, Dir2, Line, Points};
        let use_ = match slot { None => true, Some(s) => if line { matches!(s, Some(Line | Dir | Dir2)) } else { s == Some(Points) } };
        let name = w.part.step(id).map_or(String::new(), |s| s.name.clone());
        let (k, r) = (v.wide(&name, small()) + 14.0, plate.room);
        let q = pt(p.x + 9.0, p.y - 25.0);
        if !r.has(p) { return; }
        plate.els.push(row().abs(Some((q.x - r.x).min(r.w - k - 4.0).max(4.0)), Some((q.y - r.y).max(4.0)), None, None).h(22.0).pad(7.0, 0.0).round(R1).fill(t.float.fade(0.86)).when(use_, |e| e.cursor(Cursor::Hand).click(act(move |a| a.on_helper(id)))).when(!use_, |e| e.through()).kid(text(name, small()).ink(if on { t.blue_ink } else { t.ink2 }).when(!use_, |e| e.through())));
    };
    for (id, l) in w.axles() {
        let on = w.helper_on(id);
        let p = l.map(|q| w.seen_at(q));
        let c = if on { t.blue } else { t.ink3 };
        plate.line(p.to_vec(), if on { 2.0 } else { 1.25 }, c, true);
        // the name stands at the end that is higher on the screen
        let end = if p[0].y < p[1].y { p[0] } else { p[1] };
        plate.inks.push(Ink::Dot(end, 2.5, c));
        name(plate, v, id, end, on, true);
    }
    for (id, q) in w.spots3() {
        let (on, p) = (w.helper_on(id), w.seen_at(q));
        plate.inks.push(Ink::Dot(p, if on { 6.5 } else { 5.0 }, t.halo));
        plate.inks.push(Ink::Dot(p, if on { 5.0 } else { 3.5 }, if on { t.blue } else { t.ink2 }));
        name(plate, v, id, p, on, false);
    }
    let Some(tool) = &w.tool else { return };
    let ring = |plate: &mut Plate, p: Pt, r: f32, wide: f32, c: Color| plate.line((0..=24).map(|i| { let q = i as f32 / 24.0 * std::f32::consts::TAU; pt(p.x + r * q.cos(), p.y + r * q.sin()) }).collect(), wide, c, false);
    let step = tool.step.and_then(|id| w.part.step(id)).map(|s| &s.does);
    if let Some(d) = step {
        // in the order they were picked
        let l: Vec<Vec3> = crate::helpers::points_in(d).iter().filter_map(|p| w.point_of(p)).collect();
        for (i, q) in l.iter().enumerate() {
            let p = w.seen_at(*q);
            plate.inks.push(Ink::Dot(p, 6.5, t.halo));
            plate.inks.push(Ink::Dot(p, 5.0, t.blue));
            if l.len() > 1 { tag(v, plate, p + pt(10.0, 8.0), Said::name((i + 1).to_string())); }
        }
    }
    if let Some(h) = step.and_then(crate::forming::places) && h.of != 0 {
        for (_, q, taken) in w.taken(&h) {
            let p = w.seen_at(q);
            plate.spare(p, 9.0);
            plate.inks.push(Ink::Dot(p, 5.5, t.halo));
            if taken { plate.inks.push(Ink::Dot(p, 4.0, t.blue)); } else { ring(plate, p, 4.0, 1.25, t.ink2); }
        }
    }
    if let Some(Does::Pattern(q)) = step {
        let hot = a.at.and_then(|p| w.copy_near(p));
        for (i, (at, m, there)) in w.copies().into_iter().enumerate() {
            let p = w.seen_at(m);
            let (on, own) = (tool.spot == Some(i), q.other.iter().any(|o| o.at == at));
            let r = if on || hot == Some(i) { 6.0 } else { 4.5 };
            plate.spare(p, 10.0);
            plate.inks.push(Ink::Dot(p, r + 1.5, t.halo));
            if there { plate.inks.push(Ink::Dot(p, r, if own { t.orange } else { t.blue })); } else { ring(plate, p, r, 1.75, t.ink2); }
            if on { ring(plate, p, r + 4.0, 1.75, t.blue); }
        }
    }
    // the point that a click would take, and what it is
    if let Some(h) = &w.hot && let Sel::Spot(s) = &h.what {
        let p = w.seen_at(h.at);
        plate.inks.push(Ink::Dot(p, 6.0, t.halo));
        plate.inks.push(Ink::Dot(p, 4.5, t.orange));
        if !matches!(tool.id, "hole" | "stamp") { tag(v, plate, p + pt(18.0, 20.0), about::spot_name(w, s)); }
    }
}

/// Lines of the sketches that show, and the shape that is being drawn on a face.
fn drawn(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    let Some(b) = &w.built else { return };
    for id in w.sketches() {
        let Some(f) = b.flats.get(&id) else { continue };
        let near = w.step_picked() == Some(id) || w.hot_step == Some(id);
        let hot = w.hot.as_ref().map(|h| &h.what);
        // the lines that the wall in hand follows
        let wall: Vec<u32> = w.tool.as_ref().and_then(|t| t.step).and_then(|s| w.part.step(s)).and_then(|s| crate::tools::follows(&s.does, id)).map_or(vec![], |(shapes, lines)| w.lines_of(id, shapes, lines).into_iter().map(|l| l.0).collect());
        let second = w.tool.as_ref().and_then(|t| t.step).and_then(|s| w.part.step(s)).is_some_and(|s| matches!(&s.does, Does::Meet(m) if m.b.of == id));
        // points that were drawn alone have no line to show them
        for e in f.plan.sketch.entities() { if let app_doc::app_sketch::Entity::Dot { p } = &e.what && let Some(q) = f.plan.sketch.point(*p) { let q = w.seen_at(f.frame.to_world(Vec3::new(q.x, q.y, 0.0))); plate.inks.push(Ink::Dot(q, 4.5, t.halo)); plate.inks.push(Ink::Dot(q, 3.0, if near { t.blue } else { t.ink })); } }
        for (n, g) in &f.plan.every {
            if app_doc::app_sketch::EntityId::new(*n).axis().is_some() { if !matches!(w.tool.as_ref().and_then(|t| t.slot), Some(crate::tools::Slot::Line)) { continue; } }
            let help = !f.plan.lines.iter().any(|l| l.0 == *n);
            let on = matches!(hot, Some(Sel::Line(k, l)) if *k == id && l == n);
            let axis = w.tool.as_ref().and_then(|t| t.step).and_then(|s| w.part.step(s)).is_some_and(|s| matches!(&s.does, Does::Revolve(r) if r.axis == app_doc::steps::Axis::Line((id, *n))));
            let pts: Vec<Pt> = if app_doc::app_sketch::EntityId::new(*n).axis().is_some() { let r = w.reach(); let (o, d) = g.at(0.0); vec![o - d * r, o + d * r] } else { g.trace(0.0, 1.0) }.iter().map(|p| w.seen_at(f.frame.to_world(Vec3::new(p.x, p.y, 0.0)))).collect();
            let c = if axis || on && matches!(w.tool.as_ref().and_then(|t| t.slot), Some(crate::tools::Slot::Line | crate::tools::Slot::Way)) { t.orange } else if second && wall.contains(n) { t.orange } else if near || on || wall.contains(n) { t.blue } else { t.ink };
            plate.line(pts, if near || on || axis || wall.contains(n) { 2.0 } else { 1.5 }, if help && !axis { c.fade(0.6) } else { c }, help);
        }
        for q in f.plan.texts.iter().flat_map(|t| &t.1).flat_map(|l| &l.shapes) { for row in std::iter::once(&q.outer).chain(&q.holes) {
            let on = near || row.first().is_some_and(|l| wall.contains(&l.0));
            plate.line(row.iter().flat_map(|l| l.1.trace(0.0, 1.0)).map(|p| w.seen_at(f.frame.to_world(Vec3::new(p.x, p.y, 0.0)))).collect(), if on { 1.6 } else { 1.1 }, if on { t.blue } else { t.ink }, false);
        } }
    }
    let Some(tool) = &w.tool else { return };
    if let Some(d) = &tool.drawn {
        let at = |x: f64, y: f64| w.seen_at(d.frame.to_world(Vec3::new(x, y, 0.0)));
        let (lo, hi) = (Vec2::new(d.a.x.min(d.b.x), d.a.y.min(d.b.y)), Vec2::new(d.a.x.max(d.b.x), d.a.y.max(d.b.y)));
        let round = |c: Vec2, r: f64, from: f64, till: f64| -> Vec<Pt> { (0..=48).map(|i| { let a = from + (till - from) * i as f64 / 48.0; at(c.x + r * a.cos(), c.y + r * a.sin()) }).collect() };
        use app_doc::steps::Outline::*;
        use std::f64::consts::{FRAC_PI_2, PI};
        let (pts, say) = match tool.shape {
            Rect => (vec![at(lo.x, lo.y), at(hi.x, lo.y), at(hi.x, hi.y), at(lo.x, hi.y), at(lo.x, lo.y)], format!("{} × {}", fmt(hi.x - lo.x, 1), fmt(hi.y - lo.y, 1))),
            Circle => { let r = d.a.dist(d.b); (round(d.a, r, 0.0, 2.0 * PI), format!("⌀{}", fmt(2.0 * r, 1))) }
            Slot => { let (l, k) = (hi.x - lo.x, hi.y - lo.y); let r = l.min(k) / 2.0; let c = (lo + hi) * 0.5; let e = (l.max(k) / 2.0 - r).max(0.0); let mut p = round(Vec2::new(c.x + e, c.y), r, -FRAC_PI_2, FRAC_PI_2); p.extend(round(Vec2::new(c.x - e, c.y), r, FRAC_PI_2, 1.5 * PI)); let f = p[0]; p.push(f); (p, format!("{} × {}", fmt(l.max(k), 1), fmt(l.min(k), 1))) }
        };
        plate.line(pts, 2.0, t.blue, false);
        if d.a.dist(d.b) > 1e-6 { tag(v, plate, a.at.unwrap_or(plate.room.mid()) + pt(18.0, 22.0), Said::name(say)); }
    }
    for g in &tool.guides { plate.line(g.iter().map(|p| w.seen_at(*p)).collect(), 1.0, t.teal, true); }
    if tool.id == "text3d" && let Some((on, q)) = &tool.ghost && let Some(f) = w.sheet_of(on).and_then(|s| s.frame(*q)) {
        // below the letters, so that it hides none of them, but never far from the pointer
        let p = w.seen_at(f.origin());
        let foot = tool.ghost_ink.iter().flat_map(|i| i.iter().flatten()).map(|q| w.seen_at(*q)).filter(|q| (q.x - p.x).abs() < 60.0).map(|q| q.y - p.y).fold(10.0, f32::max);
        tag(v, plate, p + pt(20.0, foot.min(110.0) + 14.0), Said::name(format!("{}, {}", fmt(q.x, 2), fmt(q.y, 2))));
    }
    if tool.id == "stamp" && let Some((on, q)) = &tool.ghost && let Some(f) = w.frame(on) {
        let last = a.tool_step().and_then(|s| if let Does::Stamp(q) = &s.does { Some(q) } else { None }).unwrap_or(&a.last.stamp);
        let c = f.to_world(Vec3::new(q.x, q.y, 0.0));
        plate.line(w.stamp_line(last).iter().map(|p| w.seen_at(c + f.x() * p.x + f.y() * p.y)).collect(), 1.5, t.orange, false);
        tag(v, plate, w.seen_at(c) + pt(20.0, 24.0), Said::measure(format!("{}, {}", fmt(q.x, 2), fmt(q.y, 2))));
    }
    // where a solid is bent and where it is torn open
    if let Some(Does::Convert(q)) = a.tool_step().map(|s| &s.does) {
        let hot = a.at.filter(|_| tool.slot == Some(crate::tools::Slot::Edges)).and_then(|p| w.crease_near(q, p));
        for (i, c) in w.creases(q).iter().enumerate() {
            let (ink, wide) = (if c.bent { t.blue } else { t.orange }, if hot == Some(i) { 4.5 } else if c.bent { 3.0 } else { 2.0 });
            plate.line(c.line.iter().map(|p| w.seen_at(*p)).collect(), wide, if hot == Some(i) || c.bent { ink } else { ink.fade(0.8) }, !c.bent);
        }
    }
    if let Some(k) = crate::plastic::kind_of(tool.id) {
        // where the hooks stand, also through the walls, and where a click puts one more
        for (i, s) in w.hooks().into_iter().enumerate() { if let Some((p, _)) = s { let p = w.seen_at(p); let on = tool.spot == Some(i); plate.inks.push(Ink::Dot(p, if on { 7.5 } else { 6.0 }, t.halo)); plate.inks.push(Ink::Dot(p, if on { 6.0 } else { 4.5 }, t.blue)); } }
        if let Some(p) = tool.next { for g in &tool.guides { plate.line(g.iter().map(|p| w.seen_at(*p)).collect(), 4.0, t.teal, false); } tag(v, plate, w.seen_at(p) + pt(18.0, 22.0), say!("Hook here")); }
        if let Some((on, q)) = &tool.ghost && let Some(f) = w.frame(on) {
            let c = f.to_world(Vec3::new(q.x, q.y, 0.0));
            let r = w.worked().and_then(|w| w.size(if k == app_doc::plastic::What::Boss { "d" } else { "s" })).unwrap_or(7.0) / 2.0;
            plate.line((0..=40).map(|i| { let a = i as f64 / 40.0 * std::f64::consts::TAU; w.seen_at(c + f.x() * (r * a.cos()) + f.y() * (r * a.sin())) }).collect(), 1.5, t.blue, false);
            tag(v, plate, w.seen_at(c) + pt(20.0, 24.0), Said::name(format!("{}, {}", fmt(q.x, 2), fmt(q.y, 2))));
        }
    }
    if tool.id == "hole" {
        if let Some((on, q)) = &tool.ghost && let Some(f) = w.frame(on) {
            let last = a.tool_step().and_then(|s| if let Does::Hole(h) = &s.does { Some(h.clone()) } else { None }).unwrap_or_else(|| a.last.hole.clone());
            let d = if last.fit == app_doc::steps::Fit::Plain { w.vals.num(&last.d).unwrap_or(8.0) } else { app_doc::tables::screw(&last.screw).map_or(app_doc::tables::pipe(&last.screw).map_or(4.5, |p| p.bore(0.0)), |s| match last.fit { app_doc::steps::Fit::Thread => s.tap, app_doc::steps::Fit::Insert => s.insert.map_or(s.tap, |i| i.0), _ => s.clear }) };
            let c = f.to_world(Vec3::new(q.x, q.y, 0.0));
            let pts = (0..=40).map(|i| { let a = i as f64 / 40.0 * std::f64::consts::TAU; w.seen_at(c + f.x() * (d / 2.0 * a.cos()) + f.y() * (d / 2.0 * a.sin())) }).collect();
            plate.line(pts, 1.5, t.orange, false);
            tag(v, plate, w.seen_at(c) + pt(20.0, 24.0), Said::name(format!("{}, {}", fmt(q.x, 2), fmt(q.y, 2))));
        }
    }
    // the curve where two things meet shows through them, and faintly those it could be as well
    if let Some((l, now)) = w.meetings() {
        let hot = a.at.and_then(|p| w.meeting_near(p));
        for (i, l) in l.iter().enumerate().filter(|x| x.0 != now).chain([(now, &l[now])]) {
            let pts: Vec<Pt> = l.iter().map(|q| w.seen_at(*q)).collect();
            let (wide, c) = if i == now { (3.0, t.teal) } else if hot == Some(i) { (2.5, t.teal) } else { (1.75, t.teal.fade(0.45)) };
            plate.line(pts, wide, c, false);
        }
    }
    // what a bridge joins, the end it takes of each, and the one a click would take
    if tool.id == "bridge" && let Some(Does::Bridge(q)) = a.tool_step().map(|s| &s.does) {
        let mut dot = |p: Vec3, r: f32, c: Color| { let p = w.seen_at(p); plate.inks.push(Ink::Dot(p, r + 1.5, t.halo)); plate.inks.push(Ink::Dot(p, r, c)); };
        let all = [(&q.a, t.blue), (&q.b, t.orange)];
        for (p, c) in all { if let Some(e) = w.tip_ends(p) { dot(e[usize::from(p.last)], 5.0, c); } }
        if let Some(p) = w.tip_near() { dot(p, 4.0, if tool.slot == Some(crate::tools::Slot::By) { t.orange } else { t.blue }); }
        for (p, c) in all { if let Some(l) = w.tip_line(p) { plate.line(l.iter().map(|q| w.seen_at(*q)).collect(), 2.0, c, false); } }
    }
    crate::bars::overlay(v, plate, w, tool);
    crate::wood::overlay(v, plate, w, tool);
    if tool.id == "curve" && let Some(Does::Curve(c)) = a.tool_step().map(|s| &s.does) && c.how == app_doc::steps::Bow::Through {
        let all = w.stops(c);
        if let (Some(q), Some(l)) = (tool.next, all.last()) && let Some(f) = w.frame(&c.on) && !c.closed { plate.line(vec![w.seen_at(*l), w.seen_at(f.to_world(q))], 1.25, t.blue, true); }
        for (i, p) in all.iter().enumerate() { let p = w.seen_at(*p); let on = tool.spot == Some(i); plate.inks.push(Ink::Dot(p, if on { 6.5 } else { 5.0 }, t.halo)); plate.inks.push(Ink::Dot(p, if on { 5.0 } else { 3.5 }, if on { t.orange } else if c.stops[i].tie.is_some() { t.teal } else { t.blue })); }
        if let Some(q) = tool.next && let Some(f) = w.frame(&c.on) {
            let p = w.seen_at(f.to_world(q));
            plate.inks.push(Ink::Dot(p, 3.0, t.orange));
            // straight along an axis its length says more
            let words = match (&tool.guides[..], all.last()) { ([_], Some(o)) => say!("{} mm", fmt(f.to_world(q).dist(*o), 2)), _ => Said::name(format!("{}, {}, {}", fmt(q.x, 2), fmt(q.y, 2), fmt(q.z, 2))) };
            tag(v, plate, p + pt(20.0, 24.0), words);
        }
    }
    // the edges a round or a chamfer has used up
    if tool.step.is_some() { let c = t.blue; for l in w.picked_lines() { let p = l.iter().map(|q| w.seen_at(*q)).collect(); plate.line(p, 2.0, c, false); } }
}

/// Where several sizes stand beside each other, each has its name at a corner. The one in use is blue.
fn names_beside(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    let Some(now) = w.part.variant.filter(|_| !w.table.beside.is_empty()) else { return };
    let all: Vec<_> = w.boxes_beside().chain([(now, w.bounds())]).filter(|b| !b.1.is_empty()).collect();
    for (i, b) in all {
        let Some(name) = w.part.variants.get(i).map(|q| q.name.clone()) else { continue };
        let p = w.seen_at(Vec3::new(b.max.x, (b.min.y + b.max.y) / 2.0, b.max.z));
        let (k, r) = (v.wide(&name, small().weight(500)) + 16.0, plate.room);
        let q = pt((p.x + 26.0).min(r.right() - k - 8.0).max(r.x + 8.0), (p.y - 26.0).min(r.bottom() - 34.0).max(r.y + 8.0));
        plate.line(vec![p, q], 1.0, t.ink3, false);
        let (fill, ink) = if i == now { (t.blue, if t.dark { t.main_ink } else { rgba(255, 255, 255, 1.0) }) } else { (t.main, t.main_ink) };
        let e = row().abs(Some(q.x - r.x), Some(q.y - 25.0 - r.y), None, None).h(25.0).pad(8.0, 0.0).round(R1).fill(fill).kid(text(name, small().weight(500)).ink(ink));
        plate.els.push(if i == now { e.through() } else { e.when(w.table.hot == Some(i), |e| e.ring(2.0, t.blue)).cursor(Cursor::Hand).click(act(move |a| a.use_variant(i))) });
    }
}

/// A small dark label that says one thing.
pub fn tag(v: &mut V<'_>, plate: &mut Plate, p: Pt, s: Said) {
    let t = v.t;
    let k = v.wide(&s, small()) + 16.0;
    let r = plate.room;
    let inside = |p: Pt| (p.x.min(r.right() - k - 8.0).max(r.x + 8.0), p.y.min(r.bottom() - 34.0).max(r.y + 8.0));
    // buttons lie above it, so where one is it goes to the other side of the pointer
    let (x, y) = [p, pt(p.x - k - 40.0, p.y), pt(p.x, p.y - 74.0), pt(p.x - k - 40.0, p.y - 74.0)].map(inside).into_iter().find(|q| plate.free(rect(q.0, q.1, k, 26.0))).unwrap_or(inside(p));
    plate.els.push(row().abs(Some(x - r.x), Some(y - r.y), None, None).h(26.0).pad(8.0, 0.0).round(R2).fill(t.main).through().kid(text(s, small().even()).ink(t.main_ink)));
}

impl App {
    /// A click on the name of an axis or a point.
    pub fn on_helper(&mut self, id: u32) { if self.tool().is_some() { self.give(&Sel::Step(id)); } else { self.pick(Sel::Step(id), false); } }
    /// A click on the name of a plane.
    pub fn on_plane(&mut self, o: On) {
        if self.tool().is_some_and(|t| t.id == "sketch") { self.draw_on(o); }
        else if self.tool().is_some_and(|t| t.id == "text3d" && t.step.is_none()) { self.write_on(o, Vec2::ZERO); }
        else if self.tool().is_some() { self.give(&Sel::Plane(o)); }
        else if let On::Plane(id) = o { self.pick(Sel::Step(id), false); }
        else { self.pick(Sel::Plane(o), false); }
    }
}

/// Flat shapes on the stage: planes, closed sketches, cuts. Called before the picture is made, since it lies in the scene.
pub fn fills(w: &mut Work, t: T) {
    if let Some(b) = &w.bed { w.scene.tris = vec![Tris { v: b.words.clone(), top: false }]; return; }
    let mut v: Vec<[f32; 7]> = vec![];
    let mut top: Vec<[f32; 7]> = vec![];
    let eye = w.eye();
    let put = |out: &mut Vec<[f32; 7]>, p: Vec3, c: Color| { // a little towards the eye, so that it does not fight with the face it lies on
        let q = p + (eye.at - p).normalized().unwrap_or(eye.z) * (eye.pixel(p) * 1.5);
        out.push([q.x as f32, q.y as f32, q.z as f32, c.0[0], c.0[1], c.0[2], c.0[3]]);
    };
    for o in shown_planes(w) {
        let Some((_, c)) = corners(w, &o) else { continue };
        let hot = w.hot_plane.as_ref() == Some(&o);
        let ink = t.blue.fade(if hot { 0.2 } else if is_on(w, &o) { 0.15 } else { 0.055 });
        for i in [0, 1, 2, 0, 2, 3] { put(&mut v, c[i], ink); }
    }
    if let (Some(b), None) = (&w.built, &w.sketch) {
        let hot = w.hot.as_ref().map(|h| h.what.clone());
        let own = w.tool.as_ref().and_then(|x| x.step).and_then(|id| w.part.step(id)).filter(|s| !crate::tools::is_thin(&s.does)).and_then(|s| match &s.does { Does::Extrude(e) => Some((e.of, e.shapes.clone())), Does::Revolve(e) => Some((e.of, e.shapes.clone())), Does::Sweep(e) => Some((e.of, e.shapes.clone())), Does::Project(e) => Some((e.of, e.shapes.clone())), _ => None });
        for id in w.sketches() {
            let Some(f) = b.flats.get(&id) else { continue };
            let taken: Vec<Vec<u32>> = match &own { Some((of, l)) if *of == id => if l.is_empty() { app_engine::shape::usual_marks(&f.plan.regions).into_iter().map(|r| r.lines).collect() } else { l.iter().map(|r| r.lines.clone()).collect() }, _ => vec![] };
            for (i, r) in f.plan.regions.list.iter().enumerate() {
                let me = app_engine::shape::mark(&f.plan.regions, i).lines;
                let on = taken.contains(&me);
                let hover = matches!(&hot, Some(Sel::Shape(k, q)) if *k == id && q.lines == me) || matches!(&hot, Some(Sel::Step(k)) if *k == id);
                let picked = w.step_picked() == Some(id) || w.hot_step == Some(id) || w.sel.iter().any(|p| matches!(&p.what, Sel::Shape(k, q) if *k == id && q.lines == me));
                let c = t.blue.fade(if hover { 0.3 } else if on || picked { 0.2 } else { 0.09 });
                let ring = |o: &app_doc::app_sketch::Outline| -> Vec<Vec2> { o.sides.iter().flat_map(|s| { let mut p = s.piece.trace(0.0, 1.0); p.pop(); p }).collect() };
                let holes: Vec<Vec<Vec2>> = r.holes.iter().map(ring).collect();
                for tri in app_stage::fill::triangles(&ring(&r.outline), &holes) { for q in tri { put(&mut v, f.frame.to_world(Vec3::new(q.x, q.y, 0.0)), c); } }
            }
        }
    }
    if let Some(s) = &w.sketch { crate::sketch::view::fills(w, s, t, &mut |p, c| put(&mut top, p, c)); }
    // letters that are not in the part yet, as far as their side of the face is seen
    for (l, c) in w.inks(t) { for k in l.iter().filter(|k| (k[1] - k[0]).cross(k[2] - k[0]).dot(eye.at - k[0]) > 0.0) { for p in k { put(&mut top, *p, c); } } }
    w.scene.sheets = w.image_sheets();
    w.scene.tris = vec![Tris { v, top: false }, Tris { v: top, top: true }];
}

// ---- what goes wrong, right where it happens ----

fn trouble(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    if w.have != w.no || a.live.is_some() || a.held.is_some() { return; }
    let Some(b) = &w.built else { return };
    let own = w.tool.as_ref().and_then(|t| t.step);
    let one = if let Some(id) = own { b.step(id) } else if let Some(id) = w.step_picked() { b.step(id) } else { b.steps.iter().find(|s| matches!(s.is, Is::Fails(_))) };
    let Some(one) = one else { return };
    let Is::Fails(f) = &one.is else { return };
    if own.is_some() && w.part.step(one.id).is_some_and(|s| crate::tools::blank(&s.does)) { return; }
    let Some(at) = f.at else { return };
    let p = w.seen_at(at);
    if !plate.room.has(p) { return; }
    let name = w.part.step(one.id).map_or(String::new(), |s| s.name.clone());
    let fixes = w.mends.get(&one.id).cloned().unwrap_or_default();
    let r = plate.room;
    // it grows up from its place, and hangs below where there is no room above
    let low = p.y - r.y < 190.0;
    let q = p + pt(40.0, if low { 44.0 } else { -44.0 });
    let k = 300.0f32;
    let x = q.x.min(r.right() - k - 130.0).max(r.x + 12.0);
    plate.inks.push(Ink::Dot(p, 4.0, t.red));
    plate.line(vec![p, pt(x.max(p.x.min(x + k)), q.y)], 1.25, t.red, false);
    let id = one.id;
    let e = if low { col().abs(Some(x - r.x), Some(q.y - r.y - 8.0), None, None) } else { col().abs(Some(x - r.x), None, None, Some(r.bottom() - q.y - 8.0)) };
    let e = e.max_w(k).pad(12.0, 9.0).gap(8.0).round(R2).floats(t).ring(1.0, t.red.fade(0.6)).solid()
        .kid(marked(Said::name(format!("**{name}:**")).then(f.why.clone(), " "), size(14.0), t.ink, t.red).wrap())
        .maybe((!fixes.is_empty()).then(|| row().wrap().gap(6.0).kids(fixes.iter().take(3).map(|f| { let g = f.clone(); chip(t, None, &f.say, act(move |a| a.mend(&g))) }))));
    let e = if own.is_none() { e.click(act(move |a| a.pick(Sel::Step(id), false))).no_focus() } else { e };
    plate.els.push(e);
}

fn measure(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    let Some(r) = a.reading() else { return };
    if r.a.dist(r.b) > 1e-6 { let (p, q) = (w.seen_at(r.a), w.seen_at(r.b)); plate.line(vec![p, q], 1.5, t.orange, false); plate.inks.push(Ink::Dot(p, 3.0, t.blue)); plate.inks.push(Ink::Dot(q, 3.0, t.orange)); }
    let m = (w.seen_at(r.a) + w.seen_at(r.b)) * 0.5;
    tag(v, plate, m + pt(12.0, 10.0), Said::measure(format!("{} {}", fmt(r.value, 3), r.unit).replace(" °", "°")));
}

/// The frame of an open cut, and the thinnest place in it.
fn opened(v: &mut V<'_>, plate: &mut Plate) {
    let t = v.t;
    let Some(w) = v.a.work() else { return };
    if !w.cut.open || w.bounds().is_empty() || w.tool.as_ref().is_none_or(|t| t.id != "section") { return; }
    let (c, _) = w.cut_frame();
    plate.line([c[0], c[1], c[2], c[3], c[0]].map(|p| w.seen_at(p)).to_vec(), 1.25, t.blue, true);
    if let Some(thin) = w.sliced.as_ref().and_then(|s| s.thin) { plate.marks(v, vec![Mark::Told { a: thin.a, b: thin.b, words: fmt(thin.t, 2) }]); }
}

// ---- the small menu beside a click ----

fn pick_menu(v: &mut V<'_>, plate: &Plate) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let w = a.work()?;
    if w.tool.is_some() || w.flight.is_some() || a.grab.is_some_and(|g| g.moved) || a.held.is_some() || a.live.is_some() || a.ring.is_some() { return None; }
    let Picked { what, at } = w.one()?;
    let at = (*at)?;
    let tool = |id: &'static str| { let q = crate::table::tool(id); ib_of(t, q.icon, 32.0, 20.0, false, act(move |a| a.start(id))).tip(&q.name, q.key(), &q.say) };
    let n = a.big();
    let mut head = row().gap(6.0).pads(0.0, 4.0, 0.0, 8.0);
    let mut wide = 0.0;
    match what {
        Sel::Face(f) => { let d = about::drive(w, f)?; let name = d.say.clone(); wide += v.wide(&name, small()) + 76.0; let (n, _) = n.clone()?; head = head.kid(text(name, small()).ink(t.ink2)).kid(a.num(n, "menu", How::Plain)); }
        Sel::Edge(e) => { let l = about::edge_info(w, e)?.len; let s = say!("{} mm long", fmt(l, 2)); wide += v.wide(&s, small()) + 20.0; head = head.kid(text(s, small()).ink(t.ink2)); }
        _ => return None,
    }
    let list: Vec<El> = match what {
        Sel::Face(_) if w.bar_of(what).is_some() => vec![tool("sketch"), tool("hole"), tool("gusset"), tool("endcap")],
        Sel::Face(f) => if w.is_flat(f) { vec![tool("sketch"), tool("extrude"), tool("hole"), tool("round")] } else if w.round_of(f).is_some() { vec![tool("thread"), tool("round"), tool("chamfer"), tool("measure")] } else { vec![tool("round"), tool("chamfer"), tool("measure")] },
        _ => vec![tool("round"), tool("chamfer"), tool("measure")],
    };
    wide += list.len() as f32 * 34.0 + 34.0 + 22.0;
    let p = w.seen_at(at);
    let r = plate.room;
    if !r.has(p) { return None; }
    let b = beside(r, p, wide, n.is_some(), plate.boxes());
    Some(row().abs(Some(b.x), Some(b.y), None, None).h(b.h).pad(3.0, 3.0).gap(2.0).round(10.0).floats(t).solid().kid(head).kid(row().size(1.0, 22.0).margin(0.0, 3.0, 0.0, 3.0).fill(t.line)).kids(list)
        .kid(ib_of(t, "more", 32.0, 20.0, false, act(|a| { let p = a.at.unwrap_or(a.stage().mid()); a.ring = Some(p); })).tip(say!("More tools"), "Space", "")))
}

/// Where the small menu stands: to the right of the click and below it, or to the left if there is no room.
/// Never over a number: below it, or above if that would leave the stage.
fn beside(room: Rect, p: Pt, wide: f32, arrow: bool, taken: &[Rect]) -> Rect {
    const HIGH: f32 = 38.0;
    let (lo, up) = (room.x + 8.0, room.y + 8.0);
    let (hi, low) = ((room.right() - wide - 8.0).max(lo), (room.bottom() - HIGH - 8.0).max(up));
    let (right, left) = (p.x + if arrow { 48.0 } else { 30.0 }, p.x - 30.0 - wide);
    let x = if right > hi && left >= lo { left } else { right.clamp(lo, hi) };
    let first = (p.y + 40.0).clamp(up, low);
    let mut near: Vec<(f32, f32)> = taken.iter().filter(|b| b.right() > x - 4.0 && b.x < x + wide + 4.0).map(|b| (b.y, b.bottom())).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let over = |y: f32, b: &(f32, f32)| y < b.1 + 6.0 && y + HIGH > b.0 - 6.0;
    let mut y = first;
    for b in &near { if over(y, b) { y = b.1 + 8.0; } }
    if y > low {
        y = first;
        for b in near.iter().rev() { if over(y, b) { y = b.0 - 8.0 - HIGH; } }
    }
    rect(x, y.clamp(up, low), wide, HIGH)
}

// ---- the view cube ----

const FACES: [(Said, Vec3, Vec3, Vec3); 6] = {
    const fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3 { x, y, z } }
    [(say!("Top"), v(0.0, 0.0, 1.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)), (say!("Bottom"), v(0.0, 0.0, -1.0), v(1.0, 0.0, 0.0), v(0.0, -1.0, 0.0)), (say!("Front"), v(0.0, -1.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)), (say!("Back"), v(0.0, 1.0, 0.0), v(-1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)), (say!("Right"), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0)), (say!("Left"), v(-1.0, 0.0, 0.0), v(0.0, -1.0, 0.0), v(0.0, 0.0, 1.0))]
};
/// The field of the cube at a place: which face and where on it, from −1 to 1.
fn field_at(w: &Work, m: Pt, p: Pt) -> Option<(usize, i32, i32)> {
    let e = w.eye();
    let q = p - m;
    let (sx, sy) = (q.x as f64 / 25.0, -q.y as f64 / 25.0);
    FACES.iter().enumerate().filter(|(_, f)| f.1.dot(e.z) > 0.02).find_map(|(i, f)| {
        // the ray through the place meets the face
        let k = (1.0 - (e.x * sx + e.y * sy).dot(f.1)) / e.z.dot(f.1);
        let h = e.x * sx + e.y * sy + e.z * k;
        let (a, b) = (h.dot(f.2), h.dot(f.3));
        let cell = |v: f64| if v < -0.64 { -1 } else if v > 0.64 { 1 } else { 0 };
        (a.abs() <= 1.0 && b.abs() <= 1.0).then(|| (i, cell(a), cell(b)))
    })
}
/// The sides by name, and where they look.
pub fn sides() -> impl Iterator<Item = (Said, Vec3)> { FACES.into_iter().map(|f| (f.0, f.1)).chain(std::iter::once((say!("Corner"), FACES[0].1 + FACES[2].1 + FACES[4].1))) }
fn along((i, a, b): (usize, i32, i32)) -> Vec3 { let f = &FACES[i]; f.1 + f.2 * a as f64 + f.3 * b as f64 }

fn cube_box(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    let e = w.eye();
    let (x, y, z) = (e.x, e.y, e.z);
    let r = a.stage();
    let m = pt(r.right() - 12.0 - 46.0, r.y + 10.0 + 46.0);
    let hot = a.at.filter(|p| rect(m.x - 46.0, m.y - 46.0, 92.0, 92.0).has(*p)).and_then(|p| field_at(w, m, p)).filter(|_| a.grab.is_none());
    let letters = crate::letter::all();
    let paint = draw(move |b, n| {
        let c = n.r.mid();
        let see = |p: Vec3| pt(c.x + (p.dot(x) * 25.0) as f32, c.y - (p.dot(y) * 25.0) as f32);
        // the shadow it stands in
        b.shadow(rect(c.x - 24.0, c.y + 14.0, 48.0, 16.0), 8.0, pt(0.0, 6.0), 16.0, rgba(0, 0, 0, if t.dark { 0.4 } else { 0.14 }));
        for (i, (name, n3, u, up)) in FACES.iter().enumerate() {
            let facing = n3.dot(z);
            if facing <= 0.02 { continue; }
            let bright = 0.86 + 0.14 * (0.5 * n3.z + 0.5 * facing).max(0.0) as f32;
            let base = if t.dark { 0.30 } else { 1.0 };
            let k = if t.dark { base * (0.7 + 0.55 * (bright - 0.86) / 0.14) } else { bright };
            let col = Color([k, k, k * if t.dark { 1.04 } else { 0.998 }, 1.0]);
            let at = |s: f64, r: f64| see(*n3 + *u * s + *up * r);
            b.slab(at(-1.0, -1.0), at(1.0, -1.0), at(-1.0, 1.0), col);
            if let Some((j, p, q)) = hot && j == i {
                let span = |k: i32| match k { -1 => (-1.0, -0.64), 1 => (0.64, 1.0), _ => (-0.64, 0.64) };
                let ((s0, s1), (r0, r1)) = (span(p), span(q));
                b.slab(at(s0, r0), at(s1, r0), at(s0, r1), t.blue.fade(0.34));
            }
            let edge = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0), at(-1.0, -1.0)];
            b.lines(&edge, 1.0, t.line);
            // the name lies on the face and turns with it
            let set = |s: &str| { let (rows, wide) = letters.lines(s); (rows, wide, 0.044 * (8.6 / wide.max(8.6) * 4.6).min(1.0) as f64) };
            let name = app_ui::tongue::shown(name);
            let (mut rows, mut wide, mut k) = set(&name);
            // on a side seen from its edge the letters are set wider and with thinner strokes, or they run into each other.
            // Where even that leaves no room for them the first one stands for all
            let (a, h) = ((u.dot(x), u.dot(y)), (up.dot(x), up.dot(y)));
            let tall = h.0.hypot(h.1).max(0.05);
            let broad = (a.0 * h.1 - a.1 * h.0).abs() / tall;
            let slim = broad / tall;
            let room = |k: f64, wide: f32| (1.0 / slim.max(0.05)).min(1.6 / (k * wide as f64)).max(1.0);
            let mut apart = room(k, wide);
            if broad * 25.0 * k * wide as f64 * apart * (b.scale() as f64) < 4.7 * name.chars().count() as f64 { (rows, wide, k) = set(&name.chars().take(1).collect::<String>()); apart = room(k, wide).min(1.8); }
            let thick = (slim * apart * 1.25).clamp(0.72, 1.0) as f32 * 1.2;
            for l in rows { let pts: Vec<Pt> = l.iter().map(|p| at((p[0] - wide / 2.0) as f64 * k * apart, (5.0 - p[1]) as f64 * k)).collect(); b.lines(&pts, thick, t.ink2.fade((facing as f32 * 2.4).min(1.0))); }
        }
    }).cover().through();
    let say = hot.map(|h| { let d = along(h); let n = [d.x, d.y, d.z].iter().filter(|v| v.abs() > 0.5).count(); if n == 1 { [say!("Look at the top"), say!("Look at the bottom"), say!("Look at the front"), say!("Look at the back"), say!("Look at the right"), say!("Look at the left")][h.0].clone() } else if n == 2 { say!("Look along this edge") } else { say!("Look from this corner") } }).unwrap_or_else(|| say!("Drag to turn, click a side to look at it"));
    row().abs(Some(m.x - 46.0 - r.x), Some(m.y - 46.0 - r.y), None, None).size(92.0, 92.0).id("cube").cursor(if hot.is_some() { Cursor::Hand } else { Cursor::Grab }).kid(paint).tip(say, "", "")
        .raw(move |q, _| Some(act(move |a| a.on_cube(q, m)))).click(act(|a| a.cube_menu())).is(app_ui::el::Is::Button).named(say!("View from a side"))
}

impl App {
    pub fn on_cube(&mut self, r: app_ui::el::Raw, m: Pt) {
        use app_ui::el::Raw;
        match r {
            Raw::Move(p, _) => self.at = Some(p),
            Raw::Leave => self.at = None,
            Raw::Drag(d) if d.moved => { let Some(w) = self.work_mut() else { return }; let c = w.scene.cam.t; w.flight = None; w.scene.cam.orbit(d.by.x as f64 * 1.5, d.by.y as f64 * 1.5, c); w.own_view = false; w.moved = true; }
            Raw::Up(d) if !d.moved => { let Some(h) = self.work().and_then(|w| field_at(w, m, d.at)) else { return }; self.look_along(along(h)); }
            Raw::Wheel(..) => self.on_stage(r),
            _ => self.still = true,
        }
    }
}

/// Which of the view tools are there: whole part, looks, section, drawing, unfold, strength, 3D print, milling, picture.
fn beside_cube(a: &App, w: &Work) -> [bool; 9] {
    if a.prints().is_some() || a.mills().is_some() || a.differs().is_some() { return [true, false, false, false, false, false, false, false, false]; }
    let (idle, some) = (w.tool.is_none() && !w.drawing(), !w.shown.is_empty());
    let (part, any) = (idle && w.asm.is_none() && some, idle && (some || w.asm.as_ref().is_some_and(|a| !a.pieces.is_empty())));
    [true, true, true, any, w.metal() && w.asm.is_none() && !w.drawing() && some, any, part && w.massive(), part && w.massive(), any]
}

/// Whole part, looks, section: below the cube.
fn view_tools(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    let b = |ic: &'static str, on: bool, does: Act| ib_of(t, ic, 32.0, 19.0, on, does).h(31.0);
    if a.prints().is_some() || a.mills().is_some() || a.differs().is_some() { return col().abs(None, Some(110.0), Some(39.0), None).pad(3.0, 3.0).round(9.0).fill(t.float.fade(0.78)).ring(0.5, t.line).solid().kid(b("fit", false, act(|a| a.see_all())).tip(say!("Fit to window"), "F6", "")); }
    let [_, _, _, drawing, flat, load, print, mill, image] = beside_cube(a, w);
    let odd = w.scene.mode != Mode::Normal || a.check().is_some() || !w.scene.edges || !w.scene.floor;
    let tools = col().abs(None, Some(110.0), Some(39.0), None).pad(3.0, 3.0).round(9.0).fill(t.float.fade(0.78)).ring(0.5, t.line).solid()
        .kid(b("fit", false, act(|a| a.see_all())).tip(say!("Fit to window"), "F6", ""))
        .kid(b("look", odd, act(|a| a.looks_menu(app_ui::el::key("looks")))).id("looks").tip(say!("How it looks"), "", say!("See through, stripes, edges, shadow")))
        .kid(b("section", w.cut.open, act(|a| a.start("section"))).tip(say!("Section"), "X", say!("Cut the view open")))
        .maybe(drawing.then(|| b("drawing", false, act(|a| a.open_paper())).id("view-drawing").tip(say!("Drawing"), "", say!("On paper for a workshop, with sizes and tolerances"))))
        .maybe(flat.then(|| b("flat", a.laid().is_some(), act(|a| a.start("flat"))).id("view-flat").tip(say!("Flat pattern"), "", say!("The flat blank for laser or shears, with its bend lines"))))
        .maybe(load.then(|| b("load", a.test().is_some(), act(|a| if a.test().is_some() { a.close_trial(); } else { a.open_trial(None); })).id("view-trial").tip(say!("Strength and heat"), "", say!("Does it hold, how far does it bend, how does it swing, how hot does it get?"))))
        .maybe(print.then(|| b("printer", false, act(|a| a.open_print())).id("view-print").tip(say!("3D print"), "", say!("The best side down, support, layers and time, ready for the printer"))))
        .maybe(mill.then(|| b("mill", false, act(|a| a.open_mill())).id("view-mill").tip(say!("Milling"), "", say!("Block, tools and every way of them, up to the G-code for the machine"))))
        .maybe(image.then(|| b("image", false, act(|a| a.open_picture())).id("view-picture").tip(say!("Picture"), "", say!("A real picture or a turning video, for a page or a shop"))));
    if !w.can_go_back() { return tools; }
    // the list has brought the view here: the way back stands beside "Fit to window"
    let back = col().abs(None, Some(110.0), Some(81.0), None).pad(3.0, 3.0).round(9.0).fill(t.float.fade(0.78)).ring(0.5, t.line).solid().kid(b("left", false, act(|a| a.sight_back())).id("view-back").tip(say!("Back to the view before"), "Esc", ""));
    row().cover().through().kid(tools).kid(back)
}
impl App {
    pub fn looks_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let asks = self.check().map(|c| c.asks);
        let (m, e, f, deep) = (w.scene.mode, w.scene.edges, w.scene.floor, w.scene.cam.fov > DEEP * 0.5);
        let mode = |name: Said, q: Mode| entry(None, name, act(move |a| a.look_as(q))).on(m == q && asks.is_none());
        let check = |name: Said, q: Asks| entry(None, name, act(move |a| a.set_check(if asks == Some(q) { None } else { Some(q) }))).on(asks == Some(q));
        let part = w.asm.is_none();
        let clash = self.asm().filter(|a| !a.check.hits.is_empty()).map(|a| a.check.colours());
        let mut l = vec![mode(say!("Solid"), Mode::Normal), mode(say!("See through"), Mode::Glass), mode(say!("Zebra stripes"), Mode::Stripes).hint(say!("Show whether faces join smoothly")), mode(say!("Reflection lines"), Mode::Lines).hint(say!("The same, and they stay on the part while it turns")), mode(say!("Draft angle"), Mode::Draft).hint(say!("Which faces come out of a mould")), check(say!("Curvature"), Asks::Bends).hint(say!("How strongly faces bend, in colours")).off(!part), check(say!("Edge joins"), Asks::Joins).hint(say!("Gap, angle and curvature along every edge, in numbers")).off(!part), divider(),
            entry(None, say!("Edges"), act(|a| if let Some(w) = a.work_mut() { w.scene.edges = !w.scene.edges; w.moved = true; })).on(e), entry(None, say!("Ground shadow"), act(|a| if let Some(w) = a.work_mut() { w.scene.floor = !w.scene.floor; w.moved = true; })).on(f),
            entry(None, say!("Perspective"), act(move |a| { let (now, ms) = (a.clock, if a.calm() { 0.0 } else { 420.0 }); if let Some(w) = a.work_mut() { let c = w.scene.cam; let to = w.best(c.yaw, c.pitch, if deep { app_stage::cam::FLAT } else { DEEP }); w.fly(to, now, ms); } })).on(deep)];
        if let Some(on) = clash { l.push(entry(None, say!("Overlaps in orange"), act(move |a| a.colour_clashes(!on))).hint(say!("Parts that run into each other")).on(on)); }
        self.open_menu(To::Key(k), Side::Before, l);
    }
}

// ---- when there is nothing yet, and when it takes longer ----

fn begin(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let w = a.work()?;
    if w.planes.is_empty() { return None; }
    Some(row().abs(Some(0.0), None, Some(0.0), Some(58.0)).justify(Put::Center).through().kid(text(if w.near_items().next().is_some() { say!("Click a plane, or a flat face of another part, to draw on it") } else { say!("Click a plane to draw on it") }, body()).ink(t.ink2)))
}
fn building(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let w = a.work()?;
    let id = a.worker.at();
    let n = w.part.now.max(1);
    let (say, i) = match w.part.index(id).zip(w.part.step(id)) {
        Some((i, s)) => (say!("Building {}", s.name), Some(i)),
        None => (if id == SHOWING && w.have == w.no { say!("Drawing it finer") } else if id == SHOWING { say!("Making it ready to show") } else { say!("Building") }, None),
    };
    // a large file says itself how far it is; else one step alone has no share that could be told
    let far = a.worker.far();
    let share = far.map(|(done, of)| done as f32 / of.max(1) as f32).or(i.filter(|_| n > 1).map(|i| i as f32 / n as f32));
    let count = far.map(|(done, of)| say!("{} of {of}", done.min(of))).or(i.map(|i| say!("{} of {n}", i + 1)));

    Some(col().abs(Some(16.0), None, None, Some(16.0)).w(240.0).pad(12.0, 9.0).gap(7.0).round(R2).floats(t).through()
        .kid(row().justify(Put::Between).gap(10.0).kid(line(say, size(14.0), t.ink)).maybe(count.map(|c| text(c, size(14.0).even()).ink(t.ink3).shrink(0.0))))
        .kid(line_of(a, t, share, true))
        .maybe(took(a.been("build")).map(|s| text(s, small().even()).ink(t.ink3))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_menu_hides_no_number() {
        let room = rect(272.0, 102.0, 1000.0, 800.0);
        let at = |p: Pt, taken: &[Rect]| beside(room, p, 280.0, true, taken);
        // free: to the right and below
        assert_eq!(at(pt(600.0, 400.0), &[]), rect(648.0, 440.0, 280.0, 38.0));
        // no room at the right: to the left
        assert_eq!(at(pt(1100.0, 400.0), &[]).x, 1100.0 - 30.0 - 280.0);
        // a number is in the way: below it
        let n = rect(700.0, 450.0, 40.0, 22.0);
        assert_eq!(at(pt(600.0, 400.0), &[n]).y, n.bottom() + 8.0);
        // and above it at the lower end of the stage
        let n = rect(700.0, 850.0, 40.0, 22.0);
        let b = at(pt(600.0, 830.0), &[n]);
        assert!(b.bottom() < n.y && b.y > room.y);
        // two of them, one below the other
        let two = [rect(700.0, 480.0, 40.0, 22.0), rect(700.0, 445.0, 40.0, 22.0)];
        assert_eq!(at(pt(600.0, 400.0), &two).y, 510.0);
    }
}
