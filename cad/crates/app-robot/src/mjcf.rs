//! MJCF, the models of MuJoCo.
//!
//! A body there has its joints inside of it, any number of them, and what is seen and what touches are both a `geom`. Reading classes, other
//! files and all the ways to say a direction is done by `mjcf-rs`.
use ecad_say::{Said, say};
use crate::xml::*;
use crate::{Drives, Heavy, Joint, Kind, Link, Loop, Motor, NOTHING, Piece, Robot, Shape, Stance, skin};
use app_joint::Place;
use kern_math::Vec3;
use mjcf_rs::{Model, Pose, assets::MeshInertia, body::{Geom, GeomType, InertiaSpec, JointType}, compiler::InertiaFromGeom, equality::Equality, extras::ActuatorKind};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn v3(v: [f64; 3]) -> Vec3 { Vec3::new(v[0], v[1], v[2]) }
fn place(p: &Pose) -> Place { let (t, q) = (p.translation, p.rotation); Place { at: Vec3::new(t.x, t.y, t.z), turn: crate::urdf::app_joint_unit([q.w, q.x, q.y, q.z]) } }

/// What the file has that nobody else looks for.
#[derive(Default)]
struct Extra { force: HashMap<String, f64>, notes: Vec<Said>, groups: Option<[i32; 2]>, sites: bool, /** Meshes that say how they are weighed. */ weighed: HashSet<String>, /** Motors that may be told what their joint can do, or a part of it. */ ranges: HashMap<String, f64> }

/// The text with all files in it that it wants, wherever it wants them. A path is told from the first file, or from the one that names it.
fn whole(t: &str, base: &Path, here: &Path, deep: u32) -> Result<String, Said> {
    let t = clean(t);
    let d = open(t)?;
    let mut out = String::with_capacity(t.len());
    let inside = if deep == 0 { 0..t.len() } else { let r = d.root_element(); match (r.first_child(), r.last_child()) { (Some(a), Some(b)) => a.range().start..b.range().end, _ => return Ok(out) } };
    let mut from = inside.start;
    for n in d.descendants().filter(|n| n.is_element() && (deep > 0 || n.tag_name().name() == "include")) {
        let Some(a) = n.attribute_node("file") else { continue };
        let f = a.value();
        if n.tag_name().name() != "include" {
            // what a file further in names may lie beside it
            let near = here.join(f);
            if !base.join(f).is_file() && near.is_file() { let r = a.range_value(); out += &t[from..r.start]; out += &safe(&std::path::absolute(&near).unwrap_or(near).to_string_lossy()); from = r.end; }
            continue;
        }
        if deep > 12 { return Err(say!("its files name each other without an end")); }
        let f = [base.join(f), here.join(f)].into_iter().find(|f| f.is_file()).ok_or_else(|| say!("{f} belongs to it, but is not there"))?;
        let more = std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        out += &t[from..n.range().start];
        out += &whole(&String::from_utf8_lossy(&more), base, f.parent().unwrap_or(base), deep + 1).map_err(|e| if e.contains(".xml") { e } else { say!("{}: {e}", f.display()) })?;
        if out.len() > 1 << 28 { return Err(say!("it is too large")); }
        from = n.range().end;
    }
    out += &t[from..inside.end];
    Ok(out)
}
/// The attributes that a class gives to one kind of thing. All motors are one kind.
type Given = Vec<(String, String)>;
fn over(to: &mut Given, k: &str, v: &str) {
    const TURNS: [&str; 5] = ["quat", "axisangle", "xyaxes", "zaxis", "euler"];
    // the last word about a direction counts, in whatever way it is said
    if TURNS.contains(&k) { to.retain(|a| !TURNS.contains(&a.0.as_str())); }
    match to.iter_mut().find(|a| a.0 == k) { Some(a) => a.1 = v.into(), None => to.push((k.into(), v.into())) }
}
fn kind(tag: &str) -> Option<&'static str> { Some(match tag { "joint" => "joint", "geom" => "geom", "mesh" => "mesh", "material" => "material", "general" | "motor" | "position" | "velocity" | "intvelocity" => "general", _ => return None }) }
/// Lays what is said of a thing over what its class says. A motor becomes the general one, whatever it is called.
fn lay(n: N<'_, '_>, to: &mut Given) {
    let tag = n.tag_name().name();
    let own = |k: &str| n.attribute(k).and_then(number);
    let list = |to: &Given, k: &str, d: Vec<f64>| to.iter().find(|a| a.0 == k).and_then(|a| numbers(&a.1)).unwrap_or(d);
    for a in n.attributes() { if !(matches!(a.name(), "class") || kind(tag) == Some("general") && matches!(a.name(), "kp" | "kv" | "dampratio" | "timeconst")) { over(to, a.name(), a.value()); } }
    let mut set = |g: &[f64], b: &[f64], bias: &str| { over(to, "gaintype", "fixed"); over(to, "biastype", bias); over(to, "gainprm", &nums(g)); over(to, "biasprm", &nums(b)); };
    let before = |to: &Given, k| list(to, k, vec![1.0]).first().copied().unwrap_or(1.0);
    match tag {
        "motor" => set(&[1.0], &[0.0], "none"),
        "position" | "intvelocity" => {
            let kp = own("kp").unwrap_or_else(|| before(to, "gainprm"));
            // more than nothing is how much of the brake that lets nothing swing, see `felt`
            let kv = own("kv").map(|v| -v).or(own("dampratio")).unwrap_or_else(|| list(to, "biasprm", vec![]).get(2).copied().unwrap_or(0.0));
            over(to, "gaintype", "fixed"); over(to, "biastype", "affine"); over(to, "gainprm", &num(kp)); over(to, "biasprm", &nums(&[0.0, -kp, kv]));
        }
        "velocity" => { let kv = own("kv").unwrap_or(1.0); over(to, "gaintype", "fixed"); over(to, "biastype", "affine"); over(to, "gainprm", &num(kv)); over(to, "biasprm", &nums(&[0.0, 0.0, -kv])); }
        _ => {}
    }
}
/// The same text without classes: everything says all of itself. `mjcf-rs` knows classes too, but takes a place and a turn only together,
/// and each way to call a motor as a kind of its own.
fn explicit(t: &str) -> Result<String, Said> {
    let d = open(t)?;
    let mut classes: HashMap<String, HashMap<&'static str, Given>> = HashMap::new();
    let mut main = String::from("main");
    fn learn(n: N<'_, '_>, up: &HashMap<&'static str, Given>, name: &str, all: &mut HashMap<String, HashMap<&'static str, Given>>, deep: u32) {
        let mut mine = all.get(name).cloned().unwrap_or_else(|| up.clone());
        for c in n.children().filter(N::is_element) { if let Some(k) = kind(c.tag_name().name()) { lay(c, mine.entry(k).or_default()); } }
        all.insert(name.into(), mine.clone());
        if deep > 40 { return; }
        for c in kids(n, "default") { learn(c, &mine, c.attribute("class").unwrap_or_default(), all, deep + 1); }
    }
    for n in kids(d.root_element(), "default") { if let Some(c) = n.attribute("class") { main = c.into(); } learn(n, &HashMap::new(), &main, &mut classes, 0); }
    let mut out = String::with_capacity(t.len() * 2);
    let mut from = 0;
    for n in d.descendants().filter(N::is_element) {
        let tag = n.tag_name().name();
        if tag == "default" { let r = n.range(); if r.start >= from { out += &t[from..r.start]; from = r.end; } continue; }
        let Some(k) = kind(tag) else { continue };
        if n.range().start < from { continue; }
        // couplings are called joints, too
        if tag == "joint" && n.parent().is_some_and(|p| matches!(p.tag_name().name(), "equality" | "fixed" | "sensor")) { continue; }
        let class = n.attribute("class").or_else(|| n.ancestors().skip(1).find_map(|a| a.attribute("childclass"))).unwrap_or(&main);
        let mut a = classes.get(class).and_then(|c| c.get(k)).cloned().unwrap_or_default();
        lay(n, &mut a);
        // to the end of the tag, which is no > in a text
        let start = n.range().start;
        let mut quote = None;
        let mut end = start;
        for (i, c) in t[start..].char_indices() { match (quote, c) { (None, '"' | '\'') => quote = Some(c), (Some(q), c) if q == c => quote = None, (None, '>') => { end = start + i + 1; break; } _ => {} } }
        out += &t[from..start];
        out += &format!("<{k}");
        for (k, v) in &a { out += &format!(" {k}=\"{}\"", safe(v)); }
        out += if t[..end].ends_with("/>") { "/>" } else { ">" };
        from = end;
        if !t[..end].ends_with("/>") {
            // what is in it stays, and its end gets the new name
            let r = n.range();
            let close = t[..r.end].rfind("</").unwrap_or(r.end);
            if n.children().any(|c| c.is_element()) { return Err(say!("a {tag} has something in it, which is not known here")); }
            out += &format!("</{k}>");
            from = r.end.max(close);
        }
    }
    out += &t[from..];
    Ok(out)
}
fn look(t: &str, e: &mut Extra) -> Result<(), Said> {
    let d = open(t)?;
    let mut notes: Vec<Said> = vec![];
    let mut say = |s: Said| if !notes.contains(&s) { notes.push(s); };
    for n in d.descendants().filter(roxmltree::Node::is_element) {
        match n.tag_name().name() {
            "replicate" => say(say!("Things that are repeated by \"replicate\" are left out.")),
            "composite" | "flexcomp" | "flex" | "skin" => say(say!("What bends (ropes, cloth, skins) is left out.")),
            "spatial" => say(say!("Ropes that pull from place to place are left out.")),
            "plugin" | "extension" => say(say!("Programs that MuJoCo runs for it (plugins) are left out.")),
            "sensor" => say(say!("Sensors are left out.")),
            "camera" => say(say!("Cameras are left out.")),
            "muscle" | "adhesion" | "cylinder" => say(say!("Muscles, pistons and what sticks are left out.")),
            "joint" | "freejoint" if n.parent().is_some_and(|p| p.tag_name().name() == "frame") => return Err(say!("it has joints inside of a frame, which are not known here")),
            "joint" => if let (Some(j), Some(r)) = (n.attribute("name"), n.attribute("actuatorfrcrange").and_then(numbers)) && let Some(f) = r.iter().map(|v| v.abs()).reduce(f64::max) { e.force.insert(j.into(), f); },
            "mesh" if n.attribute("inertia").is_some() => if let Some(n) = n.attribute("name").map(String::from).or_else(|| Some(Path::new(n.attribute("file")?).file_stem()?.to_string_lossy().into_owned())) { e.weighed.insert(n); },
            "general" => if let (Some(a), Some(z)) = (n.attribute("name").or(n.attribute("joint")), n.attribute("inheritrange").and_then(number)) { e.ranges.insert(a.into(), z); },
            "connect" | "weld" => e.sites |= n.attribute("site1").is_some(),
            "compiler" => if let Some([a, b]) = n.attribute("inertiagrouprange").and_then(numbers).as_deref() { e.groups = Some([*a as i32, *b as i32]); },
            _ => {}
        }
    }
    for n in notes { if !e.notes.iter().any(|o| *o == n) { e.notes.push(n); } }
    Ok(())
}

