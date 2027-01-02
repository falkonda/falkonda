//! The changes of two people to one project, put together. What only one of them changed is taken from them, field by field. Where both
//! changed the same, one of them wins and the list says what the other one had: nothing is lost without a word.
use crate::compare::{At, is_same_step, out_of_order, renames, sheets_paired, shown_as};
use crate::node::{Merge, open, same};
use crate::rows::{Hit, JOINTS, Pieces, Rows, SHEET, SKETCH, Style, pieces, renamed, three, tokens, unquote};
use crate::words::{cited, face_name, field_name, moved, quoted, rule_name, size, told};
use app_doc::steps::{RefMut, Step};
use app_doc::sums::{names_in, plain};
use app_doc::tree::{Node, Save, marked};
use app_doc::{Assembly, Item, Part, Project, What};
use app_sketch::{ConId, EntityId, PointId};
use ecad_say::{Said, say};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Whose change it is where both changed the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Winner { #[default] Mine, Theirs }

/// What is in the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Has { Mine, Theirs, /** One took it out and the other one needs it, so it is there. */ Kept }

/// Something both changed, each in another way.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash { pub item: u32, pub at: At, pub what: Said, pub mine: Said, pub theirs: Said, pub has: Has }
impl Clash {
    /// "“Hole”, Diameter: yours ⌀9 mm, theirs ⌀10 mm. It has yours"
    pub fn say(&self) -> Said {
        let or = |s: &Said| if s.is_empty() { say!("nothing") } else { s.clone() };
        let (what, mine, theirs) = (&self.what, or(&self.mine), or(&self.theirs));
        match self.has { Has::Mine => say!("{what}: yours {mine}, theirs {theirs}. It has yours"), Has::Theirs => say!("{what}: yours {mine}, theirs {theirs}. It has theirs"), Has::Kept => say!("{what}: yours {mine}, theirs {theirs}. It is still needed, so it is there") }
    }
}

#[derive(Clone, Debug)]
pub struct Merged { pub project: Project, pub clashes: Vec<Clash>, /** Both had changed something, so nobody has seen the result yet. */ pub mixed: bool, /** What both had added alike and is there once. */ pub twice: usize }

/// The part that is worked on, and what was found in it so far.
pub(crate) struct Job { winner: Winner, pub(crate) item: u32, clashes: Vec<Clash>, twice: usize, /** Steps of theirs that got other numbers, by part. */ steps: BTreeMap<u32, BTreeMap<u32, u32>>, /** Sets of gears that both changed, by assembly. */ pub(crate) gears: Vec<(u32, u32)> }
impl Job {
    pub(crate) fn theirs(&self) -> bool { self.winner == Winner::Theirs }
    pub(crate) fn tell(&mut self, at: At, what: impl Into<Said>, mine: impl Into<Said>, theirs: impl Into<Said>) { let has = if self.theirs() { Has::Theirs } else { Has::Mine }; self.put(at, what, mine, theirs, has); }
    pub(crate) fn put(&mut self, at: At, what: impl Into<Said>, mine: impl Into<Said>, theirs: impl Into<Said>, has: Has) {
        let c = Clash { item: self.item, at, what: what.into(), mine: mine.into(), theirs: theirs.into(), has };
        if !self.clashes.contains(&c) { self.clashes.push(c); }
    }
    /// One value of both.
    pub(crate) fn pick<T: Clone + PartialEq>(&mut self, at: At, what: &Said, b: &T, m: &T, t: &T, name: impl Fn(&T) -> Said) -> T {
        if m == t || b == t { return m.clone(); }
        if b == m { return t.clone(); }
        self.tell(at, what, name(m), name(t));
        if self.theirs() { t } else { m }.clone()
    }
    /// One record of both, with its fields.
    pub(crate) fn record<T: Save + Clone>(&mut self, at: At, what: &Said, b: Option<&T>, m: Option<&T>, t: Option<&T>, of: Option<(&Part, &Part)>) -> Option<T> {
        let (x, y, z) = (b.map(Save::whole), m.map(Save::whole), t.map(Save::whole));
        let mut no = |_: &str, _: &Node, _: &Node, _: &Node| None;
        let mut g = Merge::new(self.theirs(), &mut no);
        let n = g.three(x.as_ref(), y.as_ref(), z.as_ref());
        let both = g.both;
        let out = match n.map(|n| T::load(&n.bare())) {
            None => None,
            Some(Ok(v)) => Some(v),
            // the two do not fit together
            Some(Err(_)) => { self.tell(at, what, say!("changed"), say!("changed")); return if self.theirs() { t } else { m }.cloned(); }
        };
        for h in both {
            let name = |n: Option<&Node>, p: Option<&Part>| n.map_or_else(|| say!("taken out"), |n| if h.path.is_empty() { say!("changed") } else { told(n, p) });
            let what = if h.path.is_empty() { what.clone() } else { say!("{what}, {}", field_name(&h.path)) };
            self.tell(at.clone(), what, name(h.mine.as_ref(), of.map(|o| o.0)), name(h.theirs.as_ref(), of.map(|o| o.1)));
        }
        out
    }
}

/// Puts together what `mine` and `theirs` made of `base`.
pub fn merge(base: &Project, mine: &Project, theirs: &Project, winner: Winner) -> Merged {
    let mut j = Job { winner, item: 0, clashes: vec![], twice: 0, steps: BTreeMap::new(), gears: vec![] };
    let mut theirs = theirs.clone();
    other_items(base, mine, &mut theirs, &mut j);
    for i in &base.items {
        if let (What::Part(b), Some(What::Part(m))) = (&i.what, mine.item(i.id).map(|i| &i.what)) {
            let Some(t) = theirs.item_mut(i.id).and_then(Item::part_mut) else { continue };
            let to = crate::team::free_rows(b, m, t);
            if !to.is_empty() { for o in &mut theirs.items { if let What::Assembly(a) = &mut o.what { crate::team::shown_rows(a, i.id, &to); } } }
            continue;
        }
        let (What::Assembly(b), Some(m)) = (&i.what, mine.item(i.id).and_then(Item::assembly)) else { continue };
        let Some(What::Assembly(t)) = theirs.item_mut(i.id).map(|i| &mut i.what) else { continue };
        let to = crate::team::free_setups(b, m, t);
        if !to.is_empty() { for o in &mut theirs.items { if let What::Assembly(a) = &mut o.what { crate::team::shown_setups(a, i.id, &to); } } }
    }
    let theirs = &theirs;
    let mut out = Project { name: j.pick(At::Project, &say!("Name of the project"), &base.name, &mine.name, &theirs.name, |n| cited(n)), items: vec![], last: mine.last.max(theirs.last) };
    let mut ids: Vec<u32> = mine.items.iter().map(|i| i.id).collect();
    for (k, i) in theirs.items.iter().enumerate() { if !ids.contains(&i.id) { let at = (0..k).rev().find_map(|k| ids.iter().position(|x| *x == theirs.items[k].id)).map_or(ids.len(), |i| i + 1); ids.insert(at, i.id); } }
    // parts before the assemblies that show them: steps may get other numbers
    let order: Vec<u32> = ids.iter().copied().filter(|i| mine.item(*i).or(theirs.item(*i)).is_some_and(|i| i.assembly().is_none())).chain(ids.iter().copied().filter(|i| mine.item(*i).or(theirs.item(*i)).is_some_and(|i| i.assembly().is_some()))).collect();
    for id in order {
        j.item = id;
        let (b, m, t) = (base.item(id), mine.item(id), theirs.item(id));
        let one = |j: &mut Job, here: &Item, mine_has: bool| {
            // the other one took it out: gone, if this one did not touch it
            if b.is_none() { return Some(here.clone()); }
            if b.is_some_and(|b| unchanged(b, here)) { return None; }
            let keep = mine_has != j.theirs();
            if mine_has { j.tell(At::Item, cited(here.name()), say!("changed"), say!("taken out")); } else { j.tell(At::Item, cited(here.name()), say!("taken out"), say!("changed")); }
            keep.then(|| here.clone())
        };
        let item = match (m, t) {
            (Some(m), Some(t)) if m.what == t.what => Some(m.clone()),
            (Some(m), Some(t)) => match (b.map(|b| &b.what), &m.what, &t.what) {
                (Some(What::Part(b)), What::Part(m), What::Part(t)) => Some(Item { id, what: What::Part(part(b, m, t, &mut j)) }),
                (Some(What::Assembly(b)), What::Assembly(m), What::Assembly(t)) => Some(Item { id, what: What::Assembly({ let t = renamed_steps(t, &j.steps); assembly(b, m, &t, &mut j) }) }),
                _ => { j.tell(At::Item, cited(m.name()), say!("changed"), say!("changed")); Some(if j.theirs() { t } else { m }.clone()) }
            },
            (Some(m), None) => one(&mut j, m, true),
            (None, Some(t)) => one(&mut j, t, false).map(|i| match i.what { What::Assembly(a) => Item { id, what: What::Assembly(renamed_steps(&a, &j.steps)) }, what => Item { id, what } }),
            (None, None) => None,
        };
        out.items.extend(item);
    }
    // gears that both changed stand and mesh as the one set that was taken says
    for (item, k) in std::mem::take(&mut j.gears) { if let Err(why) = out.follow_gears(item, k) { j.item = item; j.tell(At::Gears(k), say!("The gears do not fit together ({why})"), say!("kept"), say!("left out")); } }
    // a part that an assembly still shows
    loop {
        let need: BTreeSet<u32> = out.items.iter().filter_map(Item::assembly).flat_map(Assembly::uses).filter(|i| out.item(*i).is_none()).collect();
        let mut back = false;
        for id in need { if let Some(i) = mine.item(id).or_else(|| theirs.item(id)) { j.item = id; let has = |p: &Project| if p.item(id).is_some() { say!("needed") } else { say!("taken out") }; j.put(At::Item, cited(i.name()), has(mine), has(theirs), Has::Kept); out.items.push(i.clone()); back = true; } }
        if !back { break; }
    }
    out.items.sort_by_key(|i| ids.iter().position(|k| *k == i.id).unwrap_or(usize::MAX));
    // it has to be a project that can be read again
    if let Err(why) = Project::read(&out.write()) {
        j.item = 0;
        j.tell(At::Project, say!("The two do not fit together ({why})"), say!("kept"), say!("left out"));
        out = if j.theirs() { theirs } else { mine }.clone();
    }
    let changed = |p: &Project| !(p.items.len() == base.items.len() && p.name == base.name && p.items.iter().all(|i| base.item(i.id).is_some_and(|b| unchanged(b, i))));
    Merged { project: out, clashes: j.clashes, mixed: changed(mine) && changed(theirs), twice: j.twice }
}

fn unchanged(a: &Item, b: &Item) -> bool {
    if a == b { return true; }
    let (mut p, mut q) = (Project::new(""), Project::new(""));
    p.items.push(a.clone());
    q.items.push(b.clone());
    crate::compare(&p, &q).is_empty()
}

/// New parts of both with the same number: theirs get new ones.
fn other_items(base: &Project, mine: &Project, theirs: &mut Project, j: &mut Job) {
    let mut to: BTreeMap<u32, u32> = BTreeMap::new();
    let mut next = mine.last.max(theirs.last).max(base.last);
    let mut used = BTreeSet::new();
    for i in theirs.items.iter().filter(|i| base.item(i.id).is_none()) {
        if let Some(m) = mine.items.iter().find(|m| base.item(m.id).is_none() && m.what == i.what && !used.contains(&m.id)) { used.insert(m.id); to.insert(i.id, m.id); j.twice += 1; }
        else if mine.item(i.id).is_some() { next += 1; to.insert(i.id, next); }
    }
    if to.iter().all(|(a, b)| a == b) { return; }
    let f = |i: u32| to.get(&i).copied().unwrap_or(i);
    for i in &mut theirs.items {
        i.id = f(i.id);
        if let What::Assembly(a) = &mut i.what { for c in a.comps.values_mut() { match &mut c.of { app_doc::assembly::Of::Part(p) | app_doc::assembly::Of::Assembly(p) => *p = f(*p), app_doc::assembly::Of::Group => {} } } for t in &mut a.stacks.told { t.of.0 = f(t.of.0); } }
    }
    theirs.last = next.max(theirs.last);
}

// ---- numbers of theirs that are taken ----

/// What an assembly says of faces and bodies of its parts, after steps in those got other numbers.
fn renamed_steps(a: &Assembly, all: &BTreeMap<u32, BTreeMap<u32, u32>>) -> Assembly {
    let mut a = a.clone();
    if all.is_empty() { return a; }
    let of: BTreeMap<u32, u32> = a.comps.iter().filter_map(|(c, q)| if let app_doc::assembly::Of::Part(i) = q.of { all.contains_key(&i).then_some((*c, i)) } else { None }).collect();
    let f = |c: u32, s: u32| of.get(&c).and_then(|i| all[i].get(&s)).copied().unwrap_or(s);
    for (c, q) in &mut a.comps { *q = remapped(q, &|x| app_doc::Face { step: f(*c, x.step), ..x }, &|s| f(*c, s)); }
    for j in a.mech.joints() {
        let Some(g) = a.grips.get_mut(&j.id.number()) else { continue };
        for (g, c) in g.iter_mut().zip([j.a.on.number(), j.b.on.number()]) { *g = remapped(g, &|x| app_doc::Face { step: f(c, x.step), ..x }, &|s| f(c, s)); }
    }
    a.trial = remapped(&a.trial, &|x| app_doc::Face { step: f(x.comp, x.step), ..x }, &|s| s);
    let g = |i: u32, s: u32| all.get(&i).and_then(|m| m.get(&s)).copied().unwrap_or(s);
    crate::team::stacks_by(&mut a.stacks, &|c, x| remapped(x, &|x| app_doc::Face { step: f(c, x.step), ..x }, &|s| f(c, s)), &|i, x| remapped(x, &|x| app_doc::Face { step: g(i, x.step), ..x }, &|s| g(i, s)));
    for p in &mut a.trial.touches { for w in [&mut p.a, &mut p.b] { w.1.step = f(w.0, w.1.step); } }
    a
}

/// Every face, edge and body in something gets other numbers.
fn remapped<T: Save + Clone>(x: &T, face: &dyn Fn(app_doc::Face) -> app_doc::Face, body: &dyn Fn(u32) -> u32) -> T {
    fn go(n: &Node, face: &dyn Fn(app_doc::Face) -> app_doc::Face, body: &dyn Fn(u32) -> u32) -> Node {
        match open(n).0 {
            "#face" => app_doc::Face::load(&n.bare()).map_or_else(|_| n.clone(), |f| face(f).whole()),
            "#edge" => app_doc::Edge::load(&n.bare()).map_or_else(|_| n.clone(), |e| app_doc::Edge::new(face(e.a), face(e.b), e.near).whole()),
            "#body" => app_doc::Body::load(&n.bare()).map_or_else(|_| n.clone(), |b| app_doc::Body { step: body(b.step), ..b }.whole()),
            _ => match n { Node::List(l) => Node::List(l.iter().map(|n| go(n, face, body)).collect()), n => n.clone() },
        }
    }
    let n = x.whole();
    let m = go(&n, face, body);
    if m == n { return x.clone(); }
    T::load(&m.bare()).unwrap_or_else(|_| x.clone())
}
fn remap_part(p: &mut Part, face: &dyn Fn(app_doc::Face) -> app_doc::Face, body: &dyn Fn(u32) -> u32) {
    for s in &mut p.steps { let n = remapped(&**s, face, body); if n != **s { *s = Arc::new(n); } }
    p.bodies = std::mem::take(&mut p.bodies).into_iter().map(|(b, l)| (app_doc::Body { step: body(b.step), ..b }, l)).collect();
    p.faces = std::mem::take(&mut p.faces).into_iter().map(|(f, l)| (face(f), l)).collect();
    p.pic = remapped(&p.pic, face, body);
    p.trial = remapped(&p.trial, face, body);
    p.print = remapped(&p.print, face, body);
    p.mill = remapped(&p.mill, face, body);
    p.brake = remapped(&p.brake, face, body);
    p.cloth = remapped(&p.cloth, face, body);
}

/// Gives the steps that only `t` has numbers that are free in `m`. Those that `m` has alike become the same one.
pub(crate) fn align_steps(known: &dyn Fn(&Step) -> bool, m: &Part, t: &mut Part, taken: &BTreeSet<u32>) -> (usize, BTreeMap<u32, u32>) {
    let mut to: BTreeMap<u32, u32> = BTreeMap::new();
    let (mut next, mut twice, mut used) = (m.last.max(t.last).max(taken.last().copied().unwrap_or(0)), 0, BTreeSet::new());
    let news: Vec<Arc<Step>> = t.steps.iter().filter(|s| !known(s)).cloned().collect();
    let set = |s: &Step, to: &BTreeMap<u32, u32>| {
        let f = |i: u32| to.get(&i).copied().unwrap_or(i);
        let mut s = s.clone();
        s.id = f(s.id);
        for r in s.refs_mut() { if let RefMut::Step(i) = r { *i = f(*i); } }
        remapped(&s, &|q| app_doc::Face { step: f(q.step), ..q }, &f)
    };
    for s in &news {
        let n = set(s, &to).does.whole();
        if let Some(o) = m.steps.iter().find(|o| !used.contains(&o.id) && !known(o) && std::mem::discriminant(&o.does) == std::mem::discriminant(&s.does) && same(&o.does.whole(), &n)) { used.insert(o.id); to.insert(s.id, o.id); twice += 1; }
        else if taken.contains(&s.id) || m.step(s.id).is_some() { next += 1; to.insert(s.id, next); }
    }
    if to.iter().all(|(a, b)| a == b) { return (twice, BTreeMap::new()); }
    let f = |i: u32| to.get(&i).copied().unwrap_or(i);
    for s in &mut t.steps { let n = set(s, &to); if n != **s { *s = Arc::new(n); } }
    let rest = std::mem::take(&mut t.steps);
    remap_part(t, &|q| app_doc::Face { step: f(q.step), ..q }, &f);
    t.steps = rest;
    // a drawing holds on to bodies by a number made of these
    for s in &mut t.sheets { let text = s.to_text(); let new = bodies_in(&text, &f); if new != text && let Ok(n) = app_paper::Sheet::from_text(&new) { *s = Arc::new(n); } }
    for v in &mut t.variants { v.off = std::mem::take(&mut v.off).into_iter().map(|(s, o)| (f(s), o)).collect(); }
    t.last = next.max(t.last);
    (twice, to)
}
fn bodies_in(text: &str, f: &dyn Fn(u32) -> u32) -> String {
    text.lines().map(|l| {
        let t = tokens(l);
        let mut out: Vec<String> = t.iter().map(|w| (*w).into()).collect();
        for i in 1..t.len() { if matches!(t[i - 1], "face" | "edge" | "end" | "middle" | "rim") && let Ok(n) = t[i].parse::<u64>() { out[i] = (u64::from(f((n >> 32) as u32)) << 32 | n & 0xffff_ffff).to_string(); } }
        out.join(" ") + "\n"
    }).collect()
}

/// New numbers for the things in lines that only `t` has. What `m` has alike becomes the same one.
fn align_rows(b: &Rows, m: &Rows, t: &Rows, s: &Style, apart: &BTreeSet<(char, u32)>) -> BTreeMap<(char, u32), u32> {
    let letter = |k: usize| s.letters.chars().nth(k).unwrap_or('?');
    let own = |c: char| c == 'p';
    let taken = |c: char, n: u32| m.of.keys().chain(b.of.keys()).any(|k| k.1 == n && own(letter(k.0)) == own(c));
    let (mut next, mut point) = (m.last.max(t.last).max(b.last), m.points().max(b.points()));
    let mut to: BTreeMap<(char, u32), u32> = BTreeMap::new();
    let mut used = BTreeSet::new();
    let rest = |l: &str| l.split_once(' ').map_or("", |x| x.1).to_string();
    let close = |a: &str, b: &str| { let (a, b) = (tokens(a), tokens(b)); a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-6)) };
    for (k, l) in &t.of {
        if b.of.contains_key(k) { continue; }
        let c = letter(k.0);
        let now = rest(&renamed(l, s.letters, &|c, n| to.get(&(c, n)).copied().unwrap_or(n)));
        if !apart.contains(&(c, k.1)) && let Some((q, _)) = m.of.iter().find(|(q, r)| q.0 == k.0 && !b.of.contains_key(q) && !used.contains(*q) && close(&rest(r), &now)) { used.insert(*q); to.insert((c, k.1), q.1); }
        else if own(c) { point += 1; to.insert((c, k.1), point); }
        else if taken(c, k.1) { next += 1; to.insert((c, k.1), next); }
    }
    to
}
fn renumbered(t: &Rows, s: &Style, to: &BTreeMap<(char, u32), u32>) -> Rows {
    let f = |c: char, n: u32| to.get(&(c, n)).copied().unwrap_or(n);
    let mut out = Rows { first: t.first.clone(), plain: t.plain.iter().map(|l| renamed(l, s.letters, &f)).collect(), last: t.last.max(to.values().copied().max().unwrap_or(0)), ..Rows::default() };
    for (k, l) in &t.of { let c = s.letters.chars().nth(k.0).unwrap_or('?'); out.of.insert((k.0, f(c, k.1)), renamed(l, s.letters, &f)); }
    out
}

