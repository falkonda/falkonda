//! Rows, circles and mirrored copies of components, with their joints. A copy is a component like any other: it counts in the parts list,
//! moves, and can hold others. What makes it a copy is written here, and [`Assembly::follow`] brings all copies after their originals.
//!
//! A copy stands where its original stands, moved by the way of its pattern (`T` below). A joint of the original to something else is made
//! once more at the place where `T` puts it, on the same other part. So wheels on a frame turn each by themselves, or in step.
//! Numbers of copies are never used twice for another place, so whatever hangs on the third one stays there when a sixth comes.
use ecad_say::{say};
use crate::assembly::{Assembly, Drive, Grip, Of, plain_name};
use crate::{choice, record};
use app_joint::{CompId, Connector, Couple, How, Joint, JointId, Kind, Law, Link, LinkId, Place, Unit, Val, Vec3};
use kern_math::Transform;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// So many copies at most, or nobody could work with it any more.
pub const MOST: usize = 5000;

record! {
    /// A line in space that a pattern goes by: along it, around it, or the plane that stands square to it.
    pub struct Axis {
        /// The component it belongs to, 0 for the world. It is seen from there.
        pub on: u32 = 0,
        pub at: [f64; 3] = [0.0; 3],
        pub z: [f64; 3] = [0.0, 0.0, 1.0],
        /// The face or edge it was taken from, and of which component. Without one it is one of the main directions.
        pub grip: Option<Grip> = None,
        pub of: u32 = 0,
        /// Where the face or edge was in that component, to see whether it is still there.
        pub seat: Option<[f64; 6]> = None,
        /// What it was taken from, in words for the panel.
        pub say: String = String::new(),
    }
}
impl Axis {
    pub fn new(at: Vec3, z: Vec3) -> Self { Self { at: three(at), z: three(z), ..Self::default() } }
    /// A line of the world as it is seen from a component.
    pub fn seen(self, a: &Assembly, on: CompId) -> Self { let (p, was) = (a.mech.world(on).inverse(), a.mech.world(CompId::new(self.on))); Self { on: on.number(), at: three(p.point(was.point(vec(self.at)))), z: three(p.dir(was.dir(vec(self.z)))), ..self } }
    /// Where it is in the world: a point of it and its direction.
    pub fn world(&self, a: &Assembly) -> (Vec3, Vec3) { let w = a.mech.world(CompId::new(self.on)); (w.point(vec(self.at)), w.dir(vec(self.z)).normalized().unwrap_or(Vec3::Z)) }
}
record! { pub struct Rows { pub a: Axis = Axis::new(Vec3::ZERO, Vec3::X), pub n: u32 = 3, /** From one to the next, in mm. Below zero they go the other way. */ pub gap: f64 = 50.0, pub b: Axis = Axis::new(Vec3::ZERO, Vec3::Y), pub m: u32 = 1, pub gap2: f64 = 50.0 } }
record! {
    pub struct Ring {
        pub a: Axis = Axis::new(Vec3::ZERO, Vec3::Z), pub n: u32 = 6,
        /// From the first to the last. 360 is once around, and then the last one stands beside the first.
        pub angle: f64 = 360.0,
        /// Where the middle of what is copied is, seen from the first original: then the copies are only moved and not turned with the circle.
        pub level: Option<[f64; 3]> = None,
    }
}
record! {
    /// The same part once more instead of a mirrored one: which of its own planes it is turned over at, seen from the part.
    pub struct Same { pub at: [f64; 3] = [0.0; 3], pub z: [f64; 3] = [1.0, 0.0, 0.0] }
}
record! { pub struct Glass { /** The plane stands square to it. */ pub a: Axis = Axis::new(Vec3::ZERO, Vec3::X), /** Components that are not mirrored themselves, by their number. */ pub same: BTreeMap<u32, Same> = BTreeMap::new() } }
record! { pub struct Holes { /** The hole that the original sits in. */ pub a: Axis = Axis::default(), /** The others of its kind, by their number in the step that made them. */ pub at: BTreeMap<u32, Axis> = BTreeMap::new() } }
choice! {
    pub enum Way { /** In a line, or in lines side by side. */ Rows(Rows) = "rows", /** Around an axis. */ Ring(Ring) = "ring", /** One each in all holes that were made together. */ Holes(Holes) = "holes", /** Mirrored at a plane. */ Glass(Glass) = "mirror" }
}
impl Way {
    pub fn axis(&self) -> &Axis { match self { Self::Rows(r) => &r.a, Self::Ring(r) => &r.a, Self::Holes(h) => &h.a, Self::Glass(g) => &g.a } }
    pub fn axis_mut(&mut self) -> &mut Axis { match self { Self::Rows(r) => &mut r.a, Self::Ring(r) => &mut r.a, Self::Holes(h) => &mut h.a, Self::Glass(g) => &mut g.a } }
    /// All its lines, the first one first.
    pub fn lines(&mut self) -> Vec<&mut Axis> { match self { Self::Rows(r) => vec![&mut r.a, &mut r.b], Self::Holes(h) => std::iter::once(&mut h.a).chain(h.at.values_mut()).collect(), q => vec![q.axis_mut()] } }
    /// How many there are with the original, before any is left out.
    pub fn count(&self) -> usize { match self { Self::Rows(r) => r.n.max(1) as usize * r.m.max(1) as usize, Self::Ring(r) => r.n.max(1) as usize, Self::Holes(h) => h.at.len() + 1, Self::Glass(_) => 2 } }
}
record! {
    /// One copy of all that is repeated.
    pub struct Made {
        /// Its place in the pattern. 0 would be the original.
        pub no: u32 = 0,
        /// Components and joints by those they are copies of. 0 stands for one that somebody took away.
        pub comps: BTreeMap<u32, u32> = BTreeMap::new(),
        pub joints: BTreeMap<u32, u32> = BTreeMap::new(),
        pub links: BTreeMap<u32, u32> = BTreeMap::new(),
        /// What holds a loose copy to its original, by the original.
        pub holds: BTreeMap<u32, u32> = BTreeMap::new(),
        /// What lets joints go in step, by the joint of the original and its number.
        pub steps: BTreeMap<(u32, u32), u32> = BTreeMap::new(),
        /// How it was moved when it was brought to its place last.
        pub by: Option<[f64; 7]> = None,
    }
}
record! {
    pub struct Many {
        pub id: u32 = 0,
        pub name: String = String::new(),
        pub way: Way = Way::Rows(Rows::default()),
        /// What is repeated.
        pub of: Vec<u32> = vec![],
        /// Places that stay empty.
        pub out: Vec<u32> = vec![],
        /// The joints of all copies do what those of the original do.
        pub step: bool = false,
        pub made: Vec<Made> = vec![],
        /// Where the other parts, on which the copies are joined, were seen from the one that the pattern goes by.
        pub seats: BTreeMap<u32, [f64; 7]> = BTreeMap::new(),
        /// The same line in the world, for when its component is gone.
        pub was: Vec<[f64; 6]> = vec![],
    }
}
impl Many {
    pub fn copy(&self, no: u32) -> Option<&Made> { self.made.iter().find(|m| m.no == no) }
    /// The copies of the original, and which place each has.
    pub fn copies(&self) -> impl Iterator<Item = (u32, CompId)> { self.made.iter().flat_map(|m| self.of.iter().filter_map(|c| m.comps.get(c)).filter(|c| **c > 0).map(|c| (m.no, CompId::new(*c)))) }
    /// All places of the pattern but the first, with how each is moved from there in the component that the pattern goes by.
    pub fn places(&self) -> Vec<(u32, Transform)> {
        let line = |a: &Axis| vec(a.z).normalized().unwrap_or(Vec3::Z);
        match &self.way {
            Way::Rows(r) => (0..r.m.max(1)).flat_map(|j| (0..r.n.max(1)).map(move |i| (i, j))).filter(|p| *p != (0, 0)).take(MOST).map(|(i, j)| (i | j << 16, Transform::translation(line(&r.a) * (r.gap * f64::from(i)) + line(&r.b) * (r.gap2 * f64::from(j))))).collect(),
            Way::Ring(r) => {
                let n = r.n.clamp(1, MOST as u32);
                let whole = (r.angle.abs() - 360.0).abs() < 1e-9;
                let one = if whole { r.angle / f64::from(n) } else { r.angle / f64::from((n - 1).max(1)) };
                (1..n).filter_map(|i| Transform::rotation(vec(r.a.at), line(&r.a), (one * f64::from(i)).to_radians()).map(|t| (i, t))).collect()
            }
            Way::Holes(h) => h.at.iter().take(MOST).map(|(k, to)| (*k, between(&h.a, to))).collect(),
            Way::Glass(g) => Transform::mirror(vec(g.a.at), line(&g.a)).map(|t| (1, t)).into_iter().collect(),
        }
    }
}
/// Along both holes, turned no more than it takes.
fn between(a: &Axis, b: &Axis) -> Transform {
    let (u, v) = (vec(a.z).normalized().unwrap_or(Vec3::Z), vec(b.z).normalized().unwrap_or(Vec3::Z));
    let turn = u.cross(v);
    let t = if turn.norm() > 1e-9 { Transform::rotation(vec(a.at), turn, turn.norm().atan2(u.dot(v))) } else if u.dot(v) < 0.0 { u.any_perp().and_then(|k| Transform::rotation(vec(a.at), k, std::f64::consts::PI)) } else { None };
    t.unwrap_or(Transform::IDENTITY).then(&Transform::translation(vec(b.at) - vec(a.at)))
}
pub fn vec(p: [f64; 3]) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }
pub fn three(v: Vec3) -> [f64; 3] { [v.x, v.y, v.z] }
fn seven(p: &Place) -> [f64; 7] { let q = p.turn; [q[0], q[1], q[2], q[3], p.at.x, p.at.y, p.at.z] }
fn placed(v: &[f64; 7]) -> Place { Place { turn: [v[0], v[1], v[2], v[3]], at: Vec3::new(v[4], v[5], v[6]) } }
/// Mirrored parts are mirrored left to right, at their own middle plane.
pub fn flipped() -> Transform { Transform::mirror(Vec3::ZERO, Vec3::X).unwrap_or(Transform::IDENTITY) }
impl Same { pub fn at(&self) -> Transform { Transform::mirror(vec(self.at), vec(self.z)).unwrap_or_else(flipped) } }