pub fn read(path: &Path) -> Result<Robot, Said> { read_text(&std::fs::read_to_string(path).map_err(|e| e.to_string())?, path.parent().unwrap_or(Path::new(""))) }
pub fn read_text(t: &str, base: &Path) -> Result<Robot, Said> {
    let mut e = Extra::default();
    let t = whole(t, base, base, 0)?;
    let t = explicit(&t)?;
    look(&t, &mut e)?;
    let m = Model::from_str(&t, base).map_err(|e| e.to_string())?;
    robot(&m, &e, base)
}

fn robot(m: &Model, e: &Extra, base: &Path) -> Result<Robot, Said> {
    let mut r = Robot { name: m.name.clone().unwrap_or_default(), notes: e.notes.clone(), ..Robot::default() };
    let mut triangles: HashMap<PathBuf, Option<app_mesh::Meshes>> = HashMap::new();
    let mut taken: HashSet<String> = m.bodies.iter().filter_map(|b| b.body.name.clone()).collect();
    let ground = m.bodies[0].body.geoms.iter().any(|g| !matches!(g.type_, GeomType::Plane | GeomType::Hfield | GeomType::Sdf));
    let rides = m.bodies.iter().skip(1).any(|b| b.parent == Some(0) && b.body.joints.iter().any(|j| j.type_ != JointType::Free));
    if m.bodies.len() < 2 { return Err(say!("there is no body in it")); }
    // which link each body is
    let mut of: Vec<usize> = vec![usize::MAX; m.bodies.len()];
    // where the joints of the file stand among ours, and their number as MuJoCo counts them
    let mut row: Vec<(Option<usize>, JointType)> = vec![];
    let mut refs: HashMap<usize, f64> = HashMap::new();
    for (i, b) in m.bodies.iter().enumerate() {
        if i == 0 && !ground && !rides { continue; }
        let name = if i == 0 { crate::free("world", |n| taken.contains(n)) } else { b.body.name.clone().unwrap_or_else(|| crate::free(&format!("body_{i}"), |n| taken.contains(n))) };
        taken.insert(name.clone());
        let mut l = Link { name, ..Link::default() };
        let mut heavy: Option<Heavy> = None;
        for g in &b.body.geoms {
            let (p, w) = match geom(m, e, &mut r, g, base, &mut triangles) { Ok(p) => p, Err(e) => { if i > 0 || g.type_ != GeomType::Plane { r.note(say!("Something of {} is left out: {e}.", l.name)); } continue } };
            if e.groups.is_none_or(|[a, b]| (a..=b).contains(&g.group)) && let Some(w) = w { heavy = Some(heavy.map_or(w, |h| h.plus(&w))); }
            let touches = g.contype != 0 || g.conaffinity != 0;
            if !touches || g.group < 3 { l.looks.push(Piece { grip: None, ..p.clone() }); }
            if touches { l.hits.push(p); }
        }
        let how = m.compiler.inertia_from_geom;
        let said = b.body.inertial.as_ref().filter(|_| how != InertiaFromGeom::True).map(|n| {
            let about = match n.inertia { InertiaSpec::Diagonal([a, b, c]) => [a, b, c, 0.0, 0.0, 0.0], InertiaSpec::Full(f) => f };
            Heavy { mass: n.mass, middle: Vec3::ZERO, about }.moved(&place(&n.pose))
        });
        l.heavy = said.or(if how == InertiaFromGeom::False { None } else { heavy }).filter(|h| h.mass > 0.0 && i > 0 && !nothing(h));
        if let Some(h) = &mut l.heavy { h.mass = h.mass.max(m.compiler.bound_mass); for k in 0..3 { h.about[k] = h.about[k].max(m.compiler.bound_inertia); } }
        of[i] = r.links.len();
        r.links.push(l);
        let Some(parent) = b.parent else { continue };
        let me = of[i];
        let at = place(&b.body.pose);
        let above = of[parent];
        let own = &b.body;
        if parent == 0 && (own.joints.is_empty() || own.joints.iter().any(|j| j.type_ == JointType::Free)) {
            let free = !own.joints.is_empty();
            if free { row.push((None, JointType::Free)); r.loose.push(me); }
            if free || above == usize::MAX { r.stands.insert(me, at); continue; }
        }
        let label = r.links[me].name.clone();
        if own.joints.is_empty() { let n = r.free_joint(&format!("{label}_fixed")); r.joints.push(Joint::new(n, Kind::Fixed, above, me, at)); continue; }
        let (mut up, mut at) = (above, at);
        let last = own.joints.len() - 1;
        for (k, j) in own.joints.iter().enumerate() {
            let down = if k == last { me } else {
                let n = crate::free(&format!("{label}_{}", ["a", "b", "c", "d", "e"][k.min(4)]), |n| taken.contains(n));
                taken.insert(n.clone());
                r.links.push(Link { name: n, between: true, ..Link::default() });
                r.links.len() - 1
            };
            let kind = match j.type_ { JointType::Hinge => Kind::Turn, JointType::Slide => Kind::Slide, JointType::Ball => Kind::Ball, JointType::Free => return Err(say!("{label} is free, but hangs on something")) };
            let name = j.name.clone().unwrap_or_else(|| if last == 0 { format!("{label}_joint") } else { format!("{label}_joint_{}", k + 1) });
            let name = r.free_joint(&name);
            let mut q = Joint::new(name, kind, up, down, at);
            (q.on, q.axis) = (v3(j.pos), v3(j.axis));
            if kind != Kind::Ball && q.axis.normalized().is_none() { return Err(say!("the axis of the joint {} has no direction", q.name)); }
            if j.limited.resolve(m.compiler.autolimits, j.range.is_some()) && let Some([a, b]) = j.range { let end = |v: f64| Some(v).filter(|v| v.abs() < FAR); (q.lo, q.hi) = (end(a), end(b)); }
            (q.damping, q.rubs, q.armature, q.spring, q.rest) = (j.damping, j.frictionloss, j.armature, j.stiffness, if j.stiffness != 0.0 { j.springref } else { 0.0 });
            q.force = j.name.as_ref().and_then(|n| e.force.get(n).copied());
            if j.springdamper.is_some() { r.note(say!("The spring of {} is said by how fast it swings, which is left out.", q.name)); }
            // in the file it is drawn while the joint stands at `ref`. Here everything is drawn at 0
            if q.free() == 1 && j.ref_ != 0.0 { q.at = q.moved(&[-j.ref_]).then(&q.at); refs.insert(r.joints.len(), j.ref_); }
            row.push((Some(r.joints.len()), j.type_));
            r.joints.push(q);
            (up, at) = (down, Place::HOME);
        }
    }
    if m.compiler.set_total_mass > 0.0 { let k = m.compiler.set_total_mass / r.mass().max(1e-12); for l in &mut r.links { l.heavy = l.heavy.map(|h| h.times(k)); } }
    if m.bodies[0].body.geoms.iter().any(|g| matches!(g.type_, GeomType::Plane | GeomType::Hfield)) { r.note(say!("The ground it stands on is left out.")); }
    // where everything is while all joints stand as the file draws them
    let mut q = r.zero();
    for (j, v) in &refs { q[*j][0] = *v; }
    let drawn = r.places(&q);
    let body = |n: &str| m.body_id_by_name(n).map(|b| of[b]).filter(|l| *l != usize::MAX);
    if e.sites { r.note(say!("Things held together at \"sites\" are left out.")); }
    for q in &m.equality {
        match q {
            Equality::Joint(q) if q.common.active => {
                let [mut a0, mut a1, a2, a3, a4] = q.polycoef;
                let (y, x) = (r.joint(&q.joint1), q.joint2.as_ref().map(|x| r.joint(x)));
                let Some(y) = y else { continue };
                match x {
                    Some(Some(x)) if x != y && r.joints[x].free() == 1 && r.joints[y].free() == 1 => {
                        let at = |j: usize| refs.get(&j).copied().unwrap_or(0.0);
                        // round and round nobody would lead
                        let mut o = Some(x);
                        let mut circle = false;
                        for _ in 0..=r.joints.len() { circle |= o == Some(y); o = o.and_then(|o| r.joints[o].follows.map(|f| f.0)); }
                        if circle || r.joints[y].follows.is_some() { let n = r.joints[y].name.clone(); r.note(say!("{n} is coupled more than once. Only the first of it counts.")); continue; }
                        if a2 != 0.0 || a3 != 0.0 || a4 != 0.0 {
                            let n = r.joints[y].name.clone();
                            let curve = |x: f64| q.polycoef.iter().rev().fold(0.0, |s, a| s * x + a);
                            let mut told = say!("{n} follows another joint along a curve. Here it does so along a straight line.");
                            // the straight line that stays nearest to it as far as the leader goes
                            if let (Some(l), Some(h)) = (r.joints[x].lo, r.joints[x].hi) && h > l {
                                let (c, w) = ((l + h) / 2.0 - at(x), (h - l) / 2.0);
                                let u = |i: i32| f64::from(i) / 32.0;
                                let (mut s0, mut s1, mut s2) = (0.0, 0.0, 0.0);
                                for i in -32..=32 { let v = curve(c + w * u(i)); s0 += v; s1 += v * u(i); s2 += u(i) * u(i); }
                                a1 = s1 / s2 / w;
                                a0 = s0 / 65.0 - a1 * c;
                                let far = (-32..=32).map(|i| { let x = c + w * u(i); (curve(x) - a0 - a1 * x).abs() }).fold(0.0, f64::max);
                                told = if r.joints[y].kind == Kind::Slide { say!("{n} follows another joint along a curve. Here it does so along a straight line, at most {:.1} mm beside it.", far * 1000.0) } else { say!("{n} follows another joint along a curve. Here it does so along a straight line, at most {:.1}° beside it.", far.to_degrees()) };
                            }
                            r.note(told);
                        }
                        r.joints[y].follows = Some((x, a1, at(y) + a0 - a1 * at(x)));
                    }
                    _ => { let n = r.joints[y].name.clone(); r.note(say!("{n} is held at one angle, which is left out.")); }
                }
            }
            Equality::Tendon(q) if q.common.active && q.tendon2.is_none() => {
                // several joints whose sum stays: the first of them stands where the others want it
                let Some(t) = m.tendons.iter().find(|t| t.name.as_ref() == Some(&q.tendon1)) else { continue };
                let all: Option<Vec<(usize, f64)>> = t.joints.iter().map(|x| r.joint(&x.joint).map(|j| (j, x.coef))).collect();
                let Some([(to, k), rest @ ..]) = all.as_deref() else { continue };
                if *k == 0.0 || rest.is_empty() || r.follows(*to) || rest.iter().any(|o| o.0 == *to || r.ties.iter().any(|t| t.to == o.0)) { r.note(say!("What the tendon {} holds is left out.", q.tendon1)); continue; }
                let sum: f64 = t.joints.iter().filter_map(|x| Some(refs.get(&r.joint(&x.joint)?).copied().unwrap_or(0.0) * x.coef)).sum();
                r.ties.push(crate::Tie { to: *to, of: rest.iter().map(|(j, c)| (*j, -c / k)).collect(), plus: (q.polycoef[0] + sum) / k });
            }
            Equality::Connect(q) if q.common.active => {
                let (Some(a), Some(b)) = (body(&q.body1), q.body2.as_ref().map_or_else(|| body("world").or(Some(of[0]).filter(|l| *l != usize::MAX)), |b| body(b))) else { if !q.body1.is_empty() { r.note(say!("{} is held at one point of the world, which is left out.", q.body1)); } continue };
                let p = Place { at: v3(q.anchor), ..Place::HOME };
                r.loops.push(Loop { name: q.common.name.clone().unwrap_or_default(), a, b, at: [p, p.then(&drawn[a]).then(&drawn[b].inverse())], firm: false, turns: false });
            }
            Equality::Weld(q) if q.common.active => {
                let (Some(a), Some(b)) = (body(&q.body1), q.body2.as_ref().map_or_else(|| Some(of[0]).filter(|l| *l != usize::MAX), |b| body(b))) else { if !q.body1.is_empty() { r.note(say!("{} is glued to the world, which is left out.", q.body1)); } continue };
                let anchor = Place { at: v3(q.anchor.unwrap_or([0.0; 3])), ..Place::HOME };
                let from = q.relpose.as_ref().map_or_else(|| drawn[b].then(&drawn[a].inverse()), place);
                r.loops.push(Loop { name: q.common.name.clone().unwrap_or_default(), a, b, at: [anchor.then(&from), anchor], firm: true, turns: false });
            }
            Equality::Tendon(_) => r.note(say!("Ropes that are tied to each other are left out.")),
            _ => {}
        }
    }
    hinges(&mut r.loops);
    for x in &m.contact.excludes { if let (Some(a), Some(b)) = (body(&x.body1), body(&x.body2)) { r.apart.push((a, b)); } }
    let mut idle: Vec<String> = vec![];
    let mut mass: Option<Felt> = None;
    for a in &m.actuators {
        let name = a.name.clone().unwrap_or_else(|| a.joint.clone().or(a.tendon.clone()).unwrap_or_else(|| "motor".into()));
        let mut gear = a.gear[0];
        let mut pulls: Vec<(usize, f64)> = a.joint.as_ref().and_then(|j| r.joint(j)).map(|j| (j, gear)).into_iter().collect();
        let j = match (&a.joint, &a.tendon) {
            (Some(j), _) => r.joint(j),
            // a rope over several joints pulls the first one, as strong as all of them together if they follow each other
            (_, Some(t)) => m.tendons.iter().find(|x| x.name.as_ref() == Some(t)).and_then(|t| {
                let all: Vec<(usize, f64)> = t.joints.iter().filter_map(|x| Some((r.joint(&x.joint)?, x.coef))).collect();
                pulls = all.iter().map(|(j, c)| (*j, c * gear)).collect();
                let &(lead, first) = all.iter().find(|a| r.joints[a.0].follows.is_none()).or(all.first())?;
                let k: f64 = all.iter().map(|(i, c)| if *i == lead { *c } else { r.joints[*i].follows.filter(|f| f.0 == lead).map_or(0.0, |f| f.1 * c) }).sum();
                if all.iter().any(|(i, _)| *i != lead && r.joints[*i].follows.is_none_or(|f| f.0 != lead)) { r.note(say!("{name} pulls several joints at once. Here it only pulls {}.", r.joints[lead].name)); }
                gear *= if k == 0.0 { first } else { k };
                Some(lead)
            }),
            _ => None,
        };
        let Some(j) = j.filter(|j| r.joints[*j].free() == 1 && gear != 0.0) else { idle.push(name); continue };
        let (g, b) = (a.gainprm.first().copied().unwrap_or(1.0), |i: usize| a.biasprm.get(i).copied().unwrap_or(0.0));
        let mut told = 1.0;
        let does = match a.kind {
            ActuatorKind::Motor => Drives::Force,
            ActuatorKind::Position => Drives::Place { kp: a.kp.unwrap_or(1.0), kv: a.kv.unwrap_or(0.0) },
            ActuatorKind::Velocity | ActuatorKind::IntVelocity => Drives::Speed { kv: a.kv.unwrap_or(1.0) },
            ActuatorKind::General if a.gain_type.as_deref().is_none_or(|t| t == "fixed") => {
                if a.bias_type.as_deref() != Some("affine") { told = g; Drives::Force } else if b(1) != 0.0 { if g != -b(1) { told = -g / b(1); } Drives::Place { kp: -b(1), kv: -b(2) } } else { told = if b(2) != 0.0 { -g / b(2) } else { 1.0 }; Drives::Speed { kv: -b(2) } }
            }
            _ => { r.note(say!("The motor {name} is of a kind that is not known here, and left out.")); continue }
        };
        // how it brakes may be said as a part of what lets it stop without swinging. That takes what hangs on it
        let does = match does { Drives::Place { kp, kv } if kv < 0.0 => { let m = mass.get_or_insert_with(|| Felt::new(&r, &drawn)); Drives::Place { kp, kv: -2.0 * kv * (kp * m.of(&pulls)).sqrt() } } d => d };
        let lim = |t: mjcf_rs::Tristate, v: Option<[f64; 2]>| v.filter(|_| t.resolve(m.compiler.autolimits, v.is_some()));
        let name = crate::free(&name, |n| r.motors.iter().any(|m| m.name == n));
        let held = e.ranges.get(a.name.as_ref().or(a.joint.as_ref()).unwrap_or(&name)).and_then(|k| { let (l, h) = (r.joints[j].lo?, r.joints[j].hi?); let (m, d) = ((l + h) / 2.0, (h - l) / 2.0 * k); Some([m - d, m + d]).filter(|_| *k > 0.0) });
        let told = lim(a.ctrl_limited, a.ctrl_range.or(held)).map(|v| { let v = v.map(|v| v * told); if v[0] > v[1] { [v[1], v[0]] } else { v } });
        r.motors.push(Motor { name, joint: j, does, gear, told, force: lim(a.force_limited, a.force_range) });
    }
    match &idle[..] { [] => {} [one] => r.note(say!("The motor {one} is left out: it pulls nothing that is known here.")), [one, ..] => r.note(say!("{} motors, such as {one}, are left out: they pull nothing that is known here.", idle.len())) }
    for (i, k) in m.keyframes.iter().enumerate() {
        let wide = |t: &JointType| match t { JointType::Free => 7, JointType::Ball => 4, _ => 1 };
        if k.qpos.len() != row.iter().map(|x| wide(&x.1)).sum::<usize>() { continue; }
        let (mut n, mut at) = (0, vec![]);
        for (j, t) in &row {
            let v = &k.qpos[n..n + wide(t)];
            n += wide(t);
            if let Some(j) = j { at.push((*j, if *t == JointType::Ball { bends(crate::urdf::app_joint_unit([v[0], v[1], v[2], v[3]])).to_vec() } else { v.to_vec() })); }
        }
        r.stances.push(Stance { name: k.name.clone().unwrap_or_else(|| format!("key_{}", i + 1)), at });
    }
    Ok(r)
}
/// How heavy each joint is to move while everything stands at one place: the mass matrix, taken apart.
struct Felt { first: Vec<Option<usize>>, root: Vec<Vec<f64>> }
impl Felt {
    fn new(r: &Robot, at: &[Place]) -> Self {
        // each number of the robot moves all below it: turning about an axis through a point, or sliding
        let mut ways: Vec<(usize, Vec3, Option<Vec3>, f64)> = vec![];
        for l in &r.loose { for a in [Vec3::X, Vec3::Y, Vec3::Z] { ways.push((*l, a, None, 0.0)); ways.push((*l, a, Some(at[*l].at), 0.0)); } }
        let mut first = vec![None; r.joints.len()];
        for (i, j) in r.joints.iter().enumerate() {
            let to = at[j.child];
            let axis = to.dir(j.axis.normalized().unwrap_or(Vec3::Z));
            first[i] = Some(ways.len()).filter(|_| j.free() > 0);
            match j.kind { Kind::Turn => ways.push((j.child, axis, Some(to.point(j.on)), j.armature)), Kind::Slide => ways.push((j.child, axis, None, j.armature)), Kind::Ball => for a in [Vec3::X, Vec3::Y, Vec3::Z] { ways.push((j.child, to.dir(a), Some(to.point(j.on)), j.armature)); }, _ => first[i] = None }
        }
        let n = ways.len();
        let mut m = vec![vec![0.0; n]; n];
        let up: HashMap<usize, usize> = r.joints.iter().map(|j| (j.child, j.parent)).collect();
        for (l, k) in r.links.iter().enumerate() {
            let Some(h) = k.heavy else { continue };
            let h = h.moved(&at[l]);
            let [xx, yy, zz, xy, xz, yz] = h.about;
            let mut above = vec![l];
            while let Some(p) = above.last().and_then(|l| up.get(l)) { above.push(*p); }
            let by: Vec<(usize, Vec3, Vec3)> = ways.iter().enumerate().filter(|w| above.contains(&w.1.0)).map(|(i, (_, a, on, _))| match on { Some(o) => (i, a.cross(h.middle - *o), *a), None => (i, *a, Vec3::ZERO) }).collect();
            for (i, v, w) in &by { let t = Vec3::new(xx * w.x + xy * w.y + xz * w.z, xy * w.x + yy * w.y + yz * w.z, xz * w.x + yz * w.y + zz * w.z); for (j, u, q) in &by { m[*i][*j] += h.mass * v.dot(*u) + t.dot(*q); } }
        }
        for (i, w) in ways.iter().enumerate() { m[i][i] += w.3; }
        // Cholesky
        for i in 0..n { for j in 0..=i { let s = m[i][j] - (0..j).map(|k| m[i][k] * m[j][k]).sum::<f64>(); m[i][j] = if i == j { s.max(1e-300).sqrt() } else { s / m[j][j] }; } }
        Self { first, root: m }
    }
    /// What a motor feels that pulls these joints, each so many times.
    fn of(&self, pulls: &[(usize, f64)]) -> f64 {
        let n = self.root.len();
        let mut x = vec![0.0; n];
        for (j, k) in pulls { if let Some(i) = self.first[*j] { x[i] += k; } }
        for i in 0..n { x[i] = (x[i] - (0..i).map(|k| self.root[i][k] * x[k]).sum::<f64>()) / self.root[i][i]; }
        1.0 / x.iter().map(|x| x * x).sum::<f64>().max(1e-300)
    }
}
/// Whether that is what is only written because a thing without weight is not allowed.
fn nothing(h: &Heavy) -> bool { h.mass == NOTHING.mass && h.about[..3].iter().all(|v| (v - NOTHING.about[0]).abs() < 1e-14) }
/// What stands for "no end".
const FAR: f64 = 1e5;

