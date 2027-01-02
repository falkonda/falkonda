//! SDF, the models of Gazebo.
//!
//! Every place in it may be told from any other thing, so all of them are worked out from the model first. Unlike the others it knows joints
//! that close a loop; here those stand in [`Robot::loops`].
use ecad_say::{Said, say};
use crate::urdf::app_joint_unit;
use crate::xml::*;
use crate::{Drives, Heavy, Joint, Kind, Link, Loop, Motor, NOTHING, Piece, Robot, Shape, pack};
use app_joint::Place;
use kern_math::Vec3;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

/// A place, and what it is told from, if that is said.
fn pose(n: N<'_, '_>) -> Result<(Place, Option<String>), Said> {
    let Some(p) = kid(n, "pose") else { return Ok((Place::HOME, None)) };
    let to = p.attribute("relative_to").or(p.attribute("frame")).filter(|s| !s.is_empty()).map(String::from);
    let t = p.text().unwrap_or_default();
    if t.trim().is_empty() { return Ok((Place::HOME, to)); }
    let v = numbers(t).ok_or_else(|| say!("\"{}\" is no place", t.trim()))?;
    let k = if p.attribute("degrees").is_some_and(|d| d == "true" || d == "1") { std::f64::consts::PI / 180.0 } else { 1.0 };
    let quat = p.attribute("rotation_format") == Some("quat_xyzw");
    Ok((match v[..] { [x, y, z, a, b, c] if !quat => rpy(Vec3::new(x, y, z), Vec3::new(a, b, c) * k), [x, y, z, a, b, c, w] if quat => Place { at: Vec3::new(x, y, z), turn: app_joint_unit([w, a, b, c]) }, _ => return Err(say!("\"{}\" is no place", t.trim())) }, to))
}

fn shape(n: N<'_, '_>, base: &Path) -> Result<Shape, Said> {
    let g = kid(n, "geometry").and_then(|g| g.children().find(N::is_element)).ok_or(say!("it has no shape"))?;
    let need = |k: &'static str| real(g, k).ok_or_else(|| say!("its {k} is missing"));
    let row = |k: &'static str| text(g, k).and_then(three).map(|v| [v.x, v.y, v.z]).ok_or_else(|| say!("its {k} is missing"));
    Ok(match g.tag_name().name() {
        "box" => Shape::Box(row("size")?),
        "cylinder" => Shape::Cylinder { r: need("radius")?, l: need("length")? },
        "capsule" => Shape::Capsule { r: need("radius")?, l: need("length")? },
        "sphere" => Shape::Ball { r: need("radius")? },
        "ellipsoid" => Shape::Ellipsoid(row("radii")?),
        "mesh" => {
            if kid(g, "submesh").is_some() { return Err(say!("only a piece of a file is meant, and that is not known here")); }
            Shape::Mesh { file: pack::find(text(g, "uri").ok_or("its file is not named")?, base), scale: row("scale").unwrap_or([1.0; 3]) }
        }
        "plane" => return Err(say!("an endless plane is no part")),
        o => return Err(say!("the shape \"{o}\" is not known")),
    })
}

fn is_world(r: &Robot, l: usize) -> bool { let k = &r.links[l]; k.name == "world" && k.looks.is_empty() && k.hits.is_empty() && k.heavy.is_none() && r.holds(l).is_none() && !r.loose.contains(&l) }
const JOINT: &str = "\u{1}";
/// What was found in one model, with all names as they are from outside.
#[derive(Default)]
struct Found { robot: Robot, places: HashMap<String, Place>, joints: Vec<Tie>, held: bool }
struct Tie { name: String, kind: String, parent: String, child: String, at: Place, axis: [Option<Axis>; 2], pitch: f64, gear: f64 }
#[derive(Clone, Default)]
struct Axis { way: Vec3, lo: Option<f64>, hi: Option<f64>, force: Option<f64>, speed: Option<f64>, damping: f64, rubs: f64, spring: f64, rest: f64, along: Option<(String, f64, f64)> }

