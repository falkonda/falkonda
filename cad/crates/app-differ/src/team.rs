//! What an assembly has beyond its joints: variants, patterns of components, and notes. Notes are on parts too.
use crate::compare::{At, Did, Kind, List};
use crate::merge::{Has, Job, by_name};
use crate::words::{cited, turned};
use app_doc::assembly::{Assembly, Comp};
use app_doc::many::{Axis, Made, Many, Way};
use app_doc::remark::Remark;
use app_doc::robot::{Form, Robot};
use app_doc::setup::Setup;
use app_doc::assembly::Grip;
use app_doc::stack::{Spot, Stacks};
use app_doc::sums::number;
use app_doc::trial::Trial;
use app_doc::Part;
use app_joint::{CompId, JointId, LinkId};
use ecad_say::{Said, say};
use std::collections::{BTreeMap, BTreeSet};

// ---- variants ----

/// What a variant says of a component: left out, which row of its part, which variant of its assembly.
type State = (bool, Option<usize>, Option<u32>);
fn of_comp(c: &Comp) -> State { (c.out, c.row, c.setup) }

/// The variant in use knows how everything is now, and all know all components. An assembly without variants is in its first one.
pub(crate) fn settled(a: &Assembly) -> Assembly {
    let mut a = a.clone();
    if a.setups.is_empty() { a.setups.push(Setup { id: 1, name: "Standard".into(), ..Setup::default() }); }
    if a.setup_now().is_none() { a.setup = Some(a.setups[0].id); }
    a.keep_setup();
    a
}
/// Both in the same variant, as far as there is one that both have: what only looks different because another one is open is no change.
pub(crate) fn alike(a: &Assembly, b: &Assembly) -> (Assembly, Assembly) {
    if a.setups.is_empty() && b.setups.is_empty() { return (a.clone(), b.clone()); }
    let (mut x, mut y) = (settled(a), settled(b));
    if let (Some(p), Some(q)) = (x.setup, y.setup) && p != q {
        if x.setups.iter().any(|s| s.id == q) { x.use_setup(q); } else if y.setups.iter().any(|s| s.id == p) { y.use_setup(p); }
    }
    (x, y)
}
fn state(a: &Assembly, s: &Setup, c: u32) -> Option<State> { a.comps.contains_key(&c).then(|| (s.out.contains(&c), s.rows.get(&c).copied(), s.of.get(&c).copied())) }
fn comp_name(a: &Assembly, c: u32) -> Said { a.mech.component(CompId::new(c)).map_or_else(|| say!("a component that is gone"), |c| cited(&c.name)) }

/// `x` and `y` are both as [`alike`] has them.
pub(crate) fn setups(a: &Assembly, b: &Assembly, x: &Assembly, y: &Assembly, l: &mut List) {
    if a.setups.is_empty() && b.setups.is_empty() { return; }
    let name = |p: &Assembly| p.setup_now().map_or_else(Said::default, |s| cited(&s.name));
    if !a.setups.is_empty() && !b.setups.is_empty() && a.setup != b.setup { l.put(Kind::Variant, Did::Changed, At::Shown, b.name.clone(), vec![turned(say!("Shown"), &name(a), &name(b))], true); }
    for s in &y.setups {
        let Some(o) = x.setups.iter().find(|o| o.id == s.id) else { l.put(Kind::Variant, Did::Added, At::Setup(s.id), s.name.clone(), vec![], false); continue };
        let mut w = vec![];
        if o.name != s.name { w.push(turned(say!("Name"), &cited(&o.name), &cited(&s.name))); }
        // how the components are in the open one stands at them
        if !(x.setup == y.setup && x.setup == Some(s.id)) {
            for c in y.comps.keys() {
                let (Some(p), Some(q)) = (state(x, o, *c), state(y, s, *c)) else { continue };
                let c = comp_name(y, *c);
                if p.0 != q.0 { w.push(if q.0 { say!("{c} is left out") } else { say!("{c} is in it again") }); }
                if p.1 != q.1 { w.push(say!("{c} has another size")); }
                if p.2 != q.2 { w.push(say!("{c} shows another variant")); }
            }
        }
        if !w.is_empty() { l.put(Kind::Variant, Did::Changed, At::Setup(s.id), s.name.clone(), w, false); }
    }
    for s in x.setups.iter().filter(|s| !y.setups.iter().any(|o| o.id == s.id)) { l.put(Kind::Variant, Did::Removed, At::Setup(s.id), s.name.clone(), vec![], false); }
}

