//! What is picked and what can be done with it. With nothing picked: the part itself.
use ecad_say::{Said, say};
use super::V;
use crate::about::{self, up};
use crate::app::*;
use crate::kit::*;
use crate::num::{How, N, doc};
use crate::table;
use crate::theme::*;
use crate::work::{Sel, Work, swatch};
use app_doc::names::{self, Edge, Face};
use app_doc::steps::*;
use app_doc::tables::material;
use app_doc::{At, Step};
use app_engine::Is;

use app_ui::el::{Cursor, Put, Side, To, col, icon, rich, row, span, text};

/// The number that says most about what is in hand: digits on the keyboard go there.
pub fn driving(a: &App) -> Option<N> {
    if a.asm().is_some() && a.tool().is_none() { return crate::asm::stage::driving(a); }
    let w = a.work()?;
    let main = |s: &Step| s.main().map(|k| doc(s.id, k)).or_else(|| matches!(s.does, Does::Move(_)).then(|| doc(s.id, Key::new("x"))));
    if let Some(t) = &w.tool { return if t.id == "section" { Some(N::Own("cut")) } else { main(w.part.step(t.step?)?) }; }
    match &w.one()?.what { Sel::Face(f) => about::drive(w, f).map(|d| d.n), Sel::Step(id) => main(w.part.step(*id)?), _ => None }
}

pub fn panel(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return row() };
    if let Some(s) = &w.sketch { return crate::sketch::panel::right(v, w, s); }
    if let Some(s) = &w.form { return crate::form::view::right(v, w, s); }
    if let Some(e) = crate::norms::sheet(v).or_else(|| crate::asm::gearing::sheet(v)).or_else(|| crate::fasten::sheet(v)).or_else(|| crate::remark::sheet(v)) { return e; }
    if w.tool.is_some() { return super::tool::card(v, w); }
    if w.stuck() && (a.page().is_some() || a.paper().is_some() || a.test().is_some() || a.makes().is_some() || a.cloths().is_some() || a.laid().is_some() || a.prints().is_some() || a.mills().is_some() || a.nests().is_some()) { return broken(v, w); }
    if a.page().is_some() { return super::picture::right(v, w); }
    if a.paper().is_some() { return super::paper::right(v); }
    if let Some(e) = crate::stock::sheet(v) { return e; }
    if a.test().is_some() { return super::trial::right(v); }
    if a.cloths().is_some() { return super::cloth::right(v); }
    if a.makes().is_some() { return super::make::right(v); }
    if a.laid().is_some() { return super::metal::right(v); }
    if a.prints().is_some() { return super::print::right(v); }
    if a.mills().is_some() { return super::mill::right(v); }
    if a.nests().is_some() { return super::nest::right(v); }
    if a.differs().is_some() { return super::differ::right(v); }
    if let Some(e) = crate::wear::sheet(v) { return e; }
    if let Some(q) = &w.asm { return crate::asm::right::panel(v, w, q); }
    let (list, foot): (Vec<El>, Option<El>) = match &w.sel[..] {
        [] if w.part.steps.is_empty() => (empty(t, w), None),
        [] => (part(v, w), None),
        [p] => match &p.what {
            // all of a mesh is one face, and there is nothing to say of that
            Sel::Face(f) => match w.body_of(&p.what).filter(|b| w.net_of(*b).is_some()) { Some(b) => (body_panel(v, w, b), None), None => (face(v, w, f), None) },
            Sel::Edge(e) => (edge(v, w, e), None),
            Sel::Step(id) => step(v, w, *id),
            Sel::Body(b) => (body_panel(v, w, *b), None),
            Sel::Plane(o) => (plane(t, w, o), None),
            Sel::Spot(_) => (part(v, w), None),
            Sel::Shape(id, _) | Sel::Line(id, _) => (shape(t, w, *id, matches!(p.what, Sel::Shape(..))), None),
        },
        _ => (several(v, w), None),
    };
    // another thing in hand begins at its top
    let one = match &w.sel[..] { [p] => if let Sel::Step(id) = p.what { Some(id) } else { None }, _ => None };
    frame(t, ("right", one), list, foot)
}
/// Instead of a page that needs the shape of now, while a step does not fit.
fn broken(v: &V<'_>, w: &Work) -> El {
    let t = v.t;
    let bad = w.built.as_ref().and_then(|b| b.steps.iter().find_map(|s| if let Is::Fails(f) = &s.is { Some((s.id, f)) } else { None }));
    let name = bad.and_then(|(id, _)| w.part.step(id)).map_or(say!("A step"), |s| Said::name(s.name.clone()));
    let mut e = section(t, true);
    if let Some((_, f)) = bad { e = e.kid(note(t, Mood::Bad, &f.why, vec![])); }
    let back = act(|a| { a.close_picture(); a.close_paper(); a.close_trial(); a.close_make(); a.close_flat(); a.close_print(); a.close_mill(); a.close_nest(); a.show_trouble(); });
    frame(t, "broken", vec![title(t, Some("warn"), say!("{name} does not fit"), Some(para(say!("The part has no finished shape until this step is repaired."), body(), t.ink2))), e.kid(btn(t, None, say!("Show the step"), Look::Main, back).margin(10.0, 0.0, 0.0, 0.0))], None)
}
/// What scrolls, and the foot that stays.
pub fn frame(t: T, key: impl std::hash::Hash, list: Vec<El>, foot: Option<El>) -> El {
    col().kid(col().id(key).grow(1.0).scroll().kids(list).pads(0.0, 0.0, 14.0, 0.0)).maybe(foot.map(|f| f.pads(10.0, 16.0, 12.0, 16.0).gap(8.0).line_top(t.line2)))
}
pub fn title(t: T, ic: Option<&'static str>, name: impl ecad_say::Say, under: Option<El>) -> El {
    row().align(Put::Start).pads(6.0, 16.0, 10.0, 16.0).gap(11.0).maybe(ic.map(|i| icon(i, 26.0).margin(1.0, 0.0, 0.0, 0.0).ink(t.ink2))).kid(col().grow(1.0).gap(1.0).kid(para(name, size(20.0).weight(600), t.ink)).maybe(under))
}
fn says(t: T, s: impl ecad_say::Say) -> Option<El> { Some(para(s, body(), t.ink2)) }
fn made(t: T, s: Option<&Step>) -> Option<El> { let s = s?; let id = s.id; Some(row().gap(5.0).kid(text(say!("Made by"), body()).ink(t.ink2)).kid(link(t, &s.name, act(move |a| a.pick(Sel::Step(id), false))).shrink(1.0))) }
/// The line of a tool in the list of what can be done.
fn does(t: T, id: &'static str, name: impl ecad_say::Say) -> El { let q = table::tool(id); action(t, q.icon, name, q.key(), act(move |a| a.start(id))) }
fn list(t: T) -> El { col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2) }

