//! The assembly itself: looking things up and changing them. Nothing here moves a part to where a joint wants it; solving does that.

use ecad_say::say;
use crate::model::*;
use crate::pose::{Place, Rt, conj, mul, unit};
use crate::words::{Refusal, say};
use kern_math::{Frame, Point3};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Who holds what in an assembly, see [`Assembly::tree`].
#[derive(Clone, Debug, Default)]
pub struct Tree { /** What nothing holds. */ pub top: Vec<CompId>, held: HashMap<CompId, Vec<CompId>>, parts: HashMap<CompId, usize> }
impl Tree {
    /// What a component holds directly, or what is at the top.
    pub fn held(&self, by: Option<CompId>) -> &[CompId] { match by { None => &self.top, Some(h) => self.held.get(&h).map_or(&[], |l| l) } }
    /// How many parts with a shape of their own stand in it, itself too.
    pub fn parts(&self, c: CompId) -> usize { self.parts.get(&c).copied().unwrap_or(0) }
}

/// Every change gets its own number, so whoever kept something about an assembly sees that it is old.
static CHANGES: AtomicU64 = AtomicU64::new(1);

/// Components held together by joints.
///
/// It is plain data: a copy is all an undo needs, and [`Assembly::to_text`] writes it down. Whatever is refused leaves it as it was.
/// Components, joints and links each have a number that is never used twice.
#[derive(Clone, Debug)]
pub struct Assembly {
    /// By number, smallest first. The same goes for joints and links.
    pub(crate) comps: Vec<Component>,
    pub(crate) joints: Vec<Joint>,
    pub(crate) links: Vec<Link>,
    /// The last number that was given.
    pub(crate) n: u32,
    /// The component that is worked in, see [`Assembly::open`].
    pub(crate) inside: Option<CompId>,
    pub(crate) rev: u64,
}

impl Default for Assembly { fn default() -> Self { Self::new() } }
/// Two are the same when they hold the same things at the same places, however they came to it.
impl PartialEq for Assembly {
    fn eq(&self, o: &Self) -> bool { self.n == o.n && self.inside == o.inside && self.comps == o.comps && self.joints == o.joints && self.links == o.links }
}

impl Assembly {
    pub fn new() -> Self { Self { comps: vec![], joints: vec![], links: vec![], n: 0, inside: None, rev: CHANGES.fetch_add(1, Ordering::Relaxed) } }

    /// Says that something changed.
    pub(crate) fn touch(&mut self) { self.rev = CHANGES.fetch_add(1, Ordering::Relaxed); }

    // ---- looking things up ----

    pub fn components(&self) -> &[Component] { &self.comps }
    pub fn joints(&self) -> &[Joint] { &self.joints }
    pub fn links(&self) -> &[Link] { &self.links }
    pub fn component(&self, id: CompId) -> Option<&Component> { self.comp_index(id).map(|i| &self.comps[i]) }
    pub fn joint(&self, id: JointId) -> Option<&Joint> { self.joint_index(id).map(|i| &self.joints[i]) }
    pub fn link_of(&self, id: LinkId) -> Option<&Link> { self.link_index(id).map(|i| &self.links[i]) }
    pub(crate) fn comp_index(&self, id: CompId) -> Option<usize> { self.comps.binary_search_by_key(&id, |c| c.id).ok() }
    pub(crate) fn joint_index(&self, id: JointId) -> Option<usize> { self.joints.binary_search_by_key(&id, |j| j.id).ok() }
    pub(crate) fn link_index(&self, id: LinkId) -> Option<usize> { self.links.binary_search_by_key(&id, |l| l.id).ok() }

