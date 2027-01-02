//! The joints of Fusion as joints of ours.
//!
//! A file says for each side of a joint where it takes hold: which copy of which design, and a frame seen from that design. The parts
//! already stand where the joints have put them, so nothing may move when a joint comes in: what the frames leave between them and the
//! joint does not let move is put into the second side. A joint that does not fit how the parts stand is left out and named.
use ecad_say::{say, word};
use crate::sketch::{point3, vec3};
use crate::sums::Sums;
use app_doc::app_joint::{CompId, JointId, Kind};
use app_doc::assembly::Assembly;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::construction::{FrameAxis, InputReference};
use cadmpeg_ir::design::dimension::Dimension;
use cadmpeg_ir::design::feature::FeatureOperation as Op;
use cadmpeg_ir::design::ops::shared::{Alignment, AxisLimits, Bounds, JointConnector, JointKind, JointMotion};
use cadmpeg_ir::design::selection::{OccurrencePath, PickContext, Picks, StepRef};
use cadmpeg_ir::ids::OccurrenceId;
use kern_math::{Frame, Vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The way from a design down to one of the copies in it.
pub type Way = Vec<OccurrenceId>;
/// One side: whose, and where on it.
#[derive(Clone, Debug)]
pub struct Side { pub way: Way, pub at: Frame }
/// How far something may go, and where it rests: in mm or degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach { pub lo: Option<f64>, pub hi: Option<f64>, pub rest: Option<f64> }
#[derive(Clone, Debug)]
pub enum Join {
    /// Two sides, how they move, and along which axes of the first frame: z of ours, then x.
    Two { name: String, kind: Kind, axes: [usize; 2], sides: Box<[Side; 2]>, /** By axis of the frame: turning about it, shifting along it. */ reach: [[Reach; 3]; 2] },
    /// All of these move as one.
    Held { name: String, ways: Vec<Way> },
    /// It could not be read, for this reason.
    No { name: String, why: &'static str },
}
impl Join {
    pub fn name(&self) -> &str { match self { Self::Two { name, .. } | Self::Held { name, .. } | Self::No { name, .. } => name } }
    fn ways(&self) -> Vec<&Way> { match self { Self::Two { sides, .. } => sides.iter().map(|s| &s.way).collect(), Self::Held { ways, .. } => ways.iter().collect(), Self::No { .. } => vec![] } }
}

pub fn way(p: &OccurrencePath) -> Option<Way> { p.0.iter().map(|s| match &s.occurrence { StepRef::Occurrence(id) => Some(id.clone()), StepRef::Native(_) => None }).collect() }
fn side(c: &JointConnector) -> Result<Side, &'static str> {
    let JointConnector::Frame(c) = c else { return Err(word!("It is not known where it takes hold.")) };
    let f = c.resolved.as_ref().ok_or(word!("It is not known where it takes hold."))?;
    let at = Frame::new(point3(f.origin), vec3(f.z_axis.as_raw()), vec3(f.x_axis.as_raw())).ok_or(word!("It is not known where it takes hold."))?;
    let mut ways = c.inputs.iter().filter_map(|i| i.reference.as_ref()).filter_map(|r| if let InputReference::Picks(s) = r && let Picks::Named(l) = &s.picks { Some(l) } else { None }).flat_map(|l| l.as_slice()).map(|p| match &p.context { Some(PickContext::Occurrence(p)) => way(p), None => Some(vec![]), Some(_) => None });
    let first = ways.next().flatten().ok_or(word!("It is not known which component it holds."))?;
    if ways.any(|w| w.as_ref() != Some(&first)) { return Err(word!("One of its sides takes hold of several components.")); }
    Ok(Side { way: first, at })
}
fn axis(a: &FrameAxis) -> usize { match a { FrameAxis::X => 0, FrameAxis::Y => 1, FrameAxis::Z => 2 } }

/// All joints of a file that are not switched off.
pub fn read(ir: &CadIr) -> Vec<Join> {
    if !ir.design.features.iter().any(|f| matches!(f.definition.operation, Op::Joint(_) | Op::RigidGroup(_))) { return vec![]; }
    let sums = Sums::new(ir);
    ir.design.features.iter().filter(|f| !matches!(f.suppressed, Some(Dimension::Literal(true)))).filter_map(|f| {
        let name = f.name.clone().filter(|n| !n.trim().is_empty());
        match &f.definition.operation {
            Op::RigidGroup(g) => {
                let name = name.unwrap_or_else(|| word!("Rigid group").into());
                Some(match g.members.iter().map(way).collect::<Option<Vec<Way>>>() { Some(ways) if ways.len() > 1 => Join::Held { name, ways }, _ => Join::No { name, why: word!("It is not known which components it holds.") } })
            }
            Op::Joint(j) => {
                let name = name.unwrap_or_else(|| word!("Joint").into());
                let two = || -> Result<Join, &'static str> {
                    let JointKind::Motion { motion, axes, limits, .. } = &j.kind else { return Err(word!("There is no such joint here yet.")) };
                    // about or along which axis, and which one comes next
                    let round = |a: &FrameAxis| { let z = axis(a); [z, (z + 1) % 3] };
                    let (kind, along) = match motion {
                        JointMotion::Rigid => (Kind::Rigid, [2, 0]),
                        JointMotion::Revolute { axis } => (Kind::Turning, round(axis)),
                        JointMotion::Slider { axis } => (Kind::Sliding, round(axis)),
                        JointMotion::Cylindrical { axis } => (Kind::Cylinder, round(axis)),
                        JointMotion::Planar { axis } => (Kind::Flat, round(axis)),
                        JointMotion::Ball => (Kind::Ball, [2, 0]),
                        JointMotion::PinSlot { axis: a, slide } => (Kind::Slot, [axis(a), axis(slide)]),
                        JointMotion::Native(_) => return Err(word!("There is no such joint here yet.")),
                    };
                    if axes.is_some() && kind != Kind::Rigid && kind != Kind::Ball { return Err(word!("It moves along an axis of its own, which cannot be read yet.")); }
                    let mut sides = [side(&j.connectors[0])?, side(&j.connectors[1])?];
                    // with the axes against each other the second frame is turned round about x first, so that both agree at 0
                    let against = match j.alignment { Some(Alignment::Aligned) => false, Some(Alignment::Opposed) => true, _ => false };
                    if against { let f = sides[1].at; sides[1].at = Frame::new(f.origin(), -f.z(), f.x()).ok_or(word!("It is not known where it takes hold."))?; }
                    let mut reach = [[Reach::default(); 3]; 2];
                    for l in limits {
                        fn of<Q: Copy + Into<f64>>(l: Option<&Bounds<Q>>, rest: Option<&Dimension<Q>>, f: impl Fn(&Dimension<Q>) -> Option<f64>) -> Reach { Reach { lo: l.and_then(|l| l.min.as_ref()).and_then(&f), hi: l.and_then(|l| l.max.as_ref()).and_then(&f), rest: rest.and_then(&f) } }
                        match l {
                            AxisLimits::Rotation { axis: a, limits, rest } => reach[0][axis(a)] = of(limits.as_ref(), rest.as_ref(), |d| sums.angle(d).map(|s| s.v)),
                            AxisLimits::Translation { axis: a, limits, rest } => reach[1][axis(a)] = of(limits.as_ref(), rest.as_ref(), |d| sums.len(d).map(|s| s.v)),
                        }
                    }
                    Ok(Join::Two { name: name.clone(), kind, axes: along, sides: Box::new(sides), reach })
                };
                Some(two().unwrap_or_else(|why| Join::No { name: name.clone(), why }))
            }
            _ => None,
        }
    }).collect()
}

