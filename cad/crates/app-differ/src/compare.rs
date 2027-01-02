//! What differs between two versions of a project, thing by thing.
use crate::node::{leaves, same, strayed};
use crate::rows::{JOINTS, Pieces, Rows, SHEET, pieces, tokens, unquote};
use crate::words::{body_name, cited, cited_if, face_name, joint, quoted, said, size, steps, turned};
use app_doc::names::{Body, Face};
use app_doc::steps::Kind as Unit;
use app_doc::sums::{number, plain};
use app_doc::tree::Save;
use app_doc::{Assembly, Part, Project, What};
use ecad_say::{Said, say};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What a change is about, in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind { Part, Size, Step, Body, Color, Variant, Shape, Component, Many, Joint, Gear, Duty, Cable, Pose, Drawing, Trial, Print, Mill, Metal, Cloth, Runs, HowTo, Stack, Note, Picture }
impl Kind {
    pub const ALL: [Kind; 25] = [Kind::Part, Kind::Size, Kind::Step, Kind::Body, Kind::Color, Kind::Variant, Kind::Shape, Kind::Component, Kind::Many, Kind::Joint, Kind::Gear, Kind::Duty, Kind::Cable, Kind::Pose, Kind::Drawing, Kind::Trial, Kind::Print, Kind::Mill, Kind::Metal, Kind::Cloth, Kind::Runs, Kind::HowTo, Kind::Stack, Kind::Note, Kind::Picture];
    /// The heading above changes of this kind.
    pub fn name(self) -> Said {
        match self {
            Kind::Part => say!("Parts"), Kind::Shape => say!("Shape"), Kind::Size => say!("Parameters"), Kind::Step => say!("Steps"), Kind::Body => say!("Bodies"), Kind::Color => say!("Colours"), Kind::Variant => say!("Variants"), Kind::Component => say!("Components"), Kind::Joint => say!("Joints"), Kind::Gear => say!("Gears and belts"), Kind::Duty => say!("Machine parts that hold"),
            Kind::Cable => say!("Cables and pipes"), Kind::Pose => say!("Positions"), Kind::Drawing => say!("Drawings"), Kind::Trial => say!("Strength and heat"), Kind::Print => say!("3D printing"), Kind::Mill => say!("Milling"), Kind::Metal => say!("Sheet metal"), Kind::Cloth => say!("Flat patterns"), Kind::Runs => say!("Motors and programs"), Kind::HowTo => say!("Building instructions"), Kind::Many => say!("Patterns"), Kind::Stack => say!("Tolerance stack-ups"), Kind::Note => say!("Notes"), Kind::Picture => say!("Pictures"),
        }
    }
    /// One of them and several.
    fn words(self, n: usize) -> Said {
        match self {
            Kind::Part => say!("{n} part|{n} parts"), Kind::Shape => say!("{n} place in the shape|{n} places in the shape"), Kind::Size => say!("{n} parameter|{n} parameters"), Kind::Step => say!("{n} step|{n} steps"), Kind::Body => say!("{n} body|{n} bodies"), Kind::Color => say!("{n} colour|{n} colours"), Kind::Variant => say!("{n} variant|{n} variants"), Kind::Component => say!("{n} component|{n} components"),
            Kind::Joint => say!("{n} joint|{n} joints"), Kind::Gear => say!("{n} gear or belt|{n} gears or belts"), Kind::Duty => say!("{n} question to a machine part|{n} questions to machine parts"), Kind::Cable => say!("{n} cable or pipe|{n} cables or pipes"), Kind::Pose => say!("{n} position|{n} positions"), Kind::Drawing => say!("{n} drawing|{n} drawings"), Kind::Trial => say!("{n} question of strength or heat|{n} questions of strength or heat"),
            Kind::Print => say!("{n} setting for printing|{n} settings for printing"), Kind::Mill => say!("{n} setting for milling|{n} settings for milling"), Kind::Metal => say!("{n} bend table or order of bends|{n} bend tables or orders of bends"), Kind::Cloth => say!("{n} flat pattern|{n} flat patterns"), Kind::Runs => say!("{n} motor or program|{n} motors or programs"), Kind::HowTo => say!("{n} building instruction|{n} building instructions"), Kind::Many => say!("{n} pattern|{n} patterns"), Kind::Stack => say!("{n} change of tolerance stack-ups|{n} changes of tolerance stack-ups"), Kind::Note => say!("{n} note|{n} notes"), Kind::Picture => say!("{n} picture|{n} pictures"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Did { Added, Removed, Changed }

/// The thing that changed. In a part or an assembly with the number before it.
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Project, Item, Material, Param(String), Step(u32), Body(Body), Face(Face), Variant(String), /** Which of the variants shows. */ Shown, Sheet(usize),
    Trial, Print, Mill, /** A bend table, by its key. */ Chart(String), /** The order of the bends and the upper tool. */ Brake, /** How faces are laid flat for fabric and leather. */ Cloth, Picture, Comp(u32), Joint(u32), Link(u32), /** A set of gears that is calculated as a whole. */ Gears(u32), /** What a machine part has to do. */ Duty(u32), Cable(u32), Pose(String), Meant, Runs, HowTo, /** What simulators of robots know. */ Robot, /** Tolerance stack-ups. */ Stacks,
    /** A variant of an assembly. */ Setup(u32), /** A pattern of components. */ Many(u32), /** A note, by its place. */ Note(String),
    /** A place in the shape: of the version before or after, and which of its faces. */ Spot(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: Kind, pub did: Did,
    /// The part or the assembly, and what it is called.
    pub item: u32, pub of: String,
    pub at: At,
    pub name: Said,
    /// What is different, in words.
    pub words: Said,
    /// It changes nothing of what is made: places of labels, the camera of a picture.
    pub only_looks: bool,
}

/// Both in the same words: "3 steps, 1 parameter".
pub fn summary(all: &[Change]) -> Said {
    let mut n: BTreeMap<Kind, usize> = BTreeMap::new();
    for c in all.iter().filter(|c| !c.only_looks) { *n.entry(c.kind).or_default() += 1; }
    if n.is_empty() { return say!("No difference"); }
    Said::join(n.into_iter().map(|(k, n)| k.words(n)), ", ")
}

pub(crate) struct List { pub(crate) all: Vec<Change>, item: u32, of: String }
impl List {
    pub(crate) fn put(&mut self, kind: Kind, did: Did, at: At, name: impl Into<Said>, words: Vec<Said>, only_looks: bool) {
        let name = name.into();
        // a name that somebody gave is the same in every language
        let name = if name.is_plain() { Said::name(String::from(name)) } else { name };
        self.all.push(Change { kind, did, item: self.item, of: self.of.clone(), at, name, words: Said::join(words, ", "), only_looks });
    }
}

/// Everything that differs between two versions, in the order of the list.
pub fn compare(old: &Project, new: &Project) -> Vec<Change> {
    let mut l = List { all: vec![], item: 0, of: String::new() };
    if old.name != new.name { l.put(Kind::Part, Did::Changed, At::Project, new.name.clone(), vec![turned(say!("Name of the project"), &cited(&old.name), &cited(&new.name))], false); }
    for a in &old.items {
        (l.item, l.of) = (a.id, a.name().into());
        match (&a.what, new.item(a.id).map(|b| &b.what)) {
            (What::Part(p), Some(What::Part(q))) => { l.of = q.name.clone(); if p != q { part(p, q, &mut l); } }
            (What::Assembly(p), Some(What::Assembly(q))) => { l.of = q.name.clone(); assembly(p, q, old, new, &mut l); }
            (_, None) => l.put(Kind::Part, Did::Removed, At::Item, a.name().to_string(), vec![], false),
            _ => { l.put(Kind::Part, Did::Removed, At::Item, a.name().to_string(), vec![], false); if let Some(b) = new.item(a.id) { l.put(Kind::Part, Did::Added, At::Item, b.name().to_string(), vec![], false); } }
        }
    }
    for b in new.items.iter().filter(|b| old.item(b.id).is_none()) {
        (l.item, l.of) = (b.id, b.name().into());
        let words = match &b.what { What::Part(p) => say!("{n} step|{n} steps", n = p.steps.len()), What::Assembly(a) => say!("{n} component|{n} components", n = a.comps.len()) };
        l.put(Kind::Part, Did::Added, At::Item, b.name().to_string(), vec![words], false);
    }
    l.all.sort_by_key(|c| (c.only_looks, c.kind, c.item));
    l.all
}

/// Parameters, and sizes of sketches with a name, that are called something else now.
pub(crate) fn renames(a: &Part, b: &Part) -> Vec<(String, String)> {
    let has = |p: &Part, n: &str| p.params.iter().any(|q| q.id == n);
    let (gone, came): (Vec<_>, Vec<_>) = (a.params.iter().enumerate().filter(|(_, q)| !has(b, &q.id)).collect(), b.params.iter().enumerate().filter(|(_, q)| !has(a, &q.id)).collect());
    let mut out: Vec<(String, String)> = vec![];
    for (i, g) in gone {
        let fits = |k: usize, c: &app_doc::Param| {
            if out.iter().any(|o| o.1 == c.id) { return 0; }
            let mut t = a.clone();
            if t.rename_param(&g.id, &c.id).is_err() { return 0; }
            // where it was used, the new name stands now
            let users = a.users_of(&g.id);
            let now = users.iter().filter(|u| t.step(**u).is_some_and(|s| b.step(**u).is_some_and(|r| s.does == r.does || r.sum_names().contains(&c.id)))).count();
            let alike = t.params[i].v == c.v && t.params[i].note == c.note;
            if !users.is_empty() && now == 0 { 0 } else { 4 * usize::from(now > 0) + 2 * usize::from(alike) + usize::from(i == k) }
        };
        if let Some((n, c)) = came.iter().map(|(k, c)| (fits(*k, c), *c)).max_by_key(|x| x.0) && n >= 3 { out.push((g.id.clone(), c.id.clone())); }
    }
    for s in &a.steps {
        let (Some(k), Some(q)) = (s.sketch(), b.step(s.id).and_then(|s| s.sketch())) else { continue };
        for c in k.constraints() { if let (Some(x), Some(Some(y))) = (&c.name, q.constraint(c.id).filter(|q| q.kind == c.kind).map(|c| c.name.clone())) && *x != y && a.named(&y).is_none() && b.named(x).is_none() && !out.iter().any(|o| o.0 == *x || o.1 == y) { out.push((x.clone(), y)); } }
    }
    out
}

/// With the names of the other version, so that what uses them does not seem to have changed.
pub(crate) fn with_names(p: &Part, renamed: &[(String, String)]) -> Part { let mut p = p.clone(); for (a, b) in renamed { p.rename_param(a, b).ok(); } p }

/// Shows the variant that the other one shows, if it has it: its numbers stand in the parameters then.
pub(crate) fn shown_as(p: &mut Part, like: &Part) {
    let want = like.variant.and_then(|i| like.variants.get(i)).map(|v| &v.name);
    if let Some(i) = want.and_then(|w| p.variants.iter().position(|v| v.name == *w)) && p.variant != Some(i) { p.set_variant(i); }
}

/// The steps that do not stand where they stood before, seen from the others: the fewest that explain it.
pub(crate) fn out_of_order(a: &[u32], b: &[u32]) -> BTreeSet<u32> {
    let at: Vec<(u32, usize)> = b.iter().filter_map(|id| Some((*id, a.iter().position(|x| x == id)?))).collect();
    let (mut best, mut from) = (vec![1usize; at.len()], vec![usize::MAX; at.len()]);
    for i in 0..at.len() { for k in 0..i { if at[k].1 < at[i].1 && best[k] + 1 > best[i] { (best[i], from[i]) = (best[k] + 1, k); } } }
    let mut stays = BTreeSet::new();
    let mut i = (0..at.len()).max_by_key(|i| best[*i]).unwrap_or(usize::MAX);
    while let Some(x) = at.get(i) { stays.insert(x.0); i = from[i]; }
    at.iter().map(|x| x.0).filter(|id| !stays.contains(id)).collect()
}

fn kind_of(s: &app_doc::Step) -> std::mem::Discriminant<app_doc::Does> { std::mem::discriminant(&s.does) }
/// The same step in both versions.
pub(crate) fn is_same_step(a: &app_doc::Step, b: &app_doc::Step) -> bool { a.id == b.id && kind_of(a) == kind_of(b) }

fn part(a: &Part, b: &Part, l: &mut List) {
    let before = l.all.len();
    let was = a;
    let renamed = renames(a, b);
    let mut a = with_names(a, &renamed);
    if a.name != b.name { l.put(Kind::Part, Did::Changed, At::Item, b.name.clone(), vec![turned(say!("Name"), &cited(&a.name), &cited(&b.name))], false); }
    if a.material != b.material { let n = |m: &str| { let q = app_doc::materials::material(m); if q.id == m { Said::known(q.name) } else { Said::name(m.to_string()) } }; l.put(Kind::Part, Did::Changed, At::Material, b.name.clone(), vec![turned(say!("Material"), &n(&a.material), &n(&b.material))], false); }
    let name = |p: &Part| p.variant.and_then(|i| p.variants.get(i)).map_or_else(Said::default, |v| cited(&v.name));
    if !a.variants.is_empty() && !b.variants.is_empty() && name(&a) != name(b) { l.put(Kind::Variant, Did::Changed, At::Shown, b.name.clone(), vec![turned(say!("Shown"), &name(&a), &name(b))], true); shown_as(&mut a, b); }
    let a = &a;

    for q in &b.params {
        let name = renamed.iter().find(|r| r.1 == q.id).map(|r| &r.0);
        let Some(o) = a.params.iter().find(|p| p.id == q.id) else { l.put(Kind::Size, Did::Added, At::Param(q.id.clone()), q.id.clone(), vec![Said::name(q.v.0.clone())], false); continue };
        let mut w = vec![];
        if let Some(n) = name { w.push(say!("Was called {n}")); }
        // what differs between the variants stands there
        let rows = a.differs(&q.id) && b.differs(&q.id) && a.variant.is_some() && b.variant.is_some();
        if !rows && o.v != q.v && !(plain(&o.v.0) && plain(&q.v.0) && o.v.0.trim().parse::<f64>() == q.v.0.trim().parse::<f64>()) { w.push(turned(say!("Value"), &Said::name(o.v.0.clone()), &Said::name(q.v.0.clone()))); }
        if o.note != q.note { w.push(turned(say!("Note"), &cited_if(&o.note), &cited_if(&q.note))); }
        if !w.is_empty() { l.put(Kind::Size, Did::Changed, At::Param(q.id.clone()), q.id.clone(), w, false); }
    }
    for q in a.params.iter().filter(|q| !b.params.iter().any(|p| p.id == q.id)) { l.put(Kind::Size, Did::Removed, At::Param(q.id.clone()), q.id.clone(), vec![Said::name(q.v.0.clone())], false); }
    {
        let ids = |p: &Part| p.params.iter().map(|q| q.id.clone()).filter(|i| a.params.iter().any(|q| q.id == *i) && b.params.iter().any(|q| q.id == *i)).collect::<Vec<_>>();
        if ids(a) != ids(b) { l.put(Kind::Size, Did::Changed, At::Item, b.name.clone(), vec![say!("Parameters stand in another order")], true); }
    }

    for v in &b.variants {
        let Some(o) = a.variants.iter().find(|o| o.name == v.name) else { l.put(Kind::Variant, Did::Added, At::Variant(v.name.clone()), v.name.clone(), vec![], false); continue };
        let mut w = vec![];
        for (k, n) in &v.v { match o.v.get(k) { Some(m) if m == n => {} Some(m) => w.push(turned(Said::name(k.clone()), &Said::name(m.0.clone()), &Said::name(n.0.clone()))), None => w.push(turned(Said::name(k.clone()), &Said::default(), &Said::name(n.0.clone()))) } }
        for (k, n) in &o.v { if !v.v.contains_key(k) { w.push(turned(Said::name(k.clone()), &Said::name(n.0.clone()), &Said::default())); } }
        for s in o.off.keys().chain(v.off.keys()).collect::<BTreeSet<_>>() {
            let is = |p: &Part, v: &app_doc::Variant| v.off.get(s).copied().or_else(|| p.step(*s).map(|s| s.off)).unwrap_or(false);
            let (x, y) = (is(a, o), is(b, v));
            let name = || b.step(*s).or_else(|| a.step(*s)).map_or_else(|| say!("a step that is gone"), |s| cited(&s.name));
            if x != y { w.push(if y { say!("{} is off", name()) } else { say!("{} is on", name()) }); }
        }
        let of = |p: &Part, v: &app_doc::Variant| if v.material.is_empty() { p.material.clone() } else { v.material.clone() };
        if !(o.material.is_empty() && v.material.is_empty()) && of(a, o) != of(b, v) { let n = |m: String| { let q = app_doc::materials::material(&m); if q.id == m { Said::known(q.name) } else { Said::name(m) } }; w.push(turned(say!("Material"), &n(of(a, o)), &n(of(b, v)))); }
        if !w.is_empty() { l.put(Kind::Variant, Did::Changed, At::Variant(v.name.clone()), v.name.clone(), w, false); }
    }
    for v in a.variants.iter().filter(|v| !b.variants.iter().any(|o| o.name == v.name)) { l.put(Kind::Variant, Did::Removed, At::Variant(v.name.clone()), v.name.clone(), vec![], false); }

    let found = |p: &Part, s: &app_doc::Step| p.step(s.id).filter(|o| is_same_step(o, s)).cloned();
    let ids = |p: &Part, q: &Part| p.steps.iter().filter(|s| found(q, s).is_some()).map(|s| s.id).collect::<Vec<_>>();
    let moved = out_of_order(&ids(a, b), &ids(b, a));
    let mut strays = vec![];
    for (i, s) in b.steps.iter().enumerate() {
        let Some(o) = found(a, s) else { l.put(Kind::Step, Did::Added, At::Step(s.id), s.name.clone(), if s.name.starts_with(s.usual_name()) { vec![] } else { vec![Said::known(s.usual_name())] }, false); continue };
        if Arc::ptr_eq(&o, s) && !moved.contains(&s.id) { continue; }
        let (mut w, only) = steps(&o, s, a, b);
        if moved.contains(&s.id) { w.push(i.checked_sub(1).map_or_else(|| say!("Comes first now"), |i| say!("Comes after {} now", cited(&b.steps[i].name)))); }
        if !w.is_empty() { l.put(Kind::Step, Did::Changed, At::Step(s.id), s.name.clone(), w, false); } else if only { strays.push(s); }
    }
    for s in a.steps.iter().filter(|s| found(b, s).is_none()) { l.put(Kind::Step, Did::Removed, At::Step(s.id), s.name.clone(), vec![], false); }
    // an edge between the same two faces: the numbers before it may have moved it, and if they did not, somebody took another one
    let caused = |s: &app_doc::Step, l: &List| {
        let (mut up, mut left) = (BTreeSet::new(), vec![s.id]);
        while let Some(i) = left.pop() { if let Some(s) = b.step(i) { for u in s.uses() { if up.insert(u) { left.push(u); } } } }
        l.all[before..].iter().any(|c| match &c.at { At::Param(_) | At::Variant(_) | At::Shown => true, At::Step(i) => up.contains(i), _ => false })
    };
    for s in strays {
        let edge = a.step(s.id).is_some_and(|o| strayed(&o.does.whole(), &s.does.whole()));
        let only = !edge || caused(s, l);
        l.put(Kind::Step, Did::Changed, At::Step(s.id), s.name.clone(), vec![if !edge { say!("Labels stand elsewhere") } else if only { say!("Its edges moved along") } else { say!("Another edge between the same faces") }], only);
    }
    if a.now.min(a.steps.len()) != b.now.min(b.steps.len()) && (a.now < a.steps.len() || b.now < b.steps.len()) {
        let n = |p: &Part| if p.now >= p.steps.len() { say!("the end") } else { p.now.checked_sub(1).map_or_else(|| say!("the beginning"), |i| cited(&p.steps[i].name)) };
        l.put(Kind::Step, Did::Changed, At::Item, b.name.clone(), vec![turned(say!("Shown up to"), &n(a), &n(b))], true);
    }

    // how something new looks, or something that is gone, goes without saying
    let both = |id: u32| a.step(id).is_some() && b.step(id).is_some();
    let bodies: BTreeSet<Body> = a.bodies.keys().chain(b.bodies.keys()).copied().filter(|k| both(k.step)).collect();
    for k in bodies {
        let (x, y) = (a.look(k), b.look(k));
        let mut w = vec![];
        if x.name != y.name { w.push(turned(say!("Name"), &cited_if(&x.name), &cited_if(&y.name))); }
        let mat = |p: &Part, l: &app_doc::BodyLook| app_doc::materials::material(if l.material.is_empty() { &p.material } else { &l.material }).name;
        if x.material != y.material { let (m, n) = (mat(a, &x), mat(b, &y)); w.push(if m == n { say!("Material goes by the part or no longer does") } else { turned(say!("Material"), &Said::known(m), &Said::known(n)) }); }
        if x.grain != y.grain { use app_doc::wood::Grain; let g = |g: &Grain| match g { Grain::Auto => say!("Auto"), Grain::Long => say!("Along"), Grain::Wide => say!("Across"), Grain::None => say!("Any way") }; w.push(turned(say!("Grain"), &g(&x.grain), &g(&y.grain))); }
        if x.hide != y.hide { w.push(if y.hide { say!("Hidden") } else { say!("Shown") }); }
        let only = w.iter().all(|w| w == "Hidden" || w == "Shown") && x.wear() == y.wear();
        if x.wear() != y.wear() { w.push(turned(say!("Colour"), &worn(x.wear()), &worn(y.wear()))); }
        if !w.is_empty() { l.put(Kind::Body, Did::Changed, At::Body(k), body_name(b, k), w, only); }
    }
    let faces: BTreeSet<Face> = a.faces.keys().chain(b.faces.keys()).copied().filter(|k| both(k.step)).collect();
    for k in faces { let (x, y) = (a.faces.get(&k).copied(), b.faces.get(&k).copied()); if x != y { l.put(Kind::Color, match (x, y) { (None, _) => Did::Added, (_, None) => Did::Removed, _ => Did::Changed }, At::Face(k), face_name(b, &k).large(), vec![turned(say!("Colour"), &worn(x), &worn(y))], false); } }

    record(Kind::Trial, At::Trial, &a.trial, &b.trial, Some((a, b)), &["now", "last"], false, l);
    record(Kind::Print, At::Print, &a.print, &b.print, Some((a, b)), &[], false, l);
    record(Kind::Mill, At::Mill, &a.mill, &b.mill, Some((a, b)), &[], false, l);
    for c in &b.charts {
        let at = At::Chart(c.key());
        match a.charts.iter().find(|o| o.key() == c.key()) { Some(o) => { record(Kind::Metal, at.clone(), o, c, None, &[], false, l); if let Some(x) = l.all.last_mut().filter(|x| x.at == at) { x.name = Said::name(c.name.clone()); } }, None => l.put(Kind::Metal, Did::Added, at, c.name.clone(), vec![say!("Bend table")], false) }
    }
    for c in a.charts.iter().filter(|c| !b.charts.iter().any(|o| o.key() == c.key())) { l.put(Kind::Metal, Did::Removed, At::Chart(c.key()), c.name.clone(), vec![say!("Bend table")], false); }
    record(Kind::Metal, At::Brake, &a.brake, &b.brake, Some((a, b)), &[], false, l);
    // `inside` is the filling of a print elsewhere
    let (n, cloth) = (l.all.len(), |i: bool| if i { say!("inside") } else { say!("outside") });
    record(Kind::Cloth, At::Cloth, &a.cloth, &b.cloth, Some((a, b)), &["inside"], false, l);
    if a.cloth.inside != b.cloth.inside {
        let w = turned(say!("Side of the faces"), &cloth(a.cloth.inside), &cloth(b.cloth.inside));
        if let Some(c) = l.all.get_mut(n) { c.words = Said::join(vec![w, c.words.clone()], ", "); } else { l.put(Kind::Cloth, Did::Changed, At::Cloth, b.name.clone(), vec![w], false); }
    }
    record(Kind::Picture, At::Picture, &a.pic, &b.pic, Some((a, b)), &[], true, l);
    crate::team::notes(&a.remarks, &b.remarks, l);
    sheets(&a.sheets, &b.sheets, l);
    // nothing may differ without a word
    if l.all.len() == before {
        let rest = |p: &Part| { let mut p = p.clone(); (p.last, p.trial.last, p.trial.now, p.now) = (0, 0, 0, 0); for v in &mut p.variants { v.no = None; v.off.clear(); v.material.clear(); } for s in &mut p.steps { if s.sketch().is_some() { let s = Arc::make_mut(s); if let Some(k) = s.sketch_mut() { *k = app_sketch::Sketch::new(); } } } p };
        if rest(was) != rest(b) { l.put(Kind::Part, Did::Changed, At::Item, b.name.clone(), vec![say!("Something that has no name")], true); }
    }
}
fn worn(w: Option<app_doc::Wear>) -> Said {
    match w { None => say!("as its material"), Some(app_doc::Wear::Paint(c)) => Said::name(app_doc::pic::hex(c)), Some(w) => { let n = w.whole(); let g = |k| crate::node::field(&n, k).and_then(|n| n.str().ok()).unwrap_or("").to_string(); if matches!(&*g("skin"), "paint" | "powder" | "matte" | "glossy" | "printed" | "clear") { Said::name(g("tint")).then(Said::known(g("skin")), " ") } else { Said::known(g("skin")) } } }
}

/// A record with its fields, as one change.
pub(crate) fn record<T: Save + PartialEq>(kind: Kind, at: At, a: &T, b: &T, of: Option<(&Part, &Part)>, skip: &[&str], only_looks: bool, l: &mut List) {
    if a == b { return; }
    let name = l.of.clone();
    let mut w: Vec<Said> = vec![];
    for x in leaves(&a.whole(), &b.whole()) { if x.path.last().is_some_and(|k| skip.contains(&&**k)) { continue; } let s = said(&x, of.map(|o| o.0), of.map(|o| o.1)); if !w.contains(&s) { w.push(s); } }
    if w.len() > 12 { let n = w.len() - 11; w.truncate(11); w.push(say!("{n} more")); }
    if !w.is_empty() { l.put(kind, Did::Changed, at, name, w, only_looks); }
}

/// Which sheet of the one is which of the other: the one with the most lines alike.
pub(crate) fn sheets_paired(a: &[Arc<app_paper::Sheet>], b: &[Arc<app_paper::Sheet>]) -> Vec<Option<usize>> {
    let lines = |s: &Arc<app_paper::Sheet>| s.to_text().lines().map(String::from).collect::<Vec<_>>();
    let (x, y): (Vec<_>, Vec<_>) = (a.iter().map(lines).collect(), b.iter().map(lines).collect());
    let like = |p: &[String], q: &[String]| { let same = p.iter().filter(|l| q.contains(l)).count(); let keys = |p: &[String]| p.iter().filter_map(|l| l.split(' ').next().map(String::from)).collect::<BTreeSet<_>>(); let (k, r) = (keys(p), keys(q)); (2 * same + k.intersection(&r).count()) as f64 / (p.len() + q.len()) as f64 };
    let mut all: Vec<(f64, usize, usize)> = (0..x.len()).flat_map(|i| (0..y.len()).map(move |k| (i, k))).map(|(i, k)| (like(&x[i], &y[k]) + if i == k { 0.05 } else { 0.0 }, i, k)).filter(|q| q.0 > 0.4).collect();
    all.sort_by(|p, q| q.0.total_cmp(&p.0));
    let (mut out, mut used) = (vec![None; a.len()], BTreeSet::new());
    for (_, i, k) in all { if out[i].is_none() && used.insert(k) { out[i] = Some(k); } }
    out
}
fn sheets(a: &[Arc<app_paper::Sheet>], b: &[Arc<app_paper::Sheet>], l: &mut List) {
    if a == b { return; }
    let name = |s: &app_paper::Sheet, i: usize| if s.title.title.is_empty() { say!("Sheet {}", (i + 1).to_string()) } else { Said::name(s.title.title.clone()) };
    let pairs = sheets_paired(a, b);
    for (k, s) in b.iter().enumerate() {
        let Some(i) = pairs.iter().position(|p| *p == Some(k)) else { l.put(Kind::Drawing, Did::Added, At::Sheet(k), name(s, k), vec![], false); continue };
        if a[i] == *s { continue; }
        let (x, y) = (Rows::read(&a[i].to_text(), &SHEET), Rows::read(&s.to_text(), &SHEET));
        let mut w = vec![];
        for kind in 0..3 {
            let of = |r: &Rows| r.of.iter().filter(|q| q.0.0 == kind).map(|q| (*q.0, q.1.clone())).collect::<BTreeMap<_, _>>();
            let (p, q) = (of(&x), of(&y));
            let n = [q.keys().filter(|k| !p.contains_key(k)).count(), p.keys().filter(|k| !q.contains_key(k)).count(), q.iter().filter(|(k, r)| p.get(k).is_some_and(|o| o != *r)).count()];
            for (i, n) in n.into_iter().enumerate().filter(|n| n.1 > 0) { w.push(match (kind, i) {
                (0, 0) => say!("{n} view more|{n} views more"), (0, 1) => say!("{n} view fewer|{n} views fewer"), (0, _) => say!("{n} view changed|{n} views changed"),
                (1, 0) => say!("{n} size or note more|{n} sizes and notes more"), (1, 1) => say!("{n} size or note fewer|{n} sizes and notes fewer"), (1, _) => say!("{n} size or note changed|{n} sizes and notes changed"),
                (_, 0) => say!("{n} table more|{n} tables more"), (_, 1) => say!("{n} table fewer|{n} tables fewer"), _ => say!("{n} table changed|{n} tables changed"),
            }); }
        }
        let head = |r: &Rows| r.plain.clone();
        for q in head(&y) { if !x.plain.contains(&q) { let t = tokens(&q); w.push(match t[0] { "title" => { let k = if t.len() > 3 { unquote(t[2]) } else { t.get(1).unwrap_or(&"").to_string() }; let old = x.plain.iter().find(|o| { let o = tokens(o); o.len() == t.len() && o[..o.len() - 1] == t[..t.len() - 1] }).and_then(|o| tokens(o).last().map(|t| unquote(t))).unwrap_or_default(); turned(Said::known(crate::words_upper(&k)), &Said::name(old), &Said::name(unquote(t.last().unwrap_or(&"")))) } "sheet" => say!("Paper or scale changed"), _ => say!("Frame and title block changed") }); } }
        if w.is_empty() && x.plain.iter().any(|q| !y.plain.contains(q)) { w.push(say!("Texts of the title block taken out")); }
        w.dedup();
        if w.is_empty() { w.push(say!("Order of the sheet changed")); }
        l.put(Kind::Drawing, Did::Changed, At::Sheet(k), name(s, k), w, false);
    }
    for (i, s) in a.iter().enumerate() { if pairs[i].is_none() { l.put(Kind::Drawing, Did::Removed, At::Sheet(i), name(s, i), vec![], false); } }
}

fn assembly(a: &Assembly, b: &Assembly, old: &Project, new: &Project, l: &mut List) {
    let before = l.all.len();
    let (was, is) = (a, b);
    let (a, b) = (&crate::team::alike(was, is).0, &crate::team::alike(was, is).1);
    if a.name != b.name { l.put(Kind::Part, Did::Changed, At::Item, b.name.clone(), vec![turned(say!("Name"), &cited(&a.name), &cited(&b.name))], false); }
    let (x, y) = (Rows::read(&a.mech.to_text(), &JOINTS), Rows::read(&b.mech.to_text(), &JOINTS));
    let comp = |r: &Rows, n: u32| r.of.get(&(0, n)).and_then(|l| quoted(l)).map_or_else(|| say!("a component that is gone"), |n| cited(&n));
    let item = |p: &Project, c: &app_doc::assembly::Comp| match c.of { app_doc::assembly::Of::Part(i) | app_doc::assembly::Of::Assembly(i) => p.item(i).map_or_else(|| say!("something that is gone"), |i| cited(i.name())), app_doc::assembly::Of::Group => say!("a group") };
    let keys: BTreeSet<(usize, u32)> = x.of.keys().chain(y.of.keys()).copied().collect();
    let tied: BTreeSet<u32> = b.mech.joints().iter().filter(|j| j.on).flat_map(|j| [j.a.on.number(), j.b.on.number()]).collect();
    let (made, made_now) = (crate::team::made_of(a), crate::team::made_of(b));
    for k in keys {
        let (kind, at) = match k.0 { 0 => (Kind::Component, At::Comp(k.1)), 1 => (Kind::Joint, At::Joint(k.1)), _ => (Kind::Gear, At::Link(k.1)) };
        // what copies do follows from their pattern, and is said there
        let id = (['c', 'j', 'l'][k.0.min(2)], k.1);
        let copy = made.contains(&id) || made_now.contains(&id);
        if copy && (k.0 > 0 || !x.of.contains_key(&k) || !y.of.contains_key(&k)) { continue; }
        let name = |r: &str| quoted(r).map_or_else(|| match k.0 { 0 => say!("Component"), 1 => say!("Joint"), _ => say!("Gear or belt") }, Said::name);
        match (x.of.get(&k), y.of.get(&k)) {
            (None, Some(r)) => { let w = match k.0 { 0 => b.comps.get(&k.1).map(|c| say!("Shows {}", item(new, c))), 1 => b.mech.joint(app_joint::JointId::new(k.1)).map(|j| say!("{kind} between {a} and {b}", kind = joint(tokens(r).get(1).unwrap_or(&"")).large(), a = comp(&y, j.a.on.number()), b = comp(&y, j.b.on.number()))), _ => None }; l.put(kind, Did::Added, at, name(r), w.into_iter().collect(), false); }
            (Some(r), None) => l.put(kind, Did::Removed, at, name(r), vec![], false),
            (Some(o), Some(r)) => {
                let (mut real, mut looks) = (vec![], vec![]);
                let (mut p, q) = (pieces(o, &JOINTS), pieces(r, &JOINTS));
                if copy { p.retain(|p| p.0 != "at"); p.extend(q.iter().filter(|q| q.0 == "at").cloned()); }
                if o != r { lines(k.0, &p, &q, &x, &y, tied.contains(&k.1), &mut real, &mut looks); }
                match k.0 {
                    0 => { let (p, q) = (a.comps.get(&k.1).cloned().unwrap_or_default(), b.comps.get(&k.1).cloned().unwrap_or_default());
                        if p != q { if p.of != q.of { real.push(turned(say!("Shows"), &item(old, &p), &item(new, &q))); } for f in leaves(&p.whole(), &q.whole()) { if f.path[0] == "of" { continue; } let s = said(&f, None, None); if f.path[0] == "hide" { looks.push(s); } else { real.push(s); } } } }
                    1 => { let (p, q) = (a.grips.get(&k.1).cloned().unwrap_or_default().whole(), b.grips.get(&k.1).cloned().unwrap_or_default().whole()); if !same(&p, &q) && !real.iter().any(|w| w.english().starts_with("Sits")) { real.push(say!("Takes hold of something else")); } }
                    _ => { let (p, q) = (a.drives.get(&k.1).cloned().unwrap_or_default(), b.drives.get(&k.1).cloned().unwrap_or_default()); if p != q && real.is_empty() { real.push(say!("Its wheels changed")); } }
                }
                if !real.is_empty() { real.extend(looks); l.put(kind, Did::Changed, at, name(r), real, false); } else if !looks.is_empty() { l.put(kind, Did::Changed, at, name(r), looks, true); }
            }
            _ => {}
        }
    }
    if x.plain != y.plain { l.put(Kind::Component, Did::Changed, At::Item, b.name.clone(), vec![say!("Another component is open for changes")], true); }
    let keys: BTreeSet<u32> = a.cables.keys().chain(b.cables.keys()).copied().collect();
    for k in keys { match (a.cables.get(&k), b.cables.get(&k)) {
        (None, Some(c)) => l.put(Kind::Cable, Did::Added, At::Cable(k), c.name.clone(), vec![], false), (Some(c), None) => l.put(Kind::Cable, Did::Removed, At::Cable(k), c.name.clone(), vec![], false),
        (Some(p), Some(q)) => { let n = l.all.len(); record(Kind::Cable, At::Cable(k), p, q, None, &[], false, l); if let Some(c) = l.all.get_mut(n) { c.name = Said::name(q.name.clone()); } } _ => {}
    } }
    crate::gears::compared(a, b, l);
    crate::duties::compared(a, b, l);
    for q in &b.poses { match a.poses.iter().find(|p| p.name == q.name) { None => l.put(Kind::Pose, Did::Added, At::Pose(q.name.clone()), q.name.clone(), vec![], false), Some(p) if p != q => { let mut w = vec![]; if p.secs != q.secs { w.push(turned(say!("Seconds"), &Said::measure(number(p.secs)), &Said::measure(number(q.secs)))); } if p.at != q.at { w.push(say!("{n} joint stands elsewhere|{n} joints stand elsewhere", n = q.at.iter().filter(|(k, v)| p.at.get(k) != Some(v)).count().max(1))); } l.put(Kind::Pose, Did::Changed, At::Pose(q.name.clone()), q.name.clone(), w, false); } _ => {} } }
    for p in a.poses.iter().filter(|p| !b.poses.iter().any(|q| q.name == p.name)) { l.put(Kind::Pose, Did::Removed, At::Pose(p.name.clone()), p.name.clone(), vec![], false); }
    { let n = |x: &Assembly| x.poses.iter().map(|p| p.name.clone()).filter(|n| a.poses.iter().any(|p| p.name == *n) && b.poses.iter().any(|p| p.name == *n)).collect::<Vec<_>>(); if n(a) != n(b) { l.put(Kind::Pose, Did::Changed, At::Item, b.name.clone(), vec![say!("Positions stand in another order")], false); } }
    if a.meant != b.meant { let (n, m) = (b.meant.difference(&a.meant).count(), a.meant.difference(&b.meant).count()); let mut w = vec![]; if n > 0 { w.push(say!("{n} pair more meant to overlap|{n} pairs more meant to overlap")); } if m > 0 { w.push(say!("{m} pair fewer meant to overlap|{m} pairs fewer meant to overlap")); } l.put(Kind::Component, Did::Changed, At::Meant, b.name.clone(), w, false); }
    record(Kind::Runs, At::Runs, &a.runs, &b.runs, None, &[], false, l);
    record(Kind::HowTo, At::HowTo, &a.howto, &b.howto, None, &[], false, l);
    crate::team::robots(a, b, l);
    record(Kind::Stack, At::Stacks, &a.stacks, &b.stacks, None, &[], false, l);
    record(Kind::Trial, At::Trial, &a.trial, &b.trial, None, &["now", "last"], false, l);
    crate::team::setups(was, is, a, b, l);
    crate::team::manys(a, b, l);
    crate::team::notes(&a.remarks, &b.remarks, l);
    record(Kind::Picture, At::Picture, &a.pic, &b.pic, None, &[], true, l);
    sheets(&a.sheets, &b.sheets, l);
    if l.all.len() == before {
        // what copies follow by, and the newest numbers, say nothing
        let rest = |a: &Assembly| { let mut a = a.clone(); a.manys.clear(); a.setups.clear(); a.grips.clear(); a.mech = app_joint::Assembly::new(); a };
        if rest(a) != rest(b) { l.put(Kind::Component, Did::Changed, At::Item, b.name.clone(), vec![say!("Something that has no name")], true); }
    }
}

/// What differs in a line of a component, a joint or a gear.
fn lines(kind: usize, p: &Pieces, q: &Pieces, x: &Rows, y: &Rows, tied: bool, real: &mut Vec<Said>, looks: &mut Vec<Said>) {
    let keys: BTreeSet<&String> = p.iter().chain(q).map(|k| &k.0).collect();
    let get = |p: &Pieces, k: &str| p.iter().find(|q| q.0 == k).map_or(String::new(), |q| q.1.clone());
    let comp = |r: &Rows, l: &str| tokens(l).get(1).and_then(|c| c[1..].parse().ok()).and_then(|n: u32| r.of.get(&(0, n))).and_then(|l| quoted(l)).map_or_else(|| say!("nothing"), |n| cited(&n));
    for k in keys {
        let (a, b) = (get(p, k), get(q, k));
        if a == b { continue; }
        let n = |l: &str| tokens(l).get(1).and_then(|v| v.parse::<f64>().ok()).map_or(String::new(), number);
        match k.split(' ').next().unwrap_or("") {
            "" => { let (s, t) = (tokens(&a), tokens(&b));
                let (m, n) = (quoted(&a).unwrap_or_default(), quoted(&b).unwrap_or_default());
                if m != n { real.push(turned(say!("Name"), &cited_if(&m), &cited_if(&n))); }
                if kind == 1 && s.get(1) != t.get(1) { real.push(turned(say!("Kind"), &joint(s.get(1).unwrap_or(&"")), &joint(t.get(1).unwrap_or(&"")))); }
                if kind == 2 { let r = |t: &[&str]| t.iter().position(|w| *w == "ratio").and_then(|i| t.get(i + 1)?.parse::<f64>().ok()).unwrap_or(1.0); if r(&s) != r(&t) { real.push(turned(say!("Ratio"), &Said::measure(number(r(&s))), &Said::measure(number(r(&t))))); } else if m == n { real.push(say!("Its wheels changed")); } } }
            "in" => real.push(turned(say!("Held by"), &comp(x, &a), &comp(y, &b))),
            // where its joints do not say where it stands, somebody put it there
            "at" => if tied { looks.push(say!("Stands elsewhere")); } else { real.push(say!("Moved")); },
            "ground" => real.push(if b.is_empty() { say!("No longer fixed") } else { say!("Fixed") }),
            "flexible" => real.push(if b.is_empty() { say!("No longer flexible") } else { say!("Flexible") }),
            "on" => real.push(if comp(x, &a) != comp(y, &b) { turned(say!("Sits on"), &comp(x, &a), &comp(y, &b)) } else { say!("Sits elsewhere on {}", comp(y, &b)) }),
            "flip" => real.push(say!("Turned around")),
            "offset" => real.push(turned(say!("Distance"), &size(&n(&a), "", Unit::Length), &size(&n(&b), "", Unit::Length))),
            "start" => real.push(turned(say!("Angle at the start"), &size(&degrees(&n(&a)), "", Unit::Angle), &size(&degrees(&n(&b)), "", Unit::Angle))),
            "pitch" => real.push(turned(say!("Pitch"), &Said::measure(n(&a)), &Said::measure(n(&b)))),
            "now" => { let (s, t) = (tokens(&a), tokens(&b)); if s.get(2..) != t.get(2..) { real.push(say!("Limits or hold changed")); } else { looks.push(say!("Stands elsewhere")); } }
            "off" => real.push(if b.is_empty() { say!("Switched on") } else { say!("Switched off") }),
            w => looks.push(Said::known(crate::words_upper(w))),
        }
    }
    real.dedup();
    looks.dedup();
}
fn degrees(v: &str) -> String { v.parse::<f64>().map_or_else(|_| v.into(), |v| number(v.to_degrees())) }