    /// Where a component is in the world, whatever holds it. The ground, and what is not there, is at home.
    pub fn world(&self, id: CompId) -> Place {
        let Some(c) = self.component(id) else { return Place::HOME };
        let (mut p, mut up) = (c.place, c.holder);
        // a holder always has a smaller way to the top, so this ends
        while let Some(h) = up.and_then(|h| self.component(h)) { p = p.then(&h.place); up = h.holder; }
        p
    }
    /// Where a connector is in the world. `None` if its axes give no direction or its component is gone.
    pub fn connector_frame(&self, c: &Connector) -> Option<Frame> {
        if c.on != CompId::GROUND && self.component(c.on).is_none() { return None; }
        c.frame()?;
        let r = Rt::from(&self.world(c.on)).of(&c.rt());
        Frame::new(r.t, r.z, r.x)
    }
    /// A connector on this component that is at `world` now.
    pub fn connector_at(&self, on: CompId, world: &Frame) -> Connector {
        let p = Rt::from(&self.world(on));
        Connector::new(on, p.local(world.origin()), p.back(world.z()), p.back(world.x()))
    }
    /// What this component holds directly, or what is at the top.
    pub fn held(&self, holder: Option<CompId>) -> impl Iterator<Item = &Component> { self.comps.iter().filter(move |c| c.holder == holder) }
    /// Whether `inner` is somewhere in `outer`, or the same.
    pub fn is_in(&self, inner: CompId, outer: CompId) -> bool {
        let mut at = Some(inner);
        while let Some(c) = at { if c == outer { return true; } at = self.component(c).and_then(|c| c.holder); }
        false
    }
    /// Another number after every change, so that whoever worked something out about this sees whether it still holds.
    pub fn rev(&self) -> u64 { self.rev }
    /// Who holds what, looked up once for all. Asking [`Assembly::held`] for each of thousands of components takes far longer.
    pub fn tree(&self) -> Tree {
        let mut t = Tree::default();
        for c in &self.comps {
            match c.holder { None => t.top.push(c.id), Some(h) => t.held.entry(h).or_default().push(c.id) }
            if c.hollow { continue; }
            let mut at = Some(c.id);
            while let Some(q) = at { *t.parts.entry(q).or_default() += 1; at = self.component(q).and_then(|q| q.holder); }
        }
        t
    }
    /// These components and everything they hold.
    pub fn all_in(&self, of: impl IntoIterator<Item = CompId>) -> HashSet<CompId> {
        let of: HashSet<CompId> = of.into_iter().collect();
        if of.is_empty() { return of; }
        let mut out = of.clone();
        for c in &self.comps {
            let mut at = c.holder;
            while let Some(h) = at { if of.contains(&h) { out.insert(c.id); break; } at = self.component(h).and_then(|h| h.holder); }
        }
        out
    }
    /// These components and everything that holds them.
    pub fn above(&self, of: impl IntoIterator<Item = CompId>) -> HashSet<CompId> {
        let mut out = HashSet::new();
        for c in of { let mut at = Some(c); while let Some(q) = at { if !out.insert(q) { break; } at = self.component(q).and_then(|q| q.holder); } }
        out
    }
    /// The joints that take hold of this component.
    pub fn joints_of(&self, id: CompId) -> impl Iterator<Item = &Joint> { self.joints.iter().filter(move |j| j.a.on == id || j.b.on == id) }
    pub(crate) fn value(&self, v: Val) -> Option<&Value> { self.joint(v.joint)?.values().get(v.k as usize) }
    /// Why a joint holds nothing right now, if so.
    pub(crate) fn sleeps(&self, j: &Joint) -> Option<Sleep> {
        if !j.on { return Some(Sleep::Off); }
        if let Some(open) = self.inside && j.sides().iter().any(|c| !self.is_in(c.on, open)) { return Some(Sleep::Outside(open)); }
        // from the lowest component that holds both sides up to the top, everything has to be flexible
        let mut at = Some(j.a.on).filter(|c| *c != CompId::GROUND);
        while let Some(c) = at { if self.is_in(j.b.on, c) { break; } at = self.component(c).and_then(|c| c.holder); }
        while let Some(c) = at.and_then(|c| self.component(c)) {
            if self.inside == Some(c.id) { return None; }
            if !c.flexible { return Some(Sleep::Firm(c.id)); }
            at = c.holder;
        }
        None
    }
    /// The same as a refusal to move one of its numbers.
    pub(crate) fn asleep(&self, id: JointId) -> Option<Refusal> {
        let j = self.joint(id)?;
        let who = self.name_of(j).large();
        Some(Refusal { joints: vec![id], ..say(match self.sleeps(j)? {
            Sleep::Off => say!("{who} cannot move: it is switched off."),
            Sleep::Outside(c) => say!("{who} cannot move: it is not inside {}, which is open.", self.who(c)),
            Sleep::Firm(c) => say!("{who} cannot move: {} is one piece, not flexible.", self.who(c)),
        }) })
    }