/// One way to go on, with what comes of it.
pub fn go(t: T, ic: &'static str, name: impl ecad_say::Say, say: impl ecad_say::Say, key: &str, does: Act) -> El {
    row().margin(0.0, -9.0, 0.0, -9.0).pad(9.0, 3.5).gap(11.0).round(R2).cursor(Cursor::Hand).click(does).hover(t.hover).press(t.press)
        .kid(icon(ic, 23.0).ink(t.ink2)).kid(col().grow(1.0).kid(line(name, mid(), t.ink)).kid(para(say, small(), t.ink3))).maybe((!key.is_empty()).then(|| keys(t, key)))
}

fn empty(t: T, w: &Work) -> Vec<El> {
    let start = |id: &'static str| act(move |a: &mut App| a.start(id));
    vec![title(t, None, &w.part.name, says(t, say!("An empty part"))),
        section(t, true).kid(head(t, say!("Begin with"))).kid(go(t, "sketch", say!("A sketch"), say!("Draw on one of the three planes"), "Shift S", start("sketch"))).kid(go(t, "block", say!("A box"), say!("60 × 40 × 20, then pull it"), "", start("block"))).kid(go(t, "cylinder", say!("A cylinder"), say!("⌀40, 30 high, then pull it"), "", start("cylinder"))).kid(go(t, "frame", say!("A frame"), say!("Profiles along lines, with a cut list"), "", start("frame"))).kid(go(t, "cabinet", say!("A cabinet"), say!("Three sizes give every board, hole and hinge"), "", start("cabinet"))).kid(go(t, "chest", say!("A wooden box"), say!("For the laser, a drawer, or with dovetails"), "", start("chest"))).kid(go(t, "form", say!("A soft form"), say!("Shaped like clay: a mouse, a handle, a helmet"), "", start("form"))),
        section(t, false).kid(head(t, say!("Or bring something"))).kid(go(t, "import", say!("Open a file"), say!("Fusion 360, SolidWorks, FreeCAD, STEP, IGES, DWG, or a mesh such as STL"), "Ctrl O", act(|a| a.open_dialog()))).kid(go(t, "case", say!("A circuit board"), say!("Gets a case with openings for its plugs. KiCad files."), "", start("case")))]
}

/// Mass and size of what shows, or of one body.
fn body_facts(t: T, w: &Work, b: Option<names::Body>) -> Vec<El> {
    let s = b.and_then(|b| w.shown.iter().find(|s| s.solid.id == b));
    let mm = |x: f64| fmt(x, if x.abs() < 10.0 { 2 } else { 1 });
    let size = |size3: kern_math::Vec3| kv(t, say!("Size"), value(t, format!("{} × {} × {}", mm(size3.x), mm(size3.y), mm(size3.z))));
    if w.asm.is_none() && !crate::work::light(s.map_or(&w.shown[..], std::slice::from_ref)) {
        return vec![kv(t, say!("Mass"), value(t, say!("is worked out …"))), size(s.map_or_else(|| w.bounds().size(), |s| s.seen.mesh.bounds.size()))];
    }
    let (mass, size3) = match (b, s) {
        (Some(b), Some(s)) => (s.solid.body.mass().ok().map(|m| (m.volume, material(w.part.material_of(b)).grams(m.volume), m.center)), s.seen.mesh.bounds.size()),
        _ => (w.mass(), w.bounds().size()),
    };
    // a surface weighs nothing
    let flat: Vec<&crate::worker::Shown> = match s { Some(s) => vec![s], None if b.is_none() && w.asm.is_none() => w.shown.iter().collect(), None => vec![] };
    if !flat.is_empty() && flat.iter().all(|s| s.solid.body.sheet) {
        let area: f64 = flat.iter().filter_map(|s| s.solid.body.mass().ok()).map(|m| m.area).sum();
        return vec![kv(t, say!("Area"), value(t, if area < 1000.0 { format!("{} mm²", wide(area)) } else { format!("{} cm²", wide(area / 100.0)) })), size(size3)];
    }
    let Some((vol, g, c)) = mass else { return vec![] };
    let open = match s { Some(s) => crate::work::open_of(&w.part, std::slice::from_ref(s)), None => crate::work::open_of(&w.part, &w.shown) };
    // half of a weight is not to be taken for all of it
    let mass = if g <= 0.0 && open > 0 { value(t, say!("needs a material")) } else { value(t, grams(g)) };
    let mass = if b.is_none() && w.asm.is_none() && (open == 0 || g <= 0.0) && !w.turning.open { row().gap(12.0).kid(crate::inertia::switch(t, w, say!("Inertia"))).kid(mass) } else { mass };
    let mut l = vec![kv(t, if open > 0 && g > 0.0 { say!("Mass so far") } else { say!("Mass") }, mass), size(size3), kv(t, say!("Volume"), value(t, if vol < 1000.0 { format!("{} mm³", wide(vol)) } else { format!("{} cm³", wide(vol / 1000.0)) }))];
    if b.is_none() && (open == 0 || g <= 0.0) {
        l.push(kv(t, say!("Centre of mass"), row().gap(2.0).margin(0.0, -5.0, 0.0, 0.0).kid(value(t, format!("{}, {}, {}", fmt(c.x, 1), fmt(c.y, 1), fmt(c.z, 1)))).kid(ib_small(t, if w.heart { "eye" } else { "eyeoff" }, false, act(|a| if let Some(w) = a.work_mut() { w.heart = !w.heart; w.moved = true; })).tip(if w.heart { say!("Hide it") } else { say!("Show it on the part") }, "", ""))));
        if w.asm.is_none() { l.extend(crate::inertia::lines(t, w)); }
    }
    l
}
/// What these bodies are made of, or without any the whole part.
fn material_row(t: T, key: &'static str, w: &Work, of: Vec<names::Body>) -> El {
    let mut kinds: Vec<&str> = if of.is_empty() { w.shown.iter().map(|s| w.part.material_of(s.solid.id)).collect() } else { of.iter().map(|b| w.part.material_of(*b)).collect() };
    let m = kinds.first().copied().filter(|_| !of.is_empty()).unwrap_or(&w.part.material);
    kinds.sort_unstable();
    kinds.dedup();
    let name = if kinds.len() > 1 { say!("Several") } else { Said::known(material(kinds.first().copied().unwrap_or(m)).name) };
    row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Material"), body(), t.ink2)).kid(select(t, key, (kinds.len() < 2).then(|| swatch(kinds.first().copied().unwrap_or(m))), name, 30.0, move |a, _| a.open_stock(of.clone())).max_w(196.0))
}

