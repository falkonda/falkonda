//! URDF, the robots of ROS.
//!
//! Its joints sit at the origin of their child. A joint that is somewhere else in its link moves the origin of that link there when it is
//! written, and everything in the link with it.
use ecad_say::{Said, say};
use crate::xml::*;
use crate::{Heavy, Joint, Kind, Link, Motor, Drives, Piece, Robot, Shape, pack};
use app_joint::Place;
use kern_math::Vec3;
use std::collections::HashMap;
use std::path::Path;

fn origin(n: N<'_, '_>) -> Result<Place, Said> {
    let Some(o) = kid(n, "origin") else { return Ok(Place::HOME) };
    let get = |k: &str| match o.attribute(k) { None => Ok(Vec3::ZERO), Some(s) if s.trim().is_empty() => Ok(Vec3::ZERO), Some(s) => three(s).ok_or_else(|| say!("\"{s}\" are not three numbers")) };
    Ok(match (o.attribute("quat_xyzw").and_then(numbers), get("xyz")?, get("rpy")?) {
        (Some(q), at, _) if q.len() == 4 => Place { at, turn: app_joint_unit([q[3], q[0], q[1], q[2]]) },
        (_, at, a) => rpy(at, a),
    })
}
pub(crate) fn app_joint_unit(q: [f64; 4]) -> [f64; 4] { let l = q.iter().map(|v| v * v).sum::<f64>().sqrt(); if l > 1e-12 && l.is_finite() { if (l - 1.0).abs() < 4e-16 { q } else { q.map(|v| v / l) } } else { Place::HOME.turn } }
fn at(n: N<'_, '_>, k: &str) -> Option<f64> { number(n.attribute(k)?) }

fn shape(n: N<'_, '_>, base: &Path) -> Result<Shape, Said> {
    let g = kid(n, "geometry").and_then(|g| g.children().find(N::is_element)).ok_or(say!("it has no shape"))?;
    let need = |k: &str| at(g, k).filter(|v| v.is_finite()).ok_or_else(|| say!("its {k} is missing"));
    Ok(match g.tag_name().name() {
        "box" => { let v = g.attribute("size").and_then(three).ok_or(say!("its size is missing"))?; Shape::Box([v.x, v.y, v.z]) }
        "cylinder" => Shape::Cylinder { r: need("radius")?, l: need("length")? },
        "capsule" => Shape::Capsule { r: need("radius")?, l: need("length")? },
        "sphere" => Shape::Ball { r: need("radius")? },
        "mesh" => {
            let f = g.attribute("filename").ok_or(say!("its file is not named"))?;
            let s = g.attribute("scale").and_then(numbers).map_or([1.0; 3], |v| match v[..] { [a] => [a; 3], [a, b, c] => [a, b, c], _ => [1.0; 3] });
            Shape::Mesh { file: pack::find(f, base), scale: s }
        }
        o => return Err(say!("the shape \"{o}\" is not known")),
    })
}
fn rgba(m: N<'_, '_>) -> Option<[f64; 4]> { let v = numbers(kid(m, "color")?.attribute("rgba")?)?; match v[..] { [r, g, b] => Some([r, g, b, 1.0]), [r, g, b, a] => Some([r, g, b, a]), _ => None } }

