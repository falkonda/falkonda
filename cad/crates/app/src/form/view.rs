//! What stands around a form: the handles on the stage, the bar of its tools, its panel, and the words at the foot.
use ecad_say::{code, Said, say};
use super::hand::{Grip, Hand, handles};
use super::tools::{COUNTS, FORM, GROUPS, SIDES, SIZES, edges_meant, kind_no, number_name, waits};
use super::{Session, Show, Start, What};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, N};
use crate::theme::*;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::menus::Slice;
use crate::view::right::{frame, title};
use crate::view::stage::tag;
use crate::work::Work;
use app_doc::steps::{Blend, Does};
use app_ui::el::{Cursor, Put, col, icon, row, text};
use app_ui::geom::{pt, rgba};
use app_ui::scene::Inks as Tint;

// ---- on the stage ----

pub fn overlay(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    let Some(s) = &w.form else { return };
    let see = |p| w.seen_at(s.frame.to_world(p));
    if w.flight.is_some() { return; }
    if s.show == Show::Both { for e in s.cage.edges() { plate.line(vec![see(s.cage.points[e.0 as usize]), see(s.cage.points[e.1 as usize])], 1.0, t.ink3.fade(0.7), true); } }
    // the plane that both sides are alike at, as a dashed outline
    if let Some(m) = s.cage.mirror && let Some(x) = m.normal.any_perp() {
        let (y, b) = (m.normal.cross(x), kern_math::Aabb3::from_points(s.cage.points.iter().copied()));
        if !b.is_empty() {
            let c = b.center() - m.normal * (b.center() - m.at).dot(m.normal);
            let far = |d: kern_math::Vec3| { let h = b.size() * 0.5; (d.x * h.x).abs() + (d.y * h.y).abs() + (d.z * h.z).abs() };
            let (h, k) = (far(x) * 1.12, far(y) * 1.12);
            plate.line([(-h, -k), (h, -k), (h, k), (-h, k), (-h, -k)].iter().map(|q| see(c + x * q.0 + y * q.1)).collect(), 1.0, t.teal, true);
        }
    }
    let eye = w.eye();
    // the points show while there are few, and else only those that matter
    let n = s.cage.points.len();
    let pulling = s.pulling();
    if pulling.is_none() {
        let few = n <= 260;
        for i in 0..n as u32 {
            let me = What::Point(i);
            let (on, hot) = (s.is(&me), s.hot == Some(me));
            if !(few || on || hot) { continue; }
            let p = s.spot(i);
            if !on && !w.scene.clear(&eye, s.frame.to_world(p)) { continue; }
            plate.inks.push(Ink::Dot(see(p), if on || hot { 4.5 } else { 2.4 }, if on || hot { t.blue } else { t.ink2 }));
        }
    }
    if let Some(c) = s.about.and_then(|b| b.cross) && pulling.is_none() { plate.inks.push(Ink::Dot(see(c), 5.0, t.red)); }
    if let Hand::Window { a, b, .. } = &s.hand { plate.line(vec![*a, pt(b.x, a.y), *b, pt(a.x, b.y), *a], 1.25, t.blue, true); }
    if s.sel.is_empty() { return; }
    let Some(h) = handles(w, s) else { return };
    let held = pulling.map(|p| p.1);
    let lit = |g: Grip| held == Some(g) || held.is_none() && s.grip == Some(g);
    let shows = |g: Grip| held.is_none() || held == Some(g);
    let big = s.points().len() > 1;
    let ink = t.axis;
    for i in 0..3 {
        if h.bows[i].len() > 1 && shows(Grip::Turn(i)) { plate.line(h.bows[i].clone(), if lit(Grip::Turn(i)) { 4.0 } else { 2.25 }, ink[i], false); }
        let Some([from, at, tip]) = h.ways[i] else { continue };
        let d = (tip - from).unit();
        if shows(Grip::Along(i)) || shows(Grip::Size(i)) {
            let k = if lit(Grip::Along(i)) { 1.35 } else { 1.0 };
            plate.line(vec![from, tip - d * 10.0], 2.0 * k, ink[i], false);
            if shows(Grip::Along(i)) { let q = d.side() * 6.0 * k; plate.inks.push(Ink::Tip(tip + d * 3.0 * k, tip - d * 12.0 * k + q, tip - d * 12.0 * k - q, ink[i])); }
            if big && shows(Grip::Size(i)) { let k = if lit(Grip::Size(i)) { 6.5 } else { 4.8 }; let (x, y) = (d * k, d.side() * k); plate.inks.push(Ink::Tip(at + x + y, at - x + y, at - x - y, ink[i])); plate.inks.push(Ink::Tip(at + x + y, at - x - y, at + x - y, ink[i])); }
        }
    }
    if shows(Grip::Free) { plate.inks.push(Ink::Dot(h.mid, if lit(Grip::Free) { 7.5 } else { 5.5 }, t.blue)); plate.inks.push(Ink::Dot(h.mid, 2.0, t.field)); }
    if let Some((p, g)) = pulling {
        let words = match g { Grip::Turn(_) => Said::measure(format!("{}°", fmt(p.v, 1))), Grip::Size(_) => Said::measure(format!("{} %", fmt(p.v * 100.0, 0))), _ => Said::measure(format!("{} mm", fmt(p.v, 2))) };
        tag(v, plate, a.at.unwrap_or(h.mid) + pt(20.0, 20.0), words.clone());
    }
}
pub fn cursor(a: &App) -> Cursor {
    let Some(s) = a.shaping() else { return Cursor::Arrow };
    match (&s.hand, s.grip, s.hot) { (Hand::Pull(_), ..) => Cursor::Grabbing, (Hand::Window { .. }, ..) => Cursor::Cross, (_, Some(_), _) => Cursor::Grab, (_, _, Some(h)) => if s.is(&h) { Cursor::Grab } else { Cursor::Hand }, _ => Cursor::Arrow }
}

