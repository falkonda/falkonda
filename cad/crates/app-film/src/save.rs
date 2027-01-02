//! An assembly out of a script, as a project that the app opens: every shape is a part, every body a component, and the joints hold them.
use crate::same::{Shape, one_of_many};
use crate::words::{Save, name, place};
use crate::{Built, usual};
use app_doc::app_joint::{CompId, Place};
use app_doc::assembly::{Assembly, Comp, Grip, Of};
use app_doc::names::Face;
use app_doc::pic::Skin;
use app_doc::stack::{Spot, Stack};
use app_doc::steps::{File, Pick};
use app_doc::{Body as Name, Does, Part, Project, What};
use kern_math::Vec3;
use kern_occt::{Body, Occt};
use app_doc::tables::material;
use app_mesh::Mesh;
use app_robot::asm::{How, Skin as Skin3, out};
use app_robot::skin::weigh;
use app_robot::{Heavy, Robot};
use kern_occt::show::{Fine, show};
use std::collections::HashMap;
use kern_script::kernel::{Ctx, Format, Kernel, Part as Named};
use std::sync::Arc;

/// What a part of this surface is most probably made of.
fn made_of(s: Skin) -> &'static str { match s { Skin::Steel | Skin::Oxide | Skin::Zinc | Skin::Chrome | Skin::Iron => "steel", s if s.plastic() => "petg", _ => "al6061" } }

/// A part that holds exact solids.
fn part(n: &str, bodies: &[Body], material: &str) -> Result<Part, String> {
    let text = Occt.write(&Ctx::new(0, Default::default()), Format::Step, &[Named { name: n, bodies }]).map_err(|e| e.message)?;
    let mut p = Part::new(n);
    p.material = material.into();
    let id = p.add(Does::File(File { name: format!("{n}.step"), data: Arc::new(String::from_utf8(text).map_err(|_| "it could not be written as text")?), seen: true }));
    if let Some(s) = p.step_mut(id) { s.name = n.into(); }
    p.now = p.steps.len();
    Ok(p)
}