/// New variants of both that have got one number: those of `t` get another one. By old number the new one.
pub(crate) fn free_setups(b: &Assembly, m: &Assembly, t: &mut Assembly) -> BTreeMap<u32, u32> {
    let known = |id: u32| b.setups.iter().any(|s| s.id == id) || b.setups.is_empty() && id == 1;
    let mut next = m.setups.iter().chain(&t.setups).chain(&b.setups).map(|s| s.id).max().unwrap_or(0);
    let mut to = BTreeMap::new();
    for s in &mut t.setups {
        if known(s.id) || m.setups.iter().all(|o| o.id != s.id || o == s) { continue; }
        next += 1;
        to.insert(s.id, next);
        s.id = next;
        let base = s.name.clone();
        let mut k = 2;
        while m.setups.iter().any(|o| o.name == s.name) { s.name = format!("{base} ({k})"); k += 1; }
    }
    if let Some(n) = t.setup.and_then(|s| to.get(&s)) { t.setup = Some(*n); }
    to
}
/// Components of `a` that show the assembly `item` show its variants by their new numbers.
pub(crate) fn shown_setups(a: &mut Assembly, item: u32, to: &BTreeMap<u32, u32>) {
    let here: BTreeSet<u32> = a.comps.iter().filter(|c| matches!(c.1.of, app_doc::assembly::Of::Assembly(i) if i == item)).map(|c| *c.0).collect();
    let f = |s: &mut u32| if let Some(n) = to.get(s) { *s = *n; };
    for (_, c) in a.comps.iter_mut().filter(|c| here.contains(c.0)) { if let Some(s) = &mut c.setup { f(s); } }
    for (_, s) in a.setups.iter_mut().flat_map(|s| &mut s.of).filter(|s| here.contains(s.0)) { f(s); }
}
/// What belongs to the variants is put together there and not at the components.
pub(crate) fn bare(a: &mut Assembly) { for c in a.comps.values_mut() { (c.out, c.row, c.setup) = (false, None, None); } }

/// `b`, `m` and `t` are settled and still have all at their components. `one`: somebody had no variants.
pub(crate) fn merged_setups(b: &Assembly, m: &Assembly, t: &Assembly, one: bool, out: &mut Assembly, j: &mut Job) {
    let find = |a: &Assembly, id: u32| a.setups.iter().find(|s| s.id == id).cloned();
    let mut ids: Vec<u32> = m.setups.iter().map(|s| s.id).collect();
    for s in &t.setups { if !ids.contains(&s.id) { ids.push(s.id); } }
    let mut all = vec![];
    for id in ids {
        let (x, y, z) = (find(b, id), find(m, id), find(t, id));
        let what = say!("Variant {}", cited(&y.as_ref().or(z.as_ref()).map_or_else(String::new, |s| s.name.clone())));
        if let Some(x) = &x && y.is_some() != z.is_some() {
            let (here, a) = if let Some(s) = &y { (s, m) } else { (z.as_ref().unwrap_or(x), t) };
            let same = here.name == x.name && a.comps.keys().all(|c| match (state(b, x, *c), state(a, here, *c)) { (Some(p), Some(q)) => p == q, _ => true });
            if same { continue; }
            let (gone, kept) = (say!("taken out"), say!("changed"));
            if y.is_some() { j.tell(At::Setup(id), what.clone(), kept, gone); } else { j.tell(At::Setup(id), what.clone(), gone, kept); }
            if y.is_some() == j.theirs() { continue; }
        }
        let name = match (&x, &y, &z) { (Some(x), Some(y), Some(z)) => j.pick(At::Setup(id), &say!("{what}, name"), &x.name, &y.name, &z.name, |n| cited(n)), _ => y.as_ref().or(z.as_ref()).map_or_else(String::new, |s| s.name.clone()) };
        let mut s = Setup { id, name, last: out.comps.keys().next_back().copied().unwrap_or(0), ..Setup::default() };
        for c in out.comps.keys() {
            let v = |a: &Assembly, s: &Option<Setup>| s.as_ref().and_then(|s| state(a, s, *c));
            let (p, q, r) = (v(b, &x), v(m, &y), v(t, &z));
            let v = match (q, r) {
                (Some(q), Some(r)) => {
                    let p = p.unwrap_or(q);
                    let n = say!("{what}, {}", comp_name(out, *c));
                    (j.pick(At::Setup(id), &n, &p.0, &q.0, &r.0, |o| if *o { say!("left out") } else { say!("in it") }),
                        j.pick(At::Setup(id), &say!("{n}, size"), &p.1, &q.1, &r.1, |_| say!("another one")),
                        j.pick(At::Setup(id), &say!("{n}, variant"), &p.2, &q.2, &r.2, |_| say!("another one")))
                }
                (Some(q), None) | (None, Some(q)) => q,
                (None, None) => m.comps.get(c).or_else(|| t.comps.get(c)).map_or((false, None, None), of_comp),
            };
            if v.0 { s.out.push(*c); }
            if let Some(r) = v.1 { s.rows.insert(*c, r); }
            if let Some(o) = v.2 { s.of.insert(*c, o); }
        }
        all.push(s);
    }
    let show = [m.setup, t.setup].into_iter().flatten().find(|i| all.iter().any(|s| s.id == *i)).or(all.first().map(|s| s.id));
    out.setups = all;
    if let Some(i) = show { out.use_setup(i); }
    if one && out.setups.len() < 2 { (out.setups, out.setup) = (vec![], None); }
}

// ---- patterns ----

/// Without what the program works out by itself.
fn told_of(m: &Many) -> Many {
    let mut m = Many { made: vec![], seats: BTreeMap::new(), was: vec![], ..m.clone() };
    m.out.sort_unstable();
    for a in m.way.lines() { a.seat = None; }
    m
}
fn way_name(w: &Way) -> Said { match w { Way::Rows(_) => say!("in a row"), Way::Ring(_) => say!("in a circle"), Way::Holes(_) => say!("in all holes"), Way::Glass(_) => say!("mirrored") } }

