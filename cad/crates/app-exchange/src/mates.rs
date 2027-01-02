//! The mates of SolidWorks as joints of ours.
//!
//! A mate says one thing about two parts: these holes have one line, these faces lie in one plane. A joint of ours says all that is
//! left between them. So all mates between the same two parts are taken together, and what they still let move is the joint.
//! Many files name the faces only by numbers that nothing explains. But the parts stand where the mates have put them: holes that
//! have the same line now, and faces that lie in the same plane, are the ones that are meant. Where several would fit and they lead
//! to different joints, the mates are left out and named.
use ecad_say::word;
use crate::joints::{Join, Side, Way, way};
use crate::parts::{Design, Stood};
use crate::sketch::{point3, vec3};
use crate::solid::rigid;
use crate::sums::Sums;
use app_doc::app_joint::{Kind, Place};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::construction::{Construction, ConstructionKind, InputReference};
use cadmpeg_ir::design::feature::FeatureOperation as Op;
use cadmpeg_ir::design::ops::shared::{Joint, JointConnector, JointKind};
use cadmpeg_ir::design::options::NativeOption;
use cadmpeg_ir::design::selection::{PickContext, Picked, Picks};
use kern_math::{Frame, Vec3};
use kern_occt::show::{Sits, lies};
use std::collections::HashMap;

/// What a mate wants.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wish { /** One line. */ Line, /** One plane. */ Plane, /** Two planes at a distance. */ Gap, /** Only the direction. */ Lean, /** Nothing moves. */ Lock }
/// A line or a plane where the parts stand now: a point, and a direction.
type Place3 = (Vec3, Vec3);
/// What is known of one mate: where it may be, all possibilities.
struct Mate { name: String, wish: Wish, at: Vec<Place3>, still: bool }

const FAR: f64 = 1e-3;
const LEAN: f64 = 1e-5;
fn along(a: Vec3, b: Vec3) -> bool { a.cross(b).norm() < LEAN }
fn square(a: Vec3, b: Vec3) -> bool { a.dot(b).abs() < LEAN }
/// Whether two lines are one.
fn one_line(a: &Place3, b: &Place3) -> bool { along(a.1, b.1) && (a.0 - b.0).cross(b.1).norm() < FAR }
fn one_plane(a: &Place3, b: &Place3) -> bool { along(a.1, b.1) && (a.0 - b.0).dot(b.1).abs() < FAR }

/// The kind of a mate. Where the file does not say it in a way that is understood, it has the name that SolidWorks gave it.
fn wish(name: &str, k: &JointKind) -> Option<Wish> {
    match k {
        JointKind::Coincident { .. } => Some(Wish::Plane),
        JointKind::Distance { .. } => Some(Wish::Gap),
        JointKind::Concentric => Some(Wish::Line),
        JointKind::Parallel | JointKind::Perpendicular | JointKind::Angle { .. } => Some(Wish::Lean),
        JointKind::Native(_) => {
            let n = name.to_lowercase();
            let is = |l: &[&str]| l.iter().any(|w| n.starts_with(w));
            if is(&["同心", "concentric", "konzentrisch", "coaxial"]) { Some(Wish::Line) }
            else if is(&["重合", "coincident", "deckungsgleich"]) { Some(Wish::Plane) }
            else if is(&["距离", "distance", "abstand"]) { Some(Wish::Gap) }
            else if is(&["平行", "垂直", "角度", "parallel", "perpendicular", "angle", "senkrecht", "winkel"]) { Some(Wish::Lean) }
            else if is(&["锁定", "lock", "sperren"]) { Some(Wish::Lock) }
            else { None }
        }
        _ => None,
    }
}

/// The faces of all that stands at a way, in their places.
#[derive(Default)]
struct Faces { lines: Vec<Place3>, planes: Vec<Place3> }
impl Faces {
    fn of(w: &Way, designs: &[Design], stood: &[Stood]) -> Self {
        let mut f = Self::default();
        for s in stood.iter().filter(|s| s.way.starts_with(w)) {
            let Some(at) = place(s) else { continue };
            for l in designs[s.design].solids.iter().flat_map(|(b, _)| lies(&b.body).unwrap_or_default()) {
                match l.sits {
                    Sits::Plane { o, n } => { let p = (at.to_world(o), at.dir_to_world(n)); if !f.planes.iter().any(|q| one_plane(q, &p)) { f.planes.push(p); } }
                    Sits::Cylinder { o, axis, .. } => { let p = (at.to_world(o), at.dir_to_world(axis)); if !f.lines.iter().any(|q| one_line(q, &p)) { f.lines.push(p); } }
                    _ => {}
                }
            }
        }
        f
    }
}
fn place(s: &Stood) -> Option<Frame> { rigid(&s.at).and_then(|t| Place::from_transform(&t)).and_then(|p| p.frame()) }