/// A joint seen in a mirror: turns go the other way, shifts stay. For each number of the joint whether it changes its sign.
fn turned(k: &Kind) -> [f64; 3] { match k { Kind::Rigid | Kind::Sliding => [1.0; 3], Kind::Turning => [-1.0, 1.0, 1.0], /* a screw stays a right-hand one */ Kind::Screw { .. } => [1.0; 3], Kind::Cylinder | Kind::Slot => [1.0, -1.0, 1.0], Kind::Flat => [1.0, -1.0, -1.0], Kind::Ball => [-1.0, 1.0, -1.0] } }

impl Assembly {
    pub fn many(&self, id: u32) -> Option<&Many> { self.manys.iter().find(|m| m.id == id) }
    pub fn many_mut(&mut self, id: u32) -> Option<&mut Many> { self.manys.iter_mut().find(|m| m.id == id) }
    /// The pattern that this component is a copy in, by its number, with its place there and what it is a copy of.
    pub fn copy_of(&self, c: CompId) -> Option<(u32, u32, CompId)> { self.manys.iter().rev().find_map(|m| m.made.iter().find_map(|k| k.comps.iter().find(|p| *p.1 == c.number()).map(|p| (m.id, k.no, CompId::new(*p.0))))) }
    /// The same for a joint: the pattern and the joint it does everything after.
    pub fn joint_of(&self, j: JointId) -> Option<(u32, JointId)> { self.manys.iter().rev().find_map(|m| m.made.iter().find_map(|k| k.joints.iter().find(|p| *p.1 == j.number()).map(|p| (m.id, JointId::new(*p.0))))) }
    /// The same for a motion link.
    pub fn link_from(&self, l: LinkId) -> Option<(u32, LinkId)> { self.manys.iter().rev().find_map(|m| m.made.iter().find_map(|k| k.links.iter().find(|p| *p.1 == l.number()).map(|p| (m.id, LinkId::new(*p.0))))) }
    /// The pattern whose copies this joint only holds in their places.
    pub fn holds_of(&self, j: JointId) -> Option<u32> { self.manys.iter().find(|m| m.made.iter().any(|k| k.holds.values().any(|h| *h == j.number()))).map(|m| m.id) }
    /// The patterns that repeat this component.
    pub fn repeats(&self, c: CompId) -> impl Iterator<Item = &Many> { self.manys.iter().filter(move |m| m.of.contains(&c.number())) }

    /// A new pattern of these components. The copies are there when [`Assembly::follow`] was called.
    pub fn repeat(&mut self, of: &[CompId], way: Way) -> u32 {
        let id = self.manys.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        let of = self.heads(of);
        let name = self.many_name(&of, &way);
        self.manys.push(Many { id, name, way, of: of.iter().map(|c| c.number()).collect(), ..Many::default() });
        id
    }
    /// What lies in another one of them comes along with it, so it does not count by itself.
    pub fn heads(&self, of: &[CompId]) -> Vec<CompId> { of.iter().filter(|c| !of.iter().any(|o| o != *c && self.mech.is_in(**c, *o))).copied().collect() }
    /// What a pattern is called until somebody gives it a name.
    pub fn many_name(&self, of: &[CompId], way: &Way) -> String {
        let base = match way { Way::Rows(_) => "Row", Way::Ring(_) => "Circle", Way::Holes(_) => "Holes", Way::Glass(_) => "Mirror" };
        let what = match of { [c] => self.mech.component(*c).map(|c| format!(" of {}", c.name)).unwrap_or_default(), _ => String::new() };
        (1..).map(|i| if i == 1 { format!("{base}{what}") } else { format!("{base}{what} ({i})") }).find(|n| !self.manys.iter().any(|m| m.name == *n)).unwrap_or_default()
    }
    /// The component that these are joined to: a pattern of them goes with it. The world if they stand there. If nothing holds them, the first of them.
    pub fn stands_on(&self, of: &[CompId]) -> CompId { self.stands(of, &self.holding(), &HashSet::new()) }
    /// Joints that only hold copies to their originals.
    fn holding(&self) -> HashSet<u32> { self.manys.iter().flat_map(|m| &m.made).flat_map(|k| k.holds.values().copied()).collect() }
    fn stands(&self, of: &[CompId], skip: &HashSet<u32>, not: &HashSet<u32>) -> CompId {
        let own = |c: CompId| of.iter().any(|o| self.mech.is_in(c, *o));
        let joined = self.mech.joints().iter().filter(|j| j.on && !skip.contains(&j.id.number())).find_map(|j| match (own(j.a.on), own(j.b.on)) { (true, false) => Some(j.b.on), (false, true) => Some(j.a.on), _ => None }.filter(|c| !not.contains(&c.number())));
        joined.unwrap_or_else(|| {
            for c in of { let mut at = self.mech.component(*c); while let Some(q) = at { if q.ground && q.holder.is_none() { return CompId::GROUND; } at = q.holder.and_then(|h| self.mech.component(h)); } }
            of.first().copied().unwrap_or(CompId::GROUND)
        })
    }
    /// The pattern goes. Its copies too, or they stay as components of their own.
    pub fn end_many(&mut self, id: u32, keep: bool) {
        let Some(i) = self.manys.iter().position(|m| m.id == id) else { return };
        let m = self.manys.remove(i);
        for k in &m.made { self.untie(k); }
        if !keep { for (_, c) in m.copies().collect::<Vec<_>>() { self.mech.remove(c); } }
        self.sweep();
    }
    /// Takes away what only the pattern needed: what holds the copies, and what lets them go in step.
    fn untie(&mut self, k: &Made) { for l in k.steps.values() { self.mech.remove_link(LinkId::new(*l)); } for j in k.holds.values() { self.mech.remove_joint(JointId::new(*j)); } }
    /// A copy becomes a component of its own, and its place in the pattern stays empty.
    pub fn let_go(&mut self, c: CompId) {
        let Some((id, no, _)) = self.copy_of(c) else { return };
        let Some(m) = self.many_mut(id) else { return };
        let Some(i) = m.made.iter().position(|k| k.no == no) else { return };
        let k = m.made.remove(i);
        if !m.out.contains(&no) { m.out.push(no); m.out.sort_unstable(); }
        self.untie(&k);
    }
    /// How each place of a pattern is moved from where the original stands now, in the world, those that are left out too.
    pub fn moves(&self, m: &Many) -> Vec<(u32, Transform)> {
        let frame = self.mech.world(CompId::new(m.way.axis().on)).transform();
        let level = if let (Way::Ring(r), Some(c)) = (&m.way, m.of.first()) { r.level.map(|p| self.mech.world(CompId::new(*c)).point(vec(p))) } else { None };
        m.places().into_iter().map(|(no, t)| { let t = frame.inverse().then(&t).then(&frame); (no, level.map_or(t, |p| Transform::translation(t.point(p) - p))) }).collect()
    }
    /// What this component is a copy of in the end, or itself.
    pub fn source(&self, c: CompId) -> CompId { let mut c = c; for _ in 0..64 { match self.copy_of(c) { Some(q) => c = q.2, None => break } } c }
    /// These and all their copies, and the copies of those.
    pub fn with_copies(&self, of: &[CompId]) -> Vec<CompId> {
        let mut all: BTreeSet<u32> = of.iter().map(|c| c.number()).collect();
        loop {
            let more: Vec<u32> = self.manys.iter().flat_map(|m| &m.made).flat_map(|k| &k.comps).filter(|(s, c)| **c > 0 && all.contains(s) && !all.contains(c)).map(|q| *q.1).collect();
            if more.is_empty() { return all.into_iter().map(CompId::new).collect(); }
            all.extend(more);
        }
    }
    /// Leaves a place empty, or fills it again.
    pub fn leave_out(&mut self, id: u32, no: u32) { if let Some(m) = self.many_mut(id) { if let Some(i) = m.out.iter().position(|o| *o == no) { m.out.remove(i); } else { m.out.push(no); m.out.sort_unstable(); } } }
    /// Remembers where the lines of all patterns are, before something that they belong to may go.
    pub(crate) fn mark(&mut self) {
        let mut all = std::mem::take(&mut self.manys);
        for m in &mut all { if !m.was.is_empty() { m.was = m.way.lines().into_iter().map(|x| six(x.world(self))).collect(); } }
        self.manys = all;
    }

