//! Variants of an assembly: the same product with other parts in it, or with parts in another size. And an assembly inside another one that
//! shows a variant of its own, or stands in a position of its own.
//!
//! The components always say how it is now. A variant remembers that, and the one in use goes along with every change, as the variants of
//! a part do.
use crate::assembly::{Assembly, Comp};
use crate::record;
use app_joint::{CompId, JointId, Leg, Val};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

record! {
    pub struct Setup {
        pub id: u32 = 0,
        pub name: String = String::new(),
        /// The components that are left out of it.
        pub out: Vec<u32> = vec![],
        /// Which row of the table a part has in it. Who is not in here is as its part.
        pub rows: BTreeMap<u32, usize> = BTreeMap::new(),
        /// Which variant an assembly in it has.
        pub of: BTreeMap<u32, u32> = BTreeMap::new(),
        /// The last component it knows of. Whatever comes later is in all variants.
        pub last: u32 = 0,
    }
}
impl Setup {
    /// `like`: new copies by what they are copies of. A new copy is in it as its original is.
    fn take(&mut self, comps: &BTreeMap<u32, Comp>, after: u32, like: &BTreeMap<u32, u32>) {
        for (c, q) in comps.range(after + 1..) {
            let (row, of) = match like.get(c) {
                Some(s) => { if self.out.contains(s) { self.out.push(*c); } (self.rows.get(s).copied(), self.of.get(s).copied()) }
                None => (q.row, q.setup),
            };
            if let Some(r) = row { self.rows.insert(*c, r); }
            if let Some(s) = of { self.of.insert(*c, s); }
        }
        self.last = comps.keys().next_back().copied().unwrap_or(0).max(self.last);
    }
}