/// A copy that stands in the assembly: which component it is, and where its design has its middle.
#[derive(Clone, Copy, Debug)]
pub struct Spot { pub comp: CompId, pub at: Frame }
/// What came of the joints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tied { pub taken: usize, /** Those that let something move. */ pub moving: usize, /** By name, each with its reason. */ pub left: Vec<(String, String)>, /** Those that move further than in the file, because their ends could not be taken over. */ pub endless: Vec<String> }
impl Tied {
    pub fn notes(&self) -> Vec<String> {
        let mut l = vec![];
        let n = self.taken;
        if n > 0 { l.push(String::from(if self.moving == 0 { say!("{n} joint came along.|{n} joints came along.") } else { say!("{n} joint came along: drag a part to move it.|{n} joints came along: drag a part to move it.") })); }
        // the same reason is told once
        let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (n, w) in &self.left { by.entry(w).or_default().push(n); }
        for (w, all) in by {
            let n = all.len();
            let names = if n > 6 { String::from(say!("{} and {} more", all[..6].join(", "), n - 6)) } else { all.join(", ") };
            l.push(String::from(say!("{n} joint was left out: {names}. {w}|{n} joints were left out: {names}. {w}")));
        }
        if !self.endless.is_empty() { l.push(String::from(say!("{} can turn further than in the file, because the ends of a ball joint are not taken over yet.", self.endless.join(", ")))); }
        l
    }
}