/// A project, and what each component is made of: the body of the script that has its shape.
fn whole(q: &Save, built: &Built) -> Result<(Project, Vec<(u32, u32, Vec<Body>, app_doc::pic::Coat)>), String> {
    // whatever a joint holds is in it, too
    let mut bodies = q.bodies.clone();
    for g in q.joints.list.iter().flat_map(|j| j.a.iter().chain(&j.b)) { if place(g, &bodies).is_none() { bodies.push(g.clone()); } }
    for g in q.joints.cables.iter().flat_map(|c| &c.ends) { if place(g, &bodies).is_none() { bodies.push(g.clone()); } }
    for g in q.joints.gaps.iter().flat_map(|c| &c.ends) { if place(g, &bodies).is_none() { bodies.push(g.clone()); } }
    let mut m = q.joints.build(&bodies, built)?;
    let (mut all, mut doc) = (Project::new(&q.name), Assembly::new(&q.name));
    doc.pic = app_doc::pic::Pic { bodies: Default::default(), ..q.pic.clone() };
    // every different shape once: its part, where it stands, and its surface
    let mut kinds: Vec<(u32, Option<Shape>, app_doc::pic::Coat)> = vec![];
    let mut moved: Vec<(CompId, Place)> = vec![];
    let mut made = vec![];
    for (i, (g, c)) in bodies.iter().zip(&m.comps).enumerate() {
        let called = g.name.as_deref().unwrap_or("Part");
        let l = built.get(&g.id).ok_or_else(|| format!("{called} was not built"))?;
        let coat = q.pic.bodies.get(&name(i)).copied().unwrap_or_else(|| usual(g.name.as_deref()));
        let own = if let [b] = &l[..] { Shape::of(b) } else { None };
        let twin = own.as_ref().and_then(|o| kinds.iter().find_map(|(id, s, k)| (made_of(k.skin) == made_of(coat.skin)).then(|| Some((*id, s.as_ref()?.onto(o)?))).flatten()));
        let (id, at) = match twin {
            Some(t) => t,
            None => { let id = all.add(What::Part(part(&all_name(&all, one_of_many(called)), l, made_of(coat.skin))?)); kinds.push((id, own, coat)); (id, Place::HOME) }
        };
        // a copy shows the shape of the first one
        let shape = made.iter().find(|m: &&(u32, u32, Vec<Body>, app_doc::pic::Coat)| m.1 == id).map_or_else(|| l.to_vec(), |m| m.2.clone());
        made.push((c.number(), id, shape, coat));
        doc.comps.insert(c.number(), Comp { of: Of::Part(id), ..Comp::default() });
        if q.pic.bodies.contains_key(&name(i)) { for k in 0..l.len() { doc.pic.bodies.insert(Name { step: c.number(), piece: k as u32 }, coat); } }
        if at != Place::HOME { moved.push((*c, at)); }
    }
    // a copy has its origin where the first one has it, so whatever is said in its own terms changes with it
    let ids: Vec<_> = m.asm.joints().iter().map(|j| j.id).collect();
    let turned: Vec<(CompId, Place)> = moved.iter().map(|(c, at)| (*c, at.inverse())).collect();
    for (c, at) in moved {
        let world = at.then(&m.asm.world(c));
        let back = at.inverse();
        for j in &ids { m.asm.edit(*j, |j| for s in [&mut j.a, &mut j.b] { if s.on == c { (s.at, s.z, s.x) = (back.point(s.at), back.dir(s.z), back.dir(s.x)); } }).map_err(|e| e.why)?; }
        m.asm.set_world(c, world).map_err(|e| e.why)?;
    }
    for (k, l) in q.joints.cables.iter().enumerate() { if let Some(c) = l.on(&bodies, &m.comps, &|_| kern_math::Transform::IDENTITY) { doc.cables.insert(k as u32 + 1, c); } }
    for g in &q.joints.gaps {
        let spot = |i: usize| -> Option<Spot> {
            let c = m.comps[place(&g.ends[i], &bodies)?];
            let p = Vec3::new(g.at[i][0], g.at[i][1], g.at[i][2]);
            let p = turned.iter().find(|t| t.0 == c).map_or(p, |t| t.1.point(p));
            Some(Spot { part: (c.number(), 0), at: Grip { body: None, on: Some(Pick::Face(Face::at([p.x, p.y, p.z]))), spot: 0, inner: vec![] } })
        };
        if let Some((a, b)) = spot(0).zip(spot(1)) { doc.stacks.add(Stack { name: g.name.clone(), a, b, min: g.min, max: g.max, out: g.out, ..Stack::default() }); }
    }
    for (c, back) in turned { for s in doc.cables.values_mut().flat_map(|q| &mut q.stops).filter(|s| s.on == c.number()) {
        let (p, w) = (back.point(s.p()), s.w().map(|w| back.dir(w)));
        (s.at, s.way) = ([p.x, p.y, p.z], w.map(|w| [w.x, w.y, w.z]));
    } }
    if !m.asm.solve().ok { return Err("the joints do not hold".into()); }
    (doc.mech, doc.drives) = (m.asm, m.drives);
    all.add(What::Assembly(doc));
    Ok((all, made))
}
pub fn project(q: &Save, built: &Built) -> Result<Project, String> { whole(q, built).map(|w| w.0) }
/// The same as a robot, with weights by what everything looks like it is made of.
pub fn robot(q: &Save, built: &Built, free: bool) -> Result<Robot, String> {
    let (p, made) = whole(q, built)?;
    let Some(a) = p.items.iter().find_map(|i| i.assembly()) else { return Err(ecad_say::plain!("there is no assembly").into()) };
    let mut known: HashMap<(u32, usize), Arc<Mesh>> = HashMap::new();
    let (mut skins, mut weights) = (vec![], vec![]);
    for (c, part, bodies, coat) in &made {
        let (stuff, mut heavy) = (material(made_of(coat.skin)), None::<Heavy>);
        for (k, b) in bodies.iter().enumerate() {
            let mesh = match known.get(&(*part, k)) { Some(m) => m.clone(), None => { let s = show(b, Fine { chord: 0.05, turn: 0.3, small: 0.0 }).map_err(|e| e.message)?; let m = Arc::new(Mesh { corners: s.at, triangles: s.tri }); known.insert((*part, k), m.clone()); m } };
            // the true volume, as the triangles of a round thing are a little less
            if let (Some(h), Ok(m)) = (weigh(&mesh, 1.0), b.mass()) && h.mass > 0.0 {
                let kg = stuff.grams(m.volume) / 1e3;
                let h = Heavy { mass: kg, middle: m.center / 1e3, about: h.about.map(|v| v * kg / h.mass / 1e6) };
                heavy = Some(heavy.map_or(h, |o| o.plus(&h)));
            }
            let [r, g, b] = coat.seen().0.map(|v| f64::from(v) / 255.0);
            skins.push(Skin3 { comp: *c, name: a.mech.component(CompId::new(*c)).map_or(String::new(), |c| c.name.clone()), color: [r, g, b, 1.0], mesh });
        }
        weights.extend(heavy.map(|h| (*c, h)));
    }
    Ok(Robot { name: q.name.clone(), ..out(a, &skins, &weights, &How { free, ..How::default() })? })
}
/// `screw`, then `screw 2` for another shape of the same name.
fn all_name(p: &Project, base: &str) -> String {
    let base = if base.trim().is_empty() { "Part" } else { base };
    (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| p.items.iter().all(|i| i.name() != n)).unwrap_or_default()
}