/// Colours a body can have instead of the one of its material.
pub const COLORS: [(Said, &str); 10] = [(say!("White"), "#f2f2f0"), (say!("Grey"), "#8b9097"), (say!("Black"), "#26282c"), (say!("Red"), "#c8372d"), (say!("Orange"), "#e07b28"), (say!("Yellow"), "#e5bd35"), (say!("Green"), "#3f9b57"), (say!("Teal"), "#2f97a0"), (say!("Blue"), "#2f67c4"), (say!("Violet"), "#7a58b8")];


fn part(v: &mut V<'_>, w: &Work) -> Vec<El> {
    let t = v.t;
    // a single body is not in a list of its own where it could be picked
    let mut l = vec![title(t, None, &w.part.name, None), section(t, true).kid(material_row(t, "material", w, vec![])).maybe(crate::wear::line_now(v)).kids(body_facts(t, w, None))];
    if !w.part.variants.is_empty() {
        let now = w.part.variant;
        let names: Vec<(usize, String)> = w.part.variants.iter().enumerate().map(|(i, q)| (i, q.name.clone())).collect();
        let wide: f32 = names.iter().map(|n| v.wide(&n.1, bold()) + 20.0).sum();
        let pick = |i: usize| act(move |a: &mut App| a.use_variant(i));
        let open = w.table.open;
        let e = section(t, false).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 0.0).kid(line(say!("Variant"), size(14.0).weight(600), t.ink2).grow(1.0)).kid(rich(vec![span(say!("Table"), size(14.0).weight(500)).color(t.blue_ink).under(t.blue_line)]).cursor(Cursor::Hand).round(3.0).click(act(move |a| a.show_table(!open))).tip(say!("Table of variants"), "", say!("What every size comes to"))));
        l.push(if wide < 250.0 { e.kid(seg(t, "variant", true, names.into_iter().map(|(i, n)| (None, Said::name(n), now == Some(i), pick(i))).collect())) }
            else { e.kid(select(t, "variant", None, now.and_then(|i| w.part.variants.get(i)).map_or(say!("Own numbers"), |q| Said::name(q.name.clone())), 32.0, |a, k| a.variants_menu(k))) });
    }
    // a case and its board
    if let Some((id, _)) = w.cases().next() {
        let mut e = section(t, false).kid(btn(t, None, if w.open { say!("Close the lid") } else { say!("Open the lid") }, Look::Plain, act(|a| a.open_lid())).margin(8.0, 0.0, 4.0, 0.0));
        if v.a.news_of(id).is_some() { e = e.kid(note(t, Mood::Plain, say!("The board file changed"), vec![chip(t, None, say!("Show what"), act(move |a| a.edit_step(id)))]).margin(8.0, 0.0, 0.0, 0.0)); }
        l.push(e);
    }
    l.push(checks(t, w, v.a.passed_over().is_some()));
    if w.asm.is_none() && w.within.is_none() && let Some((asm, _)) = v.a.stands_in(w.id, None) && v.a.has_near(w.id, asm) { let name = v.a.works.iter().find(|w| w.id == asm).map_or(String::new(), |w| w.part.name.clone()); l.push(section(t, false).kid(go(t, "inplace", say!("Edit in place"), &say!("With its neighbours in {name} around it"), "", act(|a| a.show_near())).id("go-inplace"))); }
    if !w.shown.is_empty() {
        let id = w.id;
        let many = w.shown.len();
        let whole = (many > 1 && w.cases().next().is_none()).then(|| go(t, "asm", say!("Make an assembly of it"), &say!("Each of the {many} bodies becomes a part that can move"), "", act(|a| a.assembly_of_bodies())).id("go-bodies"));
        let framed = w.built.as_ref().is_some_and(|q| !q.bars.is_empty());
        let wood = !w.planks().is_empty();
        l.push(section(t, false).kid(head(t, say!("Go on with"))).maybe(whole).maybe(w.metal().then(|| go(t, "flat", say!("Flat pattern"), say!("The flat sheet for the laser, with bend lines and a bend table"), "", act(|a| a.start("flat"))).id("go-flat"))).maybe((framed || wood).then(|| go(t, "cutlist", say!("Cut list"), if wood { say!("Boards with their sizes, holes and files") } else { say!("Lengths, angles and how many bars to buy") }, "", act(|a| a.start("cutlist"))).id("go-cuts"))).maybe((w.asm.is_none() && w.massive()).then(|| go(t, "printer", say!("Print it"), say!("Best side, support and layers"), "", act(|a| a.open_print())).id("go-print"))).maybe((w.asm.is_none() && w.massive() && !framed).then(|| go(t, "mill", say!("Mill it"), say!("Stock, tools and G-code"), "", act(|a| a.open_mill())).id("go-mill"))).kid(go(t, "export", say!("Export it"), say!("STEP, STL, 3MF and more"), "Ctrl E", act(|a| a.open_export()))).kid(go(t, "drawing", say!("Drawing"), say!("Sizes and tolerances on paper"), "", act(|a| a.open_paper())).id("go-drawing")).maybe((w.asm.is_none() && w.part.variants.is_empty()).then(|| go(t, "table", say!("In more sizes"), say!("A table, typed or pasted"), "", act(|a| a.show_table(true))).id("go-sizes"))).kid(go(t, "load", say!("Strength and heat"), say!("Does it hold? Does it swing? How hot does it get?"), "", act(|a| a.open_trial(None))).id("go-trial")).kid(go(t, "asm", say!("Put it together with others"), say!("Joints, movement, a parts list"), "", act(move |a| a.new_assembly(Some(id)))).id("go-assembly")).kid(go(t, "image", say!("Picture"), say!("A real picture or a turning video"), "", act(|a| a.open_picture())).id("go-picture")).kid(go(t, "people", say!("Show it to somebody"), say!("One file that opens in any browser, also on a phone"), "", act(|a| a.export_page())).id("go-page")).maybe(w.has.flat.then(|| go(t, "nest", say!("Cut from sheets"), say!("Laid onto a sheet, for laser, plasma or water"), "", act(|a| a.open_nest())).id("go-nest"))).kid(go(t, "differ", say!("Compare versions"), say!("What changed, in red and green"), "", act(|a| a.start("differ"))).id("go-differ")).kid(go(t, "section", say!("Look inside"), say!("Cut open, the part stays whole"), "X", act(|a| a.start("section")))).kid(go(t, "measure", say!("Measure"), say!("Point at one thing, then another"), "I", act(|a| a.start("measure")))));
    }
    l
}

