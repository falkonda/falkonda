//! What is picked of an assembly and what can be done with it. With nothing picked: how it stands as a whole.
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
    let (list, foot) = match a.sel[..] {
        [] if a.doc.mech.components().is_empty() => (empty(v, w), None),
        [] => (whole(v, w, a), None),
        [On::Comp(c)] => comp(v, a, c),
        [On::Joint(j)] => joint(v, a, j),
        [On::Link(l)] => super::linking::panel(v, a, l),
        [On::Cable(k)] => super::cabling::panel(v, a, k),
        _ => (several(v, a), None),
    };
    let one = match a.sel[..] { [On::Comp(c)] => Some((0, c.number())), [On::Joint(j)] => Some((1, j.number())), [On::Link(l)] => Some((2, l.number())), [On::Cable(k)] => Some((3, k)), _ => None };
    frame(t, ("right-asm", one), list, foot)
}
fn says(t: T, s: impl Into<String>) -> Option<El> { Some(para(s, body(), t.ink2)) }
fn list(t: T) -> El { col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2) }

fn empty(v: &V<'_>, w: &Work) -> Vec<El> {
    let t = v.t;
    let parts = v.a.can_insert();
    let mut l = vec![title(t, None, &w.part.name, says(t, "An empty assembly"))];
    if !parts.is_empty() {
        let mut e = section(t, true).kid(head(t, "Put in a part of this project"));
        for (id, name, asm) in parts.into_iter().take(12) {
            let steps = v.a.works.iter().find(|w| w.id == id).map_or(0, |w| w.part.steps.len());
            e = e.kid(go(t, v.a.sign_of(id), &name, &if asm { "An assembly".to_string() } else if steps == 0 { "Still empty".into() } else { count(steps, "step", "steps") }, "", act(move |a| a.insert(id))).id(("put-in", id)));
        }
        l.push(e);
    }
    l.push(section(t, l.len() == 1).kid(head(t, if l.len() == 1 { "Begin with" } else { "Or with something new" })).kid(go(t, "plus", "A new part", "You make it here, and it shows here", "", act(|a| a.insert_new()))).kid(go(t, "norm", "A standard part", "Screws, bearings, profiles", "", act(|a| a.open_norms()))).kid(go(t, "import", "A file", "STEP, Fusion 360 or SolidWorks", "Ctrl O", act(|a| a.open_dialog()))).kid(go(t, "board", "A circuit board", "KiCad, with all its parts", "", act(|a| a.ask_board(|a, p| a.bring_circuit(p))))));
    l
}

fn facts(t: T, a: &Asm, of: Option<CompId>) -> Vec<El> {
    let (vol, g, _) = a.mass(of);
    if vol <= 0.0 { return vec![]; }
    let s = a.bounds(of).size();
    let mm = |x: f64| fmt(x, if x.abs() < 10.0 { 2 } else { 1 });
    let open = a.open(of);
    let mass = if g <= 0.0 && open > 0 { value(t, "needs a material") } else { value(t, grams(g)) };
    let row = kv(t, if open > 0 && g > 0.0 { "Mass so far" } else { "Mass" }, mass);
    vec![if open > 0 { row.tip("Mass", "", "A part without a material does not count. The parts list says which") } else { row }, kv(t, "Size", value(t, format!("{} × {} × {}", mm(s.x), mm(s.y), mm(s.z))))]
}

