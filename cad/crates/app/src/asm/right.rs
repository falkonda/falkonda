//! What is picked of an assembly and what can be done with it. With nothing picked: how it stands as a whole.
use ecad_say::{Said, say};
use super::left::{all_kinds, joint_icon, joint_say, kind_say};
use super::nums::{ANum, n};
use super::{Asm, On, kind_name};
use crate::app::*;
use crate::kit::*;
use crate::num::How;
use crate::theme::*;
use crate::view::V;
use crate::view::right::{frame, go, title};
use crate::work::Work;
use app_doc::app_joint::{CompId, JointId, Kind, Unit};
use app_doc::assembly::Of;
use app_ui::el::{Put, Side, To, col, key, row, text};

pub fn panel(v: &mut V<'_>, w: &Work, a: &Asm) -> El {
    let t = v.t;
    if let Some(l) = a.joining.as_ref().and_then(|j| j.link) { return super::linking::steps(v, a, l); }
    if a.joining.is_some() { return joining(v, a); }
    if let Some(e) = super::cabling::making(v, a) { return e; }
    if a.run.is_some() { return super::running::panel(v, a); }
    if a.howto.is_some() { return super::howto_view::panel(v, a); }
    if a.mach.page.is_some() && a.mach_told().is_some() { return super::machines_view::panel(v, a); }
    if a.stack.is_some() { return super::stack_view::panel(v, a); }
    if let Some(s) = &a.swap { return super::swap::panel(v, a, s); }
    if let Some(super::many::Want::Seed { glass }) = a.want { return super::many::asks(v, glass); }
    let (list, foot) = match a.sel[..] {
        [] if a.doc.mech.components().is_empty() => (empty(v, w), None),
        [] => (whole(v, w, a), None),
        [On::Comp(c)] => comp(v, a, c),
        [On::Joint(j)] => joint(v, a, j),
        [On::Link(l)] => super::linking::panel(v, a, l),
        [On::Many(id)] => super::many::panel(v, a, id),
        [On::Cable(k)] => super::cabling::panel(v, a, k),
        _ => (several(v, a), None),
    };
    let one = match a.sel[..] { [On::Comp(c)] => Some((0, c.number())), [On::Joint(j)] => Some((1, j.number())), [On::Link(l)] => Some((2, l.number())), [On::Many(id)] => Some((3, id)), [On::Cable(k)] => Some((4, k)), _ => None };
    frame(t, ("right-asm", one), list, foot)
}
fn says(t: T, s: impl ecad_say::Say) -> Option<El> { Some(para(s, body(), t.ink2)) }
fn list(t: T) -> El { col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2) }

fn empty(v: &V<'_>, w: &Work) -> Vec<El> {
    let t = v.t;
    let parts = v.a.can_insert();
    let mut l = vec![title(t, None, Said::name(w.part.name.clone()), says(t, say!("An empty assembly")))];
    if !parts.is_empty() {
        let mut e = section(t, true).kid(head(t, say!("Put in a part of this project")));
        for (id, name, asm) in parts.into_iter().take(12) {
            let steps = v.a.works.iter().find(|w| w.id == id).map_or(0, |w| w.part.steps.len());
            e = e.kid(go(t, v.a.sign_of(id), &name, &if asm { say!("An assembly") } else if steps == 0 { say!("Still empty") } else { say!("{n} step|{n} steps", n = steps) }, "", act(move |a| a.insert(id))).id(("put-in", id)));
        }
        l.push(e);
    }
    l.push(section(t, l.len() == 1).kid(head(t, if l.len() == 1 { say!("Begin with") } else { say!("Or with something new") })).kid(go(t, "plus", say!("A new part"), say!("You make it here, and it shows here"), "", act(|a| a.insert_new()))).kid(go(t, "norm", say!("A standard part"), say!("Screws, bearings, profiles"), "", act(|a| a.open_norms()))).kid(go(t, "gear", say!("Gears"), say!("A pair, a planetary set or a worm for your torque"), "", act(|a| a.open_gears(None))).id("go-gear")).kid(go(t, "import", say!("A file"), say!("STEP, Fusion 360 or SolidWorks"), "Ctrl O", act(|a| a.open_dialog()))).kid(go(t, "board", say!("A circuit board"), say!("KiCad, with all its parts"), "", act(|a| a.ask_board(|a, p| a.bring_circuit(p))))));
    l
}