fn checks(t: T, w: &Work, passed: bool) -> El {
    let make = (w.asm.is_none() && !w.shown.is_empty()).then(|| link(t, say!("Can it be made?"), act(|a| a.open_make())).id("go-make").tip(say!("Can it be made?"), "", say!("Printed, milled, bent from a sheet or moulded: what stands in the way, and what mends it")));
    let mut e = section(t, false).kid(row().gap(10.0).justify(Put::Between).align(Put::Center).kid(head(t, say!("Checks"))).maybe(make));
    let Some(b) = &w.built else { return e.kid(check(t, Mood::Plain, say!("Being built"), None)) };
    let bad: Vec<&app_engine::Done> = b.steps.iter().filter(|s| matches!(s.is, Is::Fails(_))).collect();
    let gone = b.steps.iter().filter(|s| b.left_out(s.id).is_some()).count();
    let waits = b.steps.iter().filter(|s| matches!(s.is, Is::Waits(_))).count() - gone;
    let (now, all) = (w.part.now.min(w.part.steps.len()), w.part.steps.len());
    e = e.kid(match &bad[..] {
        [] => check(t, Mood::Good, if now < all { say!("Built up to step {now} of {all}") } else if all == 1 { say!("The step works") } else { say!("All {all} steps work") }, None),
        [one] => check(t, Mood::Bad, say!("{} does not fit", w.part.step(one.id).map_or(say!("A step"), |s| Said::name(s.name.clone()))), Some(link(t, say!("Show"), act(|a| a.show_trouble())))),
        more => check(t, Mood::Bad, say!("{n} step does not fit|{n} steps do not fit", n = more.len()), Some(link(t, say!("Show"), act(|a| a.show_trouble())))),
    });
    if gone > 0 { e = e.kid(check(t, Mood::Plain, say!("{n} step is left out with one that is switched off|{n} steps are left out with one that is switched off", n = gone), None)); }
    if waits > 0 { e = e.kid(check(t, Mood::Plain, say!("{n} step waits for it|{n} steps wait for it", n = waits), None)); }
    if w.pale { return e.kid(check(t, Mood::Plain, say!("Shown pale: the last shape that worked"), None)); }
    if w.shown.is_empty() { return e.kid(check(t, Mood::Plain, say!("Nothing solid yet"), None)); }
    let open = crate::work::open_of(&w.part, &w.shown);
    if open > 0 { e = e.kid(check(t, Mood::Warn, if open == 1 && w.shown.len() == 1 { say!("The file does not say what it is made of") } else if open == w.shown.len() { say!("The file does not say what the bodies are made of") } else { say!("{n} body has no material|{n} bodies have no material", n = open) }, Some(link(t, say!("Choose"), act(|a| a.open_stock(vec![])))))); }
    if passed { e = e.kid(check(t, Mood::Warn, say!("The file says what it is made of, but it counts as {}", ecad_say::Word(material(&w.part.material).name)), Some(link(t, say!("Use the file's"), act(App::take_passed)).id("take-materials")))); }
    let Some(c) = &w.checks else { return e };
    if let Some(ok) = c.closed { e = e.kid(check(t, if ok { Mood::Good } else { Mood::Bad }, if ok { say!("Closed solid, no gaps") } else { say!("The skin has gaps") }, None)); }
    let open = w.shown.iter().filter(|s| s.solid.body.sheet).count();
    if open > 0 { e = e.kid(check(t, Mood::Plain, if open == 1 { say!("A surface, open and without thickness") } else { say!("{open} surfaces, open and without thickness") }, None)); }
    if let Some((wall, ..)) = &c.thin {
        let least = if material(&w.part.material).plastic() { 0.8 } else { 1.0 };
        e = e.kid(check(t, if *wall < least { Mood::Warn } else { Mood::Good }, say!("Thinnest wall {} mm", fmt(*wall, 2)), Some(link(t, say!("Show"), act(|a| a.show_thin())))));
    }
    e
}

/// The number that moves what is picked, large, and what else changes with it.
fn drive(v: &V<'_>, w: &Work, say: Said, n: &N) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = section(t, true).kid(row().min_h(38.0).gap(10.0).justify(Put::Between).kid(line(up(say), body(), t.ink2)).kid(a.num(n.clone(), "big", How::Big)));
    if let N::Doc(at) = n && let Some((name, At::Param(p))) = w.part.driver(at) {
        let users = w.part.users_of(&p).len();
        e = e.kid(marked(&say!("Changes the parameter **{name}**, which {n} step uses.|Changes the parameter **{name}**, which {n} steps use.", n = users), small(), t.ink3, t.ink2).wrap().margin(3.0, 0.0, 0.0, 0.0));
    }
    e
}

