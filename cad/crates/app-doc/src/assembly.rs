//! An assembly: parts of the project put together. Where everything stands and what holds it is worked out by `app-joint`; here is what
//! the document knows beyond that: which part a component shows, and which faces its joints take hold of.
//!
//! A component does not keep a copy of its part. It names the part, so a change of the part is a change of the assembly.
use ecad_say::word;
use crate::file::{Item, What};
use crate::names::Body;
use crate::pic::{Coat, Wear};
use crate::steps::Pick;
use crate::{choice, record};
use app_joint::{CompId, JointId, LinkId, Place};
use std::collections::{BTreeMap, BTreeSet};

choice! {
    /// What a component shows.
    pub enum Of { /** Nothing of its own: it holds others. */ Group = "group", /** A part of this project, by its number. */ Part(u32) = "part", /** Another assembly of this project, as one piece. */ Assembly(u32) = "assembly" }
}
record! {
    pub struct Comp {
        pub of: Of = Of::Group,
        /// Which row of the table of variants; none for the part as it stands.
        pub row: Option<usize> = None,
        /// Only this one of the bodies of the part, for a part that holds many things.
        pub only: Option<Body> = None,
        pub hide: bool = false,
        /// Left out of the variant in use: it is not built, weighed or counted, and holds nothing.
        pub out: bool = false,
        /// Which variant of an assembly it shows; none for the one that is in use there.
        pub setup: Option<u32> = None,
        /// Where the joints of an assembly stand in it, by joint and which of its numbers. Nothing in it: as they stand there.
        pub stands: BTreeMap<(u32, u32), f64> = BTreeMap::new(),
        /// `#rrggbb`, or nothing for the colours of the part.
        pub color: String = String::new(),
        /// A surface, instead of a colour.
        pub coat: Option<Coat> = None,
        /// Bodies with a colour, a surface or a material of their own keep it. Without it they are covered too, as in files from before.
        pub keep: bool = false,
        /// Single bodies of it that look different here than in their part.
        pub bodies: BTreeMap<Body, Wear> = BTreeMap::new(),
        /// The other hand of the part, mirrored at its own middle plane, left to right.
        pub flip: bool = false,
    }
}
impl Comp {
    /// The appearance of the whole component. None if it looks like its part.
    pub fn wear(&self) -> Option<Wear> { Wear::of(self.coat, &self.color) }
    pub fn set_wear(&mut self, w: Option<Wear>) { (self.coat, self.color) = Wear::split(w); }
    /// How a body looks in it. `own` is its appearance in its part, `mine` says that it has one there, or a material of its own.
    pub fn on(&self, b: Body, own: Option<Wear>, mine: bool) -> Option<Wear> { self.bodies.get(&b).copied().or_else(|| self.wear().filter(|_| !(mine && self.keep))).or(own) }
    pub(crate) fn newest(&self) -> bool { self.coat.is_some() || self.keep || !self.bodies.is_empty() }
}
record! {
    /// What one side of a joint was taken from, so that it is found again when the part changes.
    pub struct Grip { pub body: Option<Body> = None, pub on: Option<Pick> = None, /** Which place of it: 0 the middle, then its ends. */ pub spot: u32 = 0, /** In an assembly in it: the way down to the part, component after component. */ pub inner: Vec<u32> = vec![] }
}
record! {
    /// The two components a motion link was read off, so that their teeth are counted again when one of them changes.
    pub struct Drive { pub a: u32 = 0, pub b: u32 = 0, /** Its numbers were typed, so they stay whatever the shapes say. */ pub own: bool = false, /** The diameters a belt runs on, in mm. */ pub da: f64 = 0.0, pub db: f64 = 0.0 }
}
record! {
    /// Where all joints stand, with a name. Played one after the other they are a movement.
    pub struct Pose { pub name: String = String::new(), /** How long the way there takes, in seconds. */ pub secs: f64 = 1.0, /** By joint and which of its numbers. */ pub at: BTreeMap<(u32, u32), f64> = BTreeMap::new() }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assembly {
    pub name: String,
    pub mech: app_joint::Assembly,
    /// By the number of the component. Whoever is not in here only holds others.
    pub comps: BTreeMap<u32, Comp>,
    pub grips: BTreeMap<u32, [Grip; 2]>,
    /// By the number of the link.
    pub drives: BTreeMap<u32, Drive>,
    pub poses: Vec<Pose>,
    /// Its variants, and the number of the one in use. See `setup.rs`.
    pub setups: Vec<crate::setup::Setup>,
    pub setup: Option<u32>,
    /// Pairs of components that may overlap, such as a pin pressed into its hole.
    pub meant: BTreeSet<(u32, u32)>,
    /// Its workshop drawing, sheet after sheet.
    pub sheets: Vec<std::sync::Arc<app_paper::Sheet>>,
    /// What ties it to the circuit board in it.
    pub runs: crate::runs::Runs,
    /// What simulators of robots want to know of it.
    pub robot: crate::robot::Robot,
    /// How it goes together, where somebody has changed what the program found.
    pub howto: crate::howto::HowTo,
    /// Gaps that are watched, and how far sizes may be off.
    pub stacks: crate::stack::Stacks,
    /// Words that belong to a place of it.
    pub remarks: Vec<crate::remark::Remark>,
    /// Cables, hoses and pipes, by their numbers.
    pub cables: BTreeMap<u32, crate::cables::Cable>,
    /// What shafts, bearings, bolts and springs have to do here, by a number of its own.
    pub duties: BTreeMap<u32, crate::machine::Duty>,
    /// Sets of gears, by their numbers.
    pub gears: BTreeMap<u32, crate::sets::GearSet>,
    /// What is chosen for its pictures and its film. A body is called by its component and which one of the part it is.
    pub pic: crate::pic::Pic,
    /// What it has to stand.
    pub trial: crate::trial::Trial,
    /// Rows, circles and mirrored copies of components.
    pub manys: Vec<crate::many::Many>,
}
impl Default for Assembly { fn default() -> Self { Self::new(word!("Assembly")) } }

/// One line of the parts list.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub of: u32, pub row: Option<usize>, pub only: Option<Body>, /** The mirrored one. */ pub flip: bool, pub count: usize }

impl Assembly {
    pub fn new(name: &str) -> Self { Self { name: name.into(), mech: app_joint::Assembly::new(), comps: BTreeMap::new(), grips: BTreeMap::new(), drives: BTreeMap::new(), poses: vec![], setups: vec![], setup: None, meant: BTreeSet::new(), sheets: vec![], duties: BTreeMap::new(), runs: Default::default(), robot: Default::default(), cables: BTreeMap::new(), gears: BTreeMap::new(), howto: Default::default(), stacks: Default::default(), remarks: vec![], pic: Default::default(), trial: Default::default(), manys: vec![] } }