fn whole(v: &mut V<'_>, w: &Work, a: &Asm) -> Vec<El> {
    let t = v.t;
    let lines = v.a.asm_lines();
    let all: usize = lines.iter().map(|l| l.count).sum();
    let mut l = vec![title(t, None, &w.part.name, None), section(t, true).kids(facts(t, a, None)).kid(kv(t, "Parts", link(t, &if all == lines.len() { all.to_string() } else { format!("{all}, {} different", lines.len()) }, act(|a| a.show_list(true)))))];
    l.push(checks(v, a));
    let mut e = section(t, false).kid(head(t, "Go on with"));
    if a.doc.mech.joints().is_empty() && a.doc.mech.components().len() > 1 { e = e.kid(go(t, "joint", "Join two parts", "Click a place on one, then a place on the other", "J", act(|a| a.join_start())).id("go-join")); }
    if v.a.can_link() && a.doc.mech.links().is_empty() { e = e.kid(go(t, "drive", "Motion link", "Gears, belts, racks and cams: one part drives another", "L", act(|a| a.link_start())).id("go-link")); }
    e = e.kid(go(t, "insert", "Insert a part", "Of this project, a new one, or a file", "I", act(|a| a.insert_menu(To::Key(key("go-insert")), Side::Before))).id("go-insert")).kid(go(t, "norm", "Standard parts", "Click a hole, and the right screw is in it", "", act(|a| a.open_norms())).id("go-norm"));
    if !a.pieces.is_empty() { e = e.kid(go(t, "fasten", "Fasten", "The right screw for every hole, and holes where there are none", "F", act(|a| a.open_fasten())).id("go-fasten")).kid(super::cabling::offer(t, a)); }
    if all > 1 { e = e.kid(go(t, "explode", "Exploded view", "Shows how it goes together", "", act(|a| a.explode()))).kid(go(t, "howto", "Assembly instructions", "Step by step, as PDF, for the browser or as a film", "", act(|a| a.open_howto()))).kid(go(t, "list", "Parts list", "How many of each, with their mass", "", act(|a| a.show_list(true)))); }
    if all > 0 { e = e.kid(go(t, "export", "Export it", "Every part in its place", "Ctrl E", act(|a| a.open_export()))).kid(go(t, "drawing", "Drawing", "On paper, with a parts list and a number at each part", "", act(|a| a.open_paper())).id("go-drawing")).kid(go(t, "nest", "Cut from sheets", "All flat parts on few sheets, for laser, plasma or water", "", act(|a| a.open_nest())).id("go-nest")).kid(go(t, "image", "Picture", "A real picture, or a video in which it moves", "", act(|a| a.open_picture())).id("go-picture")).kid(go(t, "section", "Look inside", "Cut the view open, the parts stay whole", "X", act(|a| a.start("section")))); }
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
    let some = if a.check.all { n } else if n > 6 { 5 } else { n };
    for w in told.into_iter().take(some) {
        let (i, pairs, mm) = (w.first, w.pairs, fmt(w.depth, 2));
        let say = if pairs.len() > 1 { format!("{} and {} run into each other in {} places, up to {mm} mm deep", a.name(w.p), a.name(w.q), pairs.len()) } else { format!("{} runs {mm} mm into {}", a.name(w.p), a.name(w.q)) };
        e = e.kid(check(t, Mood::Bad, say, None)).kid(row().gap(10.0).kid(link(t, "Show", act(move |a| a.show_hit(i)))).kid(link(t, "It is meant to", act(move |a| a.allow_all(&pairs)))).margin(0.0, 0.0, 6.0, 27.0));
    }
    if n > 6 { let all = a.check.all; e = e.kid(row().margin(0.0, 0.0, 6.0, 27.0).kid(link(t, &if all { "Show only the worst".to_string() } else { format!("Show {} more", n - some) }, act(move |a| { if let Some(a) = a.asm_mut() { a.check.all = !all; } a.dirty = true; })))); }
    e
}
/// The same for the panel of one thing: nothing where nothing is wrong.
fn trouble(t: T, a: &Asm, of: Option<CompId>) -> Option<El> {
    let any = a.apart <= 0.0 && a.check.hits.iter().any(|h| of.is_none_or(|o| [h.a, h.b].into_iter().any(|i| a.doc.mech.is_in(a.pieces[i].comp, o))));
    any.then(|| clashes(t, a, of, section(t, false).kid(head(t, "Checks"))))
}
/// Whether anything runs into anything else, what can move, and what is wrong.
fn checks(v: &V<'_>, a: &Asm) -> El {
    let t = v.t;
    let mut e = section(t, false).kid(head(t, "Checks"));
    if v.a.shapes_busy() > 0 { return e.kid(check(t, Mood::Plain, "The parts are being built", None)); }
    if a.missing > 0 { e = e.kid(check(t, Mood::Warn, format!("{} nothing solid to show", if a.missing == 1 { "One part has".into() } else { format!("{} parts have", a.missing) }), None)); }
    for j in &a.lost { let j = JointId::new(*j); e = e.kid(check(t, Mood::Warn, format!("{} lost the face it was on", a.joint_name(j)), Some(link(t, "Show", act(move |a| a.asm_pick(Some(On::Joint(j)), false)))))); }
    match &a.check.hits[..] {
        _ if a.apart > 0.0 => e = e.kid(check(t, Mood::Plain, "Pulled apart, so nothing is checked", None)),
        [] if a.pieces.len() > 1 => e = e.kid(if a.check.waits() && !a.check.done { check(t, Mood::Plain, "Looking for parts that run into each other", None) } else { check(t, Mood::Good, "No part runs into another", None) }),
        _ => e = clashes(t, a, None, e),
    }
    e = crate::fasten::checks(v, a, e);
    e = super::cabling::checks(t, a, e);
    if let Some(s) = &a.check.state {
        if let Some(c) = &s.clash { e = e.kid(check(t, Mood::Bad, c.why.clone(), None)); }
        else if s.free == 0 && a.pieces.len() > 1 { e = e.kid(check(t, Mood::Good, "Everything is held", None)); }
        else if s.free > 0 {
            e = e.kid(check(t, Mood::Plain, format!("It can move in {}", count(s.free, "way", "ways")), None));
            for w in a.check.ways.iter().take(4) { e = e.kid(para(w.say.clone(), small(), t.ink3).margin(0.0, 0.0, 4.0, 27.0)); }
            if a.check.ways.len() > 4 { e = e.kid(para(format!("And {} more.", a.check.ways.len() - 4), small(), t.ink3).margin(0.0, 0.0, 4.0, 27.0)); }
        }
    }
    e
}