/// A face of a part beside this one.
fn face_beside(t: T, w: &Work, f: &Face) -> Vec<El> {
    let (k, name) = (f.step, w.beside_name(f.step).unwrap_or_default());
    let no = w.refused(&Sel::Face(*f));
    let mut l = vec![title(t, Some("inplace"), &name, says(t, say!("A part beside this one")))];
    if let Some(why) = &no { l.push(section(t, true).kid(note(t, Mood::Plain, why, vec![]))); } else { l.push(section(t, true).kid(para(if w.is_flat(f) { say!("Draw on this face, or project its edges into a sketch. What you take follows when that part changes.") } else { say!("In a sketch, Project takes its edges. What you take follows when that part changes.") }, body(), t.ink2))); }
    let mut e = list(t);
    if no.is_none() && w.is_flat(f) { e = e.kid(does(t, "sketch", say!("Sketch on it"))).kid(does(t, "plane", say!("Plane beside it"))); }
    l.push(e.kid(action(t, "straight", say!("Look at it"), "N", act(|a| a.look_at_it()))).kid(action(t, "inplace", &say!("Edit {name} in place"), "", act(move |a| a.go_beside(k)))));
    l
}
fn face(v: &mut V<'_>, w: &Work, f: &Face) -> Vec<El> {
    let t = v.t;
    if f.is_beside() { return face_beside(t, w, f); }
    let flat = w.is_flat(f);
    let mut l = vec![title(t, None, up(about::face_name(w, f)), made(t, w.part.step(f.step).map(|s| &**s)))];
    let moved = about::drive(w, f).map(|d| drive(v, w, d.say, &d.n));
    let mut e = section(t, moved.is_none());
    for (k, s) in crate::measure::alone(w, &Sel::Face(*f)) { e = e.kid(kv(t, k, value(t, s))); }
    e = e.maybe(crate::wear::line_now(v));
    l.extend(moved);
    l.push(e);
    let mut e = list(t);
    if flat { e = e.kid(does(t, "sketch", say!("Sketch on it"))).kid(does(t, "extrude", say!("Extrude"))).kid(does(t, "hole", say!("Hole"))); }
    if w.thread_of(f).is_some() { e = e.kid(does(t, "thread", say!("Thread"))); }
    if w.is_bent(f) { e = e.kid(does(t, "axis", say!("Axis through its middle"))).kid(does(t, "plane", say!("Plane that touches it"))); }
    if w.sheet_of(&app_doc::steps::On::Face(*f)).is_some() { e = e.kid(does(t, "text3d", say!("Write on it"))); }
    if flat && w.metal() { e = e.kid(does(t, "flange", say!("Fold sides up from it"))).kid(does(t, "hem", say!("Hem its edges"))); }
    if flat && w.metal() { e = e.kid(does(t, "stamp", say!("Press a form into it"))); } else if flat && !w.find_face(f).is_some_and(|(b, _)| w.shown[b].solid.body.sheet) { e = e.kid(does(t, "tosheet", say!("Convert to sheet"))); }
    e = e.kid(does(t, "round", say!("Fillet its edges"))).kid(does(t, "chamfer", say!("Chamfer its edges"))).kid(does(t, "measure", say!("Measure from it")));
    if w.part.step(f.step).is_some_and(|s| matches!(s.does, Does::Hole(_) | Does::Pattern(_) | Does::Round(_) | Does::Chamfer(_) | Does::Letters(_))) { e = e.kid(action(t, "trash", say!("Remove it"), "Del", act(|a| a.delete_picked()))); } else { e = e.kid(does(t, "erase", say!("Delete the face"))); }
    e = e.kid(does(t, "push", say!("Move it out or in"))).kid(does(t, "sheet", say!("Copy it as a surface")));
    l.push(e.kid(action(t, "straight", say!("Look at it"), "N", act(|a| a.look_at_it()))));
    l
}

fn edge(v: &mut V<'_>, w: &Work, e: &Edge) -> Vec<El> {
    let t = v.t;
    let mut q = section(t, true);
    for (k, s) in crate::measure::alone(w, &Sel::Edge(*e)) { q = q.kid(kv(t, k, value(t, s))); }
    vec![title(t, None, up(about::edge_name(w, e)), made(t, w.made_by(&Sel::Edge(*e)).and_then(|id| w.part.step(id)).map(|s| &**s))), q,
        if w.find_edge(e).is_some_and(|(b, i)| w.shown[b].is_rim(i)) { list(t).kid(does(t, "patch", say!("Close this opening"))).kid(does(t, "extend", say!("Let the surface go on"))).kid(does(t, "ruled", say!("Put a strip on it"))) } else { list(t).kid(does(t, "round", say!("Fillet it"))).kid(does(t, "chamfer", say!("Chamfer it"))) }.kid(does(t, "plane", say!("Plane across it"))).kid(does(t, "point", if w.is_ring(e) { say!("Point in its middle") } else { say!("Point on it") })).kid(does(t, "measure", say!("Measure from it")))]
}

/// All numbers of a step: its sizes first, then where it stands.
fn numbers(v: &V<'_>, s: &Step) -> El {
    let (a, t) = (v.a, v.t);
    let mut e = section(t, true);
    if let Some(k) = s.sketch() {
        for c in k.constraints().iter().filter(|c| c.kind.is_size()) {
            let n = doc(s.id, Key("size", c.id.number()));
            let Some(i) = a.info(&n) else { continue };
            e = e.kid(kv(t, i.name, a.num(n, "panel", How::Plain)));
        }
        return e;
    }
    if let (Some(l), Some(w)) = (s.words(), a.work()) { e = e.kid(kv(t, if l.contains('\n') { say!("Lines") } else { say!("Words") }, value(t, w.part.say(&w.vals, l).unwrap_or_else(|_| l.into())).shrink(1.0))); }
    let main = s.main();
    let many = matches!(&s.does, Does::Hole(h) if h.of == 0 && h.spots.len() > 1);
    let place = |k: &Key| matches!(k.0, "x" | "y" | "z") && !matches!(s.does, Does::Move(_));
    let all: Vec<Key> = s.numbers().iter().map(|n| n.0).filter(|k| k.1 == 0 && !(many && place(k)) && !(matches!(s.does, Does::Pattern(_)) && (place(k) || k.0 == "own"))).collect();
    for k in main.iter().copied().chain(all.iter().copied().filter(|k| Some(*k) != main && !place(k))).chain(all.iter().copied().filter(|k| Some(*k) != main && place(k))) {
        let big = Some(k) == main;
        e = e.kid(row().min_h(if big { 38.0 } else { 31.0 }).gap(10.0).justify(Put::Between).kid(line(s.about(k).0, if big { mid() } else { body() }, if big { t.ink } else { t.ink2 })).kid(a.num(doc(s.id, k), if big { "big" } else { "panel" }, if big { How::Big } else { How::Plain })));
    }
    if let Does::Hole(h) = &s.does && h.of != 0 && let Some(w) = a.work() { let n = w.taken(h).iter().filter(|d| d.2).count(); e = e.kid(kv(t, say!("Places"), value(t, Said::join([say!("{n} point|{n} points", n = n), w.part.step(h.of).map_or(say!("a sketch that is gone"), |s| Said::name(s.name.clone()))], ", ")).shrink(1.0))); }
    if many && let Does::Hole(h) = &s.does { e = e.kid(kv(t, say!("Places"), value(t, h.spots.len().to_string()))); }
    e
}

