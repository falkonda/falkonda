//! What floats above the stage of an assembly, and the strip of tools for it.
use ecad_say::{Said, say, word};
use super::On;
use super::nums::{ANum, n};
use crate::app::*;
use crate::kit::*;

use crate::theme::*;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::stage::tag;
use app_doc::app_joint::{Connector, Kind, Unit};
use app_ui::el::{Cursor, Drag, Phase, Put, Side, To, col, draw, key, row, text};
use app_ui::geom::{Color, Pt, pt, rect};
use kern_math::Vec3;

pub fn overlay(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(w) = a.work() else { return };
    let Some(q) = &w.asm else { return };
    let mech = &q.doc.mech;
    let at = |c: &Connector| mech.connector_frame(c).map(|f| (f.origin(), f.z()));
    let size = w.scene.bounds().size().norm().max(1.0);
    let ring = |o: Vec3, z: Vec3, r: f64| -> Vec<Pt> { let x = z.any_perp().unwrap_or(Vec3::X); let y = z.cross(x); (0..=40).map(|i| { let a = f64::from(i) / 40.0 * std::f64::consts::TAU; w.seen_at(o + x * (r * a.cos()) + y * (r * a.sin())) }).collect() };
    let arrow = |plate: &mut Plate, o: Vec3, z: Vec3, c: Color| { let (p, k) = (w.seen_at(o), w.seen_at(o + z * (size * 0.06))); plate.line(vec![p, k], 2.0, c, false); };
    if let Some(l) = q.joining.as_ref().and_then(|j| j.link) {
        let by = a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0);
        if l.busy { tag(v, plate, by, say!("Looking at their shapes…")); }
        else if let Some(c) = l.hot { let say = match l.first { None => say!("{} drives", q.name(c)), Some(f) if f == c => say!("The same part. Click the one it drives"), Some(f) => say!("{} drives {}", q.name(f), q.name(c)) }; tag(v, plate, by, say); }
        return;
    }
    if let Some(j) = &q.joining {
        for c in &j.near { if let Some((o, _)) = at(c) { plate.inks.push(Ink::Dot(w.seen_at(o), 3.5, t.ink2)); } }
        if let Some((o, z)) = j.first.as_ref().and_then(|h| at(&h.at)) { arrow(plate, o, z, t.blue); plate.line(ring(o, z, size * 0.018), 2.0, t.blue, false); plate.inks.push(Ink::Dot(w.seen_at(o), 5.0, t.blue)); }
        if let Some((o, z)) = j.hot.as_ref().and_then(|h| at(&h.at)) {
            arrow(plate, o, z, t.orange);
            plate.line(ring(o, z, size * 0.018), 2.0, t.orange, false);
            plate.inks.push(Ink::Dot(w.seen_at(o), 5.0, t.orange));
            if let Some((f, _)) = j.first.as_ref().and_then(|h| at(&h.at)) { plate.line(vec![w.seen_at(f), w.seen_at(o)], 1.25, t.orange, true); }
            if !j.say.is_empty() { tag(v, plate, a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0), j.say.clone()); }
        }
        return;
    }
    if q.howto.is_some() { super::howto_view::overlay(v, plate); return; }
    if super::many::overlay(v, plate) { return; }
    if q.stack.is_some() { super::stack_view::overlay(v, plate); return; }
    if super::cabling::overlay(v, plate) { return; }
    if a.norms_aims() { crate::norms::overlay(v, w, q, plate); return; }
    if a.remarks_on() { crate::remark::overlay(v, w, plate); return; }
    if a.fasten_on() { crate::fasten::overlay(v, w, q, plate); return; }
    // the axis of a joint that is picked or pointed at
    if let Some(On::Joint(id)) = q.hot.or(if let [s] = q.sel[..] { Some(s) } else { None }) && q.apart <= 0.0 && let Some(j) = mech.joint(id) && let Some((o, z)) = at(&j.a) {
        let far = size * 0.12;
        if j.kind != Kind::Ball && j.kind != Kind::Rigid { plate.line(vec![w.seen_at(o - z * far), w.seen_at(o + z * far)], 1.5, t.teal, true); }
        if j.kind.values().first().is_some_and(|k| k.0 == Unit::Degrees) { plate.line(ring(o, z, size * 0.03), 2.0, t.teal, false); }
        plate.inks.push(Ink::Dot(w.seen_at(o), 4.5, t.teal));
    }
    if let Some(On::Link(l)) = q.hot.or(if let [s] = q.sel[..] { Some(s) } else { None }) && q.apart <= 0.0 { for (l, thin) in super::linking::lines(q, l) { plate.line(l.into_iter().map(|p| w.seen_at(p)).collect(), if thin { 1.25 } else { 2.0 }, t.teal, thin); } }
    if q.comps().len() == 2 && let Some(g) = &q.check.gap && q.apart <= 0.0 && g.mm > 1e-3 && q.check.done {
        let (p, k) = (w.seen_at(g.from), w.seen_at(g.to));
        plate.line(vec![p, k], 1.5, t.orange, false);
        plate.inks.push(Ink::Dot(p, 3.0, t.orange));
        plate.inks.push(Ink::Dot(k, 3.0, t.orange));
        tag(v, plate, (p + k) * 0.5 + pt(12.0, 10.0), say!("{} mm", fmt(g.mm, 2)));
    }
    // what holds a part back while it is pulled
    if let Some(p) = &q.pull && p.moved {
        let by = a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0);
        if let Some((x, y)) = p.held { let c = q.pieces.get(if q.pieces.get(x).is_some_and(|q| q.comp == p.comp) { y } else { x }).map(|p| p.comp); tag(v, plate, by, say!("Stops at {}", c.map_or(Said::default(), |c| q.name(c)))); }
        else if let Some(s) = p.stops.first() { tag(v, plate, by, say!("{} goes no further", q.joint_name(s.joint))); }
    }
}

