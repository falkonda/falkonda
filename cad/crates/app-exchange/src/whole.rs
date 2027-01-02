//! Assemblies: designs that stand in one another. The program has no components yet, so an assembly becomes one part in which
//! every component stands in its place as an exact solid. The designs it is made of come along as parts of their own, with
//! their steps.
use ecad_say::{code, plain, say, word};
use crate::look::{Look, Looks, dress};
use crate::report::{How, Report};
use crate::solid::{self, Measure, Solid, Stand, parted, placed, stands, text};
use crate::parts::{Design, Stood, Whole};
use crate::{Apart, Bad, Kind, Opened, Res, Taken, bad, raw};
use app_doc::names::Body as Name;
use app_doc::steps as st;
use app_doc::{Does, Part};
use app_engine::{Engine, Is, Order};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::feature::FeatureOperation as Op;
use cadmpeg_ir::ids::{BodyId, ProductDefinitionId};
use cadmpeg_ir::products::{ProductDefinition, Storage};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Finds a file that an assembly names.
pub type Find<'a> = &'a (dyn Fn(&str) -> Option<Vec<u8>> + Sync);
/// Hears which step it is at, of how many, and its name.
pub type Tell<'a> = &'a (dyn Fn(usize, usize, &str) + Sync);

/// The last piece of a path, with either kind of stroke.
pub fn last(path: &str) -> &str { path.rsplit(['/', '\\']).next().unwrap_or(path) }
fn stem(path: &str) -> &str { let l = last(path); l.rsplit_once('.').map_or(l, |s| s.0) }

fn path(d: &ProductDefinition) -> Option<(&str, bool)> {
    match &d.storage { Storage::External(e) => Some((e.path.as_ref().map_or("", |p| p.as_str()), true)), Storage::File { document, .. } => document.path.as_ref().map(|p| (p.as_str(), false)), Storage::Embedded => None }
}
/// The design that all others stand in.
fn top(ir: &CadIr) -> Option<&ProductDefinition> {
    let used: HashSet<&ProductDefinitionId> = ir.model.occurrences.iter().map(|o| &o.prototype).collect();
    ir.model.product_definitions.iter().filter(|d| !used.contains(&d.id)).max_by_key(|d| (d.occurrences.len(), d.bodies.len()))
}
/// Whether a file of SolidWorks is an assembly.
pub fn is_one(ir: &CadIr) -> bool { !ir.model.occurrences.is_empty() && ir.model.product_definitions.iter().any(|d| matches!(d.storage, Storage::External(_))) }
/// Designs that a single file only points to.
pub fn elsewhere(ir: &CadIr) -> Vec<String> {
    let used: HashSet<&ProductDefinitionId> = ir.model.occurrences.iter().map(|o| &o.prototype).collect();
    ir.model.product_definitions.iter().filter(|d| used.contains(&d.id) && matches!(d.storage, Storage::External(_))).map(called).collect()
}
fn called(d: &ProductDefinition) -> String { d.label.clone().or_else(|| d.source_name.clone()).or_else(|| path(d).map(|p| stem(p.0).to_string())).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| word!("Component").into()) }

/// The solids of a design where it stands by itself.
pub(crate) type Bodies = Vec<(Solid, Look)>;
/// One design of the assembly. With words, if its solids are not quite those of the file.
pub(crate) type Ready = Result<(Bodies, Option<String>), String>;

/// What a design came to here. This stands in where the last solid in the file cannot be read.
fn rebuilt(p: &Part) -> Bodies {
    let Some(b) = Engine::default().build(p, &Order::default()) else { return vec![] };
    b.bodies.iter().enumerate().filter_map(|(i, s)| {
        let l = p.look(s.id);
        let faces = s.faces.iter().enumerate().filter_map(|(k, f)| Some((k, *p.faces.get(f)?))).collect();
        let look = Look { material: Some(app_doc::tables::material(p.material_of(s.id))).filter(|m| m.known()), wear: l.wear(), faces, ..Look::default() };
        Some((Solid { id: BodyId::mint(format!("exchange:whole:body#{i}")).ok()?, name: Some(l.name).filter(|n| !n.is_empty()), hidden: l.hide, body: s.body.clone(), lay: None, piece: None }, look))
    }).collect()
}
/// Takes the design as it was built, if its own solid could not be read.
fn or_rebuilt(r: Ready, built: Bodies) -> Ready {
    match r { Err(why) if !built.is_empty() => Ok((built, Some(String::from(say!("This is how it was after an earlier step. The last solid in its file cannot be read: {}", why.split_once(": ").map_or(&*why, |w| w.1)))))), r => r }
}

