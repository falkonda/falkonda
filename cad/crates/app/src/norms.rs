//! Standard parts out of a list that can be searched: screws, nuts, bearings, profiles. In an assembly a click on a hole puts one in, with
//! the size and the length that the hole asks for. In a part it is a step like any other, see the card of the tool.
use app_ui::tongue::shown;
use ecad_say::{Said, say};
use crate::app::App;
use crate::asm::fitting::{self, Aim, Choice, End, In, Item, Plan};
use crate::asm::joining::{What, places};
use crate::asm::{Asm, On};
use crate::kit::*;
use crate::num::{How, Info, N, doc};
use crate::theme::*;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::right::{frame, title};
use crate::work::{Sel, Work};
use app_doc::app_joint::{CompId, Connector, Kind, Place};
use app_doc::assembly::{Assembly, Comp, Grip, Of, plain_name};
use app_doc::norms::{FAMILIES, Family, Group, Long, Norm};
use app_doc::steps::{Does, Fit, Key, Kind as Sort, Num, On as Flat};
use app_doc::{Part, Step};
use app_doc::tables::Screw;
use app_ui::el::{Cursor, Field, Put, Side, To, col, field, icon, key, row};
use app_ui::geom::{Color, Pt, pt};
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;
use std::rc::Rc;

/// The sheet of standard parts while it is open.
pub struct Norms {
    /// The tab it belongs to.
    work: u32,
    find: String,
    /// One was chosen. Without one the list is there.
    on: bool,
    pub now: Choice,
    /// These components are changed, instead of putting in new ones.
    pub edit: Option<CompId>, all: bool,
    /// The number was moved, and the components follow as soon as it rests.
    late: bool,
    /// What a click would do where the pointer is.
    pub hot: Option<(Aim, Result<Plan, Said>)>,
    /// Holes like the one that was filled last.
    pub more: Vec<Aim>,
}
/// What the next sheet begins with.
#[derive(Clone, Debug)]
pub struct Last { washer: bool, nut: Option<&'static str>, real: bool, auto: bool }
impl Default for Last { fn default() -> Self { Self { washer: false, nut: Some("iso4032"), real: false, auto: true } } }

/// Every word that was typed is in what is known of it. A size or a length may be among them: "m5x20 hex".
fn fits(f: &Family, find: &str) -> bool {
    let (words, size, _) = asked(find);
    let all = ecad_say::plain!("{} {} {} {} {} {} {}", f.name, shown(&Said::known(f.name)), f.norm, f.group.name(), shown(&Said::known(f.group.name())), f.words, f.sizes().join(" ")).to_lowercase();
    size.is_none_or(|q| f.size_of(q).is_some()) && words.iter().all(|w| all.contains(w.as_str()))
}
/// The words of a question, and the size of a screw and the length that stand between them.
fn asked(find: &str) -> (Vec<String>, Option<&'static Screw>, Option<f64>) {
    let (mut size, mut len, mut rest): (Option<&'static Screw>, Option<f64>, Vec<String>) = (None, None, vec![]);
    for w in find.to_lowercase().replace('×', "x").split_whitespace() {
        let (a, b) = w.split_once('x').map_or((w, None), |(a, b)| (a, Some(b)));
        // a screw in inches has its length in inches too
        let long = |q: &Screw, w: &str| if q.is_inch() { whole(w).map(|l| l * app_doc::tables::INCH) } else { w.parse().ok() };
        if size.is_none() && let Some(q) = app_doc::tables::screw_said(a) { size = Some(q); len = b.and_then(|b| long(q, b)); continue; }
        let Some(q) = size else { rest.push(w.to_string()); continue };
        if ["x", "in", "inch", "unc", "unf"].contains(&w) && (w == "x" || q.is_inch()) { continue; }
        match (long(q, w.strip_prefix('x').unwrap_or(w)), len) { (Some(l), None) => len = Some(l), (Some(l), Some(have)) if w.contains('/') => len = Some(have + l), _ => rest.push(w.to_string()) }
    }
    (rest, size, len)
}
/// A number of inches as people write it: 3/4, 1.5, 2", 1-1/4in.
fn whole(w: &str) -> Option<f64> {
    let w = w.trim_end_matches("in").trim_end_matches('"');
    if let Some((a, b)) = w.split_once('-') { return Some(whole(a)? + whole(b)?); }
    match w.split_once('/') { Some((a, b)) => { let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?); (b > 0.0).then_some(a / b) } None => w.parse().ok() }
}
fn found(find: &str) -> Vec<(Group, Vec<&'static Family>)> {
    let mut l: Vec<(Group, Vec<&'static Family>)> = Group::ALL.map(|g| (g, FAMILIES.iter().filter(|f| f.group == g && fits(f, find)).collect())).into_iter().filter(|g: &(Group, Vec<_>)| !g.1.is_empty()).collect();
    // what is called like that stands before what only has to do with it
    let q = asked(find).0.join(" ");
    if !q.is_empty() {
        let far = |f: &&'static Family| { let n = f.name.to_lowercase(); if n.starts_with(&q) { 0 } else if n.contains(&q) { 1 } else if f.words.to_lowercase().split_whitespace().chain(f.sizes()).any(|w| w.eq_ignore_ascii_case(&q)) { 2 } else { 3 } };
        for g in &mut l { g.1.sort_by_key(far); }
        l.sort_by_key(|g| far(&g.1[0]));
    }
    l
}
/// The best answer to a question that names a standard part.
pub fn best(find: &str) -> Option<&'static Family> { found(find).first().and_then(|g| g.1.first().copied()) }
/// Whether a question can only mean a standard part: a size with its length, or a word for a kind of them.
pub fn meant(find: &str) -> bool { let (w, size, len) = asked(find); size.is_some() && (len.is_some() || !w.is_empty()) && best(find).is_some() }

/// What was asked for, as it begins.
fn begin(f: &'static Family, find: &str) -> (Norm, f64) {
    let mut n = Norm::new(f);
    let (_, size, len) = asked(find);
    if let Some(s) = size.and_then(|q| f.size_of(q)) { n.size = s.into(); }
    // a size may also stand there as it is written in the table: 6204, 40 × 40
    if size.is_none() && let Some(s) = f.sizes().into_iter().find(|s| find.to_lowercase().split_whitespace().any(|w| s.eq_ignore_ascii_case(w) || w.contains('x') && s.to_lowercase().replace([' ', '×'], "") == w.replace('x', ""))) { n.size = s.into(); }
    let l = len.unwrap_or_else(|| f.usual_length(&n.size));
    n.len = Num::from(l);
    (n, l)
}
/// Two that are the same thing in a shop.
fn same(a: &Norm, b: &Norm) -> bool { let long = a.family().is_some_and(|f| f.long() != Long::None); a.of == b.of && a.size == b.size && a.real == b.real && a.open == b.open && (!long || a.len == b.len) }

impl App {
    /// The list of all standard parts, for the assembly or the part that is open.
    pub fn open_norms(&mut self) { self.open_norms_with(None, ""); }
    pub fn open_norms_with(&mut self, f: Option<&'static Family>, find: &str) {
        self.close_howto();
        self.close_stack();
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, None);
        self.dirty = true;
        if self.here.is_none() { self.new_part(); }
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        self.close_wear();
        self.close_stock();
        self.close_fasten();
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        self.asm_halt();
        if let Some(a) = self.asm_mut() { (a.joining, a.list, a.apart, a.apart_to, a.explode) = (None, false, 0.0, 0.0, false); }
        self.note_used("norm");
        self.norms_sheet(None);
        if let Some(f) = f { self.norms_take(f, find); }
    }
    fn norms_sheet(&mut self, edit: Option<CompId>) {
        let Some(work) = self.here else { return };
        let l = self.last.norms.clone();
        self.norms = Some(Norms { work, find: String::new(), on: false, now: Choice { norm: Norm::default(), len: 20.0, auto: l.auto, washer: l.washer, nut: l.nut }, edit, all: true, late: false, hot: None, more: vec![] });
        self.right = true;
        self.focus = Some(key("norms-find"));
        self.sized();
        self.dirty = true;
    }
    pub fn close_norms(&mut self) -> bool {
        self.dirty = true;
        self.norms_late();
        let Some(n) = self.norms.take() else { return false };
        if n.on && n.edit.is_none() { self.last.norms = Last { washer: n.now.washer, nut: n.now.nut, real: n.now.norm.real, auto: n.now.auto }; }
        true
    }
    pub fn norms_escape(&mut self) -> bool {
        self.dirty = true;
        match &mut self.norms { None => false, Some(n) if n.on && n.edit.is_none() => { (n.on, n.hot, n.more) = (false, None, vec![]); self.focus = Some(key("norms-find")); true } Some(n) if !n.on && !n.find.is_empty() => { n.find.clear(); self.refill = true; true } Some(_) => self.close_norms() }
    }
    pub fn norms_tick(&mut self) {
        let Some(n) = &self.norms else { return };
        let gone = self.work().is_none_or(|w| w.id != n.work || w.drawing() || w.tool.as_ref().is_some_and(|t| t.id != "norm") || w.asm.as_ref().is_some_and(|a| a.joining.is_some() || a.list || a.play.is_some() || a.explode));
        let lost = n.edit.is_some_and(|c| !self.asm().is_some_and(|a| a.doc.mech.component(c).is_some() && a.sel[..] == [On::Comp(c)]));
        if gone || lost || self.stock.is_some() || self.wearing.is_some() || self.test().is_some() || self.laid().is_some() || self.prints().is_some() || self.mills().is_some() || self.nests().is_some() || self.differs().is_some() || self.page().is_some() || self.paper().is_some() { self.close_norms(); return; }
        if n.late && self.live.as_ref().is_none_or(|l| !l.moving) && self.typing.is_none() { self.norms_late(); }
    }
    /// The sheet waits for a click on the stage.
    pub fn norms_aims(&self) -> bool { self.norms.as_ref().is_some_and(|n| n.on && n.edit.is_none() && n.now.norm.family().is_some_and(fitting::seeks)) && self.asm().is_some_and(|a| !a.pieces.is_empty()) }

    /// One of the list is chosen.
    fn norms_take(&mut self, f: &'static Family, find: &str) {
        let (mut norm, len) = begin(f, find);
        self.dirty = true;
        if self.asm().is_none() { self.norms = None; self.norm_step(norm); return; }
        let exact = asked(find).1.is_some() || norm.size != f.usual;
        let Some(n) = &mut self.norms else { return };
        // another kind of screw keeps the size of the one before
        if n.edit.is_some() { let was = &n.now.norm; if !exact && !find.to_lowercase().contains(&norm.size.to_lowercase()) && f.sizes().contains(&was.size.as_str()) { norm.size = was.size.clone(); } let long = was.family().is_some_and(|f| f.long() != Long::None); let l = if long { n.now.len } else { f.usual_length(&norm.size) }; norm.len = Num::from(near_length(f, &norm.size, l)); }
        norm.real = f.winds() && n.now.norm.real || f.winds() && n.edit.is_none() && self.last.norms.real;
        n.now.len = norm.len.0.parse().unwrap_or(len);
        (n.now.norm, n.on, n.hot, n.more) = (norm, true, None, vec![]);
        // who says the size means it
        n.now.auto = self.last.norms.auto && !exact;
        self.norms_swap();
    }
    fn norms_set(&mut self, f: &dyn Fn(&mut Norm)) {
        let Some(n) = &mut self.norms else { return };
        let was = n.now.norm.clone();
        f(&mut n.now.norm);
        if let Some(f) = n.now.norm.family() && was.size != n.now.norm.size { n.now.len = near_length(f, &n.now.norm.size, n.now.len); }
        else if was.len != n.now.norm.len { n.now.len = n.now.norm.len.0.parse().unwrap_or(n.now.len); }
        n.now.norm.len = Num::from(n.now.len);
        // whoever chooses by hand means it
        if was.size != n.now.norm.size || was.len != n.now.norm.len { n.now.auto = false; }
        (n.hot, n.more) = (None, vec![]);
        self.dirty = true;
        self.norms_swap();
    }
    pub fn norms_info(&self, k: &str) -> Option<Info> { let n = self.norms.as_ref().filter(|_| k == "norm len")?; Some(Info { value: n.now.len, sign: "", kind: Sort::Length, min: 1.0, max: 6000.0, sum: None, drives: None, name: say!("Length").into() }) }
    pub fn norms_number(&mut self, k: &str, v: f64) {
        let Some(n) = self.norms.as_mut().filter(|_| k == "norm len") else { return };
        (n.now.len, n.now.auto, n.late, n.hot) = (v, false, n.edit.is_some(), None);
        n.now.norm.len = Num::from(v);
        self.dirty = true;
    }
    fn norms_late(&mut self) { if let Some(n) = &mut self.norms && std::mem::take(&mut n.late) { self.norms_swap(); } }

    /// The part of the project that is this standard part. One that is there already is taken again, so that the parts list counts it.
    pub(crate) fn norm_part(&mut self, n: &Norm) -> u32 {
        if let Some(w) = self.works.iter().find(|w| w.asm.is_none() && w.part.is_norm().is_some_and(|(_, q)| same(q, n)) && w.part.bodies.is_empty() && w.part.own_norm_name().as_deref() == Some(&w.part.name)) { return w.id; }
        let id = self.add_work(Part::of_norm(Norm { on: Flat::Top, x: Num::from(0.0), y: Num::from(0.0), flip: false, ..n.clone() }));
        if let Some(w) = self.works.last_mut() { w.spare = true; }
        id
    }
    /// The parts that were made for an assembly which uses them no longer are neither shown nor kept.
    pub fn spare(&self, w: &Work) -> bool { w.spare && !self.tabs.contains(&w.id) && self.here != Some(w.id) && !self.works.iter().any(|o| o.asm.as_ref().is_some_and(|a| a.doc.uses().contains(&w.id))) }

    /// Puts it beside the others.
    fn norms_put(&mut self) {
        let Some(n) = &self.norms else { return };
        let norm = n.now.norm.clone();
        let id = self.norm_part(&norm);
        self.insert(id);
    }
    /// The components that are changed show another standard part from now on.
    fn norms_swap(&mut self) {
        let Some(n) = &self.norms else { return };
        let Some(c) = n.edit else { return };
        let (norm, len, all) = (n.now.norm.clone(), n.now.len, n.all);
        let Some(was) = self.asm().and_then(|a| if let Of::Part(p) = a.doc.of(c) { Some(*p) } else { None }) else { return };
        let group = |id: u32| self.works.iter().find(|w| w.id == id).and_then(|w| w.part.is_norm()).and_then(|(_, q)| q.family()).map(|f| f.group);
        if group(was) != norm.family().map(|f| f.group) {
            // nothing that it had in common with the old one: its joints look for their places anew
            let more: Vec<CompId> = self.asm().map_or(vec![], |a| a.doc.mech.components().iter().map(|q| q.id).filter(|q| all && *q != c && *a.doc.of(*q) == Of::Part(was) && a.doc.copy_of(*q).is_none()).collect());
            let id = self.norm_part(&norm);
            self.swap_to(c, Of::Part(id), None, more);
            return;
        }
        let old = self.works.iter().find(|w| w.id == was).and_then(|w| w.part.is_norm()).map(|(_, q)| q.short(q.len.0.parse().ok()));
        let id = self.norm_part(&norm);
        if id == was { return; }
        let name = norm.short(Some(len));
        self.asm_edit(|d| {
            let ids: Vec<u32> = d.comps.iter().filter(|(k, q)| if all { q.of == Of::Part(was) } else { **k == c.number() }).map(|q| *q.0).collect();
            for k in ids {
                if let Some(q) = d.comps.get_mut(&k) { q.of = Of::Part(id); }
                let own = d.mech.component(CompId::new(k)).is_some_and(|q| old.as_ref().is_some_and(|o| q.name == *o || *o == plain_name(&q.name)));
                if own { let to = d.free_name(name.english()); d.mech.rename(CompId::new(k), to).ok(); }
            }
            Ok(())
        });
    }
    /// The sheet for a component that is a standard part.
    pub fn norms_edit(&mut self, c: CompId) {
        // a copy is what its original is
        let c = self.asm().map_or(c, |a| a.doc.source(c));
        let Some(norm) = self.norm_of(c).cloned() else { return };
        self.asm_pick(Some(On::Comp(c)), false);
        self.norms_sheet(Some(c));
        self.focus = None;
        if let Some(n) = &mut self.norms { (n.now.len, n.on) = (norm.len.0.parse().unwrap_or(20.0), true); n.now.norm = norm; }
    }
    /// A standard part in place of a component, whatever that is now.
    pub fn norms_instead(&mut self, c: CompId) {
        if self.norm_of(c).is_some() { self.norms_edit(c); return; }
        self.asm_pick(Some(On::Comp(c)), false);
        self.norms_sheet(Some(c));
        if let Some(n) = &mut self.norms { n.all = false; }
    }
    /// The standard part that a component is.
    pub fn norm_of(&self, c: CompId) -> Option<&Norm> { let Of::Part(p) = *self.asm()?.doc.of(c) else { return None }; self.works.iter().find(|w| w.id == p)?.part.is_norm().map(|q| q.1) }

    /// What the holes of all parts were made for.
    pub fn known(&self) -> fitting::Known {
        self.works.iter().filter(|w| w.asm.is_none()).flat_map(|w| w.part.steps.iter().filter_map(move |s| if let Does::Hole(h) = &s.does && h.fit != Fit::Plain { Some(((w.id, s.id), (h.fit.clone(), app_doc::tables::screw(&h.screw).map(|q| q.name).or_else(|| app_doc::tables::pipe(&h.screw).map(|q| q.name))?))) } else { None })).collect()
    }

    // ---- on the stage of an assembly ----
    fn norms_look(&self, p: Pt) -> Option<(Aim, Result<Plan, Said>)> {
        let (w, n) = (self.work()?, self.norms.as_ref()?);
        let aim = w.aim(p)?;
        // the same hole from the same side has the same answer
        if let Some((o, r)) = &n.hot && (o.piece, o.face) == (aim.piece, aim.face) && o.axis.z.dot(aim.axis.z) > 0.0 { return Some((*o, r.clone())); }
        Some((aim, w.asm.as_ref()?.field(&self.known()).fit(&aim, &n.now)))
    }
    pub fn norms_hover(&mut self, p: Pt) -> bool {
        if !self.norms_aims() { return false; }
        let hot = self.norms_look(p);
        if let Some(n) = &mut self.norms { n.hot = hot; }
        if let Some(w) = self.work_mut() { w.moved = true; }
        true
    }
    pub fn norms_leave(&mut self) { if let Some(n) = &mut self.norms { n.hot = None; } }
    pub fn norms_click(&mut self, p: Pt) -> bool {
        if !self.norms_aims() { return false; }
        match self.norms_look(p) {
            None => self.tell(say!("Click a hole. Or put it in beside the others."), None),
            Some((_, Err(e))) => self.tell(&e, None),
            Some((aim, Ok(plan))) => {
                let say = plan.say();
                let more = self.asm().map_or(vec![], |a| a.holes_like(&a.cylinder(&aim)));
                if self.norms_place(vec![plan]).is_none() { return true; }
                let n = more.len();
                if let Some(q) = &mut self.norms { (q.more, q.hot) = (more, None); }
                self.tell(say!("In: {say}"), (n > 0).then(|| (say!("Fill the holes like it"), act(App::norms_fill))));
            }
        }
        true
    }
    /// The same into all holes that are like the last one.
    pub fn norms_fill(&mut self) {
        let Some(q) = &mut self.norms else { return };
        let (aims, now) = (std::mem::take(&mut q.more), q.now.clone());
        let Some(a) = self.asm() else { return };
        let known = self.known();
        let f = a.field(&known);
        let plans: Vec<Plan> = aims.iter().filter_map(|x| f.fit(x, &now).ok()).collect();
        if plans.is_empty() { self.tell(say!("These holes are full already"), None); return; }
        let n = plans.len();
        if self.norms_place(plans).is_some() { self.tell_done(say!("{n} more hole is filled|{n} more holes are filled")); }
    }
    /// Puts parts where a plan says, held there for good.
    pub(crate) fn norms_place(&mut self, plans: Vec<Plan>) -> Option<()> { let l = self.norms_ready(&plans)?; self.asm_edit(|d| { set(d, l)?; crate::asm::joining::holds(d) }) }
    /// The same made ready while the pieces are still there that the plans tell of.
    pub(crate) fn norms_ready(&mut self, plans: &[Plan]) -> Option<Vec<Ready>> {
        let mut todo = vec![];
        for p in plans {
            let mut l = vec![];
            for i in &p.items { let id = self.norm_part(&i.norm); let a = self.asm()?; l.push((id, i.norm.short(i.norm.len.0.parse().ok()).into(), a.put(i)?)); }
            todo.push((l, p.clone()));
        }
        Some(todo)
    }

    // ---- as a step of a part ----
    /// A standard part as the next step, or another one instead of that in hand.
    fn norm_step(&mut self, norm: Norm) {
        if matches!(self.tool_step().map(|s| &s.does), Some(Does::Norm(_))) { self.alter_tool(|d| if let Does::Norm(n) = d { *n = Norm { on: n.on.clone(), x: n.x.clone(), y: n.y.clone(), flip: n.flip, ..norm }; }); return; }
        let Some(w) = self.work() else { return };
        let one = if let [p] = &w.sel[..] { Some((p.what.clone(), p.at)) } else { None };
        let at = one.and_then(|(s, at)| w.norm_at(&s, at));
        self.open_step("norm", Does::Norm(norm), Some(crate::tools::Slot::On));
        if let Some(at) = at { self.norm_goes(at); }
    }
    /// A click with the tool: on a face it goes there, on a hole into its middle.
    pub fn norm_click(&mut self, p: Pt, free: bool) {
        let Some(w) = self.work() else { return };
        let Some(t) = &w.tool else { return };
        let Some(u) = w.under(p, true, false).or_else(|| w.under_tool(p, t)) else { return };
        let own = t.step;
        if match &u.what { Sel::Face(f) => Some(f.step) == own, Sel::Edge(e) => Some(e.a.step) == own, _ => false } { return; }
        let at = if let Sel::Plane(o) = &u.what { w.frame(o).and_then(|f| Some((o.clone(), w.on_flat(p, &f)?.0, None))) } else { w.norm_at(&u.what, Some(u.at)) };
        let Some((on, q, d)) = at else { self.tell(say!("Click a flat face, a plane or a hole"), None); return };
        let q = if d.is_some() { q } else { let Some(f) = w.frame(&on) else { return }; w.snap(&on, &f, q, free, None).0 };
        self.norm_goes((on, q, d));
    }
    fn norm_goes(&mut self, (on, q, d): (Flat, Vec2, Option<f64>)) {
        // it has its place: the planes to choose from can go, and a click elsewhere still moves it
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.slot = None; }
        self.alter_tool(|x| if let Does::Norm(n) = x {
            (n.on, n.x, n.y) = (on, crate::tools::whole(q.x), crate::tools::whole(q.y));
            if let (Some(f), Some(d)) = (n.family(), d) && let Some(s) = fitting::size_for(f, d) && s != n.size { n.size = s.into(); n.len = Num::from(f.usual_length(s)); }
        });
    }
}