fn axis(a: N<'_, '_>, joint: &Place, model: &Place, old: bool, frame: &dyn Fn(&str) -> Option<Place>) -> Result<Axis, Said> {
    let x = kid(a, "xyz");
    let v = match x.and_then(|x| x.text()) { Some(t) => three(t).ok_or_else(|| say!("\"{}\" are not three numbers", t.trim()))?, None => Vec3::Z };
    let v = v.normalized().ok_or(say!("its axis has no direction"))?;
    let flag = text(a, "use_parent_model_frame").map(|t| t == "true" || t == "1");
    let way = match x.and_then(|x| x.attribute("expressed_in")).filter(|e| !e.is_empty()) {
        Some(e) => frame(e).ok_or_else(|| say!("{e} is not there"))?.dir(v),
        None if flag.unwrap_or(old) => model.dir(v),
        None => joint.dir(v),
    };
    let (l, d) = (kid(a, "limit"), kid(a, "dynamics"));
    let lim = |k: &'static str| l.and_then(|l| real(l, k)).and_then(finite);
    let dyn_ = |k: &'static str| d.and_then(|d| real(d, k)).and_then(finite).unwrap_or(0.0);
    let along = kid(a, "mimic").and_then(|m| { let r = real(m, "reference").unwrap_or(0.0); let k = real(m, "multiplier").unwrap_or(1.0); Some((m.attribute("joint")?.to_string(), k, real(m, "offset").unwrap_or(0.0) - k * r)) });
    let ends = |v: Option<f64>| v.filter(|v| v.abs() < 1e12);
    Ok(Axis { way, lo: ends(lim("lower")), hi: ends(lim("upper")), force: lim("effort").filter(|v| *v > 0.0), speed: lim("velocity").filter(|v| *v > 0.0), damping: dyn_("damping"), rubs: dyn_("friction"), spring: dyn_("spring_stiffness"), rest: dyn_("spring_reference"), along })
}