    pub fn comp(&self, id: CompId) -> Comp { self.comps.get(&id.number()).cloned().unwrap_or_default() }
    pub fn of(&self, id: CompId) -> &Of { self.comps.get(&id.number()).map_or(&Of::Group, |c| &c.of) }
    /// `Arm`, then `Arm 2`.
    pub fn free_name(&self, base: &str) -> String {
        free(base, self.mech.components().iter().map(|c| &c.name[..]))
    }
    /// A joint is called after its kind until somebody gives it a name.
    pub fn free_joint(&self, base: &str) -> String {
        free(base, self.mech.joints().iter().map(|j| &j.name[..]))
    }

    /// Puts something in. The very first one stands on the ground, because everything else is told from it.
    pub fn insert(&mut self, name: &str, comp: Comp, at: Place) -> CompId {
        let first = self.mech.components().is_empty();
        let id = self.mech.part(self.free_name(name));
        self.mech.set_place(id, at).ok();
        if first { self.mech.set_ground(id, true).ok(); }
        if comp.of == Of::Group { self.mech.set_hollow(id, true).ok(); }
        self.comps.insert(id.number(), comp);
        id
    }
    /// The same thing once more, with all it holds. Joints between what is copied come along, those to others do not.
    pub fn copy(&mut self, id: CompId, by: app_joint::Vec3) -> Option<CompId> {
        let inside: Vec<CompId> = self.mech.components().iter().map(|c| c.id).filter(|c| self.mech.is_in(*c, id)).collect();
        let mut new: BTreeMap<CompId, CompId> = BTreeMap::new();
        // who holds others comes before what it holds
        let mut left = inside;
        while !left.is_empty() {
            let i = left.iter().position(|c| *c == id || self.mech.component(*c).and_then(|c| c.holder).is_some_and(|h| new.contains_key(&h)))?;
            let old = self.mech.component(left.remove(i))?.clone();
            // "Arm 2" is one more of "Arm". The number in "Ring for a shaft 10" is its size, as long as there is nothing called without it
            let plain = plain_name(&old.name);
            let name = self.free_name(if self.mech.components().iter().any(|c| c.name == plain) { plain } else { &old.name });
            let is = match old.holder.filter(|_| old.id != id) { Some(h) => self.mech.part_in(new[&h], name).ok()?, None => { let n = self.mech.part(name); self.mech.nest(n, old.holder).ok()?; n } };
            let place = if old.id == id { Place { at: old.place.at + by, ..old.place } } else { old.place };
            self.mech.set_place(is, place).ok()?;
            self.mech.set_flexible(is, old.flexible).ok()?;
            self.mech.set_hollow(is, old.hollow).ok()?;
            if old.id != id { self.mech.set_ground(is, old.ground).ok()?; }
            let c = self.comp(old.id);
            self.comps.insert(is.number(), c);
            if let Some(l) = self.robot.limbs.get(&old.id.number()).cloned() { self.robot.limbs.insert(is.number(), l); }
            new.insert(old.id, is);
        }
        let joints: Vec<app_joint::Joint> = self.mech.joints().iter().filter(|j| new.contains_key(&j.a.on) && new.contains_key(&j.b.on)).cloned().collect();
        let mut came: BTreeMap<JointId, JointId> = BTreeMap::new();
        for j in joints {
            let (mut a, mut b) = (j.a, j.b);
            (a.on, b.on) = (new[&a.on], new[&b.on]);
            let name = self.free_joint(plain_name(&j.name));
            let mut ask = j.kind.between(a, b).name(name).flip(j.flip).offset(j.offset).start(j.start);
            for (k, v) in j.values().iter().enumerate() { ask.values[k] = *v; }
            if let Ok(n) = self.mech.tie(ask) { if !j.on { self.mech.set_on(n, false).ok(); } if let Some(g) = self.grips.get(&j.id.number()).cloned() { self.grips.insert(n.number(), g); } if let Some(m) = self.robot.muscles.get(&j.id.number()).cloned() { self.robot.muscles.insert(n.number(), m); } came.insert(j.id, n); }
        }
        // and so do the gears between them
        let links: Vec<app_joint::Link> = self.mech.links().iter().filter(|l| l.vals().all(|v| came.contains_key(&v.joint))).cloned().collect();
        for l in links {
            let to = |v: app_joint::Val| came[&v.joint].val(v.k);
            let ask = app_joint::Couple { from: to(l.from), to: to(l.to), ratio: l.ratio, offset: Some(l.offset), how: l.how, with: l.with.iter().map(|(v, r)| (to(*v), *r)).collect(), name: l.name };
            let Ok(n) = self.mech.couple(ask) else { continue };
            if !l.on { self.mech.set_link_on(n, false).ok(); }
            if let Some(d) = self.drives.get(&l.id.number()).cloned() { let at = |c: u32| new.get(&CompId::new(c)).map_or(c, |c| c.number()); self.drives.insert(n.number(), Drive { a: at(d.a), b: at(d.b), ..d }); }
        }
        new.get(&id).copied()
    }
    /// Takes components away, with the joints that need them. Gives how many joints went.
    pub fn remove(&mut self, ids: &[CompId]) -> usize { self.mark(); let n = ids.iter().map(|id| self.mech.remove(*id).len()).sum(); self.sweep(); n }
    pub fn remove_joint(&mut self, id: JointId) { self.mech.remove_joint(id); self.sweep(); }
    /// Forgets what was known about things that are gone.
    pub fn sweep(&mut self) {
        let mech = &self.mech;
        self.comps.retain(|c, _| mech.component(CompId::new(*c)).is_some());
        self.grips.retain(|j, _| mech.joint(JointId::new(*j)).is_some());
        self.drives.retain(|l, _| mech.link_of(LinkId::new(*l)).is_some());
        self.meant.retain(|(a, b)| [a, b].iter().all(|c| mech.component(CompId::new(**c)).is_some()));
        self.robot.limbs.retain(|c, _| mech.component(CompId::new(*c)).is_some());
        self.robot.muscles.retain(|j, _| mech.joint(JointId::new(*j)).is_some());
        self.robot.sweep();
        for p in &mut self.poses { p.at.retain(|(j, k), _| mech.joint(JointId::new(*j)).is_some_and(|j| (*k as usize) < j.values().len())); }
        let here = |a: crate::runs::At| mech.joint(JointId::new(a.0)).is_some_and(|j| (a.1 as usize) < j.values().len());
        self.runs.leads.retain(|l| here(l.joint));
        self.runs.feels.retain(|f| here(f.joint));
        self.runs.loose.retain(|c| mech.component(CompId::new(*c)).is_some());
        self.howto.sweep(|u| mech.component(CompId::new(u.0)).is_some());
        for d in self.duties.values_mut() { d.on.retain(|c| mech.component(CompId::new(*c)).is_some()); }
        self.duties.retain(|_, d| !d.on.is_empty());
        self.stacks.sweep(|c| mech.component(CompId::new(c)).is_some());
        self.remarks.retain(|r| mech.component(CompId::new(r.on)).is_some());
        self.sweep_cables();
        self.sweep_gears();
    }

