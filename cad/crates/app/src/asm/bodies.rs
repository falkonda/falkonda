//! An assembly out of a part that holds many bodies, such as an opened STEP file: every body becomes a component that stands where it
//! was. Bodies of the same shape become one thing that is there several times, so that the parts list counts screws and not "body 17".
use ecad_say::say;
use crate::app::App;
use crate::worker::Shown;
use app_doc::app_joint::{CompId, Place};
use app_doc::assembly::{Assembly, Comp, Of};
use app_film::same::{Shape, one_of_many};
use std::collections::BTreeMap;

/// From so many of the same on, they stand in a group.
const MANY: usize = 4;
impl App {
    /// Takes the bodies of the open part and makes an assembly of them, which it opens.
    pub fn assembly_of_bodies(&mut self) {
        let Some(w) = self.work() else { return };
        if w.asm.is_some() || w.shown.len() < 2 || w.pale { return; }
        let id = w.id;
        let list: Vec<(app_doc::names::Body, String, Shown, Option<app_doc::Wear>)> = w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).map(|s| (s.solid.id, w.body_name(s.solid.id).into(), s.clone(), w.part.look(s.solid.id).wear())).collect();
        let base = ecad_say::plain!("{} assembly", w.part.name);
        let name = (1..).map(|i| if i == 1 { base.clone() } else { ecad_say::plain!("{base} {i}") }).find(|n| !self.works.iter().any(|w| w.part.name == *n)).unwrap_or_default();
        let hold = self.long(say!("Looking at {n} body|Looking at {n} bodies", n = list.len()));
        self.worker.later(move |_| {
            // each of them is compared with those that came before and are not a copy themselves
            let mut kinds: Vec<(usize, Shape)> = vec![];
            let mut found: Vec<(usize, Place)> = vec![];
            for (i, (_, _, s, _)) in list.iter().enumerate() {
                let own = Shape::of(&s.solid.body);
                let twin = own.as_ref().and_then(|o| kinds.iter().find_map(|(k, q)| Some((*k, q.onto(o)?))));
                if twin.is_none() && let Some(o) = own { kinds.push((i, o)); }
                found.push(twin.unwrap_or((i, Place::HOME)));
            }
            let mut doc = Assembly::new(&name);
            let mut many: BTreeMap<usize, usize> = BTreeMap::new();
            for (k, _) in &found { *many.entry(*k).or_default() += 1; }
            let mut groups: BTreeMap<usize, CompId> = BTreeMap::new();
            for (i, (k, at)) in found.iter().enumerate() {
                let (_, called, first, color) = &list[*k];
                let called = if many[k] > 1 { one_of_many(called) } else { called.as_str() };
                // many of the same are one line in the list, and one thing to move
                let group = (many[k] >= MANY).then(|| *groups.entry(*k).or_insert_with(|| {
                    let g = doc.insert(&ecad_say::plain!("{called} ({})", many[k]), Comp::default(), Place::HOME);
                    doc.mech.set_ground(g, true).ok();
                    g
                }));
                let mut comp = Comp { of: Of::Part(id), only: Some(first.solid.id), ..Comp::default() };
                if list[i].3 != *color { comp.set_wear(list[i].3); }
                let c = doc.insert(called, comp, *at);
                // everything is where it belongs already, so nothing may slip
                doc.mech.set_ground(c, group.is_none()).ok();
                if let Some(g) = group { doc.mech.nest(c, Some(g)).ok(); }
            }
            let folded: Vec<u32> = groups.values().map(|g| g.number()).collect();
            let different = found.iter().enumerate().filter(|(i, f)| f.0 == *i).count();
            move |a: &mut App| {
                drop(hold);
                if !a.works.iter().any(|w| w.id == id) { return; }
                let n = found.len();
                let new = a.add_assembly(doc);
                if let Some(q) = a.works.iter_mut().find(|w| w.id == new).and_then(|w| w.asm.as_mut()) { q.folded.extend(folded); }
                a.go(Some(new));
                a.file.touch(a.clock);
                (a.left, a.right) = (true, true);
                a.sized();
                a.tell(say!("{n} part, {different} different. All stand on the ground, so nothing slips. Join two and the first one comes off it.|{n} parts, {different} different. All stand on the ground, so nothing slips. Join two and the first one comes off it."), None);
            }
        });
    }
}