/// One model with all that is in it. `pre` comes before its names, `world` is where it stands.
fn model(m: N<'_, '_>, version: f64, pre: &str, world: &Place, base: &Path, deep: u32, out: &mut Found) -> Result<(), Said> {
    if deep > 12 { return Err(say!("its models lie in each other without an end")); }
    let full = |n: &str| format!("{pre}{n}");
    let mut inner: Vec<(String, (Place, Option<String>))> = vec![];
    for t in ["link", "frame", "model"] { for l in kids(m, t) { let (p, to) = pose(l)?; let to = to.or_else(|| if t == "frame" { l.attribute("attached_to").filter(|s| !s.is_empty()).map(String::from) } else { None }); inner.push((l.attribute("name").unwrap_or_default().into(), (p, to))); } }
    for j in kids(m, "joint") {
        let (p, to) = pose(j)?;
        // a joint is told from its child
        let n = j.attribute("name").unwrap_or_default();
        // old files have joints that are called like a link
        inner.push((if inner.iter().any(|i| i.0 == n) { format!("{n}{JOINT}") } else { n.into() }, (p, to.or_else(|| text(j, "child").map(String::from)))));
    }
    let known: HashMap<&str, &(Place, Option<String>)> = inner.iter().map(|(n, p)| (n.as_str(), p)).collect();
    // models in models come first: others may be told from what is in them
    let done = |out: &Found, n: &str| -> Option<Place> {
        let (mut at, mut now, mut left) = (Place::HOME, n.to_string(), 100);
        loop {
            if now.is_empty() || now == "__model__" { return Some(at.then(world)); }
            if now == "world" { return Some(at); }
            if let Some((p, to)) = known.get(now.as_str()) { at = at.then(p); now = to.clone().unwrap_or_default(); left -= 1; if left == 0 { return None; } continue; }
            return out.places.get(&full(&now)).map(|p| at.then(p));
        }
    };
    for n in kids(m, "model") {
        let name = n.attribute("name").unwrap_or_default();
        let at = done(out, name).ok_or_else(|| say!("the place of {name} is told from something that is not there"))?;
        out.places.insert(full(name), at);
        model(n, version, &format!("{}::", full(name)), &at, base, deep + 1, out)?;
    }
    for i in kids(m, "include") {
        let Some(u) = text(i, "uri") else { continue };
        let folder = pack::find(u, base);
        let file = [folder.clone(), folder.join("model.sdf")].into_iter().find(|f| f.is_file());
        let Some(t) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) else { out.robot.note(say!("{u}, which belongs to it, was not found.")); continue };
        let d = open(&t)?;
        let v = d.root_element().attribute("version").and_then(number).unwrap_or(version);
        let Some(q) = kid(d.root_element(), "model") else { continue };
        let name = text(i, "name").or(q.attribute("name")).unwrap_or_default();
        let (p, to) = pose(i)?;
        let from = done(out, to.as_deref().unwrap_or("")).ok_or_else(|| say!("the place of {name} is told from something that is not there"))?;
        let own = pose(q)?.0;
        let at = if kid(i, "pose").is_some() { p.then(&from) } else { own.then(&from) };
        out.places.insert(full(name), at);
        let pre = if text(i, "merge") == Some("true") || i.attribute("merge") == Some("true") { pre.to_string() } else { format!("{}::", full(name)) };
        model(q, v, &pre, &at, file.as_deref().and_then(Path::parent).unwrap_or(base), deep + 1, out)?;
    }
    for (n, _) in &inner { let p = done(out, n).ok_or_else(|| say!("the place of {n} is told from something that is not there"))?; out.places.insert(full(n), p); }
    out.held |= text(m, "static").is_some_and(|t| t == "true" || t == "1");
    for l in kids(m, "link") {
        let name = l.attribute("name").filter(|n| !n.is_empty()).ok_or(say!("a link has no name"))?;
        if out.robot.link(&full(name)).is_some() { return Err(say!("two links are called {}", full(name))); }
        let here = out.places[&full(name)];
        // what is in a link is told from it, unless something else is named
        let place = |out: &Found, n: N<'_, '_>| -> Result<Place, Said> { let (p, to) = pose(n)?; Ok(match to { None => p, Some(t) if t == name => p, Some(t) => p.then(&done(out, &t).ok_or_else(|| say!("{t} is not there"))?).then(&here.inverse()) }) };
        let mut link = Link { name: full(name), ..Link::default() };
        for (what, hit) in [("visual", false), ("collision", true)] {
            for v in kids(l, what) {
                match shape(v, base) {
                    Ok(s) => {
                        let mut q = Piece::new(v.attribute("name").unwrap_or_default(), place(out, v)?, s);
                        if let Some(c) = kid(v, "material").and_then(|m| text(m, "diffuse").or_else(|| text(m, "ambient"))).and_then(numbers) { q.color = match c[..] { [r, g, b] => Some([r, g, b, 1.0]), [r, g, b, a] => Some([r, g, b, a]), _ => None }; }
                        if let Some(t) = real(v, "transparency") { let c = q.color.get_or_insert([0.7, 0.7, 0.7, 1.0]); c[3] = 1.0 - t; }
                        q.grip = kid(v, "surface").and_then(|s| kid(s, "friction")).and_then(|f| kid(f, "ode")).and_then(|o| real(o, "mu"));
                        if hit { link.hits.push(q); } else { link.looks.push(q); }
                    }
                    Err(e) => out.robot.note(say!("Something of {} is left out: {e}.", link.name)),
                }
            }
        }
        let i = kid(l, "inertial");
        if i.is_some_and(|i| i.attribute("auto").is_some_and(|a| a == "true" || a == "1")) {
            let density = i.and_then(|i| real(i, "density")).unwrap_or(1000.0);
            link.heavy = link.hits.iter().filter_map(|h| Heavy::of_shape(&h.shape, density).map(|w| w.moved(&h.at))).reduce(|a, b| a.plus(&b));
            if link.hits.iter().any(|h| matches!(h.shape, Shape::Mesh { .. })) { out.robot.note(say!("What {} weighs shall come from its meshes, which is not worked out here.", link.name)); }
        } else if let Some(i) = i {
            let v = |k: &'static str| kid(i, "inertia").and_then(|t| real(t, k)).unwrap_or(if k.as_bytes()[1] == k.as_bytes()[2] { 1.0 } else { 0.0 });
            let h = Heavy { mass: real(i, "mass").unwrap_or(1.0), middle: Vec3::ZERO, about: [v("ixx"), v("iyy"), v("izz"), v("ixy"), v("ixz"), v("iyz")] };
            // what was written only because nothing is not allowed is nothing again
            if h.mass > 0.0 && h != NOTHING { link.heavy = Some(h.moved(&place(out, i)?)); }
        } else {
            link.heavy = Some(Heavy { mass: 1.0, middle: Vec3::ZERO, about: [1.0, 1.0, 1.0, 0.0, 0.0, 0.0] });
            out.robot.note(say!("Links that say nothing about their weight have 1 kg, as in Gazebo."));
        }
        if kid(l, "sensor").is_some() { out.robot.note(say!("Sensors are left out.")); }
        out.robot.links.push(link);
    }
    for j in kids(m, "joint") {
        let name = j.attribute("name").filter(|n| !n.is_empty()).ok_or(say!("a joint has no name"))?;
        let end = |k: &'static str| -> Result<String, Said> { Ok(match text(j, k).or_else(|| kid(j, k).and_then(|k| k.attribute("link"))) { Some("world") => "world".into(), Some(t) => full(t), None => return Err(say!("the joint {name} has no {k}")) }) };
        let at = out.places.get(&format!("{}{JOINT}", full(name))).copied().unwrap_or_else(|| out.places[&full(name)]);
        let frame = |e: &str| done(out, e);
        let mut ax = [None, None];
        for (k, t) in ["axis", "axis2"].into_iter().enumerate() { if let Some(a) = kid(j, t) { let mut a = axis(a, &at, world, version < 1.45, &frame).map_err(|e| say!("the joint {name}: {e}"))?; if let Some(o) = &mut a.along { o.0 = full(&o.0); } ax[k] = Some(a); } }
        let pitch = real(j, "screw_thread_pitch").or_else(|| real(j, "thread_pitch").filter(|t| *t != 0.0).map(|t| -std::f64::consts::TAU / t)).unwrap_or(1.0);
        out.joints.push(Tie { name: full(name), kind: j.attribute("type").unwrap_or_default().into(), parent: end("parent")?, child: end("child")?, at, axis: ax, pitch, gear: real(j, "gearbox_ratio").unwrap_or(1.0) });
        let _ = out.joints.last().map(|t| t.gear);
    }
    for p in kids(m, "plugin") {
        let kind = p.attribute("name").unwrap_or_default();
        let get = |k: &'static str| real(p, k);
        let does = if kind.ends_with("JointPositionController") { Drives::Place { kp: get("p_gain").unwrap_or(1.0), kv: get("d_gain").unwrap_or(0.0) } } else if kind.ends_with("ApplyJointForce") { Drives::Force } else if kind.ends_with("JointController") { Drives::Speed { kv: get("p_gain").unwrap_or(1.0) } } else { out.robot.note(say!("Programs that Gazebo runs for it (plugins) are left out, all but its motors.")); continue };
        let Some(j) = text(p, "joint_name") else { continue };
        let force = match (get("cmd_min"), get("cmd_max")) { (Some(a), Some(b)) if a < b => Some([a, b]), _ => None };
        // joints are known by their name until all of them are there
        out.robot.motors.push(Motor { name: full(j), joint: usize::MAX, does, gear: 1.0, told: None, force });
    }
    Ok(())
}

