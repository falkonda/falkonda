//! What the assembly is made of: its components, one in the other, the joints between them, and the poses that were kept.
use super::nums::{ANum, n, reach};
use super::{Asm, On, kind_name};
use crate::app::*;
use crate::kit::*;
use crate::num::How;
use crate::sight::Goal;
use crate::theme::*;
use crate::view::V;
use crate::view::left::naming;
use app_doc::app_joint::{CompId, JointId, Kind};
use app_doc::assembly::Of;
use app_ui::el::{Cursor, Drag, Phase, Put, Side, To, col, icon, key, row, text};

const ROW: f32 = 32.0;

/// A component that is dragged in the list, and the group it would go into.
#[derive(Clone, Copy, Debug)]
pub struct CompDrag { pub id: CompId, from: usize, pub to: Option<Option<CompId>> }

pub(super) fn list_row(t: T, id: (&'static str, u32), sign: &'static str, live: bool, on: bool, name: El) -> El { let r = row().id(id).min_h(ROW).pads(0.0, 9.0, 0.0, 8.0).gap(7.0).round(R2).cursor(Cursor::Hand).kid(row().size(22.0, 22.0).justify(Put::Center).kid(icon(sign, 18.0).ink(if live { t.ink2 } else { t.ink3 }))).kid(name); if on { r.fill(t.blue_soft) } else { r.hover(t.hover) } }
pub fn joint_icon(k: &Kind) -> &'static str { match k { Kind::Rigid => "lock", Kind::Turning | Kind::Screw { .. } => "goturn", Kind::Sliding | Kind::Slot | Kind::Cylinder => "goalong", Kind::Flat => "flat", Kind::Ball => "ball" } }

/// The rows of the tree as they show: component and how deep it lies.
pub fn rows(a: &Asm) -> Vec<(CompId, usize)> {
    fn go(a: &Asm, of: Option<CompId>, deep: usize, out: &mut Vec<(CompId, usize)>) { for c in a.doc.mech.held(of) { out.push((c.id, deep)); if !a.folded.contains(&c.id.number()) && deep < 32 { go(a, Some(c.id), deep + 1, out); } } }
    let mut out = vec![];
    go(a, None, 0, &mut out);
    out
}

pub fn panel(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    e = e.kid(row().min_h(40.0).pads(6.0, 10.0, 6.0, 16.0).gap(2.0).kid(line("Components", size(16.0).weight(600), t.ink).grow(1.0))
        .kid(ib_small(t, "insert", false, act(|a| a.insert_menu(To::Key(key("insert")), Side::Below))).id("insert").tip("Insert", "I", "A part of this project, a new one, or a file")));
    let list = rows(a);
    if list.is_empty() { e = e.kid(para("The parts you put in stand here. Each stays its own part: change it once and it changes everywhere.", body(), t.ink3).margin(2.0, 16.0, 12.0, 16.0)); }
    else { let mut c = col().pad(8.0, 0.0); for (i, (id, deep)) in list.into_iter().enumerate() { c = c.kid(comp_row(v, a, id, deep, i)); } e = e.kid(c); }
    if a.doc.mech.components().len() > 1 { e = e.kid(joints(v, a)); }
    if !a.doc.cables.is_empty() { e = e.kid(super::cabling::list(v, a)); }
    if v.a.can_link() || !a.doc.mech.links().is_empty() { e = e.kid(super::linking::section_of(v, a)); }
    if !a.doc.mech.joints().is_empty() { e = e.kid(poses(v, a)); }
    e
}

fn comp_row(v: &mut V<'_>, a: &Asm, id: CompId, deep: usize, i: usize) -> El {
    let t = v.t;
    let Some(c) = a.doc.mech.component(id) else { return row() };
    let own = a.doc.comp(id);
    let (on, hot) = (a.sel.contains(&On::Comp(id)), a.hot == Some(On::Comp(id)));
    // what is picked may lie in here while this is folded: then this row stands for it
    let has = !on && a.folded.contains(&id.number()) && a.sel.iter().any(|s| matches!(s, On::Comp(c) if a.doc.mech.is_in(*c, id)));
    let gone = match own.of { Of::Part(p) | Of::Assembly(p) => !v.a.works.iter().any(|w| w.id == p), Of::Group => false };
    let hidden = a.doc.hidden(id);
    let ink = if gone { t.red } else if on || has { t.blue_ink } else if hidden { t.ink3 } else { t.ink };
    let holds = a.doc.mech.held(Some(id)).count();
    let name = if matches!(v.a.naming.as_ref().map(|n| &n.what), Some(Named::Comp(k)) if *k == id.number()) { naming(v) } else { text(c.name.clone(), if on || has { bold() } else { body() }).ink(ink).grow(1.0) };
    let sign = match own.of { Of::Group => "group", Of::Part(p) | Of::Assembly(p) => v.a.sign_of(p) };
    let mut e = row().id(("comp", id.number())).min_h(ROW).pads(0.0, 5.0, 0.0, 8.0 + deep as f32 * 16.0).gap(7.0).round(R2).cursor(Cursor::Hand);
    if holds > 0 { let folded = a.folded.contains(&id.number()); e = e.kid(ib_of(t, if folded { "right" } else { "down" }, 18.0, 13.0, false, act(move |a| if let Some(a) = a.asm_mut() && !a.folded.remove(&id.number()) { a.folded.insert(id.number()); })).margin(0.0, -3.0, 0.0, -5.0)); }
    e = e.kid(row().size(22.0, 22.0).justify(Put::Center).kid(icon(sign, 19.0).ink(match own.wear().filter(|c| !c.clear() && c.rgb().iter().any(|v| *v < 215)) { Some(c) => crate::wear::dot(c), None => if hidden { t.ink3 } else { t.ink2 } }))).kid(name);
    if holds > 0 { e = e.kid(text(a.pieces_in(id).to_string(), small().even()).ink(t.ink3)); }
    if gone { e = e.kid(icon("stop", 16.0).ink(t.red).tip("Its part is not in this project any more", "", "")); }
    if c.ground { e = e.kid(icon("pin", 16.0).ink(t.ink3).tip("Stands on the ground", "", "It never moves. Others are joined to it.")); }
    if a.check.hits.iter().any(|h| [h.a, h.b].iter().any(|p| a.pieces.get(*p).is_some_and(|p| a.doc.mech.is_in(p.comp, id)))) { e = e.kid(row().size(8.0, 8.0).round(4.0).fill(t.orange).tip("It runs into another part", "", "")); }
    e = e.kid(ib_small(t, if own.hide { "eyeoff" } else { "eye" }, false, act(move |a| a.show_comp(id))).alpha(if own.hide || on || hot { 1.0 } else { 0.35 }).tip(if own.hide { "Show" } else { "Hide" }, "V", ""));
    e = e.click(act(move |a| { let add = a.mods.shift || a.mods.ctrl; a.asm_pick(Some(On::Comp(id)), add); if !add { a.find_on_stage(Goal::Comp(id)); } })).double(act(move |a| a.open_comp(id))).menu(act(move |a| { if !a.asm().is_some_and(|q| q.sel.contains(&On::Comp(id))) { a.asm_pick(Some(On::Comp(id)), false); } a.comp_menu(id); }))
        .enter(act(move |a| a.asm_point(Some(On::Comp(id))))).leave(act(|a| a.asm_point(None))).drag(move |d| Some(act(move |a| a.drag_comp(id, i, d))));
    let into = v.a.comp_drag.is_some_and(|d| d.to == Some(Some(id)));
    if v.a.comp_drag.is_some_and(|d| d.id == id) { e = e.alpha(0.5); }
    if into { e.fill(t.blue_soft).ring(1.5, t.blue) } else if on { e.fill(t.blue_soft) } else if has { e.ring(1.5, t.blue_line).hover(t.hover) } else if hot { e.fill(t.hover) } else { e.hover(t.hover) }
}

fn joints(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 8.0).kid(line("Joints", size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "plus", a.joining.is_some(), act(|a| a.join_start())).tip("Join two parts", "J", "Click a place on one, then a place on the other")));
    if a.doc.mech.joints().is_empty() { return e.kid(para("A joint holds two parts together and says how they move: turn, slide, or not at all.", size(14.0), t.ink3).margin(0.0, 8.0, 4.0, 8.0)).kid(btn(t, Some("joint"), "Join two parts", Look::Plain, act(|a| a.join_start())).margin(4.0, 8.0, 0.0, 8.0)); }
    for j in a.doc.mech.joints() {
        let id = j.id;
        let on = a.sel.contains(&On::Joint(id));
        let bad = a.lost.contains(&id.number());
        let ink = if !j.on { t.ink3 } else if on { t.blue_ink } else { t.ink };
        let name = if matches!(v.a.naming.as_ref().map(|n| &n.what), Some(Named::Joint(k)) if *k == id.number()) { naming(v) } else { let e = text(a.joint_name(id), if on { bold() } else { body() }).ink(ink).grow(1.0); if j.on { e } else { e.strike() } };
        let free = j.on && j.kind.free() > 0;
        let mut r = row().min_h(ROW).gap(7.0).kid(row().size(22.0, 22.0).justify(Put::Center).kid(icon(joint_icon(&j.kind), 18.0).ink(if j.on { t.ink2 } else { t.ink3 }))).kid(name);
        if bad { r = r.kid(icon("warn", 16.0).ink(t.amber).tip("Its face is not there any more", "", "The joint stays where it was. Make it again to put it on another face.")); }
        if j.values().iter().any(|v| v.drive.is_some()) { r = r.kid(icon("lock", 15.0).ink(t.ink3).tip("Held where it is", "", "")); }
        // while the board moves them they are only looked at
        if free && a.runs() { r = r.kid(super::running::stands(t, &j.kind, j.values()[0].now)); }
        else if free { r = r.kid(v.a.num(n(ANum::Now(id.number(), 0)), "joint", How::Plain)); }
        let mut c = col().id(("joint", id.number())).pads(0.0, 5.0, 0.0, 8.0).round(R2).cursor(Cursor::Hand).kid(r)
            .click(act(move |a| a.asm_pick(Some(On::Joint(id)), false))).double(act(move |a| a.show_joint(id))).menu(act(move |a| a.joint_menu(id)))
            .enter(act(move |a| a.asm_point(Some(On::Joint(id))))).leave(act(|a| a.asm_point(None)));
        if free && reach(v.a, id, 0).is_some() { c = c.kid(row().pads(0.0, 2.0, 5.0, 24.0).margin(-5.0, 0.0, 0.0, 0.0).kid(v.a.joint_slider(id, 0))); }
        e = e.kid(if on { c.fill(t.blue_soft) } else { c.hover(t.hover) });
    }
    e
}