fn frame_in(at: &Frame, f: &Frame) -> Option<Frame> { Frame::new(at.to_world(f.origin()), at.dir_to_world(f.z()), at.dir_to_world(f.x())) }
fn dir(f: &Frame, i: usize) -> Vec3 { [f.x(), f.y(), f.z()][i] }

/// Puts one joint in, between how both sides stand now.
fn two(doc: &mut Assembly, name: &str, kind: Kind, along: [usize; 2], (a, b): (CompId, CompId), (fa, fb): (Frame, Frame), reach: &[[Reach; 3]; 2]) -> Result<JointId, String> {
    let turned = |f: &Frame| Frame::new(f.origin(), dir(f, along[0]), dir(f, along[1])).ok_or(word!("It is not known where it takes hold."));
    let (f, g) = (turned(&fa)?, turned(&fb)?);
    let (o, z) = (f.to_local(g.origin()), f.dir_to_local(g.z()));
    if !matches!(kind, Kind::Rigid | Kind::Ball) && z.z < 1.0 - 1e-6 { return Err(word!("Its two sides do not stand in one line.").into()); }
    let at = |x: f64, y: f64, z: f64| f.to_world(Vec3::new(x, y, z));
    // what the joint lets move stays between the two, everything else is the same on both sides
    let to = match kind {
        Kind::Rigid => Some(f),
        Kind::Turning | Kind::Screw { .. } => Frame::new(f.origin(), f.z(), g.x()),
        Kind::Sliding => Frame::new(at(0.0, 0.0, o.z), f.z(), f.x()),
        Kind::Cylinder => Frame::new(at(0.0, 0.0, o.z), f.z(), g.x()),
        Kind::Flat => Frame::new(at(o.x, o.y, 0.0), f.z(), g.x()),
        Kind::Ball => Some(g.with_origin(f.origin())),
        Kind::Slot => Frame::new(at(o.x, 0.0, 0.0), f.z(), g.x()),
    }.ok_or(word!("It is not known where it takes hold."))?;
    let third = 3 - along[0] - along[1];
    let (turn, shift) = (|i: usize| reach[0][i], |i: usize| reach[1][i]);
    let list: Vec<Reach> = match kind {
        Kind::Rigid => vec![],
        Kind::Turning | Kind::Screw { .. } => vec![turn(along[0])],
        Kind::Sliding => vec![shift(along[0])],
        Kind::Cylinder => vec![shift(along[0]), turn(along[0])],
        Kind::Slot => vec![shift(along[1]), turn(along[0])],
        Kind::Flat => vec![shift(along[1]), shift(third), turn(along[0])],
        Kind::Ball => vec![],
    };
    let mut ask = kind.between(doc.mech.connector_at(a, &f), doc.mech.connector_at(b, &to)).name(doc.free_joint(name)).flip(false).start(0.0);
    for (k, r) in list.iter().enumerate() {
        ask = ask.limits_of(k, r.lo, r.hi);
        if let Some(v) = r.rest { ask = ask.rest_of(k, v); }
    }
    let id = doc.mech.tie(ask).map_err(|e| e.why)?;
    if let Some(j) = doc.mech.joint(id) && j.values().iter().any(|v| (v.within(v.now) - v.now).abs() > 1e-6) { doc.mech.remove_joint(id); return Err(word!("It stands outside of its own limits.").into()); }
    Ok(id)
}