/// Lines of a sketch got other numbers: in the sketch itself, and in all that names them.
fn remap_lines(p: &mut Part, sk: u32, mine: &Rows, last: u32, to: &BTreeMap<(char, u32), u32>) {
    let f = |n: u32| to.get(&('e', n)).copied().unwrap_or(n);
    let num = |n: &Node| n.str().ok().and_then(|s| s.parse::<u32>().ok());
    let put = |n: &Node| num(n).map_or_else(|| n.clone(), |v| f(v).save());
    fn go(n: &Node, sk: u32, put: &dyn Fn(&Node) -> Node, num: &dyn Fn(&Node) -> Option<u32>) -> Node {
        let (w, l) = open(n);
        let list = |n: &Node| { let (w, l) = open(n); marked(w, l.iter().map(|n| if open(n).0 == "#row" { let r = open(n).1; marked("#row", std::iter::once(put(&r[0])).chain(r[1..].iter().cloned())) } else { put(n) })) };
        match (w, n) {
            ("#record", _) => {
                let of = |k: &str| crate::node::field(n, k).and_then(num) == Some(sk);
                let (main, along) = (of("of"), of("along"));
                let sweep = crate::node::field(n, "along").is_some();
                marked(w, l.chunks_exact(2).flat_map(|p| { let k = p[0].str().unwrap_or(""); let v = match k {
                    "lines" if if sweep { along } else { main } => list(&p[1]), "dots" if main => list(&p[1]), "line" if main => put(&p[1]),
                    "shapes" if main => { let (w, l) = open(&p[1]); marked(w, l.iter().map(|r| { let (w, l) = open(r); marked(w, l.chunks_exact(2).flat_map(|p| [p[0].clone(), if p[0].str() == Ok("lines") { list(&p[1]) } else { p[1].clone() }])) })) }
                    _ => go(&p[1], sk, put, num),
                }; [p[0].clone(), v] }))
            }
            ("#kind", _) if l.len() == 2 && matches!(l[0].str(), Ok("line" | "dot")) => {
                fn first(n: &Node, sk: u32, put: &dyn Fn(&Node) -> Node, num: &dyn Fn(&Node) -> Option<u32>) -> Node {
                    let (w, r) = open(n);
                    if r.len() != 2 { return n.clone(); }
                    if num(&r[0]) == Some(sk) { return marked(w, [r[0].clone(), if let ("#row", [a, b]) = open(&r[1]) { marked("#row", [put(a), b.clone()]) } else { put(&r[1]) }]); }
                    marked(w, [if open(&r[0]).0 == "#row" { first(&r[0], sk, put, num) } else { r[0].clone() }, r[1].clone()])
                }
                marked(w, [l[0].clone(), first(&l[1], sk, put, num)])
            }
            (_, Node::List(l)) => Node::List(l.iter().map(|n| go(n, sk, put, num)).collect()),
            _ => n.clone(),
        }
    }
    let makers: BTreeSet<u32> = p.steps.iter().filter(|s| crate::node::field(open(&s.does.whole()).1.get(1).unwrap_or(&Node::List(vec![])), "of").and_then(num) == Some(sk)).map(|s| s.id).collect();
    for s in &mut p.steps {
        if s.id == sk || !s.uses().contains(&sk) { continue; }
        if let Ok(d) = Save::load(&go(&s.does.whole(), sk, &put, &num).bare()) { if s.does != d { Arc::make_mut(s).does = d; } }
    }
    use app_doc::Side;
    let g = |n: u32| if n <= last { f(n) } else { n };
    remap_part(p, &|q| if makers.contains(&q.step) { app_doc::Face { side: match q.side { Side::Wall(n) => Side::Wall(g(n)), Side::Start(n) => Side::Start(g(n)), Side::End(n) => Side::End(g(n)), s => s }, ..q } } else { q }, &|b| b);
    let Some(s) = p.step_mut(sk) else { return };
    if let app_doc::Does::Sketch(k) = &mut s.does {
        for q in &mut k.puts { q.size = to.get(&('k', q.size)).copied().unwrap_or(q.size); }
        for q in &mut k.ties { q.0 = f(q.0); }
        for q in &mut k.texts { q.on = f(q.on); }
        for q in &mut k.repeats { for n in &mut q.of { *n = f(*n); } q.along = f(q.along); q.on = f(q.on); }
        let mut t = renumbered(&Rows::read(&k.draw.0.to_text(), &SKETCH), &SKETCH, to);
        // points have no gaps in their numbers: those of mine stand in them
        for p in 1..t.points() { if !t.of.contains_key(&(0, p)) && let Some(l) = mine.of.get(&(0, p)) { t.of.insert((0, p), l.clone()); } }
        if let Ok(n) = app_sketch::Sketch::from_text(&text_of(&t)) { k.draw.0 = n; }
    }
}
/// As it stands in a file.
fn text_of(t: &Rows) -> String { three(t, t, t, &SKETCH, false).0 }