pub fn read(t: &str, path: &Path) -> Result<Robot, Said> {
    let d = open(t)?;
    let top = d.root_element();
    let version = top.attribute("version").and_then(number).unwrap_or(1.6);
    // 1.10 and 1.11 come after 1.9
    let version = match top.attribute("version") { Some("1.10") => 1.91, Some("1.11") => 1.92, Some("1.12") => 1.93, _ => version };
    let base = path.parent().unwrap_or(Path::new(""));
    let all: Vec<N<'_, '_>> = kids(top, "model").chain(kids(top, "world").flat_map(|w| kids(w, "model"))).collect();
    let Some(m) = all.first() else { return Err(say!("there is no model in it")) };
    let mut f = Found::default();
    let mut names = HashSet::new();
    for (i, m) in all.iter().enumerate() {
        let n = m.attribute("name").unwrap_or("model").to_string();
        let at = pose(*m)?.0;
        if !names.insert(n.clone()) { continue; }
        model(*m, version, &if i == 0 { String::new() } else { format!("{n}::") }, &at, base, 0, &mut f)?;
    }
    if kids(top, "world").next().is_some() { f.robot.note(say!("Light, ground and weather of its world are left out.")); }
    f.robot.name = m.attribute("name").unwrap_or_default().into();
    grow(f)
}

