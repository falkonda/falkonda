//! An assembly of another program as one of ours: every design is a part of the project, every copy of it a component in its place.
//! Changed once, a design changes everywhere it stands. What each design came to is read in [`whole`](crate::whole).
use ecad_say::{plain, say, word};
use crate::joints::{Spot, Join, Way, tie};
use crate::look::{Look, dress};
use crate::report::Report;
use crate::solid::{Measure, Past, Solid, Solids, placed, rigid, stands, text};
use crate::{Opened, Res, bad};
use app_doc::app_joint::{CompId, Place};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::file::{Project, What};
use app_doc::names::Body as Name;
use app_doc::steps as st;
use app_doc::{Does, Part};
use app_engine::{Engine, Order};
use cadmpeg_ir::transform::Transform;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::scope::DesignScope;
use cadmpeg_ir::ids::OccurrenceId;
use kern_math::{Frame, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// One design: its solids where it stands by itself, and which part has its steps.
pub struct Design { pub name: String, pub part: Option<usize>, pub solids: Vec<(Solid, Look)> }
/// One copy of a design. They come in the order of the tree, each right after what it stands in.
pub struct Stood { pub design: usize, pub name: String, /** The copies it stands in from the top, itself last. */ pub way: Way, pub at: Transform, pub hidden: bool }
#[derive(Default)]
pub struct Whole {
    pub designs: Vec<Design>,
    pub stood: Vec<Stood>,
    pub joins: Vec<Join>,
    /// For a file that has everything in one design: which bodies of the part belong to which copy. The assembly then shows the
    /// bodies of that one part, so all steps stay.
    pub bodies: Option<Vec<(Name, usize)>>,
}

/// A part that holds the exact solids of a design, with their names and colours.
pub(crate) fn solid_part(d: &Design, notes: &mut Vec<String>) -> Res<Part> {
    let mut p = Part::new(&d.name);
    let own: Vec<Solid> = d.solids.iter().map(|s| s.0.clone()).collect();
    let id = p.add(Does::File(st::File { name: format!("{}.step", d.name), data: Arc::new(text(&own)?), seen: true }));
    if let Some(s) = p.step_mut(id) { s.name.clone_from(&d.name); }
    p.now = p.steps.len();
    let built = Engine::default().build(&p, &Order::default()).ok_or_else(|| bad(word!("The solids could not be put together.")))?;
    // They come back in the order they were written in. Only where that does not hold are they measured, which takes long.
    let same = |a: &kern_occt::Body, b: &kern_occt::Body| { let (x, y) = (a.reach(), b.reach()); let near = 1e-4 * x.size().norm(); a.parts.faces.len() == b.parts.faces.len() && x.min.dist(y.min) < near && x.max.dist(y.max) < near };
    let in_order = built.bodies.len() == d.solids.len() && built.bodies.iter().zip(&d.solids).all(|(b, s)| same(&b.body, &s.0.body));
    let mut looks: Vec<(Name, &Solid, Look)> = if in_order { built.bodies.iter().zip(&d.solids).map(|(b, s)| (b.id, &s.0, s.1.clone())).collect() } else { vec![] };
    let mut left: Vec<(&(Solid, Look), Measure)> = if in_order { vec![] } else { d.solids.iter().filter_map(|s| Some((s, Measure::of(&s.0.body).ok()?))).collect() };
    for b in built.bodies.iter().filter(|_| !in_order) { if let Ok(m) = Measure::of(&b.body) && let Some(i) = left.iter().position(|l| l.1.same(&m)) { let s = left.swap_remove(i).0; looks.push((b.id, &s.0, s.1.clone())); } }
    dress(&mut p, &looks, &built.bodies, notes);
    Ok(p)
}

/// Designs whose steps made bodies that were then moved into components of their own. Their steps are kept: what such a component
/// shows is that body of the design it stands in. Each design has the design with its steps, and its bodies there.
fn moved_out(w: &Whole, parts: &[(Part, Report)]) -> (Vec<bool>, HashMap<usize, (usize, Vec<Name>)>) {
    let above = |i: usize, d: usize| (0..i).rev().find(|k| w.stood[*k].design == d && w.stood[i].way.len() > w.stood[*k].way.len() && w.stood[i].way.starts_with(&w.stood[*k].way));
    let (mut empty, mut from) = (vec![false; w.designs.len()], HashMap::new());
    for (n, d) in w.designs.iter().enumerate() {
        let Some(i) = d.part.filter(|i| d.solids.is_empty() && parts[*i].1.exact) else { continue };
        let below: Vec<usize> = (0..w.designs.len()).filter(|c| !w.designs[*c].solids.is_empty() && w.stood.iter().enumerate().any(|(k, s)| s.design == *c && above(k, n).is_some())).collect();
        if below.is_empty() { continue; }
        empty[n] = true;
        let Some(built) = Engine::default().build(&parts[i].0, &Order::default()) else { continue };
        let mut left: Vec<(Name, Measure)> = built.bodies.iter().filter_map(|b| Some((b.id, Measure::of(&b.body).ok()?))).collect();
        for c in below {
            // only where all copies lie as the steps made them
            let still = w.stood.iter().enumerate().filter(|(_, s)| s.design == c).all(|(k, s)| above(k, n).is_some_and(|a| w.stood[a].at == s.at));
            if !still || w.designs[c].part.is_some() || from.contains_key(&c) { continue; }
            let mut rest = left.clone();
            let own: Option<Vec<Name>> = w.designs[c].solids.iter().map(|(b, _)| { let m = Measure::of(&b.body).ok()?; let k = rest.iter().position(|l| l.1.same(&m))?; Some(rest.swap_remove(k).0) }).collect();
            if let Some(own) = own { left = rest; from.insert(c, (n, own)); }
        }
    }
    (empty, from)
}

/// The project that a file becomes: with one design it holds a part, with several their parts and the assembly.
pub fn project(name: &str, o: Opened) -> Res<(Project, Report)> {
    let mut all = Project::new(name);
    let Opened { part, mut report, parts, whole, .. } = o;
    let Some(w) = whole else {
        all.add(What::Part(part));
        for (q, _) in parts { all.add(What::Part(q)); }
        return Ok((all, report));
    };
    if let Some(bodies) = &w.bodies {
        // everything stays in one part with all its steps, and the assembly shows its bodies
        let mut part = part;
        part.name = plain!("{name} (part)");
        let looks: HashMap<Name, (String, bool)> = bodies.iter().map(|b| { let l = part.look(b.0); (b.0, (l.name, l.hide)) }).collect();
        let id = all.add(What::Part(part));
        let doc = stand(name, &w, &|s, i| {
            let own: Vec<Name> = bodies.iter().filter(|b| b.1 == i).map(|b| b.0).collect();
            let alone = own.len() == 1 && !s.way.is_empty();
            own.into_iter().map(|b| { let (n, hide) = looks[&b].clone(); (if alone { String::new() } else if n.is_empty() { word!("Body").into() } else { n }, Comp { of: Of::Part(id), only: Some(b), hide, ..Comp::default() }) }).collect()
        }, false, &mut report)?;
        all.add(What::Assembly(doc));
        return Ok((all, report));
    }
    let free = |all: &Project, n: &str| { let n = if n.trim().is_empty() { word!("Part") } else { n }; (1..).map(|i| if i == 1 { n.to_string() } else { format!("{n} {i}") }).find(|n| all.items.iter().all(|i| i.name() != n) && *n != name).unwrap_or_default() };
    let mut taken = vec![false; parts.len()];
    let mut ids: Vec<Option<u32>> = vec![];
    let (empty, from) = moved_out(&w, &parts);
    // with its steps, as long as they lead to the solids of the file
    let steps_of = |n: usize, d: &Design| d.part.filter(|i| parts[*i].1.exact && (!empty[n] || from.values().any(|f| f.0 == n)));
    let solid: Vec<Option<Res<(Part, Vec<String>)>>> = w.designs.par_iter().enumerate().map(|(n, d)| (!from.contains_key(&n) && steps_of(n, d).is_none() && !d.solids.is_empty()).then(|| { let mut said = vec![]; solid_part(d, &mut said).map(|p| (p, said)) })).collect();
    for ((n, d), solid) in w.designs.iter().enumerate().zip(solid) {
        if from.contains_key(&n) { ids.push(None); continue; }
        let steps = steps_of(n, d);
        let mut p = match steps {
            Some(i) => { taken[i] = true; parts[i].0.clone() }
            None => { let Some(p) = solid else { ids.push(None); continue }; let (p, said) = p?; report.notes.extend(said); p }
        };
        p.name = free(&all, &d.name);
        ids.push(Some(all.add(What::Part(p))));
    }
    let doc = stand(name, &w, &|s, _| if let Some((d, own)) = from.get(&s.design) && let Some(id) = ids[*d] {
        own.iter().enumerate().map(|(i, b)| (if own.len() > 1 { format!("{} {}", s.name, i + 1) } else { String::new() }, Comp { of: Of::Part(id), only: Some(*b), hide: s.hidden, ..Comp::default() })).collect()
    } else { ids[s.design].filter(|_| !empty[s.design]).map(|id| (String::new(), Comp { of: Of::Part(id), hide: s.hidden, ..Comp::default() })).into_iter().collect() }, true, &mut report)?;
    all.add(What::Assembly(doc));
    // steps that lead somewhere else are kept beside it, to look at. They come last, so that the numbers are those of the first look
    for (i, (p, _)) in parts.iter().enumerate() { if !taken[i] { let mut p = p.clone(); p.name = free(&all, &plain!("{} (steps)", p.name)); all.add(What::Part(p)); } }
    Ok((all, report))
}

/// Builds the assembly out of all copies. `shows` tells what a copy shows by itself, each with a name if there are several; `placed`
/// whether that is where its design stands by itself, or already in its place.
fn stand(name: &str, w: &Whole, shows: &dyn Fn(&Stood, usize) -> Vec<(String, Comp)>, placed: bool, report: &mut Report) -> Res<Assembly> {
    let mut doc = Assembly::new(name);
    let home = Frame::new(Vec3::ZERO, Vec3::Z, Vec3::X).ok_or_else(|| bad(word!("There is no place to begin.")))?;
    let mut copies: HashMap<Way, Spot> = HashMap::from([(vec![], Spot { comp: CompId::GROUND, at: home })]);
    let mut above: Vec<Option<CompId>> = vec![];
    for (i, s) in w.stood.iter().enumerate() {
        above.truncate(s.way.len());
        let holder = above.last().copied().flatten();
        let own = shows(s, i);
        let holds = w.stood.get(i + 1).is_some_and(|n| n.way.len() > s.way.len());
        let Some(at) = rigid(&s.at).and_then(|t| Place::from_transform(&t)) else { above.push(holder); report.exact = false; report.notes.push(String::from(say!("{} could not be put in its place, because it is stretched or mirrored there.", s.name))); continue };
        let seat = if placed { at } else { Place::HOME };
        let put = |doc: &mut Assembly, holder: Option<CompId>, name: &str, comp: Comp| -> Res<CompId> {
            let c = doc.insert(name, comp, seat);
            doc.mech.set_ground(c, true).map_err(|e| bad(e.why))?;
            if holder.is_some() { doc.mech.nest(c, holder).map_err(|e| bad(e.why))?; doc.mech.set_world(c, seat).map_err(|e| bad(e.why))?; }
            Ok(c)
        };
        // the whole itself is the tab, not a group in it
        let group = if !s.way.is_empty() && (holds || own.len() > 1) { Some(put(&mut doc, holder, &s.name, Comp::default())?) } else { None };
        let mut is = group;
        for (n, c) in own { let c = put(&mut doc, group.or(holder), if n.is_empty() { &s.name } else { &n }, c)?; is = is.or(Some(c)); }
        if !s.way.is_empty() && let (Some(comp), Some(at)) = (is, at.frame()) { copies.insert(s.way.clone(), Spot { comp, at }); }
        above.push(group.or(holder));
    }
    if doc.comps.values().all(|c| c.of == Of::Group) { return Err(bad(word!("There is no solid in this assembly."))); }
    let starts = |id: &OccurrenceId| w.stood.iter().filter(|s| s.way.last() == Some(id)).map(|s| s.way[..s.way.len() - 1].to_vec()).collect();
    report.notes.extend(tie(&mut doc, &w.joins, &copies, &starts).notes());
    Ok(doc)
}

/// A design that has its components in itself, with joints between them: which bodies of the part they are.
pub fn inside(ir: &CadIr, scope: &DesignScope, part: &Part) -> Option<Whole> {
    let joins = crate::joints::read(ir);
    if joins.is_empty() || ir.model.occurrences.is_empty() { return None; }
    let all = stands(ir, &scope.definition);
    let solids = Solids::default();
    let (now, _, _) = Past::new(ir, scope, &solids).now();
    let built = Engine::default().build(part, &Order::default())?;
    let mut left: Vec<(Name, Measure)> = built.bodies.iter().filter_map(|b| Some((b.id, Measure::of(&b.body).ok()?))).collect();
    let own: HashMap<_, _> = ir.model.product_definitions.iter().map(|d| (&d.id, &d.bodies)).collect();
    let mut bodies = vec![];
    for (i, s) in all.iter().enumerate() {
        for b in own.get(&s.of).into_iter().flat_map(|l| now.iter().filter(|n| l.contains(&n.id))) {
            let Some(m) = placed(&b.body, &s.at).and_then(|b| Measure::of(&b).ok()) else { continue };
            if let Some(k) = left.iter().position(|l| l.1.same(&m)) { bodies.push((left.swap_remove(k).0, i)); }
        }
    }
    // what belongs to none of them stands with the design itself
    bodies.extend(left.into_iter().map(|l| (l.0, 0)));
    let stood = all.iter().map(|s| Stood { design: 0, name: s.path.last().cloned().unwrap_or_default(), way: s.way.clone(), at: s.at, hidden: s.hidden }).collect();
    Some(Whole { designs: vec![], stood, joins, bodies: Some(bodies) })
}