// ---- the bar ----

/// Tools that lose their names first when there is little room.
const NAMELESS: &[&str] = &["flatten", "weld", "finer", "smooth", "add", "delete", "fill", "inset", "bridge", "loop", "crease", "symmetry", "extrude"];
pub fn strip(v: &mut V<'_>, s: &Session, mut r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let (a, t) = (v.a, v.t);
    let slim = a.size.x < 1060.0;
    let wide: Vec<f32> = FORM.iter().map(|q| (v.wide(&q.name, size(13.0)) + 12.0).max(52.0) + 1.0).collect();
    let mut need = wide.iter().sum::<f32>() + GROUPS.len() as f32 * 13.0 + 74.0;
    let room = a.size.x - crate::app::LEFT - 16.0;
    let mut bare = vec![];
    for id in NAMELESS { if need <= room { break; } if let Some(i) = FORM.iter().position(|q| q.id == *id) { need -= wide[i] - 37.0; bare.push(*id); } }
    for (i, g) in GROUPS.iter().enumerate() {
        if i > 0 { r = r.kid(rule()); }
        for q in FORM.iter().filter(|q| q.group == *g) {
            let on = match q.id { "symmetry" => s.cage.mirror.is_some(), id => s.last.as_ref().is_some_and(|l| l.id == id) };
            let does = act(move |a| a.form_do(q.id));
            let e = if slim || bare.contains(&q.id) { ib_of(t, q.icon, 36.0, 23.0, on, does) } else { tool(q.icon, q.name.clone(), on, does) };
            let wait = waits(q.id, s);
            let tip = match wait { Some(w) => Said::join([Said::known(w), q.say.clone()], "\n"), None => say!("{}\nAlso known as {}", q.say, q.also) };
            r = r.kid(off(e, wait.is_some()).id(("form", q.id)).tip(q.name.clone(), q.key(), tip));
        }
    }
    let done = act(|a| a.leave_form());
    let e = if slim { row().size(46.0, 38.0).justify(Put::Center).kid(icon("check", 22.0).inks(Tint::one(t.main_ink))) } else { col().h(50.0).w(74.0).pads(2.0, 6.0, 0.0, 6.0).align(Put::Center).justify(Put::Center).kid(icon("check", 23.0).inks(Tint::one(t.main_ink))).kid(text(say!("Done"), size(13.0).weight(550)).ink(t.main_ink)) };
    r.kid(rule()).kid(e.id("form done").shrink(0.0).round(R2).fill(t.main).hover(if t.dark { rgba(0, 0, 0, 0.1) } else { rgba(255, 255, 255, 0.13) }).cursor(Cursor::Hand).click(done).tip(say!("Done"), "Enter", say!("Makes the exact solid and goes back to the part")))
}

// ---- the panel ----