/// The length of this size that is nearest to one of another size.
fn near_length(f: &Family, size: &str, l: f64) -> f64 { let all = f.lengths(size); if all.is_empty() || all.contains(&l) { return l; } if l > all[0] && l < all[all.len() - 1] && f.long() == Long::Steps { return f.length_from(size, l).unwrap_or(l); } l.clamp(all[0], all[all.len() - 1]) }

impl Work {
    /// Where a standard part stands that belongs to a face or an edge: the plane, the place on it, and how wide the hole there is.
    fn norm_at(&self, s: &Sel, at: Option<Vec3>) -> Option<(Flat, Vec2, Option<f64>)> {
        let (b, i) = match s { Sel::Face(f) => self.find_face(f)?, Sel::Edge(e) => { let (b, e) = self.find_edge(e)?; let l = self.shown[b].solid.body.edges().ok()?; let e = l.get(e)?; let EdgeKind::Circle { .. } = e.kind else { return None }; (b, *e.faces.iter().find(|f| matches!(self.shown[b].seen.faces.get(**f).map(|s| s.sits), Some(Sits::Cylinder { .. })))?) } _ => return self.on_of(s).map(|o| (o, Vec2::ZERO, None)) };
        let (seen, names) = (&self.shown[b].seen.faces, &self.shown[b].solid.faces);
        if let Sits::Plane { .. } = seen[i].sits { let on = Flat::Face(names[i]); let q = self.frame(&on)?.to_local(at?); return Some((on, Vec2::new(q.x, q.y), None)); }
        let Sits::Cylinder { r, .. } = seen[i].sits else { return None };
        // the end of the round face that looks at whoever clicks
        let eye = self.eye();
        let edges = self.shown[b].solid.body.edges().ok()?;
        let (f, c) = edges.iter().filter(|e| e.faces.contains(&i)).filter_map(|e| { let EdgeKind::Circle { center, .. } = e.kind else { return None }; let f = *e.faces.iter().find(|f| matches!(seen[**f].sits, Sits::Plane { .. }))?; Some((f, center)) }).min_by(|a, b| { let k = |c: Vec3| { let (x, y, _) = eye.project(c); eye.ray(x, y).o.dist(c) }; k(a.1).total_cmp(&k(b.1)) })?;
        let on = Flat::Face(names[f]);
        let q = self.frame(&on)?.to_local(c);
        Some((on, Vec2::new(q.x, q.y), Some(2.0 * r)))
    }
}
/// Parts with their names and places, and the plan they come from.
pub(crate) type Ready = (Vec<(u32, String, (Place, Connector, Grip, f64))>, Plan);
/// Puts them in, each held where it belongs.
pub(crate) fn set(d: &mut Assembly, todo: Vec<Ready>) -> Result<(), Said> {
    for (l, plan) in todo {
        let mut new: Vec<CompId> = vec![];
        for (id, name, (at, hold, grip, lift)) in l {
            let c = d.insert(&name, Comp { of: Of::Part(id), ..Comp::default() }, at);
            // where the parts meet the new one looks the same way as the hole: out of the material
            let own = Connector::new(c, Vec3::new(0.0, 0.0, -lift), Vec3::Z, Vec3::X);
            let name = d.free_joint(crate::asm::kind_name(&Kind::Rigid).english());
            let j = d.mech.tie(Kind::Rigid.between(hold, own).flip(false).start(0.0).name(name)).map_err(|e| e.why)?;
            d.grips.insert(j.number(), [grip, Grip::default()]);
            new.push(c);
        }
        mean(d, &plan, &new);
    }
    Ok(())
}
/// A thread lies in its thread: that is no clash.
pub(crate) fn mean(d: &mut Assembly, plan: &Plan, new: &[CompId]) { for (i, o) in &plan.meant { let (a, b) = (new[*i].number(), match o { In::Item(k) => new[*k], In::Comp(c) => *c }.number()); if a != b { d.meant.insert((a.min(b), a.max(b))); } } }
impl Asm {
    /// The round wall of a hole that was pointed at by its cone.
    fn cylinder(&self, aim: &Aim) -> Aim { self.wall_of(aim).map_or(*aim, |(piece, face)| Aim { piece, face, ..*aim }) }
    /// Where an item of a plan stands, what it is held at, and how far above that.
    pub(crate) fn put(&self, i: &Item) -> Option<(Place, Connector, Grip, f64)> {
        let End { piece, face, spot } = i.end;
        let p = self.pieces.get(piece)?;
        let h = self.held(piece, What::Face(face), places(p.is(), What::Face(face)).iter().find(|q| q.n == spot)?)?;
        let f = self.doc.mech.connector_frame(&h.at)?;
        Some((Place::from_frame(&Frame::new(f.origin() + f.z() * i.lift, f.z(), f.x())?), h.at, h.grip, i.lift))
    }
}

