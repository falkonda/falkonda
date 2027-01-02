//! A part: its steps in order, its parameters, and every change that can be made to it.
use ecad_say::{Said, plain, say, word};
use crate::braces;
use crate::materials::{Material, UNKNOWN};
use crate::names::{Body, Edge, Face, Side};
use crate::pic::{Coat, Pic, Wear};
use crate::cloth::Cloth;
use crate::metal::{Brake, Chart};
use crate::mill::Mill;
use crate::print::Print;
use crate::trial::Trial;
use crate::record;
use crate::steps::*;
use crate::sums::{evaluate, good_name, names_in, number, plain, rename, shift};
use app_sketch::{ConId, Refusal};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

record! { pub struct Param { pub id: String = String::new(), pub v: Num = Num::from(10.0), pub note: String = String::new() } }
record! {
    /// What is known about a body beyond its shape.
    pub struct BodyLook { pub name: String = String::new(), pub material: String = String::new(), /** `#rrggbb`, or nothing for the colour of the material. */ pub color: String = String::new(), /** A surface, instead of a colour. */ pub coat: Option<Coat> = None, pub hide: bool = false, /** Which way its grain goes, where somebody said so. */ pub grain: crate::wood::Grain = crate::wood::Grain::Auto }
}
impl BodyLook {
    /// Its own colour: red, green, blue. None if it has none, or if that cannot be read.
    pub fn rgb(&self) -> Option<[u8; 3]> { self.wear().map(Wear::rgb) }
    /// Its own appearance. None if it looks like its material.
    pub fn wear(&self) -> Option<Wear> { Wear::of(self.coat, &self.color) }
    pub fn set_wear(&mut self, w: Option<Wear>) { (self.coat, self.color) = Wear::split(w); }
}
record! {
    /// One size of a part: a row of its table. What is not in it is shared by all rows.
    pub struct Variant {
        pub name: String = String::new(),
        /// By the name of a parameter, or of a size in a sketch that has one.
        pub v: BTreeMap<String, Num> = BTreeMap::new(),
        /// Steps that are switched off (or on) in it.
        pub off: BTreeMap<u32, bool> = BTreeMap::new(),
        /// What it is made of, where the rows differ in that.
        pub material: String = String::new(),
        /// By this number assemblies name the row, see [`Part::no_of`]. None as long as no row was taken away: then it is its place.
        pub no: Option<usize> = None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub material: String,
    pub params: Vec<Param>,
    pub steps: Vec<Arc<Step>>,
    /// How many of the steps count: where the bar in the list stands.
    pub now: usize,
    /// The number the newest step got.
    pub last: u32,
    pub bodies: BTreeMap<Body, BodyLook>,
    /// Faces that look different from their body.
    pub faces: BTreeMap<Face, Wear>,
    pub variants: Vec<Variant>,
    pub variant: Option<usize>,
    /// What was chosen for a picture of it.
    pub pic: Pic,
    /// Its workshop drawing, sheet after sheet.
    pub sheets: Vec<Arc<app_paper::Sheet>>,
    /// What it has to stand.
    pub trial: Trial,
    /// Words that belong to a place of it.
    pub remarks: Vec<crate::remark::Remark>,
    /// How it is printed.
    pub print: Print,
    /// How it is milled.
    pub mill: Mill,
    /// How faces of it are laid flat for fabric or leather.
    pub cloth: Cloth,
    /// The bend tables it goes by. Where one fits the thickness and the material of a sheet it counts more than a K factor.
    pub charts: Vec<Chart>,
    /// How it is bent at the press.
    pub brake: Brake,
    /// The parts it takes edges and faces from, as they are now. This stands in no file, and is no part of what it is.
    pub others: crate::beside::Others,
}
impl Default for Part {
    fn default() -> Self { Self { name: word!("Part").into(), material: "al6061".into(), params: vec![], steps: vec![], now: 0, last: 0, bodies: BTreeMap::new(), faces: BTreeMap::new(), variants: vec![], variant: None, pic: Pic::default(), trial: Trial::default(), remarks: vec![], print: Print::default(), mill: Mill::default(), cloth: Cloth::default(), charts: vec![], brake: Brake::default(), sheets: vec![], others: Default::default() } }
}

/// A number in a part.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum At { Param(String), Step(u32, Key), /** What a parameter is in one row of the table of variants. */ Row(usize, String) }

/// All names worked out: the parameters and the sizes in sketches that have a name. One that cannot be has 0 and a reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values { pub names: BTreeMap<String, f64>, pub bad: BTreeMap<String, Said> }
impl Values {
    pub fn get(&self, n: &str) -> Option<f64> { self.names.get(n).copied() }
    pub fn of(&self, text: &str) -> Result<f64, Said> { evaluate(text, &|n| self.get(n)) }
    pub fn num(&self, n: &Num) -> Result<f64, Said> { self.of(&n.0) }
}

/// What a deletion took along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gone { pub asked: usize, pub more: usize }

impl Part {
    pub fn new(name: &str) -> Self { Self { name: name.into(), ..Self::default() } }

    // ---- looking ----
    pub fn index(&self, id: u32) -> Option<usize> { self.steps.iter().position(|s| s.id == id) }
    pub fn step(&self, id: u32) -> Option<&Arc<Step>> { self.steps.iter().find(|s| s.id == id) }
    pub fn step_mut(&mut self, id: u32) -> Option<&mut Step> { self.steps.iter_mut().find(|s| s.id == id).map(Arc::make_mut) }
    /// The steps that need this one directly.
    pub fn users(&self, id: u32) -> Vec<u32> { self.steps.iter().filter(|s| s.uses().contains(&id)).map(|s| s.id).collect() }

    /// Where a name in a sum leads: to a parameter, or to a size in a sketch that was given this name.
    pub fn named(&self, name: &str) -> Option<At> {
        if self.params.iter().any(|p| p.id == name) { return Some(At::Param(name.into())); }
        self.steps.iter().find_map(|s| s.sketch()?.constraints().iter().find(|c| !c.driven && c.name.as_deref() == Some(name)).map(|c| At::Step(s.id, Key("size", c.id.number()))))
    }
    /// Every name with what was typed for it. Parameters come first.
    fn typed(&self) -> BTreeMap<String, String> {
        let sizes = self.steps.iter().filter_map(|s| s.sketch()).flat_map(|k| k.constraints()).filter(|c| !c.driven).filter_map(|c| Some((c.name.clone()?, c.text.clone().unwrap_or_else(|| number(c.value)))));
        let mut all: BTreeMap<String, String> = BTreeMap::new();
        for (k, v) in self.params.iter().map(|p| (p.id.clone(), p.v.0.clone())).chain(sizes) { all.entry(k).or_insert(v); }
        all
    }
    pub fn values(&self) -> Values {
        let (mut v, all) = (Values::default(), self.typed());
        // whether a name hangs on another one, straight or by way of others
        fn leads(all: &BTreeMap<String, String>, from: &str, to: &str) -> bool {
            let (mut seen, mut left) = (BTreeSet::new(), vec![from.to_string()]);
            while let Some(n) = left.pop() { if n == to { return true; } if seen.insert(n.clone()) { left.extend(all.get(&n).into_iter().flat_map(|t| names_in(t))); } }
            false
        }
        fn work(all: &BTreeMap<String, String>, id: &str, open: &mut Vec<String>, v: &mut Values) {
            if v.names.contains_key(id) || open.iter().any(|o| o == id) { return; }
            let Some(text) = all.get(id) else { return };
            open.push(id.into());
            let mut why = None;
            for n in names_in(text) {
                work(all, &n, open, v);
                if n == id { why = Some(say!("This number uses itself")); } else if v.bad.contains_key(&n) || open.contains(&n) { why = Some(if leads(all, &n, id) { say!("This number and {n} need each other") } else { say!("{n} cannot be worked out") }); }
            }
            open.pop();
            match why.map_or_else(|| v.of(text), Err) { Ok(x) => { v.names.insert(id.into(), x); } Err(e) => { v.names.insert(id.into(), 0.0); v.bad.insert(id.into(), e); } }
        }
        for id in self.params.iter().map(|q| &q.id).chain(all.keys()) { work(&all, id, &mut vec![], &mut v); }
        v
    }

