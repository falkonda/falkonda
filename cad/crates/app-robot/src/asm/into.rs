//! From a robot to an assembly.
use ecad_say::{Said, say, word};
use super::{heft, large};
use crate::{Drives, Kind, Link, MM, Piece, Robot, Shape, beside, skin};
use app_doc::assembly::{Assembly, Comp, Of, Pose};
use app_doc::robot::{self as doc, Form, Limb, Muscle, Touch};
use app_doc::stepfile::Said as Body3;
use app_doc::steps::{Blend, File, Move, MESH, Num, Round3, Simple, Solid, To};
use app_doc::{Body as Name, Does, Part, Project, Wear, What};
use app_joint::{CompId, Connector, JointId, Kind as Way};
use kern_math::Vec3;
use kern_occt::kern_mesh;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

/// What became of a robot.
pub struct Come {
    pub project: Project,
    /// The number of the assembly in it.
    pub asm: u32,
    /// What of the file is not there, in sentences.
    pub notes: Vec<Said>,
}

fn byte(c: [f64; 4]) -> Wear { Wear::Paint([0, 1, 2].map(|i| (c[i].clamp(0.0, 1.0) * 255.0).round() as u8)) }
/// Single precision is plenty for triangles, and packs into half of the space.
fn round(p: Vec3) -> Vec3 { Vec3::new(f64::from(p.x as f32), f64::from(p.y as f32), f64::from(p.z as f32)) }

/// A step that only holds triangles, and what they are called. They are as they stand in the link.
fn nets(p: &Piece, file: &PathBuf, scale: [f64; 3], seen: &HashMap<PathBuf, Result<app_mesh::Meshes, Said>>) -> Option<(Arc<String>, Vec<Body3>)> {
    let Some(Ok(m)) = seen.get(file) else { return None };
    let at = large(&p.at);
    let mut m = m.clone();
    let over = scale[0] * scale[1] * scale[2] < 0.0;
    for b in &mut m.bodies {
        for c in &mut b.mesh.corners { *c = round(at.point(Vec3::new(c.x * scale[0], c.y * scale[1], c.z * scale[2]) * MM)); }
        if over { for t in &mut b.mesh.triangles { t.swap(1, 2); } }
    }
    let d = app_mesh::kept(&m, 1.0)?;
    let said = d.solids.iter().map(|(b, count)| Body3 { name: m.bodies[*b].name.clone(), color: Some(p.color.map_or_else(|| Wear::Paint(m.bodies[*b].color.unwrap_or([178, 178, 178])), byte)), faces: vec![], count: *count, stuff: None }).collect();
    Some((Arc::new(MESH.to_string() + &d.text), said))
}
/// A simple shape as steps with numbers that can be changed.
fn simple(part: &mut Part, p: &Piece) {
    let n = |v: f64| Num::from(v * MM);
    let mut add = |d: Does, name: &str| { let id = part.add(d); if let Some(s) = part.step_mut(id) { s.name = name.into(); } id };
    let tube = |r: f64, l: f64| Does::Simple(Simple { shape: app_doc::steps::Outline::Circle, d: n(2.0 * r), h: n(l), to: To::Both, result: Blend::New, ..Simple::default() });
    let ball = |r: f64, z: f64, result: Blend| Does::Solid(Solid { shape: Round3::Ball, d: n(2.0 * r), z: n(z), result, ..Solid::default() });
    let called = |s: &'static str| if p.name.is_empty() { s.to_string() } else { p.name.clone() };
    let id = match p.shape {
        Shape::Box([w, l, h]) => add(Does::Simple(Simple { w: n(w), l: n(l), h: n(h), to: To::Both, result: Blend::New, ..Simple::default() }), &called(word!("Box"))),
        Shape::Cylinder { r, l } => add(tube(r, l), &called(word!("Cylinder"))),
        Shape::Ball { r } => add(ball(r, 0.0, Blend::New), &called(word!("Ball"))),
        Shape::Capsule { r, l } => { let id = add(tube(r, l), &called(word!("Capsule"))); for z in [l / 2.0, -l / 2.0] { add(ball(r, z, Blend::Join), word!("End")); } id }
        // a ball that is as wide as the unit it is stretched from
        Shape::Ellipsoid(_) => add(ball(0.05, 0.0, Blend::New), &called(word!("Ellipsoid"))),
        Shape::Mesh { .. } => return,
    };
    let body = Name { step: id, piece: 0 };
    let whole = Move { bodies: vec![body], ..Move::default() };
    let mut moves = vec![];
    if let Shape::Ellipsoid([x, y, z]) = p.shape { let s = |v: f64| Num::from(v / 0.05 * 100.0); moves.push(Move { each: true, sx: s(x), sy: s(y), sz: s(z), ..whole.clone() }); }
    // it turns about x, then y, then z, and the last of them brings it to its place
    let [a, b, c] = { let a = crate::xml::angles(&p.at); [a.x, a.y, a.z] }.map(|a| { let d = a.to_degrees(); let near = (d * 1e9).round() / 1e9; if (d - near).abs() < 1e-11 { near } else { d } });
    for (turn, axis) in [(a, app_doc::steps::Axis::X), (b, app_doc::steps::Axis::Y), (c, app_doc::steps::Axis::Z)] { if turn != 0.0 { moves.push(Move { axis, turn: Num::from(turn), ..whole.clone() }); } }
    if p.at.at != Vec3::ZERO { if moves.is_empty() { moves.push(whole); } if let Some(m) = moves.last_mut() { (m.x, m.y, m.z) = (n(p.at.at.x), n(p.at.at.y), n(p.at.at.z)); } }
    for m in moves { add(Does::Move(m), word!("Place")); }
    part.set_wear(body, Some(byte(p.color.unwrap_or([0.7, 0.7, 0.7, 1.0]))));
}