/// One body that cannot be read does not take the others along.
fn or_some(good: Bodies, lost: &[crate::solid::Lost]) -> Ready {
    let Some((n, why)) = lost.first() else { return Ok((good, None)) };
    if good.is_empty() { return Err(String::from(say!("{n} could not be read: {why}."))); }
    let all = good.len() + lost.len();
    Ok((good, Some(String::from(say!("{lost} of its {all} bodies is missing. {n} could not be read: {why}.|{lost} of its {all} bodies are missing. {n} could not be read: {why}.", lost = lost.len())))))
}
/// A copy that is mirrored or in another size is a design of its own: a component can only be moved and turned.
fn changed(designs: &mut Vec<Design>, stood: &mut [Stood]) {
    let mut made: Vec<(usize, kern_math::Transform, usize)> = vec![];
    for s in stood {
        let Some((plain, Some(change))) = parted(&s.at) else { continue };
        let i = made.iter().find(|m| m.0 == s.design && m.1 == change).map(|m| m.2).or_else(|| {
            let d = &designs[s.design];
            let solids = d.solids.iter().map(|(b, l)| Some((Solid { body: solid::changed(&b.body, &change)?, ..b.clone() }, l.clone()))).collect::<Option<Bodies>>()?;
            let name = format!("{} ({})", d.name, if change.is_mirrored() { "mirrored".into() } else { plain!("{} times the size", app_doc::sums::number(change.scale())) });
            designs.push(Design { name, part: None, solids });
            made.push((s.design, change, designs.len() - 1));
            Some(designs.len() - 1)
        });
        if let Some(i) = i { (s.design, s.at) = (i, plain); }
    }
}

/// A design as a part of its own, if it has steps, and what it came to here if that is needed. `tell` hears the name of every step.
fn by_itself(d: &Taken, name: &str, need: bool, tell: &dyn Fn(&str)) -> Res<(Bodies, Option<(Part, Report)>)> {
    let (part, report) = crate::steps::part(d.ir(), crate::main_scope(d.ir())?, &d.solids, name, crate::steps::OF_MANY, &|_, _, s| tell(s));
    let b = if need { rebuilt(&part) } else { vec![] };
    Ok((b, part.steps.iter().any(|s| !s.off).then_some((part, report))))
}

const ONLY_A_MESH: &str = word!("It is a mesh of triangles with gaps, or one that is not in the file in a way that is known.");
const AWAY: &str = code(" was not found beside the assembly.");
/// Why there is nothing to show.
fn nothing(report: &Report) -> crate::Bad {
    let why: Vec<(&str, &str)> = report.steps.iter().filter_map(|l| if let How::Lost(w) = &l.how { Some((&*l.name, &**w)) } else { None }).collect();
    let mut away: Vec<&str> = why.iter().filter_map(|w| w.1.strip_suffix(AWAY)).collect();
    away.sort_unstable();
    away.dedup();
    match (&away[..], why.first()) {
        ([_, _, ..], _) => { let files = away[..away.len().min(6)].join(", "); bad(if away.len() > 6 { say!("Its part files were not found beside the assembly: {files} and {} more.", away.len() - 6) } else { say!("Its part files were not found beside the assembly: {files}.") }) }
        (_, Some((n, w))) => bad(format!("{n}: {w}")),
        _ => bad(word!("There is no solid in this assembly.")),
    }
}

/// What a file beside the assembly holds: its solids, the configuration they are in, and the design as a part of its own.
struct Brought { ready: Ready, form: Option<String>, own: Option<(Part, Report)> }
fn bring(p: &str, name: &str, find: Find<'_>, tell: &dyn Fn(&str), apart: &Apart, glance: bool) -> Brought {
    let read = || -> Result<Brought, String> {
        let d = apart.get(p, || find(p).ok_or_else(|| Bad(say!("{} was not found beside the assembly.", if p.is_empty() { name } else { last(p) }).into()))).map_err(|e| e.0)?;
        let (r, form) = solids_of(&d).map_err(|e| e.0)?;
        // (nothing is said of a file that only has drawings)
        let r = match r { Ok((l, _)) if l.is_empty() && d.ir().design.features.iter().any(|f| matches!(f.definition.operation, Op::Mesh(_))) => Err(ONLY_A_MESH.into()), r => r };
        let (built, own) = if glance { (vec![], None) } else { by_itself(&d, name, r.is_err(), tell).map_err(|e| e.0)? };
        Ok(Brought { ready: or_rebuilt(r, built), form, own })
    };
    // Whatever is wrong with one file, the others are shown.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| Err(word!("Something in its file is not understood.").into()));
    r.unwrap_or_else(|e| Brought { ready: Err(e), form: None, own: None })
}