/// A standard part that is not there yet, as thin lines.
pub(crate) fn cylinders(w: &Work, o: Vec3, z: Vec3, n: &Norm, plate: &mut Plate, c: Color, wide: f32) {
    let x = z.any_perp().unwrap_or(Vec3::X);
    let y = z.cross(x);
    let ring = |o: Vec3, r: f64| -> Vec<Pt> { (0..=40).map(|i| { let a = f64::from(i) / 40.0 * std::f64::consts::TAU; w.seen_at(o + x * (r * a.cos()) + y * (r * a.sin())) }).collect() };
    // the two lines at the side stand square to the way one looks
    let p = w.local(w.seen_at(o));
    let side = z.cross(w.eye().ray(p.0, p.1).d).normalized().unwrap_or(x);
    for (lo, hi, d) in fitting::ghost(n) {
        for h in [lo, hi] { plate.line(ring(o + z * h, d / 2.0), wide, c, false); }
        for s in [side, -side] { plate.line(vec![w.seen_at(o + z * lo + s * (d / 2.0)), w.seen_at(o + z * hi + s * (d / 2.0))], wide, c, false); }
    }
}
/// Everything a plan would put in.
pub(crate) fn ghosts(w: &Work, q: &Asm, p: &Plan, plate: &mut Plate, c: Color, wide: f32) {
    for i in &p.items {
        let Some(f) = q.put(i).and_then(|(_, h, ..)| q.doc.mech.connector_frame(&h)) else { continue };
        cylinders(w, f.origin() + f.z() * i.lift, f.z(), &i.norm, plate, c, wide);
    }
}
/// What the pointer would put in, drawn as thin lines, with its name.
pub fn overlay(v: &mut V<'_>, w: &Work, q: &Asm, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some(n) = a.norms.as_ref().filter(|_| a.norms_aims()) else { return };
    // the holes that a click on the button would fill as well
    if n.hot.is_none() { for m in &n.more { if let Some(p) = q.mouth(m) { plate.inks.push(Ink::Dot(w.seen_at(p), 4.5, t.blue)); } } }
    let Some((_, r)) = &n.hot else { return };
    let by = a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0);
    match r {
        Err(e) => crate::view::stage::tag(v, plate, by, e.clone()),
        Ok(p) => {
            ghosts(w, q, p, plate, t.blue, 1.75);
            crate::view::stage::tag(v, plate, by, p.say());
        }
    }
}