fn facts(t: T, a: &Asm, of: Option<CompId>) -> Vec<El> {
    let (vol, g, _) = a.mass(of);
    if vol <= 0.0 && g <= 0.0 { return vec![]; }
    let s = a.bounds(of).size();
    let mm = |x: f64| fmt(x, if x.abs() < 10.0 { 2 } else { 1 });
    let open = a.open(of);
    let mass = if g <= 0.0 && open > 0 { value(t, say!("needs a material")) } else { value(t, grams(g)) };
    let row = kv(t, if open > 0 && g > 0.0 { say!("Mass so far") } else { say!("Mass") }, mass);
    let said = of.filter(|c| a.doc.robot.heft(c.number()).is_some());
    let own = said.map(|c| kv(t, say!("As its file says"), link(t, say!("Weigh it by its material"), act(move |a| { a.asm_edit(|d| { let mut l = d.robot.limb(c.number()); l.heft = None; d.robot.set_limb(c.number(), l); Ok(()) }); }))));
    let mut l = vec![if open > 0 { row.tip(say!("Mass"), "", say!("A part without a material does not count. The parts list says which")) } else { row }, kv(t, say!("Size"), value(t, say!("{} × {} × {}", mm(s.x), mm(s.y), mm(s.z))))];
    if let Some(o) = own { l.insert(1, o); }
    l
}

fn whole(v: &mut V<'_>, w: &Work, a: &Asm) -> Vec<El> {
    let t = v.t;
    let lines = v.a.asm_lines();
    let all: usize = lines.iter().map(|l| l.count).sum();
    let mut l = vec![title(t, None, Said::name(w.part.name.clone()), None), section(t, true).kids(facts(t, a, None)).kid(kv(t, say!("Parts"), link(t, if all == lines.len() { Said::measure(all.to_string()) } else { say!("{all}, {} different", lines.len()) }, act(|a| a.show_list(true)))))];
    l.push(checks(v, a));
    let mut e = section(t, false).kid(head(t, say!("Go on with")));
    if a.doc.mech.joints().is_empty() && a.doc.mech.components().len() > 1 { e = e.kid(go(t, "joint", say!("Join two parts"), say!("Click a place on one, then a place on the other"), "J", act(|a| a.join_start())).id("go-join")); }
    if v.a.can_link() && a.doc.mech.links().is_empty() { e = e.kid(go(t, "drive", say!("Motion link"), say!("Gears, belts, racks and cams: one part drives another"), "L", act(|a| a.link_start())).id("go-link")); }
    e = e.kid(go(t, "insert", say!("Insert a part"), say!("Of this project, a new one, or a file"), "I", act(|a| a.insert_menu(To::Key(key("go-insert")), Side::Before))).id("go-insert")).kid(go(t, "norm", say!("Standard parts"), say!("Click a hole, and the right screw is in it"), "", act(|a| a.open_norms())).id("go-norm")).kid(go(t, "gear", say!("Gears"), say!("Say torque and ratio, and get a set that turns"), "", act(|a| a.open_gears(None))).id("go-gear"));
    if !a.pieces.is_empty() { e = e.kid(go(t, "fasten", say!("Fasten"), say!("The right screw for every hole, and holes where there are none"), "F", act(|a| a.open_fasten())).id("go-fasten")).kid(super::cabling::offer(t, a)); }
    if all > 1 { e = e.kid(go(t, "explode", say!("Exploded view"), say!("Shows how it goes together"), "", act(|a| a.explode()))).kid(go(t, "howto", say!("Assembly instructions"), say!("Step by step, as PDF, for the browser or as a film"), "", act(|a| a.open_howto()))).kid(go(t, "stack", say!("Tolerance stack-up"), say!("Does it still fit when every part is a bit off?"), "", act(|a| a.open_stack())).id("go-stack")).kid(go(t, "list", say!("Parts list"), say!("How many of each, with their mass"), "", act(|a| a.show_list(true)))); }
    if all > 0 { e = e.kid(go(t, "load", say!("Strength and heat"), say!("Do the parts and screws hold? Does it swing?"), "", act(|a| a.open_trial(None))).id("go-trial")).kid(go(t, "export", say!("Export it"), say!("Every part in its place"), "Ctrl E", act(|a| a.open_export()))).when(!a.doc.mech.joints().is_empty(), |e| e.kid(go(t, "motor", say!("Robot for a simulator"), say!("For ROS, Gazebo, MuJoCo or Isaac Sim"), "", act(|a| a.open_robot())).id("go-robot"))).kid(go(t, "drawing", say!("Drawing"), say!("On paper, with a parts list and a number at each part"), "", act(|a| a.open_paper())).id("go-drawing")).kid(go(t, "differ", say!("Compare versions"), say!("What changed, in red and green"), "", act(|a| a.start("differ"))).id("go-differ")).kid(go(t, "nest", say!("Cut from sheets"), say!("All flat parts on few sheets, for laser, plasma or water"), "", act(|a| a.open_nest())).id("go-nest")).kid(go(t, "image", say!("Picture"), say!("A real picture, or a video in which it moves"), "", act(|a| a.open_picture())).id("go-picture")).kid(go(t, "people", say!("Show it to somebody"), say!("One file that opens in any browser, also on a phone"), "", act(|a| a.export_page())).id("go-page")).kid(go(t, "section", say!("Look inside"), say!("Cut the view open, the parts stay whole"), "X", act(|a| a.start("section")))); }
    e = e.kid(go(t, "machine", say!("Machine parts"), say!("A shaft, a bearing, a bolted joint or a spring that holds: say what it has to do"), "", act(|a| super::machines_view::menu(a, To::Key(key("go-machine"))))).id("go-machine"));
    l.push(e);
    l
}