fn poses(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let runs = a.play.as_ref().is_some_and(|p| p.round);
    let many = a.doc.poses.len();
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 8.0).kid(line("Poses", size(14.0).weight(600), t.ink2).grow(1.0))
        .maybe((many > 1).then(|| ib_small(t, if runs { "halt" } else { "play" }, runs, act(|a| a.play_poses())).id("play-poses").tip(if runs { "Stop" } else { "Play them one after the other" }, "Space", "")))
        .kid(ib_small(t, "plus", false, act(|a| a.keep_pose())).id("keep-pose").tip("Keep how it stands now", "", "Two or more poses make a movement")));
    if many == 0 { return e.kid(para("Keep how all joints stand, and go back to it with one click.", size(14.0), t.ink3).margin(0.0, 8.0, 0.0, 8.0)); }
    for (i, p) in a.doc.poses.iter().enumerate() {
        let name = if matches!(v.a.naming.as_ref().map(|n| &n.what), Some(Named::Pose(k)) if *k == i) { naming(v) } else { line(p.name.clone(), body(), t.ink).grow(1.0) };
        let secs = v.a.num_as(n(ANum::Secs(i)), "pose", How::Plain, Some(&|s| format!("{} s", fmt(s, 2))), t.ink);
        e = e.kid(row().id(("pose", i)).min_h(ROW).pads(0.0, 5.0, 0.0, 8.0).gap(7.0).round(R2).hover(t.hover).cursor(Cursor::Hand).kid(row().size(22.0, 22.0).justify(Put::Center).kid(icon("mark", 17.0).ink(t.ink2))).kid(name).kid(secs)
            .click(act(move |a| a.go_pose(i))).double(act(move |a| a.rename(Named::Pose(i)))).menu(act(move |a| a.pose_menu(i))).tip("Go to this pose", "", "The time is how long the way there takes"));
    }
    e
}

