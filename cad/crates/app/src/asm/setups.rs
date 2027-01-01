//! Variants of an assembly, and where an assembly inside another one stands: the list on the left, the lines of the panel, and what they do.
use ecad_say::{Said, say};
use super::nums::{ANum, n, reach_in, slide_line};
use super::Asm;
use crate::app::*;
use crate::kit::*;
use crate::num::How;
use crate::theme::*;
use crate::view::V;
use crate::view::left::naming;
use app_doc::Assembly;
use app_doc::app_joint::{CompId, JointId, Unit};
use app_doc::assembly::{Comp, Of};
use app_ui::el::{Cursor, Drag, Phase, Put, Side, To, col, icon, row};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Which assembly, in which variant, with its joints where.
type Key = (u32, Option<u32>, Vec<(u32, u32, u64)>);
/// Assemblies in a position of their own, worked out once. Each with the state of the assembly it came from.
#[derive(Default)]
pub struct Stood(RefCell<HashMap<Key, (u64, Arc<Assembly>)>>);
pub fn key_of(id: u32, c: &Comp) -> Key { (id, c.setup, c.stands.iter().map(|((j, k), v)| (*j, *k, v.to_bits())).collect()) }
const ROW: f32 = 32.0;
/// So many numbers of an assembly stand in the panel of the one around it.
const SHOWN: usize = 12;

impl App {
    /// The assembly in a component, the way this component shows it.
    pub fn nested(&self, c: &Comp) -> Option<Nested<'_>> {
        let Of::Assembly(id) = c.of else { return None };
        let w = self.works.iter().find(|w| w.id == id)?;
        let own = &w.asm.as_ref()?.doc;
        if c.setup.is_none() && c.stands.is_empty() { return Some(Nested::As(own)); }
        let key = key_of(id, c);
        let mut l = self.shapes.stood.0.borrow_mut();
        if let Some((no, a)) = l.get(&key) && *no == w.no { return Some(Nested::Own(a.clone())); }
        let a = Arc::new(own.as_in(c).into_owned());
        // a slider leaves a position behind for every step of it
        if l.len() > 400 { l.clear(); }
        l.insert(key, (w.no, a.clone()));
        Some(Nested::Own(a))
    }
    /// Where a joint inside of a component stands there.
    pub fn stands(&self, c: u32, j: u32, k: u8) -> Option<(f64, Nested<'_>)> {
        let q = self.nested(self.asm()?.doc.comps.get(&c)?)?;
        let v = q.mech.joint(JointId::new(j))?.values().get(k as usize)?.now;
        Some((v, q))
    }
    /// Takes a joint inside of a component there, as far as it gets. All others in it stay where they are in this component.
    pub fn stand_in(&mut self, c: u32, j: u32, k: u8, to: f64) -> Result<(), Said> {
        let (_, q) = self.stands(c, j, k).ok_or(say!("This joint is not there any more"))?;
        let mut a = (*q).clone();
        let id = JointId::new(j).val(k);
        if let Err(e) = a.mech.go(id, to) { match e.reach { Some(far) => { a.mech.go(id, far).map_err(|e| e.why)?; } None => return Err(e.why) } }
        let at: BTreeMap<(u32, u32), f64> = a.pose("").at;
        self.asm_change(|d| { if let Some(q) = d.comps.get_mut(&c) { q.stands = at; } Ok(()) })
    }
    fn nested_slide(&mut self, c: u32, j: u32, k: u8, d: Drag) {
        match d.phase {
            Phase::Start => { self.stop_typing(); self.asm_halt(); self.live = None; }
            Phase::Move => {
                let Some((lo, hi, unit)) = self.stands(c, j, k).and_then(|(_, q)| { let (lo, hi) = reach_in(&q.mech, JointId::new(j), k)?; Some((lo, hi, q.mech.joint(JointId::new(j))?.kind.values()[k as usize].0)) }) else { return };
                let f = f64::from((d.at.x - d.r.x - 7.0) / (d.r.w - 14.0).max(1.0)).clamp(0.0, 1.0);
                let step = if unit == Unit::Degrees { 1.0 } else if hi - lo > 40.0 { 0.5 } else { 0.1 };
                let mut to = lo + (hi - lo) * f;
                if f > 0.0 && f < 1.0 { to = (to / step).round() * step; }
                self.stand_in(c, j, k, to).ok();
                self.dirty = true;
            }
            Phase::End => self.settle(),
            Phase::Stop => self.asm_back(),
        }
    }

    // ---- variants ----
    pub fn setup_use(&mut self, id: u32) {
        if self.asm().is_none_or(|a| a.doc.setup == Some(id)) { return; }
        self.asm_edit(|d| { d.use_setup(id); Ok(()) });
    }
    /// One more, which is in use at once and waits for its name.
    pub fn setup_add(&mut self, like: Option<u32>) {
        let Some(id) = self.asm_edit(|d| { let id = d.add_setup(like); d.use_setup(id); Ok(id) }) else { return };
        self.left = true;
        self.sized();
        self.rename(Named::Setup(id));
    }
    pub fn setup_menu(&mut self, id: u32) {
        let on = self.asm().is_some_and(|a| a.doc.setup == Some(id));
        let l = vec![entry(Some("part"), say!("Use it"), act(move |a| a.setup_use(id))).off(on), entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Setup(id)))), entry(Some("copy"), say!("Copy as a new variant"), act(move |a| a.setup_add(Some(id)))),
            divider(), entry(Some("trash"), say!("Delete"), act(move |a| { a.asm_edit(|d| { d.remove_setup(id); Ok(()) }); })).hint(say!("The parts stay"))];
        let at = self.pointer;
        self.menu_at(at, l);
    }
    /// Leaves components out, or takes them in again: this one, and all others that are picked with it.
    pub fn leave_out(&mut self, c: CompId, out: bool) {
        let Some(a) = self.asm() else { return };
        let mut ids = a.comps();
        if !ids.contains(&c) { ids = vec![c]; }
        self.sight_off();
        let say = match &ids[..] { [c] => a_name(self, *c), l => say!("{} parts", l.len()) };
        let many = self.asm().is_some_and(|a| !a.doc.setups.is_empty());
        // copies go with what they are copies of
        if self.asm_edit(|d| { for c in d.with_copies(&ids) { if let Some(q) = d.comps.get_mut(&c.number()) { q.out = out; } } Ok(()) }).is_some() && out {
            self.tell_done(&if many { say!("{say} left out of this variant") } else { say!("{say} left out. It stays in the list on the left") });
        }
    }
}
fn a_name(a: &App, c: CompId) -> Said { a.asm().map_or(Said::default(), |a| a.name(c)) }