/// A line for each two that run into each other, only those with `of` in them where it is told. Many alike in a group are one line.
fn clashes(t: T, a: &Asm, of: Option<CompId>, mut e: El) -> El {
    struct Two { p: CompId, q: CompId, first: usize, depth: f64, pairs: Vec<(CompId, CompId)> }
    let mut told: Vec<Two> = vec![];
    for (i, h) in a.check.hits.iter().enumerate() {
        let (p, q) = (a.pieces[h.a].comp, a.pieces[h.b].comp);
        if of.is_some_and(|o| !a.doc.mech.is_in(p, o) && !a.doc.mech.is_in(q, o)) { continue; }
        // in the panel of one thing its own name stands there, not that of its group
        let up = |c: CompId| if of == Some(c) { c } else { a.unit(c) };
        let (x, y) = if up(p) == up(q) { (p, q) } else { (up(p), up(q)) };
        match told.iter_mut().find(|w| (w.p, w.q) == (x, y) || (w.p, w.q) == (y, x)) { Some(w) => if !w.pairs.contains(&(p, q)) { w.pairs.push((p, q)); }, None => told.push(Two { p: x, q: y, first: i, depth: h.depth, pairs: vec![(p, q)] }) }
    }
    let n = told.len();
    if of.is_none() && n > 0 {
        let on = a.check.colours();
        e = e.kid(switch(t, say!("Overlaps in orange"), on, act(move |a| a.colour_clashes(!on))).id("clash-colour").tip(say!("Overlaps in orange"), "", say!("Colours all parts that run into each other. Without it only the two you look at with Show are orange")));
        if n > 1 { e = e.kid(row().margin(0.0, 0.0, 6.0, 0.0).kid(link(t, say!("All of them are meant to"), act(|a| a.allow_found())).id("clash-all").tip(say!("All of them are meant to"), "", say!("Takes every overlap off the list, such as press fits and threads in a file of another program")))); }
    }
    let some = if a.check.all { n } else if n > 6 { 5 } else { n };
    for w in told.into_iter().take(some) {
        let (i, pairs, mm) = (w.first, w.pairs, fmt(w.depth, 2));
        let say = if pairs.len() > 1 { say!("{} and {} run into each other in {} places, up to {mm} mm deep", a.name(w.p), a.name(w.q), pairs.len()) } else { say!("{} runs {mm} mm into {}", a.name(w.p), a.name(w.q)) };
        e = e.kid(check(t, Mood::Bad, say, None)).kid(row().gap(10.0).kid(link(t, say!("Show"), act(move |a| a.show_hit(i)))).kid(link(t, say!("It is meant to"), act(move |a| a.allow_all(&pairs)))).margin(0.0, 0.0, 6.0, 27.0));
    }
    if n > 6 { let all = a.check.all; e = e.kid(row().margin(0.0, 0.0, 6.0, 27.0).kid(link(t, &if all { say!("Show only the worst") } else { say!("Show {} more", n - some) }, act(move |a| { if let Some(a) = a.asm_mut() { a.check.all = !all; } a.dirty = true; })))); }
    e
}
/// The same for the panel of one thing: nothing where nothing is wrong.
fn trouble(t: T, a: &Asm, of: Option<CompId>) -> Option<El> {
    let any = a.apart <= 0.0 && a.check.hits.iter().any(|h| of.is_none_or(|o| [h.a, h.b].into_iter().any(|i| a.doc.mech.is_in(a.pieces[i].comp, o))));
    any.then(|| clashes(t, a, of, section(t, false).kid(head(t, say!("Checks")))))
}
/// Whether anything runs into anything else, what can move, and what is wrong.
fn checks(v: &V<'_>, a: &Asm) -> El {
    let t = v.t;
    let mut e = section(t, false).kid(head(t, say!("Checks")));
    if v.a.shapes_busy() > 0 { return e.kid(check(t, Mood::Plain, say!("The parts are being built"), None)); }
    if a.missing > 0 { e = e.kid(check(t, Mood::Warn, if a.missing == 1 { say!("One part has nothing solid to show") } else { say!("{} parts have nothing solid to show", a.missing) }, None)); }
    for j in &a.lost { let j = JointId::new(*j); e = e.kid(check(t, Mood::Warn, say!("{} lost the face it was on", a.joint_name(j)), Some(link(t, say!("Show"), act(move |a| a.asm_pick(Some(On::Joint(j)), false)))))); }
    match &a.check.hits[..] {
        _ if a.apart > 0.0 => e = e.kid(check(t, Mood::Plain, say!("Pulled apart, so nothing is checked"), None)),
        [] if a.pieces.len() > 1 => e = e.kid(if a.check.waits() && !a.check.done { check(t, Mood::Plain, say!("Looking for parts that run into each other"), None) } else { check(t, Mood::Good, say!("No part runs into another"), None) }),
        _ => e = clashes(t, a, None, e),
    }
    e = crate::fasten::checks(v, a, e);
    e = super::cabling::checks(t, a, e);
    e = super::machines_view::checks(t, a, e);
    if let Some(s) = &a.check.state {
        if let Some(c) = &s.clash { e = e.kid(check(t, Mood::Bad, c.why.clone(), None)); }
        else if s.free == 0 && a.pieces.len() > 1 { e = e.kid(check(t, Mood::Good, say!("Everything is held"), None)); }
        else if s.free > 0 {
            e = e.kid(check(t, Mood::Plain, say!("It can move in {n} way|It can move in {n} ways", n = s.free), None));
            for w in a.check.ways.iter().take(4) { e = e.kid(para(w.say.clone(), small(), t.ink3).margin(0.0, 0.0, 4.0, 27.0)); }
            if a.check.ways.len() > 4 { e = e.kid(para(say!("And {} more.", a.check.ways.len() - 4), small(), t.ink3).margin(0.0, 0.0, 4.0, 27.0)); }
        }
    }
    e
}