    /// Brings all copies after their originals: as many as there should be, with the same joints, where they belong. Whether anything was
    /// changed, and then [`app_joint::Assembly::solve`] has to be called.
    pub fn follow(&mut self) -> bool {
        if self.manys.is_empty() { return false; }
        let was = self.mech.clone();
        let holds = self.holding();
        let mut all = std::mem::take(&mut self.manys);
        all.retain_mut(|m| self.bring(m, &holds));
        self.manys = all;
        self.sweep();
        self.mech != was
    }

    /// `false`: there is nothing left that it repeats, and what were its copies stays.
    fn bring(&mut self, m: &mut Many, holds: &HashSet<u32>) -> bool {
        m.of.retain(|c| self.there(*c));
        if m.of.is_empty() { for k in &m.made { self.untie(k); } return false; }
        let of: Vec<CompId> = m.of.iter().map(|c| CompId::new(*c)).collect();
        // all that is repeated, who holds others before what it holds
        let mut all: Vec<CompId> = vec![];
        let mut kids: BTreeMap<CompId, Vec<CompId>> = BTreeMap::new();
        for c in self.mech.components() { if let Some(h) = c.holder { kids.entry(h).or_default().push(c.id); } }
        let mut left: Vec<CompId> = of.iter().rev().copied().collect();
        while let Some(c) = left.pop() { all.push(c); left.extend(kids.get(&c).into_iter().flatten().rev()); }
        let own: HashSet<CompId> = all.iter().copied().collect();
        let mine: HashSet<u32> = m.made.iter().flat_map(|k| k.comps.values().copied()).filter(|c| *c > 0).collect();
        // which joints come along, and to what outside of it. What holds a copy of another pattern to its original does so only between things that are all copied
        let joints: Vec<Joint> = self.mech.joints().iter().filter(|j| {
            let (a, b) = (own.contains(&j.a.on), own.contains(&j.b.on));
            (a || b) && ![j.a.on, j.b.on].iter().any(|c| mine.contains(&c.number())) && (a && b || !holds.contains(&j.id.number()))
        }).cloned().collect();

        // the line it goes by: seen from what holds the originals, so that it goes with it
        let on = self.stands(&of, holds, &mine);
        let was = std::mem::take(&mut m.was);
        for (i, x) in m.way.lines().into_iter().enumerate() {
            // its component is gone, but where it was is known
            if x.on != 0 && !self.there(x.on) { let w = was.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 0.0, 0.0, 1.0]); *x = Axis { at: [w[0], w[1], w[2]], z: [w[3], w[4], w[5]], say: x.say.clone(), ..Axis::default() }; }
            if x.of != 0 && !self.there(x.of) { (x.of, x.grip, x.seat) = (0, None, None); }
            if x.on != on.number() { *x = std::mem::take(x).seen(self, on); }
        }
        m.was = m.way.lines().into_iter().map(|x| six(x.world(self))).collect();
        let frame = self.mech.world(on).transform();
        let back = frame.inverse();

        // a copy that somebody deleted is one that is left out
        for k in &mut m.made {
            for v in k.comps.values_mut() { if *v > 0 && !self.there(*v) { *v = 0; } }
            for v in k.joints.values_mut() { if *v > 0 && self.mech.joint(JointId::new(*v)).is_none() { *v = 0; } }
            if m.of.iter().all(|c| k.comps.get(c) == Some(&0)) && !m.out.contains(&k.no) { m.out.push(k.no); }
        }
        m.out.sort_unstable();
        let mut places = m.places();
        places.retain(|p| m.out.binary_search(&p.0).is_err());
        let stay: HashSet<u32> = places.iter().map(|p| p.0).collect();
        let mut made: BTreeMap<u32, Made> = BTreeMap::new();
        for k in std::mem::take(&mut m.made) {
            if stay.contains(&k.no) { made.insert(k.no, k); } else { for c in k.comps.values().filter(|c| **c > 0) { self.mech.remove(CompId::new(*c)); } }
        }

        // seen from the line, what the copies are joined to may move. Its place counts as it was at first, unless both are one piece.
        let others: BTreeSet<CompId> = joints.iter().flat_map(|j| [j.a.on, j.b.on]).filter(|c| !own.contains(c) && *c != on).collect();
        m.seats.retain(|c, _| others.contains(&CompId::new(*c)));
        if !others.is_empty() {
            let (firm, home) = (self.firm_with(on), self.mech.world(on).inverse());
            for c in others { if firm.contains(&c) || !m.seats.contains_key(&c.number()) { m.seats.insert(c.number(), seven(&self.mech.world(c).then(&home))); } }
        }

        // originals that nothing holds: their copies are held by them
        // One that falls while the assembly runs holds nothing, and its copies fall too
        let falls: HashSet<u32> = self.runs.loose.iter().copied().collect();
        let loose: Vec<CompId> = self.loose_of(&of, &joints).into_iter().filter(|c| !falls.contains(&c.number())).collect();
        let glass = matches!(m.way, Way::Glass(_));
        let same: BTreeMap<u32, Same> = if let Way::Glass(g) = &m.way { g.same.clone() } else { BTreeMap::new() };
        let over = |c: CompId| if glass { Some(same.get(&c.number()).map_or_else(flipped, Same::at)) } else { None };
        let over_or = |c: CompId| over(c).unwrap_or(Transform::IDENTITY);
        let level = if let Way::Ring(r) = &m.way { r.level.map(|p| self.mech.world(of[0]).point(vec(p))) } else { None };
        let mut names: Option<Names> = None;
        // one that stands by its joints keeps the numbers they have, all others go back to where the pattern has them
        let own_way = !m.step && joints.iter().any(|j| j.on && j.kind.free() > 0);
        let worlds: BTreeMap<CompId, Transform> = all.iter().map(|c| (*c, self.mech.world(*c).transform())).collect();
        for (no, inner) in places {
            let mut k = made.remove(&no).unwrap_or(Made { no, ..Made::default() });
            let mut t = back.then(&inner).then(&frame);
            if let Some(p) = level { t = Transform::translation(t.point(p) - p); }
            // how far this place itself has moved since the last time
            let Some(by) = Place::from_transform(&if glass { flipped().then(&t) } else { t }) else { continue };
            let went = k.by.as_ref().map(|b| placed(b).transform().then(&frame).inverse().then(&by.transform())).filter(|w| !still(w));
            for (s, copy) in std::mem::take(&mut k.comps) { if own.contains(&CompId::new(s)) { k.comps.insert(s, copy); } else if copy > 0 { self.mech.remove(CompId::new(copy)); } }
            for c in &all {
                let Some(old) = self.mech.component(*c).cloned() else { continue };
                let head = of.contains(c);
                let holder = if head { old.holder } else { match old.holder.and_then(|h| k.comps.get(&h.number())) { Some(h) if *h > 0 => Some(CompId::new(*h)), _ => { k.comps.insert(c.number(), 0); continue; } } };
                let mut like = self.comp(*c);
                if glass && !same.contains_key(&c.number()) && like.of != Of::Group { like.flip = !like.flip; }
                let (new, fresh) = match k.comps.get(&c.number()) {
                    Some(0) => continue,
                    Some(n) => { let q = self.comps.entry(*n).or_default(); (q.of, q.row, q.setup, q.only, q.flip) = (like.of, like.row, like.setup, like.only, like.flip); (CompId::new(*n), false) }
                    None => {
                        let n = self.mech.part(names.get_or_insert_with(|| Names::new(self)).next(&old.name));
                        self.comps.insert(n.number(), like);
                        k.comps.insert(c.number(), n.number());
                        (n, true)
                    }
                };
                let Some(is) = self.mech.component(new).cloned() else { continue };
                if is.holder != holder { self.mech.nest(new, holder).ok(); }
                if is.hollow != old.hollow { self.mech.set_hollow(new, old.hollow).ok(); }
                if is.flexible != old.flexible { self.mech.set_flexible(new, old.flexible).ok(); }
                if is.ground != old.ground { self.mech.set_ground(new, old.ground).ok(); }
                let to = over_or(*c).then(&worlds[c]).then(&t);
                // inside of something it stands there as the original does in its own
                let to = if let (false, Some(h), Some(oh)) = (head, holder, old.holder) {
                    if own_way && !fresh && self.mech.component(oh).is_some_and(|h| h.flexible) { None } else { Some(to.then(&over_or(oh).then(&worlds[&oh]).then(&t).inverse()).then(&self.mech.world(h).transform())) }
                } else if fresh || !own_way || old.ground || loose.contains(c) { Some(to) } else { went.as_ref().map(|w| self.mech.world(new).transform().then(w)) };
                if let Some(p) = to.and_then(|t| Place::from_transform(&t)) && !near(&p, &self.mech.world(new)) { self.mech.set_world(new, p).ok(); }
            }
            self.bring_joints(m, &mut k, &joints, &own, &t, &frame, &over);
            // held by the original
            for (c, j) in std::mem::take(&mut k.holds) { if loose.contains(&CompId::new(c)) && self.mech.joint(JointId::new(j)).is_some() { k.holds.insert(c, j); } else { self.mech.remove_joint(JointId::new(j)); } }
            for c in &loose {
                let Some(new) = k.comps.get(&c.number()).filter(|n| **n > 0).map(|n| CompId::new(*n)) else { continue };
                let Some(f) = self.mech.world(new).then(&self.mech.world(*c).inverse()).frame() else { continue };
                let (a, b) = (Connector::from_frame(*c, &f), Connector::new(new, Vec3::ZERO, Vec3::Z, Vec3::X));
                match k.holds.get(&c.number()).map(|j| JointId::new(*j)) {
                    Some(j) => if self.mech.joint(j).is_some_and(|q| !alike(&q.a, &a)) { self.mech.edit(j, |q| q.a = a).ok(); },
                    None => if let Ok(j) = self.mech.tie(Kind::Rigid.between(a, b).name(format!("Held by {}", m.name)).flip(false).start(0.0)) { k.holds.insert(c.number(), j.number()); },
                }
            }
            k.by = Some(seven(&by.then(&self.mech.world(on).inverse())));
            made.insert(no, k);
        }
        m.made = made.into_values().collect();
        for (c, n) in m.made.iter().flat_map(|k| &k.comps).filter(|q| *q.1 > 0) {
            let at = self.runs.loose.iter().position(|l| l == n);
            match (falls.contains(c), at) { (true, None) => self.runs.loose.push(*n), (false, Some(i)) => { self.runs.loose.remove(i); } _ => {} }
        }
        true
    }
    fn there(&self, c: u32) -> bool { self.mech.component(CompId::new(c)).is_some() }

    /// The joints and links of one copy, which was moved by `t`.
    #[allow(clippy::too_many_arguments)]
    fn bring_joints(&mut self, m: &Many, k: &mut Made, joints: &[Joint], own: &HashSet<CompId>, t: &Transform, frame: &Transform, over: &dyn Fn(CompId) -> Option<Transform>) {
        let glass = matches!(m.way, Way::Glass(_));
        let signs = |j: &Joint| if glass { turned(&j.kind) } else { [1.0; 3] };
        let live: BTreeMap<u32, &Joint> = joints.iter().map(|j| (j.id.number(), j)).collect();
        for (s, copy) in std::mem::take(&mut k.joints) { if live.contains_key(&s) { k.joints.insert(s, copy); } else if copy > 0 { self.mech.remove_joint(JointId::new(copy)); } }
        for j in joints {
            let id = j.id.number();
            let done = k.joints.get(&id).copied();
            if done == Some(0) { continue; }
            let side = |c: &Connector| -> Option<Connector> {
                let (on, map) = if own.contains(&c.on) { (CompId::new(*k.comps.get(&c.on.number()).filter(|n| **n > 0)?), over(c.on)) } else {
                    // moved like the copy, but seen from the part that both are joined to
                    let stood = match m.seats.get(&c.on.number()) { Some(s) => placed(s).transform().then(frame), None => self.mech.world(c.on).transform() };
                    (c.on, Some(stood.then(t).then(&stood.inverse())))
                };
                // in a mirror two axes are seen as they are, and the third one follows from them
                Some(map.map_or(Connector { on, ..*c }, |q| Connector { on, at: q.point(c.at), z: q.direction(c.z), x: q.direction(c.x), from: c.from }))
            };
            let (Some(a), Some(b)) = (side(&j.a), side(&j.b)) else { if let Some(n) = done { self.mech.remove_joint(JointId::new(n)); k.joints.remove(&id); } continue };
            let sign = signs(j);
            let start = if glass { -j.start } else { j.start };
            let ends = |i: usize| { let v = &j.values()[i]; if sign[i] < 0.0 { (v.hi.map(|h| -h), v.lo.map(|l| -l)) } else { (v.lo, v.hi) } };
            if let Some(n) = done {
                let n = JointId::new(n);
                let Some(q) = self.mech.joint(n) else { continue };
                if q.kind == j.kind && alike(&q.a, &a) && alike(&q.b, &b) && q.flip == j.flip && (q.offset, q.start, q.on) == (j.offset, start, j.on) && (0..j.kind.free()).all(|i| (q.values()[i].lo, q.values()[i].hi) == ends(i)) { continue; }
                self.mech.edit(n, |q| { (q.kind, q.a, q.b, q.flip, q.offset, q.start, q.on) = (j.kind, a, b, j.flip, j.offset, start, j.on); }).ok();
                for i in 0..j.kind.free() { let (lo, hi) = ends(i); self.mech.set_limits(n.val(i as u8), lo, hi).ok(); }
            } else {
                let mut ask = j.kind.between(a, b).name(self.free_joint(plain_name(&j.name))).flip(j.flip).offset(j.offset).start(start);
                for (i, v) in j.values().iter().enumerate() { let (lo, hi) = ends(i); ask.values[i] = app_joint::Value { now: v.now * sign[i], lo, hi, rest: v.rest.map(|r| r * sign[i]), drive: v.drive.filter(|_| !m.step).map(|d| d * sign[i]) }; }
                let Ok(n) = self.mech.tie(ask) else { continue };
                if !j.on { self.mech.set_on(n, false).ok(); }
                k.joints.insert(id, n.number());
                // in poses it stands as the original does
                for p in &mut self.poses { for i in 0..j.kind.free() as u32 { if let Some(v) = p.at.get(&(id, i)).copied() { p.at.insert((n.number(), i), v * sign[i as usize]); } } }
            }
        }
        // a new one may overlap what the original may
        if k.by.is_none() {
            let copies: HashSet<u32> = m.made.iter().flat_map(|k| k.comps.values().copied()).chain(k.comps.values().copied()).collect();
            let at = |c: u32| if own.contains(&CompId::new(c)) { k.comps.get(&c).copied().filter(|c| *c > 0) } else { Some(c).filter(|c| !copies.contains(c)) };
            let more: Vec<(u32, u32)> = self.meant.iter().filter(|p| own.contains(&CompId::new(p.0)) || own.contains(&CompId::new(p.1))).filter_map(|p| Some((at(p.0)?, at(p.1)?))).collect();
            for (a, b) in more { self.meant.insert(if self.meant.contains(&(b, a)) { (b, a) } else { (a, b) }); }
        }
        // gears and belts between them, or from something outside
        if m.step { for l in std::mem::take(&mut k.links).into_values() { self.mech.remove_link(LinkId::new(l)); } } else {
            let val = |v: Val| -> Option<(Val, f64)> { match k.joints.get(&v.joint.number()) { Some(0) => None, Some(n) => Some((JointId::new(*n).val(v.k), signs(live[&v.joint.number()])[v.k as usize])), None => if live.contains_key(&v.joint.number()) { None } else { Some((v, 1.0)) } } };
            let copied: HashSet<u32> = m.made.iter().chain([&*k]).flat_map(|k| k.joints.values().copied()).collect();
            let links: Vec<Link> = self.mech.links().iter().filter(|l| l.vals().any(|v| live.contains_key(&v.joint.number())) && !l.vals().any(|v| copied.contains(&v.joint.number()))).cloned().collect();
            for (s, l) in std::mem::take(&mut k.links) { if links.iter().any(|q| q.id.number() == s) && self.mech.link_of(LinkId::new(l)).is_some() { k.links.insert(s, l); } else { self.mech.remove_link(LinkId::new(l)); } }
            for l in links {
                let (Some((from, p)), Some((to, q))) = (val(l.from), val(l.to)) else { continue };
                let Some(with) = l.with.iter().map(|(v, r)| val(*v).map(|(v, s)| (v, r * s * q))).collect::<Option<Vec<_>>>() else { continue };
                let ratio = l.ratio * p * q;
                // what follows the original already cannot follow a copy as well, but the copy can follow it
                let ask = if to == l.to && from != l.from {
                    if ratio == 0.0 { continue; }
                    let how = match l.how { How::Gears { a, b, teeth, inside } => How::Gears { a: b, b: a, teeth, inside }, How::Belt { a, b, teeth, crossed } => How::Belt { a: b, b: a, teeth, crossed }, How::Cam(_) => continue, _ => How::Plain };
                    Couple { how, with: with.into_iter().map(|(v, r)| (v, -r / ratio)).collect(), ..Couple::new(to, from, 1.0 / ratio) }
                } else if let How::Cam(law) = &l.how {
                    // a follower that stands further round the same cam is lifted as much later
                    let by = if from == l.from { self.further_round(&l, t) } else { 0.0 };
                    let n = law.values().len();
                    let Some(law) = (if (by, p, q) == (0.0, 1.0, 1.0) { Some(law.clone()) } else { Law::new((0..n).map(|i| q * law.look(p * (i as f64 * 360.0 / n as f64 - by)).0).collect()) }) else { continue };
                    Couple { with, offset: Some(l.offset * q), ..Couple::cam(from, to, law) }
                } else { Couple { how: l.how.clone(), with, ..Couple::new(from, to, ratio) } }.name(l.name.clone());
                if let Some(n) = k.links.get(&l.id.number()).and_then(|n| self.mech.link_of(LinkId::new(*n))) { if (n.from, n.to, n.on) == (ask.from, ask.to, l.on) && same_link(n, &ask) { continue; } let id = n.id; self.mech.remove_link(id); self.drives.remove(&id.number()); }
                let Ok(n) = self.mech.couple(ask) else { k.links.remove(&l.id.number()); continue };
                if !l.on { self.mech.set_link_on(n, false).ok(); } else if matches!(l.how, How::Cam(_)) { self.mech.follow(n); }
                k.links.insert(l.id.number(), n.number());
                // its numbers are those of the original, so nobody counts them again
                if let Some(d) = self.drives.get(&l.id.number()).cloned() {
                    let at = |c: u32| k.comps.get(&c).copied().filter(|c| *c > 0).unwrap_or(c);
                    let (a, b) = (at(d.a), at(d.b));
                    self.drives.insert(n.number(), if from == l.from || to != l.to { Drive { a, b, own: true, ..d } } else { Drive { a: b, b: a, own: true, da: d.db, db: d.da } });
                }
            }
        }
        // in step
        for (s, l) in std::mem::take(&mut k.steps) { if m.step && self.mech.link_of(LinkId::new(l)).is_some() { k.steps.insert(s, l); } else { self.mech.remove_link(LinkId::new(l)); } }
        if m.step {
            for j in joints.iter().filter(|j| j.on) {
                let Some(n) = k.joints.get(&j.id.number()).filter(|n| **n > 0).map(|n| JointId::new(*n)) else { continue };
                for i in 0..j.kind.free() {
                    let key = (j.id.number(), i as u32);
                    if k.steps.contains_key(&key) { continue; }
                    self.mech.set_drive(n.val(i as u8), None).ok();
                    if let Ok(l) = self.mech.link(j.id.val(i as u8), n.val(i as u8), signs(j)[i], Some(0.0)) { self.mech.name_link(l, say!("{}, in step", m.name)).ok(); k.steps.insert(key, l.number()); }
                }
            }
        }
    }

    /// By which angle a copy of what a cam leads stands further round that cam, in the way its joint counts.
    fn further_round(&self, l: &Link, t: &Transform) -> f64 {
        let (Some(cam), Some(led)) = (self.mech.joint(l.from.joint), self.mech.joint(l.to.joint)) else { return 0.0 };
        let world = |c: &Connector| { let w = self.mech.world(c.on).transform(); (w.point(c.at), w.direction(c.z)) };
        let (o, z) = world(&cam.a);
        let Some(z) = z.normalized() else { return 0.0 };
        let flat = |v: Vec3| v - z * v.dot(z);
        // numbers count how the second one goes: where the cam is the first one, it turns the other way
        let own = match self.drives.get(&l.id.number()) { Some(d) => cam.a.on.number() == d.a, None => self.mech.component(cam.b.on).is_none_or(|c| c.ground) };
        let (at, along) = world(&led.a);
        let mut ways = vec![(flat(at - o), flat(t.point(at) - o))];
        if led.kind.values().get(l.to.k as usize).is_some_and(|u| u.0 == Unit::Mm) { ways.insert(0, (flat(along), flat(t.direction(along)))); }
        let Some((d, e)) = ways.into_iter().find(|w| w.0.norm() > 1e-6 && w.1.norm() > 1e-6) else { return 0.0 };
        let by = z.dot(d.cross(e)).atan2(d.dot(e)).to_degrees();
        if by.abs() < 1e-9 { 0.0 } else if own { -by } else { by }
    }

    /// What cannot move against this component, going by joints that hold everything and by groups that move as one piece.
    fn firm_with(&self, c: CompId) -> HashSet<CompId> {
        let mut near: BTreeMap<CompId, Vec<CompId>> = BTreeMap::new();
        let mut tie = |a: CompId, b: CompId| { near.entry(a).or_default().push(b); near.entry(b).or_default().push(a); };
        for j in self.mech.joints().iter().filter(|j| j.on && j.kind.free() == 0) { tie(j.a.on, j.b.on); }
        for q in self.mech.components() { match q.holder { None => if q.ground { tie(CompId::GROUND, q.id) }, Some(h) => if q.ground || self.mech.component(h).is_some_and(|h| !h.flexible) { tie(h, q.id) } } }
        let (mut out, mut left) = (HashSet::from([c]), vec![c]);
        while let Some(c) = left.pop() { for n in near.get(&c).into_iter().flatten() { if out.insert(*n) { left.push(*n); } } }
        out
    }
    /// Of what is repeated, one of each bunch that nothing outside holds and that does not stand on the ground.
    fn loose_of(&self, of: &[CompId], joints: &[Joint]) -> Vec<CompId> {
        let root = |c: CompId| of.iter().position(|o| self.mech.is_in(c, *o));
        let mut bunch: Vec<usize> = (0..of.len()).collect();
        let mut held: Vec<bool> = of.iter().map(|c| self.mech.component(*c).is_none_or(|c| c.ground || c.holder.and_then(|h| self.mech.component(h)).is_some_and(|h| !h.flexible))).collect();
        for j in joints.iter().filter(|j| j.on) {
            match (root(j.a.on), root(j.b.on)) {
                (Some(a), Some(b)) => { let (a, b) = (bunch[a], bunch[b]); for q in &mut bunch { if *q == b { *q = a; } } }
                (Some(a), None) | (None, Some(a)) => held[a] = true,
                _ => {}
            }
        }
        (0..of.len()).filter(|i| !bunch[..*i].contains(&bunch[*i]) && !(0..of.len()).any(|k| bunch[k] == bunch[*i] && held[k])).map(|i| of[i]).collect()
    }
}
fn six((p, z): (Vec3, Vec3)) -> [f64; 6] { [p.x, p.y, p.z, z.x, z.y, z.z] }