    /// What letters read: `{width}` is what the parameter is now, `{part}` and `{variant}` are the names of both.
    pub fn say(&self, v: &Values, words: &str) -> Result<String, Said> {
        braces::fill(words, |s| match s {
            "part" if v.get(s).is_none() => Ok(self.name.clone()),
            "variant" if v.get(s).is_none() => self.variant.and_then(|i| self.variants.get(i)).map(|q| q.name.clone()).ok_or_else(|| say!("This part has no variants")),
            // nobody wants to read four digits on a part
            s => v.of(s).map(|x| number((x * 100.0).round() / 100.0)),
        })
    }

    /// What was typed for a number.
    pub fn text(&self, at: &At) -> Option<String> {
        match at {
            At::Param(id) => self.params.iter().find(|p| p.id == *id).map(|p| p.v.0.clone()),
            At::Row(i, id) => match self.variants.get(*i)?.v.get(id) { Some(n) => Some(n.0.clone()), None => self.text(&self.named(id)?) },
            At::Step(id, Key("size", c)) => { let k = self.step(*id)?.sketch()?.constraint(ConId::new(*c))?; Some(k.text.clone().unwrap_or_else(|| number(k.value))) }
            At::Step(id, k) => self.step(*id)?.numbers().into_iter().find(|n| n.0 == *k).map(|n| n.1.0.clone()),
        }
    }
    /// The name a number is, if it is nothing else, and where that leads.
    pub fn driver(&self, at: &At) -> Option<(String, At)> { if let At::Param(_) | At::Row(..) = at { return None; } let t = self.text(at)?; let t = t.trim(); Some((t.into(), self.named(t).filter(|a| a != at)?)) }
    pub fn tied(&self, at: &At) -> bool { self.text(at).is_some_and(|t| !plain(&t)) }
    /// The steps with a number that uses this parameter, also by way of others.
    pub fn users_of(&self, param: &str) -> Vec<u32> {
        let mut all = BTreeSet::from([param.to_string()]);
        let typed = self.typed();
        while let Some((n, _)) = typed.iter().find(|(n, t)| !all.contains(*n) && names_in(t).iter().any(|n| all.contains(n))) { all.insert(n.clone()); }
        let hit = |t: &str| names_in(t).iter().any(|n| all.contains(n));
        self.steps.iter().filter(|s| s.sum_names().iter().any(|n| all.contains(n)) || s.texts().any(|t| braces::names(t).iter().any(|n| all.contains(n))) || s.sketch().is_some_and(|k| k.constraints().iter().any(|c| c.text.as_deref().is_some_and(hit)))).map(|s| s.id).collect()
    }

    /// Between which places in the list a step can stand, and what is in the way on both sides.
    pub fn span(&self, id: u32) -> (usize, usize, Option<u32>, Option<u32>) {
        let Some(s) = self.step(id) else { return (0, 0, None, None) };
        let before = s.uses().iter().filter_map(|u| self.index(*u)).max();
        let after = self.steps.iter().position(|q| q.uses().contains(&id));
        (before.map_or(0, |i| i + 1), after.unwrap_or(self.steps.len()), before.map(|i| self.steps[i].id), after.map(|i| self.steps[i].id))
    }

    // ---- changing ----
    /// Puts a step where the bar is and gives its number.
    pub fn add(&mut self, does: Does) -> u32 {
        self.last += 1;
        let mut s = Step { id: self.last, does, ..Default::default() };
        s.name = self.free_name(s.usual_name());
        self.now = self.now.min(self.steps.len());
        self.steps.insert(self.now, Arc::new(s));
        self.now += 1;
        self.last
    }
    /// A step that still has the name it got by itself is named after what it is now. `was` was its usual name before.
    pub fn name_anew(&mut self, id: u32, was: &str) {
        let Some(s) = self.step(id) else { return };
        let now = s.usual_name();
        let given = s.name != was && s.name.strip_prefix(was).and_then(|r| r.strip_prefix(' ')).is_none_or(|n| n.parse::<u32>().is_err());
        if given || now == was { return; }
        let name = self.free_name(now);
        if let Some(s) = self.step_mut(id) { s.name = name; }
    }
    /// `Sketch`, then `Sketch 2`.
    pub fn free_name(&self, base: &str) -> String {
        let taken = |n: &str| self.steps.iter().any(|s| s.name == n);
        if !taken(base) { return base.into(); }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_default()
    }

    /// Steps that an older version named "Round" or "Round 2" are called fillets, as all others are.
    pub fn fillets(&mut self) {
        for i in 0..self.steps.len() {
            let s = &self.steps[i];
            let old = matches!(s.does, Does::Round(_)) && s.name.strip_prefix("Round").is_some_and(|n| n.is_empty() || n.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok()));
            if !old { continue; }
            let new = s.name.replacen("Round", "Fillet", 1);
            let new = if self.steps.iter().any(|s| s.name == new) { self.free_name(word!("Fillet")) } else { new };
            let id = s.id;
            if let Some(s) = self.step_mut(id) { s.name = new; }
        }
    }

