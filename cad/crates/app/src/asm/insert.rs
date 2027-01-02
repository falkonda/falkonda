//! New assemblies, and what goes into them.
use ecad_say::{Said, say};
use super::{Asm, On};
use crate::app::App;
use crate::kit::*;
use app_doc::app_joint::{CompId, Place};
use app_doc::assembly::{Assembly, Comp, Of, holds};
use app_doc::Part;
use app_doc::file::What;
use app_ui::el::{Side, To, key};

impl App {
    /// An assembly in a tab of its own. What it is made from goes in at once.
    pub fn new_assembly(&mut self, with: Option<u32>) {
        let name = (1..).map(|i| if i == 1 { "Assembly".to_string() } else { ecad_say::plain!("Assembly {i}") }).find(|n| !self.works.iter().any(|w| w.part.name == *n)).unwrap_or_default();
        let id = self.add_assembly(Assembly::new(&name));
        self.go(Some(id));
        self.file.touch(self.clock);
        if let Some(p) = with { self.insert(p); }
        (self.left, self.right) = (true, true);
        self.sized();
    }
    pub fn add_assembly(&mut self, doc: Assembly) -> u32 {
        let id = self.add_work(Part { pic: doc.pic.clone(), trial: doc.trial.clone(), ..Part::new(&doc.name) });
        if let Some(w) = self.works.last_mut() { w.asm = Some(Box::new(Asm::new(doc))); w.planes.clear(); }
        id
    }
    /// Everything of the project that can go into the open assembly: number, name, and whether it is an assembly itself.
    pub fn can_insert(&self) -> Vec<(u32, String, bool)> {
        let Some(here) = self.here else { return vec![] };
        let nested = self.works.iter().any(|w| w.id != here && w.asm.is_some());
        let all = if nested { self.project().items } else { vec![] };
        self.works.iter().filter(|w| w.id != here && !w.spare && !(w.asm.is_some() && holds(&all, w.id, here))).map(|w| (w.id, w.part.name.clone(), w.asm.is_some())).collect()
    }
    /// A whole project goes into the open assembly. Its parts and assemblies become some of this project, with numbers of their own.
    pub fn arrive_in(&mut self, q: app_doc::file::Project) {
        let (mut new, mut docs, mut loose) = (std::collections::BTreeMap::new(), vec![], vec![]);
        for i in q.items { match i.what { What::Part(p) => { let id = self.add_work(p); new.insert(i.id, id); loose.push(id); } What::Assembly(d) => docs.push((i.id, d)) } }
        // the numbers come first, because an assembly may show another one
        let made: Vec<(u32, Assembly)> = docs.into_iter().map(|(old, d)| { let id = self.add_assembly(Assembly::new(&d.name)); new.insert(old, id); (id, d) }).collect();
        let mut shown = std::collections::BTreeSet::new();
        for (id, mut d) in made.clone() {
            for c in d.comps.values_mut() { if let Of::Part(n) | Of::Assembly(n) = &mut c.of && let Some(to) = new.get(n) { *n = *to; shown.insert(*to); } }
            if let Some(w) = self.works.iter_mut().find(|w| w.id == id) { w.part.pic = d.pic.clone(); w.part.trial = d.trial.clone(); w.asm = Some(Box::new(Asm::opened(d))); }
        }
        // what they take from each other goes by the new numbers too
        for id in new.values() {
            let Some(w) = self.works.iter_mut().find(|w| w.id == *id && w.asm.is_none()) else { continue };
            let l: Vec<u32> = w.part.besides().map(|q| q.0).collect();
            for s in l { if let Some(app_doc::steps::Does::Beside(q)) = w.part.step_mut(s).map(|s| &mut s.does) { for n in [&mut q.of, &mut q.asm] { if let Some(to) = new.get(n) { *n = *to; } } } }
        }
        // what others show is there already
        for id in if made.is_empty() { loose } else { made.iter().map(|m| m.0).filter(|id| !shown.contains(id)).collect() } { self.insert(id); }
    }
    /// Puts a part of the project in, beside what is there already.
    pub fn insert(&mut self, id: u32) {
        let Some((name, asm)) = self.works.iter().find(|w| w.id == id).map(|w| (w.part.is_norm().map_or_else(|| w.part.name.clone(), |(_, n)| n.short(n.len.0.parse().ok()).into()), w.asm.is_some())) else { return };
        let of = if asm { Of::Assembly(id) } else { Of::Part(id) };
        let first = self.asm().is_some_and(|a| a.doc.mech.components().is_empty());
        let Some(c) = self.asm_edit(|d| Ok(d.insert(&name, Comp { of, ..Comp::default() }, Place::HOME))) else { return };
        if let Some(a) = self.asm_mut() { a.list = false; if !first { a.fresh.push(c); } }
        if let Some(w) = self.work_mut() { w.own_view = true; }
        self.asm_again(true);
        self.asm_pick(Some(On::Comp(c)), false);
        if first { self.tell(say!("The first part stands on the ground. Everything else is joined to it."), None); }
    }
    /// New components stand next to the others and not inside them. Called when their shapes are there.
    pub fn stand_beside(&mut self, id: u32) {
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        let Some(a) = &mut w.asm else { return };
        let ready: Vec<CompId> = a.fresh.iter().copied().filter(|c| a.pieces.iter().any(|p| p.comp == *c)).collect();
        if ready.is_empty() { return; }
        a.fresh.retain(|c| !ready.contains(c));
        for c in ready {
            let own = a.bounds(Some(c));
            let mut rest = kern_math::Aabb3::EMPTY;
            for o in a.doc.mech.components().iter().filter(|o| o.id != c && o.holder.is_none() && !a.fresh.contains(&o.id)) { rest = rest.union(a.bounds(Some(o.id))); }
            if own.is_empty() || rest.is_empty() || a.doc.mech.joints_of(c).next().is_some() { continue; }
            let gap = (rest.size().norm().max(own.size().norm()) * 0.08).max(4.0);
            let by = kern_math::Vec3::new((rest.max.x + gap - own.min.x).round(), (rest.center().y - own.center().y).round(), 0.0);
            let p = a.doc.mech.world(c);
            a.doc.mech.set_world(c, Place { at: p.at + by, ..p }).ok();
        }
    }
    /// A new part that is made for this assembly: it is in it from the start.
    pub fn insert_new(&mut self) {
        let Some(here) = self.here else { return };
        self.new_part();
        let Some(id) = self.here else { return };
        self.go(Some(here));
        self.insert(id);
        // it is made where the others are, so it does not step aside when it has its first shape
        let c = self.asm().and_then(|a| a.comp());
        if let Some(a) = self.asm_mut() { a.fresh.retain(|f| Some(*f) != c); }
        match c { Some(c) => self.edit_in_place(c), None => self.go(Some(id)) }
    }
    pub fn insert_menu(&mut self, to: To, side: Side) {
        let list = self.can_insert();
        let mut l: Vec<Entry> = list.into_iter().map(|(id, name, _)| entry(Some(self.sign_of(id)), name, act(move |a| a.insert(id)))).collect();
        if !l.is_empty() { l.push(divider()); }
        l.push(entry(Some("norm"), say!("A standard part"), act(|a| a.open_norms())).hint(say!("Screws, bearings, profiles")));
        l.push(entry(Some("machine"), say!("A shaft, bearing, bolt or spring"), act(move |a| super::machines_view::menu(a, to))).hint(say!("As strong as it has to be")));
        l.push(entry(Some("gear"), say!("Gears"), act(|a| a.open_gears(None))).hint(say!("A pair, a planetary set, a worm")));
        l.push(entry(Some("plus"), say!("A new part"), act(|a| a.insert_new())).hint(say!("Made for this assembly")));
        for (name, p) in self.case_boards() { l.push(entry(Some("board"), Said::name(name), act(move |a| a.bring_circuit(p.clone()))).hint(say!("The board of the case"))); }
        l.push(entry(Some("board"), say!("A circuit board"), act(|a| a.ask_board(|a, p| a.bring_circuit(p)))).hint(say!("KiCad, with all its parts")));
        l.push(entry(Some("import"), say!("From a file"), act(|a| a.open_dialog())).hint(say!("STEP, Fusion 360, SolidWorks, FreeCAD, IGES, STL")).key("Ctrl O"));
        self.open_menu(to, side, l);
    }
    /// The button with the plus in the bar at the top.
    pub fn new_menu(&mut self) {
        if !self.has_parts() { self.new_here(); return; }
        let mut l = vec![entry(Some("part"), say!("Part"), act(|a| a.new_part())).key("Ctrl N").hint(say!("One thing, made step by step")), entry(Some("asm"), say!("Assembly"), act(|a| a.new_assembly(None))).hint(say!("Parts put together, with joints that move"))];
        if let Some((id, name)) = self.work().filter(|w| w.asm.is_none() && !w.shown.is_empty()).map(|w| (w.id, w.part.name.clone())) { l.push(entry(Some("insert"), say!("Assembly with {name}"), act(move |a| a.new_assembly(Some(id)))).hint(say!("It is the first part in it"))); }
        self.open_menu(To::Key(key("new")), Side::Below, l);
    }
}
impl App {
    /// A part that left the project leaves the assemblies it stood in.
    pub fn forget_part(&mut self, id: u32) {
        for w in &mut self.works {
            let Some(a) = &mut w.asm else { continue };
            let gone: Vec<CompId> = a.doc.mech.components().iter().map(|c| c.id).filter(|c| matches!(a.doc.of(*c), Of::Part(p) | Of::Assembly(p) if *p == id)).collect();
            if gone.is_empty() { continue; }
            a.play = None;
            a.doc.remove(&gone);
            a.sel.clear();
        }
        self.asm_again(false);
    }
}
