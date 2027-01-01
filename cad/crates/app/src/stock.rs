//! What a body is made of, chosen from a list that can be searched, and materials of one's own. A material belongs to a body and has a look
//! of its own. An appearance lies on top of that: where one hides the look of the material, the sheet says so.
use app_ui::tongue::shown;
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, Info, N};
use crate::theme::*;
use crate::view::V;
use crate::view::picture::{Sheet, surfaces};
use crate::view::right::{frame, title};
use crate::wear::On;
use crate::work::{Sel, Work, swatch};
use app_doc::pic::Wear;
use app_doc::steps::Kind;
use app_doc::tables::{Amount, Group, MATERIALS, Material, material};
use app_doc::Body as Name;
use app_ui::el::{Cursor, Field, Put, col, draw, field, icon, key, row, text};
use std::rc::Rc;

/// The sheet of materials while it is open.
pub struct Stock {
    /// The tab it belongs to, and the bodies. Without one it is about the part.
    work: u32,
    pub of: Vec<Name>,
    find: String,
    /// The numbers of an own material are open: how it stands in the list, so that a change finds it there.
    edit: Option<String>,
    /// Its look is being chosen.
    looks: bool,
}

/// What each is called elsewhere: by its number, in other countries, and by the names of makers.
const ALSO: [(&str, &'static str); 42] = [
    ("al6061", ecad_say::code("aluminum alu alloy 3.3211")), ("al7075", ecad_say::code("aluminum alu alloy 3.4365 ergal zicral")), ("al6082", ecad_say::code("aluminum alu alloy 3.2315")), ("al5083", ecad_say::code("aluminum alu alloy 3.3547 marine")), ("al2024", ecad_say::code("aluminum alu alloy dural 3.1355")), ("a380", ecad_say::code("aluminum alu alloy adc10 casting")),
    ("steel", ecad_say::code("1.0577 a572 mild structural")), ("s235", ecad_say::code("1.0038 a36 st37 mild structural")), ("c45", ecad_say::code("1.0503 1045 carbon")), ("42crmo4", ecad_say::code("1.7225 4140 alloy heat treated")), ("inox", ecad_say::code("1.4301 v2a aisi")), ("316l", ecad_say::code("1.4404 v4a aisi marine")), ("430", ecad_say::code("1.4016 aisi magnetic")), ("17-4", ecad_say::code("1.4542 630 hardened")),
    ("iron", ecad_say::code("gray grey gg25 class 35")), ("gjs400", ecad_say::code("nodular spheroidal ggg40")), ("brass", ecad_say::code("ms58 c36000 cuzn36pb3")), ("copper", ecad_say::code("cu-etp c11000")), ("bronze", ecad_say::code("phosphor c51000 cusn5")), ("ti2", ecad_say::code("3.7035")), ("ti64", ecad_say::code("3.7165 grade 5 tc4")), ("zamak", ecad_say::code("zamac casting zp3")), ("in718", ecad_say::code("nickel superalloy 2.4668")),
    ("petg", ecad_say::code("filament")), ("pla", ecad_say::code("filament")), ("abs", ecad_say::code("filament")), ("asa", ecad_say::code("filament")), ("pc", ecad_say::code("filament")), ("tpu", ecad_say::code("filament flexible rubber")), ("pa12", ecad_say::code("polyamide sls mjf powder")), ("resin", ecad_say::code("sla photopolymer")),
    ("pom", ecad_say::code("delrin hostaform polyoxymethylene")), ("pa6", ecad_say::code("polyamide")), ("pcm", ecad_say::code("lexan makrolon pc clear")), ("pmma", ecad_say::code("plexiglass plexiglas perspex pmma clear")), ("ptfe", ecad_say::code("teflon")), ("hdpe", ecad_say::code("pe")), ("silicone", ecad_say::code("flexible seal")), ("glass", ecad_say::code("window soda lime")), ("cfrp", ecad_say::code("cfk fiber composite epoxy laminate")), ("plywood", ecad_say::code("birch multiplex")), ("fr4", ecad_say::code("pcb g10")),
];
/// Every word that was typed is somewhere in what is known of it.
fn fits(m: &Material, find: &str) -> bool {
    let all = ecad_say::plain!("{} {} {} {} {}", m.name, shown(&called(m)), m.group.name(), shown(&Said::known(m.group.name())), ALSO.iter().find(|a| a.0 == m.id).map_or("", |a| a.1)).to_lowercase();
    find.to_lowercase().split_whitespace().all(|w| all.contains(w))
}
const NUMBERS: [&str; 8] = ["mat density", "mat strength", "mat stiffness", "mat thinning", "mat leads", "mat grows", "mat stores", "mat softens"];
fn amount(k: &str) -> Option<Amount> { NUMBERS.iter().position(|n| *n == k).map(|i| Amount::ALL[i]) }

impl App {
    /// The sheet with all materials, for some bodies or for the part.
    pub fn open_stock(&mut self, of: Vec<Name>) {
        (self.menu, self.ring, self.sheet) = (None, None, None);
        self.dirty = true;
        if self.asm().is_some() { self.tell(say!("A material belongs to a part. Open the part to change it, or give the component an appearance here"), Some((say!("Appearance"), act(App::open_wear)))); return; }
        self.close_wear();
        let Some(work) = self.here else { return };
        if self.work().is_none_or(|w| w.drawing() || w.tool.is_some()) { return; }
        (self.stock, self.right) = (Some(Stock { work, of, find: String::new(), edit: None, looks: false }), true);
        self.focus = Some(key("stock-find"));
        self.sized();
    }
    /// A digit typed while the materials are open belongs to their search.
    pub fn stock_digit(&mut self, k: &str) -> bool {
        if self.tool().is_some() { return false; }
        let Some(s) = &self.stock else { return false };
        if s.edit.is_none() && !s.looks { self.insert = Some((key("stock-find"), k.into())); self.dirty = true; }
        true
    }
    pub fn close_stock(&mut self) -> bool { self.dirty = true; self.stock.take().is_some() }
    /// One step back: from choosing the look to the numbers, from those to the list, from that out.
    pub fn stock_escape(&mut self) -> bool {
        self.dirty = true;
        match &mut self.stock { None => false, Some(s) if s.looks => { s.looks = false; true } Some(s) if s.edit.is_some() => { s.edit = None; true } Some(s) if !s.find.is_empty() => { s.find.clear(); self.refill = true; true } Some(_) => self.close_stock() }
    }
    /// It follows what is picked, and goes when it could not be about anything any more.
    pub fn stock_tick(&mut self) {
        let Some(s) = &self.stock else { return };
        let gone = self.work().is_none_or(|w| w.id != s.work || w.drawing() || w.tool.is_some() || w.asm.is_some());
        if gone || self.page().is_some() || self.paper().is_some() { self.close_stock(); return; }
        let (Some(w), Some(s)) = (self.work(), &self.stock) else { return };
        // while a part is tested its bodies are chosen on that page
        let bodies: Vec<Name> = w.sel.iter().filter_map(|p| match &p.what { Sel::Body(b) => Some(*b), Sel::Face(f) => w.find_face(f).map(|(b, _)| w.shown[b].solid.id), _ => None }).fold(vec![], |mut l, b| { if !l.contains(&b) { l.push(b); } l });
        let of = if self.test().is_some() || !w.sel.is_empty() && bodies.is_empty() { s.of.clone() } else if w.shown.len() < 2 { vec![] } else { bodies };
        let m = made(w, &of);
        // the list has the numbers as they are now, also after Undo
        let to = s.edit.as_ref().filter(|e| m.own() && **e != m.id).map(|e| (e.clone(), m.id.to_string()));
        let (other, shut) = (of != s.of, s.edit.is_some() && !m.own());
        if let Some((from, to)) = to.filter(|_| !other) {
            for l in &mut self.set.materials { if *l == from { l.clone_from(&to); } }
            if let Some(s) = &mut self.stock { s.edit = Some(to); }
            self.keep_settings();
            self.dirty = true;
        }
        if other || shut { if let Some(s) = &mut self.stock { (s.of, s.edit, s.looks) = (of, None, false); } self.dirty = true; }
    }
    fn stock_now(&self) -> Option<&'static Material> { let (w, s) = (self.work()?, self.stock.as_ref()?); Some(made(w, &s.of)) }
    fn stock_put(&mut self, m: &'static Material) {
        let Some(s) = &mut self.stock else { return };
        (s.edit, s.looks) = (None, false);
        let of = s.of.clone();
        self.set_material(&of, m.id);
    }
    /// A copy of the material that is on, with a name of its own, which then can be changed.
    fn stock_own(&mut self) {
        let Some(m) = self.stock_now().filter(|m| m.known()) else { return };
        let taken = |n: &str| self.set.materials.iter().any(|l| material(l).name == n);
        let name = (1..).map(|i| if i == 1 { ecad_say::plain!("My {}", m.name) } else { ecad_say::plain!("My {} {i}", m.name) }).find(|n| !taken(n)).unwrap_or_default();
        let Some(o) = m.called(&name) else { return };
        self.set.materials.push(o.id.into());
        self.keep_settings();
        self.stock_put(o);
        self.stock_edit();
        self.focus = Some(key("mat-name"));
    }
    fn stock_edit(&mut self) {
        let Some(m) = self.stock_now().filter(|m| m.own()) else { return };
        // one that came with a file is in the list from now on
        if !self.set.materials.iter().any(|l| l == m.id) { self.set.materials.push(m.id.into()); self.keep_settings(); }
        if let Some(s) = &mut self.stock { (s.edit, s.looks) = (Some(m.id.into()), false); }
        self.dirty = true;
    }
    /// Another version of an own material takes its place in the whole part.
    fn stock_swap(&mut self, to: Option<&'static Material>) {
        let (Some(from), Some(to)) = (self.stock_now(), to) else { return };
        self.alter(|p| { if p.material == from.id { p.material = to.id.into(); } for l in p.bodies.values_mut() { if l.material == from.id { l.material = to.id.into(); } } });
        let t = self.t;
        if let Some(w) = self.work_mut() { w.dress(t); w.paint(t, true); }
    }
    pub fn stock_info(&self, k: &str) -> Option<Info> {
        let (m, a) = (self.stock_now()?, amount(k)?);
        let (min, max) = a.range();
        Some(Info { value: a.of(m), sign: "", kind: if a == Amount::Softens { Kind::Count } else { Kind::Length }, min, max, sum: None, drives: None, name: a.says().0 })
    }
    pub fn stock_number(&mut self, k: &str, v: f64) { if let (Some(m), Some(a)) = (self.stock_now(), amount(k)) { self.stock_swap(m.with(a, v)); } }
    fn stock_look(&mut self, to: Option<Wear>) { if let (Some(m), Some(w)) = (self.stock_now(), to) { self.stock_swap(m.looking(w)); } }
    fn stock_drop(&mut self) {
        let Some(m) = self.stock_now() else { return };
        self.set.materials.retain(|l| l != m.id);
        self.keep_settings();
        if let Some(s) = &mut self.stock { (s.edit, s.looks) = (None, false); }
        self.tell(say!("{} is no longer in your list. This part keeps it", m.name), None);
    }
}
fn made(w: &Work, of: &[Name]) -> &'static Material { material(of.first().map_or(&w.part.material, |b| w.part.material_of(*b))) }

/// A ball that looks like the material, as everywhere where looks are chosen.
fn ball(t: T, m: &'static Material, side: f32) -> El {
    match m.look {
        Wear::Coat(c) => draw(move |b, n| b.cell(n.r, 0.0, crate::picture::BALLS, crate::picture::ball(c))).size(side, side),
        Wear::Paint(_) => row().size(side, side).justify(Put::Center).kid(row().size(side * 0.78, side * 0.78).round(side * 0.39).fill(swatch(m.id)).rim(1.0, t.edge())),
    }
}
fn says(m: &Material) -> Said { let (d, y) = (fmt(m.density, 2), wide(m.yields)); if m.care == app_doc::tables::Care::Brittle { say!("{d} g/cm³, breaks at {y} MPa") } else { say!("{d} g/cm³, holds {y} MPa") } }
/// What it is called: in the language of the window if it is one of the list, or else as the file or somebody named it.
pub fn called(m: &Material) -> Said { if m.own() { Said::name(m.name) } else { Said::known(m.name) } }

pub fn sheet(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let (w, s) = (a.work()?, a.stock.as_ref()?);
    if s.work != w.id { return None; }
    let m = made(w, &s.of);
    if s.edit.is_some() && m.own() { return Some(numbers(v, m, s.looks)); }
    let what = match &s.of[..] { [] => say!("What {} is made of", w.part.name), [b] => say!("What {} is made of", w.body_name(*b)), l => say!("What these {} bodies are made of", l.len()) };
    // the one that is on
    let open = crate::work::open_of(&w.part, &w.shown);
    let mut on = col().grow(1.0).kid(para(called(m), bold(), t.ink)).kid(para(if m.known() { says(m) } else { say!("The file does not say it. Until you choose, it has no weight") }, small(), t.ink3));
    if let Some(l) = m.like { on = on.kid(para(say!("Name and weight are those of the file. What it does not say counts like {l}", l = Said::known(l)), small(), t.ink3)); }
    if !m.known() && s.of.is_empty() && open < w.shown.len() { on = on.kid(para(say!("Goes to the {n} body without one. The others keep theirs|Goes to the {n} bodies without one. The others keep theirs", n = open), small(), t.ink3)); }
    let mut e = section(t, true).kid(row().gap(11.0).pads(2.0, 0.0, 6.0, 0.0).kid(ball(t, m, 38.0)).kid(on));
    let bodies: Vec<Name> = w.shown.iter().map(|q| q.solid.id).filter(|b| s.of.is_empty() || s.of.contains(b)).collect();
    // an appearance lies on it: a real finish goes with it, anything else hides what it is made of
    let worn: Vec<Wear> = bodies.iter().filter(|b| !s.of.is_empty() || w.part.look(**b).material.is_empty()).filter_map(|b| w.part.look(*b).wear()).collect();
    if let Some(first) = worn.first().copied() {
        let on = On::Bodies(bodies.clone());
        let same = worn.iter().all(|w| *w == first);
        let say = match m.finish(Some(first)) { Some(f) if same => say!("Finish: {}", f), _ if same => say!("Shows as {}", low(crate::wear::name(first))), _ => say!("Shows as was chosen for its bodies") };
        e = e.kid(row().min_h(30.0).gap(8.0).justify(Put::Between).kid(line(say, size(14.0), t.ink2)).kid(link(t, say!("Take it off"), act(move |a| a.wear_on(&on, None))).tip(say!("Take it off"), "", say!("It looks like its material again"))));
    }
    e = e.kid(row().min_h(30.0).gap(16.0).maybe(m.known().then(|| if m.own() { link(t, say!("Change it"), act(App::stock_edit)) } else { link(t, say!("Make your own"), act(App::stock_own)).tip(say!("Make your own"), "", say!("A copy with a name, numbers and a look that you can change")) }))
        .maybe((a.test().is_none() && !w.shown.is_empty()).then(|| { let of = s.of.clone(); link(t, say!("Finish or colour"), act(move |a| { a.close_stock(); if !of.is_empty() { for (i, b) in of.iter().enumerate() { a.pick(Sel::Body(*b), i > 0); } } else if a.wears().is_none() || !a.work().is_some_and(|w| w.sel.is_empty()) { a.pick_at(None, false); } a.open_wear(); })) })));
    // the list
    let first = found(a, w, &s.find).into_iter().flat_map(|g| g.1).next();
    let find = field(Field { text: s.find.clone(), hint: say!("Search, like 304 or nylon"), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(Rc::new(|s| act(move |a| { if let Some(q) = &mut a.stock { q.find.clone_from(&s); } a.dirty = true; }))), enter: Some(Rc::new(move |_| act(move |a| if let Some(m) = first.filter(|_| a.stock.as_ref().is_some_and(|s| !s.find.is_empty())) { a.stock_put(m); if let Some(s) = &mut a.stock { s.find.clear(); a.focus = Some(key("stock-find")); } a.refill = true; }))), leave: None, cancel: Some(act(|a| { a.stock_escape(); if a.stock.is_some() { a.focus = Some(key("stock-find")); } })) })
        .id("stock-find").h(34.0).grow(1.0);
    let mut l = section(t, false).kid(row().pads(0.0, 9.0, 0.0, 9.0).margin(8.0, 0.0, 2.0, 0.0).gap(8.0).round(R2).fill(t.field).ring(0.5, t.line).kid(icon("search", 17.0).ink(t.ink3)).kid(find));
    let groups = found(a, w, &s.find);
    if groups.is_empty() { l = l.kid(para(say!("Nothing in the list is called that. Take the one that is closest, then \"Make your own\"."), size(14.0), t.ink3).margin(10.0, 0.0, 0.0, 0.0)); }
    for (name, of) in groups {
        l = l.kid(label(t, &name));
        for q in of {
            let on = q.id == m.id;
            let r = row().id((name.english(), q.id)).min_h(42.0).pad(9.0, 3.0).margin(0.0, -9.0, 0.0, -9.0).gap(10.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.stock_put(q)))
                .kid(ball(t, q, 26.0)).kid(col().grow(1.0).kid(line(called(q), if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink })).kid(line(says(q), small(), t.ink3))).maybe(on.then(|| icon("check", 18.0).ink(t.blue_ink)));
            l = l.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover).press(t.press) });
        }
    }
    Some(frame(t, ("stock", false), vec![title(t, None, say!("Material"), Some(para(what, body(), t.ink2))), e, l], Some(done(t))))
}
fn done(t: T) -> El { row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| { a.close_stock(); })).grow(1.0)) }
/// In the middle of a sentence. A colour by its number stays as it is.
fn low(s: Said) -> Said { if s.starts_with("#") { s } else { s.inside() } }