/// `glance` leaves out all steps and every check: only the solids, each in its place.
pub fn open(bytes: &[u8], d: &Taken, name: &str, find: Find<'_>, tell: Tell<'_>, apart: &Apart, glance: bool) -> Res<Opened> {
    let (kind, ir, solids) = (d.kind, d.ir(), &d.solids);
    let top = top(ir).ok_or_else(|| bad(word!("There is no design in this file.")))?;
    let all = stands(ir, &top.id);
    let of: HashMap<&ProductDefinitionId, &ProductDefinition> = ir.model.product_definitions.iter().map(|d| (&d.id, d)).collect();
    let mut kinds: Vec<&ProductDefinition> = vec![];
    for s in &all { if let Some(d) = of.get(&s.of) && !kinds.iter().any(|k| k.id == d.id) { kinds.push(d); } }

    // The designs one after the other: their solids, and as parts of their own.
    let mut parts: Vec<(Part, Report)> = vec![];
    let mut ready: HashMap<&ProductDefinitionId, Ready> = HashMap::new();
    let looks = Looks::new(ir);
    let (mut odd, mut alas): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut with_steps: HashMap<&ProductDefinitionId, usize> = HashMap::new();
    let count = kinds.iter().filter(|d| path(d).is_some()).count();
    let (mut at, mut own, mut own_of, mut sewn) = (0, vec![], vec![], Vec::<String>::new());
    let inside = if kind == Kind::Fusion { Some(raw::linked(bytes)?) } else { None };
    let mut alone = |bytes: &[u8], name: &str, at: usize, need: bool| -> Res<(Bodies, Option<usize>)> {
        if glance { return Ok((vec![], None)); }
        let (b, own) = by_itself(&Taken::new(bytes)?, name, need, &|s| tell(at + 1, count.max(at + 1), &format!("{name}: {s}")))?;
        let has = own.as_ref().map(|_| parts.len());
        parts.extend(own);
        Ok((b, has))
    };
    // Steps that the assembly has of its own.
    if let Some(l) = &inside && !top.bodies.is_empty() && let Some(own) = &l.root { match alone(own, name, 0, false) { Ok((_, i)) => { with_steps.extend(i.map(|i| (&top.id, i))); } Err(e) => alas.push(String::from(say!("The steps of the assembly itself could not be read: {}", e.0))) } }
    // The files beside the assembly know nothing of each other: every core takes one. Each is read once, however often it is named.
    let mut files: Vec<(String, &str, String)> = vec![];
    for d in &kinds { if let Some((p, true)) = path(d) { let k = p.to_lowercase(); if !files.iter().any(|f| f.0 == k) { files.push((k, p, called(d))); } } }
    let over = AtomicUsize::new(0);
    let mut brought: HashMap<String, Brought> = files.into_par_iter().map(|(k, p, name)| {
        let now = |s: &str| tell((over.load(Ordering::Relaxed) + 1).min(count), count, s);
        now(&name);
        let b = bring(p, &name, find, &|s| now(&format!("{name}: {s}")), apart, glance);
        over.fetch_add(1, Ordering::Relaxed);
        (k, b)
    }).collect();
    let mut own_at: HashMap<String, usize> = HashMap::new();
    for d in &kinds {
        let mut made: Ready = if d.bodies.is_empty() { Ok((vec![], None)) } else {
            if crate::plain::is_one(ir) {
                let mut own = Report::default();
                let l = crate::plain::bodies(ir, solids, &d.bodies, &mut own, &|| ());
                sewn.extend(own.notes);
                match l { Ok(l) if l.is_empty() => Err(String::from(say!("Its shape could not be read."))), Ok(l) => Ok((l, own.steps.iter().find_map(|s| if let How::Lost(w) = &s.how { Some(format!("{}: {w}", s.name)) } else { None }))), Err(e) => Err(e.0) }
            } else {
            let (good, lost, _) = solids.read(&ir.geometry, &d.bodies);
            or_some(good.into_iter().map(|s| { let l = looks.body(&s); (s, l) }).collect(), &lost)
            }
        };
        if let Some((p, outside)) = path(d) {
            let name = called(d);
            if outside {
                let k = p.to_lowercase();
                let Some(b) = brought.get_mut(&k) else { continue };
                // Taken here, so that the parts stand in the order of the assembly, whichever was done first.
                if let Some(o) = b.own.take() { own_at.insert(k.clone(), own.len()); own.push(o); }
                if let Some(i) = own_at.get(&k) { own_of.push((&d.id, *i)); }
                made = b.ready.clone();
                // A part file holds the solid of one configuration, the one it was saved in.
                if let (Storage::External(e), Some(has), Ok(_)) = (&d.storage, &b.form, &made) && let Some(want) = e.object.as_ref().map(|o| o.as_str()) && !want.eq_ignore_ascii_case(has) {
                    odd.push(String::from(say!("{name} stands in the assembly as \"{want}\". Its file was saved as \"{has}\", and that is what is shown.")));
                }
            } else if let Some(b) = inside.as_ref().and_then(|l| l.files.get(last(p))) {
                tell(at + 1, count, &name);
                match alone(b, &name, at, made.is_err()) { Ok((b, i)) => { made = or_rebuilt(made, b); with_steps.extend(i.map(|i| (&d.id, i))); } Err(e) => alas.push(String::from(say!("The steps of {name} could not be read: {}", e.0))) }
            }
            at += 1;
        }
        ready.insert(&d.id, made);
    }

    with_steps.extend(own_of.into_iter().map(|(d, i)| (d, parts.len() + i)));
    parts.extend(own);
    let (part, mut report) = if glance { (Part::new(name), Report::default()) } else { put(&all, &of, &ready, name, &parts)? };
    report.notes.extend(alas);
    sewn.dedup();
    if sewn.len() > 6 { let n = sewn.len() - 6; sewn.truncate(6); sewn.push(String::from(say!("{n} more were stitched in the same way."))); }
    report.notes.extend(sewn);
    if !odd.is_empty() { report.exact = false; report.notes.splice(0..0, odd); }
    let mut designs: Vec<Design> = kinds.iter().map(|d| Design { name: if d.id == top.id { name.to_string() } else { called(d) }, part: with_steps.get(&d.id).copied(), solids: match ready.get(&d.id) { Some(Ok(l)) => l.0.clone(), _ => vec![] } }).collect();
    let mut stood: Vec<Stood> = all.iter().filter_map(|s| Some(Stood { design: kinds.iter().position(|d| d.id == s.of)?, name: s.path.last().map_or(name, |n| n).to_string(), way: s.way.clone(), at: s.at, hidden: s.hidden })).collect();
    changed(&mut designs, &mut stood);
    let joins = if kind == Kind::SolidWorks { crate::mates::read(ir, &designs, &stood) } else { crate::joints::read(ir) };
    Ok(Opened { kind, part, report, parts, whole: Some(Whole { designs, stood, joins, bodies: None }) })
}