// ---- the sheet ----

/// The number of a length: that of the sheet, or that of a step.
#[derive(Clone, Copy, PartialEq)]
enum Where { Sheet, Step(u32) }
fn write(to: Where, f: impl Fn(&mut Norm) + 'static) -> Act { match to { Where::Sheet => { let f = Rc::new(f); act(move |a| { let f = f.clone(); a.norms_set(&move |n| f(n)); }) } Where::Step(_) => crate::view::tool::set(move |d| if let Does::Norm(n) = d { f(n) }) } }
fn resize(n: &mut Norm, s: &str) { let l = n.len.0.parse::<f64>().ok(); n.size = s.into(); if let (Some(f), Some(l)) = (n.family(), l) { n.len = Num::from(near_length(f, s, l)); } }

/// Size, length and how it looks: the same in the sheet and on the card of the tool.
fn numbers(v: &V<'_>, n: &Norm, len: f64, to: Where) -> El {
    let t = v.t;
    let Some(f) = n.family() else { return row() };
    let sizes = f.sizes();
    let at = sizes.iter().position(|s| *s == n.size).unwrap_or(0);
    let mut e = section(t, true);
    let k = key("norm sizes");
    let (now, all) = (n.size.clone(), sizes.clone());
    let menu = act(move |a: &mut App| { let l = all.iter().map(|s| { let s = *s; entry(None, Said::same(s), write(to, move |n| resize(n, s))).on(s == now) }).collect(); a.open_menu(To::Key(k), Side::BelowEnd, l); });
    // few and short ones stand side by side, the others in a list
    e = if sizes.iter().all(|s| s.chars().count() < 5) && sizes.len() > 4 {
        let from = at.saturating_sub(1).min(sizes.len() - 4);
        let list = sizes[from..from + 4].iter().map(|s| { let s = *s; (None, Said::same(s), s == n.size, write(to, move |n| resize(n, s))) }).collect();
        e.kid(row().justify(Put::Between).kid(label(t, say!("Size"))).kid(link(t, say!("All sizes"), menu).id("norm sizes").margin(5.0, 0.0, 0.0, 0.0))).kid(seg(t, "norm size", true, list))
    } else { let m = menu.clone(); e.kid(row().min_h(38.0).gap(8.0).justify(Put::Between).kid(line(say!("Size"), body(), t.ink2)).kid(select(t, "norm sizes", None, &n.size, 30.0, move |a, _| (m.0)(a)).max_w(196.0))) };
    if f.long() != Long::None {
        let num = match to { Where::Sheet => N::Own("norm len"), Where::Step(id) => doc(id, Key::new("len")) };
        e = e.kid(row().min_h(40.0).margin(6.0, 0.0, 0.0, 0.0).gap(8.0).kid(line(say!("Length"), mid(), t.ink).grow(1.0)).kid(v.a.num(num, "tool", How::Big)));
        let l = f.lengths(&n.size);
        if !l.is_empty() {
            // the two shorter and the two longer ones of the shop are a click away
            let i = l.iter().position(|x| *x >= len - 1e-6).unwrap_or(l.len() - 1);
            let from = i.saturating_sub(2).min(l.len().saturating_sub(5));
            e = e.kid(seg(t, "norm len", true, l[from..(from + 5).min(l.len())].iter().map(|x| { let x = *x; (None, if f.is_inch() { Said::measure(f.says(x).replace(" in", "")) } else { Said::measure(fmt(x, 1)) }, (x - len).abs() < 1e-6, write(to, move |n| n.len = Num::from(x))) }).collect()));
            if !l.iter().any(|x| (x - len).abs() < 1e-6) { e = e.kid(para(say!("Nobody sells this length. It has to be cut."), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
        }
    }
    let real = n.real;
    if f.winds() { e = e.kid(switch(t, say!("Cut the real thread"), real, write(to, move |n| n.real = !real)).tip(say!("Cut the real thread"), "", say!("Only a 3D printer needs it. Drawn it is much faster.")).margin(8.0, 0.0, 0.0, 0.0)); }
    let open = n.open;
    if f.is_ball() { e = e.kid(switch(t, say!("Show the balls"), open, write(to, move |n| n.open = !open)).margin(8.0, 0.0, 0.0, 0.0)); }
    e
}

/// What the card of the tool shows for a standard part.
pub fn fields(v: &V<'_>, s: &Step, n: &Norm, len: f64, slot: El) -> El {
    let t = v.t;
    let Some(f) = n.family() else { return row() };
    let num = |k: &'static str| v.a.num(doc(s.id, Key::new(k)), "tool", How::Plain).grow(1.0);
    let kind = row().min_h(38.0).gap(8.0).justify(Put::Between).kid(line(say!("Kind"), body(), t.ink2)).kid(select(t, "norm kind", None, Said::known(f.name), 30.0, |a, _| a.norms_sheet(None)).max_w(196.0));
    let place = section(t, false).kid(slot).kid(label(t, say!("Middle"))).kid(row().gap(8.0).kids(["x", "y"].map(|k| row().even().gap(6.0).kid(app_ui::el::text(k.to_uppercase(), size(14.0)).ink(t.ink3)).kid(num(k)))))
        .kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), say!("Turn it over"), crate::view::tool::set(|d| if let Some(f) = d.flip_mut() { *f = !*f; }))));
    col().kid(section(t, true).pads(2.0, 16.0, 0.0, 16.0).kid(kind)).kid(numbers(v, n, len, Where::Step(s.id))).kid(place)
}