pub(crate) fn manys(a: &Assembly, b: &Assembly, l: &mut List) {
    for q in &b.manys {
        let Some(p) = a.many(q.id).filter(|p| !other_one(p, q)) else { l.put(Kind::Many, Did::Added, At::Many(q.id), q.name.clone(), vec![say!("{n} place|{n} places", n = q.way.count())], false); continue };
        let (x, y) = (told_of(p), told_of(q));
        if x == y { continue; }
        let mut w = vec![];
        let num = |w: &mut Vec<Said>, what: Said, a: f64, b: f64, unit: &str| if a != b { w.push(turned(what, &Said::measure(format!("{}{unit}", number(a))), &Said::measure(format!("{}{unit}", number(b))))); };
        if x.name != y.name { w.push(turned(say!("Name"), &cited(&x.name), &cited(&y.name))); }
        if x.of != y.of { w.push(say!("Repeats something else")); }
        match (&x.way, &y.way) {
            (Way::Rows(p), Way::Rows(q)) => {
                num(&mut w, say!("Count"), p.n.into(), q.n.into(), "");
                num(&mut w, say!("Distance"), p.gap, q.gap, " mm");
                num(&mut w, say!("Rows"), p.m.into(), q.m.into(), "");
                num(&mut w, say!("Distance of the rows"), p.gap2, q.gap2, " mm");
            }
            (Way::Ring(p), Way::Ring(q)) => {
                num(&mut w, say!("Count"), p.n.into(), q.n.into(), "");
                num(&mut w, say!("Angle"), p.angle, q.angle, "°");
                if p.level != q.level { w.push(if q.level.is_some() { say!("Copies stay upright") } else { say!("Copies turn along") }); }
            }
            (p, q) if std::mem::discriminant(p) != std::mem::discriminant(q) => w.push(turned(say!("Kind"), &way_name(p), &way_name(q))),
            _ => {}
        }
        let lines = |m: &Many| m.clone().way.lines().into_iter().map(|a| Axis { say: String::new(), ..a.clone() }).collect::<Vec<_>>();
        if std::mem::discriminant(&x.way) == std::mem::discriminant(&y.way) && lines(&x) != lines(&y) { w.push(say!("Goes by another line")); }
        if x.out != y.out { w.push(turned(say!("Places left out"), &Said::measure(x.out.len().to_string()), &Said::measure(y.out.len().to_string()))); }
        if x.step != y.step { w.push(if y.step { say!("Copies move in step") } else { say!("Copies move by themselves") }); }
        if w.is_empty() { w.push(say!("Copies changed")); }
        l.put(Kind::Many, Did::Changed, At::Many(q.id), q.name.clone(), w, false);
    }
    for p in a.manys.iter().filter(|p| b.many(p.id).is_none_or(|q| other_one(p, q))) { l.put(Kind::Many, Did::Removed, At::Many(p.id), p.name.clone(), vec![], false); }
}

/// What patterns made, by the letter of its kind: components, joints, links.
pub(crate) fn made_of(a: &Assembly) -> BTreeSet<(char, u32)> { a.manys.iter().flat_map(made_by).collect() }
fn made_by(m: &Many) -> Vec<(char, u32)> {
    m.made.iter().flat_map(|k| k.comps.values().map(|c| ('c', *c)).chain(k.joints.values().chain(k.holds.values()).map(|j| ('j', *j))).chain(k.links.values().chain(k.steps.values()).map(|l| ('l', *l)))).filter(|q| q.1 > 0).collect()
}
/// Both made this new one, and it is the same but for its name.
fn twice(b: &Assembly, m: &Assembly, q: &Many) -> bool { b.many(q.id).is_none() && m.many(q.id).is_some_and(|o| { let (x, y) = (told_of(o), told_of(q)); x.of == y.of && x.way == y.way && x.out == y.out }) }
/// What new patterns of `t` made is nothing that `m` has, however alike it looks.
pub(crate) fn apart(b: &Assembly, m: &Assembly, t: &Assembly) -> BTreeSet<(char, u32)> { t.manys.iter().filter(|q| b.many(q.id).is_none() && !twice(b, m, q)).flat_map(made_by).collect() }

