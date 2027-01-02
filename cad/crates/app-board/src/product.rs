//! A whole product that runs: the board of an assembly with its program, the joints that its motors turn, and what those press.
//! From what the document says (see `app_doc::runs`) to a [`Run`], and what fits together when nobody has said anything yet.

use crate::live::{Desk, Feel, Kit, Seen, Touch};
use ecad_say::{Said, say};
use app_doc::app_joint::{self as joint, CompId, JointId, Unit, Val};
use app_doc::runs::{At, Feels, Lead, Runs, at};
use app_run::near::{self, Shape};
use app_run::{Act, Burden, Does, Drive, Machine, Port, Power, Run, Shaft, Thing, Told, Weight};
use kern_math::Vec3;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Everything it takes, ready to go to another thread.
#[derive(Clone)]
pub struct Making {
    /// The file of the circuit board. Without one, only weight, contact and the hand move anything.
    pub board: Option<PathBuf>,
    pub mech: joint::Assembly,
    pub runs: Runs,
    /// What each component weighs, in its own place. Whoever is not in here weighs nothing.
    pub weights: Vec<(CompId, Weight)>,
    /// What each component looks like from outside, in its own place, in one or more pieces.
    pub skins: Vec<(CompId, Arc<Skin>)>,
}
/// A surface of triangles, in mm. Equal parts share one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin { pub corners: Vec<[f64; 3]>, pub faces: Vec<[u32; 3]> }
/// Two parts that push each other, and how hard, in N.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press { pub parts: [CompId; 2], pub force: f64, /** What the second one feels: the force, and its turn about the origin in Nmm. */ pub push: Vec3, pub turn: Vec3 }
/// All that a window or a table shows of a moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    pub time: f64,
    /// Where all joints stand.
    pub joints: BTreeMap<At, f64>,
    /// What pulls at the joint of each motor, in Nm or N, in the order of the document.
    pub loads: Vec<f64>,
    pub seen: Seen,
    /// How hard the hand pulls, in N.
    pub pull: f64,
    /// Joints that hang loose and still do not move, because there are too many of them.
    pub stiff: usize,
    /// Who pushes whom. The ground stands for the floor.
    pub pushes: Vec<Press>,
    /// What is of note about the parts that can touch. It is the same all the time.
    pub told: Arc<Told>,
}
pub struct Product { pub run: Run<Table>, pub mech: joint::Assembly, pub kit: Kit, told: Arc<Told> }

/// What drives it: a circuit board, or nothing.
pub struct Table(pub Option<Desk>);
impl Table {
    pub fn kit(&self) -> Kit { self.0.as_ref().map_or_else(Kit::default, Desk::kit) }
    pub fn seen(&mut self) -> Seen { self.0.as_mut().map_or_else(Seen::default, Desk::seen) }
    pub fn port(&self, id: &str) -> Option<Port> { self.0.as_ref()?.port(id) }
    pub fn say(&mut self, text: &str) { if let Some(d) = &mut self.0 { d.say(text); } }
}
impl Power for Table {
    fn run(&mut self, seconds: f64) -> Result<(), String> { self.0.as_mut().map_or(Ok(()), |d| d.run(seconds)) }
    fn shaft(&self, motor: usize) -> Option<Shaft> { self.0.as_ref()?.shaft(motor) }
    fn burden(&mut self, motor: usize, b: Burden) { if let Some(d) = &mut self.0 { d.burden(motor, b); } }
    fn give(&mut self, to: Port, value: f64) { if let Some(d) = &mut self.0 { d.give(to, value); } }
}

/// The programs as files. A name without a folder is meant from the board.
pub fn programs(board: &Path, runs: &Runs) -> Vec<(String, PathBuf)> { runs.programs.iter().map(|(id, f)| (id.clone(), board.parent().unwrap_or(Path::new("")).join(f))).collect() }