fn step(v: &mut V<'_>, w: &Work, id: u32) -> (Vec<El>, Option<El>) {
    let t = v.t;
    let Some(s) = w.part.step(id) else { return (vec![], None) };
    let (i, n) = (w.part.index(id).unwrap_or(0) + 1, w.part.steps.len());
    let is = w.built.as_ref().and_then(|b| b.step(id)).map(|d| &d.is);
    let name = |k: &u32| w.part.step(*k).map_or(say!("a step that is gone"), |s| Said::name(s.name.clone()));
    let say = match is { _ if s.off => say!("Switched off"), Some(Is::Fails(_)) => say!("Does not fit"), Some(Is::Waits(k)) => match w.built.as_ref().and_then(|b| b.left_out(id)) { Some(o) => say!("Left out with {}", name(&o)), None => say!("Waits for {}", name(k)) }, Some(Is::Later) => say!("Comes after the point you are at"), _ => say!("Step {i} of {n}") };
    let mut l = vec![title(t, Some(s.icon()), &s.name, says(t, say))];
    if let Some(Is::Fails(f)) = is {
        let fixes = w.mends.get(&id).cloned().unwrap_or_default();
        l.push(col().pads(0.0, 16.0, 10.0, 16.0).kid(note(t, Mood::Bad, &f.why, fixes.iter().take(4).map(|f| { let g = f.clone(); chip(t, None, &f.say, act(move |a| a.mend(&g))) }).collect())));
    }
    if let Does::Beside(q) = &s.does {
        let taken = w.part.users(id).len();
        let moved = w.moved_beside(id);
        let gone = !v.a.works.iter().any(|w| w.id == q.of);
        l[0] = title(t, Some(s.icon()), &s.name, says(t, say!("A part beside this one")));
        l.push(section(t, true).kid(para(if gone { say!("It is not in this project any more. What was taken from it stays as it was.") } else { say!("Something here was taken from it, and follows when it changes.") }, body(), t.ink2)).maybe(moved.then(|| note(t, Mood::Warn, say!("It stands somewhere else in the assembly now. Here it counts where it was."), vec![chip(t, None, say!("Take the new place"), act(move |a| a.restand(Some(id))))]).margin(8.0, 0.0, 0.0, 0.0))));
        l.push(list(t).maybe((!gone).then(|| action(t, "inplace", &say!("Edit {} in place", s.name), "Enter", act(move |a| a.go_beside(id))))).kid(action(t, "lock", say!("Follow it no more"), "", act(move |a| a.free_from(id)))));
        if taken > 0 { l.push(section(t, false).kid(head(t, say!("What takes from it"))).kid(row().wrap().gap(4.0).kids(w.part.users(id).into_iter().filter_map(|k| w.part.step(k)).map(|s| { let k = s.id; chip(t, Some(s.icon()), &s.name, act(move |a| a.pick(Sel::Step(k), false))) })))); }
        return (l, None);
    }
    if let Does::Circuit(c) = &s.does {
        let b = &c.board;
        let file = b.file.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
        let mut e = section(t, true).kid(kv(t, say!("File"), value(t, file).shrink(1.0))).kid(kv(t, say!("Size"), value(t, format!("{} × {} × {}", fmt(b.w, 1), fmt(b.d, 1), fmt(b.t, 2))))).kid(kv(t, say!("Parts on it"), value(t, b.things.len().to_string()))).kid(kv(t, say!("Screw holes"), value(t, b.pegs.len().to_string())));
        e = e.kid(match v.a.board_lost(&b.file) {
            Some(why) => note(t, Mood::Warn, &why.map_or_else(|| say!("Its file is not there any more. The board stays as it was, and its parts show as boxes."), |w| say!("Its file cannot be read: {w}")), vec![]).margin(8.0, 0.0, 0.0, 0.0),
            None => para(say!("When the file is saved again, the board here follows by itself. For what runs into what, every part on it counts as a box."), small(), t.ink3).margin(5.0, 0.0, 0.0, 0.0),
        });
        l.push(e);
    } else if let Does::File(f) = &s.does {
        let faces: usize = w.shown.iter().map(|x| x.solid.faces.iter().filter(|g| g.step == id).count()).sum();
        if let Some(m) = v.a.mesh_of(id) {
            l.push(section(t, true).kid(kv(t, say!("File"), value(t, f.name.clone()).shrink(1.0))).kids(crate::mesh::rows(t, v.a, id, m)));
        } else if f.is_mesh() {
            let mut s = section(t, true).kid(kv(t, say!("File"), value(t, f.name.clone()).shrink(1.0)));
            for x in w.shown.iter().filter(|x| x.solid.id.step == id) { if let Some(m) = crate::nets::mesh(x) { s = s.kids(crate::nets::rows(t, v.a, m)); } }
            l.push(s);
        } else { l.push(section(t, true).kid(kv(t, say!("File"), value(t, f.name.clone()).shrink(1.0))).kid(kv(t, say!("Faces"), value(t, wide(faces as f64)))).kid(para(say!("One fixed shape. What you add goes on top of it."), small(), t.ink3).margin(5.0, 0.0, 0.0, 0.0))); }
    } else { l.push(numbers(v, s)); }
    let mut e = list(t);
    match &s.does {
        Does::Sketch(_) => {
            e = e.kid(action(t, "sketch", say!("Open the sketch"), "Enter", act(move |a| a.edit_step(id)))).kid(does(t, "extrude", say!("Pull it up or cut with it")));
            e = e.kid(does(t, "frame", say!("Put profiles along its lines")));
            // what takes a drawing and does not stand in the bar
            if w.free_sketches(true).contains(&id) { e = e.kid(does(t, "revolve", say!("Turn it around a line"))); }
            if !w.shown.is_empty() && w.dotted().contains(&id) { e = e.kid(does(t, "hole", say!("Holes at its points"))); }
            if !w.shown.is_empty() { e = e.kid(does(t, "project", say!("Put it onto a face"))).kid(does(t, "rib", say!("Make ribs from its lines"))); }
        }
        d if crate::bars::is_net(d) => e = e.kid(action(t, "settings", say!("Edit"), "Enter", act(move |a| a.edit_step(id)))).kid(does(t, "frame", say!("Put profiles along it"))),
        Does::Frame(_) => e = e.kid(action(t, "settings", say!("Edit"), "Enter", act(move |a| a.edit_step(id)))).kid(does(t, "gusset", say!("Stiffen its corners"))).kid(does(t, "endcap", say!("Close its open ends"))).kid(does(t, "cutlist", say!("Cut list"))),
        d if crate::wood::is_wood(d) => e = e.kid(action(t, "settings", say!("Edit"), "Enter", act(move |a| a.edit_step(id)))).kid(does(t, "cutlist", say!("Cut list, holes and files"))).kid(does(t, "nest", say!("Lay the boards on sheets"))),
        Does::Curve(_) | Does::Meet(_) | Does::Bridge(_) => { e = e.kid(action(t, "settings", say!("Edit"), "Enter", act(move |a| a.edit_step(id)))).kid(does(t, "sweep", say!("Lead a wire or a shape along it"))).kid(does(t, "bridge", say!("Go on to another curve"))); }
        Does::File(_) | Does::Beside(_) => {}
        Does::Image(_) => { e = e.kid(action(t, "settings", say!("Edit"), "Enter", act(move |a| a.edit_step(id)))).kid(action(t, "sketch", say!("Trace it"), "", act(move |a| a.trace_image(id)))).kid(does(t, "sketch", say!("Draw over it"))); }
        Does::Circuit(c) => { let p = std::path::PathBuf::from(&c.board.file); e = e.kid(action(t, "case", say!("Make a case around it"), "", act(move |a| a.bring_board(p.clone())))); }
        d => {
            e = e.kid(action(t, "settings", if matches!(d, Does::Round(_) | Does::Chamfer(_)) { say!("Add or take out edges") } else { say!("Edit") }, "Enter", act(move |a| a.edit_step(id))));
            if matches!(d, Does::Mould(_)) { let on = w.open; e = e.kid(action(t, "mould", if on { say!("Close the mould") } else { say!("Open the mould") }, "", act(|a| a.open_lid()))); }
            if matches!(d, Does::Case(_)) { let on = w.open; e = e.kid(action(t, "case", if on { say!("Close the lid") } else { say!("Open the lid") }, "", act(|a| a.open_lid()))); }
            if let Some(k) = about::sketch_of(d).filter(|k| w.part.step(*k).is_some()) { e = e.kid(action(t, "sketch", say!("Change its sketch"), "", act(move |a| a.edit_step(k)))); }
        }
    }
    if let Some(k) = is_new_param(s) { e = e.kid(action(t, "copy", say!("Duplicate"), "Ctrl D", act(move |a| { a.pick(Sel::Step(k), false); a.copy_step(); }))); }
    l.push(e);
    let steps = |ids: Vec<u32>| row().wrap().gap(3.0).grow(1.0).justify(Put::End).kids(ids.into_iter().filter_map(|k| w.part.step(k)).map(|s| { let k = s.id; chip(t, Some(s.icon()), &s.name, act(move |a| a.pick(Sel::Step(k), false))).h(26.0) }));
    let (needs, users) = (s.uses().into_iter().filter(|k| w.part.step(*k).is_some()).collect::<Vec<_>>(), w.part.users(id));
    let tie = |name: Said, ids: Vec<u32>| row().align(Put::Start).pad(0.0, 3.0).gap(12.0).kid(text(name, body()).ink(t.ink2).margin(3.0, 0.0, 0.0, 0.0)).kid(steps(ids));
    let mut e = section(t, false).pads(8.0, 16.0, 12.0, 16.0);
    if !needs.is_empty() { e = e.kid(tie(say!("Needs"), needs)); }
    e = if users.is_empty() { e.kid(para(say!("No other step needs it"), body(), t.ink3).margin(2.0, 0.0, 2.0, 0.0)) } else { e.kid(tie(say!("Needed by"), users)) };
    l.push(e);
    let foot = row().kid(btn(t, Some(if s.off { "eye" } else { "eyeoff" }), if s.off { say!("Switch on") } else { say!("Switch off") }, Look::Plain, act(move |a| a.switch_step(id))).even()).kid(btn(t, Some("trash"), say!("Delete"), Look::Plain, act(|a| a.delete_picked())).even());
    (l, Some(foot))
}
/// Only shapes and holes can be repeated on their own.
fn is_new_param(s: &Step) -> Option<u32> { crate::tools::repeatable(&s.does).then_some(s.id) }