/// Two people made the same pattern longer: the copies at the same place are the same thing. Fills in the numbers they get.
pub(crate) fn align_copies(b: &Assembly, m: &Assembly, t: &Assembly, to: &mut BTreeMap<(char, u32), u32>) -> BTreeSet<(char, u32)> {
    let mut all = BTreeSet::new();
    for tm in &t.manys {
        let Some(mm) = m.many(tm.id) else { continue };
        if b.many(tm.id).is_none() && !twice(b, m, tm) { continue; }
        for k in &tm.made {
            let Some(mk) = mm.copy(k.no) else { continue };
            let g = |to: &BTreeMap<(char, u32), u32>, c: char, n: u32| to.get(&(c, n)).copied().unwrap_or(n);
            let mut pairs: Vec<(char, u32, u32)> = vec![];
            for (s, c) in &k.comps { if let Some(o) = mk.comps.get(&g(to, 'c', *s)) { pairs.push(('c', *c, *o)); } }
            for (s, c) in &k.joints { if let Some(o) = mk.joints.get(&g(to, 'j', *s)) { pairs.push(('j', *c, *o)); } }
            for (s, c) in &k.holds { if let Some(o) = mk.holds.get(&g(to, 'c', *s)) { pairs.push(('j', *c, *o)); } }
            for (s, c) in &k.links { if let Some(o) = mk.links.get(&g(to, 'l', *s)) { pairs.push(('l', *c, *o)); } }
            for (s, c) in &k.steps { if let Some(o) = mk.steps.get(&(g(to, 'j', s.0), s.1)) { pairs.push(('l', *c, *o)); } }
            for (c, from, n) in pairs {
                let old = |n: u32| match c { 'c' => b.mech.component(CompId::new(n)).is_some(), 'j' => b.mech.joint(JointId::new(n)).is_some(), _ => b.mech.link_of(LinkId::new(n)).is_some() };
                if from == 0 || n == 0 || old(from) || old(n) || to.iter().any(|(k, v)| k.0 == c && k.1 != from && *v == n) { continue; }
                to.insert((c, from), n);
                all.insert((c, n));
            }
        }
    }
    all
}
/// Other numbers for everything that patterns, variants and notes speak of.
pub(crate) fn renumber(a: &mut Assembly, c: &dyn Fn(u32) -> u32, q: &dyn Fn(u32) -> u32, l: &dyn Fn(u32) -> u32) {
    fn keys<V>(m: &mut BTreeMap<u32, V>, f: &dyn Fn(u32) -> u32) { *m = std::mem::take(m).into_iter().map(|(k, v)| (f(k), v)).collect(); }
    fn both(m: &mut BTreeMap<u32, u32>, f: &dyn Fn(u32) -> u32, g: &dyn Fn(u32) -> u32) { *m = std::mem::take(m).into_iter().map(|(k, v)| (f(k), if v == 0 { 0 } else { g(v) })).collect(); }
    for m in &mut a.manys {
        for n in &mut m.of { *n = c(*n); }
        for x in m.way.lines() { if x.on != 0 { x.on = c(x.on); } if x.of != 0 { x.of = c(x.of); } }
        if let Way::Glass(g) = &mut m.way { keys(&mut g.same, c); }
        keys(&mut m.seats, c);
        for k in &mut m.made {
            both(&mut k.comps, c, c);
            both(&mut k.joints, q, q);
            both(&mut k.links, l, l);
            both(&mut k.holds, c, q);
            k.steps = std::mem::take(&mut k.steps).into_iter().map(|((j, i), v)| ((q(j), i), l(v))).collect();
        }
    }
    for s in &mut a.setups {
        for n in &mut s.out { *n = c(*n); }
        s.out.sort_unstable();
        keys(&mut s.rows, c);
        keys(&mut s.of, c);
        s.last = a.comps.keys().next_back().copied().unwrap_or(0).max(s.last);
    }
    a.robot.limbs = std::mem::take(&mut a.robot.limbs).into_iter().map(|(k, v)| (c(k), v)).collect();
    a.robot.muscles = std::mem::take(&mut a.robot.muscles).into_iter().map(|(k, v)| (q(k), v)).collect();
    renumber_trial(&mut a.trial, c);
    for p in spots(&mut a.stacks) { p.part.0 = c(p.part.0); }
    for r in &mut a.remarks { if r.on != 0 { r.on = c(r.on); } }
}
/// The number of a pattern that is gone may come back for another one, which repeats nothing of what the first one did.
fn other_one(b: &Many, q: &Many) -> bool { !b.of.iter().any(|c| q.of.contains(c)) }
/// Such ones get numbers of their own until everything is together. By the number for now the one they have.
pub(crate) fn lend(b: &Assembly, m: &mut Assembly, t: &mut Assembly) -> BTreeMap<u32, u32> {
    let mut next = b.manys.iter().chain(&m.manys).chain(&t.manys).map(|q| q.id).max().unwrap_or(0);
    let mut to = BTreeMap::new();
    for q in m.manys.iter_mut().chain(&mut t.manys) { if b.many(q.id).is_some_and(|o| other_one(o, q)) { next += 1; to.insert(next, q.id); q.id = next; } }
    to
}
pub(crate) fn give_back(out: &mut Assembly, to: &BTreeMap<u32, u32>) { for (now, own) in to { if out.many(*own).is_none() && let Some(q) = out.many_mut(*now) { q.id = *own; } } }