impl Asm { /** How many parts stand in a component. */ pub fn pieces_in(&self, c: CompId) -> usize { let mut l: Vec<CompId> = self.doc.mech.components().iter().filter(|q| !q.hollow && self.doc.mech.is_in(q.id, c)).map(|q| q.id).collect(); l.dedup(); l.len() } }

impl App {
    pub fn drag_comp(&mut self, id: CompId, i: usize, d: Drag) {
        match d.phase {
            Phase::Start => self.comp_drag = Some(CompDrag { id, from: i, to: None }),
            Phase::Move => {
                let Some(mut q) = self.comp_drag else { return };
                let Some(a) = self.asm() else { return };
                let list = rows(a);
                let at = q.from as i64 + ((d.at.y - d.r.mid().y) / ROW).round() as i64;
                let m = &a.doc.mech;
                // over a group: into it. Over anything else: beside that. Below the list: out of all groups.
                let into = if at < 0 || at >= list.len() as i64 { Some(None) } else { let c = list[at as usize].0; if *a.doc.of(c) == Of::Group { Some(Some(c)) } else { m.component(c).map(|c| c.holder) } };
                let own = m.component(id).and_then(|c| c.holder);
                q.to = into.filter(|h| *h != own && h.is_none_or(|h| !m.is_in(h, id)));
                self.comp_drag = Some(q);
            }
            Phase::End => if let Some(CompDrag { to: Some(to), .. }) = self.comp_drag.take() { self.nest_comp(id, to); },
            Phase::Stop => self.comp_drag = None,
        }
        self.dirty = true;
    }
    pub fn pose_menu(&mut self, i: usize) {
        let l = vec![entry(Some("play"), "Go there", act(move |a| a.go_pose(i))), entry(Some("pin"), "Make it how it stands now", act(move |a| { a.asm_edit(|d| { let now = d.pose("").at; if let Some(p) = d.poses.get_mut(i) { p.at = now; } Ok(()) }); })), entry(Some("text"), "Rename", act(move |a| a.rename(Named::Pose(i)))),
            entry(Some("up"), "Earlier", act(move |a| { a.asm_edit(|d| { if i > 0 { d.poses.swap(i, i - 1); } Ok(()) }); })).off(i == 0), divider(), entry(Some("trash"), "Delete", act(move |a| { a.asm_edit(|d| { if i < d.poses.len() { d.poses.remove(i); } Ok(()) }); }))];
        let at = self.pointer;
        self.menu_at(at, l);
    }
    pub fn comp_menu(&mut self, c: CompId) {
        let Some(a) = self.asm() else { return };
        let Some(q) = a.doc.mech.component(c) else { return };
        let (own, ground, firm) = (a.doc.comp(c), q.ground, !q.flexible);
        let many = a.sel.len() > 1;
        let mut l = vec![];
        match own.of {
            Of::Part(_) => l.push(entry(Some("part"), "Open its part", act(move |a| a.open_comp(c))).key("Enter")),
            Of::Assembly(_) => l.push(entry(Some("asm"), "Open this assembly", act(move |a| a.open_comp(c))).key("Enter")),
            Of::Group => { l.push(entry(Some("lock"), "Moves as one piece", act(move |a| { a.asm_edit(|d| d.mech.set_flexible(c, firm).map_err(|e| e.why)); })).on(firm)); l.push(entry(Some("group"), "Take the group apart", act(move |a| a.ungroup(c)))); }
        }
        l.push(entry(Some("joint"), "Join it to another part", act(|a| a.join_start())).key("J"));
        if self.can_link() { l.push(entry(Some("drive"), if many { "Motion link between them" } else { "Let it drive another part" }, act(|a| a.link_start())).key("L").hint("Gears, belts, racks and cams")); }
        l.push(entry(Some("pin"), "Stands on the ground", act(move |a| a.fix_comp(c, !ground))).on(ground));
        l.push(divider());
        l.push(entry(Some("copy"), "One more of it", act(move |a| a.copy_comp(c))));
        l.push(entry(Some("group"), if many { "Put them in a group" } else { "Put it in a group" }, act(|a| a.group())).key("G"));
        l.push(entry(Some("text"), "Rename", act(move |a| { a.left = true; a.sized(); a.rename(Named::Comp(c.number())); })).key("F2"));
        l.push(divider());
        l.push(entry(Some(if own.hide { "eye" } else { "eyeoff" }), if own.hide { "Show" } else { "Hide" }, act(move |a| a.show_comp(c))).key("V"));
        if self.wears().is_some() { l.push(entry(Some("material"), "Appearance", act(App::open_wear))); }
        l.push(entry(Some("eye"), "Only this one", act(move |a| a.only_comp(c))).hint("Again shows all"));
        l.push(entry(Some("trash"), "Delete", act(|a| a.asm_delete())).key("Del").hint("The part itself stays"));
        let at = self.pointer;
        self.menu_at(at, l);
    }
    /// What the right button offers beside all parts.
    pub fn asm_menu(&mut self) -> Vec<Entry> {
        let hidden = self.asm().is_some_and(|a| a.doc.comps.values().any(|c| c.hide));
        let at = self.at.unwrap_or(self.stage().mid());
        vec![entry(Some("insert"), "Insert a part", act(move |a| a.insert_menu(To::Box(app_ui::geom::rect(at.x, at.y, 0.0, 0.0)), Side::Below))).key("I"), entry(Some("joint"), "Join two parts", act(|a| a.join_start())).key("J"), entry(Some("drive"), "Motion link", act(|a| a.link_start())).key("L").off(!self.can_link()), entry(Some("onit"), "Start pose", act(|a| a.start_pose())), divider(), entry(Some("eye"), "Show all parts", act(|a| a.show_all_comps())).off(!hidden), entry(Some("fit"), "Fit to window", act(|a| a.see_all())).key("F6")]
    }
}
pub fn joint_say(a: &Asm, id: JointId) -> String { a.doc.mech.joint(id).map_or(String::new(), |j| format!("{} and {}", a.name(j.a.on), a.name(j.b.on))) }
pub fn kind_say(k: &Kind) -> &'static str { match k { Kind::Rigid => "Nothing moves, as with screws or glue", Kind::Turning => "Like a hinge or a wheel", Kind::Sliding => "Like a drawer", Kind::Cylinder => "Like a rod in a hole", Kind::Flat => "Slides and turns on a face", Kind::Ball => "Turns every way about a point", Kind::Screw { .. } => "Turning drives it along", Kind::Slot => "A pin that runs in a long hole" } }
pub fn all_kinds(now: Kind) -> Vec<(Kind, &'static str)> { let p = if let Kind::Screw { pitch } = now { pitch } else { 1.0 }; [Kind::Rigid, Kind::Turning, Kind::Sliding, Kind::Cylinder, Kind::Flat, Kind::Ball, Kind::Screw { pitch: p }, Kind::Slot].map(|k| (k, kind_name(&k))).to_vec() }