/// Names for many new components at once, without looking through all others for each.
struct Names { taken: HashSet<String>, next: BTreeMap<String, u32> }
impl Names {
    fn new(a: &Assembly) -> Self { Self { taken: a.mech.components().iter().map(|c| c.name.clone()).collect(), next: BTreeMap::new() } }
    fn next(&mut self, name: &str) -> String {
        let plain = plain_name(name);
        let base = if self.taken.contains(plain) { plain } else { name }.to_string();
        let i = self.next.entry(base.clone()).or_insert(2);
        let n = loop { let n = format!("{base} {i}"); *i += 1; if self.taken.insert(n.clone()) { break n; } };
        n
    }
}
fn near(a: &Place, b: &Place) -> bool { a.at.dist(b.at) < 1e-10 && a.angle_to(b) < 1e-9 }
fn still(t: &Transform) -> bool { t.point(Vec3::ZERO).norm() < 1e-9 && [Vec3::X, Vec3::Y, Vec3::Z].iter().all(|v| t.direction(*v).dist(*v) < 1e-11) }
/// Whether a link says already what is asked for. Where it began counts only for a cam: the others stay as they stood.
fn same_link(l: &Link, c: &Couple) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let how = match (&l.how, &c.how) { (How::Cam(a), How::Cam(b)) => near(l.offset, c.offset.unwrap_or(l.offset)) && a.values().len() == b.values().len() && a.values().iter().zip(b.values()).all(|(a, b)| near(*a, *b)), (a, b) => a == b };
    how && near(l.ratio, c.ratio) && l.name == c.name && l.with.len() == c.with.len() && l.with.iter().zip(&c.with).all(|(a, b)| a.0 == b.0 && near(a.1, b.1))
}
fn alike(a: &Connector, b: &Connector) -> bool { a.on == b.on && a.at.dist(b.at) < 1e-9 && a.z.dist(b.z) < 1e-9 && a.x.dist(b.x) < 1e-9 }