/// The materials below their headings: those of this project and one's own first.
fn found(a: &App, w: &Work, find: &str) -> Vec<(Said, Vec<&'static Material>)> {
    let mut here: Vec<&'static Material> = vec![];
    let mut add = |p: &app_doc::Part| for id in std::iter::once(&p.material).chain(p.bodies.values().map(|l| &l.material)).filter(|m| !m.is_empty()) { let m = material(id); if m.known() && !here.iter().any(|h| h.id == m.id) { here.push(m); } };
    add(&w.part);
    for o in a.works.iter().filter(|o| o.asm.is_none()) { add(&o.part); }
    let own: Vec<&'static Material> = a.set.materials.iter().map(|l| material(l)).filter(|m| m.own()).collect();
    let mut l = vec![(say!("In use"), here), (say!("Your own"), own)];
    l.extend(Group::ALL.map(|g| (Said::known(g.name()), MATERIALS.iter().filter(|m| m.group == g).collect())));
    for g in &mut l { g.1.retain(|m| fits(m, find)); }
    // one that is looked for stands there once
    let now = a.stock.as_ref().map(|s| made(w, &s.of).id);
    if !find.trim().is_empty() || l[0].1.iter().all(|m| Some(m.id) == now) { l.remove(0); }
    l.retain(|g| !g.1.is_empty());
    // what is called like that stands before what only has to do with it: Copper before brass
    let q = find.trim().to_lowercase();
    if !q.is_empty() {
        let far = |m: &&'static Material| { let n = m.name.to_lowercase(); if n.starts_with(&q) { 0 } else if n.contains(&q) { 1 } else { 2 } };
        for g in &mut l { g.1.sort_by_key(far); }
        l.sort_by_key(|g| far(&g.1[0]));
    }
    l
}