// ---- sketches ----

/// A sketch of both. `None` if they do not come together.
fn sketch(b: &app_sketch::Sketch, m: &app_sketch::Sketch, t: &app_sketch::Sketch, theirs: bool) -> Option<(app_sketch::Sketch, Vec<Hit>)> {
    let read = |s: &app_sketch::Sketch| Rows::read(&s.to_text(), &SKETCH);
    let (mut x, mut y, mut z) = (read(b), read(m), read(t));
    let mut hits = vec![];
    let ((pm, rm), (pt, rt)) = (moved(b, m), moved(b, t));
    // where a point is follows from the sizes, as long as nobody moved it
    let exact = |p: app_sketch::Point2| format!("{} {}", p.x, p.y);
    for p in 1..b.points().len() as u32 {
        let id = PointId::new(p);
        let (Some(a), Some(c)) = (m.point(id), t.point(id)) else { continue };
        let took = pt.contains(&p) && (!pm.contains(&p) || theirs);
        if pt.contains(&p) && pm.contains(&p) && a.dist(c) > 2e-3 { hits.push(Hit { thing: Some(('p', p)), what: "moved".into(), mine: Some(exact(a)), theirs: Some(exact(c)), needed: false }); }
        let at = exact(if took { c } else { a });
        for r in [&mut x, &mut y, &mut z] { if let Some(l) = r.of.get_mut(&(0, p)) { let fixed = l.ends_with(" fixed"); *l = format!("p{p} {at}{}", if fixed { " fixed" } else { "" }); } }
    }
    for (k, l) in x.of.clone() {
        if k.0 == 1 && tokens(&l).get(1) == Some(&"circle") {
            let id = EntityId::new(k.1);
            let (Some(a), Some(c)) = (m.radius(id), t.radius(id)) else { continue };
            let took = rt.contains(&k.1) && (!rm.contains(&k.1) || theirs);
            if rt.contains(&k.1) && rm.contains(&k.1) && (a - c).abs() > 2e-3 { hits.push(Hit { thing: Some(('e', k.1)), what: "radius".into(), mine: Some(a.to_string()), theirs: Some(c.to_string()), needed: false }); }
            let r = if took { c } else { a };
            for q in [&mut x, &mut y, &mut z] { if let Some(l) = q.of.get_mut(&k) { let mut w: Vec<String> = tokens(l).into_iter().map(String::from).collect(); if w.get(1).is_some_and(|w| w == "circle") && w.len() > 3 { w[3] = r.to_string(); *l = w.join(" "); } } }
        }
        if k.0 == 2 {
            let id = ConId::new(k.1);
            let (Some(o), Some(a), Some(c)) = (b.constraint(id), m.constraint(id), t.constraint(id)) else { continue };
            // what a sum gives, or another size, is not what somebody typed
            let follows = |q: &app_sketch::Constraint| q.driven || o.leader.is_some() && q.leader == o.leader || q.text.as_ref().is_some_and(|s| !plain(s)) && q.text == o.text;
            let v = match (follows(a), follows(c)) { (true, true) => if (a.value - o.value).abs() > 1e-9 { a.value } else { c.value }, (true, false) | (false, true) => continue, _ => continue };
            for q in [&mut x, &mut y, &mut z] { if let Some(l) = q.of.get_mut(&k) { let mut w: Vec<String> = tokens(l).into_iter().map(String::from).collect(); if let Some(i) = w.iter().position(|w| w == "=") && i + 1 < w.len() { w[i + 1] = v.to_string(); *l = w.join(" "); } } }
        }
    }
    let (text, more) = three(&x, &y, &z, &SKETCH, theirs);
    hits.extend(more);
    let mut s = app_sketch::Sketch::from_text(&text).ok()?;
    if !s.solve().ok && m.clone().solve().ok && t.clone().solve().ok { return None; }
    Some((s, hits))
}
fn hit_in_sketch(h: &Hit, m: &app_sketch::Sketch, t: &app_sketch::Sketch) -> (Said, Said, Said) {
    let text = |l: &Option<String>| l.as_ref().map_or_else(|| say!("taken out"), |_| say!("changed"));
    let value = |l: &Option<String>| l.as_ref().map_or_else(|| say!("taken out"), |l| { let w = tokens(l); w.iter().position(|w| *w == "sum").and_then(|i| w.get(i + 1)).map_or_else(|| size(w.get(1).unwrap_or(&""), "", app_doc::steps::Kind::Length), |s| Said::name(unquote(s))) });
    match h.thing {
        Some(('k', n)) => { let c = m.constraint(ConId::new(n)).or_else(|| t.constraint(ConId::new(n))); let name = c.map_or_else(|| say!("A rule"), |c| c.name.clone().map_or_else(|| rule_name(&c.kind), Said::name)); if h.what == "=" { (name, value(&h.mine), value(&h.theirs)) } else if h.what == "name" { (say!("Name of a size"), h.mine.as_ref().map_or_else(|| say!("none"), |l| Said::name(l[5..].to_string())), h.theirs.as_ref().map_or_else(|| say!("none"), |l| Said::name(l[5..].to_string()))) } else { (name, text(&h.mine), text(&h.theirs)) } }
        Some(('p', _)) => (say!("A point"), say!("moved"), say!("moved elsewhere")),
        Some((_, _)) if h.what == "radius" => { let d = |v: &Option<String>| v.as_ref().and_then(|v| v.parse::<f64>().ok()).map_or_else(Said::default, |r| size(&(2.0 * r).to_string(), "⌀", app_doc::steps::Kind::Length)); (say!("Circle"), d(&h.mine), d(&h.theirs)) }
        _ => (say!("A line"), text(&h.mine), text(&h.theirs)),
    }
}