fn joining(v: &V<'_>, a: &Asm) -> El {
    let t = v.t;
    let Some(j) = &a.joining else { return row() };
    let step = |n: usize, now: bool, done: bool, name: Said, say: Said| row().align(Put::Start).gap(11.0).pad(0.0, 8.0).kid(row().size(24.0, 24.0).round(12.0).justify(Put::Center).fill(if now { t.blue } else { t.well }).kid(if done { app_ui::el::icon("check", 16.0).ink(t.green) } else { text(n.to_string(), mid()).ink(if now { t.main_ink } else { t.ink3 }) })).kid(col().grow(1.0).kid(line(name, if now { bold() } else { body() }, if now { t.ink } else { t.ink2 })).kid(para(say, small(), t.ink3)));
    let on = |h: &Option<super::joining::Held>| h.as_ref().map(|h| say!("{} of {}", super::joining::taken_name(&h.at.from).large(), a.name(h.at.on)));
    frame(t, "joining", vec![title(t, Some("joint"), say!("Join two parts"), says(t, say!("They come together, and move the way the joint lets them"))),
        section(t, true).kid(step(1, j.first.is_none(), j.first.is_some(), say!("A place on one part"), on(&j.first).unwrap_or_else(|| say!("A hole, a shaft, a face, an edge or a corner"))))
            .kid(step(2, j.first.is_some(), false, say!("A place on the other"), if j.first.is_some() { if j.say.is_empty() { say!("Point at where it belongs") } else { j.say.clone() } } else { say!("The two places come together") }))],
        Some(row().kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| { a.asm_escape(); })).even())))
}