impl Making {
    pub fn start(&self) -> Result<Product, Said> {
        let name = |a: At| self.mech.joint(JointId::new(a.0)).map_or_else(Said::default, |j| if j.name.is_empty() { say!("A joint") } else { Said::name(j.name.clone()) });
        for (i, l) in self.runs.leads.iter().enumerate() {
            if self.runs.leads[..i].iter().any(|o| o.motor == l.motor) { return Err(say!("{} moves two joints. Join those by a gear instead", l.motor)); }
            if self.runs.leads[..i].iter().any(|o| o.joint == l.joint) { return Err(say!("Two motors move {}", name(l.joint))); }
            if !l.per.is_finite() || l.per == 0.0 { return Err(say!("{} does not move {}: one turn has to be more than 0", l.motor, name(l.joint))); }
        }
        let motors: Vec<String> = self.runs.leads.iter().map(|l| l.motor.clone()).collect();
        let mut desk = Table(self.board.as_ref().map(|b| Desk::open(b, &motors, &programs(b, &self.runs))).transpose()?);
        if let (None, Some(l)) = (&desk.0, self.runs.leads.first()) { return Err(say!("There is no {} without a circuit board", l.motor)); }
        for (i, l) in self.runs.leads.iter().enumerate() { if let (Some(m), Some(d)) = (l.most, &mut desk.0) { d.strengthen(i, m); } }
        let kit = desk.kit();
        let drives: Vec<Drive> = self.runs.leads.iter().enumerate().map(|(motor, l)| Drive { motor, joint: l.val(), per: l.per, friction: l.rubs.max(0.0), zero: l.zero }).collect();
        let acts = self.runs.feels.iter().map(|f| {
            let to = desk.port(&f.to).ok_or_else(|| say!("There is no {} on the board any more", f.to))?;
            if self.mech.joint(JointId::new(f.joint.0)).is_none_or(|j| f.joint.1 as usize >= j.values().len()) { return Err(say!("The joint that reaches {} is not there any more", f.to)); }
            if !(f.from.is_finite() && f.till.is_finite()) { return Err(say!("Say first where {} is pressed", f.to)); }
            Ok(Act { joint: f.val(), to, does: match f.gives { None => Does::Press { from: f.from, to: f.till }, Some([first, last]) => Does::Turn { from: f.from, to: f.till, first, last } } })
        }).collect::<Result<Vec<Act>, Said>>()?;
        // nothing of this simulation holds a joint where the document holds it for the hand
        let mut mech = self.mech.clone();
        for d in &drives { mech.set_drive(d.joint, None).map_err(|e| e.why)?; }
        let led: Vec<Val> = drives.iter().map(|d| d.joint).collect();
        let mut machine = Machine::new(&mech, &led, &self.weights, self.runs.down.way()).map_err(|e| e.why)?;
        let told = if self.runs.touch {
            let loose: Vec<CompId> = self.runs.loose.iter().map(|c| CompId::new(*c)).collect();
            machine.touch(&mech, self.things(), &loose)
        } else { Told::default() };
        Ok(Product { run: Run::new(desk, machine, mech.clone(), drives, acts), mech, kit, told: Arc::new(told) })
    }
    /// All that can be run against, and the floor.
    fn things(&self) -> Vec<Thing> {
        let (grip, bounce) = (self.runs.grip.max(0.0), self.runs.bounce.clamp(0.0, 1.0));
        let mut known: HashMap<*const Skin, Option<Arc<Shape>>> = HashMap::new();
        let mut l: Vec<Thing> = self.skins.iter().filter_map(|(comp, s)| {
            let shape = known.entry(Arc::as_ptr(s)).or_insert_with(|| near::surface(&s.corners, &s.faces).map(Arc::new)).clone()?;
            Some(Thing { comp: *comp, shape, grip, bounce })
        }).collect();
        if self.runs.floor && !self.runs.loose.is_empty() && let Some(shape) = self.floor() { l.push(Thing { comp: CompId::GROUND, shape: Arc::new(shape), grip, bounce }); }
        l
    }
    /// A slab right under the lowest point of everything, far larger than all of it.
    fn floor(&self) -> Option<Shape> {
        let down = self.runs.down.way().normalized()?;
        let (x, y) = (Vec3::new(down.y, down.z, down.x), Vec3::new(down.z, down.x, down.y));
        let all: Vec<Vec3> = self.skins.iter().flat_map(|(c, s)| { let p = self.mech.world(*c); s.corners.iter().map(move |v| p.point(Vec3::new(v[0], v[1], v[2]))) }).collect();
        let deep = all.iter().map(|p| p.dot(down)).fold(f64::NEG_INFINITY, f64::max);
        if !deep.is_finite() { return None; }
        let mid = all.iter().fold(Vec3::ZERO, |s, p| s + *p) * (1.0 / all.len() as f64);
        let far = 1000.0 + 10.0 * all.iter().map(|p| p.dist(mid)).fold(0.0, f64::max);
        let (o, x, y) = (mid + down * (deep - mid.dot(down)), x * far, y * far);
        // its corners below are the same as above, a tenth of its width deeper
        let v: Vec<[f64; 3]> = [0.0, 0.1 * far].iter().flat_map(|h| [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| { let p = o + x * a + y * b + down * *h; [p.x, p.y, p.z] })).collect();
        let mut f: Vec<[u32; 3]> = vec![[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6]];
        for i in 0..4 { let j = (i + 1) % 4; f.extend([[i, i + 4, j], [j, i + 4, j + 4]]); }
        // seen from outside all the same way round
        if x.cross(y).dot(down) > 0.0 { for f in &mut f { f.swap(1, 2); } }
        near::surface(&v, &f)
    }
}
impl Product {
    pub fn run(&mut self, seconds: f64) -> Result<(), Said> { Ok(self.run.run(seconds)?) }
    /// Presses or turns something with a finger, from 0 to 1.
    pub fn press(&mut self, id: &str, to: f64) -> Result<(), Said> {
        let p = self.run.power.port(id).ok_or_else(|| say!("There is no {id} to press on the board"))?;
        app_run::Power::give(&mut self.run.power, p, to);
        Ok(())
    }
    pub fn shot(&mut self) -> Shot {
        self.run.show(&mut self.mech);
        let kit = self.run.power.kit();
        let mut pushes: BTreeMap<[CompId; 2], (Vec3, Vec3)> = BTreeMap::new();
        for p in self.run.machine().pushes() {
            let (parts, force) = if p.parts[0] <= p.parts[1] { (p.parts, p.force) } else { ([p.parts[1], p.parts[0]], p.force * -1.0) };
            let all = pushes.entry(parts).or_insert((Vec3::ZERO, Vec3::ZERO));
            *all = (all.0 + force, all.1 + p.at.cross(force));
        }
        // a servo is known by its pulses, so more may be there than at the start
        if kit != self.kit { self.kit = kit; }
        Shot {
            time: self.run.time(), loads: self.run.loads().to_vec(), seen: self.run.power.seen(), pull: self.run.pulls(), stiff: self.run.machine().stiff(), told: self.told.clone(),
            pushes: pushes.into_iter().map(|(parts, (push, turn))| Press { parts, force: push.norm(), push, turn }).filter(|p| p.force > 1e-4).collect(),
            joints: self.mech.joints().iter().flat_map(|j| j.values().iter().enumerate().map(|(k, v)| ((j.id.number(), k as u32), v.now))).collect(),
        }
    }
}