/// The solids of a file as they are now, and the name of the configuration they are in.
pub(crate) fn solids_of(d: &Taken) -> Res<(Ready, Option<String>)> {
    let ir = d.ir();
    let scope = crate::main_scope(ir)?;
    let (now, lost, _) = crate::solid::Past::new(ir, scope, &d.solids).now();
    let looks = Looks::new(ir);
    let form = scope.active_configuration.as_ref().and_then(|a| ir.design.configurations.iter().find(|c| c.id == *a)).and_then(|c| c.name.as_ref()).map(|n| n.as_str().to_string());
    Ok((or_some(now.into_iter().map(|s| { let l = looks.body(&s); (s, l) }).collect(), &lost), form))
}

/// Puts every component in its place and looks whether it is there afterwards.
fn put(all: &[Stand], of: &HashMap<&ProductDefinitionId, &ProductDefinition>, ready: &HashMap<&ProductDefinitionId, Ready>, name: &str, parts: &[(Part, Report)]) -> Res<(Part, Report)> {
    let (mut part, mut report) = (Part::new(name), Report { exact: true, ..Report::default() });
    let mut wanted: Vec<(u32, usize, Bodies)> = vec![];
    for s in all {
        let Some(d) = of.get(&s.of) else { continue };
        let label = part.free_name(s.path.last().map_or(name, |n| n));
        let (list, but) = match ready.get(&s.of) { Some(Ok(l)) if l.0.is_empty() => continue, Some(Ok(l)) => (&l.0, &l.1), Some(Err(e)) => { report.exact = false; report.add(&label, How::Lost(e.clone())); continue } None => continue };
        let moved: Option<Bodies> = list.iter().map(|(b, l)| {
            let own = b.name.as_ref().filter(|_| list.len() > 1);
            let n = match own { Some(n) => format!("{label} {n}"), None => label.clone() };
            Some((Solid { name: Some(n), hidden: b.hidden || s.hidden, body: placed(&b.body, &s.at)?, ..b.clone() }, l.clone()))
        }).collect();
        let Some(moved) = moved else { report.exact = false; report.add(&label, How::Lost(word!("It could not be put in its place.").into())); continue };
        let bodies: Vec<Solid> = moved.iter().map(|m| m.0.clone()).collect();
        let id = part.add(Does::File(st::File { name: format!("{}.step", called(d)), data: Arc::new(text(&bodies)?), seen: true }));
        if let Some(q) = part.step_mut(id) { q.name = label.clone(); q.note = word!("A component of the assembly, as an exact solid in its place.").into(); }
        wanted.push((id, report.steps.len(), moved));
        report.exact &= but.is_none();
        report.add(&label, but.clone().map_or(How::Same, How::Partly));
    }
    part.now = part.steps.len();
    let built = Engine::default().build(&part, &Order::default()).ok_or_else(|| bad(word!("The assembly could not be put together.")))?;
    let mut looks: Vec<(Name, &Solid, Look)> = vec![];
    for (id, line, want) in &wanted {
        let here: Vec<(Name, Option<Measure>)> = built.bodies.iter().filter(|b| b.id.step == *id).map(|b| (b.id, Measure::of(&b.body).ok())).collect();
        let fine = built.steps.iter().any(|s| s.id == *id && matches!(s.is, Is::Fine));
        let mut left: Vec<(&(Solid, Look), Measure)> = want.iter().filter_map(|s| Some((s, Measure::of(&s.0.body).ok()?))).collect();
        for (n, m) in &here { if let Some(i) = m.and_then(|m| left.iter().position(|l| l.1.same(&m))) { let (s, _) = left.swap_remove(i); looks.push((*n, &s.0, s.1.clone())); } }
        if std::env::var_os("EXCHANGE_LOUD").is_some() { for l in &left { eprintln!("  wanted {:?}", l.1); } for h in &here { eprintln!("  here   {:?}", h.1); } }
        if !fine || !left.is_empty() || here.len() != want.len() { report.exact = false; report.steps[*line].how = How::Lost(word!("It did not come out the same.").into()); }
    }
    dress(&mut part, &looks, &built.bodies, &mut report.notes);
    report.solids = built.bodies.len();
    if report.solids == 0 { return Err(nothing(&report)); }
    report.designs = Some(parts.len());
    // What became of the steps in the designs, each with the name of its design.
    for (p, r) in parts {
        for l in &r.steps { report.steps.push(crate::report::Line { name: l.name.clone(), how: l.how.clone(), part: Some(p.name.clone()) }); }
        for n in &r.notes { report.notes.push(format!("{}: {n}", p.name)); }
    }
    Ok((part, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_earlier_shape_stands_in() {
        let f = std::fs::read(format!("{}/tests/data/f3d/box_edited.f3d", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let p = crate::open(&f, "Box").unwrap().part;
        let b = rebuilt(&p);
        assert_eq!((b.len(), b[0].1.material.map(|m| m.name)), (1, Some("Steel, mill finish")));
        let (b, why) = or_rebuilt(Err("Body could not be read: 2 wires: not closed.".into()), b).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(why.unwrap(), "This is how it was after an earlier step. The last solid in its file cannot be read: 2 wires: not closed.");
        // Without any shape the reason stays, and what could be read is left alone.
        assert_eq!(or_rebuilt(Err("no".into()), vec![]).err().unwrap(), "no");
        assert!(or_rebuilt(Ok((vec![], None)), b).unwrap().0.is_empty());
    }
}