/// Bars at the foot of the stage: how far everything is pulled apart, and a movement that runs.
pub fn bars(v: &mut V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let q = a.asm()?;
    let bar = |e: El| row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(e.h(42.0).pad(12.0, 0.0).gap(12.0).round(R3).floats(t).solid());
    if let Some(p) = &q.play {
        let f = (p.at / p.track.seconds().max(1e-9)) as f32;
        return Some(bar(row().kid(line(p.name.clone(), mid(), t.ink)).kid(draw(move |b, n| { let y = n.r.mid().y; b.fill(rect(n.r.x, y - 1.5, n.r.w, 3.0), 1.5, t.line); b.fill(rect(n.r.x, y - 1.5, n.r.w * f.clamp(0.0, 1.0), 3.0), 1.5, t.blue); }).size(180.0, 24.0)).kid(btn(t, Some("halt"), say!("Stop"), Look::Quiet, act(|a| { a.asm_halt(); })))));
    }
    if let Some(g) = q.run.as_ref().and_then(|r| r.going.as_ref()) {
        // the page at the right has the same buttons
        if a.right { return None; }
        return Some(bar(row().kid(line(if g.seen { super::running::pace(g) } else { say!("It begins") }, mid(), t.ink)).kid(btn(t, Some(if g.still { "play" } else { "pause" }), if g.still { say!("Go on") } else { say!("Pause") }, Look::Quiet, act(|a| a.run_pause()))).kid(btn(t, Some("halt"), say!("Stop"), Look::Quiet, act(|a| { a.run_stop(); })))));
    }
    if let Some(p) = &q.howto { return super::howto_view::bar(v, p); }
    if let Some(p) = &q.stack { return super::stack_view::bar_at_foot(t, p); }
    if q.explode {
        let f = q.apart as f32;
        let e = draw(move |b, n| { let (x0, x1, y) = (n.r.x + 8.0, n.r.right() - 8.0, n.r.mid().y); let x = x0 + (x1 - x0) * f; b.fill(rect(x0, y - 1.5, x1 - x0, 3.0), 1.5, t.line); b.fill(rect(x0, y - 1.5, x - x0, 3.0), 1.5, t.blue); b.panel(rect(x - 7.0, y - 7.0, 14.0, 14.0), 7.0, t.field, 1.5, t.blue); })
            .id("apart").size(220.0, 26.0).cursor(Cursor::Slide).drag(|d: Drag| Some(act(move |a| if d.phase == Phase::Move { let f = f64::from((d.at.x - d.r.x - 8.0) / (d.r.w - 16.0)); a.pull_apart(f); }))).steps(|n| Some(act(move |a| { let now = a.asm().map_or(0.0, |q| q.apart); a.pull_apart(now + n * 0.05); }))).named(say!("Pulled apart")).holds(format!("{} %", fmt(f64::from(f) * 100.0, 0)));
        return Some(bar(row().kid(line(say!("Pulled apart"), mid(), t.ink)).kid(e).kid(btn(t, None, say!("Together"), Look::Quiet, act(|a| a.explode())))));
    }
    if let Some(l) = q.joining.as_ref().and_then(|j| j.link) { return Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(38.0).pad(14.0, 0.0).round(R3).floats(t).through().kid(line(if l.busy { say!("Looking at their shapes…") } else if l.first.is_some() { say!("Now click the part it drives") } else { say!("Click the gear, pulley, pinion or cam that drives") }, mid(), t.ink)))); }
    if q.joining.is_some() { return Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(38.0).pad(14.0, 0.0).round(R3).floats(t).through().kid(line(if q.joining.as_ref().is_some_and(|j| j.first.is_some()) { say!("Now click where it belongs on the other part") } else { say!("Click a hole, a shaft, a face or an edge") }, mid(), t.ink)))); }
    if let Some(w) = q.want { return Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(38.0).pad(14.0, 0.0).round(R3).floats(t).through().kid(line(super::many::asked(q, w), mid(), t.ink)))); }
    if a.norms_aims() && a.say.is_none() { return Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(38.0).pad(14.0, 0.0).round(R3).floats(t).through().kid(line(say!("Click the hole or the shaft it goes with"), mid(), t.ink)))); }
    if let Some(e) = super::gearing::drawing(v) { return Some(e); }
    if q.doc.mech.components().is_empty() && q.mach.page.is_none() { return Some(row().cover().justify(Put::Center).align(Put::Center).through().kid(col().align(Put::Center).gap(10.0).through().kid(text(say!("Put parts together here"), size(20.0).weight(600)).ink(t.ink)).kid(text(say!("Insert the first part. It stands on the ground, and all others are joined to it."), body()).ink(t.ink2)).kid(btn(t, Some("insert"), say!("Insert a part"), Look::Main, act(|a| a.insert_menu(To::Key(key("first-insert")), Side::Below))).id("first-insert").margin(6.0, 0.0, 0.0, 0.0)))); }
    if a.shapes_busy() > 0 && q.missing > 0 { return Some(bar(row().kid(line(say!("Building the parts"), body(), t.ink2)))); }
    None
}