/// The three turns of a ball, about x, y and z of what it holds, for a turn as four numbers.
pub fn bends(q: [f64; 4]) -> [f64; 3] {
    let p = Place { at: Vec3::ZERO, turn: q };
    let (x, y, z) = (p.dir(Vec3::X), p.dir(Vec3::Y), p.dir(Vec3::Z));
    let b = z.x.clamp(-1.0, 1.0).asin();
    if z.x.abs() > 1.0 - 1e-12 { return [y.z.atan2(y.y), b, 0.0]; }
    [(-z.y).atan2(z.z), b, (-y.x).atan2(x.x)]
}

/// Two points that are held on one line are a hinge, if their names say that they were written so.
fn hinges(l: &mut Vec<Loop>) {
    let mut i = 0;
    while i < l.len() {
        let two = l.iter().position(|b| !l[i].name.is_empty() && b.name == format!("{}{AXIS}", l[i].name) && b.a == l[i].a && b.b == l[i].b);
        if let Some(k) = two {
            let b = l[k].at;
            for s in 0..2 { if let Some(d) = (b[s].at - l[i].at[s].at).normalized() { l[i].at[s] = along(l[i].at[s].at, d); } }
            l[i].turns = true;
            l.remove(k);
            if k < i { i -= 1; }
        }
        i += 1;
    }
}
const AXIS: &str = "_axis";