    /// The numbers of all parts and assemblies in it, straight ones only.
    pub fn uses(&self) -> BTreeSet<u32> { self.comps.values().filter_map(|c| match c.of { Of::Part(i) | Of::Assembly(i) => Some(i), Of::Group => None }).collect() }
    /// Hidden or left out itself, or in something that is.
    pub fn hidden(&self, id: CompId) -> bool {
        let mut at = Some(id);
        while let Some(c) = at { if self.comps.get(&c.number()).is_some_and(|c| c.hide || c.out) { return true; } at = self.mech.component(c).and_then(|c| c.holder); }
        false
    }
    /// Where all joints stand now.
    pub fn pose(&self, name: &str) -> Pose { Pose { name: name.into(), at: self.mech.joints().iter().flat_map(|j| j.values().iter().enumerate().map(|(k, v)| ((j.id.number(), k as u32), v.now))).collect(), ..Pose::default() } }

    /// How often every part is in it. Assemblies in it are counted through.
    pub fn parts(&self, all: &[Item]) -> Vec<Line> {
        fn go(a: &Assembly, all: &[Item], deep: usize, flip: bool, out: &mut Vec<Line>) {
            if deep > 32 { return; }
            let out_of = a.all_out();
            for (k, c) in &a.comps {
                if !out_of.is_empty() && out_of.contains(&CompId::new(*k)) { continue; }
                match c.of {
                    Of::Part(of) => match out.iter_mut().find(|l| l.of == of && l.row == c.row && l.only == c.only && l.flip == (c.flip != flip)) { Some(l) => l.count += 1, None => out.push(Line { of, row: c.row, only: c.only, flip: c.flip != flip, count: 1 }) },
                    Of::Assembly(id) => if let Some(What::Assembly(b)) = all.iter().find(|i| i.id == id).map(|i| &i.what) { go(&b.as_in(&Comp { setup: c.setup, ..Comp::default() }), all, deep + 1, c.flip != flip, out); },
                    Of::Group => {}
                }
            }
        }
        let mut out = vec![];
        go(self, all, 0, false, &mut out);
        out
    }
}

/// The name itself, or the first number behind it that none of these has.
fn free<'a>(base: &str, taken: impl Iterator<Item = &'a str>) -> String {
    // only those that begin alike can be in the way
    let taken: std::collections::HashSet<&str> = taken.filter(|n| n.starts_with(base)).collect();
    if !taken.contains(base) { return base.into(); }
    (2..).map(|i| format!("{base} {i}")).find(|n| !taken.contains(&n[..])).unwrap_or_default()
}
/// `Arm` for `Arm 2`.
pub fn plain_name(n: &str) -> &str { match n.rsplit_once(' ') { Some((a, b)) if !a.is_empty() && b.parse::<u32>().is_ok() => a, _ => n } }