fn comp(v: &mut V<'_>, a: &Asm, c: CompId) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(q) = a.doc.mech.component(c) else { return (vec![], None) };
    let own = a.doc.comp(c);
    let of = match own.of { Of::Part(p) | Of::Assembly(p) => app.works.iter().find(|w| w.id == p), Of::Group => None };
    let norm = app.norm_of(c).and_then(|n| n.family());
    let under = match (&own.of, of) { _ if norm.is_some() => norm.filter(|f| !f.norm.is_empty()).and_then(|f| says(t, f.norm)), (Of::Group, _) => says(t, say!("A group of {n} part|A group of {n} parts", n = a.pieces_in(c))), (_, Some(w)) => Some(row().gap(5.0).kid(text(say!("Shows"), body()).ink(t.ink2)).kid(link(t, &w.part.name, act(move |a| a.open_comp(c))).shrink(1.0))), _ => says(t, say!("Its part is not in this project any more")) };
    let sign = match own.of { Of::Group => "group", Of::Part(p) | Of::Assembly(p) => v.a.sign_of(p) };
    let ground = q.ground;
    let mut l = vec![title(t, Some(sign), a.name(c), under)];
    if let Some(e) = super::gearing::part_of(v, a, c) { l.push(e); }
    let copy = a.doc.copy_of(c).is_some();
    l.extend(super::many::about(t, a, c));
    if norm.is_some() { l.push(section(t, true).kid(btn(t, None, say!("Change size or kind"), Look::Plain, act(move |a| a.norms_edit(c))).margin(0.0, 0.0, 4.0, 0.0))); }
    // the way into the part comes first
    if norm.is_none() && of.is_some() && matches!(own.of, Of::Part(_)) { l.push(section(t, true).kid(btn(t, Some("inplace"), say!("Edit in place"), Look::Main, act(move |a| a.edit_in_place(c))).id("edit-in-place").tip(say!("Edit in place"), "Enter", say!("Change this part here, between the others. It can take their edges and faces\nAlso known as Edit in context, Edit component"))).pads(2.0, 16.0, 12.0, 16.0)); }
    l.extend(super::machines_view::of_comp(t, a, c, app.thing_of(c)));
    let mut e = section(t, true);
    if !copy { e = e.kid(switch(t, say!("Stands on the ground"), ground, act(move |a| a.fix_comp(c, !ground))).id("ground")); }
    if own.of == Of::Group { let firm = !q.flexible; e = e.kid(switch(t, say!("Moves as one piece"), firm, act(move |a| { a.asm_edit(|d| d.mech.set_flexible(c, firm).map_err(|e| e.why)); }))); }
    if let (Of::Part(_), Some(w), false) = (&own.of, of, copy) && !w.part.variants.is_empty() {
        let names: Vec<(usize, String)> = w.part.variants.iter().enumerate().map(|(i, q)| (w.part.no_of(i), q.name.clone())).collect();
        let of = w.id;
        let now = own.row.and_then(|r| w.part.size_no(r)).map(|q| q.name.clone()).map_or(say!("As the part"), Said::name);
        e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Variant"), body(), t.ink2)).kid(select(t, "row-comp", None, &now, 30.0, move |a, k| {
            let is = a.asm().and_then(|a| a.doc.comp(c).row);
            let set = |r: Option<usize>| act(move |a: &mut App| { a.asm_edit(|d| { if let Some(q) = d.comps.get_mut(&c.number()) { q.row = r; } Ok(()) }); });
            let mut l = vec![entry(None, say!("As the part"), set(None)).on(is.is_none()), divider()];
            l.extend(names.iter().map(|(i, n)| entry(None, n.clone(), set(Some(*i))).on(is == Some(*i))));
            l.push(divider());
            l.push(entry(Some("table"), say!("Open the table of sizes"), act(move |a| { a.go(Some(of)); a.show_table(true); })));
            a.open_menu(To::Key(k), Side::BelowEnd, l);
        }).max_w(196.0)));
    }
    let (more, stands) = super::setups::inside(v, c, &own, e);
    e = super::setups::in_it(t, a, c, &own, more).maybe(crate::wear::line_now(v));
    let facts = facts(t, a, Some(c));
    e = if own.out { e } else if facts.is_empty() && own.of != Of::Group { e.kid(note(t, Mood::Plain, if v.a.shapes_busy() > 0 { say!("It is being built") } else { say!("There is nothing solid in it yet") }, vec![])) } else { e.kids(facts) };
    l.push(e);
    l.extend(stands);
    l.extend(trouble(t, a, Some(c)));
    l.extend(crate::fasten::trouble(t, a, c));
    let joints: Vec<(JointId, &'static str)> = a.doc.mech.joints_of(c).map(|j| (j.id, joint_icon(&j.kind))).collect();
    let mut e = section(t, false).kid(head(t, say!("Joints")));
    e = if joints.is_empty() { e.kid(para(if ground { say!("Nothing is joined to it yet.") } else { say!("Nothing holds it yet. Drag it on the stage, or join it to another part.") }, size(14.0), t.ink3)) } else { e.kid(row().wrap().gap(4.0).kids(joints.into_iter().map(|(j, ic)| chip(t, Some(ic), &a.joint_name(j), act(move |a| a.asm_pick(Some(On::Joint(j)), false)))))) };
    let ids: Vec<JointId> = a.doc.mech.joints_of(c).map(|j| j.id).collect();
    let tied = super::linking::chips(t, a, |l| a.linked(l.id).map_or_else(|| ids.iter().any(|j| super::linking::has(l, *j)), |(x, y)| x == c || y == c));
    if !tied.is_empty() { e = e.kid(row().wrap().gap(4.0).margin(4.0, 0.0, 0.0, 0.0).kids(tied)); }
    l.push(e.kid(btn(t, Some("joint"), say!("Join it"), Look::Plain, act(|a| a.join_start())).margin(8.0, 0.0, 0.0, 0.0)));
    if !copy {
        let mut e = section(t, false).kid(head(t, say!("Where it is")));
        for (i, name) in ["X", "Y", "Z"].into_iter().enumerate() { e = e.kid(kv(t, name, app.anum(ANum::At(c.number(), i as u8), "panel"))); }
        l.push(e);
    }
    let mut e = list(t);
    if of.is_some() { let asm = matches!(own.of, Of::Assembly(_)); e = e.kid(action(t, sign, if asm { say!("Open this assembly") } else { say!("Open its part alone") }, if asm { "Enter" } else { "" }, act(move |a| a.open_comp(c)))); }
    if own.of != Of::Group { e = e.kid(action(t, "replace", say!("Replace it with another part"), "", act(move |a| a.swap_start(c)))); }
    l.push(e.kid(action(t, "copy", say!("One more of it"), "", act(move |a| a.copy_comp(c)))).kid(action(t, "pattern", say!("Pattern: many of it"), "", act(|a| a.repeat_start(false)))).kid(action(t, "mirror", say!("Mirror it"), "", act(|a| a.repeat_start(true)))).kid(action(t, "group", say!("Put it in a group"), "G", act(|a| a.group()))).kid(action(t, "eye", say!("Only this one"), "", act(move |a| a.only_comp(c)))));
    let foot = row().kid(btn(t, Some(if own.hide { "eye" } else { "eyeoff" }), if own.hide { say!("Show") } else { say!("Hide") }, Look::Plain, act(move |a| a.show_comp(c))).even()).kid(btn(t, Some("trash"), say!("Delete"), Look::Plain, act(|a| a.asm_delete())).even()).gap(8.0);
    (l, Some(foot))
}