// ---- parts ----

fn part(b: &Part, m: &Part, t: &Part, j: &mut Job) -> Part {
    let (mut b, mut m, mut t) = (b.clone(), m.clone(), t.clone());
    // a parameter that one of them renamed is called that for all
    let (rm, rt) = (renames(&b, &m), renames(&b, &t));
    for (x, y) in &rm {
        let old = match rt.iter().find(|r| r.0 == *x) { Some(r) if r.1 == *y => { b.rename_param(x, y).ok(); continue } Some(r) => { j.tell(At::Param(y.clone()), say!("Name of {x}"), Said::name(y.clone()), Said::name(r.1.clone())); &r.1 } None => {
            // one called it something else, the other one took it out
            if b.params.iter().any(|q| q.id == *x) && t.named(x).is_none() { j.tell(At::Param(y.clone()), say!("Parameter {x}"), say!("called {y}"), say!("taken out")); if !j.theirs() { if let Some(q) = b.params.iter().find(|q| q.id == *x) { t.params.push(q.clone()); } } }
            x
        } };
        let to = if old != x && j.theirs() { old } else { y };
        let (mut p, mut q, mut r) = (b.clone(), m.clone(), t.clone());
        if p.rename_param(x, to).is_ok() && q.rename_param(y, to).is_ok() && r.rename_param(old, to).is_ok() { (b, m, t) = (p, q, r); } else if old == x { j.tell(At::Param(y.clone()), say!("Name of {x}"), Said::name(y.clone()), say!("{x}, and another one is called {y}")); }
    }
    for (x, y) in rt.iter().filter(|r| !rm.iter().any(|q| q.0 == r.0)) {
        if b.params.iter().any(|q| q.id == *x) && m.named(x).is_none() { j.tell(At::Param(y.clone()), say!("Parameter {x}"), say!("taken out"), say!("called {y}")); if j.theirs() { if let Some(q) = b.params.iter().find(|q| q.id == *x) { m.params.push(q.clone()); } } }
        let (mut p, mut q) = (b.clone(), m.clone());
        if p.rename_param(x, y).is_ok() && q.rename_param(x, y).is_ok() { (b, m) = (p, q); } else { j.tell(At::Param(y.clone()), say!("Name of {x}"), say!("{x}, and another one is called {y}"), Said::name(y.clone())); }
    }
    shown_as(&mut b, &m);
    shown_as(&mut t, &m);

    // steps that only they have
    let base = b.clone();
    let taken: BTreeSet<u32> = b.steps.iter().chain(&m.steps).map(|s| s.id).collect();
    let (twice, to) = align_steps(&|s| base.step(s.id).is_some_and(|o| is_same_step(o, s)), &m, &mut t, &taken);
    j.twice += twice;
    if !to.is_empty() { j.steps.insert(j.item, to); }
    crate::team::same_columns(&mut b, &mut m, &mut t);
    // lines that only they have, in sketches of both
    for s in b.steps.clone() {
        let (Some(k), Some(km), Some(kt)) = (s.sketch(), m.step(s.id).and_then(|s| s.sketch()), t.step(s.id).and_then(|s| s.sketch())) else { continue };
        if km == k || kt == k { continue; }
        let read = |s: &app_sketch::Sketch| Rows::read(&s.to_text(), &SKETCH);
        let to = align_rows(&read(k), &read(km), &read(kt), &SKETCH, &BTreeSet::new());
        let last = read(kt).last;
        if to.iter().any(|((_, a), b)| a != b) { remap_lines(&mut t, s.id, &read(km), last, &to); }
    }
    // numbers of loads and holds
    crate::team::free_loads(&b.trial, &m.trial, &mut t.trial);
    let (b, m, t) = (&b, &m, &t);
    let of = Some((m, t));

    let mut out = Part { last: m.last.max(t.last), ..m.clone() };
    out.name = j.pick(At::Item, &say!("Name of the part"), &b.name, &m.name, &t.name, |n| cited(n));
    let mat = |n: &String| Said::known(app_doc::materials::material(n).name);
    out.material = j.pick(At::Material, &say!("Material"), &b.material, &m.material, &t.material, mat);

    out.params = by_name(&b.params, &m.params, &t.params, |p| p.id.clone(), |id, x, y, z| j.record(At::Param(id.into()), &say!("Parameter {id}"), x, y, z, of));
    let names = |v: &app_doc::Variant| v.name.clone();
    // their numbers are no change
    let bare = |p: &Part| p.variants.iter().map(|v| app_doc::Variant { no: None, ..v.clone() }).collect::<Vec<_>>();
    out.variants = by_name(&bare(b), &bare(m), &bare(t), names, |id, x, y, z| j.record(At::Variant(id.into()), &say!("Variant {}", cited(id)), x, y, z, of));
    crate::team::numbered(m, t, &mut out);
    out.variant = m.variant.or(t.variant).and_then(|i| if m.variant.is_some() { &m.variants } else { &t.variants }.get(i)).and_then(|v| out.variants.iter().position(|o| o.name == v.name)).or((!out.variants.is_empty()).then_some(0));

    steps(b, m, t, &mut out, j);
    needed_names(m, t, &mut out, j);
    if let Some(i) = out.variant { out.set_variant(i); }

    let keys: BTreeSet<app_doc::Body> = b.bodies.keys().chain(m.bodies.keys()).chain(t.bodies.keys()).copied().collect();
    out.bodies.clear();
    for k in keys {
        let none = app_doc::BodyLook::default();
        let g = |p: &Part| p.bodies.get(&k).cloned().unwrap_or_default();
        let what = crate::words::body_name(if m.bodies.contains_key(&k) { m } else { t }, k);
        if let Some(l) = j.record(At::Body(k), &what, Some(&g(b)), Some(&g(m)), Some(&g(t)), of) && l != none { out.bodies.insert(k, l); }
    }
    let keys: BTreeSet<app_doc::Face> = b.faces.keys().chain(m.faces.keys()).chain(t.faces.keys()).copied().collect();
    out.faces.clear();
    for k in keys { let g = |p: &Part| p.faces.get(&k).copied(); let w = j.pick(At::Face(k), &say!("Colour of {}", face_name(m, &k)), &g(b), &g(m), &g(t), |w| w.map_or_else(|| say!("none"), |w| Said::name(app_doc::pic::hex(w.rgb())))); if let Some(w) = w { out.faces.insert(k, w); } }
    let here: BTreeSet<u32> = out.steps.iter().map(|s| s.id).collect();
    out.bodies.retain(|b, _| here.contains(&b.step));
    out.faces.retain(|f, _| here.contains(&f.step));

    if let Some(v) = j.record(At::Trial, &say!("Strength and heat"), Some(&b.trial), Some(&m.trial), Some(&t.trial), of) { out.trial = v; }
    if let Some(v) = j.record(At::Print, &say!("3D printing"), Some(&b.print), Some(&m.print), Some(&t.print), of) { out.print = v; }
    if let Some(v) = j.record(At::Mill, &say!("Milling"), Some(&b.mill), Some(&m.mill), Some(&t.mill), of) { out.mill = v; }
    out.charts = by_name(&b.charts, &m.charts, &t.charts, app_doc::metal::Chart::key, |k, x, y, z| j.record(At::Chart(k.into()), &say!("Bend table {}", cited(k.split('|').next().unwrap_or(k))), x, y, z, None));
    if let Some(v) = j.record(At::Brake, &say!("Order of the bends"), Some(&b.brake), Some(&m.brake), Some(&t.brake), of) { out.brake = v; }
    if let Some(v) = j.record(At::Cloth, &say!("Flat pattern"), Some(&b.cloth), Some(&m.cloth), Some(&t.cloth), of) { out.cloth = v; }
    if let Some(v) = j.record(At::Picture, &say!("Picture"), Some(&b.pic), Some(&m.pic), Some(&t.pic), of) { out.pic = v; }
    out.remarks = crate::team::merged_notes(&b.remarks, &m.remarks, &t.remarks, j);
    out.sheets = sheets(&b.sheets, &m.sheets, &t.sheets, j);
    out
}