/// Whether an assembly would hold itself if this one went into it.
pub fn holds(all: &[Item], outer: u32, inner: u32) -> bool {
    let (mut seen, mut left) = (BTreeSet::new(), vec![outer]);
    while let Some(i) = left.pop() {
        if i == inner { return true; }
        if seen.insert(i) && let Some(What::Assembly(a)) = all.iter().find(|q| q.id == i).map(|q| &q.what) { left.extend(a.comps.values().filter_map(|c| if let Of::Assembly(k) = c.of { Some(k) } else { None })); }
    }
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use app_joint::{Connector, Kind, Vec3};

    /// A base with an arm that turns on it.
    pub(crate) fn arm(base: u32, arm: u32) -> Assembly {
        let mut a = Assembly::new("Robot \"arm\"");
        let b = a.insert("Base", Comp { of: Of::Part(base), ..Comp::default() }, Place::HOME);
        let c = a.insert("Arm", Comp { of: Of::Part(arm), color: "#c8372d".into(), ..Comp::default() }, Place::shift(100.0, 0.0, 0.0));
        let up = |c, z| Connector::along(c, Vec3::new(0.0, 0.0, z), Vec3::Z);
        let j = a.mech.add(Kind::Turning.between(up(b, 20.0), up(c, 0.0)).name("Shoulder").limits(-90.0, 90.0)).unwrap().id;
        a.grips.insert(j.number(), [Grip { spot: 2, ..Grip::default() }, Grip::default()]);
        a.mech.go(j, 30.0).unwrap();
        a.poses.push(a.pose("Start"));
        a.meant.insert((b.number(), c.number()));
        a
    }

    #[test]
    fn a_copy_takes_its_joints_along() {
        let mut a = arm(1, 2);
        let group = a.insert("Pair", Comp::default(), Place::HOME);
        for c in a.mech.components().iter().map(|c| c.id).filter(|c| *c != group).collect::<Vec<_>>() { a.mech.nest(c, Some(group)).unwrap(); }
        let n = a.copy(group, Vec3::new(0.0, 50.0, 0.0)).unwrap();
        assert_eq!((a.mech.components().len(), a.mech.joints().len(), a.grips.len()), (6, 2, 2));
        assert_eq!(a.mech.component(n).unwrap().name, "Pair 2");
        assert_eq!(a.mech.joints()[1].name, "Shoulder 2");
        assert_eq!(a.parts(&[]), [Line { of: 1, row: None, only: None, flip: false, count: 2 }, Line { of: 2, row: None, only: None, flip: false, count: 2 }]);
        // and what goes takes its joints with it
        assert_eq!(a.remove(&[n]), 1);
        assert_eq!((a.comps.len(), a.grips.len()), (3, 1));
    }

    #[test]
    fn nothing_holds_itself() {
        let mut a = Assembly::new("Outer");
        a.insert("Inner", Comp { of: Of::Assembly(2), ..Comp::default() }, Place::HOME);
        let all = [Item { id: 1, what: What::Assembly(a) }, Item { id: 2, what: What::Assembly(Assembly::new("Inner")) }];
        assert!(holds(&all, 1, 2) && holds(&all, 1, 1) && !holds(&all, 2, 1));
    }
}
