//! Sets of gears in an assembly: one that is calculated as a whole is compared, merged and brought back as a whole.
use crate::compare::{At, Did, Kind, List};
use crate::merge::Job;
use crate::words::turned;
use app_doc::assembly::{Assembly, Of};
use app_doc::sets::GearSet;
use app_doc::steps::Does;
use app_doc::sums::number;
use app_doc::{Project, What};
use app_joint::{CompId, JointId, LinkId};
use ecad_say::{Said, say};
use std::collections::BTreeMap;

/// What somebody would call different in it. Which components it has is said at those.
fn words(p: &GearSet, q: &GearSet) -> Vec<Said> {
    let n = |v: f64, u: &str| Said::measure(format!("{}{u}", number(v)));
    let all = |v: &[f64], u: &str| Said::measure(format!("{}{u}", v.iter().map(|v| number(*v)).collect::<Vec<_>>().join(" / ")));
    let teeth = |s: &GearSet| all(&s.z.iter().filter(|z| **z > 0).map(|z| f64::from(*z)).collect::<Vec<_>>(), "");
    let apart = |s: &GearSet| s.set().apart().map_or_else(|_| Said::default(), |v| n((v * 1e3).round() / 1e3, " mm"));
    let stuff = |s: &GearSet| Said::measure(s.of.join(" / "));
    let mut w: Vec<Said> = [
        (say!("Kind"), p.style.name(), q.style.name()),
        (say!("Teeth"), teeth(p), teeth(q)),
        (say!("Module"), n(p.m, ""), n(q.m, "")),
        (say!("Distance of the axes"), apart(p), apart(q)),
        (say!("Width"), all(&p.wide, " mm"), all(&q.wide, " mm")),
        (say!("Lean of the teeth"), n(p.lean, "°"), n(q.lean, "°")),
        (say!("Shift"), all(&p.shift, ""), all(&q.shift, "")),
        (say!("Play between the teeth"), n(p.play, " mm"), n(q.play, " mm")),
        (say!("Planets"), n(p.planets.into(), ""), n(q.planets.into(), "")),
        (say!("Hole"), all(&p.bore, " mm"), all(&q.bore, " mm")),
        (say!("Torque"), n(p.torque, " Nm"), n(q.torque, " Nm")),
        (say!("Speed"), n(p.speed, " 1/min"), n(q.speed, " 1/min")),
        (say!("Ratio"), n(p.ratio, ""), n(q.ratio, "")),
        (say!("Life"), n(p.hours, " h"), n(q.hours, " h")),
        (say!("Material"), stuff(p), stuff(q)),
    ].into_iter().filter(|(_, a, b)| a != b).map(|(k, a, b)| turned(k, &a, &b)).collect();
    if w.is_empty() && !alike(p, q) { w.push(say!("What it has to hold changed")); }
    w
}
/// The same but for the numbers of its components, joints and links.
fn alike(p: &GearSet, q: &GearSet) -> bool { let bare = |s: &GearSet| GearSet { comps: vec![], joints: vec![], links: vec![], ..s.clone() }; bare(p) == bare(q) }

pub(crate) fn compared(a: &Assembly, b: &Assembly, l: &mut List) {
    for (k, q) in &b.gears { match a.gears.get(k) {
        None => l.put(Kind::Gear, Did::Added, At::Gears(*k), q.style.name(), vec![], false),
        Some(p) if !alike(p, q) => l.put(Kind::Gear, Did::Changed, At::Gears(*k), q.style.name(), words(p, q), false),
        _ => {}
    } }
    for (k, p) in &a.gears { if !b.gears.contains_key(k) { l.put(Kind::Gear, Did::Removed, At::Gears(*k), p.style.name(), vec![], false); } }
}

/// Two new sets of both with one number: the one of the other gets a new one.
pub(crate) fn free(b: &Assembly, m: &Assembly, t: &mut Assembly) {
    let mut next = m.gears.keys().chain(t.gears.keys()).copied().max().unwrap_or(0);
    t.gears = std::mem::take(&mut t.gears).into_iter().map(|(k, g)| if !b.gears.contains_key(&k) && m.gears.get(&k).is_some_and(|n| *n != g) { next += 1; (next, g) } else { (k, g) }).collect();
}
pub(crate) fn renumber(a: &mut Assembly, c: &dyn Fn(u32) -> u32, q: &dyn Fn(u32) -> u32, l: &dyn Fn(u32) -> u32) {
    for g in a.gears.values_mut() {
        for n in &mut g.comps { *n = c(*n); }
        for n in &mut g.joints { *n = q(*n); }
        for n in &mut g.links { *n = l(*n); }
    }
}
/// One number of a set is worth nothing without the others, so the whole set of one of them is taken where both changed it.
pub(crate) fn merged(b: &Assembly, m: &Assembly, t: &Assembly, j: &mut Job) -> BTreeMap<u32, GearSet> {
    let mut out = BTreeMap::new();
    let keys: std::collections::BTreeSet<u32> = b.gears.keys().chain(m.gears.keys()).chain(t.gears.keys()).copied().collect();
    for k in keys {
        let (x, y, z) = (b.gears.get(&k), m.gears.get(&k), t.gears.get(&k));
        let same = |p: Option<&GearSet>, q: Option<&GearSet>| match (p, q) { (Some(p), Some(q)) => alike(p, q), (None, None) => true, _ => false };
        let v = if same(y, z) || same(x, z) { y } else if same(x, y) { z } else {
            let told = |s: Option<&GearSet>| match (x, s) { (_, None) => say!("taken out"), (Some(x), Some(s)) => Said::join(words(x, s), ", "), (None, Some(_)) => say!("new") };
            let name = y.or(z).map_or_else(Said::default, |s| s.style.name());
            j.tell(At::Gears(k), name, told(y), told(z));
            if y.is_some() && z.is_some() { let item = j.item; j.gears.push((item, k)); }
            if j.theirs() { z } else { y }
        };
        if let Some(v) = v { out.insert(k, v.clone()); }
    }
    out
}