    // ---- components ----

    /// Puts a new component down, at the top, at home and free to move.
    pub fn part(&mut self, name: impl Into<String>) -> CompId { self.put(name.into(), None) }
    /// A new component inside another one.
    pub fn part_in(&mut self, holder: CompId, name: impl Into<String>) -> Result<CompId, Refusal> {
        if self.component(holder).is_none() { return Err(say(COMP_GONE)); }
        Ok(self.put(name.into(), Some(holder)))
    }
    fn put(&mut self, name: String, holder: Option<CompId>) -> CompId {
        let id = CompId(self.new_number());
        self.comps.push(Component { id, name, holder, place: Place::HOME, ground: false, flexible: false, hollow: false });
        id
    }
    pub(crate) fn new_number(&mut self) -> u32 { self.touch(); self.n += 1; self.n }

    fn comp(&mut self, id: CompId) -> Result<&mut Component, Refusal> {
        self.touch();
        match self.comp_index(id) { Some(i) => Ok(&mut self.comps[i]), None => Err(say(COMP_GONE)) }
    }
    pub fn rename(&mut self, id: CompId, name: impl Into<String>) -> Result<(), Refusal> { self.comp(id)?.name = name.into(); Ok(()) }
    /// Puts it on the ground, or lets it go. In a holder it is held there.
    pub fn set_ground(&mut self, id: CompId, on: bool) -> Result<(), Refusal> { self.comp(id)?.ground = on; Ok(()) }
    /// Lets the joints inside a component take part, or makes it one piece again.
    pub fn set_flexible(&mut self, id: CompId, on: bool) -> Result<(), Refusal> { self.comp(id)?.flexible = on; Ok(()) }
    /// Says that it has no shape of its own and only holds others.
    pub fn set_hollow(&mut self, id: CompId, on: bool) -> Result<(), Refusal> { self.comp(id)?.hollow = on; Ok(()) }
    /// Puts it somewhere in its holder without asking the joints: call [`Assembly::solve`] after it.
    pub fn set_place(&mut self, id: CompId, place: Place) -> Result<(), Refusal> {
        check_place(&place)?;
        self.comp(id)?.place = Place { turn: tidy(place.turn), ..place };
        Ok(())
    }
    /// The same with a place in the world.
    pub fn set_world(&mut self, id: CompId, world: Place) -> Result<(), Refusal> {
        let place = self.into_holder(self.component(id).ok_or_else(|| say(COMP_GONE))?.holder, &world);
        self.set_place(id, place)
    }
    /// A place in the world as seen from a holder.
    pub(crate) fn into_holder(&self, holder: Option<CompId>, world: &Place) -> Place {
        let Some(h) = holder else { return *world };
        let h = self.world(h);
        Place { turn: unit(mul(conj(h.turn), world.turn)), at: Rt::from(&h).local(world.at) }
    }
    /// Puts a component into another one, or to the top. It stays where it is in the world.
    pub fn nest(&mut self, id: CompId, holder: Option<CompId>) -> Result<(), Refusal> {
        if self.component(id).is_none() { return Err(say(COMP_GONE)); }
        if let Some(h) = holder {
            if self.component(h).is_none() { return Err(say(COMP_GONE)); }
            if self.is_in(h, id) { return Err(say(say!("{} cannot go into itself.", self.who(id).large()))); }
        }
        let place = self.into_holder(holder, &self.world(id));
        let c = self.comp(id)?;
        (c.holder, c.place) = (holder, place);
        Ok(())
    }
    /// Takes a component away with all it holds, and every joint and link that needs them. Gives the joints that went.
    pub fn remove(&mut self, id: CompId) -> Vec<JointId> {
        let gone: Vec<CompId> = self.comps.iter().map(|c| c.id).filter(|&c| self.is_in(c, id)).collect();
        if gone.is_empty() { return vec![]; }
        self.touch();
        self.comps.retain(|c| !gone.contains(&c.id));
        if self.inside.is_some_and(|i| gone.contains(&i)) { self.inside = None; }
        let joints: Vec<JointId> = self.joints.iter().filter(|j| gone.contains(&j.a.on) || gone.contains(&j.b.on)).map(|j| j.id).collect();
        for &j in &joints { self.remove_joint(j); }
        joints
    }