/// What MuJoCo sees of a file: of an OBJ with several things in it only the first.
fn first(r: &Robot, f: &Path) -> Option<app_mesh::Meshes> {
    let mut m = skin::load(r, f).ok()?;
    if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("obj")) { m.bodies.truncate(1); }
    Some(m)
}
/// What a mesh weighs, in the way it says itself.
fn weigh(m: &Model, e: &Extra, a: &mjcf_rs::assets::Mesh, t: &app_mesh::Mesh, density: f64) -> Option<Heavy> {
    let all = || skin::corners(t).collect::<Vec<_>>();
    match a.inertia {
        _ if !a.name.as_ref().is_some_and(|n| e.weighed.contains(n)) => if m.compiler.exact_mesh_inertia { skin::weigh(t, density) } else { Heavy::as_mujoco(&all(), density) },
        MeshInertia::Exact => skin::weigh(t, density),
        MeshInertia::Convex => skin::hull(&t.corners).and_then(|h| skin::weigh(&h, density)),
        MeshInertia::Shell => Heavy::of_skin(&all(), density),
        MeshInertia::Legacy => Heavy::as_mujoco(&all(), density),
    }
}
/// A geom as a piece, and what it weighs.
fn geom(m: &Model, e: &Extra, r: &mut Robot, g: &Geom, base: &Path, known: &mut HashMap<PathBuf, Option<app_mesh::Meshes>>) -> Result<(Piece, Option<Heavy>), Said> {
    let mut at = place(&g.pose);
    let mut size = g.size;
    if let Some([a, b, c, d, e, f]) = g.fromto {
        let (p, q) = (Vec3::new(a, b, c), Vec3::new(d, e, f));
        let z = (q - p).normalized().ok_or(say!("it is as long as nothing"))?;
        at = along((p + q) * 0.5, z).then(&at);
        let half = (q - p).norm() / 2.0;
        match g.type_ { GeomType::Capsule | GeomType::Cylinder => size[1] = half, _ => { if size[1] == 0.0 { size[1] = size[0]; } size[2] = half; } }
    }
    let mut own = None;
    if let Some(n) = &g.mesh {
        let a = m.assets.mesh(n).ok_or_else(|| say!("the mesh {n} is not there"))?;
        let file = match (m.resolve_mesh_file(a, base), &a.inline_vertices) {
            (Some(f), _) => f,
            (None, Some(v)) => {
                let file = PathBuf::from(format!("{}.stl", n.replace(['/', '\\'], "_")));
                if !r.made.iter().any(|m| m.0 == file) {
                    let p: Vec<Vec3> = v.chunks_exact(3).map(|c| Vec3::new(c[0], c[1], c[2])).collect();
                    let mesh = match &a.inline_faces { Some(f) => app_mesh::Mesh { triangles: f.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).filter(|t| t.iter().all(|c| (*c as usize) < p.len())).collect(), corners: p }, None => skin::hull(&p).ok_or(say!("it is flat"))? };
                    r.made.push((file.clone(), skin::stl(&mesh, 1.0)));
                }
                file
            }
            _ => return Err(say!("the mesh {n} has no file")),
        };
        // the file is moved back by this before anything else happens to it
        let to = place(&a.refpose);
        let s = v3(a.scale);
        let back = Place { at: Vec3::new(to.at.x * s.x, to.at.y * s.y, to.at.z * s.z), ..to }.inverse();
        at = if g.type_ == GeomType::Mesh { back.then(&at) } else { at };
        own = Some((file, a, back));
    }
    let shape = match g.type_ {
        GeomType::Plane => return Err(say!("an endless plane is no part")),
        GeomType::Hfield => return Err(say!("a landscape is no part")),
        GeomType::Sdf => return Err(say!("its shape is made by a program")),
        GeomType::Mesh => { let (f, a, _) = own.as_ref().ok_or(say!("its mesh is not named"))?; Shape::Mesh { file: f.clone(), scale: a.scale } }
        _ => {
            if let Some((f, a, back)) = &own {
                // the simple shape that turns as heavily as the mesh
                let t = known.entry(f.clone()).or_insert_with(|| first(r, f)).as_ref().ok_or_else(|| say!("{} cannot be read", f.display()))?;
                let (p, i) = weigh(m, e, a, &skin::one(t, a.scale), 1.0).map(|h| (h.mass, h.main_axes())).map(|(m, (p, i))| (p, i.map(|i| i / m))).ok_or(say!("its mesh has no inside"))?;
                let half = [i[1] + i[2] - i[0], i[0] + i[2] - i[1], i[0] + i[1] - i[2]].map(|v| (1.5 * v.max(0.0)).sqrt());
                // the longest one is z
                let k = (0..3).max_by(|a, b| half[*a].total_cmp(&half[*b])).unwrap_or(2);
                let (x, y) = ((k + 1) % 3, (k + 2) % 3);
                let axis = [Vec3::X, Vec3::Y, Vec3::Z];
                let turn = kern_math::Frame::new(Vec3::ZERO, axis[k], axis[x]).map_or(Place::HOME, |f| Place::from_frame(&f));
                at = turn.then(&p).then(back).then(&at);
                let (a, b, c) = (half[x], half[y], half[k]);
                size = match g.type_ { GeomType::Sphere => [(a + b + c) / 3.0, 0.0, 0.0], GeomType::Capsule => { let r = (a + b) / 2.0; [r, (c - r / 2.0).max(0.0), 0.0] } GeomType::Cylinder => [(a + b) / 2.0, c, 0.0], _ => [a, b, c] };
            }
            let [a, b, c] = size;
            match g.type_ { GeomType::Sphere => Shape::Ball { r: a }, GeomType::Capsule => Shape::Capsule { r: a, l: 2.0 * b }, GeomType::Cylinder => Shape::Cylinder { r: a, l: 2.0 * b }, GeomType::Ellipsoid => Shape::Ellipsoid([a, b, c]), _ => Shape::Box([2.0 * a, 2.0 * b, 2.0 * c]) }
        }
    };
    // with a weight of its own only the shape counts
    let density = if g.mass.is_some() { 1000.0 } else { g.density.unwrap_or(m.compiler.inertia_density) };
    let heavy = match &shape {
        Shape::Mesh { file, scale } => {
            let t = known.entry(file.clone()).or_insert_with(|| first(r, file));
            t.as_ref().zip(own.as_ref()).and_then(|(t, o)| weigh(m, e, o.1, &skin::one(t, *scale), density))
        }
        s => Heavy::of_shape(s, density),
    };
    let heavy = match g.mass { Some(w) => heavy.filter(|_| w > 0.0).map(|h| h.times(w / h.mass)), None => heavy }.filter(|h| h.mass > 0.0).map(|h| h.moved(&at));
    let mut p = Piece::new(g.name.clone().unwrap_or_default(), at, shape);
    p.color = g.rgba.or_else(|| m.assets.material(g.material.as_deref()?)?.rgba);
    p.grip = Some(g.friction[0]).filter(|f| *f != 1.0);
    Ok((p, heavy))
}