/// Hangs the links on each other, beginning at the world. A joint that is left over then closes a loop.
fn grow(f: Found) -> Result<Robot, Said> {
    let Found { mut robot, places, joints, held } = f;
    let own = |r: &Robot, n: &str| -> Option<usize> { r.link(n) };
    let mut out: Vec<Vec<usize>> = vec![vec![]; robot.links.len()];
    let mut done = vec![false; robot.links.len()];
    let mut used = vec![false; joints.len()];
    let mut row: VecDeque<usize> = VecDeque::new();
    let mut hangs = vec![false; robot.links.len()];
    let ends: Vec<Option<[Option<usize>; 2]>> = joints.iter().map(|j| { let e = |n: &str| if n == "world" { Some(None) } else { own(&robot, n).map(Some) }; Some([e(&j.parent)?, e(&j.child)?]) }).collect();
    for (j, e) in joints.iter().zip(&ends) { if e.is_none() { robot.note(say!("The joint {} is left out: it holds {} to {}, and one of them is not there.", j.name, j.parent, j.child)); } }
    for (i, e) in ends.iter().enumerate() { if let Some([a, b]) = e { if let Some(a) = a { out[*a].push(i); } if let Some(b) = b { if b != a.as_ref().unwrap_or(&usize::MAX) { out[*b].push(i); hangs[*b] = true; } } } }
    // what closes a circle is what comes last in the file: so it stays the same one when it is written again
    let mut group: Vec<usize> = (0..=robot.links.len()).collect();
    fn top(g: &[usize], mut i: usize) -> usize { while g[i] != i { i = g[i]; } i }
    let all = robot.links.len();
    let closes: Vec<bool> = ends.iter().map(|e| { let Some([a, b]) = e else { return false }; let (a, b) = (top(&group, a.unwrap_or(all)), top(&group, b.unwrap_or(all))); group[a] = b; a == b }).collect();
    let mut from: Vec<usize> = vec![];
    let zero = Place::HOME;
    let world = |r: &Robot, l: usize| places.get(&r.links[l].name).copied().unwrap_or(zero);
    // on the world first
    for (i, e) in ends.iter().enumerate() {
        let (l, turned) = match e { Some([None, Some(b)]) => (*b, false), Some([Some(a), None]) => (*a, true), _ => continue };
        if closes[i] || std::mem::replace(&mut done[l], true) { continue; }
        used[i] = true;
        row.push_back(l);
        let j = &joints[i];
        if j.kind == "fixed" && j.name == format!("{}{TO_WORLD}", robot.links[l].name) { robot.stands.insert(l, world(&robot, l)); continue; }
        // a joint that moves needs something that it moves against
        let w = robot.link("world").unwrap_or_else(|| { robot.links.push(Link { name: "world".into(), ..Link::default() }); out.push(vec![]); done.push(true); hangs.push(false); robot.links.len() - 1 });
        tie(&mut robot, j, [w, l], turned, &zero, &world_of(&places, &j.child, &j.parent))?;
        from.resize(robot.joints.len(), i);
    }
    let first: Vec<usize> = (0..hangs.len()).filter(|l| !hangs[*l]).chain(0..hangs.len()).collect();
    for l in first {
        if !done[l] && row.is_empty() { done[l] = true; robot.stands.insert(l, world(&robot, l)); if !held { robot.loose.push(l); } row.push_back(l); }
        while let Some(l) = row.pop_front() {
            for i in out[l].clone() {
                if used[i] || closes[i] { continue; }
                let Some([Some(a), Some(b)]) = ends[i] else { continue };
                let to = if a == l { b } else { a };
                if done[to] { continue; }
                (used[i], done[to]) = (true, true);
                let at = [world(&robot, l), world(&robot, to)];
                tie(&mut robot, &joints[i], [l, to], a != l, &at[0], &at[1])?;
                from.resize(robot.joints.len(), i);
                row.push_back(to);
            }
        }
    }
    for (i, j) in joints.iter().enumerate().filter(|(i, _)| !used[*i]) {
        let Some([a, b]) = ends[i] else { continue };
        let (Some(a), Some(b)) = (a, b) else { robot.note(say!("The joint {} holds it to the world a second time, and is left out.", j.name)); continue };
        let way = j.axis[0].as_ref().map_or(Vec3::Z, |a| a.way);
        let at = match j.kind.as_str() { "fixed" => j.at, "revolute" | "continuous" => along(j.at.at, way), _ => Place { at: j.at.at, ..Place::HOME } };
        let (wa, wb) = (world(&robot, a), world(&robot, b));
        if !matches!(j.kind.as_str(), "fixed" | "revolute" | "continuous" | "ball") { robot.note(say!("The joint {} closes a loop and is of the kind {}. It only holds one point here.", j.name, j.kind)); }
        robot.loops.push(Loop { name: j.name.clone(), a, b, at: [at.then(&wa.inverse()), at.then(&wb.inverse())], firm: j.kind == "fixed", turns: matches!(j.kind.as_str(), "revolute" | "continuous") });
    }
    let mut put: Vec<(usize, Joint)> = from.into_iter().zip(std::mem::take(&mut robot.joints)).collect();
    put.sort_by_key(|p| p.0);
    robot.joints = put.into_iter().map(|p| p.1).collect();
    // those that go along with others
    for t in &joints { for (k, a) in t.axis.iter().enumerate() { if let Some((of, by, plus)) = a.as_ref().and_then(|a| a.along.clone()) {
        let me = if k == 0 { robot.joint(&t.name) } else { robot.joint(&format!("{}_2", t.name)) };
        if let (Some(i), Some(o)) = (me, robot.joint(&of)) && i != o { robot.joints[i].follows = Some((o, by, plus)); }
    } } }
    let mut left = vec![];
    for m in std::mem::take(&mut robot.motors) { match robot.joint(&m.name) { Some(i) => robot.motors.push(Motor { joint: i, name: crate::free(&m.name, |n| left.contains(&n.to_string())), ..m }), None => robot.note(say!("A motor turns {}, which is not there.", m.name)) } if let Some(m) = robot.motors.last() { left.push(m.name.clone()); } }
    Ok(robot)
}
fn world_of(places: &HashMap<String, Place>, a: &str, b: &str) -> Place { places.get(if a == "world" { b } else { a }).copied().unwrap_or(Place::HOME) }
const TO_WORLD: &str = "_to_world";