fn several(v: &V<'_>, a: &Asm) -> Vec<El> {
    let t = v.t;
    let ids = a.comps();
    let mut l = vec![title(t, None, &say!("{n} component|{n} components", n = ids.len()), None)];
    l.extend(crate::wear::line_now(v).map(|e| section(t, true).kid(e)));
    if let [x, y] = ids[..] {
        let hit = a.check.hits.iter().find(|h| { let (p, q) = (a.pieces[h.a].comp, a.pieces[h.b].comp); (a.doc.mech.is_in(p, x) && a.doc.mech.is_in(q, y)) || (a.doc.mech.is_in(p, y) && a.doc.mech.is_in(q, x)) });
        let meant = a.doc.meant.contains(&(x.number().min(y.number()), x.number().max(y.number())));
        let mut e = section(t, false);
        e = match (hit, &a.check.gap) { (Some(h), _) => e.kid(check(t, Mood::Bad, say!("They run {} mm into each other", fmt(h.depth, 2)), None)), (None, Some(g)) => e.kid(kv(t, say!("Nearest"), value(t, if g.mm < 1e-3 { say!("They touch") } else { say!("{} mm", fmt(g.mm, 2)) }))), _ => e.kid(kv(t, say!("Nearest"), value(t, "…"))) };
        l.push(e.kid(switch(t, say!("They may overlap"), meant, act(move |a| a.allow(x, y)))));
    }
    if v.a.can_link() && ids.len() == 2 { l.push(list(t).kid(action(t, "drive", say!("Motion link between them"), "L", act(|a| a.link_start())))); }
    l.push(list(t).kid(action(t, "joint", say!("Join two parts"), "J", act(|a| a.join_start()))).kid(action(t, "pattern", say!("Pattern: many of them"), "", act(|a| a.repeat_start(false)))).kid(action(t, "mirror", say!("Mirror them"), "", act(|a| a.repeat_start(true)))).kid(action(t, "group", say!("Put them in a group"), "G", act(|a| a.group()))).kid(action(t, "trash", say!("Delete them"), "Del", act(|a| a.asm_delete()))));
    l
}