/// Lists in which each thing has a name: mine in their order, and after them what only the others have.
pub(crate) fn by_name<T: Clone>(b: &[T], m: &[T], t: &[T], name: impl Fn(&T) -> String, mut one: impl FnMut(&str, Option<&T>, Option<&T>, Option<&T>) -> Option<T>) -> Vec<T> {
    let find = |l: &'_ [T], n: &str| l.iter().position(|x| name(x) == n);
    let mut out: Vec<(String, T)> = vec![];
    for x in m { let n = name(x); if let Some(v) = one(&n, find(b, &n).map(|i| &b[i]), Some(x), find(t, &n).map(|i| &t[i])) { out.push((n, v)); } }
    for (k, x) in t.iter().enumerate() {
        let n = name(x);
        if find(m, &n).is_some() { continue; }
        if let Some(v) = one(&n, find(b, &n).map(|i| &b[i]), None, Some(x)) { let at = (0..k).rev().find_map(|k| out.iter().position(|o| o.0 == name(&t[k]))).map_or(out.len(), |i| i + 1); out.insert(at, (n, v)); }
    }
    out.into_iter().map(|o| o.1).collect()
}

/// One step that both changed.
fn step(b: &Step, m: &Step, t: &Step, of: (&Part, &Part), j: &mut Job) -> Arc<Step> {
    let at = At::Step(m.id);
    let what = cited(&m.name);
    let mut hits = vec![];
    let theirs = j.theirs();
    let mut inside = |k: &str, b: &Node, m: &Node, t: &Node| -> Option<Node> {
        if k != "draw" { return None; }
        let read = |n: &Node| app_sketch::Sketch::from_text(n.str().ok()?).ok();
        let (s, h) = sketch(&read(b)?, &read(m)?, &read(t)?, theirs)?;
        hits = h;
        Some(Node::Text(s.to_text()))
    };
    let mut g = Merge::new(theirs, &mut inside);
    let n = g.three(Some(&b.whole()), Some(&m.whole()), Some(&t.whole()));
    let both = g.both;
    let Some(Ok(s)) = n.map(|n| Step::load(&n.bare())) else { j.tell(at, what, say!("changed"), say!("changed")); return Arc::new(if theirs { t } else { m }.clone()) };
    for h in both {
        let key = h.path.last().map_or("", |k| &**k);
        // a number is called as in its step
        let num = t.numbers().into_iter().find_map(|(k, n)| { let g = |s: &Step| s.numbers().into_iter().find(|x| x.0 == k).map(|x| x.1.0.clone()); let (o, x) = (g(b), g(m)?); let is = |v: &Option<Node>, x: &str| v.as_ref().and_then(|v| v.str().ok()).is_some_and(|v| v == x); (o.as_deref() != Some(&x) && o.as_deref() != Some(&n.0) && is(&h.mine, &x) && is(&h.theirs, &n.0)).then(|| { let (w, sign, kind) = t.about(k); (w, size(&x, sign, kind), size(&n.0, sign, kind)) }) });
        if let Some((w, x, y)) = num { j.tell(at.clone(), say!("{what}, {w}"), x, y); continue; }
        if key == "draw" { j.tell(at.clone(), say!("{what}, the lines together break its rules"), say!("its lines"), say!("other lines")); continue; }
        let name = |n: &Option<Node>, p: &Part| n.as_ref().map_or_else(|| say!("taken out"), |n| told(n, Some(p)));
        j.tell(at.clone(), say!("{what}, {}", field_name(&h.path)), name(&h.mine, of.0), name(&h.theirs, of.1));
    }
    if let (Some(x), Some(y)) = (m.sketch(), t.sketch()) { for h in hits { let (w, p, q) = hit_in_sketch(&h, x, y); if h.needed { j.put(at.clone(), say!("{what}, {w}"), if h.mine.is_some() { say!("needed") } else { say!("taken out") }, if h.theirs.is_some() { say!("needed") } else { say!("taken out") }, Has::Kept); } else { j.tell(at.clone(), say!("{what}, {w}"), p, q); } } }
    Arc::new(s)
}