    /// Deletes steps and what cannot be without them. A round only loses the edges that go.
    pub fn remove(&mut self, ids: &[u32]) -> Gone {
        let asked: BTreeSet<u32> = ids.iter().copied().filter(|i| self.step(*i).is_some()).collect();
        let mut gone = asked.clone();
        for i in 0..self.steps.len() {
            if gone.contains(&self.steps[i].id) || self.steps[i].uses().is_disjoint(&gone) { continue; }
            let s = Arc::make_mut(&mut self.steps[i]);
            let left = |e: &Edge| !gone.contains(&e.a.step) && !gone.contains(&e.b.step);
            let stays = match &mut s.does {
                Does::Round(Round { at, .. }) | Does::Chamfer(Chamfer { at, .. }) => { at.retain(|p| match p { Pick::Edge(e) => left(e), Pick::Face(f) => !gone.contains(&f.step) }); !at.is_empty() }
                Does::Sketch(q) => { q.ties.retain(|t| t.1.without(&gone)); true }
                Does::Shell(q) => { q.open.retain(|f| !gone.contains(&f.step)); true }
                Does::Flange(q) => { q.edges.retain(left); !q.edges.is_empty() }
                Does::Hem(q) => { q.edges.retain(left); !q.edges.is_empty() }
                Does::Convert(q) => { q.bends.retain(|p| match p { Pick::Edge(e) => left(e), Pick::Face(f) => !gone.contains(&f.step) }); q.face.is_some_and(|f| !gone.contains(&f.step)) }
                Does::Plastic(q) if q.on_edges() => { q.seats.retain(|s| left(&s.edge)); !q.seats.is_empty() }
                Does::Erase(Erase { faces }) | Does::Swap(Swap { faces, .. }) | Does::Push(Push { faces, .. }) | Does::Score(Score { faces, .. }) => { faces.retain(|f| !gone.contains(&f.step)); !faces.is_empty() }
                Does::Meet(q) => { for p in [&mut q.a, &mut q.b] { p.faces.retain(|f| !gone.contains(&f.step)); } !q.a.is_empty() && !q.b.is_empty() }
                // a point that has lost what it held on to is nowhere
                Does::Curve(Curve { how: Bow::Through, stops, .. }) => { stops.retain(|s| s.tie.as_ref().is_none_or(|t| !gone.contains(&t.of) && t.edge.as_ref().is_none_or(left))); stops.len() > 1 }
                Does::Curve(Curve { how: Bow::Net, stops, .. }) if stops.iter().any(|s| s.tie.is_some()) => {
                    let lost = |s: &Stop| s.tie.as_ref().is_some_and(|t| gone.contains(&t.of) || t.edge.as_ref().is_some_and(|e| !left(e)));
                    let Does::Curve(c) = &mut s.does else { continue };
                    while let Some(i) = c.stops.iter().position(lost) { c.drop_stop(i); }
                    !c.rods.is_empty()
                }
                Does::Mould(q) => { if q.of.is_some_and(|b| gone.contains(&b.step)) { q.of = None; } true }
                Does::Frame(q) => { q.of.retain(|w| !gone.contains(w)); q.skip.retain(|w| !gone.contains(&w.0)); q.edges.retain(left); !q.of.is_empty() || !q.edges.is_empty() }
                Does::Joinery(q) => { q.bodies.retain(|b| !gone.contains(&b.step)); q.odd.retain(|o| !gone.contains(&o.a.step) && !gone.contains(&o.b.step)); q.bodies.len() > 1 }
                Does::Banding(q) => { q.faces.retain(|f| !gone.contains(&f.step)); !q.faces.is_empty() }
                Does::Cap(q) => { q.ends.retain(|f| !gone.contains(&f.step)); !q.ends.is_empty() }
                Does::Gusset(q) => { q.at.retain(|(a, b)| !gone.contains(&a.step) && !gone.contains(&b.step)); !q.at.is_empty() }
                Does::Draft(q) => { q.faces.retain(|f| !gone.contains(&f.step)); !q.faces.is_empty() }
                Does::Project(q) => { q.onto.retain(|f| !gone.contains(&f.step)); true }
                Does::Thread(q) => { q.on.retain(|f| !gone.contains(&f.step)); !q.on.is_empty() }
                Does::Pattern(Pattern { what, bodies, .. }) | Does::Mirror(Mirror { what, bodies, .. }) => { what.retain(|w| !gone.contains(w)); bodies.retain(|b| !gone.contains(&b.step)); !what.is_empty() || !bodies.is_empty() }
                Does::Sheet(q) => { q.faces.retain(|f| !gone.contains(&f.step)); if gone.contains(&q.of) { q.of = 0; } q.of != 0 || !q.faces.is_empty() }
                Does::Thicken(Thicken { bodies, .. }) | Does::Sew(Sew { bodies, .. }) | Does::Flex(crate::steps::Flex { bodies, .. }) | Does::Meshed(Meshed { bodies, .. }) => { bodies.retain(|b| !gone.contains(&b.step)); !bodies.is_empty() }
                Does::Ruled(q) => { q.edges.retain(left); q.bodies.retain(|b| !gone.contains(&b.step)); !q.edges.is_empty() || !q.bodies.is_empty() }
                Does::Span(q) => { let keep = |r: &mut Rail| { r.edges.retain(left); if gone.contains(&r.of) { r.of = 0; } !r.is_empty() }; q.along.retain_mut(keep); let (a, b) = (keep(&mut q.a), keep(&mut q.b)); a && b }
                Does::Net(q) => { let keep = |r: &mut Rail| { r.edges.retain(left); if gone.contains(&r.of) { r.of = 0; } !r.is_empty() }; q.a.retain_mut(keep); q.b.retain_mut(keep); q.a.len() > 1 || q.b.len() > 1 }
                Does::Match(q) => { q.edges.retain(left); q.to.edges.retain(left); !q.edges.is_empty() && !q.to.is_empty() }
                Does::Untrim(q) => { q.edges.retain(left); q.bodies.retain(|b| !gone.contains(&b.step)); !q.edges.is_empty() || !q.bodies.is_empty() }
                Does::Patch(q) => { q.odd.retain(|o| left(&o.0)); q.through.retain(|w| !gone.contains(w)); q.edges.retain(left); q.bodies.retain(|b| !gone.contains(&b.step)); !q.edges.is_empty() || !q.bodies.is_empty() }
                Does::Extend(q) => { q.edges.retain(left); q.bodies.retain(|b| !gone.contains(&b.step)); !q.edges.is_empty() || !q.bodies.is_empty() }
                Does::Loft(q) => { q.through.retain(|w| !gone.contains(w)); q.a.edges.retain(left); q.b.edges.retain(left); q.through.len() + usize::from(!q.a.is_empty()) + usize::from(!q.b.is_empty()) > 1 }
                _ => false,
            } && s.uses().is_disjoint(&gone);
            if !stays { gone.insert(s.id); }
        }
        self.now -= self.steps[..self.now.min(self.steps.len())].iter().filter(|s| gone.contains(&s.id)).count();
        self.steps.retain(|s| !gone.contains(&s.id));
        self.bodies.retain(|b, _| !gone.contains(&b.step));
        self.faces.retain(|f, _| !gone.contains(&f.step));
        self.keep_row();
        Gone { asked: asked.len(), more: gone.len() - asked.len() }
    }

    /// Moves a step so that it stands before the one that is now at `to`.
    pub fn move_step(&mut self, id: u32, to: usize) -> bool {
        let Some(i) = self.index(id) else { return false };
        let (lo, hi, ..) = self.span(id);
        let to = to.clamp(lo, hi.max(lo));
        if to == i || to == i + 1 { return false; }
        let (was, s) = (i < self.now, self.steps.remove(i));
        let to = if to > i { to - 1 } else { to };
        self.steps.insert(to, s);
        let is = to < self.now - usize::from(was);
        self.now = self.now - usize::from(was) + usize::from(is || was && to == self.now - 1);
        true
    }

