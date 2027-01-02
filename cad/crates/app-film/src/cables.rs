//! `cable` in a script: whether a cable, a hose or a pipe between two bodies is long enough, never caught and never bent too sharply, however
//! the joints move. In the project that `assembly` writes it is one that can be pulled at.
use ecad_say::{Said, say, word};
use crate::joints::{Built, Joints, fine, skin};
use crate::words::{Given, place};
use app_cable::plan::{Run, Solid, plan};
use app_doc::app_joint::CompId;
use app_doc::cables::Cable;
use kern_math::{Aabb3, Transform, Vec3};
use kern_occt::show::show;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

/// One that was asked for. Its stops say where they are in the script, and `on` which of the two bodies holds them: 0 or 1.
#[derive(Clone, Debug)]
pub struct Lay { pub cable: Cable, pub ends: [Given; 2] }

/// What it came to, and what is wrong with it.
pub struct Told { pub line: Said, pub wrong: Vec<Said> }

impl Lay {
    /// The same with its stops on real components. `back` leads from where the script has something to where the component sees it.
    pub fn on(&self, bodies: &[Given], comps: &[CompId], back: &dyn Fn(CompId) -> Transform) -> Option<Cable> {
        let mut c = self.cable.clone();
        for s in &mut c.stops {
            let on = comps[place(&self.ends[s.on as usize], bodies)?];
            let t = back(on);
            let (p, w) = (t.point(s.p()), s.w().map(|w| t.direction(w)));
            (s.on, s.at, s.way) = (on.number(), [p.x, p.y, p.z], w.map(|w| [w.x, w.y, w.z]));
        }
        Some(c)
    }
}

/// Lays all of them, with `more` bodies in their way.
pub fn lay(joints: &Joints, more: &[Given], built: &Built) -> Result<Vec<Told>, Said> {
    if joints.cables.is_empty() { return Ok(vec![]); }
    let mut bodies: Vec<Given> = vec![];
    for g in joints.list.iter().flat_map(|j| j.a.iter().chain(&j.b)).chain(&joints.held).chain(more).chain(joints.cables.iter().flat_map(|c| &c.ends)) { if place(g, &bodies).is_none() { bodies.push(g.clone()); } }
    // everything begins as the bodies were built
    let m = Joints { set: vec![], ..joints.clone() }.build(&bodies, built)?;
    let (mut solids, mut names) = (vec![], vec![]);
    for (g, c) in bodies.iter().zip(&m.comps) {
        let name = g.name.as_deref().unwrap_or(word!("a body"));
        for b in built.get(&g.id).ok_or_else(|| say!("{name} was not built"))?.iter() {
            let f = fine(b)?;
            solids.push(Solid { comp: *c, at: Transform::IDENTITY, skin: skin(&show(b, f).map_err(|e| e.message)?, f.chord), sheet: false, tag: names.len() });
            names.push(name);
        }
    }
    let mut all: BTreeMap<u32, Cable> = BTreeMap::new();
    for (i, l) in joints.cables.iter().enumerate() {
        let mut c = l.on(&bodies, &m.comps, &|_| Transform::IDENTITY).ok_or(say!("a cable lost its body"))?;
        let n = c.stops.len();
        for k in [0, n - 1] {
            let s = &mut c.stops[k];
            let near = solids.iter().filter(|b| b.comp.number() == s.on).filter_map(|b| nearest(b, s.p())).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
            let Some((d, out)) = near else { let of = Said::known(l.ends[usize::from(k > 0)].name.as_deref().unwrap_or(word!("its body")).to_string()); return Err(if k == 0 { say!("{}: it begins more than {REACH} mm away from {of}", c.name) } else { say!("{}: it ends more than {REACH} mm away from {of}", c.name) }) };
            if s.way.is_none() { s.way = Some([out.x, out.y, out.z]); }
            // a point inside of its body is one on the surface
            if d < 0.0 { let p = s.p() - out * d; s.at = [p.x, p.y, p.z]; }
        }
        all.insert(i as u32, c);
    }
    let meant: BTreeSet<(CompId, CompId)> = joints.list.iter().flat_map(|j| j.a.iter().flat_map(|a| j.b.iter().map(move |b| (a, b)))).filter_map(|(a, b)| Some((m.comps[place(a, &bodies)?], m.comps[place(b, &bodies)?]))).collect();
    let runs = plan(&m.asm, &all, &solids, &meant, &BTreeMap::new(), &AtomicBool::new(false)).ok_or(say!("the cables were not laid"))?;
    Ok(all.iter().filter_map(|(k, c)| Some(told(c, runs.get(k)?, &|t| if t < names.len() { Said::known(names[t].to_string()) } else { all.get(&((t - app_cable::plan::OTHER) as u32)).map_or(say!("another cable"), |c| Said::name(c.name.clone())) }))).collect())
}
/// So near to a body its plug has to be.
const REACH: f64 = 5.0;
/// How far a body is from there, and the way out of it.
fn nearest(b: &Solid, p: Vec3) -> Option<(f64, Vec3)> {
    let world = app_cable::world::World { bodies: vec![app_cable::world::Body { group: 0, at: b.at, skin: b.skin.clone(), sheet: false, tag: 0 }] };
    let w = world.stand(&[Transform::IDENTITY], Aabb3::from_points([p]).inflate(REACH)).nearest(p, REACH)?;
    Some((w.d, w.n))
}
fn told(c: &Cable, r: &Run, what: &dyn Fn(usize) -> Said) -> Told {
    let n = |v: f64| format!("{}", (v * 10.0).round() / 10.0 + 0.0);
    let mut line = say!("{}: {} mm long, ⌀{}", c.name, n(r.length), n(r.d));
    if r.bend.is_finite() { line = line.then(say!(", its tightest bend is R {}", n(r.bend)), ""); }
    if r.gap.is_finite() { line = line.then(say!(", {} mm of air at least", n(r.gap)), ""); }
    if r.moves() { line = line.then(say!(", tried in {} positions of {}", r.travel.moves.spots.len(), r.travel.ways.iter().filter(|w| w.pulls).map(|w| w.name.clone()).reduce(|a, b| a.then(b, ", ")).unwrap_or_default()), ""); }
    if r.usual > r.allowed + 0.05 && c.bend.is_none() && r.wrong.is_empty() { line = line.then(say!(". There is only room for R {}, R {} is usual", n(r.allowed), n(r.usual)), ""); }
    Told { line, wrong: r.wrong.iter().map(|w| say!("{}: {}", c.name, r.say(w, what))).collect() }
}