/// New patterns of both with one number. The same one twice stays one.
pub(crate) fn free_manys(b: &Assembly, m: &Assembly, t: &mut Assembly) {
    let mut next = m.manys.iter().chain(&t.manys).map(|q| q.id).max().unwrap_or(0);
    for q in &mut t.manys {
        if b.many(q.id).is_some() { continue; }
        if m.many(q.id).is_some() && !twice(b, m, q) { next += 1; q.id = next; }
    }
}
pub(crate) fn merged_manys(b: &Assembly, m: &Assembly, t: &Assembly, out: &mut Assembly, j: &mut Job) {
    let mut ids: Vec<u32> = m.manys.iter().map(|q| q.id).collect();
    for q in &t.manys { if !ids.contains(&q.id) { ids.push(q.id); } }
    let mut all: Vec<Many> = vec![];
    for id in ids {
        let (x, y, z) = (b.many(id), m.many(id), t.many(id));
        let what = say!("Pattern {}", cited(y.or(z).map_or("", |q| &q.name)));
        let (p, q, r) = (x.map(told_of), y.map(told_of), z.map(told_of));
        let Some(mut v) = j.record(At::Many(id), &what, p.as_ref(), q.as_ref(), r.as_ref(), None) else {
            // it is gone, and the copies that only one had in it go along
            for k in [y, z].into_iter().flatten().flat_map(|q| &q.made) { for c in k.comps.values().filter(|c| **c > 0 && !b.comps.contains_key(c)) { out.mech.remove(CompId::new(*c)); } }
            continue;
        };
        let from = if p == q { z.or(y) } else { y.or(z) };
        if let Some(f) = from { v.seats = f.seats.clone(); v.was = f.was.clone(); for (a, o) in v.way.lines().into_iter().zip(f.clone().way.lines()) { if a.of == o.of && a.grip == o.grip { a.seat = o.seat; } } }
        let copy = |m: Option<&Many>, no: u32| m.and_then(|m| m.copy(no)).cloned();
        let nos: BTreeSet<u32> = [y, z].into_iter().flatten().flat_map(|q| &q.made).map(|k| k.no).collect();
        for no in nos {
            let k: Option<Made> = match (copy(x, no), copy(y, no), copy(z, no)) {
                (p, Some(q), Some(r)) => { let mut k = if p.as_ref() == Some(&q) { r.clone() } else { q.clone() }; for o in [&q, &r] { for (s, c) in &o.comps { if *c == 0 { k.comps.insert(*s, 0); } } } Some(k) }
                (None, q, r) => q.or(r),
                // one of them has fewer: how many there are now says whether it is still needed
                (Some(_), q, r) => q.or(r),
            };
            v.made.extend(k);
        }
        // what one of them took out with its place is made anew if the place is there
        v.made.retain(|k| { let mut c = k.comps.values().filter(|c| **c > 0).peekable(); c.peek().is_none() || c.any(|c| out.mech.component(CompId::new(*c)).is_some()) });
        all.push(v);
    }
    out.manys = all;
}

// ---- notes ----

/// A note is known by its place, and by how many are at that place before it.
pub(crate) fn keyed(l: &[Remark]) -> Vec<(String, Remark)> {
    let mut met: BTreeMap<String, usize> = BTreeMap::new();
    l.iter().map(|r| { let k = format!("{} {} {} {}", r.on, r.x, r.y, r.z); let n = met.entry(k.clone()).or_default(); *n += 1; (format!("{k} {n}"), r.clone()) }).collect()
}
pub(crate) fn notes(a: &[Remark], b: &[Remark], l: &mut List) {
    if a == b { return; }
    let (x, y) = (keyed(a), keyed(b));
    let name = |r: &Remark| cited(r.words.lines().next().unwrap_or(""));
    for (k, r) in &y {
        match x.iter().find(|o| o.0 == *k) {
            None => l.put(Kind::Note, Did::Added, At::Note(k.clone()), name(r), vec![], false),
            Some((_, o)) if o != r => l.put(Kind::Note, Did::Changed, At::Note(k.clone()), name(r), vec![if o.words == r.words { say!("Points another way") } else { turned(say!("Words"), &cited(&o.words), &cited(&r.words)) }], o.words == r.words),
            _ => {}
        }
    }
    for (k, r) in x.iter().filter(|o| !y.iter().any(|q| q.0 == o.0)) { l.put(Kind::Note, Did::Removed, At::Note(k.clone()), name(r), vec![], false); }
}
pub(crate) fn merged_notes(b: &[Remark], m: &[Remark], t: &[Remark], j: &mut Job) -> Vec<Remark> {
    let list = by_name(&keyed(b), &keyed(m), &keyed(t), |r| r.0.clone(), |id, x, y, z| {
        let words = y.or(z).map_or_else(Said::default, |r| cited(&r.1.words));
        j.record(At::Note(id.into()), &say!("Note {words}"), x.map(|r| &r.1), y.map(|r| &r.1), z.map(|r| &r.1), None).map(|r| (id.to_string(), r))
    });
    list.into_iter().map(|r| r.1).collect()
}
pub(crate) fn take_note(p: &mut Vec<Remark>, o: &[Remark], key: &str) {
    let (mut here, there) = (keyed(p), keyed(o));
    match (here.iter().position(|r| r.0 == key), there.iter().find(|r| r.0 == key)) {
        (Some(i), Some(r)) => here[i] = r.clone(), (None, Some(r)) => here.push(r.clone()), (Some(i), None) => { here.remove(i); } _ => {}
    }
    *p = here.into_iter().map(|r| r.1).collect();
}

// ---- strength and heat, and what simulators of robots know ----