/// An assembly as it is, or a copy of it that stands in its own way.
pub enum Nested<'a> { As(&'a Assembly), Own(Arc<Assembly>) }
impl std::ops::Deref for Nested<'_> { type Target = Assembly; fn deref(&self) -> &Assembly { match self { Nested::As(a) => a, Nested::Own(a) => a } } }

/// The variants, in the list on the left.
pub fn list(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let mut e = section(t, false).pads(4.0, 8.0, 12.0, 8.0).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 8.0).kid(line(say!("Variants"), size(14.0).weight(600), t.ink2).grow(1.0))
        .kid(ib_small(t, "plus", false, act(|a| a.setup_add(None))).id("add-setup").tip(say!("Add a variant"), "", say!("The same product with other parts in it, or in other sizes\nAlso known as Configuration"))));
    if a.doc.setups.is_empty() { return e.kid(para(say!("The same product with parts left out or in another size, each under its own name."), size(14.0), t.ink3).margin(0.0, 8.0, 0.0, 8.0)); }
    for s in &a.doc.setups {
        let (id, on) = (s.id, a.doc.setup == Some(s.id));
        let name = if matches!(v.a.naming.as_ref().map(|n| &n.what), Some(Named::Setup(k)) if *k == id) { naming(v) } else { line(s.name.clone(), if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink }).grow(1.0) };
        let mut r = row().id(("setup", id)).min_h(ROW).pads(0.0, 8.0, 0.0, 8.0).gap(7.0).round(R2).cursor(Cursor::Hand).kid(row().size(22.0, 22.0).justify(Put::Center).maybe(on.then(|| icon("check", 17.0).ink(t.blue)))).kid(name);
        if !s.out.is_empty() { r = r.kid(line(say!("without {}", s.out.len()), small(), t.ink3)); }
        r = r.click(act(move |a| a.setup_use(id))).double(act(move |a| a.rename(Named::Setup(id)))).menu(act(move |a| a.setup_menu(id)));
        e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover).tip(say!("Use this variant"), "", say!("Changes of parts and sizes go into the one in use")) });
    }
    e.kid(para(say!("Leave a part out with the right button. Sizes are picked on the right."), size(14.0), t.ink3).margin(6.0, 8.0, 0.0, 8.0))
}