    /// Works inside a component as if it were an assembly of its own: its parts move by their joints and it stays where it is itself.
    /// Everything outside waits. `None` leaves it, and then [`Assembly::solve`] brings the rest after it.
    pub fn open(&mut self, id: Option<CompId>) -> Result<(), Refusal> {
        if let Some(id) = id && self.component(id).is_none() { return Err(say(COMP_GONE)); }
        self.touch();
        self.inside = id;
        Ok(())
    }
    /// The component that is worked in.
    pub fn opened(&self) -> Option<CompId> { self.inside }

    // ---- joints ----

    /// Puts a joint in without looking whether it can hold, and without moving anything. What was left out of `ask` is taken from
    /// how both parts stand. [`Assembly::add`] does all of it.
    pub fn tie(&mut self, ask: Ask) -> Result<JointId, Refusal> {
        for c in [&ask.a, &ask.b] { if c.on != CompId::GROUND && self.component(c.on).is_none() { return Err(say(COMP_GONE)); } }
        if ask.a.on == ask.b.on { return Err(say(say!("A joint needs two different components."))); }
        ask.a.check()?;
        ask.b.check()?;
        let (flip, start) = self.nearest(&ask);
        let mut j = Joint { id: JointId(0), name: ask.name, kind: ask.kind, a: ask.a, b: ask.b, flip, offset: ask.offset, start, values: ask.values, went: Default::default(), on: true };
        j.check()?;
        let used = j.kind.free();
        j.values[used..].fill(Value::default());
        j.id = JointId(self.new_number());
        let id = j.id;
        self.joints.push(j);
        self.read_values(id);
        Ok(id)
    }
    /// Takes a joint away, with every link that needs it. `false` if it is not there.
    pub fn remove_joint(&mut self, id: JointId) -> bool {
        let Some(i) = self.joint_index(id) else { return false };
        self.touch();
        self.joints.remove(i);
        self.links.retain(|l| l.vals().all(|v| v.joint != id));
        true
    }
    /// Changes a joint without solving: call [`Assembly::solve`] after it. Its number stays, and whatever makes no sense is refused.
    pub fn edit(&mut self, id: JointId, f: impl FnOnce(&mut Joint)) -> Result<(), Refusal> {
        let i = self.joint_index(id).ok_or_else(|| say(JOINT_GONE))?;
        let mut j = self.joints[i].clone();
        f(&mut j);
        j.id = id;
        for c in j.sides() { if c.on != CompId::GROUND && self.component(c.on).is_none() { return Err(say(COMP_GONE)); } }
        if j.a.on == j.b.on { return Err(say(say!("A joint needs two different components."))); }
        j.check()?;
        let used = j.kind.free();
        j.values[used..].fill(Value::default());
        self.touch();
        self.links.retain(|l| l.vals().all(|v| v.joint != id || (v.k as usize) < used));
        let read = j.kind != self.joints[i].kind;
        self.joints[i] = j;
        if read { self.read_values(id); }
        Ok(())
    }
    /// Switches a joint on or off without solving.
    pub fn set_on(&mut self, id: JointId, on: bool) -> Result<(), Refusal> { self.edit(id, |j| j.on = on) }
    /// Limits of one number without solving. `None` is no limit.
    pub fn set_limits(&mut self, v: impl Into<Val>, lo: Option<f64>, hi: Option<f64>) -> Result<(), Refusal> { self.edit_value(v.into(), |v| (v.lo, v.hi) = (lo, hi)) }
    /// Where a number goes when it is sent home.
    pub fn set_rest(&mut self, v: impl Into<Val>, rest: Option<f64>) -> Result<(), Refusal> { self.edit_value(v.into(), |v| v.rest = rest) }
    /// Holds a number at a value or lets it go, without solving. [`Assembly::drive`] goes there on the way the joints allow.
    pub fn set_drive(&mut self, v: impl Into<Val>, drive: Option<f64>) -> Result<(), Refusal> { self.edit_value(v.into(), |v| v.drive = drive) }
    fn edit_value(&mut self, v: Val, f: impl FnOnce(&mut Value)) -> Result<(), Refusal> {
        if self.joint(v.joint).is_none() { return Err(say(JOINT_GONE)); }
        if self.value(v).is_none() { return Err(say(NO_VALUE)); }
        self.edit(v.joint, |j| f(&mut j.values[v.k as usize]))
    }