/// Both gave numbers to new loads and holds: those of `t` get other ones.
pub(crate) fn free_loads(b: &Trial, m: &Trial, t: &mut Trial) {
    if m.last <= b.last || t.last <= b.last { return; }
    let (from, by) = (b.last, m.last - b.last);
    let f = |i: &mut u32| if *i > from { *i += by; };
    for h in &mut t.holds { f(&mut h.id); }
    for w in &mut t.warms { f(&mut w.id); }
    for c in &mut t.cases { f(&mut c.id); for l in &mut c.loads { f(&mut l.id); } }
    for w in &mut t.flow.mouths { f(&mut w.id); }
    for c in &mut t.flow.chips { f(&mut c.id); }
    f(&mut t.now);
    t.last += by;
}
fn renumber_trial(t: &mut Trial, c: &dyn Fn(u32) -> u32) {
    let faces = t.holds.iter_mut().map(|h| &mut h.faces).chain(t.warms.iter_mut().map(|w| &mut w.faces)).chain(t.cases.iter_mut().flat_map(|c| &mut c.loads).map(|l| &mut l.faces)).chain(t.flow.mouths.iter_mut().map(|w| &mut w.faces));
    for f in faces.flatten() { if f.comp != 0 { f.comp = c(f.comp); } }
    for p in &mut t.touches { for w in [&mut p.a, &mut p.b] { if w.0 != 0 { w.0 = c(w.0); } } }
}

pub(crate) fn robots(a: &Assembly, b: &Assembly, l: &mut List) {
    let (x, y) = (&a.robot, &b.robot);
    if x == y { return; }
    let mut w = vec![];
    for c in x.limbs.keys().chain(y.limbs.keys()).collect::<BTreeSet<_>>() {
        // shapes of triangles go by a number, so what they look like counts too
        let nets = |r: &Robot| r.limbs.get(c).iter().flat_map(|l| l.touch.iter().flatten()).filter_map(|t| if let Form::Net(n) = t.form { r.nets.get(&n).cloned() } else { None }).collect::<Vec<_>>();
        let (p, q) = (x.limb(*c), y.limb(*c));
        let name = comp_name(if b.comps.contains_key(c) { b } else { a }, *c);
        if p.heft != q.heft { w.push(say!("{name} weighs something else in simulators")); }
        if p.touch != q.touch || nets(x) != nets(y) { w.push(say!("{name} touches with other shapes in simulators")); }
        if (p.own, p.between) != (q.own, q.between) { w.push(say!("{name} is a link of its own in simulators, or no longer")); }
    }
    for j in x.muscles.keys().chain(y.muscles.keys()).collect::<BTreeSet<_>>() {
        if x.muscle(*j) == y.muscle(*j) { continue; }
        let name = [b, a].iter().find_map(|a| a.mech.joint(JointId::new(*j))).map_or_else(|| say!("a joint that is gone"), |j| cited(&j.name));
        w.push(say!("{name} has other motors, strength or friction in simulators"));
    }
    if !w.is_empty() { l.put(Kind::Runs, Did::Changed, At::Robot, b.name.clone(), w, false); }
}
pub(crate) fn merged_robot(b: &Assembly, m: &Assembly, t: &Assembly, j: &mut Job) -> Robot {
    let (x, y) = (&b.robot, &m.robot);
    let mut z = t.robot.clone();
    // new shapes of both with one number
    let mut next = x.nets.keys().chain(y.nets.keys()).chain(z.nets.keys()).copied().max().unwrap_or(0);
    let mut to = BTreeMap::new();
    for (n, s) in &z.nets { if y.nets.get(n).is_some_and(|o| o != s) { next += 1; to.insert(*n, next); } }
    if !to.is_empty() {
        z.nets = std::mem::take(&mut z.nets).into_iter().map(|(n, s)| (to.get(&n).copied().unwrap_or(n), s)).collect();
        for f in z.limbs.values_mut().flat_map(|l| l.touch.iter_mut().flatten()) { if let Form::Net(n) = &mut f.form && let Some(k) = to.get(n) { *n = *k; } }
    }
    let mut out = Robot::default();
    for c in x.limbs.keys().chain(y.limbs.keys()).chain(z.limbs.keys()).copied().collect::<BTreeSet<_>>() {
        let name = say!("{}, for simulators", comp_name(if m.comps.contains_key(&c) { m } else { t }, c));
        if let Some(l) = j.record(At::Robot, &name, Some(&x.limb(c)), Some(&y.limb(c)), Some(&z.limb(c)), None) { out.set_limb(c, l); }
    }
    for k in x.muscles.keys().chain(y.muscles.keys()).chain(z.muscles.keys()).copied().collect::<BTreeSet<_>>() {
        let name = [m, t].iter().find_map(|a| a.mech.joint(JointId::new(k))).map_or_else(|| say!("Joint"), |j| cited(&j.name));
        if let Some(l) = j.record(At::Robot, &say!("{name}, for simulators"), Some(&x.muscle(k)), Some(&y.muscle(k)), Some(&z.muscle(k)), None) { out.set_muscle(k, l); }
    }
    out.nets = z.nets;
    out.nets.extend(y.nets.iter().map(|(n, s)| (*n, s.clone())));
    out
}
/// The component that a note is on, in the version that has it.
pub fn note_on(p: &app_doc::Project, item: u32, at: &At) -> Option<u32> {
    let At::Note(k) = at else { return None };
    keyed(&p.item(item)?.assembly()?.remarks).into_iter().find(|r| r.0 == *k).map(|r| r.1.on)
}