/// What the panel of a component says about the assembly in it: its variant, and where its joints stand here.
pub fn inside(v: &V<'_>, c: CompId, own: &Comp, mut e: El) -> (El, Option<El>) {
    let (t, app) = (v.t, v.a);
    let Some(q) = app.nested(own) else { return (e, None) };
    let Of::Assembly(id) = own.of else { return (e, None) };
    let Some((there, there_name)) = app.works.iter().find(|w| w.id == id).and_then(|w| Some((&w.asm.as_ref()?.doc, &w.part.name))) else { return (e, None) };
    let n_of = c.number();
    let there_is = say!("As in {}", there_name);
    if !there.setups.is_empty() {
        let names: Vec<(u32, String)> = there.setups.iter().map(|s| (s.id, s.name.clone())).collect();
        let now = own.setup.and_then(|s| names.iter().find(|n| n.0 == s)).map_or_else(|| there_is.clone(), |n| Said::from(n.1.clone()));
        let (is, usual) = (own.setup, there_is.clone());
        e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Variant"), body(), t.ink2)).kid(select(t, "setup-comp", None, &now, 30.0, move |a, k| {
            let set = |s: Option<u32>| act(move |a: &mut App| { a.asm_edit(|d| { if let Some(q) = d.comps.get_mut(&n_of) { q.setup = s; } Ok(()) }); });
            let mut l = vec![entry(None, usual.clone(), set(None)).on(is.is_none()), divider()];
            l.extend(names.iter().map(|(s, n)| entry(None, n.clone(), set(Some(*s))).on(is == Some(*s))));
            a.open_menu(To::Key(k), Side::BelowEnd, l);
        }).max_w(196.0)));
    }
    let can = there.can_stand();
    if can.is_empty() { return (e, None); }
    let poses: Vec<(String, BTreeMap<(u32, u32), f64>)> = there.poses.iter().map(|p| (p.name.clone(), p.at.clone())).collect();
    let now = if own.stands.is_empty() { there_is.clone() } else { poses.iter().find(|p| p.1 == own.stands).map_or_else(|| say!("Its own"), |p| Said::from(p.0.clone())) };
    let (alike, is) = (own.stands.is_empty(), now.clone());
    let mut s = section(t, false).kid(head(t, say!("Position"))).kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("It stands"), body(), t.ink2)).kid(select(t, "stands-comp", None, &now, 30.0, move |a, k| {
        let set = |at: BTreeMap<(u32, u32), f64>| act(move |a: &mut App| { let at = at.clone(); a.asm_edit(|d| { if let Some(q) = d.comps.get_mut(&n_of) { q.stands = at; } Ok(()) }); });
        let mut l = vec![entry(None, there_is.clone(), set(BTreeMap::new())).on(alike).hint(say!("Moves along when it is moved there"))];
        if !poses.is_empty() { l.push(divider()); }
        l.extend(poses.iter().map(|(n, at)| entry(Some("mark"), n.clone(), set(at.clone())).on(*n == is)));
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }).max_w(196.0)));
    for (j, k) in can.iter().take(SHOWN).copied() {
        let Some(q1) = q.mech.joint(j) else { continue };
        let name = if q1.name.is_empty() { super::kind_name(&q1.kind) } else { Said::name(q1.name.clone()) };
        let name = if q1.values().len() > 1 { Said::join([name, Said::known(q1.kind.values()[k as usize].1)], ", ") } else { name };
        s = s.kid(row().min_h(30.0).gap(10.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(app.num(n(ANum::In(n_of, j.number(), k)), "nested", How::Plain)));
        if let Some(l) = slider(t, &q, n_of, j, k) { s = s.kid(row().kid(l)); }
    }
    if can.len() > SHOWN { s = s.kid(para(say!("And {} more. Keep a pose in that assembly to set them all.", can.len() - SHOWN), small(), t.ink3)); }
    (e, Some(s))
}
fn slider(t: T, q: &Assembly, c: u32, j: JointId, k: u8) -> Option<El> {
    let (lo, hi) = reach_in(&q.mech, j, k)?;
    let (at, unit) = { let j = q.mech.joint(j)?; (j.values().get(k as usize)?.clone(), j.kind.values()[k as usize].0) };
    let now = if at.lo.is_none() && at.hi.is_none() && unit == Unit::Degrees { (at.now + 180.0).rem_euclid(360.0) - 180.0 } else { at.now };
    Some(slide_line(t, now, lo, hi, false).id(("nested-slider", c, (j.number(), k))).h(24.0).grow(1.0).cursor(Cursor::Slide).drag(move |d| Some(act(move |a| a.nested_slide(c, j.number(), k, d)))))
}

/// The switch of a component that says whether it is in the variant in use. Only there is something to choose, or something was left out.
pub fn in_it(t: T, a: &Asm, c: CompId, own: &Comp, e: El) -> El {
    if a.doc.setups.is_empty() && !own.out { return e; }
    let out = own.out;
    let name = if a.doc.setups.is_empty() { say!("In the assembly") } else { say!("In this variant") };
    let e = e.kid(switch(t, &name, !out, act(move |a| a.leave_out(c, !out))).id("in-setup"));
    if out { e.kid(col().kid(para(say!("Left out: it is not weighed, counted or built, and holds nothing."), small(), t.ink3).margin(0.0, 0.0, 6.0, 0.0))) } else { e }
}