fn joining(v: &V<'_>, a: &Asm) -> El {
    let t = v.t;
    let Some(j) = &a.joining else { return row() };
    let step = |n: usize, now: bool, done: bool, name: &str, say: String| row().align(Put::Start).gap(11.0).pad(0.0, 8.0).kid(row().size(24.0, 24.0).round(12.0).justify(Put::Center).fill(if now { t.blue } else { t.well }).kid(if done { app_ui::el::icon("check", 16.0).ink(t.green) } else { text(n.to_string(), mid()).ink(if now { t.main_ink } else { t.ink3 }) })).kid(col().grow(1.0).kid(line(name, if now { bold() } else { body() }, if now { t.ink } else { t.ink2 })).kid(para(say, small(), t.ink3)));
    let on = |h: &Option<super::joining::Held>| h.as_ref().map(|h| format!("{} of {}", crate::about::up(&super::joining::taken_name(&h.at.from)), a.name(h.at.on)));
    frame(t, "joining", vec![title(t, Some("joint"), "Join two parts", says(t, "They come together, and move the way the joint lets them")),
        section(t, true).kid(step(1, j.first.is_none(), j.first.is_some(), "A place on one part", on(&j.first).unwrap_or_else(|| "A hole, a shaft, a face, an edge or a corner".into())))
            .kid(step(2, j.first.is_some(), false, "A place on the other", if j.first.is_some() { if j.say.is_empty() { "Point at where it belongs".into() } else { j.say.clone() } } else { "The two places come together".into() }))],
        Some(row().kid(btn(t, None, "Cancel", Look::Plain, act(|a| { a.asm_escape(); })).even())))
}