pub fn sheet(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let n = a.norms.as_ref()?;
    if a.here != Some(n.work) { return None; }
    if n.on && let Some(f) = n.now.norm.family() { return Some(chosen(v, n, f)); }
    // a tool in hand gets another kind, otherwise it is something new
    let first = best(&n.find);
    let find = field(Field { text: n.find.clone(), hint: say!("Search, like M5 x 20 or 6204"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(Rc::new(|s| act(move |a| { if let Some(q) = &mut a.norms { q.find.clone_from(&s); } a.dirty = true; }))), enter: Some(Rc::new(move |s| { let s = s.to_string(); act(move |a| if let Some(f) = first.filter(|_| !s.trim().is_empty()) { a.norms_take(f, &s); }) })), leave: None, cancel: Some(act(|a| { a.norms_escape(); })) }).id("norms-find").h(34.0).grow(1.0);
    let mut l = section(t, true).kid(row().pads(0.0, 9.0, 0.0, 9.0).margin(0.0, 0.0, 2.0, 0.0).gap(8.0).round(R2).fill(t.field).ring(0.5, t.line).kid(icon("search", 17.0).ink(t.ink3)).kid(find));
    let groups = found(&n.find);
    if groups.is_empty() { l = l.kid(para(say!("Nothing in the list is called that. Files of makers come in with \"Open a file\", as STEP."), size(14.0), t.ink3).margin(10.0, 0.0, 0.0, 0.0)); }
    for (g, of) in groups {
        l = l.kid(label(t, Said::known(g.name())));
        for f in of {
            let find = n.find.clone();
            l = l.kid(row().id(("norm", f.id)).min_h(42.0).pad(9.0, 3.0).margin(0.0, -9.0, 0.0, -9.0).gap(11.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.norms_take(f, &find)))
                .kid(icon(sign(f), 24.0).ink(t.ink2)).kid(col().grow(1.0).kid(line(Said::known(f.name), body(), t.ink)).kid(line(under(f), small(), t.ink3))));
        }
    }
    let say = if n.edit.is_some() { say!("Choose what goes in its place") } else if a.asm().is_some() { say!("Choose one, then click the hole it goes into") } else { say!("Screws, bearings and profiles in the sizes of the shop") };
    Some(frame(t, ("norms", false), vec![title(t, None, say!("Standard parts"), Some(para(say, body(), t.ink2))), l], Some(row().kid(btn(t, None, say!("Close"), Look::Plain, act(|a| { a.close_norms(); })).grow(1.0)))))
}
/// Its norm and from which to which size there is.
fn under(f: &Family) -> Said { let s = f.sizes(); let r = match (s.first(), s.last()) { (Some(a), Some(b)) if a != b => if f.is_inch() { let q = |s: &str| s.split('-').next().unwrap_or(s).to_string(); say!("{} to {} in", q(a), q(b)) } else { say!("{a} to {b}") }, _ => Said::default() }; if f.norm.is_empty() { r } else { Said::join([Said::name(f.norm.to_string()), r], ", ") } }
/// The icon of a family.
pub fn sign(f: &Family) -> &'static str { match f.id { "b18.3" => "n-b183", "b18.3f" => "n-b183f", "b18.2.2" => "n-b1822", "b18.21.1" => "n-b18211", "iso4762" => "n-iso4762", "iso7380" => "n-iso7380", "iso10642" => "n-iso10642", "iso4017" => "n-iso4017", "iso4026" => "n-iso4026", "din976" => "n-din976", "iso4032" => "n-iso4032", "din985" => "n-din985", "iso4035" => "n-iso4035", "din562" => "n-din562", "insert" => "n-insert", "iso7089" => "n-iso7089", "iso7093" => "n-iso7093", "din471" => "n-din471", "din472" => "n-din472", "iso8734" => "n-iso8734", "din6885" => "n-din6885", "spacer" => "n-spacer", "ball" => "n-ball", "angular" => "n-angular", "roller" => "n-roller", "taper" => "n-taper", "thrust" => "n-thrust", "linear" => "n-linear", "slots" => "n-slots", "box" => "n-box", "tube" => "n-tube", "round" => "n-round", "flat" => "n-flat", "angle" => "n-angle", "ipe" => "n-ipe", "hea" => "n-hea", _ => "norm" } }