// ---- what hung on something that is gone ----

/// Says what one of them added to, or changed on, something that the other one took out: it went with it. `full`: before that.
pub(crate) fn tell_swept(b: &Assembly, m: &Assembly, full: &Assembly, out: &Assembly, name: &dyn Fn(char, u32) -> Said, j: &mut Job) {
    let (comp, joint) = (say!("its component is taken out"), say!("its joint is taken out"));
    let mut say = |at: At, what: Said, mine: bool, gone: &Said| {
        let there = say!("changed");
        if mine { j.put(at, what, there, gone.clone(), Has::Theirs); } else { j.put(at, what, gone.clone(), there, Has::Mine); }
    };
    for s in &full.stacks.list {
        let was = b.stacks.get(s.id);
        if was != Some(s) && out.stacks.get(s.id) != Some(s) { say(At::Stacks, say!("Tolerance stack-up {}", cited(&s.name)), m.stacks.get(s.id) != was, &comp); }
    }
    for (k, c) in &full.cables {
        let was = b.cables.get(k);
        // where a branch ends follows from the other cable: only ends that are gone count
        if was != Some(c) && out.cables.get(k).is_none_or(|n| n.stops.len() != c.stops.len()) { say(At::Cable(*k), say!("Cable {}", cited(&c.name)), m.cables.get(k) != was, &comp); }
    }
    for (k, g) in full.gears.iter().filter(|g| !out.gears.contains_key(g.0)) {
        let was = b.gears.get(k);
        if was != Some(g) { say(At::Gears(*k), g.style.name(), m.gears.get(k) != was, &say!("one of its parts is taken out")); }
    }
    for (k, l) in full.robot.limbs.iter().filter(|l| !out.robot.limbs.contains_key(l.0)) {
        let was = b.robot.limbs.get(k);
        if was != Some(l) { say(At::Robot, say!("{}, for simulators", name('c', *k)), m.robot.limbs.get(k) != was, &comp); }
    }
    for (k, l) in full.robot.muscles.iter().filter(|l| !out.robot.muscles.contains_key(l.0)) {
        let was = b.robot.muscles.get(k);
        if was != Some(l) { say(At::Robot, say!("{}, for simulators", name('j', *k)), m.robot.muscles.get(k) != was, &joint); }
    }
    for l in full.runs.leads.iter().filter(|l| !b.runs.leads.contains(l) && !out.runs.leads.contains(l)) { say(At::Runs, say!("Motor {}", cited(&l.motor)), m.runs.leads.contains(l), &joint); }
    for l in full.runs.feels.iter().filter(|l| !b.runs.feels.contains(l) && !out.runs.feels.contains(l)) { say(At::Runs, say!("Sensor of {}", name('j', l.joint.0)), m.runs.feels.contains(l), &joint); }
}

// ---- the sizes of a part ----