fn comp(v: &mut V<'_>, a: &Asm, c: CompId) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(q) = a.doc.mech.component(c) else { return (vec![], None) };
    let own = a.doc.comp(c);
    let of = match own.of { Of::Part(p) | Of::Assembly(p) => app.works.iter().find(|w| w.id == p), Of::Group => None };
    let norm = app.norm_of(c).and_then(|n| n.family());
    let under = match (&own.of, of) { _ if norm.is_some() => norm.filter(|f| !f.norm.is_empty()).and_then(|f| says(t, f.norm)), (Of::Group, _) => says(t, format!("A group of {}", count(a.pieces_in(c), "part", "parts"))), (_, Some(w)) => Some(row().gap(5.0).kid(text("Shows", body()).ink(t.ink2)).kid(link(t, &w.part.name, act(move |a| a.open_comp(c))).shrink(1.0))), _ => says(t, "Its part is not in this project any more") };
    let sign = match own.of { Of::Group => "group", Of::Part(p) | Of::Assembly(p) => v.a.sign_of(p) };
    let ground = q.ground;
    let mut l = vec![title(t, Some(sign), &q.name, under)];
    if norm.is_some() { l.push(section(t, true).kid(btn(t, None, "Change size or kind", Look::Plain, act(move |a| a.norms_edit(c))).margin(0.0, 0.0, 4.0, 0.0))); }
    let mut e = section(t, true).kid(switch(t, "Stands on the ground", ground, act(move |a| a.fix_comp(c, !ground))).id("ground"));
    if own.of == Of::Group { let firm = !q.flexible; e = e.kid(switch(t, "Moves as one piece", firm, act(move |a| { a.asm_edit(|d| d.mech.set_flexible(c, firm).map_err(|e| e.why)); }))); }
    if let (Of::Part(_), Some(w)) = (&own.of, of) && !w.part.variants.is_empty() {
        let names: Vec<String> = w.part.variants.iter().map(|q| q.name.clone()).collect();
        let now = own.row.and_then(|r| names.get(r).cloned()).unwrap_or_else(|| "As the part".into());
        e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line("Variant", body(), t.ink2)).kid(select(t, "row-comp", None, &now, 30.0, move |a, k| {
            let is = a.asm().and_then(|a| a.doc.comp(c).row);
            let set = |r: Option<usize>| act(move |a: &mut App| { a.asm_edit(|d| { if let Some(q) = d.comps.get_mut(&c.number()) { q.row = r; } Ok(()) }); });
            let mut l = vec![entry(None, "As the part", set(None)).on(is.is_none()), divider()];
            l.extend(names.iter().enumerate().map(|(i, n)| entry(None, n.clone(), set(Some(i))).on(is == Some(i))));
            a.open_menu(To::Key(k), Side::BelowEnd, l);
        }).max_w(196.0)));
    }
    e = e.maybe(crate::wear::line_now(v));
    let facts = facts(t, a, Some(c));
    e = if facts.is_empty() && own.of != Of::Group { e.kid(note(t, Mood::Plain, if v.a.shapes_busy() > 0 { "It is being built" } else { "There is nothing solid in it yet" }, vec![])) } else { e.kids(facts) };
    l.push(e);
    l.extend(trouble(t, a, Some(c)));
    l.extend(crate::fasten::trouble(t, a, c));
    let joints: Vec<(JointId, &'static str)> = a.doc.mech.joints_of(c).map(|j| (j.id, joint_icon(&j.kind))).collect();
    let mut e = section(t, false).kid(head(t, "Joints"));
    e = if joints.is_empty() { e.kid(para(if ground { "Nothing is joined to it yet." } else { "Nothing holds it yet. Drag it on the stage, or join it to another part." }, size(14.0), t.ink3)) } else { e.kid(row().wrap().gap(4.0).kids(joints.into_iter().map(|(j, ic)| chip(t, Some(ic), &a.joint_name(j), act(move |a| a.asm_pick(Some(On::Joint(j)), false)))))) };
    let ids: Vec<JointId> = a.doc.mech.joints_of(c).map(|j| j.id).collect();
    let tied = super::linking::chips(t, a, |l| a.linked(l.id).map_or_else(|| ids.iter().any(|j| super::linking::has(l, *j)), |(x, y)| x == c || y == c));
    if !tied.is_empty() { e = e.kid(row().wrap().gap(4.0).margin(4.0, 0.0, 0.0, 0.0).kids(tied)); }
    l.push(e.kid(btn(t, Some("joint"), "Join it", Look::Plain, act(|a| a.join_start())).margin(8.0, 0.0, 0.0, 0.0)));
    let mut e = section(t, false).kid(head(t, "Where it is"));
    for (i, name) in ["X", "Y", "Z"].into_iter().enumerate() { e = e.kid(kv(t, name, app.anum(ANum::At(c.number(), i as u8), "panel"))); }
    l.push(e);
    let mut e = list(t);
    if of.is_some() { e = e.kid(action(t, sign, if sign == "asm" { "Open this assembly" } else { "Open its part" }, "Enter", act(move |a| a.open_comp(c)))); }
    l.push(e.kid(action(t, "copy", "One more of it", "", act(move |a| a.copy_comp(c)))).kid(action(t, "group", "Put it in a group", "G", act(|a| a.group()))).kid(action(t, "eye", "Only this one", "", act(move |a| a.only_comp(c)))));
    let foot = row().kid(btn(t, Some(if own.hide { "eye" } else { "eyeoff" }), if own.hide { "Show" } else { "Hide" }, Look::Plain, act(move |a| a.show_comp(c))).even()).kid(btn(t, Some("trash"), "Delete", Look::Plain, act(|a| a.asm_delete())).even()).gap(8.0);
    (l, Some(foot))
}