/// Puts a joint in. `turned`: the file has it the other way round, and then its numbers count the other way, too.
fn tie(r: &mut Robot, t: &Tie, [parent, child]: [usize; 2], turned: bool, wp: &Place, wc: &Place) -> Result<(), Said> {
    let back = wc.inverse();
    let at = wc.then(&wp.inverse());
    let sign = if turned { -1.0 } else { 1.0 };
    let first = t.axis[0].clone().unwrap_or(Axis { way: t.at.dir(Vec3::Z), ..Axis::default() });
    let make = |name: String, kind: Kind, a: &Axis, parent: usize, child: usize, at: Place| Joint {
        axis: back.dir(a.way) * sign, on: back.point(t.at.at), lo: a.lo, hi: a.hi, force: a.force, speed: a.speed, damping: a.damping, rubs: a.rubs, spring: a.spring, rest: a.rest, ..Joint::new(name, kind, parent, child, at)
    };
    let kind = match t.kind.as_str() {
        "fixed" => Kind::Fixed, "revolute" | "continuous" | "gearbox" => Kind::Turn, "prismatic" => Kind::Slide, "ball" => Kind::Ball, "screw" => Kind::Screw { pitch: t.pitch },
        "universal" | "revolute2" => {
            let second = t.axis[1].clone().unwrap_or(Axis { way: t.at.dir(Vec3::X), ..Axis::default() });
            let name = r.free_link(&format!("{}_a", r.links[child].name));
            r.links.push(Link { name, between: true, ..Link::default() });
            let mid = r.links.len() - 1;
            let (one, two) = if turned { (&second, &first) } else { (&first, &second) };
            let names = if turned { [format!("{}_2", t.name), t.name.clone()] } else { [t.name.clone(), format!("{}_2", t.name)] };
            let [n1, n2] = names;
            let (a, b) = (make(n1, Kind::Turn, one, parent, mid, at), make(n2, Kind::Turn, two, mid, child, Place::HOME));
            r.joints.extend([a, b]);
            return Ok(());
        }
        o => return Err(say!("the joint {} is of the kind \"{o}\", which is not known", t.name)),
    };
    if t.kind == "gearbox" { r.note(say!("The gears of {} are left out: it turns freely.", t.name)); }
    let mut j = make(t.name.clone(), kind, &first, parent, child, at);
    if kind == Kind::Fixed || kind == Kind::Ball { (j.axis, j.lo, j.hi) = (Vec3::Z, None, None); }
    r.joints.push(j);
    Ok(())
}