/// One button of the bar.
struct Item { ic: &'static str, name: Said, key: &'static str, say: Said, on: bool, ok: bool, does: Act }
/// A new group begins with these.
const BREAKS: &[&str] = &["Joint", word!("Pattern"), "Simulate", "Play", "Section"];
/// Where there is little room these step aside first.
const ASIDE: &[&str] = &["Compare", "Ground", word!("Notes"), "Start pose", "Stop at contact", word!("Tolerance stack-up"), "Group", word!("Machine parts"), word!("Assembly instructions"), "Picture", "Section", "Play", "Nest", word!("Replace"), "Drawing", "Exploded view", "Parts list", word!("Mirror"), word!("Pattern"), word!("Motion link"), word!("Cable or pipe"), word!("Gears")];
type Tool<'a> = &'a dyn Fn(&'static str, Said, bool, Act) -> El;
pub fn strip(v: &mut V<'_>, mut r: El, tool: Tool<'_>, rule: &dyn Fn() -> El) -> El {
    let a = v.a;
    let Some(q) = a.asm() else { return r };
    let many = q.doc.mech.components().len() > 1;
    let runs = q.play.as_ref().is_some_and(|p| p.round);
    let mut all: Vec<Item> = vec![];
    let mut put = |ic: &'static str, name: Said, key: &'static str, say: Said, on: bool, ok: bool, does: Act| all.push(Item { ic, name, key, say, on, ok, does });
    put("insert", say!("Insert"), "I", say!("A part of this project, a new one, or a file\nAlso known as Component, Place"), false, true, act(|a| a.insert_menu(To::Key(key(("tool", "Insert"))), Side::Below)));
    put("norm", say!("Standard parts"), "", say!("Screws, nuts, bearings and profiles. They find the hole and their size by themselves\nAlso known as Toolbox, Content Center"), a.norms.is_some(), true, act(|a| if !a.close_norms() { a.open_norms(); }));
    put("gear", say!("Gears"), "", say!("A pair, a planetary set or a worm that holds your torque, with pins, joints and ratio"), a.gears.is_some(), true, act(|a| if !a.close_gears() { a.open_gears(None); }));
    put("fasten", say!("Fasten"), "F", say!("Fills every empty hole with the right screw, and drills where there is none\nAlso known as Insert fastener, Bolted connection, Smart Fasteners"), a.fasten_on(), !q.pieces.is_empty(), act(|a| if !a.close_fasten() { a.open_fasten(); }));
    put("machine", say!("Machine parts"), "", say!("Shafts, bearings, bolted joints and springs: say what they have to do, and the right one is found, drawn and looked after\nAlso known as Design accelerator, Shaft generator, Bearing calculator, Bolted connection, Spring generator"), q.mach.page.is_some(), true, act(|a| if !a.close_mach() { super::machines_view::menu(a, To::Key(key(("tool", ecad_say::code("Machine parts"))))); }));
    put("joint", say!("Joint"), "J", say!("Holds two parts together and says how they move\nAlso known as Mate, Constraint"), q.joining.as_ref().is_some_and(|j| j.link.is_none()), many, act(|a| a.join_start()));
    put("cable", say!("Cable or pipe"), "C", say!("Runs a cable, a bundle of wires, a hose or a pipe from plug to plug, and finds its way by itself\nAlso known as Routing, Harness, Wire, Tube, Piping"), q.cables.making.is_some(), !q.pieces.is_empty(), act(|a| if a.cable_making() { a.asm_escape(); } else { a.cable_start(app_doc::cables::Sort::Cable); }));
    // only where there are two joints that it can tie
    if a.can_link() { put("drive", say!("Motion link"), "L", say!("Gears, belts, chains, racks and cams: click the part that drives, then the one it drives. Teeth are counted by themselves\nAlso known as Gear mate, Gear relation, Cam mate, Rack and pinion"), q.joining.as_ref().is_some_and(|j| j.link.is_some()), true, act(|a| a.link_start())); }
    put("group", say!("Group"), "G", say!("Puts what is picked together\nAlso known as Subassembly"), false, !q.comps().is_empty(), act(|a| a.group()));
    put("pin", say!("Ground"), "", say!("What is picked never moves\nAlso known as Fix"), q.comp().and_then(|c| q.doc.mech.component(c)).is_some_and(|c| c.ground), q.comp().is_some_and(|c| q.doc.copy_of(c).is_none()), act(|a| if let Some(c) = a.asm().and_then(|q| q.comp()) { let on = a.mech().and_then(|m| m.component(c)).is_some_and(|c| c.ground); a.fix_comp(c, !on); }));
    if !q.pieces.is_empty() {
        use super::many::Want;
        put("pattern", say!("Pattern"), "", say!("The same part many times: in a row, around a circle, or one in each hole. Its joints come along\nAlso known as Linear pattern, Circular pattern, Pattern driven, Array"), q.want == Some(Want::Seed { glass: false }), true, act(|a| a.repeat_start(false)));
        put("mirror", say!("Mirror"), "", say!("The same on the other side of a plane, with its joints\nAlso known as Mirror components, Opposite hand, Symmetry"), q.want == Some(Want::Seed { glass: true }), true, act(|a| a.repeat_start(true)));
    }
    // these two are only there while a part is picked, as the bar is full, and behind those that always are
    if q.comp().is_some_and(|c| matches!(q.doc.of(c), app_doc::assembly::Of::Part(_)) && a.norm_of(c).is_none()) { put("inplace", say!("Edit in place"), "Enter", say!("Changes the picked part here, between the others. It can take their edges and faces and follows them\nAlso known as Edit in context, Edit component, Top-down design"), false, true, act(|a| if let Some(c) = a.asm().and_then(|q| q.comp()) { a.edit_in_place(c); })); }
    if q.swap.is_some() || q.comp().is_some_and(|c| *q.doc.of(c) != app_doc::assembly::Of::Group) { put("replace", say!("Replace"), "", say!("Another part in place of the picked one. The joints that fit stay\nAlso known as Replace components, Exchange"), q.swap.is_some(), true, act(|a| a.swap_tool())); }
    let joints = !q.doc.mech.joints().is_empty();
    // only where a joint moves or a part can fall
    if a.can_run() || q.run.is_some() { put("motor", say!("Simulate"), "", say!("Parts fall, swing and push each other. The program on a circuit board works and its motors move the joints\nAlso known as Motion study, Physics, Digital twin, Mechatronics simulation"), q.run.is_some(), true, act(|a| if a.asm().is_some_and(|q| q.run.is_some()) { a.close_run(); } else { a.open_run(); })); }
    put("play", say!("Play"), "Space", say!("Goes from pose to pose. Keep some poses on the left first"), runs, q.doc.poses.len() > 1 || runs, act(|a| a.play_poses()));
    put("onit", say!("Start pose"), "", say!("All joints go back to where they begin"), false, joints, act(|a| a.start_pose()));
    put("halt", say!("Stop at contact"), "", say!("Parts you drag stop where they run into another"), q.stop, many, act(|a| if let Some(q) = a.asm_mut() { q.stop = !q.stop; }));
    put("section", say!("Section"), "X", say!("Cut the view open"), a.work().is_some_and(|w| w.cut.open), many || !q.pieces.is_empty(), act(|a| a.start("section")));
    put("explode", say!("Exploded view"), "", say!("Shows how it goes together\nAlso known as Pull apart"), q.explode, many, act(|a| a.explode()));
    put("howto", say!("Assembly instructions"), "", say!("Step by step, with arrows and the tools: on the stage, as PDF, for the browser and as a film. The order is found by itself\nAlso known as Work instructions, Step-by-step, Exploded animation, Instruction manual"), q.howto.is_some(), many, act(|a| if !a.close_howto() { a.open_howto(); }));
    put("stack", say!("Tolerance stack-up"), "", say!("Does it still fit when every part is a bit off? Click two faces: the sizes in between are found, and how many of 1,000 do not fit\nAlso known as Tolerance analysis, TolAnalyst, Tolerance chain, Worst case, RSS, Monte Carlo"), q.stack.is_some(), !q.pieces.is_empty(), act(|a| if !a.close_stack() { a.open_stack(); }));
    put("list", say!("Parts list"), "", say!("How many of each, with material and mass\nAlso known as Bill of materials, BOM"), q.list, !q.doc.comps.is_empty(), act(|a| { let on = a.asm().is_some_and(|q| q.list); a.show_list(!on); }));
    put("note", say!("Notes"), "", say!("Click a place and write what there is to say about it. Notes show on the page for the browser too\nAlso known as Annotation, Comment, Markup, Callout"), a.remarks_on(), !q.pieces.is_empty(), act(|a| if !a.close_remarks() { a.open_remarks(); }));
    put("drawing", say!("Drawing"), "", say!("On paper, with a parts list and a number at each part\nAlso known as Assembly drawing, blueprint"), false, !q.pieces.is_empty(), act(|a| a.open_paper()));
    put("differ", say!("Compare"), "", say!("What changed between two versions, or in what somebody sent back: gone in red, new in green\nAlso known as Diff, Revision compare"), false, !q.pieces.is_empty(), act(|a| a.start("differ")));
    put("nest", say!("Nest"), "", say!("Lays all flat parts onto sheets with little waste, for laser, plasma or water\nAlso known as Nesting, Sheet layout, SigmaNEST"), false, !q.pieces.is_empty(), act(|a| a.open_nest()));
    put("image", say!("Picture"), "", say!("A real picture, or a video in which the joints move\nAlso known as Rendering"), false, !q.pieces.is_empty(), act(|a| a.open_picture()));
    // whatever changes something has to wait until it stands still again
    if q.runs() { for i in &mut all { i.ok &= matches!(i.name.english(), "Simulate" | "Section"); } }
    // what does not fit goes into a menu, from the least used on
    let wide: Vec<f32> = all.iter().map(|i| (v.wide(i.name.clone(), if i.on { size(13.0).weight(600) } else { size(13.0) }) + 12.0).max(52.0) + 1.0).collect();
    let room = v.a.size.x - crate::app::LEFT - 26.0 - BREAKS.len() as f32 * 13.0;
    let mut need: f32 = wide.iter().sum();
    let mut aside: Vec<usize> = vec![];
    if need > room {
        need += 67.0;
        // before there is a first part, what needs one goes first
        let bare = q.pieces.is_empty();
        let order = ASIDE.iter().filter(|n| bare && all.iter().any(|i| i.name == **n && !i.ok)).chain(ASIDE);
        for n in order { if need <= room { break; } if let Some(i) = all.iter().position(|i| i.name == *n && !i.on).filter(|i| !aside.contains(i)) { need -= wide[i]; aside.push(i); } }
    }
    let mut first = true;
    for (i, q) in all.iter().enumerate() {
        if BREAKS.contains(&q.name.english()) && !first { r = r.kid(rule()); first = true; }
        if aside.contains(&i) { continue; }
        first = false;
        r = r.kid(off(tool(q.ic, q.name.clone(), q.on, q.does.clone()), !q.ok).id(("tool", q.name.english())).tip(&q.name, q.key, &q.say));
    }
    if !aside.is_empty() {
        aside.sort_unstable();
        let l: Vec<(&'static str, Said, &'static str, Act)> = aside.iter().map(|i| &all[*i]).filter(|q| q.ok).map(|q| (q.ic, q.name.clone(), q.key, q.does.clone())).collect();
        r = r.kid(rule()).kid(off(tool("more", say!("More"), false, act(move |a| { let l = l.iter().map(|(ic, n, k, f)| entry(Some(ic), n.clone(), f.clone()).key(*k)).collect(); a.open_menu(To::Key(key(("tool", "More"))), Side::BelowEnd, l); })), aside.iter().all(|i| !all[*i].ok)).id(("tool", "More")).tip(say!("More"), "", say!("What does not fit into the bar here")));
    }
    r
}

/// While notes are pinned.
pub const HINT: &str = word!("**Click** a place to pin a note to it, **drag** to turn the view, **Esc** when done");
pub fn hint(a: &App) -> Said {
    let Some(q) = a.asm() else { return Said::default() };
    if q.play.is_some() { return say!("**Esc** stops it"); }
    if let Some(p) = &q.howto { return super::howto_view::hint(p); }
    if let Some(p) = &q.stack { return super::stack_view::hint(p); }
    if let Some(r) = &q.run { return super::running::hint(r.going.as_ref()); }
    if let Some(s) = super::cabling::hint(q) { return s; }
    if let Some(s) = super::machines_view::hint(q) { return s; }
    if let Some(l) = q.joining.as_ref().and_then(|j| j.link) { return if l.first.is_none() { say!("**Click** the part that drives, **Esc** to leave") } else { say!("**Click** the part it drives, **Esc** to leave") }; }
    if let Some(j) = &q.joining { return if j.first.is_none() { say!("**Click** a place on one part, **Esc** to leave") } else { say!("**Click** the place on the other part, **Esc** to leave") }; }
    if let Some(w) = q.want { return if matches!(w, super::many::Want::Seed { .. }) { say!("**Click** the part, **Esc** to leave") } else { say!("**Click** an edge, a hole or a face, **Esc** to leave") }; }
    if a.norms_aims() { return say!("**Click** a hole to fill it, **drag** to turn the view, **Esc** when done"); }
    if a.remarks_on() { return HINT.into(); }
    if a.fasten_on() { return say!("**Click** a hole, or a place where two parts touch, **Alt** puts it just there, **Esc** when done"); }
    if q.list { return say!("**Click** a line to see where its parts are, **Esc** closes the list"); }
    if q.doc.mech.components().is_empty() { return say!("**I** puts a part in"); }
    match q.sel[..] {
        [On::Comp(c)] if q.doc.mech.component(c).is_some_and(|c| c.ground) => say!("It stands on the ground, so it stays. **J** joins another part to it, **Enter** edits it in place, **V** hides it"),
        [On::Comp(_)] => say!("**Drag** it to move it, **J** joins it, **Enter** edits it in place, **V** hides it, **Del** deletes it"),
        [On::Cable(_)] => Said::default(),
        [On::Many(_)] => say!("**Click** a dot to leave that one out or put it back, **Del** deletes the pattern with its copies"),
        [On::Joint(_)] => say!("**Type** a number to move it, **Enter** shows how it moves, **Del** deletes it"),
        [On::Link(_)] => say!("**Drag** one of the two to try it, **Enter** shows how it moves, **Del** deletes it"),
        [_, _, ..] => say!("**G** puts them in a group, **Del** deletes them"),
        [] => say!("**Drag** a part to move it, **drag** beside it to turn the view, **J** joins two parts, **I** puts one in"),
    }
}
/// The number that digits on the keyboard go to.
pub fn driving(a: &App) -> Option<crate::num::N> { let q = a.asm()?; let j = q.joint()?; (q.doc.mech.joint(j)?.kind.free() > 0).then(|| n(ANum::Now(j.number(), 0))) }