/// Takes a set from the other version: its components, joints and links come along.
pub(crate) fn take(a: &Assembly, o: &Assembly, k: u32, one: &dyn Fn(&Assembly, &At) -> Result<Assembly, Said>) -> Result<Assembly, Said> {
    let mut out = a.clone();
    let was = out.gears.remove(&k);
    let now = o.gears.get(&k);
    let gone = |f: &dyn Fn(&GearSet) -> &Vec<u32>| -> Vec<u32> { was.iter().flat_map(f).filter(|n| now.is_none_or(|g| !f(g).contains(n))).copied().collect() };
    for l in gone(&|g| &g.links) { if o.mech.link_of(LinkId::new(l)).is_none() { out.mech.remove_link(LinkId::new(l)); } }
    for c in gone(&|g| &g.comps) { if o.mech.component(CompId::new(c)).is_none() { out.mech.remove(CompId::new(c)); } }
    let Some(g) = now else { return Ok(out) };
    for at in g.comps.iter().map(|c| At::Comp(*c)).chain(g.joints.iter().map(|j| At::Joint(*j))).chain(g.links.iter().map(|l| At::Link(*l))) {
        // what the set says nothing about, a name or a colour, stays as it is here
        let there = match at { At::Comp(c) => out.comps.get(&c).map(|q| &q.of) == o.comps.get(&c).map(|q| &q.of) && out.mech.component(CompId::new(c)).zip(o.mech.component(CompId::new(c))).is_some_and(|(p, q)| p.place == q.place), At::Joint(j) => out.mech.joint(JointId::new(j)).zip(o.mech.joint(JointId::new(j))).is_some_and(|(p, q)| (&p.a, &p.b) == (&q.a, &q.b)), _ => false };
        if !there { out = one(&out, &at)?; }
    }
    out.gears.insert(k, g.clone());
    Ok(out)
}
/// The teeth of its parts as the other version has them. What else was done to those parts stays.
pub(crate) fn teeth(out: &mut Project, other: &Project, item: u32, k: u32) {
    let Some(a) = other.item(item).and_then(|i| i.assembly()) else { return };
    for c in a.gears.get(&k).iter().flat_map(|g| &g.comps) {
        let Of::Part(id) = a.of(CompId::new(*c)) else { continue };
        let Some(p) = out.item_mut(*id).and_then(|i| if let What::Part(p) = &mut i.what { Some(p) } else { None }) else { continue };
        for s in other.item(*id).and_then(|i| i.part()).iter().flat_map(|p| &p.steps) {
            if let Does::Gear(n) = &s.does && let Some(x) = p.step_mut(s.id) && let Does::Gear(x) = &mut x.does { *x = n.clone(); }
        }
    }
}
/// The components of sets that only the other one changed, as far as nobody here moved them.
pub(crate) fn laid(b: &Assembly, m: &Assembly, t: &Assembly) -> std::collections::BTreeSet<u32> {
    let place = |a: &Assembly, c: u32| a.mech.component(CompId::new(c)).map(|c| c.place);
    t.gears.iter().filter(|(k, g)| b.gears.get(k).is_some_and(|o| !alike(o, g) && m.gears.get(k).is_some_and(|n| alike(o, n)))).flat_map(|(_, g)| g.comps.iter().copied()).filter(|c| place(b, *c) == place(m, *c)).collect()
}
/// Components, joints and links of new sets of the other one that are not the same new set as one of this one, though they look alike.
pub(crate) fn apart(b: &Assembly, m: &Assembly, t: &Assembly) -> std::collections::BTreeSet<(char, u32)> {
    let of = |a: &Assembly, g: &GearSet| g.comps.iter().map(|c| a.of(CompId::new(*c)).clone()).collect::<Vec<_>>();
    let both = |g: &GearSet| m.gears.iter().any(|(k, n)| !b.gears.contains_key(k) && alike(n, g) && of(m, n) == of(t, g));
    t.gears.iter().filter(|(k, g)| !b.gears.contains_key(k) && !both(g)).flat_map(|(_, g)| g.comps.iter().map(|n| ('c', *n)).chain(g.joints.iter().map(|n| ('j', *n))).chain(g.links.iter().map(|n| ('l', *n))).collect::<Vec<_>>()).collect()
}