impl Assembly {
    /// Left out itself, or in something that is.
    pub fn left_out(&self, id: CompId) -> bool {
        let mut at = Some(id);
        while let Some(c) = at { if self.comps.get(&c.number()).is_some_and(|c| c.out) { return true; } at = self.mech.component(c).and_then(|c| c.holder); }
        false
    }
    /// All that are left out, with what they hold.
    pub fn all_out(&self) -> BTreeSet<CompId> {
        let own: BTreeSet<CompId> = self.comps.iter().filter(|c| c.1.out).map(|c| CompId::new(*c.0)).collect();
        if own.is_empty() { own } else { self.mech.all_in(own).into_iter().collect() }
    }
    /// The assembly with what is really in it. What is left out holds nothing, and nothing is fastened to it.
    pub fn without(&self) -> Cow<'_, Self> {
        let out = self.all_out();
        if out.is_empty() { return Cow::Borrowed(self); }
        let mut a = self.clone();
        for c in out { a.mech.remove(c); }
        a.sweep();
        Cow::Owned(a)
    }

    /// The same as [`Assembly::without`] for whoever knows components by their place among all: all are still there, but nothing holds
    /// on to those that are left out.
    pub fn mech_idle(&self) -> Cow<'_, app_joint::Assembly> {
        let out = self.all_out();
        if out.is_empty() { return Cow::Borrowed(&self.mech); }
        let mut m = self.mech.clone();
        for j in self.mech.joints().iter().filter(|j| j.on && (out.contains(&j.a.on) || out.contains(&j.b.on))) { m.set_on(j.id, false).ok(); }
        Cow::Owned(m)
    }

    pub fn setup_now(&self) -> Option<&Setup> { self.setups.iter().find(|s| Some(s.id) == self.setup) }
    /// One more variant, like the one in use or like another. The first one brings along the one that was there all the time.
    pub fn add_setup(&mut self, like: Option<u32>) -> u32 {
        if self.setups.is_empty() { self.setups.push(Setup { id: 1, name: "Standard".into(), ..Setup::default() }); self.setup = Some(1); }
        self.keep_setup();
        let id = self.setups.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let name = (self.setups.len() + 1..).map(|n| format!("Variant {n}")).find(|n| !self.setups.iter().any(|s| s.name == *n)).unwrap_or_default();
        let from = self.setups.iter().find(|s| Some(s.id) == like).or_else(|| self.setup_now()).or(self.setups.first()).cloned().unwrap_or_default();
        self.setups.push(Setup { id, name, ..from });
        id
    }
    /// The one in use takes over how the components are now, and all others learn of components that are new.
    pub fn keep_setup(&mut self) {
        let newest = self.comps.keys().next_back().copied().unwrap_or(0);
        let like: BTreeMap<u32, u32> = if self.setups.iter().all(|s| s.last >= newest) { BTreeMap::new() } else { self.manys.iter().flat_map(|m| &m.made).flat_map(|k| &k.comps).filter(|q| *q.1 > 0).map(|(s, c)| (*c, *s)).collect() };
        let Self { setups, setup, comps, .. } = self;
        for s in setups.iter_mut() {
            if Some(s.id) == *setup {
                (s.out, s.rows, s.of) = (comps.iter().filter(|c| c.1.out).map(|c| *c.0).collect(), BTreeMap::new(), BTreeMap::new());
                s.take(comps, 0, &BTreeMap::new());
            } else { let last = s.last; s.take(comps, last, &like); }
        }
    }
    /// From now on it is this variant.
    pub fn use_setup(&mut self, id: u32) {
        let Some(s) = self.setups.iter().find(|s| s.id == id) else { return };
        let out: BTreeSet<u32> = s.out.iter().copied().collect();
        for (c, q) in &mut self.comps { (q.out, q.row, q.setup) = (out.contains(c), s.rows.get(c).copied(), s.of.get(c).copied()); }
        self.setup = Some(id);
    }
    /// Takes one away. What is in use stays as it is, unless it was this one.
    pub fn remove_setup(&mut self, id: u32) {
        let Some(i) = self.setups.iter().position(|s| s.id == id) else { return };
        self.setups.remove(i);
        if self.setups.is_empty() { self.setup = None; }
        else if self.setup == Some(id) { let next = self.setups[i.saturating_sub(1)].id; self.use_setup(next); }
    }

    /// What has to move for its joints to stand there, without those that follow others by a gear or are held.
    pub fn leg(&self, at: &BTreeMap<(u32, u32), f64>, seconds: f64) -> Option<Leg> {
        let follows: BTreeSet<(u32, u32)> = self.mech.links().iter().filter(|l| l.on).map(|l| (l.to.joint.number(), u32::from(l.to.k))).collect();
        let to: Vec<(Val, f64)> = at.iter().filter(|(k, _)| !follows.contains(k)).map(|((j, k), v)| (JointId::new(*j).val(*k as u8), *v))
            .filter(|(v, _)| self.mech.joint(v.joint).is_some_and(|j| j.on && j.values().get(v.k as usize).is_some_and(|q| q.drive.is_none()))).collect();
        (!to.is_empty()).then_some(Leg { to, seconds: seconds.max(0.05), even: false })
    }
    /// Its joints go there at once, each as far as it can.
    pub fn stand_at(&mut self, at: &BTreeMap<(u32, u32), f64>) {
        let Some(l) = self.leg(at, 1.0) else { return };
        if let Ok(t) = self.mech.motion(std::slice::from_ref(&l), 1.0) { t.show(&mut self.mech, t.seconds()); return; }
        for (v, to) in l.to { if let Err(e) = self.mech.go(v, to) && let Some(far) = e.reach { self.mech.go(v, far).ok(); } }
    }
    /// This assembly the way a component shows it: in the variant and the position that component has.
    pub fn as_in(&self, c: &Comp) -> Cow<'_, Self> {
        let other = c.setup.filter(|s| Some(*s) != self.setup && self.setups.iter().any(|q| q.id == *s));
        if other.is_none() && c.stands.is_empty() { return Cow::Borrowed(self); }
        let mut a = self.clone();
        if let Some(s) = other { a.use_setup(s); }
        a.stand_at(&c.stands);
        Cow::Owned(a)
    }
    /// The numbers of a nested assembly that can be set from outside: joint, and which of its numbers.
    pub fn can_stand(&self) -> Vec<(JointId, u8)> {
        let follows: BTreeSet<(u32, u8)> = self.mech.links().iter().filter(|l| l.on).map(|l| (l.to.joint.number(), l.to.k)).collect();
        let out = self.all_out();
        self.mech.joints().iter().filter(|j| j.on && !out.contains(&j.a.on) && !out.contains(&j.b.on)).flat_map(|j| (0..j.kind.free() as u8).map(move |k| (j, k))).filter(|(j, k)| !follows.contains(&(j.id.number(), *k)) && j.values()[*k as usize].drive.is_none()).map(|(j, k)| (j.id, k)).collect()
    }
    pub(crate) fn has_setups(&self) -> bool { !self.setups.is_empty() || self.comps.values().any(|c| c.out || c.setup.is_some() || !c.stands.is_empty()) || self.grips.values().flatten().any(|g| !g.inner.is_empty()) || self.manys.iter().any(|m| m.way.clone().lines().iter().any(|x| x.grip.as_ref().is_some_and(|g| !g.inner.is_empty()))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::{Of, tests::arm};
    use crate::file::{Item, Project, What};
    use app_joint::{Place, Vec3};

    fn two() -> (Assembly, u32, u32) {
        let a = arm(1, 2);
        let c: Vec<u32> = a.comps.keys().copied().collect();
        (a, c[0], c[1])
    }

    /// Copies of a pattern are in a variant as their original is, also those that come later.
    #[test]
    fn copies_go_with_their_original() {
        use crate::many::{Rows, Way};
        let (mut a, _, arm) = two();
        let big = a.add_setup(None);
        let id = a.repeat(&[CompId::new(arm)], Way::Rows(Rows { n: 3, ..Rows::default() }));
        let bring = |a: &mut Assembly| { a.sweep(); a.follow(); a.keep_setup(); };
        bring(&mut a);
        a.use_setup(big);
        let all = a.with_copies(&[CompId::new(arm)]);
        assert_eq!(all.len(), 3);
        for c in &all { a.comps.get_mut(&c.number()).unwrap().out = true; }
        bring(&mut a);
        a.use_setup(1);
        a.comps.get_mut(&arm).unwrap().row = Some(2);
        bring(&mut a);
        let count = |a: &Assembly| a.parts(&[]).iter().map(|l| (l.of, l.row, l.count)).collect::<Vec<_>>();
        assert_eq!(count(&a), [(1, None, 1), (2, Some(2), 3)]);
        // two more while another variant is in use
        if let Way::Rows(r) = &mut a.many_mut(id).unwrap().way { r.n = 5; }
        bring(&mut a);
        assert_eq!(count(&a), [(1, None, 1), (2, Some(2), 5)]);
        a.use_setup(big);
        assert_eq!(count(&a), [(1, None, 1)]);
        bring(&mut a);
        assert_eq!(count(&a), [(1, None, 1)]);
        assert_eq!(a.without().mech.components().len(), 1);
    }

    #[test]
    fn each_variant_keeps_what_was_changed_in_it() {
        let (mut a, base, arm) = two();
        let big = a.add_setup(None);
        assert_eq!((a.setups.len(), a.setup, &a.setups[0].name[..], &a.setups[1].name[..]), (2, Some(1), "Standard", "Variant 2"));
        a.use_setup(big);
        a.comps.get_mut(&base).unwrap().row = Some(1);
        a.comps.get_mut(&arm).unwrap().out = true;
        a.keep_setup();
        a.use_setup(1);
        assert_eq!((a.comps[&base].row, a.comps[&arm].out), (None, false));
        // what is put in now is in both, in the size it came in
        let c = a.insert("Bolt", Comp { of: Of::Part(3), row: Some(2), ..Comp::default() }, Place::HOME).number();
        a.keep_setup();
        a.use_setup(big);
        assert_eq!((a.comps[&base].row, a.comps[&arm].out, a.comps[&c].row, a.comps[&c].out), (Some(1), true, Some(2), false));
        assert_eq!(a.parts(&[]).iter().map(|l| (l.of, l.row, l.count)).collect::<Vec<_>>(), [(1, Some(1), 1), (3, Some(2), 1)]);
        assert!(a.without().mech.joints().is_empty() && a.mech.joints().len() == 1);
        assert!(!a.mech_idle().joints()[0].on && a.mech.joints()[0].on && a.mech_idle().components().len() == a.mech.components().len());
        // and it is the same again out of a file
        let mut p = Project::new("P");
        p.add(What::Part(crate::part::Part::new("A")));
        p.items.push(Item { id: 2, what: What::Assembly(a.clone()) });
        let t = p.write();
        assert!(t.starts_with("(cad-project 67 "), "{}", &t[..40]);
        assert_eq!(Project::read(&t).unwrap().items[1].assembly(), Some(&a));
        a.remove_setup(big);
        assert_eq!((a.setup, a.comps[&arm].out), (Some(1), false));
        a.remove_setup(1);
        assert_eq!((a.setup, a.setups.len()), (None, 0));
    }

    #[test]
    fn a_copy_stands_in_its_own_position() {
        let (inner, ..) = two();
        let j = inner.mech.joints()[0].id.number();
        let place = |a: &Assembly| a.mech.world(a.mech.components()[1].id).transform().direction(Vec3::X);
        let c = Comp { of: Of::Assembly(9), stands: [((j, 0), -60.0)].into(), ..Comp::default() };
        let b = inner.as_in(&c);
        assert!((b.mech.joints()[0].now() + 60.0).abs() < 1e-9 && place(&b).dist(place(&inner)) > 1.0);
        assert!((inner.mech.joints()[0].now() - 30.0).abs() < 1e-9);
        // further than its limits is as far as they let it
        let far = inner.as_in(&Comp { stands: [((j, 0), 200.0)].into(), ..c.clone() });
        assert!((far.mech.joints()[0].now() - 90.0).abs() < 1e-6, "{}", far.mech.joints()[0].now());
        assert!(matches!(inner.as_in(&Comp::default()), Cow::Borrowed(_)));
        // a joint that is gone does no harm
        assert!((inner.as_in(&Comp { stands: [((77, 0), 5.0)].into(), ..c }).mech.joints()[0].now() - 30.0).abs() < 1e-9);
        assert_eq!(inner.can_stand().len(), 1);
    }
}