fn steps(b: &Part, m: &Part, t: &Part, out: &mut Part, j: &mut Job) {
    let of = |p: &Part, id: u32| p.step(id).filter(|s| b.step(id).is_none_or(|o| is_same_step(o, s))).cloned();
    let alike = |a: &Step, b: &Step| same(&a.whole(), &b.whole());
    let mut got: BTreeMap<u32, Arc<Step>> = BTreeMap::new();
    // a step of mine with a number that stood for another kind before is a new one
    for s in &m.steps { if b.step(s.id).is_some_and(|o| !is_same_step(o, s)) { got.insert(s.id, s.clone()); } }
    let ids: BTreeSet<u32> = b.steps.iter().chain(&m.steps).chain(&t.steps).map(|s| s.id).collect();
    for id in ids {
        if got.contains_key(&id) { continue; }
        let s = match (b.step(id), of(m, id), of(t, id)) {
            (_, Some(m1), Some(t1)) if alike(&m1, &t1) => Some(m1),
            (Some(b1), Some(m1), Some(t1)) => Some(if alike(b1, &t1) { m1 } else if alike(b1, &m1) { t1 } else { step(b1, &m1, &t1, (m, t), j) }),
            // the same one in both, called differently perhaps
            (None, Some(m1), Some(_)) => Some(m1),
            (None, m1, t1) => m1.or(t1),
            (Some(b1), Some(m1), None) => if changed(b, m, b1, &m1) { j.tell(At::Step(id), cited(&m1.name), say!("changed"), say!("taken out")); (!j.theirs()).then_some(m1) } else { None },
            (Some(b1), None, Some(t1)) => if changed(b, t, b1, &t1) { j.tell(At::Step(id), cited(&t1.name), say!("taken out"), say!("changed")); j.theirs().then_some(t1) } else { None },
            (Some(_), None, None) => None,
        };
        if let Some(s) = s { got.insert(id, s); }
    }
    // what one took out and the other one still needs comes back
    loop {
        let need: BTreeSet<u32> = got.values().flat_map(|s| s.uses()).filter(|u| !got.contains_key(u)).collect();
        let mut back = false;
        for id in need { if let Some(s) = m.step(id).or_else(|| t.step(id)) { let has = |p: &Part| if p.step(id).is_some() { say!("needed") } else { say!("taken out") }; j.put(At::Step(id), cited(&s.name), has(m), has(t), Has::Kept); got.insert(id, s.clone()); back = true; } }
        if !back { break; }
    }
    // Of two steps the one comes first that comes first with both, or with the one of us who swapped them
    let ids = |p: &Part| p.steps.iter().map(|s| s.id).filter(|i| got.contains_key(i)).collect::<Vec<_>>();
    let (x, y, z) = (ids(b), ids(m), ids(t));
    let (by_m, by_t) = (out_of_order(&x, &y), out_of_order(&x, &z));
    let place = |l: &[u32]| l.iter().enumerate().map(|(i, s)| (*s, i)).collect::<BTreeMap<u32, usize>>();
    let (px, py, pz) = (place(&x), place(&y), place(&z));
    let first = |p: u32, q: u32| -> Option<bool> {
        let of = |l: &BTreeMap<u32, usize>| Some(l.get(&p)? < l.get(&q)?);
        match (of(&px), of(&py), of(&pz)) { (Some(b), Some(m), Some(t)) => Some(if m == b { t } else { m }), (_, Some(m), Some(_)) => Some(m), (b, m, t) => m.or(t).or(b) }
    };
    let mut done: Vec<u32> = vec![];
    let mut left: Vec<u32> = y.iter().chain(z.iter().filter(|i| !py.contains_key(i))).chain(x.iter().filter(|i| !py.contains_key(i) && !pz.contains_key(i))).copied().collect();
    while !left.is_empty() {
        let can: Vec<usize> = (0..left.len()).filter(|i| got[&left[*i]].uses().iter().all(|u| !left.contains(u))).collect();
        let next = can.iter().copied().find(|i| left.iter().all(|o| *o == left[*i] || first(*o, left[*i]) != Some(true)));
        // they wanted it in a circle: the order of the one who wins
        let like = if j.theirs() { &pz } else { &py };
        match next.or_else(|| can.into_iter().min_by_key(|i| like.get(&left[*i]).copied().unwrap_or(usize::MAX))) {
            Some(i) => done.push(left.remove(i)),
            // each of two needs the other one now: then both are as one of us had them
            None => {
                let p = if j.theirs() { t } else { m };
                let bad: Vec<u32> = left.iter().copied().filter(|id| p.step(*id).is_some_and(|s| *s != got[id])).collect();
                if bad.is_empty() { done.append(&mut left); break; }
                for id in bad { if let Some(s) = p.step(id) { j.tell(At::Step(id), cited(&s.name), say!("built on another step"), say!("built on another step, and that one on this")); got.insert(id, s.clone()); } }
            }
        }
    }
    // two that one of them swapped stand that way in the result, or the list says so
    let at = |l: &[u32], i: u32| l.iter().position(|x| *x == i);
    let mut told: BTreeSet<u32> = j.clashes.iter().filter(|c| c.what.english().starts_with("Place of")).filter_map(|c| if let At::Step(i) = c.at { Some(i) } else { None }).collect();
    for (i, p) in done.iter().enumerate() { for q in &done[i + 1..] {
        let (Some(op), Some(oq)) = (at(&done, *p), at(&done, *q)) else { continue };
        let is = op < oq;
        if first(*p, *q).is_none_or(|f| f == is) { continue; }
        let who = if by_m.contains(p) || by_t.contains(p) { *p } else { *q };
        if told.contains(p) || told.contains(q) || !told.insert(who) { continue; }
        let n = |l: &[u32]| at(l, who).and_then(|i| i.checked_sub(1)).and_then(|i| got.get(&l[i])).map_or_else(|| say!("first"), |s| say!("after {}", cited(&s.name)));
        j.put(At::Step(who), say!("Place of {}", cited(&got[&who].name)), n(&y), n(&z), if py.get(p).zip(py.get(q)).is_some_and(|(a, b)| (a < b) == is) { Has::Mine } else { Has::Theirs });
    } }
    let all_shown = m.now >= m.steps.len();
    out.steps = done.iter().map(|id| got[id].clone()).collect();
    // names tell them apart
    for i in 0..out.steps.len() {
        let s = out.steps[i].clone();
        if m.step(s.id).is_none() && out.steps.iter().filter(|o| o.name == s.name).count() > 1 { let base = app_doc::assembly::plain_name(&s.name).to_string(); let n = out.free_name(&base); Arc::make_mut(&mut out.steps[i]).name = n; }
    }
    out.now = if all_shown { out.steps.len() } else { m.now.checked_sub(1).and_then(|i| m.steps.get(i)).and_then(|s| out.index(s.id)).map_or(0, |i| i + 1) };
}
/// Whether somebody changed a step, and not only what it follows.
fn changed(b: &Part, n: &Part, x: &Step, y: &Step) -> bool { let (w, _) = crate::words::steps(x, y, b, n); !w.is_empty() }

/// Names in sums that one of us took out and the other one uses.
fn needed_names(m: &Part, t: &Part, out: &mut Part, j: &mut Job) {
    loop {
        let here = out.values();
        let mut need: BTreeSet<String> = out.params.iter().flat_map(|p| names_in(&p.v.0)).collect();
        for s in &out.steps {
            need.extend(s.sum_names());
            need.extend(s.texts().flat_map(app_doc::braces::names));
            if let Some(k) = s.sketch() { need.extend(k.constraints().iter().filter_map(|c| c.text.as_deref()).flat_map(names_in)); }
        }
        need.retain(|n| here.get(n).is_none());
        let mut back = false;
        for n in need {
            let find = |p: &Part| p.params.iter().find(|q| q.id == n).cloned();
            let Some(p) = find(m).or_else(|| find(t)).or_else(|| { let v = [m, t].into_iter().find_map(|p| p.values().get(&n))?; Some(app_doc::Param { id: n.clone(), v: v.into(), ..Default::default() }) }) else { continue };
            let has = |p: &Part| if p.values().get(&n).is_some() { say!("needed") } else { say!("taken out") };
            j.put(At::Param(n.clone()), say!("Parameter {n}"), has(m), has(t), Has::Kept);
            out.params.push(p);
            back = true;
        }
        if !back { break; }
    }
}