fn root(of: &mut HashMap<CompId, CompId>, c: CompId) -> CompId { let up = *of.get(&c).unwrap_or(&c); if up == c { return c; } let r = root(of, up); of.insert(c, r); r }
/// What hangs on joints comes off the ground, except the first of each piece that hangs together. All others keep their places.
fn settle(doc: &mut Assembly) {
    let holder = |c: CompId| doc.mech.component(c).and_then(|c| c.holder);
    // from the outside in, itself last
    let line = |c: CompId| { let mut l = vec![]; let mut at = Some(c).filter(|c| *c != CompId::GROUND); while let Some(c) = at { l.push(c); at = holder(c); } l.reverse(); l };
    let mut of: HashMap<CompId, CompId> = HashMap::new();
    let (mut hangs, mut open): (BTreeSet<CompId>, BTreeSet<CompId>) = Default::default();
    let mut fixed: Vec<CompId> = vec![];
    for j in doc.mech.joints() {
        let (a, b) = (line(j.a.on), line(j.b.on));
        let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
        // what moves in something needs all that is around it to let it
        open.extend(&a[..same]);
        // the two that stand side by side in what holds both; without one of them it is the holder itself
        hangs.extend(a.get(same).into_iter().chain(b.get(same)));
        match (a.get(same), b.get(same)) { (Some(x), Some(y)) => { let (p, q) = (root(&mut of, *x), root(&mut of, *y)); if p != q { of.insert(p.max(q), p.min(q)); } } (Some(x), None) | (None, Some(x)) => fixed.push(*x), _ => () }
    }
    let mut seen: HashSet<CompId> = fixed.iter().map(|c| root(&mut of, *c)).collect();
    for c in doc.mech.components().iter().map(|c| c.id).collect::<Vec<_>>() {
        let ground = !hangs.contains(&c) || seen.insert(root(&mut of, c));
        doc.mech.set_ground(c, ground).ok();
        doc.mech.set_flexible(c, open.contains(&c)).ok();
    }
}
/// Whether all joints hold where everything stands.
fn holds(doc: &mut Assembly) -> bool { let was = doc.mech.clone(); let s = doc.mech.solve(); let good = s.ok && s.moved < 1e-4; if !good { doc.mech = was; } good }