/// New sizes of both that have got one number: those of `t` get another one, and the same name is the same size. By old number the new one.
pub(crate) fn free_rows(b: &Part, m: &Part, t: &mut Part) -> BTreeMap<usize, usize> {
    let all = |p: &Part| (0..p.variants.len()).map(|i| (p.no_of(i), p.variants[i].name.clone())).collect::<Vec<_>>();
    let (x, y, z) = (all(b), all(m), all(t));
    let mut next = x.iter().chain(&y).chain(&z).map(|q| q.0).max().unwrap_or(0).max(b.last.max(m.last).max(t.last) as usize);
    let mut to = BTreeMap::new();
    for (n, name) in &z {
        if x.iter().any(|q| q.0 == *n) { continue; }
        if let Some(q) = y.iter().find(|q| q.1 == *name) { if q.0 != *n { to.insert(*n, q.0); } }
        else if y.iter().any(|q| q.0 == *n) { next += 1; to.insert(*n, next); }
    }
    if !to.is_empty() { for (v, (n, _)) in t.variants.iter_mut().zip(z) { v.no = Some(to.get(&n).copied().unwrap_or(n)); } }
    to
}
/// Components of `a` that show a size of the part `item` keep it by its new number.
pub(crate) fn shown_rows(a: &mut Assembly, item: u32, to: &BTreeMap<usize, usize>) {
    let here: BTreeSet<u32> = a.comps.iter().filter(|c| matches!(c.1.of, app_doc::assembly::Of::Part(i) if i == item)).map(|c| *c.0).collect();
    let f = |r: &mut usize| if let Some(n) = to.get(r) { *r = *n; };
    for (_, c) in a.comps.iter_mut().filter(|c| here.contains(c.0)) { if let Some(r) = &mut c.row { f(r); } }
    for (_, r) in a.setups.iter_mut().flat_map(|s| &mut s.rows).filter(|r| here.contains(r.0)) { f(r); }
    for t in a.stacks.told.iter_mut().filter(|t| t.of.0 == item) { if let Some(r) = &mut t.of.1 { f(r); } }
}
/// Each size has the number that assemblies know it by.
pub(crate) fn numbered(m: &Part, t: &Part, out: &mut Part) {
    let no = |p: &Part, name: &str| p.variants.iter().position(|v| v.name == name).map(|i| p.no_of(i));
    let mut used = BTreeSet::new();
    let mut next = out.variants.len().max(m.variants.len()).max(t.variants.len()).max(out.last as usize);
    for v in &mut out.variants { let mut n = no(m, &v.name).or_else(|| no(t, &v.name)).unwrap_or(usize::MAX); if n == usize::MAX || !used.insert(n) { next += 1; n = next; used.insert(n); } v.no = Some(n); }
    let plain = [m, t].iter().all(|p| p.variants.iter().all(|v| v.no.is_none()));
    if plain && out.variants.iter().enumerate().all(|(i, v)| v.no == Some(i)) { for v in &mut out.variants { v.no = None; } }
    else if let Some(n) = used.last().and_then(|n| u32::try_from(*n).ok()) { out.last = out.last.max(n); }
}
/// A size as another version has it, with the number it has there if that is free here.
pub(crate) fn take_row(p: &mut Part, o: &Part, k: usize) {
    let v = o.variants[k].clone();
    if let Some(i) = p.variants.iter().position(|q| q.name == v.name) { let no = p.variants[i].no; p.variants[i] = app_doc::Variant { no, ..v }; if p.variant == Some(i) { p.set_variant(i); } return; }
    let all: Vec<usize> = (0..p.variants.len()).map(|i| p.no_of(i)).collect();
    let want = o.no_of(k);
    let no = if all.contains(&want) { all.iter().max().map_or(0, |n| n + 1).max(p.last as usize + 1) } else { want };
    if no != all.len() || p.variants.iter().any(|v| v.no.is_some()) { for (v, n) in p.variants.iter_mut().zip(all) { v.no = Some(n); } p.variants.push(app_doc::Variant { no: Some(no), ..v }); p.last = p.last.max(u32::try_from(no).unwrap_or(0)); }
    else { p.variants.push(app_doc::Variant { no: None, ..v }); }
    p.variant = p.variant.or(Some(0));
}
/// Where one of the two lets the sizes differ in something new, all three say it for each size: then a change that the other one made for
/// the whole part counts in every size, and is not undone by a row that still has the old one.
pub(crate) fn same_columns(b: &mut Part, m: &mut Part, t: &mut Part) {
    let names = |p: &Part| p.variants.iter().flat_map(|v| v.v.keys().cloned()).collect::<BTreeSet<_>>();
    let steps = |p: &Part| p.variants.iter().flat_map(|v| v.off.keys().copied()).collect::<BTreeSet<_>>();
    let made = |p: &Part| p.variants.iter().any(|v| !v.material.is_empty());
    let (x, y, z) = (names(b), steps(b), made(b));
    let new: Vec<String> = names(m).union(&names(t)).filter(|n| !x.contains(*n)).cloned().collect();
    let off: Vec<u32> = steps(m).union(&steps(t)).filter(|n| !y.contains(*n)).copied().collect();
    let stuff = !z && (made(m) || made(t));
    for p in [b, m, t] {
        for n in &new { if let Some(v) = p.named(n).and_then(|at| p.text(&at)) { for q in &mut p.variants { q.v.entry(n.clone()).or_insert_with(|| v.as_str().into()); } } }
        for s in &off { p.switch_by_row(*s); }
        if stuff { let m = p.material.clone(); for q in &mut p.variants { if q.material.is_empty() { q.material = m.clone(); } } }
    }
}

// ---- tolerance stack-ups ----

/// New gaps of both with one number: those of `t` get another one.
pub(crate) fn free_stacks(b: &Stacks, m: &Stacks, t: &mut Stacks) {
    let mut next = b.list.iter().chain(&m.list).chain(&t.list).map(|s| s.id).max().unwrap_or(0);
    for s in &mut t.list { if b.get(s.id).is_none() && m.get(s.id).is_some_and(|o| o != s) { next += 1; s.id = next; } }
}
fn spots(s: &mut Stacks) -> impl Iterator<Item = &mut Spot> { s.list.iter_mut().flat_map(|s| [&mut s.a, &mut s.b].into_iter().chain(s.leans.iter_mut().map(|l| &mut l.hole)).chain(s.skip.iter_mut().flat_map(|k| [&mut k.0, &mut k.1]))) }
/// Faces that stack-ups name, after something got other numbers: of a component, and of a part whose size is told.
pub(crate) fn stacks_by(s: &mut Stacks, comp: &dyn Fn(u32, &Grip) -> Grip, item: &dyn Fn(u32, &Grip) -> Grip) {
    for p in spots(s) { if p.at.inner.is_empty() { p.at = comp(p.part.0, &p.at); } }
    for t in &mut s.told { t.a = item(t.of.0, &t.a); if let Some(b) = &mut t.b { *b = item(t.of.0, b); } }
}