    /// Writes a sum into a number. A size of a sketch may be refused, then nothing changes.
    pub fn set_text(&mut self, at: &At, text: &str) -> Result<(), Said> {
        let t = text.trim();
        if let At::Row(i, id) = at { return self.set_row(*i, id, t); }
        let mut v = self.values();
        if let At::Param(id) = at { v.names.remove(id); }
        let x = v.of(t)?;
        match at {
            At::Param(id) | At::Row(_, id) => {
                let p = self.params.iter_mut().find(|p| p.id == *id).ok_or(say!("This number is not there any more"))?;
                let old = std::mem::replace(&mut p.v, t.into());
                if let Some(why) = self.values().bad.get(id) { let why = why.clone(); if let Some(p) = self.params.iter_mut().find(|p| p.id == *id) { p.v = old; } return Err(why); }
                self.keep_row();
                Ok(())
            }
            At::Step(id, Key("size", c)) => {
                let k = self.step_mut(*id).and_then(Step::sketch_mut).ok_or(say!("This sketch is not there any more"))?;
                k.set(ConId::new(*c), x).map_err(|e: Refusal| Said::from(e.why))?;
                k.set_text(ConId::new(*c), (!plain(t)).then(|| t.to_string()));
                self.keep_row();
                Ok(())
            }
            At::Step(id, key) => {
                let s = self.step_mut(*id).ok_or(say!("This step is not there any more"))?;
                // a size that followed by itself until now
                if let Does::Plastic(q) = &mut s.does && key.1 == 0 && q.has(key.0) && q.own(key.0).is_none() { q.sizes.push(crate::plastic::Own { of: key.0.into(), to: Num::from(0.0) }); }
                let n = s.numbers_mut().into_iter().find(|n| n.0 == *key).ok_or(say!("This number is not there any more"))?;
                n.1.0 = if plain(t) { number(x) } else { t.into() };
                Ok(())
            }
        }
    }

    /// Changes a number by hand. Where it is a parameter, the parameter changes; its name comes back.
    /// Where it is a sum, only the loose end does.
    pub fn set_value(&mut self, at: &At, v: f64) -> Result<Option<String>, Said> {
        let (told, at) = self.driver(at).map_or_else(|| (None, at.clone()), |(n, a)| (Some(n), a));
        let Some(t) = self.text(&at) else { self.set_text(&at, &number(v))?; return Ok(told) };
        let now = self.values_at(&at).of(&t).unwrap_or(0.0);
        self.set_text(&at, &if plain(&t) { number(v) } else { shift(&t, v - now) })?;
        Ok(told)
    }