fn several(v: &mut V<'_>, w: &Work) -> Vec<El> {
    let t = v.t;
    let mut l = vec![title(t, None, &say!("{} things picked", w.sel.len()), None)];
    let mut e = section(t, true);
    for (i, p) in w.sel.iter().enumerate() {
        let p2 = p.clone();
        e = e.kid(row().id(("picked", i)).min_h(30.0).gap(8.0).kid(line(up(about::name(w, &p.what)), body(), t.ink).grow(1.0)).kid(ib_small(t, "close", false, act(move |a| a.pick_at(Some(p2.clone()), true))).tip(say!("Take it out"), "", "")));
    }
    let of: Vec<names::Body> = w.sel.iter().filter_map(|p| if let Sel::Body(b) = p.what { Some(b) } else { None }).collect();
    l.push(e.maybe((of.len() == w.sel.len()).then(|| material_row(t, "material-bodies", w, of))).maybe(crate::wear::line_now(v)));
    if let [a, b] = &w.sel[..] && let Some(r) = crate::measure::between(w, a, b) {
        let mut e = section(t, false).kid(row().min_h(36.0).gap(10.0).justify(Put::Between).kid(line(up(r.say.clone()), mid(), t.ink)).kid(text(if r.unit == "°" { format!("{}°", fmt(r.value, 3)) } else { format!("{} {}", fmt(r.value, 3), r.unit) }, size(20.0).weight(600).even()).ink(t.ink)));
        for (k, s) in r.rows { e = e.kid(kv(t, k, value(t, s))); }
        l.push(e);
    }
    let edges = w.sel.iter().all(|p| matches!(p.what, Sel::Edge(_) | Sel::Face(_)));
    let bodies = w.sel.iter().all(|p| matches!(p.what, Sel::Body(_)));
    let steps = w.sel.iter().all(|p| matches!(p.what, Sel::Step(_)));
    let mut e = list(t);
    if edges { e = e.kid(does(t, "round", say!("Fillet them"))).kid(does(t, "chamfer", say!("Chamfer them"))); }
    if bodies { e = e.kid(does(t, "combine", say!("Combine them"))).kid(does(t, "move", say!("Move them"))); if w.sel.iter().filter_map(|p| if let Sel::Body(b) = p.what { Some(b) } else { None }).all(|b| w.planks().contains(&b)) { e = e.kid(does(t, "joinery", say!("Join them as boards"))); } }
    if steps { e = e.kid(does(t, "pattern", say!("Repeat them"))).kid(does(t, "mirror", say!("Mirror them"))).kid(action(t, "trash", say!("Delete them"), "Del", act(|a| a.delete_picked()))); }
    e = e.kid(action(t, "close", say!("Clear the selection"), "Esc", act(|a| a.pick_at(None, false))));
    l.push(e);
    l
}