#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::Comp;
    use crate::{Project, What};

    fn part(n: u32) -> Comp { Comp { of: Of::Part(n), ..Comp::default() } }
    /// A plate on the ground and a wheel that turns on it, 20 to the right.
    fn wheel() -> (Assembly, CompId, CompId, JointId) {
        let mut a = Assembly::new("Cart");
        let plate = a.insert("Plate", part(1), Place::HOME);
        let wheel = a.insert("Wheel", part(2), Place::shift(20.0, 5.0, 3.0));
        let j = a.mech.tie(Kind::Turning.between(Connector::new(plate, Vec3::new(20.0, 5.0, 3.0), Vec3::Z, Vec3::X), Connector::new(wheel, Vec3::ZERO, Vec3::Z, Vec3::X)).name("Turning").limits(-30.0, 90.0)).unwrap();
        (a, plate, wheel, j)
    }
    fn row(n: u32, gap: f64) -> Way { Way::Rows(Rows { n, gap, ..Rows::default() }) }
    fn settle(a: &mut Assembly) { a.follow(); let s = a.mech.solve(); assert!(s.ok, "{s:?}"); assert!(!a.follow() || { a.mech.solve(); !a.follow() }, "it never comes to rest"); }
    fn at_no(a: &Assembly, id: u32, no: u32) -> CompId { at(a, id, no) }
    fn at(a: &Assembly, id: u32, no: u32) -> CompId { let m = a.many(id).unwrap(); CompId::new(m.copy(no).unwrap().comps[&m.of[0]]) }
    fn joint_at(a: &Assembly, id: u32, no: u32) -> JointId { JointId::new(*a.many(id).unwrap().copy(no).unwrap().joints.values().next().unwrap()) }
    fn stood(a: &Assembly, c: CompId, x: f64, y: f64, z: f64) { let p = a.mech.world(c).at; assert!(p.dist(Vec3::new(x, y, z)) < 1e-7, "{p:?}, not {x} {y} {z}"); }
    fn again(a: &Assembly) -> Assembly {
        let mut p = Project::new("p");
        p.add(What::Assembly(a.clone()));
        let t = p.write();
        assert!(t.starts_with("(cad-project 60 "), "{t}");
        let q = Project::read(&t).unwrap();
        assert_eq!(q, p);
        q.items[0].assembly().unwrap().clone()
    }

    #[test]
    fn wheels_in_a_row_turn_each_by_themselves() {
        let (mut a, _, w, j) = wheel();
        let id = a.repeat(&[w], row(4, 25.0));
        settle(&mut a);
        assert_eq!((a.mech.components().len(), a.mech.joints().len()), (5, 4));
        for i in 1..4 { stood(&a, at(&a, id, i), 20.0 + 25.0 * f64::from(i), 5.0, 3.0); }
        // one is turned, and only that one
        let two = joint_at(&a, id, 2);
        a.mech.drive(two, 40.0).unwrap();
        assert!((a.mech.joint(two).unwrap().now() - 40.0).abs() < 1e-7 && a.mech.joint(j).unwrap().now().abs() < 1e-9);
        assert_eq!((a.mech.joint(two).unwrap().values()[0].lo, a.mech.joint(two).unwrap().values()[0].hi), (Some(-30.0), Some(90.0)));
        // the parts list counts them all
        assert_eq!(a.parts(&[]).iter().map(|l| (l.of, l.count)).collect::<Vec<_>>(), [(1, 1), (2, 4)]);
        assert_eq!(a.mech.component(at(&a, id, 1)).unwrap().name, "Wheel 2");
        again(&a);
    }

    #[test]
    fn another_number_keeps_what_hangs_on_the_others() {
        let (mut a, _, w, _) = wheel();
        let id = a.repeat(&[w], row(3, 25.0));
        settle(&mut a);
        let (c2, j2) = (at(&a, id, 2), joint_at(&a, id, 2));
        a.mech.drive(j2, 40.0).unwrap();
        // somebody puts a flag on the third wheel
        let flag = a.insert("Flag", part(3), a.mech.world(c2));
        let own = a.mech.tie(Kind::Rigid.between(Connector::new(c2, Vec3::Z, Vec3::Z, Vec3::X), Connector::new(flag, Vec3::ZERO, Vec3::Z, Vec3::X))).unwrap();
        settle(&mut a);
        for n in [6, 3, 5] {
            let Way::Rows(r) = &mut a.many_mut(id).unwrap().way else { panic!() };
            r.n = n;
            settle(&mut a);
            assert_eq!(a.parts(&[]).iter().find(|l| l.of == 2).unwrap().count, n as usize);
            assert_eq!((at(&a, id, 2), joint_at(&a, id, 2)), (c2, j2));
            assert!((a.mech.joint(j2).unwrap().now() - 40.0).abs() < 1e-7 && a.mech.joint(own).is_some());
        }
        // further apart, turned as it was, and the flag comes along
        let Way::Rows(r) = &mut a.many_mut(id).unwrap().way else { panic!() };
        r.gap = -40.0;
        settle(&mut a);
        stood(&a, c2, -60.0, 5.0, 3.0);
        stood(&a, flag, -60.0, 5.0, 4.0);
        assert!((a.mech.joint(j2).unwrap().now() - 40.0).abs() < 1e-7);
        // shorter than where the flag is: its wheel goes, the flag stays
        let Way::Rows(r) = &mut a.many_mut(id).unwrap().way else { panic!() };
        r.n = 2;
        settle(&mut a);
        assert!(a.mech.component(c2).is_none() && a.mech.component(flag).is_some() && a.mech.joint(own).is_none());
        again(&a);
    }

    #[test]
    fn single_ones_are_left_out_and_come_back() {
        let (mut a, plate, w, _) = wheel();
        let id = a.repeat(&[w], Way::Ring(Ring { a: Axis::new(Vec3::ZERO, Vec3::Z), n: 6, ..Ring::default() }).clone());
        settle(&mut a);
        assert_eq!(a.manys[0].way.axis().on, plate.number(), "it goes with the plate");
        let three = at(&a, id, 3);
        stood(&a, three, -20.0, -5.0, 3.0);
        a.leave_out(id, 3);
        settle(&mut a);
        assert!(a.mech.component(three).is_none() && a.mech.joints().len() == 5);
        // whoever deletes one by hand means the same
        let four = at(&a, id, 4);
        a.remove(&[four]);
        settle(&mut a);
        assert_eq!(a.manys[0].out, [3, 4]);
        a.leave_out(id, 3);
        settle(&mut a);
        stood(&a, at(&a, id, 3), -20.0, -5.0, 3.0);
        assert_eq!(a.mech.joints().len(), 5);
        // taken out of the pattern it is a part of its own
        let five = at(&a, id, 5);
        a.let_go(five);
        settle(&mut a);
        assert!(a.copy_of(five).is_none() && a.mech.component(five).is_some() && a.mech.joints_of(five).count() == 1);
        assert_eq!(a.mech.components().len(), 6);
        again(&a);
        // without the pattern the others go, or stay
        let mut b = a.clone();
        a.end_many(id, false);
        assert_eq!(a.mech.components().len(), 3);
        b.end_many(id, true);
        assert_eq!((b.mech.components().len(), b.mech.joints().len()), (6, 5));
    }

    #[test]
    fn in_step_all_do_what_the_first_does() {
        let (mut a, _, w, j) = wheel();
        let id = a.repeat(&[w], row(4, 25.0));
        a.many_mut(id).unwrap().step = true;
        settle(&mut a);
        a.mech.drive(j, 50.0).unwrap();
        for i in 1..4 { assert!((a.mech.joint(joint_at(&a, id, i)).unwrap().now() - 50.0).abs() < 1e-6); }
        // and back to each by itself
        a.many_mut(id).unwrap().step = false;
        settle(&mut a);
        assert!(a.mech.links().is_empty());
        a.mech.drive(joint_at(&a, id, 1), 0.0).unwrap();
        assert!((a.mech.joint(j).unwrap().now() - 50.0).abs() < 1e-6);
    }

    #[test]
    fn the_whole_pattern_goes_with_what_it_stands_on() {
        let (mut a, plate, w, j) = wheel();
        let id = a.repeat(&[w], row(3, 25.0));
        settle(&mut a);
        a.mech.drive(joint_at(&a, id, 1), 30.0).unwrap();
        a.mech.set_place(plate, Place::turned(Vec3::ZERO, Vec3::Z, 90.0).unwrap()).unwrap();
        a.mech.solve();
        settle(&mut a);
        stood(&a, w, -5.0, 20.0, 3.0);
        stood(&a, at(&a, id, 2), -5.0, 70.0, 3.0);
        assert!((a.mech.joint(joint_at(&a, id, 1)).unwrap().now() - 30.0).abs() < 1e-7);
        // the hole of the first one is somewhere else now: the others follow by as much
        a.mech.edit(j, |j| j.a.at.y += 7.0).unwrap();
        settle(&mut a);
        stood(&a, at(&a, id, 2), -12.0, 70.0, 3.0);
    }

    #[test]
    fn loose_things_are_held_by_the_first_and_firm_ones_too() {
        let mut a = Assembly::new("Shelf");
        a.insert("Floor", part(1), Place::HOME);
        let c = a.insert("Book", part(2), Place::shift(1.0, 2.0, 3.0));
        let id = a.repeat(&[c], row(3, 10.0));
        settle(&mut a);
        assert_eq!(a.mech.joints().len(), 2, "each is held");
        a.mech.set_world(c, Place::shift(100.0, 0.0, 0.0)).unwrap();
        settle(&mut a);
        stood(&a, at(&a, id, 2), 120.0, 0.0, 0.0);
        settle(&mut a);
        stood(&a, at(&a, id, 2), 120.0, 0.0, 0.0);
        // now it is screwed down: nothing holds the copies but their own joints
        a.mech.tie(Kind::Rigid.between(Connector::new(CompId::GROUND, Vec3::new(100.0, 0.0, 0.0), Vec3::Z, Vec3::X), Connector::new(c, Vec3::ZERO, Vec3::Z, Vec3::X))).unwrap();
        settle(&mut a);
        assert_eq!(a.mech.joints().len(), 3);
        assert!(a.manys[0].made.iter().all(|k| k.holds.is_empty() && k.joints.len() == 1));
        stood(&a, at(&a, id, 2), 120.0, 0.0, 0.0);
    }

    #[test]
    fn many_together_with_what_joins_them() {
        // a wheel with a cap on it, the cap turns too
        let (mut a, _, w, _) = wheel();
        let cap = a.insert("Cap", part(3), Place::shift(20.0, 5.0, 8.0));
        a.mech.tie(Kind::Turning.between(Connector::new(w, Vec3::new(0.0, 0.0, 5.0), Vec3::Z, Vec3::X), Connector::new(cap, Vec3::ZERO, Vec3::Z, Vec3::X))).unwrap();
        let (j, k) = (a.mech.joints()[0].id, a.mech.joints()[1].id);
        a.mech.link(j, k, -2.0, None).unwrap();
        a.meant.insert((w.number(), cap.number()));
        let mut p = a.pose("Open");
        p.at.insert((j.number(), 0), 12.0);
        a.poses.push(p);
        let id = a.repeat(&[w, cap], row(3, 60.0));
        settle(&mut a);
        assert_eq!((a.mech.components().len(), a.mech.joints().len(), a.mech.links().len(), a.meant.len()), (7, 6, 3, 3));
        let m = a.many(id).unwrap().copy(2).unwrap().clone();
        let (j2, k2) = (JointId::new(m.joints[&j.number()]), JointId::new(m.joints[&k.number()]));
        assert_eq!(a.poses[0].at[&(j2.number(), 0)], 12.0);
        a.mech.drive(j2, 20.0).unwrap();
        assert!((a.mech.joint(k2).unwrap().now() + 40.0).abs() < 1e-6 && a.mech.joint(k).unwrap().now().abs() < 1e-9);
        again(&a);
    }

    #[test]
    fn groups_are_copied_with_all_that_is_in_them() {
        let (mut a, _, w, _) = wheel();
        let g = a.insert("Foot", Comp::default(), Place::shift(20.0, 5.0, 3.0));
        let bolt = a.insert("Bolt", part(4), Place::shift(22.0, 5.0, 3.0));
        a.mech.nest(w, Some(g)).unwrap();
        a.mech.nest(bolt, Some(g)).unwrap();
        let id = a.repeat(&[g, bolt], Way::Ring(Ring { n: 4, ..Ring::default() }));
        assert_eq!(a.manys[0].of, [g.number()]);
        settle(&mut a);
        assert_eq!(a.parts(&[]).iter().map(|l| l.count).collect::<Vec<_>>(), [1, 4, 4]);
        let b = CompId::new(a.many(id).unwrap().copy(1).unwrap().comps[&bolt.number()]);
        stood(&a, b, -5.0, 22.0, 3.0);
        // one more thing in the first is one more in each
        let nut = a.insert("Nut", part(5), Place::shift(24.0, 5.0, 3.0));
        a.mech.nest(nut, Some(g)).unwrap();
        settle(&mut a);
        assert_eq!(a.parts(&[]).last().unwrap().count, 4);
        stood(&a, CompId::new(a.many(id).unwrap().copy(2).unwrap().comps[&nut.number()]), -24.0, -5.0, 3.0);
    }

    #[test]
    fn a_pattern_of_a_pattern() {
        let (mut a, _, w, _) = wheel();
        let one = a.repeat(&[w], row(2, 10.0));
        settle(&mut a);
        let copy = at(&a, one, 1);
        let two = a.repeat(&[w, copy], Way::Rows(Rows { a: Axis::new(Vec3::ZERO, Vec3::Y), n: 3, gap: 50.0, ..Rows::default() }));
        settle(&mut a);
        assert_eq!((a.mech.components().len(), a.mech.joints().len()), (7, 6));
        let Way::Rows(r) = &mut a.many_mut(one).unwrap().way else { panic!() };
        r.gap = 12.0;
        settle(&mut a);
        stood(&a, CompId::new(a.many(two).unwrap().copy(2).unwrap().comps[&copy.number()]), 32.0, 105.0, 3.0);
        // loose ones too: what holds the first copy is not carried on to others
        let mut b = Assembly::new("b");
        b.insert("Floor", part(1), Place::HOME);
        let c = b.insert("Book", part(2), Place::shift(1.0, 2.0, 3.0));
        b.repeat(&[c], row(3, 10.0));
        settle(&mut b);
        b.repeat(&[c], Way::Rows(Rows { a: Axis::new(Vec3::ZERO, Vec3::Y), n: 2, gap: 50.0, ..Rows::default() }));
        settle(&mut b);
        assert_eq!((b.mech.components().len(), b.mech.joints().len()), (5, 3));
    }

    #[test]
    fn what_a_pattern_was_taken_from_may_go() {
        let (mut a, plate, w, _) = wheel();
        let id = a.repeat(&[w], row(3, 25.0));
        settle(&mut a);
        a.mech.set_place(plate, Place::turned(Vec3::ZERO, Vec3::Z, 90.0).unwrap()).unwrap();
        a.mech.solve();
        a.remove(&[plate]);
        settle(&mut a);
        stood(&a, at(&a, id, 2), -5.0, 70.0, 3.0);
        // without its first one it is no pattern any more, and the others stay
        a.remove(&[w]);
        settle(&mut a);
        assert!(a.manys.is_empty() && a.mech.components().len() == 2);
    }

    /// Numbers that look like chance and are the same each time.
    struct Dice(u64);
    impl Dice { fn next(&mut self) -> f64 { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (self.0 >> 33) as f64 / f64::from(1u32 << 31) } fn to(&mut self, r: f64) -> f64 { (self.next() * 2.0 - 1.0) * r } fn v(&mut self) -> Vec3 { Vec3::new(self.to(1.0), self.to(1.0), self.to(1.0)) } }

    /// Whatever the joint and however its sides lie, the copy has to stand exactly where the mirror shows it, and its numbers have to run there too.
    #[test]
    fn every_kind_of_joint_is_right_in_the_mirror() {
        let mut d = Dice(7);
        for kind in [Kind::Rigid, Kind::Turning, Kind::Sliding, Kind::Cylinder, Kind::Flat, Kind::Ball, Kind::Slot] {
            for i in 0..40 {
                let mut a = Assembly::new("m");
                let base = a.insert("Base", part(1), Place::turned(d.v() * 30.0, d.v(), d.to(180.0)).unwrap());
                let arm = a.insert("Arm", part(2), Place::HOME);
                let (ca, cb) = (Connector::new(base, d.v() * 40.0, d.v(), d.v()), Connector::new(arm, d.v() * 40.0, d.v(), d.v()));
                let mut ask = kind.between(ca, cb).flip(i % 2 == 0).offset(d.to(20.0)).start(d.to(170.0));
                for v in &mut ask.values { v.drive = Some(d.to(60.0)); (v.lo, v.hi) = (Some(-70.0), Some(65.0)); }
                let j = a.mech.tie(ask).unwrap();
                assert!(a.mech.solve().ok, "{kind:?}");
                let plane = Axis::new(d.v() * 50.0, d.v());
                let glass = Transform::mirror(vec(plane.at), vec(plane.z)).unwrap();
                let mut way = Glass { a: plane, ..Glass::default() };
                let turn = Same { at: three(d.v() * 5.0), z: three(d.v()) };
                if i % 3 == 0 { way.same.insert(arm.number(), turn.clone()); }
                let id = a.repeat(&[arm], Way::Glass(way));
                settle(&mut a);
                let copy = at(&a, id, 1);
                let local = if i % 3 == 0 { turn.at() } else { flipped() };
                assert_eq!(a.comp(copy).flip, i % 3 != 0);
                let is = |a: &Assembly, what: &str| for p in [Vec3::ZERO, Vec3::X * 30.0, Vec3::Y * 30.0, Vec3::Z * 30.0] {
                    let (want, got) = (glass.point(a.mech.world(arm).point(p)), a.mech.world(copy).point(local.point(p)));
                    assert!(want.dist(got) < 1e-5, "{kind:?} {what}: {} off", want.dist(got));
                };
                is(&a, "at first");
                // both go on by the same way, seen in the mirror
                let n = joint_at(&a, id, 1);
                for k in 0..kind.free() {
                    let to = d.to(60.0);
                    a.mech.set_drive(j.val(k as u8), Some(to)).unwrap();
                    a.mech.set_drive(n.val(k as u8), Some(to * turned(&kind)[k])).unwrap();
                }
                assert!(a.mech.solve().ok);
                is(&a, "after it moved");
            }
        }
    }

    #[test]
    fn a_mirrored_screw_is_still_a_right_hand_screw() {
        let mut a = Assembly::new("m");
        let base = a.insert("Base", part(1), Place::HOME);
        let s = a.insert("Screw", part(2), Place::shift(10.0, 0.0, 0.0));
        let j = a.mech.tie(Kind::Screw { pitch: 1.5 }.between(Connector::new(base, Vec3::X * 10.0, Vec3::Z, Vec3::X), Connector::new(s, Vec3::ZERO, Vec3::Z, Vec3::X)).start(20.0)).unwrap();
        a.mech.drive(j, 720.0).unwrap();
        let id = a.repeat(&[s], Way::Glass(Glass::default()));
        settle(&mut a);
        let n = joint_at(&a, id, 1);
        assert_eq!(a.mech.joint(n).unwrap().kind, Kind::Screw { pitch: 1.5 });
        a.mech.drive(n, 720.0).unwrap();
        stood(&a, at(&a, id, 1), -10.0, 0.0, 3.0);
        a.mech.drive(n, 1080.0).unwrap();
        stood(&a, at(&a, id, 1), -10.0, 0.0, 4.5);
    }

    #[test]
    fn a_mirrored_group_and_back_again() {
        let mut a = Assembly::new("m");
        a.insert("Base", part(1), Place::HOME);
        let g = a.insert("Arm", Comp::default(), Place::turned(Vec3::X * 20.0, Vec3::new(1.0, 2.0, 0.5), 40.0).unwrap());
        let hand = a.insert("Hand", part(2), Place::turned(Vec3::new(30.0, 5.0, 1.0), Vec3::new(0.0, 1.0, 0.5), 70.0).unwrap());
        a.mech.nest(hand, Some(g)).unwrap();
        a.mech.set_ground(g, true).unwrap();
        let id = a.repeat(&[g], Way::Glass(Glass::default()));
        settle(&mut a);
        let c = CompId::new(a.many(id).unwrap().copy(1).unwrap().comps[&hand.number()]);
        let glass = Transform::mirror(Vec3::ZERO, Vec3::X).unwrap();
        assert!(glass.point(a.mech.world(hand).point(Vec3::new(3.0, 4.0, 5.0))).dist(a.mech.world(c).point(Vec3::new(-3.0, 4.0, 5.0))) < 1e-9);
        assert!(a.comp(c).flip && !a.comp(hand).flip);
        // a mirrored one of a mirrored one is the part itself again
        let whole = CompId::new(a.many(id).unwrap().copy(1).unwrap().comps[&g.number()]);
        a.repeat(&[whole], Way::Glass(Glass { a: Axis::new(Vec3::ZERO, Vec3::Y), ..Glass::default() }));
        settle(&mut a);
        assert_eq!(a.comps.values().filter(|c| c.of == Of::Part(2)).map(|c| c.flip).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(a.parts(&[]).iter().filter(|l| l.of == 2).map(|l| l.count).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn turned_with_the_circle_or_kept_level() {
        let mut a = Assembly::new("Wheel of cabins");
        a.insert("Base", part(1), Place::HOME);
        let c = a.insert("Cabin", part(2), Place::shift(100.0, 0.0, 0.0));
        a.mech.set_ground(c, true).unwrap();
        let id = a.repeat(&[c], Way::Ring(Ring { n: 4, level: Some([0.0; 3]), ..Ring::default() }));
        settle(&mut a);
        stood(&a, at(&a, id, 1), 0.0, 100.0, 0.0);
        assert!(a.mech.world(at(&a, id, 1)).angle_to(&Place::HOME) < 1e-9);
        let Way::Ring(r) = &mut a.many_mut(id).unwrap().way else { panic!() };
        (r.level, r.angle, r.n) = (None, 90.0, 3);
        settle(&mut a);
        stood(&a, at(&a, id, 2), 0.0, 100.0, 0.0);
        assert!((a.mech.world(at(&a, id, 2)).angle_to(&Place::HOME) - 90.0).abs() < 1e-9);
    }

    #[test]
    fn a_thousand_are_quick() {
        let (mut a, _, w, _) = wheel();
        a.repeat(&[w], Way::Rows(Rows { n: 40, m: 25, gap: 30.0, gap2: 30.0, ..Rows::default() }));
        let t = std::time::Instant::now();
        a.follow();
        let first = t.elapsed();
        assert_eq!(a.mech.components().len(), 1001);
        let t = std::time::Instant::now();
        assert!(!a.follow());
        println!("1000 copies: {first:?} to make them, {:?} to see that nothing changed", t.elapsed());
        assert!(first.as_secs_f64() < 20.0);
    }

    #[test]
    fn copies_fall_when_the_original_does() {
        let mut a = Assembly::new("Balls");
        a.insert("Floor", part(1), Place::HOME);
        let b = a.insert("Ball", part(2), Place::shift(0.0, 0.0, 50.0));
        let id = a.repeat(&[b], Way::Rows(Rows { n: 4, gap: 20.0, ..Rows::default() }));
        settle(&mut a);
        assert_eq!(a.mech.joints().len(), 3);
        a.runs.loose.push(b.number());
        settle(&mut a);
        assert_eq!((a.runs.loose.len(), a.mech.joints().len()), (4, 0));
        stood(&a, at(&a, id, 3), 60.0, 0.0, 50.0);
        a.runs.loose.retain(|c| *c != b.number());
        settle(&mut a);
        assert_eq!((a.runs.loose.len(), a.mech.joints().len()), (0, 3));
    }
    #[test]
    fn planets_of_a_gearbox_all_go_with_the_sun() {
        let mut a = Assembly::new("Gearbox");
        let z = |on: CompId, x: f64, h: f64| Connector::new(on, Vec3::new(x, 0.0, h), Vec3::Z, Vec3::X);
        let turning = |a: &mut Assembly, p: Connector, q: Connector| a.mech.tie(Kind::Turning.between(p, q)).unwrap();
        a.insert("Base", part(1), Place::HOME);
        let base = a.mech.components()[0].id;
        let (sun, arm, ring) = (a.insert("Sun", part(2), Place::HOME), a.insert("Arm", part(3), Place::shift(0.0, 0.0, 5.0)), a.insert("Ring", part(4), Place::HOME));
        let planet = a.insert("Planet", part(5), Place::shift(30.0, 0.0, 0.0));
        let (s, c, r) = (turning(&mut a, z(base, 0.0, 0.0), z(sun, 0.0, 0.0)), turning(&mut a, z(base, 0.0, 5.0), z(arm, 0.0, 0.0)), turning(&mut a, z(base, 0.0, 0.0), z(ring, 0.0, 0.0)));
        let p = turning(&mut a, z(arm, 30.0, 0.0), z(planet, 0.0, 5.0));
        // 20 teeth in 40 teeth in a ring of 100, all seen from the arm
        let gears = |a: f64, b: f64, inside: bool| How::Gears { a, b, teeth: true, inside };
        a.mech.couple(Couple::new(s, p, -0.5).how(gears(20.0, 40.0, false)).with(c, 0.5).name("Sun and planet")).unwrap();
        a.mech.couple(Couple::new(p, r, 0.4).how(gears(40.0, 100.0, true)).with(c, 1.0).name("Planet and ring")).unwrap();
        let id = a.repeat(&[planet], Way::Ring(Ring { n: 3, ..Ring::default() }));
        settle(&mut a);
        for (sun_at, arm_at) in [(70.0, 0.0), (70.0, 35.0), (-300.0, 35.0)] {
            a.mech.drive(c, arm_at).unwrap();
            a.mech.drive(s, sun_at).unwrap();
            settle(&mut a);
            let now = |j: JointId| a.mech.joint(j).unwrap().now();
            let (s, c, r, p) = (now(s), now(c), now(r), now(p));
            assert!((p + 0.5 * (s - c)).abs() < 1e-6 && (r - c - 0.4 * p).abs() < 1e-6, "{s} {c} {r} {p}");
            for i in 1..3 { assert!((now(joint_at(&a, id, i)) - p).abs() < 1e-6, "planet {i}: {} and {p}", now(joint_at(&a, id, i))); }
        }
        // other teeth reach the copies
        let l = a.mech.links()[0].id;
        a.mech.edit_link(l, |l| { l.ratio = -0.25; l.how = gears(10.0, 40.0, false); l.with[0].1 = 0.25; l.offset = Some(0.0); }).unwrap();
        a.mech.remove_link(a.mech.links()[1].id);
        settle(&mut a);
        let copies: Vec<&Link> = a.manys[0].made.iter().flat_map(|k| k.links.values()).map(|n| a.mech.link_of(LinkId::new(*n)).unwrap()).collect();
        assert_eq!(copies.len(), 2);
        assert!(copies.iter().all(|l| l.how == gears(10.0, 40.0, false) && l.ratio == -0.25 && l.with == [(c.val(0), 0.25)] && l.name == "Sun and planet"));
        a = again(&a);
        // without the link nothing of it stays
        a.mech.remove_link(l);
        settle(&mut a);
        assert!(a.mech.links().is_empty());
    }

    #[test]
    fn followers_around_one_cam_are_lifted_one_after_the_other() {
        // the cam once as the first and once as the second side of its joint
        for first in [false, true] {
            let mut a = Assembly::new("Pump");
            a.insert("Base", part(1), Place::HOME);
            let base = a.mech.components()[0].id;
            let (cam, rod) = (a.insert("Cam", part(2), Place::HOME), a.insert("Rod", part(3), Place::shift(20.0, 0.0, 0.0)));
            let up = |on: CompId| Connector::new(on, Vec3::ZERO, Vec3::Z, Vec3::X);
            let j = a.mech.tie(if first { Kind::Turning.between(up(cam), up(base)) } else { Kind::Turning.between(up(base), up(cam)) }).unwrap();
            let out = |on: CompId, x: f64| Connector::new(on, Vec3::new(x, 0.0, 0.0), Vec3::X, Vec3::Y);
            let k = a.mech.tie(Kind::Sliding.between(out(base, 20.0), out(rod, 0.0))).unwrap();
            // its high side is the X of the cam: a rod is lifted by how much that looks at it
            let law = Law::new((0..720).map(|i| 5.0 * (f64::from(i) * 0.5).to_radians().cos()).collect()).unwrap();
            let l = a.mech.couple(Couple::cam(j, k, law)).unwrap();
            a.drives.insert(l.number(), Drive { a: cam.number(), b: rod.number(), ..Drive::default() });
            a.mech.follow(l);
            let id = a.repeat(&[rod], Way::Ring(Ring { n: 5, ..Ring::default() }));
            settle(&mut a);
            for at in [0.0, 25.0, 170.0, -80.0] {
                a.mech.drive(j, at).unwrap();
                settle(&mut a);
                let x = a.mech.world(cam).transform().direction(Vec3::X);
                for i in 1..5 {
                    let p = a.mech.world(at_no(&a, id, i)).at;
                    let way = Vec3::new((72.0 * f64::from(i)).to_radians().cos(), (72.0 * f64::from(i)).to_radians().sin(), 0.0);
                    assert!((p.dot(way) - 20.0 - 5.0 * x.dot(way)).abs() < 1e-4 && p.cross(way).norm() < 1e-6, "{first} {at} rod {i}: {p:?}");
                }
            }
        }
    }
}