    // ---- parameters and variants ----
    pub fn add_param(&mut self) -> String {
        let id = (1..).map(|i| format!("size{i}")).find(|n| !self.params.iter().any(|p| p.id == *n)).unwrap_or_default();
        self.params.push(Param { id: id.clone(), ..Default::default() });
        id
    }
    /// Gives a parameter or a size in a sketch another name, everywhere.
    pub fn rename_param(&mut self, from: &str, to: &str) -> Result<(), Said> {
        if from == to { return Ok(()); }
        good_name(to)?;
        if let Some(a) = self.named(to) { return Err(if matches!(a, At::Param(_)) { say!("There is a parameter called {to} already") } else { say!("A size in a sketch is called {to} already") }); }
        if to == RUNS && let Some(s) = self.steps.iter().find(|s| s.laws().iter().any(|l| names_in(&l.1.0).contains(from))) { return Err(say!("{} uses {from}, and {RUNS} is what runs along it", s.name)); }
        for p in &mut self.params { if p.id == from { p.id = to.into(); } p.v.0 = rename(&p.v.0, from, to); }
        for s in &mut self.steps {
            if !s.sum_names().contains(from) && !s.texts().any(|t| braces::names(t).contains(from)) && !s.sketch().is_some_and(|k| k.constraints().iter().any(|c| c.name.as_deref() == Some(from) || c.text.as_deref().is_some_and(|t| names_in(t).contains(from)))) { continue; }
            let s = Arc::make_mut(s);
            for (_, n) in s.numbers_mut() { n.0 = rename(&n.0, from, to); }
            if from != RUNS { for n in s.laws_mut() { n.0 = rename(&n.0, from, to); } }
            for t in s.texts_mut() { *t = braces::renamed(t, from, to); }
            if let Some(k) = s.sketch_mut() { for (id, t) in k.constraints().iter().filter_map(|c| Some((c.id, rename(c.text.as_deref()?, from, to)))).collect::<Vec<_>>() { k.set_text(id, Some(t)); } for id in k.constraints().iter().filter(|c| c.name.as_deref() == Some(from)).map(|c| c.id).collect::<Vec<_>>() { k.set_name(id, Some(to.into())); } }
        }
        for q in &mut self.variants { if let Some(x) = q.v.remove(from) { q.v.insert(to.into(), x); } for n in q.v.values_mut() { n.0 = rename(&n.0, from, to); } }
        Ok(())
    }
    pub fn remove_param(&mut self, id: &str) -> Result<(), Said> {
        let n = self.users_of(id).len();
        if n > 0 { return Err(say!("{n} step uses it|{n} steps use it")); }
        if let Some(p) = self.params.iter().find(|p| p.id != id && names_in(&p.v.0).contains(id)) { return Err(say!("{} uses it", p.id)); }
        if let Some(q) = self.variants.iter().find(|q| q.v.iter().any(|(k, n)| k != id && names_in(&n.0).contains(id))) { return Err(say!("{} uses it", q.name)); }
        self.params.retain(|p| p.id != id);
        for q in &mut self.variants { q.v.remove(id); }
        Ok(())
    }
    /// The part in one of its sizes, by its place in the table.
    pub fn row(&self, i: usize) -> Option<Part> { self.variants.get(i)?; let mut p = self.clone(); p.set_variant(i); Some(p) }
    /// What the names in a number stand for: in a row of the table they have the values of that row.
    pub fn values_at(&self, at: &At) -> Values { match at { At::Row(i, _) => self.row(*i).map(|p| p.values()).unwrap_or_default(), _ => self.values() } }
    /// Whether the variants differ in this parameter. What none of them says for itself they share.
    pub fn differs(&self, param: &str) -> bool { self.variants.iter().any(|q| q.v.contains_key(param)) }
    /// A number that all of them shared becomes the row's own, and the others keep what they had.
    fn set_row(&mut self, i: usize, id: &str, text: &str) -> Result<(), Said> {
        let at = self.named(id).ok_or(say!("This number is not there any more"))?;
        let was = self.text(&at).ok_or(say!("This number is not there any more"))?;
        // it is checked with the numbers of its own row
        let mut p = self.row(i).ok_or(say!("This variant is not there any more"))?;
        p.set_text(&at, text)?;
        let new = p.text(&at).unwrap_or_default();
        for q in &mut self.variants { q.v.entry(id.into()).or_insert_with(|| Num(was.clone())); }
        self.variants[i].v.insert(id.into(), Num(new));
        if self.variant == Some(i) { self.set_variant(i); }
        Ok(())
    }
    /// All of them have the same number again, the one of row `i`.
    pub fn share(&mut self, i: usize, id: &str) -> Result<(), Said> {
        let was = self.clone();
        let v = self.text(&At::Row(i, id.into())).ok_or(say!("This variant is not there any more"))?;
        for q in &mut self.variants { q.v.remove(id); }
        self.put_text(id, &v);
        let bad = (0..self.variants.len()).filter_map(|k| self.row(k)).find_map(|p| p.values().bad.get(id).map(|why| say!("Not in {}: {why}", p.variant.map_or("", |k| &p.variants[k].name))));
        if let Some(why) = bad { *self = was; return Err(why); }
        Ok(())
    }
    /// Writes what was typed for a name without a look at whether it works. A sketch is solved with all its new sizes together when it is built.
    pub(crate) fn put_text(&mut self, name: &str, text: &str) {
        match self.named(name) {
            Some(At::Param(id)) => if let Some(p) = self.params.iter_mut().find(|p| p.id == id) { p.v = text.into(); },
            Some(At::Step(id, Key("size", c))) if self.text(&At::Step(id, Key("size", c))).as_deref() != Some(text) => if let Some(k) = self.step_mut(id).and_then(Step::sketch_mut) { k.set_text(ConId::new(c), Some(text.into())); },
            _ => {}
        }
    }
    /// A further row like row `like`, or like the part as it is. The first one says what the part is now. Gives its place.
    pub fn add_variant(&mut self, like: Option<usize>) -> usize {
        if self.variants.is_empty() { self.variants.push(Variant { name: word!("Standard").into(), ..Variant::default() }); self.variant = Some(0); }
        let from = match like.or(self.variant).and_then(|i| self.variants.get(i)) { Some(q) => q.clone(), None => self.as_row() };
        let name = (self.variants.len() + 1..).map(|n| plain!("Variant {n}")).find(|n| !self.variants.iter().any(|q| q.name == *n)).unwrap_or_default();
        // a number is never used twice, as an assembly may still mean the row that had it
        let no = self.variants.iter().any(|q| q.no.is_some()).then(|| { let n = self.variants.iter().filter_map(|q| q.no).max().map_or(0, |n| n + 1).max(self.last as usize + 1); self.last = self.last.max(u32::try_from(n).unwrap_or(u32::MAX)); n });
        self.variants.push(Variant { name, no, ..from });
        self.variants.len() - 1
    }
    /// What a row says that is like the part as it is now.
    fn as_row(&self) -> Variant {
        let Some(q) = self.variants.first() else { return Variant::default() };
        Variant { v: q.v.keys().filter_map(|k| Some((k.clone(), Num(self.text(&self.named(k)?)?)))).collect(), off: q.off.keys().filter_map(|s| Some((*s, self.step(*s)?.off))).collect(), material: if q.material.is_empty() { String::new() } else { self.material.clone() }, ..Variant::default() }
    }
    /// Takes a row away. If it was in use, the one before it is.
    pub fn remove_variant(&mut self, i: usize) {
        if i >= self.variants.len() { return; }
        // from now on the others are found by a number, not by their place
        for k in 0..self.variants.len() { self.variants[k].no = Some(self.no_of(k)); }
        self.variants.remove(i);
        match self.variant { _ if self.variants.is_empty() => self.variant = None, Some(n) if n == i => self.set_variant(i.saturating_sub(1)), Some(n) if n > i => self.variant = Some(n - 1), _ => {} }
    }
    /// The number of a row that stays the same whatever happens to the other rows.
    pub fn no_of(&self, i: usize) -> usize { self.variants.get(i).and_then(|q| q.no).unwrap_or(i) }
    /// Where the row with this number is.
    pub fn place_of(&self, no: usize) -> Option<usize> { (0..self.variants.len()).find(|i| self.no_of(*i) == no) }
    pub fn set_variant(&mut self, i: usize) {
        let Some(q) = self.variants.get(i).cloned() else { return };
        self.variant = Some(i);
        for (k, v) in &q.v { self.put_text(k, &v.0); }
        for (s, off) in q.off { if self.step(s).is_some_and(|s| s.off != off) && let Some(s) = self.step_mut(s) { s.off = off; } }
        if !q.material.is_empty() { self.material = q.material; }
    }
    /// The columns that are sizes in sketches, by where they are. See [`Part::keep_named`].
    pub fn row_names(&self) -> Vec<(At, String)> { self.variants.first().into_iter().flat_map(|q| q.v.keys()).filter_map(|n| Some((self.named(n).filter(|a| matches!(a, At::Step(..)))?, n.clone()))).collect() }
    /// After a change: a size that has another name now keeps its column, and the row in use follows the part.
    pub fn keep_named(&mut self, was: &[(At, String)]) {
        for (at, n) in was {
            let At::Step(id, Key("size", c)) = at else { continue };
            if self.named(n).is_some() { continue; }
            let Some(new) = self.step(*id).and_then(|s| s.sketch()?.constraint(ConId::new(*c))?.name.clone()) else { continue };
            for q in &mut self.variants { if let Some(x) = q.v.remove(n) { q.v.insert(new.clone(), x); } for x in q.v.values_mut() { x.0 = rename(&x.0, n, &new); } }
        }
        self.keep_row();
    }
    /// The row in use follows the part. What no row can mean any more is forgotten.
    pub fn keep_row(&mut self) {
        if self.variants.is_empty() { return; }
        for name in self.variants[0].v.keys().cloned().collect::<Vec<_>>() { if self.named(&name).is_none() { for q in &mut self.variants { q.v.remove(&name); } } }
        for s in self.variants[0].off.keys().copied().collect::<Vec<_>>() { if self.step(s).is_none() { for q in &mut self.variants { q.off.remove(&s); } } }
        let now = self.as_row();
        if let Some(q) = self.variant.and_then(|i| self.variants.get_mut(i)) { (q.v, q.off, q.material) = (now.v, now.off, now.material); }
    }