fn small_para(t: T, s: impl ecad_say::Say) -> El { para(s, small(), t.ink3) }
fn what_is_picked(s: &Session) -> Said {
    let (f, e, p) = (s.faces().len(), s.edges().len(), s.dots().len());
    Said::join([(f, say!("{n} face|{n} faces", n = f)), (e, say!("{n} edge|{n} edges", n = e)), (p, say!("{n} point|{n} points", n = p))].into_iter().filter(|x| x.0 > 0).map(|x| x.1), ", ")
}
fn starts(t: T, now: Option<Start>) -> El {
    let b = |ic, w: Start| (Some(ic), Said::default(), now.is_some_and(|n| kind_no(n) == kind_no(w)), act(move |a| a.form_begin(w)));
    let mut e = seg(t, "form-start", true, vec![b("block", Start::Box), b("ball", Start::Ball), b("cylinder", Start::Tube), b("ring", Start::Ring), b("sheet", Start::Flat)]);
    let says = [(say!("Box"), say!("For most things: a mouse, a case, a controller")), (say!("Sphere"), say!("For a helmet, a knob or a head")), (say!("Cylinder"), say!("For a handle, an arm or a bottle")), (say!("Torus"), say!("For a ring or a steering wheel")), (say!("Flat piece"), say!("For a hood or a seat. It gets its thickness later"))];
    e.kids = std::mem::take(&mut e.kids).into_iter().zip(says).map(|(k, (n, s))| k.tip(n, "", s)).collect();
    e
}