    // ---- links ----

    /// Ties two numbers together: `to = ratio · from + offset`. Without an offset both stay where they are now.
    pub fn link(&mut self, from: impl Into<Val>, to: impl Into<Val>, ratio: f64, offset: Option<f64>) -> Result<LinkId, Refusal> {
        self.couple(Couple { offset, ..Couple::new(from, to, ratio) })
    }
    /// Ties numbers together the way gears, belts, racks and cams do. Nothing moves by it: [`Assembly::follow`] brings the driven side along.
    pub fn couple(&mut self, c: Couple) -> Result<LinkId, Refusal> {
        let l = self.linked(LinkId(0), c)?;
        let id = LinkId(self.new_number());
        self.links.push(Link { id, ..l });
        Ok(id)
    }
    /// Changes a link without solving. Its number stays, and whatever makes no sense is refused. `None` as offset leaves everything where it is.
    pub fn edit_link(&mut self, id: LinkId, f: impl FnOnce(&mut Couple)) -> Result<(), Refusal> {
        let i = self.link_index(id).ok_or_else(|| say(LINK_GONE))?;
        let l = self.links[i].clone();
        let mut c = Couple { from: l.from, to: l.to, ratio: l.ratio, offset: Some(l.offset), how: l.how, with: l.with, name: l.name };
        f(&mut c);
        let new = self.linked(id, c)?;
        self.touch();
        self.links[i] = Link { on: l.on, ..new };
        Ok(())
    }
    /// A link as it would be, or why it cannot be.
    pub(crate) fn linked(&self, id: LinkId, c: Couple) -> Result<Link, Refusal> {
        let find = |v: Val| self.value(v).map(|v| v.drive.unwrap_or(v.now)).ok_or_else(|| say(if self.joint(v.joint).is_some() { NO_VALUE } else { JOINT_GONE }));
        for v in [c.from, c.to].into_iter().chain(c.with.iter().map(|w| w.0)) { find(v)?; }
        if c.from == c.to { return Err(say(say!("A number cannot be linked to itself."))); }
        if c.with.iter().enumerate().any(|(i, (v, _))| *v == c.from || *v == c.to || c.with[..i].iter().any(|w| w.0 == *v)) { return Err(say(say!("The same number takes part twice."))); }
        let ratios = || std::iter::once(c.ratio).chain(c.with.iter().map(|w| w.1));
        if ratios().any(|r| !r.is_finite()) || c.offset.is_some_and(|o| !o.is_finite()) { return Err(say(NO_NUMBER)); }
        if ratios().any(|r| !(1e-6..=1e6).contains(&r.abs())) { return Err(say(say!("This ratio is too large or too small."))); }
        let sizes = match c.how { How::Gears { a, b, .. } | How::Belt { a, b, .. } => [a, b], How::Rack { turn } => [turn, turn], _ => [1.0, 1.0] };
        if sizes.iter().any(|s| !(*s > 0.0 && *s <= FAR)) { return Err(say(say!("Teeth, diameters and ways need a number above zero."))); }
        let l = Link { id, name: c.name, from: c.from, to: c.to, ratio: c.ratio, offset: 0.0, on: true, how: c.how, with: c.with };
        // a ball has no numbers of its own that a sum of them could hold on to
        if !l.is_plain() && l.vals().any(|v| self.joint(v.joint).is_some_and(|j| j.kind == Kind::Ball)) { return Err(say(say!("A ball joint cannot be driven like this."))); }
        if matches!(l.how, How::Cam(_)) && self.joint(l.from.joint).is_none_or(|j| j.kind.values()[l.from.k as usize].0 != Unit::Degrees) { return Err(say(say!("A cam has to turn."))); }
        let offset = match c.offset { Some(o) => o, None => find(l.to)? - l.wants(|v| find(v).unwrap_or(0.0)) };
        if offset.abs() > 1e3 * FAR { return Err(say(TOO_FAR)); }
        Ok(Link { offset, ..l })
    }
    /// Solves so that the driven side of a link goes along and what drives it stays. Where that cannot be, whatever moves least moves.
    pub fn follow(&mut self, id: LinkId) -> crate::solve::Solved {
        let Some(l) = self.link_of(id).cloned() else { return self.solve() };
        let mut a = self.clone();
        for v in l.vals().filter(|v| *v != l.to) { if let Some(x) = a.joint_index(v.joint).and_then(|i| a.joints[i].values.get_mut(v.k as usize)) { x.drive = x.drive.or(Some(x.now)); } }
        let s = a.solve();
        if !s.ok { return self.solve(); }
        for (j, was) in a.joints.iter_mut().zip(&self.joints) { for (v, w) in j.values.iter_mut().zip(&was.values) { v.drive = w.drive; } }
        *self = a;
        s
    }
    pub fn remove_link(&mut self, id: LinkId) -> bool {
        let Some(i) = self.link_index(id) else { return false };
        self.touch();
        self.links.remove(i);
        true
    }
    pub fn set_link_on(&mut self, id: LinkId, on: bool) -> Result<(), Refusal> {
        let i = self.link_index(id).ok_or_else(|| say(LINK_GONE))?;
        self.touch();
        self.links[i].on = on;
        Ok(())
    }
    pub fn name_link(&mut self, id: LinkId, name: impl Into<String>) -> Result<(), Refusal> {
        let i = self.link_index(id).ok_or_else(|| say(LINK_GONE))?;
        self.touch();
        self.links[i].name = name.into();
        Ok(())
    }