    // ---- what the rows differ in, besides numbers ----
    /// Whether a step is switched on and off by the rows.
    pub fn switched(&self, step: u32) -> bool { self.variants.iter().any(|q| q.off.contains_key(&step)) }
    pub fn off_in(&self, i: usize, step: u32) -> bool { self.variants.get(i).and_then(|q| q.off.get(&step)).copied().unwrap_or_else(|| self.step(step).is_some_and(|s| s.off)) }
    /// From now on every row says for itself whether this step is in it.
    pub fn switch_by_row(&mut self, step: u32) { let Some(off) = self.step(step).map(|s| s.off) else { return }; for q in &mut self.variants { q.off.entry(step).or_insert(off); } }
    pub fn switch_in(&mut self, i: usize, step: u32, off: bool) {
        if i >= self.variants.len() { return; }
        self.switch_by_row(step);
        self.variants[i].off.insert(step, off);
        if self.variant == Some(i) { self.set_variant(i); }
    }
    /// All rows have it as row `i` has it.
    pub fn switch_alike(&mut self, i: usize, step: u32) {
        let off = self.off_in(i, step);
        for q in &mut self.variants { q.off.remove(&step); }
        if let Some(s) = self.step_mut(step) { s.off = off; }
    }
    /// Whether the rows say what they are made of.
    pub fn stuffs(&self) -> bool { self.variants.iter().any(|q| !q.material.is_empty()) }
    pub fn stuff_in(&self, i: usize) -> &str { self.variants.get(i).map(|q| &q.material[..]).filter(|m| !m.is_empty()).unwrap_or(&self.material) }
    pub fn stuff_by_row(&mut self) { let m = self.material.clone(); for q in &mut self.variants { if q.material.is_empty() { q.material.clone_from(&m); } } }
    pub fn set_stuff(&mut self, i: usize, id: &str) {
        if i >= self.variants.len() { return; }
        self.stuff_by_row();
        self.variants[i].material = id.into();
        if self.variant == Some(i) { self.set_variant(i); }
    }
    pub fn stuff_alike(&mut self, i: usize) { let m = self.stuff_in(i).to_string(); for q in &mut self.variants { q.material.clear(); } self.material = m; }

    // ---- bodies ----
    pub fn look(&self, b: Body) -> BodyLook { self.bodies.get(&b).cloned().unwrap_or_default() }
    pub fn set_look(&mut self, b: Body, l: BodyLook) { if l == BodyLook::default() { self.bodies.remove(&b); } else { self.bodies.insert(b, l); } }
    pub fn set_wear(&mut self, b: Body, w: Option<Wear>) { let mut l = self.look(b); l.set_wear(w); self.set_look(b, l); }
    pub fn set_face(&mut self, f: Face, w: Option<Wear>) { self.faces.remove(&f); if let Some(w) = w { self.faces.insert(f, w); } }
    /// Gives the solids of an opened file the names and colours that the file has for them. One body alone is called like its part anyway,
    /// and what somebody has chosen for a body already stays.
    pub fn name_solids(&mut self, step: u32, said: &[crate::stepfile::Said]) {
        self.color_faces(step, said);
        if !said.is_empty() && let Some(Does::File(f)) = self.step_mut(step).map(|s| &mut s.does) { f.seen = true; }
        let of = materials_of(said);
        self.made_of(&of);
        for (i, (s, m)) in said.iter().zip(of).enumerate() {
            if self.bodies.contains_key(&Body { step, piece: i as u32 }) { continue; }
            let name = if said.len() > 1 { s.name.clone() } else { String::new() };
            let material = if m.known() && m.id != self.material { m.id.into() } else { String::new() };
            let mut l = BodyLook { name, material, ..BodyLook::default() };
            l.set_wear(s.color);
            self.set_look(Body { step, piece: i as u32 }, l);
        }
    }
    /// Whether a file says what its solids are made of, and all of them only count as what every new part is made of. Projects from
    /// before version 40 of the file are like that.
    pub fn passes_over(&self, said: &[crate::stepfile::Said]) -> bool { self.material == Part::default().material && self.bodies.values().all(|l| l.material.is_empty()) && materials_of(said).iter().any(|m| m.known()) }
    /// Takes the materials that the file has.
    pub fn take_materials(&mut self, step: u32, said: &[crate::stepfile::Said]) {
        let of = materials_of(said);
        self.material = UNKNOWN.id.into();
        self.made_of(&of);
        if let Some(Does::File(f)) = self.step_mut(step).map(|s| &mut s.does) { f.seen = true; }
        for (i, m) in of.into_iter().enumerate().filter(|(_, m)| m.known()) {
            let b = Body { step, piece: i as u32 };
            let mut l = self.look(b);
            if l.material.is_empty() && m.id != self.material { l.material = m.id.into(); self.set_look(b, l); }
        }
    }
    /// What most bodies of a file are made of is the material of a part that has none yet. If some of them have none it stays open, and
    /// what is chosen for the part then goes to those.
    pub fn made_of(&mut self, bodies: &[&'static Material]) {
        if self.material != UNKNOWN.id || bodies.is_empty() || bodies.iter().any(|m| !m.known()) { return; }
        let mut many: BTreeMap<&str, usize> = BTreeMap::new();
        for m in bodies { *many.entry(m.id).or_default() += 1; }
        if let Some((m, _)) = many.into_iter().max_by_key(|m| m.1) { self.material = m.into(); }
    }
    /// What comes out of a file is only aluminium if the file says so. Called before the first step of it is there.
    pub fn from_file(&mut self) { if self.steps.is_empty() && self.material == Part::default().material { self.material = UNKNOWN.id.into(); } }
    /// Gives the faces of an opened file the colours that the file has for them, except where somebody has chosen one already.
    pub fn color_faces(&mut self, step: u32, said: &[crate::stepfile::Said]) {
        // faces of a file are counted through all of its solids
        let mut from = 0;
        for s in said {
            for (k, c) in &s.faces { self.faces.entry(Face { step, side: Side::Piece((from + k) as u32), copy: 0, comp: 0, near: [0.0; 3] }).or_insert(*c); }
            from += s.count;
        }
    }
    pub fn material_of(&self, b: Body) -> &str {
        if let Some(l) = self.bodies.get(&b).filter(|l| !l.material.is_empty()) { return &l.material; }
        if let Some(m) = self.own_material(b, 0) { return m; }
        if self.circuit(b).is_some() { return if b.piece == 0 { crate::circuit::PLATE } else { crate::circuit::PARTS }; }
        &self.material
    }
    /// What a body is made of by itself, as a standard part or a bar is. A copy is made of the same as what it copies.
    fn own_material(&self, b: Body, deep: u32) -> Option<&str> {
        if let Some(m) = self.norm_material(b).or_else(|| self.frame_material(b.step)).or_else(|| match &self.step(b.step)?.does { Does::Cabinet(c) => Some(c.stuff.as_str()), Does::Chest(c) => Some(c.stuff.as_str()), _ => None }) { return Some(m); }
        if deep > 40 { return None; }
        let (what, bodies) = match &self.step(b.step)?.does { Does::Mirror(m) if !m.join => (&m.what, &m.bodies), Does::Pattern(p) => (&p.what, &p.bodies), Does::Move(m) if m.copy => (&vec![], &m.bodies), _ => return None };
        if !what.is_empty() { return None; }
        let mut all = bodies.iter().map(|b| self.own_material(*b, deep + 1));
        // one copy of each, in their order. How many a row makes is not known here, but mostly they are all the same
        if !matches!(self.step(b.step)?.does, Does::Pattern(_)) { return all.nth(b.piece as usize)?; }
        let first = all.next()??;
        all.all(|m| m == Some(first)).then_some(first)
    }
    /// What the bars of a frame are made of by themselves, and the plates that are welded to them.
    fn frame_material(&self, step: u32) -> Option<&'static str> {
        match &self.step(step)?.does {
            Does::Frame(f) => f.family().map(|f| f.material),
            Does::Cap(c) => self.frame_material(c.ends.first()?.step),
            Does::Gusset(g) => self.frame_material(g.at.first()?.0.step),
            _ => None,
        }
    }
}