/// As a text. `mesh` says how a file of triangles is called in it.
pub fn write(r: &Robot, mesh: &dyn Fn(&Path) -> String) -> (String, Vec<Said>) {
    let mut say = vec![];
    let mut r = r.simple(false, true, true);
    r.mend(&mut say);
    // only the world itself is called so there
    if let Some(l) = r.link("world").filter(|l| !is_world(&r, *l)) { let n = r.free_link("world_link"); say.push(say!("The link world is called {n} there.")); r.links[l].name = n; }
    let mut o = Out::new();
    o.nest("mujoco", &[("model", if r.name.is_empty() { "robot".into() } else { r.name.clone() })]);
    let c = vec![("angle", "radian".to_string()), ("autolimits", "true".into()), ("inertiafromgeom", "false".into())];
    o.one("compiler", &c);
    o.one("option", &[("integrator", "implicitfast".into())]);
    o.nest("default", &[]);
    // the usual way: what is seen in group 2, what touches in group 3
    o.nest("default", &[("class", "visual".into())]);
    o.one("geom", &[("contype", "0".into()), ("conaffinity", "0".into()), ("group", "2".into())]);
    o.end();
    o.nest("default", &[("class", "collision".into())]);
    o.one("geom", &[("group", "3".into())]);
    o.end();
    o.end();
    // every file once for each size. Links say what they weigh, so no mesh has to have an inside: many are only a skin
    let mut files: Vec<(String, PathBuf, [f64; 3])> = vec![];
    let mut all: Vec<&Piece> = r.links.iter().flat_map(|l| l.looks.iter().chain(&l.hits)).collect();
    let key = |p: &Piece| match &p.shape { Shape::Mesh { file, scale } => (file.clone(), nums(scale)), _ => Default::default() };
    all.sort_by_key(|p| key(p));
    for p in all {
        if let Shape::Mesh { file, scale } = &p.shape && !files.iter().any(|f| &f.1 == file && &f.2 == scale) {
            let base = file.file_stem().map_or_else(|| "mesh".into(), |s| s.to_string_lossy().into_owned());
            files.push((crate::free(&base, |n| files.iter().any(|f| f.0 == n)), file.clone(), *scale));
        }
    }
    if !files.is_empty() {
        o.nest("asset", &[]);
        for (n, f, s) in &files { let mut a = vec![("name", n.clone()), ("file", mesh(f)), ("inertia", "shell".into())]; if *s != [1.0; 3] { a.push(("scale", nums(s))); } o.one("mesh", &a); }
        o.end();
    }
    let mut w = Bodies { r: &r, files: &files, names: HashSet::new(), order: vec![], out: o };
    w.out.nest("worldbody", &[]);
    for l in r.roots() { w.body(l, &mut say); }
    w.out.end();
    let Bodies { order, out: mut o, .. } = w;
    let world = |l: usize| is_world(&r, l);
    if !r.apart.is_empty() { o.nest("contact", &[]); for (a, b) in &r.apart { let n = |l: usize| if world(l) { "world".to_string() } else { r.links[l].name.clone() }; o.one("exclude", &[("body1", n(*a)), ("body2", n(*b))]); } o.end(); }
    let rope = |t: &crate::Tie| format!("{}_gears", r.joints[t.to].name);
    if !r.ties.is_empty() {
        o.nest("tendon", &[]);
        for t in &r.ties { o.nest("fixed", &[("name", rope(t))]); for (j, by) in [(t.to, 1.0)].into_iter().chain(t.of.iter().map(|o| (o.0, -o.1))) { o.one("joint", &[("joint", r.joints[j].name.clone()), ("coef", num(by))]); } o.end(); }
        o.end();
    }
    if !r.loops.is_empty() || r.joints.iter().any(|j| j.follows.is_some()) || !r.ties.is_empty() {
        o.nest("equality", &[]);
        for t in &r.ties { o.one("tendon", &[("tendon1", rope(t)), ("polycoef", nums(&[t.plus, 0.0, 0.0, 0.0, 0.0]))]); }
        for j in order.iter().filter_map(|j| j.ok()).map(|j| &r.joints[j]) { if let Some((of, by, plus)) = j.follows { o.one("joint", &[("joint1", j.name.clone()), ("joint2", r.joints[of].name.clone()), ("polycoef", nums(&[plus, by, 0.0, 0.0, 0.0]))]); } }
        for (i, l) in r.loops.iter().enumerate() {
            let name = if l.name.is_empty() { crate::free(&format!("loop_{}", i + 1), |n| r.loops.iter().any(|l| l.name == n)) } else { l.name.clone() };
            let who = |a: usize, b: usize| { let mut v = vec![("body1", r.links[a].name.clone())]; if !world(b) { v.push(("body2", r.links[b].name.clone())); } v };
            // the world can only be the second one
            let (a, b, at) = if world(l.a) { (l.b, l.a, [l.at[1], l.at[0]]) } else { (l.a, l.b, l.at) };
            let mut one = |tag: &str, name: String, more: Vec<(&'static str, String)>| { let mut v = vec![("name", name)]; v.extend(who(a, b)); v.extend(more); o.one(tag, &v); };
            if l.firm {
                // where b stands as seen from a
                let p = at[1].inverse().then(&at[0]);
                one("weld", name, vec![("anchor", vec(at[1].at)), ("relpose", format!("{} {}", vec(p.at), near(&p.turn)))]);
            } else {
                one("connect", name.clone(), vec![("anchor", vec(at[0].at))]);
                // a second point on the axis leaves only the turn about it
                if l.turns { one("connect", format!("{name}{AXIS}"), vec![("anchor", vec(at[0].point(Vec3::Z * 0.02)))]); }
            }
        }
        o.end();
    }
    if !r.motors.is_empty() {
        o.nest("actuator", &[]);
        for m in &r.motors {
            let (tag, more) = match m.does { Drives::Force => ("motor", vec![]), Drives::Place { kp, kv } => ("position", vec![("kp", num(kp)), ("kv", num(kv))]), Drives::Speed { kv } => ("velocity", vec![("kv", num(kv))]) };
            let mut a = vec![("name", m.name.clone()), ("joint", r.joints[m.joint].name.clone())];
            a.extend(more);
            if m.gear != 1.0 { a.push(("gear", num(m.gear))); }
            if let Some(v) = m.told { a.push(("ctrlrange", nums(&v))); }
            if let Some(v) = m.force { a.push(("forcerange", nums(&v))); }
            o.one(tag, &a);
        }
        o.end();
    }
    if !r.stances.is_empty() {
        o.nest("keyframe", &[]);
        for s in &r.stances {
            let mut q = r.zero();
            for (j, v) in &s.at { if q[*j].len() == v.len() { q[*j].clone_from(v); } }
            r.along(&mut q);
            let mut all = vec![];
            for x in &order { match *x { Ok(j) if r.joints[j].kind == Kind::Ball => all.extend(r.joints[j].moved(&q[j]).turn), Ok(j) => all.push(q[j][0]), Err(l) => { let p = r.stands.get(&l).copied().unwrap_or(Place::HOME); all.extend([p.at.x, p.at.y, p.at.z]); all.extend(p.turn); } } }
            o.one("key", &[("name", s.name.clone()), ("qpos", nums(&all))]);
        }
        o.end();
    }
    if r.joints.iter().any(|j| j.speed.is_some()) { say.push(say!("MJCF has no place for how fast a joint may be, so that is left out.")); }
    o.end();
    (o.text, say)
}
/// The link that is the world itself, and no body there.
fn is_world(r: &Robot, l: usize) -> bool { r.links[l].name == "world" && r.holds(l).is_none() && r.links[l].heavy.is_none() && !r.loose.contains(&l) && r.stands.get(&l).is_none_or(|p| *p == Place::HOME) }

/// Writes link by link. `order` holds the joints as MuJoCo counts them, and links that are free.
struct Bodies<'a> { r: &'a Robot, files: &'a [(String, PathBuf, [f64; 3])], names: HashSet<String>, order: Vec<Result<usize, usize>>, out: Out }
impl Bodies<'_> {
    fn body(&mut self, l: usize, say: &mut Vec<Said>) {
        let r = self.r;
        let world = is_world(r, l);
        let below = |l: usize| r.joints.iter().enumerate().filter(move |j| j.1.parent == l);
        let mut chain: Vec<usize> = r.holds(l).into_iter().collect();
        // links that only stand between two joints are one body with several joints there
        let one = |j: usize| matches!(r.joints[j].kind, Kind::Turn | Kind::Slide);
        while let Some(&j) = chain.last() {
            let up = r.joints[j].parent;
            if !(one(j) && thin(r, up) && below(up).count() == 1) { break; }
            let Some(k) = r.holds(up).filter(|k| one(*k)) else { break };
            chain.push(k);
        }
        chain.reverse();
        if !world {
            let mut at = Place::HOME;
            for j in chain.iter().rev() { at = at.then(&r.joints[*j].at); }
            if chain.is_empty() { at = r.stands.get(&l).copied().unwrap_or(Place::HOME); }
            let mut a = vec![("name", r.links[l].name.clone())];
            put(&mut a, &at);
            self.out.nest("body", &a);
            if chain.is_empty() && r.loose.contains(&l) { self.out.one("freejoint", &[("name", crate::free(&format!("{}_free", r.links[l].name), |n| r.joint(n).is_some()))]); self.order.push(Err(l)); }
            let moves = !chain.iter().all(|j| r.joints[*j].free() == 0) || r.loose.contains(&l);
            for (i, &j) in chain.iter().enumerate() {
                let q = &r.joints[j];
                // where the link it holds is, as seen from the last one of them
                let mut from = Place::HOME;
                for k in chain[i + 1..].iter().rev() { from = from.then(&r.joints[*k].at); }
                let from = from.inverse();
                self.joint(j, q, from.dir(q.axis.normalized().unwrap_or(Vec3::Z)), from.point(q.on), say);
            }
            let h = r.links[l].heavy.or(moves.then_some(NOTHING));
            if let Some(h) = h {
                let t = h.about;
                let round = t[3..].iter().all(|v| v.abs() <= 1e-11 * t[2].abs().max(t[0].abs()));
                self.out.one("inertial", &[("pos", vec(h.middle)), ("mass", num(h.mass)), if round { ("diaginertia", nums(&t[..3])) } else { ("fullinertia", nums(&t)) }]);
            }
        }
        self.geoms(l);
        // through the thin ones to the next real one
        for mut n in below(l).map(|j| j.1.child).collect::<Vec<_>>() {
            loop {
                let only: Vec<usize> = below(n).map(|j| j.0).collect();
                if !(thin(r, n) && only.len() == 1 && one(only[0]) && r.holds(n).is_some_and(one)) { break; }
                n = r.joints[only[0]].child;
            }
            self.body(n, say);
        }
        if !world { self.out.end(); }
    }
    fn joint(&mut self, j: usize, q: &Joint, axis: Vec3, on: Vec3, say: &mut Vec<Said>) {
        let kind = match q.kind { Kind::Turn => "hinge", Kind::Slide => "slide", Kind::Ball => "ball", Kind::Fixed => return, _ => { say.push(say!("{} holds nothing in MuJoCo, where only what stands in the world can be free.", q.name)); return } };
        self.order.push(Ok(j));
        let mut a = vec![("name", q.name.clone()), ("type", kind.to_string())];
        let at = vec(on); if at != "0 0 0" { a.push(("pos", at)); }
        if q.kind != Kind::Ball { a.push(("axis", vec(axis))); }
        match (q.lo, q.hi) { (None, None) => {} (l, h) => a.push(("range", nums(&[l.unwrap_or(-10.0 * FAR), h.unwrap_or(10.0 * FAR)]))) }
        if let Some(f) = q.force { a.push(("actuatorfrcrange", nums(&[-f, f]))); }
        for (k, v) in [("damping", q.damping), ("frictionloss", q.rubs), ("armature", q.armature), ("stiffness", q.spring), ("springref", q.rest)] { if v != 0.0 { a.push((k, num(v))); } }
        self.out.one("joint", &a);
    }
    fn geoms(&mut self, l: usize) {
        let l = &self.r.links[l];
        let same = |a: &Piece, b: &Piece| a.at == b.at && a.shape == b.shape;
        let mut done = vec![false; l.hits.len()];
        for p in &l.looks {
            let both = (0..l.hits.len()).find(|i| !done[*i] && same(p, &l.hits[*i]));
            if let Some(i) = both { done[i] = true; }
            self.geom(p, both.map(|i| &l.hits[i]), None.or(if both.is_some() { None } else { Some("visual") }));
        }
        for (p, _) in l.hits.iter().zip(done).filter(|d| !d.1) { self.geom(p, Some(p), Some("collision")); }
    }
    fn geom(&mut self, p: &Piece, hit: Option<&Piece>, class: Option<&str>) {
        let mut a = vec![];
        let name = hit.map(|h| &h.name).filter(|n| !n.is_empty()).unwrap_or(&p.name);
        if !name.is_empty() && self.names.insert(name.clone()) { a.push(("name", name.clone())); }
        if let Some(c) = class { a.push(("class", c.into())); }
        let (t, s) = match &p.shape {
            Shape::Box(s) => ("box", s.map(|v| v / 2.0).to_vec()), Shape::Cylinder { r, l } => ("cylinder", vec![*r, l / 2.0]), Shape::Capsule { r, l } => ("capsule", vec![*r, l / 2.0]), Shape::Ball { r } => ("sphere", vec![*r]), Shape::Ellipsoid(s) => ("ellipsoid", s.to_vec()), Shape::Mesh { .. } => ("mesh", vec![]),
        };
        a.push(("type", t.into()));
        if let Shape::Mesh { file, scale } = &p.shape { if let Some(f) = self.files.iter().find(|f| &f.1 == file && &f.2 == scale) { a.push(("mesh", f.0.clone())); } } else { a.push(("size", nums(&s))); }
        put(&mut a, &p.at);
        if let Some(c) = p.color { a.push(("rgba", nums(&c))); }
        if let Some(g) = hit.and_then(|h| h.grip) { a.push(("friction", num(g))); }
        self.out.one("geom", &a);
    }
}
fn put(a: &mut Vec<(&str, String)>, p: &Place) { let at = vec(p.at); if at != "0 0 0" { a.push(("pos", at)); } let q = near(&p.turn); if q != "1 0 0 0" && q != "-1 0 0 0" { a.push(("quat", q)); } }
/// A link that is nothing but the place between two joints.
fn thin(r: &Robot, l: usize) -> bool {
    let k = &r.links[l];
    k.between && k.looks.is_empty() && k.hits.is_empty() && k.heavy.is_none_or(|h| h.mass <= NOTHING.mass) && r.holds(l).is_some() && !r.loops.iter().any(|o| o.a == l || o.b == l)
}
/// How heavy each joint is to move while all stand at 0 and the others are held, in kg m² or in kg.
pub(crate) fn felt(r: &Robot) -> Vec<f64> {
    let f = Felt::new(r, &r.places(&r.zero()));
    (0..r.joints.len()).map(|j| f.first[j].map_or(0.0, |i| f.root[i][..=i].iter().map(|v| v * v).sum())).collect()
}