/// Whose side it is, and where it takes hold there if the file says so, seen from that design.
fn side(c: &JointConnector) -> Option<(Way, Option<Place3>)> {
    fn picks<K: ConstructionKind>(c: &Construction<K>) -> Vec<&Picked> { c.inputs.iter().filter_map(|i| if let Some(InputReference::Picks(s)) = &i.reference && let Picks::Named(l) = &s.picks { Some(l.as_slice()) } else { None }).flatten().collect() }
    let (l, at): (Vec<&Picked>, _) = match c {
        JointConnector::Plane(c) => (picks(c), c.resolved.as_ref().map(|p| (point3(p.origin), vec3(p.normal.as_raw())))),
        JointConnector::Axis(c) => (picks(c), c.resolved.as_ref().map(|a| (point3(a.origin), vec3(a.direction.as_raw())))),
        JointConnector::Entity(s) => (if let Picks::Named(l) = &s.picks { l.as_slice().iter().collect() } else { vec![] }, None),
        _ => return None,
    };
    let mut ways = l.iter().map(|p| match &p.context { Some(PickContext::Occurrence(p)) => way(p), None => Some(vec![]), Some(_) => None });
    let first = ways.next()??;
    ways.all(|w| w.as_ref() == Some(&first)).then_some((first, at))
}

/// What two parts can still do. `None` if they are not held in a way that is a joint.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Left { kind: Kind, o: Vec3, z: Vec3 }
fn left(l: &[(Wish, Place3, bool)]) -> Option<Left> {
    // The ways to turn that are left: all, about one direction, or none.
    #[derive(Clone, Copy)]
    enum Turn { All, About(Vec3), No }
    let mut turn = Turn::All;
    let mut hold = |d: Vec3| turn = match turn { Turn::All => Turn::About(d), Turn::About(e) if along(d, e) => turn, _ => Turn::No };
    // The directions in which nothing shifts.
    let mut stops: Vec<Vec3> = vec![];
    let mut stop = |d: Vec3| { let rest = stops.iter().fold(d, |d, s| d - *s * d.dot(*s)); if rest.norm() > 1e-4 && let Some(r) = rest.normalized() { stops.push(r); } };
    let mut line: Option<Place3> = None;
    let mut still = false;
    for (wish, at, locked) in l {
        still |= *locked;
        match wish {
            Wish::Lock => return Some(Left { kind: Kind::Rigid, o: at.0, z: at.1 }),
            Wish::Line => {
                hold(at.1);
                let x = at.1.cross(if at.1.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalized()?;
                stop(x);
                stop(at.1.cross(x));
                match &line { None => line = Some(*at), Some(b) if one_line(at, b) => {} Some(_) => still = true }
            }
            Wish::Plane | Wish::Gap => { hold(at.1); stop(at.1); }
            Wish::Lean => hold(at.1),
        }
    }
    if still { turn = Turn::No; }
    let o = line.map_or(l.first()?.1.0, |l| l.0);
    // The direction that is left to shift along, or the one that is not.
    let free = |stops: &[Vec3]| match stops { [a, b] => a.cross(*b).normalized(), _ => None };
    Some(match (turn, stops.len()) {
        (Turn::No, 3) => Left { kind: Kind::Rigid, o, z: l[0].1.1 },
        (Turn::No, 2) => Left { kind: Kind::Sliding, o, z: free(&stops)? },
        (Turn::About(z), 3) => { line?; Left { kind: Kind::Turning, o, z } }
        (Turn::About(z), 2) if along(free(&stops)?, z) => Left { kind: Kind::Cylinder, o, z },
        (Turn::About(z), 1) if along(stops[0], z) => Left { kind: Kind::Flat, o, z },
        _ => return None,
    })
}
fn alike(a: &Left, b: &Left) -> bool {
    a.kind == b.kind && match a.kind { Kind::Rigid => true, Kind::Sliding | Kind::Flat => along(a.z, b.z), _ => one_line(&(a.o, a.z), &(b.o, b.z)) }
}

const SEVERAL: &str = word!("Several places on the two parts fit, and the file does not say which is meant.");
const NOWHERE: &str = word!("What it holds could not be found on the two parts.");
/// The joint that a few mates make together: whatever is meant by each, it has to come out the same.
fn joined(mates: &[&Mate]) -> Result<Left, &'static str> {
    if mates.iter().any(|m| m.at.is_empty()) { return Err(NOWHERE); }
    if mates.iter().map(|m| m.at.len() as f64).product::<f64>() > 3000.0 { return Err(SEVERAL); }
    let (mut found, mut free): (Option<Left>, bool) = (None, false);
    let mut pick = vec![0usize; mates.len()];
    loop {
        // Two mates never say the same thing twice, as far as there is another choice.
        let twice = (0..pick.len()).any(|i| (0..i).any(|k| mates[i].wish == mates[k].wish && match mates[i].wish { Wish::Line => one_line(&mates[i].at[pick[i]], &mates[k].at[pick[k]]), Wish::Plane | Wish::Gap => one_plane(&mates[i].at[pick[i]], &mates[k].at[pick[k]]), _ => false }));
        let same_place = |m: &Mate| m.at.len() == 1;
        if !twice || mates.iter().all(|m| same_place(m)) {
            let said: Vec<(Wish, Place3, bool)> = mates.iter().zip(&pick).map(|(m, p)| (m.wish, m.at[*p], m.still)).collect();
            match (left(&said), &found) { (None, _) => free = true, (Some(l), None) => found = Some(l), (Some(l), Some(f)) => if !alike(&l, f) { return Err(SEVERAL) } }
        }
        let Some(i) = (0..pick.len()).find(|i| pick[*i] + 1 < mates[*i].at.len()) else { break };
        pick[i] += 1;
        pick[..i].fill(0);
    }
    match found { Some(l) if !free => Ok(l), Some(_) => Err(SEVERAL), None => Err(word!("There is no joint here yet that leaves what it leaves.")) }
}