    /// How far things reach, in mm: the largest distance between two connectors along one axis of the world, or between origins.
    pub fn size(&self) -> f64 {
        let mut b = kern_math::Aabb3::EMPTY;
        let mut add = |p: Point3| if p.is_finite() { b = b.include(p); };
        for c in &self.comps { add(self.world(c.id).at); }
        for c in self.joints.iter().filter(|j| j.on).flat_map(|j| [j.a, j.b]) { add(self.world(c.on).point(c.at)); }
        if b.is_empty() { return 1.0; }
        let s = b.size();
        s.x.max(s.y).max(s.z).max(1e-3)
    }
}

/// Why a joint holds nothing: it is off, it is not in what is worked in, or it is inside something that moves as one piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sleep { Off, Outside(CompId), Firm(CompId) }

/// Whether a place can be used at all.
pub(crate) fn check_place(p: &Place) -> Result<(), Refusal> {
    check_point(p.at)?;
    if !p.is_finite() { return Err(say(NO_NUMBER)); }
    if !p.is_rotation() { return Err(say(say!("This is no rotation: its four numbers do not have length one."))); }
    Ok(())
}
/// Length one, but a rotation that is as good as numbers can be stays as it is to the last bit.
pub(crate) fn tidy(q: [f64; 4]) -> [f64; 4] { if (q.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 4e-16 { q } else { unit(q) } }