pub fn right(v: &mut V<'_>, w: &Work, s: &Session) -> El {
    let (a, t) = (v.a, v.t);
    let name = w.part.step(s.step).map_or(String::new(), |q| q.name.clone());
    let num = |k: &'static str| a.num(N::Own(k), "form", How::Plain);
    let mut list = vec![];
    let id = if let Some(b) = &s.begin {
        let k = kind_no(b.what);
        list.push(title(t, None, if b.rest.is_some() { say!("One more piece") } else { say!("Begin with") }, Some(para(say!("Choose what comes closest, then pull on it like clay."), body(), t.ink2))));
        let mut e = section(t, true).kid(starts(t, Some(b.what)));
        for (j, q) in ["form a", "form b", "form c"].into_iter().enumerate() { if !SIZES[k][j].is_empty() { e = e.kid(kv(t, SIZES[k][j], num(q))); } }
        for (j, q) in ["form n", "form m", "form k"].into_iter().enumerate() { if !COUNTS[k][j].is_empty() { e = e.kid(kv(t, COUNTS[k][j], num(q))); } }
        list.push(e.kid(small_para(t, say!("Few faces are easy to shape. More can be added at any time where they are needed."))));
        let free: Vec<(u32, String)> = w.free_sketches(true).into_iter().filter_map(|id| Some((id, w.part.step(id)?.name.clone()))).collect();
        if !free.is_empty() { list.push(section(t, false).kid(head(t, say!("From a drawing"))).kids(free.into_iter().map(|(id, n)| action(t, "sketch", say!("Outline of {n}"), "", act(move |a| a.form_begin(Start::Sketch(id))))).collect::<Vec<_>>())); }
        list.push(section(t, false).kid(head(t, say!("How it goes"))).kid(small_para(t, say!("Click a face, an edge or a point, then pull at its arrows. Shift picks more. Alt while pulling makes new faces."))));
        "form begin"
    } else if s.sel.is_empty() {
        list.push(title(t, None, &name, Some(para(Said::join([say!("{n} face|{n} faces", n = s.cage.faces.len()), if s.cage.faces.is_empty() { say!("nothing there yet") } else if s.closed() { say!("closed") } else { say!("open, so it becomes a surface") }], ", "), body(), t.ink2))));
        if s.cage.faces.is_empty() { list.push(section(t, true).kid(starts(t, None))); }
        if let Some(e) = trouble(t, s) { list.push(e); }
        list.push(last(v, s, true).unwrap_or_else(row));
        list.push(whole(v, w, s));
        "form whole"
    } else {
        list.push(title(t, None, &what_is_picked(s), None));
        if let Some(e) = trouble(t, s) { list.push(e); }
        list.push(last(v, s, true).unwrap_or_else(row));
        list.push(picked(v, s));
        "form picked"
    };
    let foot = row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| a.leave_form())).id("form out").tip(say!("Done"), "Enter", say!("Makes the exact solid and goes back to the part")).grow(1.0));
    frame(t, id, list, Some(foot))
}
fn trouble(t: T, s: &Session) -> Option<El> {
    let say = |m, w: Said| Some(col().pads(6.0, 16.0, 6.0, 16.0).kid(note(t, m, &w, vec![])));
    if let Some(q) = &s.wrong { return say(Mood::Bad, Said::join([Said::known(q.why.clone()).large(), Said::known(q.hint.clone()).large()], ". ")); }
    s.about.and_then(|a| a.cross).and_then(|_| say(Mood::Bad, say!("The form runs through itself at the red point. Pull the faces there apart.")))
}
/// The number of the tool that was used last.
fn last(v: &V<'_>, s: &Session, first: bool) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let l = s.last.as_ref()?;
    let q = FORM.iter().find(|q| q.id == l.id)?;
    Some(section(t, first).kid(head(t, q.name.clone())).kid(kv(t, number_name(l.id), a.num(N::Own("form last"), "form", How::Big))).kid(small_para(t, say!("Type or slide the number, or pull at the handles"))))
}
fn picked(v: &V<'_>, s: &Session) -> El {
    let (a, t) = (v.a, v.t);
    let num = |k: &'static str| a.num(N::Own(k), "form", How::Plain);
    let three = |name: Said, l: [&'static str; 3]| row().min_h(30.0).gap(6.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(row().gap(10.0).kids(l.map(num).into_iter().collect::<Vec<_>>()));
    let mut e = section(t, s.last.is_none()).kid(three(say!("Place"), [code("form x"), code("form y"), code("form z")]));
    let z = s.size();
    let sizes: Vec<El> = [("form dx", z.x), ("form dy", z.y), ("form dz", z.z)].into_iter().filter(|q| q.1 > 1e-6).map(|q| num(q.0)).collect();
    if !sizes.is_empty() && s.points().len() > 1 { e = e.kid(row().min_h(30.0).gap(6.0).justify(Put::Between).kid(line(say!("Size"), body(), t.ink2)).kid(row().gap(10.0).kids(sizes))); }
    if !edges_meant(s).is_empty() { e = e.kid(kv(t, if s.edges().is_empty() { say!("Sharpness around") } else { say!("Sharpness") }, num(code("form sharp")))); }
    e = e.kid(kv(t, say!("Takes along"), num(code("form reach")))).kid(small_para(t, say!("So far around it everything goes along, less and less. With 0 nothing else moves.")));
    e = e.kid(label(t, say!("Arrows"))).kid(seg(t, "form-along", true, vec![(None, say!("Straight"), !s.along, act(|a| { if let Some(s) = a.shaping_mut() { s.along = false; } a.dirty = true; })), (None, say!("Along the face"), s.along, act(|a| { if let Some(s) = a.shaping_mut() { s.along = true; } a.dirty = true; }))]));
    e.kid(row().gap(6.0).margin(10.0, 0.0, 0.0, 0.0).kid(chip(t, None, say!("Pick more"), act(|a| a.form_pick_more())).tip(say!("Pick more"), "G", say!("Everything that touches what is picked"))).kid(chip(t, None, say!("Pick all"), act(|a| a.form_pick_all())).tip(say!("Pick all"), "A", "")))
}
fn whole(v: &V<'_>, w: &Work, s: &Session) -> El {
    let t = v.t;
    let mut e = section(t, true);
    if s.cage.faces.is_empty() { return e; }
    let z = s.whole();
    e = e.kid(kv(t, say!("Size"), value(t, format!("{} × {} × {}", fmt(z.x, 1), fmt(z.y, 1), fmt(z.z, 1)))));
    let show = |n: Said, h: Show| (None, n, s.show == h, act(move |a| a.form_show(h)));
    e = e.kid(label(t, say!("Shows"))).kid(seg(t, "form-show", true, vec![show(say!("Soft"), Show::Soft), show(say!("With cage"), Show::Both), show(say!("Flat faces"), Show::Cage)]));
    let now = s.cage.mirror.map(|m| SIDES.iter().position(|q| q.0.cross(m.normal).norm() < 1e-6));
    let mut l = vec![(None, say!("Off"), now.is_none(), act(|a| a.form_mirror(None)))];
    l.extend(SIDES.iter().enumerate().map(|(i, q)| (None, Said::known(q.2), now == Some(Some(i)), act(move |a| a.form_mirror(Some(i))))));
    e = e.kid(label(t, say!("Symmetry"))).kid(seg(t, "form-sides", true, l));
    e = e.kid(small_para(t, match now { None => say!("X keeps left and right alike, Y front and back, Z top and bottom"), Some(Some(i)) => say!("{} stay alike", SIDES[i].1), Some(None) => say!("Both sides stay alike") }));
    // what becomes of it only matters where there is something else
    if !w.shown.is_empty() && s.closed() && let Some(Does::Clay(q)) = w.part.step(s.step).map(|q| &q.does) {
        let b = |n: Said, r: Blend| (None, n, q.result == r, act(move |a| a.form_result(r.clone())));
        e = e.kid(label(t, say!("Result"))).kid(seg(t, "form-result", true, vec![b(say!("New body"), Blend::New), b(say!("Join"), Blend::Join), b(say!("Cut"), Blend::Cut), b(say!("Intersect"), Blend::Common)]));
    }
    // how it will be as a solid
    e = e.kid(head(t, say!("As a solid")).margin(8.0, 0.0, 0.0, 0.0));
    match s.about {
        None => e.kid(small_para(t, if s.wrong.is_some() { say!("Not possible like this") } else { say!("Is being looked at") })),
        Some(b) => {
            let r = |x: f64| if x > 9999.0 { say!("flat", as "a surface that does not bend") } else { Said::measure(format!("{} mm", fmt(x, 2))) };
            e = e.kid(kv(t, say!("Smallest radius outward"), value(t, r(b.tight[0])))).kid(kv(t, say!("Smallest radius inward"), value(t, r(b.tight[1]))));
            if s.closed() && b.tight[0] < 9999.0 { e = e.kid(small_para(t, say!("Shell can leave a wall of a little less than {}", r(b.tight[0])))); }
            e.kid(kv(t, say!("Largest step in curvature"), value(t, format!("{} /m", fmt(b.bend * 1000.0, 2))))).kid(small_para(t, say!("Direction is exact everywhere. A small step in curvature means that reflections run on without a kink.")))
        }
    }
}

// ---- words ----

pub fn hint(a: &App, s: &Session) -> Said {
    if s.holding() { return match s.pulling() { Some((_, Grip::Turn(_))) => say!("Turns in steps of 5°, with **Ctrl** freely. **Esc** puts it back"), Some((_, Grip::Size(_))) => say!("**Shift** changes all sizes alike, **Ctrl** goes without steps. **Esc** puts it back"), Some(_) => say!("**Ctrl** goes without steps. **Esc** puts it back"), None => say!("Everything inside the frame gets picked") }.into(); }
    if a.live.is_some() { return say!("**Pull away** for finer steps, **Esc** puts it back"); }
    if let Some(g) = s.grip { return match g { Grip::Free => say!("**Drag** to move it freely, with **Alt** new faces come out"), Grip::Along(_) => say!("**Drag** to move it this way, with **Alt** new faces come out"), Grip::Turn(_) => say!("**Drag** to turn it"), Grip::Size(_) => say!("**Drag** to make it longer or shorter, with **Shift** larger or smaller") }.into(); }
    if s.begin.is_some() { return say!("**Click** a face, an edge or a point of the form to begin, or change its size at the right"); }
    match s.hot {
        Some(h) if s.is(&h) => say!("**Drag** it, or pull at an arrow. **Shift** and a click lets go of it"),
        Some(What::Edge(_)) => say!("**Click** to pick the edge, **double click** for all that follow it, **Shift** adds"),
        Some(What::Face(_)) => say!("**Click** to pick the face, **double click** for all of them, **Shift** adds"),
        Some(What::Point(_)) => say!("**Click** to pick the point, **Shift** adds"),
        None if s.sel.is_empty() => say!("**Click** a face, an edge or a point. **Shift** and a drag beside the form picks with a frame. **Enter** when it is done"),
        None => say!("**Pull** at an arrow, **E** pulls out new faces, **L** adds edges, **C** sharpens. **Click** beside it to let go"),
    }
}
pub fn hovered(s: &Session) -> Option<Said> {
    Some(match s.hot? {
        What::Face(f) => say!("Face with {} corners", s.cage.faces.get(f as usize)?.len()),
        What::Edge(e) => { let k = s.cage.sharp.get(&e).copied().unwrap_or(0.0); let open = if s.rim(&e) { say!("Open edge") } else { say!("Edge") }; if k > 0.0 { say!("{open}, {} % sharp", fmt(k * 100.0, 0)) } else { open.into() } }
        What::Point(p) => say!("Point where {} faces meet", s.cage.faces.iter().filter(|f| f.contains(&p)).count()),
    })
}
/// The ring around the pointer.
pub fn slices(a: &App) -> Vec<Slice> {
    let Some(s) = a.shaping() else { return vec![] };
    let one = |icon: &'static str, name: Said, does: Act| Slice { icon, name, off: false, does };
    let tool = |id: &'static str| { let q = FORM.iter().find(|q| q.id == id).unwrap_or(&FORM[0]); Slice { off: waits(id, s).is_some(), ..one(q.icon, q.name.clone(), act(move |a| a.form_do(id))) } };
    vec![tool("extrude"), tool("loop"), tool("crease"), tool("inset"), one("check", say!("Done"), act(|a| a.leave_form())), tool("delete"), tool("bridge"), Slice { off: !a.form_can_undo(), ..one("undo", say!("Undo"), act(|a| a.undo())) }]
}