fn sheets(b: &[Arc<app_paper::Sheet>], m: &[Arc<app_paper::Sheet>], t: &[Arc<app_paper::Sheet>], j: &mut Job) -> Vec<Arc<app_paper::Sheet>> {
    if b == t || m == t { return m.to_vec(); }
    if b == m { return t.to_vec(); }
    let (bm, bt) = (sheets_paired(b, m), sheets_paired(b, t));
    let back = |l: &[Option<usize>], k: usize| l.iter().position(|x| *x == Some(k));
    let name = |s: &app_paper::Sheet, k: usize| if s.title.title.is_empty() { say!("Sheet {}", (k + 1).to_string()) } else { cited(&s.title.title) };
    let mut out = vec![];
    for (k, s) in m.iter().enumerate() {
        let Some(i) = back(&bm, k) else { out.push(s.clone()); continue };
        let Some(o) = bt[i] else { if b[i] == *s { continue; } j.tell(At::Sheet(k), name(s, k), say!("changed"), say!("taken out")); if !j.theirs() { out.push(s.clone()); } continue };
        if b[i] == t[o] || *s == t[o] { out.push(s.clone()); continue; }
        if b[i] == *s { out.push(t[o].clone()); continue; }
        let read = |s: &app_paper::Sheet| Rows::read(&s.to_text(), &SHEET);
        let (x, y, z) = (read(&b[i]), read(s), read(&t[o]));
        let z = renumbered(&z, &SHEET, &align_rows(&x, &y, &z, &SHEET, &BTreeSet::new()));
        let (text, hits) = three(&x, &y, &z, &SHEET, j.theirs());
        let Ok(new) = app_paper::Sheet::from_text(&text) else { j.tell(At::Sheet(k), name(s, k), say!("changed"), say!("changed")); out.push(if j.theirs() { t[o].clone() } else { s.clone() }); continue };
        for h in hits {
            let what = match h.thing { Some(('v', _)) => say!("a view"), Some(('s', _)) => say!("a size or note"), Some(_) => say!("a table"), None => if h.what.starts_with("title") { say!("the title block") } else { say!("the paper") } };
            let say = |l: &Option<String>| l.as_ref().map_or_else(|| say!("taken out"), |l| if h.thing.is_none() && h.what.starts_with("title") { tokens(l).last().map_or_else(Said::default, |t| cited(&unquote(t))) } else { say!("changed") });
            if h.needed { j.put(At::Sheet(k), say!("{}, {what}", name(s, k)), if h.mine.is_some() { say!("needed") } else { say!("taken out") }, if h.theirs.is_some() { say!("needed") } else { say!("taken out") }, Has::Kept); } else { j.tell(At::Sheet(k), say!("{}, {what}", name(s, k)), say(&h.mine), say(&h.theirs)); }
        }
        out.push(Arc::new(new));
    }
    for (k, s) in t.iter().enumerate() {
        match back(&bt, k) { None => if !out.contains(s) { out.push(s.clone()); }, Some(i) => if bm[i].is_none() && b[i] != *s { j.tell(At::Sheet(k), name(s, k), say!("taken out"), say!("changed")); if j.theirs() { out.push(s.clone()); } } }
    }
    out
}

// ---- assemblies ----