fn joint(v: &mut V<'_>, a: &Asm, id: JointId) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(j) = a.doc.mech.joint(id) else { return (vec![], None) };
    let no = id.number();
    let kind = j.kind;
    let mut l = vec![title(t, Some("joint"), &a.joint_name(id), says(t, joint_say(a, id)))];
    if let Some((id, of)) = a.doc.joint_of(id) {
        let m = a.doc.many(id).map_or(String::new(), |m| m.name.clone());
        let mut e = section(t, true).kid(row().wrap().gap(5.0).kid(text(say!("Made after"), body()).ink(t.ink2)).kid(link(t, &a.joint_name(of), act(move |a| a.asm_pick(Some(On::Joint(of)), false)))).kid(text(say!("in", as "a row of copies"), body()).ink(t.ink2)).kid(link(t, &m, act(move |a| a.asm_pick(Some(On::Many(id)), false)))));
        for (k, ((_, name), _)) in kind.values().iter().zip(j.values()).enumerate() { e = e.kid(kv(t, Said::known(*name).large(), app.num(n(ANum::Now(no, k as u8)), "panel", How::Plain))).kid(row().kid(app.joint_slider(j.id, k as u8))); }
        l.push(e);
        return (l, None);
    }
    // asked as if it was not there yet, or it would be found to be in its own way
    let mut without = a.doc.mech.clone();
    without.remove_joint(id);
    let why = without.guess(&j.a, &j.b).into_iter().find(|g| std::mem::discriminant(&g.ask.kind) == std::mem::discriminant(&kind)).map_or_else(|| kind_say(&kind), |g| g.why);
    let mut e = section(t, true);
    if a.lost.contains(&no) { e = e.kid(note(t, Mood::Warn, say!("The face it was on is not there any more. It stays where it was."), vec![chip(t, None, say!("Make it again"), act(move |a| { a.asm_delete(); a.join_start(); }))])); }
    e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Kind"), body(), t.ink2)).kid(select(t, "joint-kind", None, kind_name(&kind), 30.0, move |a, k| {
        let l = all_kinds(kind).into_iter().map(|(q, n)| entry(Some(joint_icon(&q)), n, act(move |a| a.joint_kind(id, q))).hint(kind_say(&q)).on(std::mem::discriminant(&q) == std::mem::discriminant(&kind))).collect();
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }).max_w(196.0))).kid(para(why, small(), t.ink3).margin(0.0, 0.0, 4.0, 0.0));
    if matches!(kind, Kind::Screw { .. }) { e = e.kid(kv(t, say!("Rise of one turn"), app.anum(ANum::Pitch(no), "panel"))); }
    l.push(e);
    for (k, ((unit, name), v)) in kind.values().iter().zip(j.values()).enumerate() {
        let k8 = k as u8;
        let (limits, held) = (v.lo.is_some() || v.hi.is_some(), v.drive.is_some());
        let deg = *unit == Unit::Degrees;
        let mut e = section(t, false).kid(row().min_h(38.0).gap(10.0).justify(Put::Between).kid(line(Said::known(*name).large(), mid(), t.ink)).kid(app.num(n(ANum::Now(no, k8)), if k == 0 { "big" } else { "panel" }, How::Big)))
            .kid(row().kid(app.joint_slider(id, k8)))
            .kid(switch(t, if deg { say!("Turns only so far") } else { say!("Goes only so far") }, limits, act(move |a| a.joint_limits(id, k8))).id(("limits", k)));
        if limits {
            let mut r = row().min_h(32.0).gap(8.0).justify(Put::End);
            if v.lo.is_some() { r = r.kid(line(say!("From"), body(), t.ink2)).kid(app.anum(ANum::Lo(no, k8), "panel")); }
            if v.hi.is_some() { r = r.kid(line("to", body(), t.ink2)).kid(app.anum(ANum::Hi(no, k8), "panel")); }
            e = e.kid(r);
        }
        l.push(e.kid(switch(t, say!("Hold it here"), held, act(move |a| a.joint_hold(id, k8))).id(("hold", k)).tip(say!("Hold it here"), "", say!("Like a motor that is braked: nothing else moves it"))));
    }
    let tied = super::linking::chips(t, a, |l| super::linking::has(l, id));
    if !tied.is_empty() { l.push(section(t, false).kid(head(t, say!("Moves with"))).kid(row().wrap().gap(4.0).kids(tied))); }
    l.extend(trouble(t, a, None));
    let mut e = section(t, false).kid(head(t, say!("How it sits"))).kid(kv(t, say!("Distance"), app.anum(ANum::Offset(no), "panel")));
    if !matches!(kind, Kind::Ball) { e = e.kid(kv(t, say!("Turned by"), app.anum(ANum::Start(no), "panel"))); }
    l.push(e.kid(row().gap(6.0).margin(6.0, 0.0, 0.0, 0.0).kid(btn(t, Some("flip"), say!("Turn over"), Look::Plain, act(move |a| a.joint_flip(id))).even()).kid(btn(t, Some("angle"), say!("Quarter"), Look::Plain, act(move |a| a.joint_quarter(id))).even().tip(say!("A quarter turn"), "", ""))));
    if kind.free() > 0 { let runs = a.play.is_some(); l.push(list(t).kid(action(t, if runs { "halt" } else { "play" }, if runs { say!("Stop") } else { say!("Show how it moves") }, "Enter", act(move |a| a.show_joint(id))))); }
    let on = j.on;
    let foot = row().gap(8.0).kid(btn(t, Some(if on { "eyeoff" } else { "eye" }), if on { say!("Switch off") } else { say!("Switch on") }, Look::Plain, act(move |a| a.joint_on(id))).even()).kid(btn(t, Some("trash"), say!("Delete"), Look::Plain, act(|a| a.asm_delete())).even());
    (l, Some(foot))
}
