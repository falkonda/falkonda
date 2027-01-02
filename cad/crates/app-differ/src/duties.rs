//! What shafts, bearings, bolts and springs have to do in an assembly. The part that came out of it is a part like any other.
use crate::compare::{At, Did, Kind, List, record};
use crate::merge::{Has, Job};
use app_doc::assembly::Assembly;
use app_doc::machine::{Asks, Duty};
use app_joint::CompId;
use ecad_say::{Said, say};
use std::collections::BTreeMap;

fn name(d: &Duty) -> Said { match d.asks { Asks::Shaft(_) => say!("Shaft"), Asks::Bearing(_) => say!("Bearing"), Asks::Bolt(_) => say!("Bolted joint"), Asks::Spring(_) => say!("Spring") } }
/// How often a part was changed from there only counts for undo.
fn alike(p: &Duty, q: &Duty) -> bool { p.on == q.on && p.asks == q.asks }

pub(crate) fn compared(a: &Assembly, b: &Assembly, l: &mut List) {
    for (k, q) in &b.duties { match a.duties.get(k) {
        None => l.put(Kind::Duty, Did::Added, At::Duty(*k), name(q), vec![], false),
        Some(p) if !alike(p, q) => { let n = l.all.len(); record(Kind::Duty, At::Duty(*k), p, q, None, &["made"], false, l); if let Some(c) = l.all.get_mut(n) { c.name = name(q); } }
        _ => {}
    } }
    for (k, p) in &a.duties { if !b.duties.contains_key(k) { l.put(Kind::Duty, Did::Removed, At::Duty(*k), name(p), vec![], false); } }
}

/// Two new ones of both with one number: the one of the other gets a new one, and the bearings that sit on it follow.
pub(crate) fn free(b: &Assembly, m: &Assembly, t: &mut Assembly) {
    let mut next = m.duties.keys().chain(t.duties.keys()).copied().max().unwrap_or(0);
    let to: BTreeMap<u32, u32> = t.duties.iter().filter(|(k, d)| !b.duties.contains_key(k) && m.duties.get(k).is_some_and(|n| !alike(n, d))).map(|(k, _)| { next += 1; (*k, next) }).collect();
    let f = |k: u32| to.get(&k).copied().unwrap_or(k);
    t.duties = std::mem::take(&mut t.duties).into_iter().map(|(k, mut d)| { if let Asks::Bearing(q) = &mut d.asks { q.shaft = f(q.shaft); } (f(k), d) }).collect();
}
pub(crate) fn renumber(a: &mut Assembly, c: &dyn Fn(u32) -> u32) { for n in a.duties.values_mut().flat_map(|d| &mut d.on) { *n = c(*n); } }

pub(crate) fn merged(b: &Assembly, m: &Assembly, t: &Assembly, out: &app_joint::Assembly, j: &mut Job) -> BTreeMap<u32, Duty> {
    let keys: std::collections::BTreeSet<u32> = b.duties.keys().chain(m.duties.keys()).chain(t.duties.keys()).copied().collect();
    keys.into_iter().filter_map(|k| {
        let (x, y, z) = (b.duties.get(&k), m.duties.get(&k), t.duties.get(&k));
        let same = |p: Option<&Duty>, q: Option<&Duty>| match (p, q) { (Some(p), Some(q)) => alike(p, q), (None, None) => true, _ => false };
        let mut d = if same(y, z) || same(x, z) { y.cloned() } else if same(x, y) { z.cloned() } else { j.record(At::Duty(k), &y.or(z).map_or_else(Said::default, name), x, y, z, None) }?;
        let full = d.clone();
        d.on.retain(|c| out.component(CompId::new(*c)).is_some());
        // new or changed by one, and the other one took out what it sits on
        if d.on != full.on && !same(x, Some(&full)) {
            let (there, gone) = (say!("changed"), say!("its component is taken out"));
            if same(y, x) { j.put(At::Duty(k), name(&full), gone, there, Has::Mine); } else { j.put(At::Duty(k), name(&full), there, gone, Has::Theirs); }
        }
        (!d.on.is_empty()).then_some((k, d))
    }).collect()
}

/// Takes one from the other version. What it is asked of comes along where it is missing here.
pub(crate) fn take(a: &Assembly, o: &Assembly, k: u32, one: &dyn Fn(&Assembly, &At) -> Result<Assembly, Said>) -> Result<Assembly, Said> {
    let mut out = a.clone();
    let Some(d) = o.duties.get(&k) else { out.duties.remove(&k); return Ok(out) };
    for c in &d.on { if out.mech.component(CompId::new(*c)).is_none() { out = one(&out, &At::Comp(*c))?; } }
    out.duties.insert(k, d.clone());
    Ok(out)
}