fn several(v: &V<'_>, a: &Asm) -> Vec<El> {
    let t = v.t;
    let ids = a.comps();
    let mut l = vec![title(t, None, &count(ids.len(), "component", "components"), None)];
    l.extend(crate::wear::line_now(v).map(|e| section(t, true).kid(e)));
    if let [x, y] = ids[..] {
        let hit = a.check.hits.iter().find(|h| { let (p, q) = (a.pieces[h.a].comp, a.pieces[h.b].comp); (a.doc.mech.is_in(p, x) && a.doc.mech.is_in(q, y)) || (a.doc.mech.is_in(p, y) && a.doc.mech.is_in(q, x)) });
        let meant = a.doc.meant.contains(&(x.number().min(y.number()), x.number().max(y.number())));
        let mut e = section(t, false);
        e = match (hit, &a.check.gap) { (Some(h), _) => e.kid(check(t, Mood::Bad, format!("They run {} mm into each other", fmt(h.depth, 2)), None)), (None, Some(g)) => e.kid(kv(t, "Nearest", value(t, if g.mm < 1e-3 { "They touch".into() } else { format!("{} mm", fmt(g.mm, 2)) }))), _ => e.kid(kv(t, "Nearest", value(t, "…"))) };
        l.push(e.kid(switch(t, "They may overlap", meant, act(move |a| a.allow(x, y)))));
    }
    if v.a.can_link() && ids.len() == 2 { l.push(list(t).kid(action(t, "drive", "Motion link between them", "L", act(|a| a.link_start())))); }
    l.push(list(t).kid(action(t, "joint", "Join two parts", "J", act(|a| a.join_start()))).kid(action(t, "group", "Put them in a group", "G", act(|a| a.group()))).kid(action(t, "trash", "Delete them", "Del", act(|a| a.asm_delete()))));
    l
}