fn body_panel(v: &mut V<'_>, w: &Work, b: names::Body) -> Vec<El> {
    let t = v.t;
    let hide = w.part.look(b).hide;
    let mut e = list(t);
    if w.metal() { e = e.kid(action(t, "flat", say!("Flat pattern"), "", act(move |a| a.open_flat(Some(b))))); }
    if w.built.as_ref().is_some_and(|q| q.bars.contains_key(&b) || q.plates.contains_key(&b)) || w.planks().contains(&b) { e = e.kid(does(t, "cutlist", say!("Cut list"))); }
    let sheet = w.skins().contains(&b);
    let net = w.net_of(b).cloned();
    if net.is_some() { e = e.kid(does(t, "mend", say!("Repair it"))).kid(does(t, "fewer", say!("Give it fewer triangles"))).kid(does(t, "calm", say!("Smooth it"))).kid(does(t, "unmesh", say!("Make a solid of it"))).kid(does(t, "split", say!("Cut it with a plane"))); }
    if sheet { e = e.kid(does(t, "thicken", say!("Give it a thickness"))); if w.skins().len() > 1 { e = e.kid(does(t, "sew", say!("Sew it to others"))); } e = e.kid(does(t, "extend", say!("Let it go on"))).kid(does(t, "patch", say!("Close its openings"))); if w.shown.len() > 1 { e = e.kid(does(t, "split", say!("Split others with it"))); } } else if w.shown.len() > 1 { e = e.kid(does(t, "combine", say!("Join it with another"))); }
    e = e.kid(does(t, "move", say!("Move or turn it"))).kid(action(t, if hide { "eye" } else { "eyeoff" }, if hide { say!("Show it") } else { say!("Hide it") }, "V", act(move |a| a.show_body(b)))).kid(action(t, "text", say!("Rename it"), "F2", act(move |a| a.rename(Named::Body(b)))));
    vec![title(t, None, &w.body_name(b), made(t, w.part.step(b.step).map(|s| &**s))), section(t, true).kid(material_row(t, "material-body", w, vec![b])).maybe(crate::wood::grain_row(t, w, b)).maybe(crate::wear::line_now(v)).kids(body_facts(t, w, Some(b))).kids(net.map_or(vec![], |m| crate::nets::rows(t, v.a, &m))), e]
}

fn plane(t: T, w: &Work, o: &On) -> Vec<El> {
    let say = match o { On::Top => say!("Lies flat"), On::Front => say!("Stands up, seen from the front"), On::Right => say!("Stands up, seen from the right"), _ => say!("Made by a step") };
    vec![title(t, Some("plane"), &about::plane_name(w, o), says(t, say)), list(t).kid(does(t, "sketch", say!("Sketch on it"))).kid(action(t, "straight", say!("Look at it"), "N", act(|a| a.look_at_it()))).kid(action(t, "eyeoff", if w.planes.contains(o) { say!("Hide it") } else { say!("Show it") }, "V", act(|a| a.flip_seen())))]
}
fn shape(t: T, w: &Work, id: u32, closed: bool) -> Vec<El> {
    let name = w.part.step(id).map_or(String::new(), |s| s.name.clone());
    let mut e = list(t);
    if closed { e = e.kid(does(t, "extrude", say!("Pull it up or cut with it"))).kid(does(t, "revolve", say!("Turn it around a line"))); }
    vec![title(t, Some("sketch"), if closed { say!("Closed shape") } else { say!("Line") }, says(t, say!("In {name}"))), e.kid(action(t, "sketch", say!("Open the sketch"), "Enter", act(move |a| a.edit_step(id))))]
}

impl App {
    /// The sizes of the part to choose from.
    pub fn variants_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let l = w.part.variants.iter().enumerate().map(|(i, q)| entry(None, q.name.clone(), act(move |a| a.use_variant(i))).on(w.part.variant == Some(i))).collect();
        self.open_menu(To::Key(k), Side::BelowEnd, l);
    }

    /// Picks the thinnest place, so that it can be seen where it is.
    pub fn show_thin(&mut self) {
        let Some(w) = self.work() else { return };
        let Some((_, f, at)) = w.checks.as_ref().and_then(|c| c.thin.clone()) else { return };
        self.pick_at(Some(crate::work::Picked { what: Sel::Face(f), at: Some(at) }), false);
        self.look_at_it();
    }
}