/// What each solid of a file is made of. Many parts of a machine are made of the same.
fn materials_of(said: &[crate::stepfile::Said]) -> Vec<&'static Material> {
    let mut met: HashMap<String, &'static Material> = HashMap::new();
    said.iter().map(|s| s.stuff.as_ref().map_or(&UNKNOWN, |s| *met.entry(format!("{s:?}")).or_insert_with(|| s.material()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a file says of its solids, also in a project from before that was asked.
    #[test]
    fn materials_of_a_file() {
        use crate::meant::Stuff;
        let one = |name: &str, of: &str, d: f64| crate::stepfile::Said { name: name.into(), color: Some(Wear::Paint([1, 2, 3])), faces: vec![], count: 6, stuff: Some(Stuff { name: of.into(), density: Some(d), ..Stuff::default() }) };
        let mut said = vec![one("A", "SAE 1020", 7.84), one("B", "Rubber", 0.93), one("C", "SAE 1020", 7.84)];
        let file = || { let mut p = Part::default(); (p.add(Does::File(File::default())), p) };
        let name = |p: &Part, step, piece| crate::materials::material(p.material_of(Body { step, piece })).name;
        // opened anew: the commonest is the one of the part
        let mut p = Part::default();
        p.from_file();
        let s = p.add(Does::File(File::default()));
        p.name_solids(s, &said);
        assert_eq!([name(&p, s, 0), name(&p, s, 1), name(&p, s, 2)], ["SAE 1020", "Rubber", "SAE 1020"]);
        assert!(p.look(Body { step: s, piece: 0 }).material.is_empty() && !p.passes_over(&said));
        // an old project keeps its weight until somebody says so
        let (s, mut p) = file();
        let mut plain = said.clone();
        for q in &mut plain { q.stuff = None; }
        p.name_solids(s, &plain);
        assert!(p.passes_over(&said) && p.look(Body { step: s, piece: 1 }).name == "B" && p.material == Part::default().material);
        p.take_materials(s, &said);
        assert_eq!([name(&p, s, 0), name(&p, s, 1)], ["SAE 1020", "Rubber"]);
        assert!(!p.passes_over(&said) && p.look(Body { step: s, piece: 1 }).name == "B");
        // one without any stays open, and what is chosen for the part goes to it alone
        said[1].stuff = None;
        let (s, mut p) = file();
        p.take_materials(s, &said);
        assert_eq!([name(&p, s, 0), name(&p, s, 1)], ["SAE 1020", "Not chosen yet"]);
        p.material = "brass".into();
        assert_eq!([name(&p, s, 0), name(&p, s, 1)], ["SAE 1020", crate::materials::material("brass").name]);
    }
    use crate::names::{Face, Side};

    fn face(step: u32, side: Side) -> Face { Face { step, side, copy: 0, comp: 0, near: [0.0; 3] } }
    fn block() -> Part {
        let mut p = Part::new("Test");
        for (id, v) in [("reach", "150"), ("thick", "20"), ("half", "reach / 2")] { p.params.push(Param { id: id.into(), v: v.into(), ..Default::default() }); }
        let a = p.add(Does::Simple(Simple { w: "reach".into(), h: "thick".into(), ..Default::default() }));
        let b = p.add(Does::Hole(Hole { on: On::Face(face(a, Side::End(0))), spots: vec![Spot { x: "half - 4".into(), y: 0.0.into() }], ..Default::default() }));
        p.add(Does::Round(Round { at: vec![Pick::Face(face(a, Side::End(0))), Pick::Face(face(b, Side::Seat))], r: 2.0.into(), ..Default::default() }));
        p.add(Does::Chamfer(Chamfer { at: vec![Pick::Face(face(b, Side::Seat))], ..Default::default() }));
        p
    }

    #[test]
    fn parameters_find_their_order() {
        let mut p = block();
        assert_eq!(p.values().get("half"), Some(75.0));
        p.params.swap(0, 2);
        assert_eq!(p.values().get("half"), Some(75.0));
        p.params.push(Param { id: "a".into(), v: "b + 1".into(), ..Default::default() });
        p.params.push(Param { id: "b".into(), v: "a".into(), ..Default::default() });
        let v = p.values();
        assert_eq!((v.bad["a"].english(), v.bad["b"].english()), ("This number and b need each other", "This number and a need each other"));
        assert_eq!(v.get("thick"), Some(20.0));
        assert_eq!(p.set_text(&At::Param("reach".into()), "half * 2").unwrap_err(), "This number and half need each other");
        assert_eq!(p.text(&At::Param("reach".into())).unwrap(), "150");
    }

    #[test]
    fn a_number_that_is_a_parameter_changes_the_parameter() {
        let mut p = block();
        let w = At::Step(1, Key::new("w"));
        assert_eq!(p.set_value(&w, 160.0).unwrap().as_deref(), Some("reach"));
        assert_eq!((p.values().get("reach"), p.text(&w).unwrap().as_str()), (Some(160.0), "reach"));
        let x = At::Step(2, Key("x", 0));
        assert_eq!(p.set_value(&x, 78.0).unwrap(), None);
        assert_eq!(p.text(&x).unwrap(), "half - 2");
        assert_eq!(p.users_of("reach"), [1, 2]);
        assert_eq!(p.users_of("thick"), [1]);
        assert_eq!(p.set_text(&x, "foo").unwrap_err(), "No parameter is called foo");
    }

    #[test]
    fn a_size_with_a_name_works_like_a_parameter() {
        let mut p = block();
        let mut k = app_sketch::Sketch::new();
        let c = k.circle([0.0, 0.0], 36.0).unwrap();
        let d = k.tie(app_sketch::Ask::from(app_sketch::ConKind::Dia(c)).sum(72.0, "thick * 3 + 12").name("shoulder")).unwrap();
        let s = p.add(Does::Sketch(Sketch { on: On::Top, draw: Drawing(k), ..Default::default() }));
        let e = p.add(Does::Extrude(Extrude { of: s, h: "shoulder".into(), ..Default::default() }));
        assert_eq!(p.values().get("shoulder"), Some(72.0));
        assert_eq!(p.users_of("shoulder"), [e]);
        assert_eq!(p.users_of("thick"), [1, s, e]);
        let h = At::Step(e, Key::new("h"));
        assert_eq!(p.set_value(&h, 75.0).unwrap().as_deref(), Some("shoulder"));
        assert_eq!(p.text(&At::Step(s, Key("size", d.number()))).unwrap(), "thick * 3 + 15");
        assert!(p.rename_param("reach", "shoulder").is_err());
        p.rename_param("shoulder", "big").unwrap();
        assert_eq!((p.text(&h).unwrap().as_str(), p.values().get("big")), ("big", Some(75.0)));
    }

    #[test]
    fn letters_say_what_a_parameter_is() {
        let mut p = block();
        let t = p.add(Does::Letters(Letters { on: On::Face(face(1, Side::End(0))), words: "{part} {reach / 7} × {thick}".into(), ..Default::default() }));
        let say = |p: &Part| p.say(&p.values(), p.step(t).unwrap().words().unwrap());
        assert_eq!(say(&p).unwrap(), "Test 21.43 × 20");
        assert_eq!((p.users_of("thick"), p.users_of("reach").contains(&t)), (vec![1, t], true));
        p.rename_param("thick", "wall").unwrap();
        assert_eq!(p.step(t).unwrap().words(), Some("{part} {reach / 7} × {wall}"));
        assert!(p.remove_param("wall").is_err());
        // a parameter with one of the two names comes first
        p.params.push(Param { id: "part".into(), v: "7".into(), ..Default::default() });
        assert_eq!(say(&p).unwrap(), "7 21.43 × 20");
        if let Some(w) = p.step_mut(t).unwrap().words_mut() { *w = "{variant}".into(); }
        assert_eq!(say(&p).unwrap_err(), "This part has no variants");
        p.add_variant(None);
        assert_eq!(say(&p).unwrap(), "Standard");
        // it goes with the face it stands on
        assert!(p.remove(&[1]).more >= 1 && p.step(t).is_none());
    }

    #[test]
    fn deleting_takes_along_only_what_must_go() {
        let mut p = block();
        assert_eq!(p.clone().remove(&[2]), Gone { asked: 1, more: 1 });
        p.now = 3;
        p.remove(&[2]);
        assert_eq!(p.steps.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(p.now, 2);
        assert_eq!(p.remove(&[1]), Gone { asked: 1, more: 1 });
        assert_eq!(p.add(Does::Plane(Plane::default())), 5);
    }

    #[test]
    fn a_step_moves_only_as_far_as_its_needs_allow() {
        let mut p = block();
        assert_eq!(p.span(2), (1, 2, Some(1), Some(3)));
        assert_eq!(p.span(4), (2, 4, Some(2), None));
        assert!(!p.move_step(2, 0));
        assert!(p.move_step(4, 0));
        assert_eq!(p.steps.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 2, 4, 3]);
        assert_eq!(p.now, 4);
        p.now = 2;
        assert!(p.move_step(3, 2));
        assert_eq!((p.now, p.steps[2].id), (2, 3));
    }

    #[test]
    fn a_new_name_reaches_every_sum() {
        let mut p = block();
        p.variants.push(Variant { name: "Long".into(), v: [("reach".to_string(), Num::from(180.0))].into(), ..Variant::default() });
        p.rename_param("reach", "arm").unwrap();
        assert_eq!(p.text(&At::Step(1, Key::new("w"))).unwrap(), "arm");
        assert_eq!(p.params[2].v.0, "arm / 2");
        p.set_variant(0);
        assert_eq!(p.values().get("half"), Some(90.0));
        p.set_text(&At::Param("arm".into()), "185").unwrap();
        assert_eq!(p.variants[0].v["arm"], Num::from(185.0));
        assert!(p.rename_param("arm", "thick").is_err());
        // also inside a row
        p.set_text(&At::Row(0, "thick".into()), "arm / 10").unwrap();
        p.rename_param("arm", "reach").unwrap();
        assert_eq!(p.variants[0].v["thick"], Num::from("reach / 10"));
        // the block straight, the hole by way of `half`
        assert_eq!(p.remove_param("reach").unwrap_err(), "2 steps use it");
        p.rename_param("reach", "arm").unwrap();
        assert_eq!(p.remove_param("thick").unwrap_err(), "1 step uses it");
        assert_eq!(p.free_name("Fillet"), "Fillet 2");
        // names of older versions
        let id = p.steps.iter().find(|s| matches!(s.does, Does::Round(_))).unwrap().id;
        for (was, is) in [("Round", "Fillet"), ("Round 7", "Fillet 7"), ("Round rim", "Round rim")] { p.step_mut(id).unwrap().name = was.into(); p.fillets(); assert_eq!(p.step(id).unwrap().name, is); }
    }

    #[test]
    fn a_table_of_sizes() {
        let mut p = block();
        let at = |i: usize, n: &str| At::Row(i, n.into());
        let of = |p: &Part, i: usize, n: &str| p.values_at(&at(i, n)).get(n).unwrap();
        // the first row says what the part is, the second is like it
        assert_eq!((p.add_variant(None), p.variant), (1, Some(0)));
        assert_eq!(p.variants.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["Standard", "Variant 2"]);
        assert!(!p.differs("reach"));
        let was = p.values().get("reach").unwrap();
        // one number of its own: the others keep theirs, and so does the part
        p.set_text(&at(1, "reach"), "200").unwrap();
        assert!(p.differs("reach") && !p.differs("thick"));
        assert_eq!((of(&p, 0, "reach"), of(&p, 1, "reach"), p.values().get("reach")), (was, 200.0, Some(was)));
        // what hangs on it follows in its own row
        assert_eq!((of(&p, 0, "half"), of(&p, 1, "half")), (was / 2.0, 100.0));
        // a shared one still counts for all of them
        p.set_text(&At::Param("thick".into()), "12").unwrap();
        assert_eq!((of(&p, 0, "thick"), of(&p, 1, "thick")), (12.0, 12.0));
        // the row in use follows the part, and the part follows the row in use
        p.set_value(&At::Param("reach".into()), 160.0).unwrap();
        assert_eq!((of(&p, 0, "reach"), of(&p, 1, "reach")), (160.0, 200.0));
        p.set_value(&at(0, "reach"), 170.0).unwrap();
        assert_eq!(p.values().get("reach"), Some(170.0));
        // sums are worked out and checked with the numbers of their row
        p.set_text(&at(1, "thick"), "reach / 10").unwrap();
        assert_eq!((of(&p, 0, "thick"), of(&p, 1, "thick")), (12.0, 20.0));
        p.set_value(&at(1, "thick"), 21.0).unwrap();
        assert_eq!(p.text(&at(1, "thick")).unwrap(), "reach / 10 + 1");
        assert_eq!(p.set_text(&at(1, "reach"), "thick * 2").unwrap_err(), "This number and thick need each other");
        assert_eq!(p.text(&at(1, "reach")).unwrap(), "200");
        // the same for all again
        p.share(1, "reach").unwrap();
        assert!(!p.differs("reach") && p.values().get("reach") == Some(200.0) && of(&p, 0, "reach") == 200.0);
        // a copy takes the row it is made of, and names stay apart
        assert_eq!(p.add_variant(Some(1)), 2);
        assert_eq!((p.variants[2].name.as_str(), of(&p, 2, "thick")), ("Variant 3", 21.0));
        // the one in use goes: the one before it takes its place
        p.set_variant(1);
        assert_eq!(p.values().get("thick"), Some(21.0));
        p.remove_variant(1);
        assert_eq!((p.variant, p.values().get("thick")), (Some(0), Some(12.0)));
        p.set_variant(1);
        p.remove_variant(0);
        assert_eq!((p.variant, p.variants.len(), p.values().get("thick")), (Some(0), 1, Some(21.0)));
        p.remove_variant(0);
        assert_eq!((p.variant, p.variants.len(), p.values().get("thick")), (None, 0, Some(21.0)));
    }
}