/// The part that a link looks like. None if it has no look, or none of its files is there.
fn look(l: &Link, seen: &HashMap<PathBuf, Result<app_mesh::Meshes, Said>>) -> Option<Part> {
    // two hundred legs share one part, so it is called after the file and not after one of them
    let name = l.looks.iter().find_map(|p| if let Shape::Mesh { file, .. } = &p.shape { file.file_stem().map(|s| s.to_string_lossy().into_owned()) } else { None }).filter(|_| l.looks.len() == 1).unwrap_or_else(|| l.name.clone());
    let mut part = Part::new(&name);
    part.from_file();
    for p in &l.looks {
        let Shape::Mesh { file, scale } = &p.shape else { simple(&mut part, p); continue };
        let Some((data, said)) = nets(p, file, *scale, seen) else { continue };
        let id = part.add(Does::File(File { name: file.file_name().unwrap_or_default().to_string_lossy().into_owned(), data, seen: true }));
        part.name_solids(id, &said);
    }
    part.now = part.steps.len();
    (!part.steps.is_empty()).then_some(part)
}

/// Makes an assembly of a robot, with a part for everything that looks different.
pub fn into(r: &Robot) -> Result<Come, Said> {
    r.check()?;
    let name = if r.name.trim().is_empty() { word!("Robot") } else { r.name.trim() };
    let mut notes = r.notes.clone();
    // each file is read once, all at the same time
    let mut files: Vec<PathBuf> = r.links.iter().flat_map(|l| l.looks.iter().chain(&l.hits)).filter_map(|p| if let Shape::Mesh { file, .. } = &p.shape { Some(file.clone()) } else { None }).collect();
    files.sort();
    files.dedup();
    let seen: HashMap<PathBuf, Result<app_mesh::Meshes, Said>> = files.into_par_iter().map(|f| { let m = skin::load(r, &f); (f, m) }).collect();
    let mut lost: Vec<_> = seen.iter().filter_map(|(f, m)| m.as_ref().err().map(|e| (f.file_name().unwrap_or_default().to_string_lossy().into_owned(), e))).collect();
    lost.sort();
    if let Some((f, e)) = lost.first() { notes.push(if lost.len() == 1 { say!("{f} is left out: {e}.") } else { say!("{} files with shapes are left out, such as {f}: {e}.", lost.len()) }); }

    let mut all = Project::new(name);
    let key = |l: &Link| format!("{:?}", l.looks);
    let mut firsts: Vec<(String, usize)> = vec![];
    for (i, l) in r.links.iter().enumerate() { let k = key(l); if !l.looks.is_empty() && !firsts.iter().any(|f| f.0 == k) { firsts.push((k, i)); } }
    let made: Vec<Option<Part>> = firsts.par_iter().map(|(_, i)| look(&r.links[*i], &seen)).collect();
    let mut parts: HashMap<String, u32> = HashMap::new();
    for ((k, _), p) in firsts.into_iter().zip(made) {
        let Some(mut p) = p else { continue };
        p.name = crate::free(&p.name, |n| all.items.iter().any(|i| i.name() == n));
        parts.insert(k, all.add(What::Part(p)));
    }

    // where it stands: as the file has it at home, or with all joints at 0, if they get there
    let mut q = r.zero();
    if let Some(s) = r.stances.iter().find(|s| s.name.to_lowercase().contains("home")).or(r.stances.first()) { for (j, v) in &s.at { if q[*j].len() == v.len() { q[*j] = v.clone(); } } }
    let (lo, hi) = (|j: &crate::Joint| j.lo.unwrap_or(f64::NEG_INFINITY), |j: &crate::Joint| j.hi.unwrap_or(f64::INFINITY));
    for (q, j) in q.iter_mut().zip(&r.joints) { if let [v] = &mut q[..] && lo(j) <= hi(j) { *v = v.clamp(lo(j), hi(j)); } }
    r.along(&mut q);
    let at = r.places(&q);

    let mut a = Assembly::new(name);
    let mut comps: Vec<CompId> = vec![];
    let roots = r.roots();
    for (i, l) in r.links.iter().enumerate() {
        let of = parts.get(&key(l)).map_or(Of::Group, |p| Of::Part(*p));
        let id = a.insert(&l.name, Comp { of, ..Comp::default() }, large(&at[i]));
        // one without a shape is still a place that others want to know
        a.mech.set_hollow(id, false).ok();
        let loose = r.loose.contains(&i);
        a.mech.set_ground(id, roots.contains(&i) && !loose).ok();
        if loose { a.runs.loose.push(id.number()); }
        let touch = l.hits.iter().filter_map(|p| {
            let form = match &p.shape {
                Shape::Box(s) => Form::Box(s.map(|v| v * MM)), Shape::Cylinder { r, l } => Form::Cylinder([r * MM, l * MM]), Shape::Capsule { r, l } => Form::Capsule([r * MM, l * MM]), Shape::Ball { r } => Form::Ball(r * MM), Shape::Ellipsoid(s) => Form::Egg(s.map(|v| v * MM)),
                Shape::Mesh { file, scale } => {
                    let m = skin::one(seen.get(file)?.as_ref().ok()?, scale.map(|s| s * MM));
                    let data = kern_mesh::pack(&kern_mesh::Mesh::new(m.corners.into_iter().map(round).collect(), m.triangles).joined());
                    let n = a.robot.nets.iter().find(|n| **n.1 == data).map(|n| *n.0).unwrap_or_else(|| { let n = a.robot.nets.keys().last().map_or(1, |n| n + 1); a.robot.nets.insert(n, Arc::new(data)); n });
                    Form::Net(n)
                }
            };
            let at = large(&p.at);
            Some(Touch { name: p.name.clone(), form, at: [at.at.x, at.at.y, at.at.z], turn: at.turn, grip: p.grip })
        }).collect();
        a.robot.set_limb(id.number(), Limb { heft: l.heavy.as_ref().map(heft), touch: Some(touch), own: true, between: l.between });
        comps.push(id);
    }
    let mut ids: Vec<Option<JointId>> = vec![];
    for j in &r.joints {
        let axis = j.axis.normalized().unwrap_or(Vec3::Z);
        let (kind, z, x) = match j.kind {
            Kind::Free => { ids.push(None); continue }
            Kind::Fixed => (Way::Rigid, Vec3::Z, Vec3::X),
            Kind::Turn => (Way::Turning, axis, beside(axis).0),
            Kind::Slide => (Way::Sliding, axis, beside(axis).0),
            Kind::Ball => (Way::Ball, Vec3::Z, Vec3::X),
            Kind::Plane => (Way::Flat, axis, beside(axis).0),
            Kind::Screw { pitch } => (Way::Screw { pitch: pitch * MM }, axis, beside(axis).0),
        };
        let to = large(&j.at);
        let on = j.on * MM;
        let mut ask = kind.between(Connector::new(comps[j.parent], to.point(on), to.dir(z), to.dir(x)), Connector::new(comps[j.child], on, z, x)).name(a.free_joint(&j.name)).flip(false).start(0.0);
        let unit = unit(j.kind);
        if j.free() == 1 {
            let (mut lo, mut hi) = (j.lo.map(|v| v * unit), j.hi.map(|v| v * unit));
            if let (Some(l), Some(h)) = (lo, hi) && l > h { notes.push(say!("The limits of {} are the wrong way round, so it has none.", j.name)); (lo, hi) = (None, None); }
            ask = ask.limits_of(0, lo, hi);
        }
        let id = a.mech.tie(ask).map_err(|e| say!("{}: {}", j.name, e.why))?;
        let motors = r.motors.iter().filter(|m| m.joint == ids.len()).map(|m| doc::Motor { name: m.name.clone(), does: match m.does { Drives::Force => doc::Drives::Force, Drives::Place { kp, kv } => doc::Drives::Place([kp, kv]), Drives::Speed { kv } => doc::Drives::Speed(kv) }, gear: m.gear, told: m.told, force: m.force }).collect();
        a.robot.set_muscle(id.number(), Muscle { force: j.force, speed: j.speed, damping: j.damping, rubs: j.rubs, armature: j.armature, spring: j.spring, rest: j.rest, motors });
        ids.push(Some(id));
    }
    for (i, j) in r.joints.iter().enumerate() {
        let Some((of, by, plus)) = j.follows else { continue };
        let (Some(from), Some(to)) = (ids[of], ids[i]) else { continue };
        let (f, t) = (unit(r.joints[of].kind), unit(j.kind));
        // it may stop the other one early, but not hold it where it is: then its own limits are meant for something else
        let (l, d) = (&r.joints[of], j);
        let span = |a: Option<f64>, b: Option<f64>| (a.unwrap_or(-10.0), b.unwrap_or(10.0));
        let (lo, hi) = span(l.lo, l.hi);
        let (x, y) = span(d.lo, d.hi);
        let (x, y) = if by == 0.0 { (lo, hi) } else { let (x, y) = ((x - plus) / by, (y - plus) / by); (x.min(y), x.max(y)) };
        if hi > lo && y.min(hi) - x.max(lo) < 0.5 * (hi - lo) && a.mech.set_limits(to, None, None).is_ok() { notes.push(say!("{} goes along with {} and would hold it almost still by its own limits, so it has none.", j.name, l.name)); }
        if let Err(e) = a.mech.link(from, to, by * t / f, Some(plus * t)) { notes.push(say!("{} does not go along with {}: {}", j.name, r.joints[of].name, e.why)); }
    }
    for l in &r.loops {
        let side = |k: usize| { let p = large(&l.at[k]); Connector::new(comps[[l.a, l.b][k]], p.at, p.dir(Vec3::Z), p.dir(Vec3::X)) };
        let kind = if l.turns { Way::Turning } else if l.firm { Way::Rigid } else { Way::Ball };
        let ask = kind.between(side(0), side(1)).name(a.free_joint(if l.name.is_empty() { "Loop" } else { &l.name })).flip(false).start(0.0);
        a.mech.tie(ask).map_err(|e| say!("{}: {}", l.name, e.why))?;
    }
    for s in &r.stances {
        let mut p: BTreeMap<(u32, u32), f64> = BTreeMap::new();
        for (j, v) in &s.at { if let Some(id) = ids[*j] { let k = r.joints[*j].kind; for (i, v) in v.iter().enumerate() { p.insert((id.number(), i as u32), v * if k == Kind::Plane { if i < 2 { MM } else { DEG } } else { unit(k) }); } } }
        a.poses.push(Pose { name: s.name.clone(), at: p, ..Pose::default() });
    }
    for (x, y) in &r.apart { let (x, y) = (comps[*x].number(), comps[*y].number()); a.meant.insert((x.min(y), x.max(y))); }
    let asm = all.add(What::Assembly(a));
    Ok(Come { project: all, asm, notes })
}
const DEG: f64 = 180.0 / std::f64::consts::PI;
/// Radians or metres as degrees or millimetres.
fn unit(k: Kind) -> f64 { if k == Kind::Slide { MM } else { DEG } }