pub fn read(t: &str, path: &Path) -> Result<Robot, Said> { read_as(t, path, true) }
fn read_as(t: &str, path: &Path, raw: bool) -> Result<Robot, Said> {
    let d = open(t)?;
    let top = d.root_element();
    if top.tag_name().name() != "robot" { return Err(say!("it does not begin with robot")); }
    if raw && (t.contains("\"$(") || d.descendants().any(|n| n.tag_name().namespace().is_some_and(|s| s.contains("xacro")))) { return read_as(&crate::recipe::cook(path)?, path, false); }
    let base = path.parent().unwrap_or(Path::new(""));
    let mut r = Robot { name: top.attribute("name").unwrap_or_default().into(), ..Robot::default() };
    let mut colors: HashMap<&str, [f64; 4]> = HashMap::new();
    // also those that a link brings along: others may only name them
    for m in top.descendants().filter(|n| n.tag_name().name() == "material") { if let (Some(n), Some(c)) = (m.attribute("name"), rgba(m)) { colors.entry(n).or_insert(c); } }
    let mut textured = 0;
    for l in kids(top, "link") {
        let name = l.attribute("name").ok_or(say!("a link has no name"))?.to_string();
        if r.link(&name).is_some() { return Err(say!("two links are called {name}")); }
        let mut link = Link { name: name.clone(), ..Link::default() };
        if let Some(i) = kid(l, "inertial") {
            let p = origin(i).map_err(|e| say!("{name}: {e}"))?;
            let mass = kid(i, "mass").and_then(|m| at(m, "value")).unwrap_or(0.0);
            let v = |k: &str| kid(i, "inertia").and_then(|m| at(m, k)).unwrap_or(0.0);
            let h = Heavy { mass, middle: Vec3::ZERO, about: [v("ixx"), v("iyy"), v("izz"), v("ixy"), v("ixz"), v("iyz")] };
            if mass > 0.0 { link.heavy = Some(h.moved(&p)); }
        }
        for (what, hit) in [("visual", false), ("collision", true)] {
            for n in kids(l, what) {
                let p = origin(n).map_err(|e| say!("{name}: {e}"))?;
                match shape(n, base) {
                    Ok(s) => {
                        let mut q = Piece::new(n.attribute("name").unwrap_or_default(), p, s);
                        if let Some(m) = kid(n, "material") { q.color = rgba(m).or_else(|| m.attribute("name").and_then(|n| colors.get(n).copied())); textured += usize::from(kid(m, "texture").is_some()); }
                        if hit { link.hits.push(q); } else { link.looks.push(q); }
                    }
                    Err(e) => r.note(say!("Something of {name} is left out: {e}.")),
                }
            }
        }
        r.links.push(link);
    }
    let mut later = vec![];
    for j in kids(top, "joint") {
        let name = j.attribute("name").ok_or(say!("a joint has no name"))?.to_string();
        if r.joint(&name).is_some() { return Err(say!("two joints are called {name}")); }
        let end = |k: &'static str| { let n = kid(j, k).and_then(|p| p.attribute("link")).ok_or_else(|| say!("the joint {name} has no {k}"))?; r.link(n).ok_or_else(|| say!("the joint {name} wants the link {n}, which is not there")) };
        let kind = match j.attribute("type").unwrap_or_default() {
            "fixed" => Kind::Fixed, "revolute" | "continuous" => Kind::Turn, "prismatic" => Kind::Slide, "planar" => Kind::Plane, "floating" => Kind::Free, "spherical" | "ball" => Kind::Ball,
            o => return Err(say!("the joint {name} is of the kind \"{o}\", which is not known")),
        };
        let mut q = Joint::new(name.clone(), kind, end("parent")?, end("child")?, origin(j).map_err(|e| say!("the joint {name}: {e}"))?);
        q.axis = match kid(j, "axis").and_then(|a| a.attribute("xyz")) { None => Vec3::X, Some(s) => three(s).ok_or_else(|| say!("the axis of {name}: \"{s}\" are not three numbers"))? };
        if q.free() > 0 && q.kind != Kind::Ball && q.axis.normalized().is_none() { return Err(say!("the axis of the joint {name} has no direction")); }
        if let Some(l) = kid(j, "limit") {
            if matches!(j.attribute("type"), Some("revolute" | "prismatic")) {
                (q.lo, q.hi) = (finite(at(l, "lower").unwrap_or(0.0)), finite(at(l, "upper").unwrap_or(0.0)));
                // both missing means nobody thought of them; a joint that cannot move at all is a fixed one
                if l.attribute("lower").is_none() && l.attribute("upper").is_none() { (q.lo, q.hi) = (None, None); r.notes.push(say!("{name} has limits without numbers, so it moves freely.")); }
                if let (Some(a), Some(b)) = (q.lo, q.hi) && a > b { (q.lo, q.hi) = (Some(b), Some(a)); r.notes.push(say!("The limits of {name} were the wrong way round.")); }
            }
            (q.force, q.speed) = (at(l, "effort").and_then(finite).filter(|v| *v > 0.0), at(l, "velocity").and_then(finite).filter(|v| *v > 0.0));
        }
        if let Some(y) = kid(j, "dynamics") { (q.damping, q.rubs) = (at(y, "damping").and_then(finite).unwrap_or(0.0), at(y, "friction").and_then(finite).unwrap_or(0.0)); }
        if let Some(m) = kid(j, "mimic") { later.push((r.joints.len(), m.attribute("joint").unwrap_or_default().to_string(), at(m, "multiplier").unwrap_or(1.0), at(m, "offset").unwrap_or(0.0))); }
        r.joints.push(q);
    }
    for (i, of, by, plus) in later {
        match r.joint(&of) { Some(o) if o != i && r.joints[o].free() == 1 && r.joints[i].free() == 1 => r.joints[i].follows = Some((o, by, plus)), _ => { let n = r.joints[i].name.clone(); r.note(say!("{n} shall follow {of}, which is no joint that moves.")); } }
    }
    for t in kids(top, "transmission") {
        for j in kids(t, "joint") {
            let Some(i) = j.attribute("name").and_then(|n| r.joint(n)) else { continue };
            if r.joints[i].free() != 1 { let n = r.joints[i].name.clone(); r.note(say!("A motor turns {n}, which does not move, and is left out.")); continue; }
            let a = kid(t, "actuator");
            let gear = a.and_then(|a| real(a, "mechanicalReduction")).or_else(|| real(j, "mechanicalReduction")).or_else(|| real(t, "mechanicalReduction")).filter(|g| *g != 0.0).unwrap_or(1.0);
            let name = a.and_then(|a| a.attribute("name")).or(t.attribute("name")).unwrap_or("motor");
            let name = crate::free(name, |n| r.motors.iter().any(|m| m.name == n));
            // the limits are those of the joint, a motor before a gear pushes less
            let force = r.joints[i].force.map(|f| [-f / gear.abs(), f / gear.abs()]);
            r.motors.push(Motor { name, joint: i, does: Drives::Force, gear, told: None, force });
        }
    }
    if textured > 0 { r.note(say!("Pictures on its surfaces are left out, only colours come along.")); }
    if kids(top, "gazebo").next().is_some() { r.note(say!("What it says for Gazebo alone, such as sensors and plugins, is left out.")); }
    Ok(r)
}