fn joint(v: &mut V<'_>, a: &Asm, id: JointId) -> (Vec<El>, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(j) = a.doc.mech.joint(id) else { return (vec![], None) };
    let no = id.number();
    let kind = j.kind;
    let mut l = vec![title(t, Some("joint"), &a.joint_name(id), says(t, joint_say(a, id)))];
    // asked as if it was not there yet, or it would be found to be in its own way
    let mut without = a.doc.mech.clone();
    without.remove_joint(id);
    let why = without.guess(&j.a, &j.b).into_iter().find(|g| std::mem::discriminant(&g.ask.kind) == std::mem::discriminant(&kind)).map_or_else(|| kind_say(&kind).to_string(), |g| g.why);
    let mut e = section(t, true);
    if a.lost.contains(&no) { e = e.kid(note(t, Mood::Warn, "The face it was on is not there any more. It stays where it was.", vec![chip(t, None, "Make it again", act(move |a| { a.asm_delete(); a.join_start(); }))])); }
    e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line("Kind", body(), t.ink2)).kid(select(t, "joint-kind", None, kind_name(&kind), 30.0, move |a, k| {
        let l = all_kinds(kind).into_iter().map(|(q, n)| entry(Some(joint_icon(&q)), n, act(move |a| a.joint_kind(id, q))).hint(kind_say(&q)).on(std::mem::discriminant(&q) == std::mem::discriminant(&kind))).collect();
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }).max_w(196.0))).kid(para(why, small(), t.ink3).margin(0.0, 0.0, 4.0, 0.0));
    if matches!(kind, Kind::Screw { .. }) { e = e.kid(kv(t, "Rise of one turn", app.anum(ANum::Pitch(no), "panel"))); }
    l.push(e);
    for (k, ((unit, name), v)) in kind.values().iter().zip(j.values()).enumerate() {
        let k8 = k as u8;
        let (limits, held) = (v.lo.is_some() || v.hi.is_some(), v.drive.is_some());
        let deg = *unit == Unit::Degrees;
        let mut e = section(t, false).kid(row().min_h(38.0).gap(10.0).justify(Put::Between).kid(line(crate::about::up(name), mid(), t.ink)).kid(app.num(n(ANum::Now(no, k8)), if k == 0 { "big" } else { "panel" }, How::Big)))
            .kid(row().kid(app.joint_slider(id, k8)))
            .kid(switch(t, if deg { "Turns only so far" } else { "Goes only so far" }, limits, act(move |a| a.joint_limits(id, k8))).id(("limits", k)));
        if limits {
            let mut r = row().min_h(32.0).gap(8.0).justify(Put::End);
            if v.lo.is_some() { r = r.kid(line("From", body(), t.ink2)).kid(app.anum(ANum::Lo(no, k8), "panel")); }
            if v.hi.is_some() { r = r.kid(line("to", body(), t.ink2)).kid(app.anum(ANum::Hi(no, k8), "panel")); }
            e = e.kid(r);
        }
        l.push(e.kid(switch(t, "Hold it here", held, act(move |a| a.joint_hold(id, k8))).id(("hold", k)).tip("Hold it here", "", "Like a motor that is braked: nothing else moves it")));
    }
    let tied = super::linking::chips(t, a, |l| super::linking::has(l, id));
    if !tied.is_empty() { l.push(section(t, false).kid(head(t, "Moves with")).kid(row().wrap().gap(4.0).kids(tied))); }
    l.extend(trouble(t, a, None));
    let mut e = section(t, false).kid(head(t, "How it sits")).kid(kv(t, "Distance", app.anum(ANum::Offset(no), "panel")));
    if !matches!(kind, Kind::Ball) { e = e.kid(kv(t, "Turned by", app.anum(ANum::Start(no), "panel"))); }
    l.push(e.kid(row().gap(6.0).margin(6.0, 0.0, 0.0, 0.0).kid(btn(t, Some("flip"), "Turn over", Look::Plain, act(move |a| a.joint_flip(id))).even()).kid(btn(t, Some("angle"), "Quarter", Look::Plain, act(move |a| a.joint_quarter(id))).even().tip("A quarter turn", "", ""))));
    if kind.free() > 0 { let runs = a.play.is_some(); l.push(list(t).kid(action(t, if runs { "halt" } else { "play" }, if runs { "Stop" } else { "Show how it moves" }, "Enter", act(move |a| a.show_joint(id))))); }
    let on = j.on;
    let foot = row().gap(8.0).kid(btn(t, Some(if on { "eyeoff" } else { "eye" }), if on { "Switch off" } else { "Switch on" }, Look::Plain, act(move |a| a.joint_on(id))).even()).kid(btn(t, Some("trash"), "Delete", Look::Plain, act(|a| a.asm_delete())).even());
    (l, Some(foot))
}