/// All mates of an assembly, as far as they make joints.
pub fn read(ir: &CadIr, designs: &[Design], stood: &[Stood]) -> Vec<Join> {
    let sums = Sums::new(ir);
    let mut out = vec![];
    let mut faces: HashMap<Way, Faces> = HashMap::new();
    let mut pairs: Vec<([Way; 2], Vec<Mate>)> = vec![];
    for f in &ir.design.features {
        let Op::Joint(j) = &f.definition.operation else { continue };
        if matches!(j.kind, JointKind::Motion { .. }) || f.suppressed.as_ref().is_some_and(|s| sums.is(s)) { continue; }
        let name = f.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| word!("Mate").into());
        let mut no = |why| out.push(Join::No { name: name.clone(), why });
        let Some(wish) = wish(&name, &j.kind) else { no(word!("There is no such joint here yet.")); continue };
        let (Some(a), Some(b)) = (side(&j.connectors[0]), side(&j.connectors[1])) else { no(word!("It is not known which component it holds.")); continue };
        let spot = |w: &Way| if w.is_empty() { Frame::new(Vec3::ZERO, Vec3::Z, Vec3::X) } else { stood.iter().find(|s| s.way == *w).and_then(place) };
        let (Some(pa), Some(pb)) = (spot(&a.0), spot(&b.0)) else { no(word!("What it holds is not in this assembly.")); continue };
        if a.0 == b.0 { continue; }
        let world = |f: &Frame, p: Option<Place3>| p.map(|p| (f.to_world(p.0), f.dir_to_world(p.1)));
        let (sa, sb) = (world(&pa, a.1), world(&pb, b.1));
        for w in [&a.0, &b.0] { if !w.is_empty() && !faces.contains_key(w) { faces.insert(w.clone(), Faces::of(w, designs, stood)); } }
        if [&a.0, &b.0].iter().any(|w| faces.get(*w).is_some_and(|f| f.lines.is_empty() && f.planes.is_empty())) { no(word!("A part that it holds is missing.")); continue; }
        let none = Faces::default();
        let (fa, fb) = (faces.get(&a.0).unwrap_or(&none), faces.get(&b.0).unwrap_or(&none));
        let at = found(wish, j, &sums, (sa, sb), (fa, fb), pa.origin());
        let still = j.native_options.iter().any(|(k, v)| k.as_str().ends_with("lock_rotation") && matches!(v, NativeOption::Bool(b) if sums.is(b)));
        if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("mate {name} {wish:?} {:?} {:?}: {} and {} lines, {} and {} planes, {} fit; said {sa:?} {sb:?}", a.0, b.0, fa.lines.len(), fb.lines.len(), fa.planes.len(), fb.planes.len(), at.len()); }
        let mate = Mate { name, wish, at, still };
        let (x, y) = (a.0, b.0);
        match pairs.iter_mut().find(|p| p.0 == [x.clone(), y.clone()] || p.0 == [y.clone(), x.clone()]) { Some(p) => p.1.push(mate), None => pairs.push(([x, y], vec![mate])) }
    }
    for (ways, mates) in pairs {
        let name = mates.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ");
        let made = joined(&mates.iter().collect::<Vec<_>>()).and_then(|l| {
            let x = l.z.cross(if l.z.x.abs() < 0.9 { Vec3::X } else { Vec3::Y });
            let f = Frame::new(l.o, l.z, x).ok_or(NOWHERE)?;
            let mut sides = ways.iter().map(|w| {
                let at = if w.is_empty() { Some(f) } else { stood.iter().find(|s| s.way == *w).and_then(place).and_then(|p| Frame::new(p.to_local(f.origin()), p.dir_to_local(f.z()), p.dir_to_local(f.x()))) };
                at.map(|at| Side { way: w.clone(), at }).ok_or(NOWHERE)
            });
            let (Some(a), Some(b)) = (sides.next(), sides.next()) else { return Err(NOWHERE) };
            Ok(Join::Two { name: name.clone(), kind: l.kind, axes: [2, 0], sides: Box::new([a?, b?]), reach: Default::default() })
        });
        match made { Ok(j) => out.push(j), Err(why) => out.extend(mates.into_iter().map(|m| Join::No { name: m.name, why })) }
    }
    out
}