fn chosen(v: &V<'_>, n: &Norms, f: &'static Family) -> El {
    let (a, t) = (v.a, v.t);
    let c = &n.now;
    let back = act(|a: &mut App| { if let Some(n) = &mut a.norms { (n.on, n.hot, n.more) = (false, None, vec![]); } a.focus = Some(key("norms-find")); a.dirty = true; });
    let name = c.norm.short(Some(c.len));
    let put = |f: fn(&mut Choice)| act(move |a: &mut App| { if let Some(n) = &mut a.norms { f(&mut n.now); (n.hot, n.more) = (None, vec![]); } a.dirty = true; });
    let mut l = vec![title(t, Some(sign(f)), &name, Some(row().gap(12.0).maybe((!f.norm.is_empty()).then(|| app_ui::el::text(f.norm, body()).ink(t.ink2))).kid(link(t, say!("Another kind"), back))))];
    if let Some(c) = n.edit {
        l.push(numbers(v, &n.now.norm, n.now.len, Where::Sheet));
        let many = a.asm().map_or(0, |a| { let of = a.doc.of(c).clone(); a.doc.comps.values().filter(|q| q.of == of).count() });
        let all = n.all;
        if many > 1 { l.push(section(t, false).kid(switch(t, say!("All {many} of them"), all, act(move |a| { if let Some(n) = &mut a.norms { n.all = !all; } a.dirty = true; })).tip(say!("All of them"), "", say!("Off, only the one that is picked changes")))); }
        return frame(t, ("norms", true), l, Some(row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| { a.close_norms(); })).grow(1.0))));
    }
    let aims = fitting::seeks(f) && a.asm().is_some_and(|a| !a.pieces.is_empty());
    if aims {
        let long = f.long() != Long::None;
        let e = section(t, true).kid(switch(t, if long { say!("Size and length from the hole") } else { say!("Size from the hole") }, c.auto, put(|c| c.auto = !c.auto)));
        let head = !matches!(f.make(f.usual), Some(app_doc::norms::Make::Set { .. } | app_doc::norms::Make::Rod { .. }));
        let mut e = e;
        if f.group == Group::Screws && head {
            if !matches!(f.make(f.usual), Some(app_doc::norms::Make::Sunk { .. })) { e = e.kid(switch(t, say!("Washers"), c.washer, put(|c| c.washer = !c.washer))); }
            let b = |name: Said, on: bool, to: Option<&'static str>| (None, name, on, act(move |a: &mut App| { if let Some(n) = &mut a.norms { n.now.nut = to; (n.hot, n.more) = (None, vec![]); } a.dirty = true; }));
            e = e.kid(label(t, say!("Nut, where the hole goes right through"))).kid(seg(t, "norm nut", true, vec![b(say!("None"), c.nut.is_none(), None), b(say!("Hex"), c.nut.is_some_and(|n| n != "din985" || f.is_inch()), Some("iso4032"))].into_iter().chain((!f.is_inch()).then(|| b(say!("Lock"), c.nut == Some("din985"), Some("din985")))).collect()));
        }
        l.push(e);
    }
    let e = numbers(v, &c.norm, c.len, Where::Sheet);
    // while the hole says it, these are only what it begins with
    l.push(if aims { e.line_top(t.line2) } else { e });
    if aims { l.push(section(t, false).kid(para(if c.auto { say!("Click a hole. What goes in there is worked out from how wide and how deep it is.") } else { say!("Click a hole. It gets this size and this length.") }, body(), t.ink2).margin(6.0, 0.0, 0.0, 0.0))); }
    let m = n.more.len();
    let beside = btn(t, Some("insert"), if aims { say!("Put it beside") } else { say!("Put it in") }, if aims { Look::Plain } else { Look::Main }, act(App::norms_put));
    let foot = if m > 0 { row().kid(btn(t, None, say!("Fill {n} hole like it|Fill {n} holes like it", n = m), Look::Main, act(App::norms_fill)).grow(1.0)).kid(btn(t, None, say!("Done"), Look::Plain, act(|a| { a.close_norms(); }))) } else { row().kid(beside.grow(1.0)).kid(btn(t, None, say!("Done"), Look::Plain, act(|a| { a.close_norms(); }))) };
    frame(t, ("norms", true), l, Some(foot))
}