/// The numbers of joints that something can move: not those that a gear or somebody's hand holds.
pub fn movable(m: &joint::Assembly) -> Vec<At> {
    m.joints().iter().filter(|j| j.on).flat_map(|j| (0..j.values().len()).map(|k| (j.id.number(), k as u32))).filter(|a| !m.links().iter().any(|l| l.on && at(l.to) == *a)).collect()
}
fn words(s: &str) -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !w.chars().any(|c| c.is_ascii_digit()) && !["motor", "servo", "the", "joint", "turns", "slides"].contains(w)).map(str::to_string).collect() }
/// How many words two names have in common.
fn alike(a: &str, b: &str) -> usize { let b = words(b); words(a).iter().filter(|w| b.contains(w)).count() }

/// How a motor of the board would turn a joint: a servo to its angle, others a turn for a turn, or a thread of 8 mm where it slides.
pub fn lead(m: &joint::Assembly, motor: &str, servo: bool, joint: At) -> Lead {
    let unit = m.joint(JointId::new(joint.0)).and_then(|j| j.kind.values().get(joint.1 as usize).map(|v| v.0));
    // the servo stands in the middle of its way where the joint is now
    let (per, now) = (if unit == Some(Unit::Mm) { 8.0 } else { 360.0 }, m.joint(JointId::new(joint.0)).and_then(|j| j.values().get(joint.1 as usize)).map_or(0.0, |v| v.now));
    Lead { motor: motor.into(), joint, per, zero: servo.then(|| now - per / 4.0), ..Lead::default() }
}
/// Ties what clearly belongs together and is not tied yet: by its name, or because there is only one of each. How many were found.
pub fn suggest(m: &joint::Assembly, kit: &Kit, runs: &mut Runs) -> usize {
    let mut n = 0;
    loop {
        let motors: Vec<_> = kit.motors.iter().filter(|q| !runs.leads.iter().any(|l| l.motor == q.id)).collect();
        let joints: Vec<At> = movable(m).into_iter().filter(|a| !runs.leads.iter().any(|l| l.joint == *a)).collect();
        let name = |a: &At| m.joint(JointId::new(a.0)).map_or("", |j| &j.name);
        let mut best: Vec<(usize, &str, bool, At)> = motors.iter().flat_map(|q| joints.iter().map(|a| (alike(&format!("{} {}", q.id, q.value), name(a)), &q.id[..], q.servo, *a))).filter(|b| b.0 > 0).collect();
        best.sort_by_key(|b| std::cmp::Reverse(b.0));
        // two that fit equally well are a question for a person
        let clear = best.first().filter(|b| !best[1..].iter().any(|o| o.0 == b.0 && (o.1 == b.1 || o.3 == b.3))).copied();
        let (motor, servo, a) = match (clear, &motors[..], &joints[..]) { (Some(b), ..) => (b.1.to_string(), b.2, b.3), (None, [q], [a]) => (q.id.clone(), q.servo, *a), _ => return n };
        runs.leads.push(lead(m, &motor, servo, a));
        n += 1;
    }
}
/// How a joint would press or turn something, seen from where it stands now: a button near here, a knob over its whole way.
pub fn feels(m: &joint::Assembly, kit: &Kit, to: &str, joint: At) -> Feels {
    let Some(q) = m.joint(JointId::new(joint.0)) else { return Feels { to: to.into(), joint, ..Feels::default() } };
    let (v, unit) = (q.values()[joint.1 as usize], q.kind.values()[joint.1 as usize].0);
    let near = if unit == Unit::Mm { 1.0 } else { 2.0 };
    let is_knob = kit.hands.iter().any(|h| h.id == to && h.touch == Touch::Knob);
    let feel: Option<&Feel> = kit.feels.iter().find(|f| f.id == to);
    let (lo, hi) = (v.lo.unwrap_or(v.now - 90.0), v.hi.unwrap_or(v.now + 90.0));
    let (from, till, gives) = match feel { Some(f) => (lo, hi, Some([f.least, f.most])), None if is_knob => (lo, hi, Some([0.0, 1.0])), None => (v.now - near, v.now + near, None) };
    Feels { to: to.into(), joint, from, till, gives }
}
/// What of the document does not fit the board any more, in words.
pub fn lost(kit: &Kit, runs: &Runs) -> Vec<Said> {
    let motors = runs.leads.iter().filter(|l| !kit.motors.iter().any(|m| m.id == l.motor)).map(|l| l.motor.clone());
    let others = runs.feels.iter().filter(|f| !kit.hands.iter().any(|h| h.id == f.to) && !kit.feels.iter().any(|q| q.id == f.to)).map(|f| f.to.clone());
    motors.chain(others).map(|n| say!("There is no {n} on the board any more")).collect()
}