/// Where a mate may be.
fn found(wish: Wish, j: &Joint, sums: &Sums, said: (Option<Place3>, Option<Place3>), (a, b): (&Faces, &Faces), o: Vec3) -> Vec<Place3> {
    if wish == Wish::Lock { return vec![(o, Vec3::Z)]; }
    let gap = match &j.kind { JointKind::Distance { distance: Some(d), .. } | JointKind::Coincident { offset: Some(d) } => sums.len(d).map(|d| d.v.abs()), JointKind::Coincident { .. } => Some(0.0), _ => None };
    let lines = |l: Option<Place3>, f: &Faces| l.map_or_else(|| f.lines.clone(), |l| vec![l]);
    let planes = |l: Option<Place3>, f: &Faces| l.map_or_else(|| f.planes.clone(), |l| vec![l]);
    let mut out: Vec<Place3> = vec![];
    match wish {
        Wish::Line => { let l = lines(said.1, b); for p in lines(said.0, a) { if l.iter().any(|q| one_line(&p, q)) && !out.iter().any(|q| one_line(q, &p)) { out.push(p); } } }
        Wish::Plane | Wish::Gap => {
            let l = planes(said.1, b);
            for p in planes(said.0, a) {
                let near = |q: &Place3| along(p.1, q.1) && { let d = (p.0 - q.0).dot(q.1).abs(); match gap { Some(g) => (d - g).abs() < FAR, None => wish == Wish::Gap || d < FAR } };
                if l.iter().any(near) && !out.iter().any(|q| one_plane(q, &p)) { out.push(p); }
            }
            // Only the direction counts for what is left, not which of several planes it is.
            let mut seen: Vec<Vec3> = vec![];
            out.retain(|p| { let new = !seen.iter().any(|d| along(*d, p.1)); if new { seen.push(p.1); } new });
        }
        Wish::Lean => if let (Some(p), Some(q)) = said { if along(p.1, q.1) { out.push(p); } else if square(p.1, q.1) { /* one turn is left, about a direction that no joint of ours has */ } }
            else {
                let dirs = |f: &Faces, s: Option<Place3>| -> Vec<Place3> { let mut v: Vec<Place3> = vec![]; for p in s.map_or_else(|| f.planes.clone(), |s| vec![s]) { if !v.iter().any(|q| along(q.1, p.1)) { v.push(p); } } v };
                let l = dirs(b, said.1);
                out = dirs(a, said.0).into_iter().filter(|p| l.iter().any(|q| along(p.1, q.1))).collect();
            },
        Wish::Lock => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const O: Vec3 = Vec3::ZERO;
    fn mate(wish: Wish, at: &[Place3]) -> Mate { Mate { name: "M".into(), wish, at: at.to_vec(), still: false } }
    fn of(l: &[Mate]) -> Result<Left, &'static str> { joined(&l.iter().collect::<Vec<_>>()) }
    fn far(x: f64) -> Vec3 { Vec3::new(x, 0.0, 0.0) }

    #[test]
    fn mates_leave_what_a_joint_leaves() {
        let kind = |l: &[Mate]| of(l).map(|l| l.kind);
        let line = || mate(Wish::Line, &[(far(5.0), Vec3::Z)]);
        assert_eq!(kind(&[line()]), Ok(Kind::Cylinder));
        // a screw in its hole, with its head on the plate
        let l = of(&[line(), mate(Wish::Plane, &[(O, Vec3::Z)])]).unwrap();
        assert!(l.kind == Kind::Turning && one_line(&(l.o, l.z), &(far(5.0), Vec3::Z)));
        assert_eq!(kind(&[line(), mate(Wish::Plane, &[(O, Vec3::Z)]), mate(Wish::Lean, &[(O, Vec3::X)])]), Ok(Kind::Rigid));
        assert_eq!(kind(&[line(), mate(Wish::Plane, &[(O, Vec3::Y)])]), Ok(Kind::Sliding));
        // two rods in two bushes
        let l = of(&[line(), mate(Wish::Line, &[(far(25.0), Vec3::Z)])]).unwrap();
        assert!(l.kind == Kind::Sliding && along(l.z, Vec3::Z));
        assert_eq!(kind(&[mate(Wish::Plane, &[(O, Vec3::Z)])]), Ok(Kind::Flat));
        assert_eq!(kind(&[mate(Wish::Plane, &[(O, Vec3::Z)]), mate(Wish::Gap, &[(O, Vec3::X)])]), Ok(Kind::Sliding));
        assert_eq!(kind(&[Vec3::X, Vec3::Y, Vec3::Z].map(|n| mate(Wish::Plane, &[(O, n)]))), Ok(Kind::Rigid));
        assert_eq!(kind(&[mate(Wish::Lock, &[(O, Vec3::Z)])]), Ok(Kind::Rigid));
        assert_eq!(kind(&[Mate { still: true, ..line() }]), Ok(Kind::Sliding));
        assert!(kind(&[mate(Wish::Lean, &[(O, Vec3::X)])]).is_err());
    }

    #[test]
    fn what_is_meant_only_matters_where_it_makes_a_difference() {
        let holes = [(far(0.0), Vec3::Z), (far(10.0), Vec3::Z), (far(20.0), Vec3::Z)];
        assert_eq!(of(&[mate(Wish::Line, &holes)]), Err(SEVERAL));
        // two of them hold it still, whichever two
        assert_eq!(of(&[mate(Wish::Line, &holes), mate(Wish::Line, &holes), mate(Wish::Plane, &[(O, Vec3::Z)])]).map(|l| l.kind), Ok(Kind::Rigid));
        assert_eq!(of(&[mate(Wish::Line, &[])]), Err(NOWHERE));
    }

    #[test]
    fn a_mate_is_known_by_its_kind_or_its_name() {
        let n = |s: &str| wish(s, &JointKind::Native(cadmpeg_core::text::NonBlankString::new("sldprt:unread").unwrap()));
        assert_eq!([n("同心13"), n("Coincident4"), n("距离1"), n("锁定2"), n("平行1"), n("齿轮配合3")], [Some(Wish::Line), Some(Wish::Plane), Some(Wish::Gap), Some(Wish::Lock), Some(Wish::Lean), None]);
        assert_eq!(wish("同心13", &JointKind::Parallel), Some(Wish::Lean));
    }
}