/// As a text. `mesh` says how a file of triangles is called in it.
pub fn write(all: &Robot, mesh: &dyn Fn(&Path) -> String) -> (String, Vec<Said>) {
    let mut say = vec![];
    let mut r = all.simple(true, true, true);
    r.untied(&mut say);
    let named = |kind: Kind| all.joints.iter().filter(|j| j.kind == kind).map(|j| j.name.as_str()).collect::<Vec<_>>();
    if let [one, ..] = named(Kind::Ball)[..] { let n = named(Kind::Ball).len(); say.push(if n == 1 { say!("URDF has one number for a joint, so {one} is three hinges there.") } else { say!("URDF has one number for a joint, so {n} joints such as {one} are three hinges each there.") }); }
    if let [one, ..] = named(Kind::Plane)[..] { let n = named(Kind::Plane).len(); say.push(if n == 1 { say!("URDF has one number for a joint, so {one} is two sliders and a hinge there.") } else { say!("URDF has one number for a joint, so {n} joints such as {one} are two sliders and a hinge each there.") }); }
    if let Some(l) = r.link("world").filter(|l| r.links[*l].heavy.is_some() || r.holds(*l).is_some()) { let n = r.free_link("world_link"); say.push(say!("The link world is called {n} there, as others mean the ground by it.")); r.links[l].name = n; }
    let roots = r.roots();
    if roots.len() > 1 {
        // all of it has to hang on one link there
        let w = r.link("world").filter(|w| roots.contains(w)).unwrap_or_else(|| { let name = r.free_link("world"); r.links.push(Link { name, ..Link::default() }); r.links.len() - 1 });
        for l in roots { if l == w { continue; } let n = r.free_joint(&format!("{}_stand", r.links[l].name)); let kind = if r.loose.contains(&l) { Kind::Free } else { Kind::Fixed }; let at = r.stands.get(&l).copied().unwrap_or(Place::HOME); r.joints.push(Joint::new(n, kind, w, l, at)); }
    }
    // where the origin of each link is in URDF: at its joint
    let from: Vec<Place> = (0..r.links.len()).map(|l| r.holds(l).map_or(Place::HOME, |j| Place { at: r.joints[j].on, ..Place::HOME })).collect();
    let mut o = Out::new();
    let named = |s: &str| s.to_string();
    o.nest("robot", &[("name", named(&r.name))]);
    let put = |o: &mut Out, p: &Place| { let (at, turn) = (vec(p.at), vec(angles(p))); if at != "0 0 0" || turn != "0 0 0" { o.one("origin", &[("xyz", at), ("rpy", turn)]); } };
    for (i, l) in r.links.iter().enumerate() {
        let back = from[i].inverse();
        o.nest("link", &[("name", named(&l.name))]);
        if let Some(h) = l.heavy {
            let h = h.moved(&back);
            o.nest("inertial", &[]);
            put(&mut o, &Place { at: h.middle, ..Place::HOME });
            o.one("mass", &[("value", num(h.mass))]);
            o.one("inertia", &["ixx", "iyy", "izz", "ixy", "ixz", "iyz"].into_iter().zip(h.about).map(|(k, v)| (k, num(v))).collect::<Vec<_>>());
            o.end();
        }
        for (what, list) in [("visual", &l.looks), ("collision", &l.hits)] {
            for p in list {
                let place = p.at.then(&back);
                let a = if p.name.is_empty() { vec![] } else { vec![("name", named(&p.name))] };
                o.nest(what, &a);
                put(&mut o, &place);
                o.nest("geometry", &[]);
                match &p.shape {
                    Shape::Box(s) => o.one("box", &[("size", nums(s))]),
                    Shape::Cylinder { r, l } => o.one("cylinder", &[("radius", num(*r)), ("length", num(*l))]),
                    Shape::Capsule { r, l } => o.one("capsule", &[("radius", num(*r)), ("length", num(*l))]),
                    Shape::Ball { r } => o.one("sphere", &[("radius", num(*r))]),
                    // there is none in URDF
                    Shape::Ellipsoid(s) => { let m = s.iter().copied().fold(0.0, f64::max); o.one("sphere", &[("radius", num(m))]); say.push(say!("URDF has no ellipsoid, so {} has a ball there.", l.name)); }
                    Shape::Mesh { file, scale } => { let mut a = vec![("filename", mesh(file))]; if *scale != [1.0; 3] { a.push(("scale", nums(scale))); } o.one("mesh", &a); }
                }
                o.end();
                if what == "visual" && let Some(c) = p.color {
                    let h = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                    o.nest("material", &[("name", format!("color_{:02x}{:02x}{:02x}{:02x}", h[0], h[1], h[2], h[3]))]);
                    o.one("color", &[("rgba", nums(&c))]);
                    o.end();
                }
                o.end();
            }
        }
        o.end();
    }
    for (i, j) in r.joints.iter().enumerate() {
        let kind = match j.kind { Kind::Fixed => "fixed", Kind::Slide => "prismatic", Kind::Turn => if j.lo.is_some() && j.hi.is_some() { "revolute" } else { "continuous" }, Kind::Plane => "planar", Kind::Free => "floating", Kind::Ball | Kind::Screw { .. } => "spherical" };
        o.nest("joint", &[("name", named(&j.name)), ("type", kind.into())]);
        // the child's own origin moved to its joint, seen from where the parent has its origin now
        put(&mut o, &from[j.child].then(&j.at).then(&from[j.parent].inverse()));
        o.one("parent", &[("link", named(&r.links[j.parent].name))]);
        o.one("child", &[("link", named(&r.links[j.child].name))]);
        if j.free() > 0 {
            o.one("axis", &[("xyz", vec(j.axis.normalized().unwrap_or(Vec3::Z)))]);
            let mut a = vec![];
            match (j.kind, j.lo, j.hi) {
                (Kind::Turn, Some(l), Some(h)) => a.extend([("lower", num(l)), ("upper", num(h))]),
                // a slider needs limits there
                (Kind::Slide, l, h) => a.extend([("lower", num(l.unwrap_or(-FAR))), ("upper", num(h.unwrap_or(FAR)))]),
                (Kind::Turn, None, None) => {}
                (Kind::Turn, ..) => say.push(say!("URDF knows no joint with only one end, so {} turns freely.", j.name)),
                _ => {}
            }
            // both are asked for by ROS wherever there are limits
            let f = r.strength(i);
            if !a.is_empty() || f.is_some() || j.speed.is_some() { a.extend([("effort", num(f.unwrap_or(FORCE))), ("velocity", num(j.speed.unwrap_or(SPEED)))]); o.one("limit", &a); }
            if j.damping != 0.0 || j.rubs != 0.0 { o.one("dynamics", &[("damping", num(j.damping)), ("friction", num(j.rubs))]); }
            if let Some((of, by, plus)) = j.follows { o.one("mimic", &[("joint", named(&r.joints[of].name)), ("multiplier", num(by)), ("offset", num(plus))]); }
        }
        o.end();
    }
    for m in &r.motors {
        let j = &r.joints[m.joint];
        let how = match m.does { Drives::Force => "Effort", Drives::Place { .. } => "Position", Drives::Speed { .. } => "Velocity" };
        let how = format!("hardware_interface/{how}JointInterface");
        o.nest("transmission", &[("name", format!("{}_transmission", m.name))]);
        o.say("type", &[], "transmission_interface/SimpleTransmission");
        o.nest("joint", &[("name", named(&j.name))]);
        o.say("hardwareInterface", &[], &how);
        o.end();
        o.nest("actuator", &[("name", named(&m.name))]);
        o.say("hardwareInterface", &[], &how);
        o.say("mechanicalReduction", &[], &num(m.gear));
        o.end();
        o.end();
    }
    for l in &r.loops { let (a, b) = (&r.links[l.a].name, &r.links[l.b].name); say.push(if l.name.is_empty() { say!("URDF only knows trees, so a joint does not hold {a} to {b}.") } else { say!("URDF only knows trees, so {} does not hold {a} to {b}.", l.name) }); }
    if r.joints.iter().any(|j| j.spring != 0.0) { say.push(say!("URDF knows no springs, so they are left out.")); }
    if r.joints.iter().any(|j| j.armature != 0.0) { say.push(say!("URDF has no place for how heavy the motors are to turn, so that is left out.")); }
    o.end();
    (o.text, say)
}
/// What stands for "no end" at a slider, in metres, and what motors can do of which nobody said anything.
const FAR: f64 = 1000.0;
const FORCE: f64 = 1000.0;
const SPEED: f64 = 100.0;