/// Puts all joints in. `copies` are the components by their way from the top, `starts` for a design all ways to its copies.
pub fn tie(doc: &mut Assembly, joins: &[Join], copies: &HashMap<Way, Spot>, starts: &dyn Fn(&OccurrenceId) -> Vec<Way>) -> Tied {
    let mut out = Tied::default();
    // a joint inside a design is there once for each copy of the design
    let mut all: Vec<(&Join, Way)> = vec![];
    for j in joins {
        if let Join::No { name, why } = j { out.left.push((name.clone(), (*why).into())); continue; }
        let from = j.ways().iter().find_map(|w| w.first()).map(starts).unwrap_or_default();
        if from.is_empty() { out.left.push((j.name().into(), word!("What it holds is not in this assembly.").into())); }
        all.extend(from.into_iter().map(|w| (j, w)));
    }
    let put = |doc: &mut Assembly, j: &Join, from: &Way| -> Result<Vec<JointId>, String> {
        let find = |w: &Way| { let w: Way = from.iter().chain(w).cloned().collect(); copies.get(&w).copied().ok_or_else(|| word!("What it holds is not in this assembly.").to_string()) };
        match j {
            Join::Two { name, kind, axes, sides, reach } => {
                let (a, b) = (find(&sides[0].way)?, find(&sides[1].way)?);
                let (f, g) = (frame_in(&a.at, &sides[0].at), frame_in(&b.at, &sides[1].at));
                two(doc, name, *kind, *axes, (a.comp, b.comp), (f.ok_or(word!("It is not known where it takes hold."))?, g.ok_or(word!("It is not known where it takes hold."))?), reach).map(|j| vec![j])
            }
            Join::Held { name, ways } => {
                let l: Vec<Spot> = ways.iter().map(find).collect::<Result<_, _>>()?;
                let mut made = vec![];
                for c in &l[1..] {
                    match two(doc, name, Kind::Rigid, [2, 0], (l[0].comp, c.comp), (c.at, c.at), &Default::default()) { Ok(j) => made.push(j), Err(e) => { for j in made { doc.mech.remove_joint(j); } return Err(e); } }
                }
                Ok(made)
            }
            Join::No { why, .. } => Err((*why).into()),
        }
    };
    let bare = doc.clone();
    let mut there: Vec<(usize, Vec<JointId>)> = vec![];
    let mut wrong: Vec<(String, String)> = vec![];
    for (i, (j, w)) in all.iter().enumerate() { match put(doc, j, w) { Ok(l) => there.push((i, l)), Err(e) => wrong.push((j.name().into(), e)) } }
    settle(doc);
    if !holds(doc) {
        // one by one, to find those that do not go with the others
        *doc = bare;
        let was = std::mem::take(&mut there);
        for (i, _) in was {
            let before = doc.clone();
            let (j, w) = &all[i];
            match put(doc, j, w) { Ok(l) => { settle(doc); if holds(doc) { there.push((i, l)); } else { *doc = before; wrong.push((j.name().into(), word!("It does not go together with the others where the parts stand.").into())); } } Err(e) => wrong.push((j.name().into(), e)) }
        }
    }
    out.taken = there.len();
    out.moving = there.iter().filter(|t| t.1.iter().any(|j| doc.mech.joint(*j).is_some_and(|j| j.kind != Kind::Rigid))).count();
    out.endless = there.iter().filter_map(|t| if let Join::Two { name, kind: Kind::Ball, reach, .. } = all[t.0].0 && reach.iter().flatten().any(|r| *r != Reach::default()) { Some(name.clone()) } else { None }).collect();
    out.left.extend(wrong);
    doc.sweep();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_doc::app_joint::Place;
    use app_doc::assembly::Comp;

    fn id(n: &str) -> OccurrenceId { OccurrenceId::mint(format!("test:whole:occurrence#{n}")).expect("a name") }
    fn frame(at: [f64; 3], z: Vec3, x: Vec3) -> Frame { Frame::new(Vec3::new(at[0], at[1], at[2]), z, x).expect("a frame") }
    /// Two parts, the second one turned by 30 degrees about the line through 10, 0, 0 and shifted by 5 along it.
    fn pair() -> (Assembly, HashMap<Way, Spot>, Frame) {
        let mut doc = Assembly::new("Two");
        let turn = 30f64.to_radians();
        let at = frame([10.0, 0.0, 5.0], Vec3::Z, Vec3::new(turn.cos(), turn.sin(), 0.0));
        let a = doc.insert("a", Comp::default(), Place::HOME);
        let b = doc.insert("b", Comp::default(), Place::from_frame(&at));
        let home = frame([0.0; 3], Vec3::Z, Vec3::X);
        (doc, HashMap::from([(vec![id("a")], Spot { comp: a, at: home }), (vec![id("b")], Spot { comp: b, at })]), at)
    }
    fn join(kind: Kind, axes: [usize; 2], reach: [[Reach; 3]; 2]) -> Join {
        let side = |n: &str, at| Side { way: vec![id(n)], at };
        Join::Two { name: "J".into(), kind, axes, sides: Box::new([side("a", frame([10.0, 0.0, 0.0], Vec3::Z, Vec3::X)), side("b", frame([0.0; 3], Vec3::Z, Vec3::X))]), reach }
    }
    fn put(kind: Kind, axes: [usize; 2], reach: [[Reach; 3]; 2]) -> (Assembly, Tied) {
        let (mut doc, copies, at) = pair();
        let t = tie(&mut doc, &[join(kind, axes, reach)], &copies, &|_| vec![vec![]]);
        let b = copies[&vec![id("b")]].comp;
        assert!(doc.mech.world(b).at.dist(at.origin()) < 1e-9, "nothing moves when a joint comes in");
        (doc, t)
    }

    #[test]
    fn each_kind_starts_where_the_parts_stand() {
        let none = [[Reach::default(); 3]; 2];
        for (kind, want) in [(Kind::Rigid, vec![]), (Kind::Turning, vec![30.0]), (Kind::Cylinder, vec![5.0, 30.0]), (Kind::Flat, vec![0.0, 0.0, 30.0]), (Kind::Slot, vec![0.0, 30.0]), (Kind::Ball, vec![0.0, 0.0, 30.0]), (Kind::Sliding, vec![5.0])] {
            let (doc, t) = put(kind, [2, 0], none);
            assert_eq!((t.taken, t.moving, t.left.len()), (1, usize::from(kind != Kind::Rigid), 0), "{kind:?}: {t:?}");
            let now: Vec<f64> = doc.mech.joints()[0].values().iter().map(|v| v.now).collect();
            assert!(now.len() == want.len() && now.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-6), "{kind:?}: {now:?}");
            let ground: Vec<bool> = doc.mech.components().iter().map(|c| c.ground).collect();
            assert_eq!(ground, [true, false], "{kind:?}");
        }
    }

    #[test]
    fn limits_belong_to_their_axis() {
        let mut reach = [[Reach::default(); 3]; 2];
        reach[0][2] = Reach { lo: Some(-10.0), hi: Some(90.0), rest: Some(0.0) };
        reach[1][2] = Reach { lo: Some(0.0), hi: Some(20.0), rest: None };
        let (mut doc, t) = put(Kind::Cylinder, [2, 0], reach);
        assert_eq!(t.left, []);
        let j = doc.mech.joints()[0].clone();
        assert_eq!((j.values()[0].lo, j.values()[0].hi, j.values()[1].lo, j.values()[1].hi, j.values()[1].rest), (Some(0.0), Some(20.0), Some(-10.0), Some(90.0), Some(0.0)));
        // it turns about the line of the first frame, and 90 degrees are 90 from the frames' own zero
        doc.mech.go(j.id.val(1), 90.0).expect("it turns");
        let p = doc.mech.world(j.b.on);
        assert!(p.at.dist(Vec3::new(10.0, 0.0, 5.0)) < 1e-6 && p.dir(Vec3::X).dist(Vec3::Y) < 1e-6, "{p:?}");
        // outside of its limits the file and we do not mean the same: it stays out
        reach[0][2].hi = Some(20.0);
        let (doc, t) = put(Kind::Cylinder, [2, 0], reach);
        assert!(doc.mech.joints().is_empty() && t.left[0].1.contains("limits"), "{t:?}");
    }

    #[test]
    fn what_does_not_fit_is_named() {
        // about x the second part has been turned away from the line
        let (doc, t) = put(Kind::Turning, [0, 1], [[Reach::default(); 3]; 2]);
        assert!(doc.mech.joints().is_empty() && doc.mech.components().iter().all(|c| c.ground));
        assert_eq!(t.notes(), ["1 joint was left out: J. Its two sides do not stand in one line."]);
    }

    #[test]
    fn a_joint_in_a_design_is_there_for_each_copy() {
        let mut doc = Assembly::new("Twice");
        let mut copies = HashMap::new();
        for (g, x) in [("one", 0.0), ("two", 100.0)] {
            let at = frame([x, 0.0, 0.0], Vec3::Z, Vec3::X);
            let group = doc.insert(g, Comp::default(), Place::from_frame(&at));
            copies.insert(vec![id(g)], Spot { comp: group, at });
            for n in ["a", "b"] {
                let at = if n == "a" { at } else { frame([x + 10.0, 0.0, 0.0], Vec3::Z, Vec3::X) };
                let c = doc.insert(n, Comp::default(), Place::HOME);
                doc.mech.nest(c, Some(group)).expect("it goes in");
                doc.mech.set_world(c, Place::from_frame(&at)).expect("it is there");
                copies.insert(vec![id(g), id(n)], Spot { comp: c, at });
            }
        }
        let t = tie(&mut doc, &[join(Kind::Turning, [2, 0], [[Reach::default(); 3]; 2])], &copies, &|_| vec![vec![id("one")], vec![id("two")]]);
        assert_eq!((t.taken, t.moving), (2, 2), "{t:?}");
        let (a, b) = (doc.mech.joints()[0].id, doc.mech.joints()[1].clone());
        doc.mech.go(a, 45.0).expect("it turns");
        assert!((doc.mech.joint(a).expect("there").now() - 45.0).abs() < 1e-6 && doc.mech.joint(b.id).expect("there").now().abs() < 1e-9, "each copy moves by itself");
    }

    #[test]
    fn a_rigid_group_moves_as_one() {
        let (mut doc, copies, _) = pair();
        let t = tie(&mut doc, &[Join::Held { name: "G".into(), ways: vec![vec![id("a")], vec![id("b")]] }, Join::No { name: "Gear".into(), why: "There is no such joint here yet." }], &copies, &|_| vec![vec![]]);
        assert_eq!((t.taken, t.moving, t.left.len()), (1, 0, 1));
        assert_eq!(t.notes()[0], "1 joint came along.");
    }
}