/// The numbers and the look of an own material.
fn numbers(v: &V<'_>, m: &'static Material, looks: bool) -> El {
    let (a, t) = (v.a, v.t);
    let name = crate::view::paper::write_in(t, "mat-name", m.name, say!("Its name"), Put::Start, |a, s| { let m = a.stock_now().and_then(|m| m.called(&s)); a.stock_swap(m); });
    let e = section(t, true).kid(label(t, say!("Name"))).kid(name);
    let mut e = e.kid(row().min_h(36.0).margin(6.0, 0.0, 0.0, 0.0).gap(8.0).justify(Put::Between).kid(line(say!("Looks like"), body(), t.ink2)).kid(select(t, "mat-look", Some(crate::wear::dot(m.look)), &crate::wear::name(m.look), 30.0, move |a, _| { if let Some(s) = &mut a.stock { s.looks = !looks; } a.dirty = true; }).max_w(172.0)));
    if looks { e = e.kid(surfaces(v, Some(m.look), &Sheet { plain: ecad_say::Said::default(), paints: true, fits: None, set: App::stock_look })); }
    let mut n = section(t, false).kid(head(t, say!("Numbers")));
    for (k, a_) in NUMBERS.iter().zip(Amount::ALL) {
        let (name, unit, say) = a_.says();
        n = n.kid(row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(&name, body(), t.ink2)).kid(row().gap(5.0).kid(a.num(N::Own(k), "panel", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(t.ink3)))).tip(name, "", say));
    }
    let n = n.kid(para(say!("A change goes into this part and into your list. Other parts keep the numbers they have."), size(14.0), t.ink3).margin(8.0, 0.0, 0.0, 0.0));
    let more = section(t, false).kid(row().min_h(34.0).gap(16.0).kid(link(t, say!("Back to the list"), act(|a| { if let Some(s) = &mut a.stock { (s.edit, s.looks) = (None, false); } a.dirty = true; }))).kid(link(t, say!("Take it off your list"), act(App::stock_drop))));
    frame(t, ("stock", true), vec![title(t, None, called(m), Some(para(say!("A material of your own"), body(), t.ink2))), e, n, more], Some(done(t)))
}