fn assembly(b: &Assembly, m: &Assembly, t: &Assembly, j: &mut Job) -> Assembly {
    use crate::team;
    // with variants, what belongs to them is put together by itself
    let (many, one) = ([b, m, t].iter().any(|a| !a.setups.is_empty()), [m, t].iter().any(|a| a.setups.is_empty()));
    let ready = |a: &Assembly| if many { team::settled(a) } else { a.clone() };
    let (b0, mut m0, mut t0) = (ready(b), ready(m), ready(t));
    let lent = team::lend(&b0, &mut m0, &mut t0);
    let (b, m, t) = (&b0, &m0, &t0);
    let read = |a: &Assembly| Rows::read(&a.mech.to_text(), &JOINTS);
    let (mut x, y, z) = (read(b), read(m), read(t));
    let mut apart = team::apart(b, m, t);
    apart.extend(crate::gears::apart(b, m, t));
    let mut to = align_rows(&x, &y, &z, &JOINTS, &apart);
    let copies = team::align_copies(b, m, t, &mut to);
    let mut z = renumbered(&z, &JOINTS, &to);
    let mut t = t.clone();
    renumber_assembly(&mut t, &to);
    for (c, n) in copies {
        let k = (JOINTS.letters.find(c).unwrap_or(0), n);
        if let Some(l) = y.of.get(&k) { z.of.insert(k, l.clone()); }
        match c { 'c' => { if let Some(v) = m.comps.get(&n) { t.comps.insert(n, v.clone()); } } 'j' => { if let Some(v) = m.grips.get(&n) { t.grips.insert(n, v.clone()); } } _ => { if let Some(v) = m.drives.get(&n) { t.drives.insert(n, v.clone()); } } }
    }
    team::free_manys(b, m, &mut t);
    team::free_loads(&b.trial, &m.trial, &mut t.trial);
    team::free_stacks(&b.stacks, &m.stacks, &mut t.stacks);
    let full = (b.clone(), m.clone(), t.clone());
    let (mut b, mut m) = (b.clone(), m.clone());
    if many { for a in [&mut b, &mut m, &mut t] { team::bare(a); } }
    let (b, m) = (&b, &m);
    crate::gears::free(b, m, &mut t);
    crate::duties::free(b, m, &mut t);
    // new cables of both with one number
    let mut next = m.cables.keys().chain(t.cables.keys()).copied().max().unwrap_or(0);
    let mut cable: BTreeMap<u32, u32> = BTreeMap::new();
    for (k, c) in &t.cables { if !b.cables.contains_key(k) && m.cables.get(k).is_some_and(|n| n != c) { next += 1; cable.insert(*k, next); } }
    t.cables = std::mem::take(&mut t.cables).into_iter().map(|(k, mut c)| { let f = |k: u32| cable.get(&k).copied().unwrap_or(k); for s in &mut c.stops { if let Some(t) = &mut s.tie { t.0 = f(t.0); } } (f(k), c) }).collect();
    // where something stands follows from its joints: two that were only pulled about do not clash
    let still = |k: &(usize, u32), l: &str| -> Pieces { pieces(l, &JOINTS).into_iter().filter(|p| !(k.0 == 1 && p.0.starts_with("now"))).collect() };
    // a joint that the other one took out holds nothing any more
    let held = |q: &app_joint::Joint| q.on && !(b.mech.joint(q.id) == Some(q) && t.mech.joint(q.id).is_none());
    let tied: BTreeSet<u32> = m.mech.joints().iter().filter(|q| held(q)).flat_map(|q| [q.a.on.number(), q.b.on.number()]).collect();
    // what holds a copy to its original says nothing of where the original is
    let (copies, holds): (BTreeSet<u32>, BTreeSet<u32>) = (t.manys.iter().flat_map(|m| m.copies().map(|c| c.1.number())).collect(), t.manys.iter().flat_map(|m| &m.made).flat_map(|k| k.holds.values().copied()).collect());
    let tied_t: BTreeSet<u32> = t.mech.joints().iter().filter(|q| q.on && !holds.contains(&q.id.number())).flat_map(|q| [q.a.on.number(), q.b.on.number()]).collect();
    // where the wheels of a set stand that only the other one changed follows from its numbers
    let laid = crate::gears::laid(b, m, &t);
    for (k, l) in &y.of {
        let (Some(o), Some(n)) = (x.of.get(k).cloned(), z.of.get(k).cloned()) else { continue };
        if k.0 == 1 && o != n && o != *l {
            let now = |l: &str| pieces(l, &JOINTS).into_iter().filter(|p| p.0.starts_with("now")).map(|p| p.1).collect::<Vec<_>>();
            let bare = |v: &[String]| v.iter().map(|s| tokens(s).into_iter().skip(2).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
            let (p, q, r) = (now(&o), now(l), now(&n));
            if p.len() == q.len() && q.len() == r.len() {
                // only the values: the limits of each are kept
                let with = |line: &str, v: &[String]| { let mut w = still(k, line); let at = w.iter().position(|p| p.0 == "off").unwrap_or(w.len()); for (i, s) in v.iter().enumerate() { let mut t: Vec<&str> = tokens(s); let mine = tokens(&q[i]); t[1] = mine[1]; w.insert(at + i, (String::new(), t.join(" "))); } w.into_iter().map(|p| p.1).collect::<Vec<_>>().join(" ") };
                let _ = bare;
                x.of.insert(*k, with(&o, &p));
                z.of.insert(*k, with(&n, &r));
            }
        }
        if k.0 == 0 && tied.contains(&k.1) && !laid.contains(&k.1) {
            let at = |l: &str| pieces(l, &JOINTS).into_iter().find(|p| p.0 == "at").map(|p| p.1);
            let mine = at(l);
            if !tied_t.contains(&k.1) && !copies.contains(&k.1) && at(&n) != at(&o) && at(&n) != mine { j.put(At::Comp(k.1), say!("{}, place", quoted(l).map_or_else(|| say!("Something"), |n| cited(&n))), say!("held by a joint"), say!("moved"), Has::Mine); }
            let set = |line: &str| { let mut w: Pieces = pieces(line, &JOINTS); w.retain(|p| p.0 != "at"); if let Some(a) = &mine { let i = w.iter().position(|p| matches!(&*p.0, "ground" | "flexible" | "hollow")).unwrap_or(w.len()); w.insert(i, ("at".into(), a.clone())); } w.into_iter().map(|p| p.1).collect::<Vec<_>>().join(" ") };
            x.of.insert(*k, set(&o));
            z.of.insert(*k, set(&n));
        }
    }
    let (text, hits) = three(&x, &y, &z, &JOINTS, j.theirs());
    let mut out = m.clone();
    let name = |c: char, n: u32| { let k = (JOINTS.letters.find(c).unwrap_or(0), n); y.of.get(&k).or_else(|| z.of.get(&k)).and_then(|l| quoted(l)).map_or_else(|| say!("Something"), |n| cited(&n)) };
    match app_joint::Assembly::from_text(&text) {
        Ok(a) => out.mech = a,
        Err(why) => { j.tell(At::Item, say!("The joints of {} do not fit together ({})", cited(&m.name), why.why), say!("kept"), say!("left out")); if j.theirs() { out.mech = t.mech.clone(); } }
    }
    let made: BTreeSet<(char, u32)> = team::made_of(m).into_iter().chain(team::made_of(&t)).collect();
    for h in hits {
        let Some((c, n)) = h.thing else { j.tell(At::Item, say!("Which component is open"), say!("one"), say!("another one")); continue };
        // where copies are is said at their pattern
        if !h.needed && made.contains(&(c, n)) && (c != 'c' || h.what == "at") { continue; }
        let at = match c { 'c' => At::Comp(n), 'j' => At::Joint(n), _ => At::Link(n) };
        let of = name(c, n);
        let what = match h.what.split(' ').next().unwrap_or("") { "" => of, "at" => say!("{of}, place"), "in" => say!("{of}, what holds it"), "on" => say!("{of}, where it sits"), "offset" => say!("{of}, distance"), "start" => say!("{of}, angle at the start"), "now" => say!("{of}, limits"), "ground" => say!("{of}, fixed or not"), "off" => say!("{of}, on or off"), "flip" => say!("{of}, turned around"), _ => say!("{of}, how it behaves") };
        let text = |l: &Option<String>| l.as_ref().map_or_else(|| if h.what.is_empty() { say!("taken out") } else { say!("no") }, |l| match &*h.what { "offset" | "start" => Said::measure(tokens(l).get(1).unwrap_or(&"").to_string()), "ground" | "off" | "flip" => say!("yes"), _ => quoted(l).map_or_else(|| say!("changed"), |n| cited(&n)) });
        if h.needed { j.put(at, name(c, n), if h.mine.is_some() { say!("needed") } else { say!("taken out") }, if h.theirs.is_some() { say!("needed") } else { say!("taken out") }, Has::Kept); } else { j.tell(at, what, text(&h.mine), text(&h.theirs)); }
    }
    out.name = j.pick(At::Item, &say!("Name of the assembly"), &b.name, &m.name, &t.name, |n| cited(n));
    macro_rules! map { ($f:ident, $at:ident, $c:literal) => { { let keys: BTreeSet<u32> = b.$f.keys().chain(m.$f.keys()).chain(t.$f.keys()).copied().collect(); let mut all = BTreeMap::new(); for k in keys { if let Some(v) = j.record(At::$at(k), &name($c, k), b.$f.get(&k), m.$f.get(&k), t.$f.get(&k), None) { all.insert(k, v); } } out.$f = all; } } }
    map!(comps, Comp, 'c');
    map!(drives, Link, 'l');
    let keys: BTreeSet<u32> = b.grips.keys().chain(m.grips.keys()).chain(t.grips.keys()).copied().collect();
    out.grips = keys.into_iter().filter_map(|k| Some((k, j.pick(At::Joint(k), &say!("{}, what it takes hold of", name('j', k)), &b.grips.get(&k), &m.grips.get(&k), &t.grips.get(&k), |g| if g.is_some() { say!("changed") } else { say!("taken out") }).cloned()?))).collect();
    // what came back has what it had
    for c in out.mech.components() { let k = c.id.number(); if !out.comps.contains_key(&k) && let Some(v) = m.comps.get(&k).or_else(|| t.comps.get(&k)) { out.comps.insert(k, v.clone()); } }
    for q in out.mech.joints() { let k = q.id.number(); if !out.grips.contains_key(&k) && let Some(v) = m.grips.get(&k).or_else(|| t.grips.get(&k)) { out.grips.insert(k, v.clone()); } }
    let keys: BTreeSet<u32> = b.cables.keys().chain(m.cables.keys()).chain(t.cables.keys()).copied().collect();
    out.cables = keys.into_iter().filter_map(|k| { let n = m.cables.get(&k).or_else(|| t.cables.get(&k)).map_or_else(Said::default, |c| cited(&c.name)); Some((k, j.record(At::Cable(k), &n, b.cables.get(&k), m.cables.get(&k), t.cables.get(&k), None)?)) }).collect();
    out.gears = crate::gears::merged(b, m, &t, j);
    out.duties = crate::duties::merged(b, m, &t, &out.mech, j);
    out.poses = by_name(&b.poses, &m.poses, &t.poses, |p| p.name.clone(), |id, x, y, z| j.record(At::Pose(id.into()), &say!("Position {}", cited(id)), x, y, z, None));
    out.meant = m.meant.iter().chain(&t.meant).copied().filter(|p| if b.meant.contains(p) { m.meant.contains(p) && t.meant.contains(p) } else { true }).collect();
    if let Some(v) = j.record(At::Runs, &say!("Motors and programs"), Some(&b.runs), Some(&m.runs), Some(&t.runs), None) { out.runs = v; }
    out.robot = team::merged_robot(b, m, &t, j);
    if let Some(v) = j.record(At::Trial, &say!("Strength and heat"), Some(&b.trial), Some(&m.trial), Some(&t.trial), None) { out.trial = v; }
    if let Some(v) = j.record(At::Stacks, &say!("Tolerance stack-ups"), Some(&b.stacks), Some(&m.stacks), Some(&t.stacks), None) { out.stacks = v; }
    if let Some(v) = j.record(At::HowTo, &say!("Building instructions"), Some(&b.howto), Some(&m.howto), Some(&t.howto), None) { out.howto = v; }
    if let Some(v) = j.record(At::Picture, &say!("Picture"), Some(&b.pic), Some(&m.pic), Some(&t.pic), None) { out.pic = v; }
    out.remarks = crate::team::merged_notes(&b.remarks, &m.remarks, &t.remarks, j);
    out.sheets = sheets(&b.sheets, &m.sheets, &t.sheets, j);
    if many { team::merged_setups(&full.0, &full.1, &full.2, one, &mut out, j); }
    team::merged_manys(b, m, &t, &mut out, j);
    team::give_back(&mut out, &lent);
    let notes = team::keyed(&out.remarks);
    let full = out.clone();
    out.sweep();
    team::tell_swept(b, m, &full, &out, &name, j);
    if out.follow() || !laid.is_empty() { out.mech.solve(); }
    // a new note on a component that the other one took out
    for (k, r) in notes {
        if b.remarks.contains(&r) || out.remarks.contains(&r) { continue; }
        let mine = m.remarks.contains(&r);
        let (there, gone) = (say!("new"), say!("its component is taken out"));
        j.put(At::Note(k), say!("Note {}", cited(&r.words)), if mine { there.clone() } else { gone.clone() }, if mine { gone } else { there }, if mine { Has::Theirs } else { Has::Mine });
    }
    if many { out.keep_setup(); }
    out
}

fn renumber_assembly(a: &mut Assembly, to: &BTreeMap<(char, u32), u32>) {
    if to.iter().all(|((_, a), b)| a == b) { return; }
    let g = |c: char, n: u32| to.get(&(c, n)).copied().unwrap_or(n);
    let (c, q, l) = (|n| g('c', n), |n| g('j', n), |n| g('l', n));
    let text: String = { let r = renumbered(&Rows::read(&a.mech.to_text(), &JOINTS), &JOINTS, to); three(&r, &r, &r, &JOINTS, false).0 };
    if let Ok(n) = app_joint::Assembly::from_text(&text) { a.mech = n; }
    a.comps = std::mem::take(&mut a.comps).into_iter().map(|(k, v)| (c(k), v)).collect();
    a.grips = std::mem::take(&mut a.grips).into_iter().map(|(k, v)| (q(k), v)).collect();
    a.drives = std::mem::take(&mut a.drives).into_iter().map(|(k, v)| (l(k), app_doc::assembly::Drive { a: c(v.a), b: c(v.b), ..v })).collect();
    for p in &mut a.poses { p.at = std::mem::take(&mut p.at).into_iter().map(|((k, i), v)| ((q(k), i), v)).collect(); }
    a.meant = std::mem::take(&mut a.meant).into_iter().map(|(x, y)| { let (x, y) = (c(x), c(y)); (x.min(y), x.max(y)) }).collect();
    for x in &mut a.runs.leads { x.joint.0 = q(x.joint.0); }
    for x in &mut a.runs.feels { x.joint.0 = q(x.joint.0); }
    for x in &mut a.runs.loose { *x = c(*x); }
    for s in a.howto.built.iter_mut().flat_map(|b| &mut b.steps) { for p in &mut s.puts { if let app_doc::howto::Goes::One(u) = p { u.0 = c(u.0); } } }
    for s in a.cables.values_mut().flat_map(|k| &mut k.stops) { s.on = c(s.on); }
    crate::gears::renumber(a, &c, &q, &l);
    crate::duties::renumber(a, &c);
    crate::team::renumber(a, &c, &q, &l);
    for s in &mut a.pic.reel.scenes { for d in &mut s.drives { d.joint = q(d.joint); } for m in &mut s.moves { m.body.step = c(m.body.step); } for h in &mut s.hide { h.step = c(h.step); } }
}