/// As a text. `mesh` says how a file of triangles is called in it.
pub fn write(r: &Robot, mesh: &dyn Fn(&Path) -> String) -> (String, Vec<Said>) {
    let mut say = vec![];
    let mut r = r.simple(false, true, false);
    r.untied(&mut say);
    r.mend(&mut say);
    // two colons stand between a model and what is in it
    for i in 0..r.links.len() { if r.links[i].name.contains("::") { let n = r.free_link(&r.links[i].name.replace("::", "_")); r.links[i].name = n; } }
    for i in 0..r.joints.len() { if r.joints[i].name.contains("::") { let n = r.free_joint(&r.joints[i].name.replace("::", "_")); r.joints[i].name = n; } }
    // only the world itself is called so there
    if let Some(l) = r.link("world").filter(|l| !is_world(&r, *l)) { let n = r.free_link("world_link"); say.push(say!("The link world is called {n} there.")); r.links[l].name = n; }
    // a joint and a link may not have the same name there
    for i in 0..r.joints.len() { if r.link(&r.joints[i].name).is_some() { let n = crate::free(&format!("{}_joint", r.joints[i].name), |n| r.link(n).is_some() || r.joint(n).is_some()); say.push(say!("The joint {} is called {n} in SDF, as a link has its name already.", r.joints[i].name)); r.joints[i].name = n; } }
    let newer = r.joints.iter().any(|j| j.follows.is_some() || matches!(j.kind, Kind::Screw { .. }));
    let at = r.places(&r.zero());
    let mut o = Out::new();
    o.nest("sdf", &[("version", if newer { "1.11" } else { "1.9" }.into())]);
    o.nest("model", &[("name", if r.name.is_empty() { "robot".into() } else { r.name.clone() })]);
    // the world itself is no link there
    let is_world = |l: usize| is_world(&r, l);
    let put = |o: &mut Out, p: &Place| { let a = angles(p); let t = near(&[p.at.x, p.at.y, p.at.z, a.x, a.y, a.z]); if t != "0 0 0 0 0 0" { o.say("pose", &[], &t); } };
    for (i, l) in r.links.iter().enumerate().filter(|l| !is_world(l.0)) {
        o.nest("link", &[("name", l.name.clone())]);
        put(&mut o, &at[i]);
        // without a word about it Gazebo takes a whole kilogram
        let h = l.heavy.unwrap_or(NOTHING);
        o.nest("inertial", &[]);
        put(&mut o, &Place { at: h.middle, ..Place::HOME });
        o.say("mass", &[], &num(h.mass));
        o.nest("inertia", &[]);
        for (k, v) in ["ixx", "iyy", "izz", "ixy", "ixz", "iyz"].into_iter().zip(h.about) { o.say(k, &[], &num(v)); }
        o.end();
        o.end();
        for (what, list) in [("visual", &l.looks), ("collision", &l.hits)] {
            for (k, p) in list.iter().enumerate() {
                let name = if p.name.is_empty() || list[..k].iter().any(|q| q.name == p.name) { format!("{}_{what}_{}", l.name.replace("::", "_"), k + 1) } else { p.name.clone() };
                o.nest(what, &[("name", name)]);
                put(&mut o, &p.at);
                o.nest("geometry", &[]);
                let round = |o: &mut Out, tag: &'static str, r: f64, l: Option<f64>| { o.nest(tag, &[]); o.say("radius", &[], &num(r)); if let Some(l) = l { o.say("length", &[], &num(l)); } o.end(); };
                match &p.shape {
                    Shape::Box(s) => { o.nest("box", &[]); o.say("size", &[], &nums(s)); o.end(); }
                    Shape::Cylinder { r, l } => round(&mut o, "cylinder", *r, Some(*l)),
                    Shape::Capsule { r, l } => round(&mut o, "capsule", *r, Some(*l)),
                    Shape::Ball { r } => round(&mut o, "sphere", *r, None),
                    Shape::Ellipsoid(s) => { o.nest("ellipsoid", &[]); o.say("radii", &[], &nums(s)); o.end(); }
                    Shape::Mesh { file, scale } => { o.nest("mesh", &[]); o.say("uri", &[], &mesh(file)); if *scale != [1.0; 3] { o.say("scale", &[], &nums(scale)); } o.end(); }
                }
                o.end();
                if what == "visual" && let Some(c) = p.color { o.nest("material", &[]); let k = nums(&c); o.say("ambient", &[], &k); o.say("diffuse", &[], &k); o.say("specular", &[], "0.1 0.1 0.1 1"); o.end(); if c[3] < 1.0 { o.say("transparency", &[], &num(1.0 - c[3])); } }
                if let Some(g) = p.grip.filter(|_| what == "collision") { o.nest("surface", &[]); o.nest("friction", &[]); o.nest("ode", &[]); o.say("mu", &[], &num(g)); o.say("mu2", &[], &num(g)); for _ in 0..3 { o.end(); } }
                o.end();
            }
        }
        o.end();
    }
    for l in r.roots() { if !is_world(l) && !r.loose.contains(&l) { o.nest("joint", &[("name", format!("{}{TO_WORLD}", r.links[l].name)), ("type", "fixed".into())]); o.say("parent", &[], "world"); o.say("child", &[], &r.links[l].name); o.end(); } }
    let who = |l: usize| if is_world(l) { "world".to_string() } else { r.links[l].name.clone() };
    for (i, j) in r.joints.iter().enumerate() {
        // a link that nothing holds stands there without a joint
        if j.kind == Kind::Free { continue; }
        let kind = match j.kind { Kind::Fixed => "fixed", Kind::Turn => if j.lo.is_some() || j.hi.is_some() { "revolute" } else { "continuous" }, Kind::Slide => "prismatic", Kind::Ball | Kind::Plane => "ball", Kind::Screw { .. } => "screw", Kind::Free => continue };
        o.nest("joint", &[("name", j.name.clone()), ("type", kind.into())]);
        put(&mut o, &Place { at: j.on, ..Place::HOME });
        o.say("parent", &[], &who(j.parent));
        o.say("child", &[], &who(j.child));
        if let Kind::Screw { pitch } = j.kind { o.say("screw_thread_pitch", &[], &num(pitch)); }
        if j.free() == 1 {
            o.nest("axis", &[]);
            o.say("xyz", &[], &vec(j.axis.normalized().unwrap_or(Vec3::Z)));
            if let Some((of, by, plus)) = j.follows { o.nest("mimic", &[("joint", r.joints[of].name.clone())]); o.say("multiplier", &[], &num(by)); o.say("offset", &[], &num(plus)); o.say("reference", &[], "0"); o.end(); }
            o.nest("limit", &[]);
            o.say("lower", &[], &num(j.lo.unwrap_or(-1e16)));
            o.say("upper", &[], &num(j.hi.unwrap_or(1e16)));
            if let Some(f) = r.strength(i) { o.say("effort", &[], &num(f)); }
            if let Some(f) = j.speed { o.say("velocity", &[], &num(f)); }
            o.end();
            if j.damping != 0.0 || j.rubs != 0.0 || j.spring != 0.0 {
                o.nest("dynamics", &[]);
                o.say("damping", &[], &num(j.damping));
                o.say("friction", &[], &num(j.rubs));
                if j.spring != 0.0 { o.say("spring_reference", &[], &num(j.rest)); o.say("spring_stiffness", &[], &num(j.spring)); }
                o.end();
            }
            o.end();
        }
        o.end();
    }
    for (i, l) in r.loops.iter().enumerate() {
        let name = if l.name.is_empty() { r.free_joint(&format!("loop_{}", i + 1)) } else { l.name.clone() };
        o.nest("joint", &[("name", name), ("type", if l.firm { "fixed" } else if l.turns { "revolute" } else { "ball" }.into())]);
        put(&mut o, &if l.firm || l.turns { l.at[1] } else { Place { at: l.at[1].at, ..Place::HOME } });
        o.say("parent", &[], &r.links[l.a].name);
        o.say("child", &[], &r.links[l.b].name);
        if l.turns { o.nest("axis", &[]); o.say("xyz", &[], "0 0 1"); o.nest("limit", &[]); o.say("lower", &[], "-1e16"); o.say("upper", &[], "1e16"); o.end(); o.end(); }
        o.end();
    }
    for m in &r.motors {
        let j = &r.joints[m.joint];
        let (file, kind, gains) = match m.does {
            Drives::Place { kp, kv } => ("gz-sim-joint-position-controller-system", "gz::sim::systems::JointPositionController", vec![("p_gain", kp * m.gear * m.gear), ("i_gain", 0.0), ("d_gain", kv * m.gear * m.gear)]),
            Drives::Speed { kv } => ("gz-sim-joint-controller-system", "gz::sim::systems::JointController", vec![("p_gain", kv * m.gear * m.gear)]),
            Drives::Force => ("gz-sim-apply-joint-force-system", "gz::sim::systems::ApplyJointForce", vec![]),
        };
        o.nest("plugin", &[("filename", file.into()), ("name", kind.into())]);
        o.say("joint_name", &[], &j.name);
        if let Drives::Speed { .. } = m.does { o.say("use_force_commands", &[], "true"); }
        for (k, v) in gains { o.say(k, &[], &num(v)); }
        if let Some([a, b]) = m.force.filter(|_| m.does != Drives::Force) { o.say("cmd_min", &[], &num(a * m.gear.abs())); o.say("cmd_max", &[], &num(b * m.gear.abs())); }
        o.end();
    }
    if r.joints.iter().any(|j| j.armature != 0.0) { say.push(say!("SDF has no place for how heavy the motors are to turn, so that is left out.")); }
    o.end();
    o.end();
    (o.text, say)
}
