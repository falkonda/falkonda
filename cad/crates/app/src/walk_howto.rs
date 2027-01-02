//! Assembly instructions, used the way somebody at the desk would: opened, stepped through, changed by dragging, saved. Then somebody else
//! reads the pages, takes the parts one after the other in that order, and has to end up with the same thing.
use crate::asm::Asm;
use crate::asm::howto::{Page, Plan};
use crate::asm::howto_out::{To, make};
use crate::walk::Desk;
use app_build::plan::{Put, World};
use app_doc::app_joint::{CompId, Place, Vec3 as V3};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::file::{Project, What};
use app_doc::norms::{Norm, family};
use app_doc::steps::{Does, Simple};
use app_doc::Part;
use kern_math::{Transform, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize};

fn block(name: &str, at: [f64; 2], size: [f64; 3]) -> Part {
    let mut p = Part::new(name);
    p.material = "al6061".into();
    p.add(Does::Simple(Simple { x: at[0].into(), y: at[1].into(), w: size[0].into(), l: size[1].into(), h: size[2].into(), ..Simple::default() }));
    p
}
/// A tray with a motor in it, a lid on top of that, and two screws that stand on the lid.
fn housing() -> Project {
    let mut p = Project::new("Housing");
    let mut a = Assembly::new("Housing");
    let comp = |of| Comp { of: Of::Part(of), ..Comp::default() };
    let floor = p.add(What::Part(block("Floor", [0.0, 0.0], [80.0, 60.0, 5.0])));
    let wall = p.add(What::Part(block("Wall", [0.0, 0.0], [80.0, 4.0, 35.0])));
    let motor = p.add(What::Part(block("Motor", [0.0, 0.0], [40.0, 30.0, 25.0])));
    let lid = p.add(What::Part(block("Lid", [0.0, 0.0], [80.0, 60.0, 3.0])));
    let mut s = Part::new("Cap screw M3 × 8");
    let mut n = Norm::new(family("iso4762").unwrap());
    (n.size, n.len) = ("M3".into(), 8.0.into());
    s.add(Does::Norm(n));
    let screw = p.add(What::Part(s));
    a.insert("Floor", comp(floor), Place::HOME);
    for y in [-28.0, 28.0] { a.insert("Wall", comp(wall), Place::shift(0.0, y, 5.0)); }
    a.insert("Motor", comp(motor), Place::shift(0.0, 0.0, 5.0));
    a.insert("Lid", comp(lid), Place::shift(0.0, 0.0, 40.0));
    for x in [-35.0, 35.0] { a.insert("Cap screw M3 × 8", comp(screw), Place::shift(x, 28.0, 43.0)); }
    p.add(What::Assembly(a));
    p
}
impl Desk {
    fn joined(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn steps_page(&self) -> &Page { self.app().howto().expect("the page is not open") }
    fn order(&self) -> Arc<Plan> { self.steps_page().plan.clone().unwrap_or_else(|| panic!("there is no order: {}", self.told())) }
    fn titles(&self) -> Vec<String> { self.order().parts.iter().flat_map(|p| &p.pages).map(|p| p.title.clone()).collect() }
    fn opened(name: &str, p: &Project) -> Self {
        let mut d = Self::new(name);
        std::fs::create_dir_all(&d.home).unwrap();
        let f = d.home.join("it.cad");
        p.clone().save_to(&f).unwrap();
        d.go(&format!("open {}; wait 1500", f.display()));
        d
    }
    /// Shows the largest assembly of what is open, and its instructions.
    fn instructions(&mut self) -> &mut Self {
        let to = self.app().works.iter().filter(|w| w.asm.is_some()).max_by_key(|w| w.asm.as_ref().map_or(0, |a| a.doc.mech.components().len())).map(|w| w.id);
        self.s.f.app.go(to);
        self.go("wait 1000");
        // in a full bar it stands under More
        if !self.says("Assembly instructions") { self.go("click More; wait 300"); }
        self.go("click Assembly instructions; wait 1500");
        self
    }
    /// Where a step stands in the list.
    fn step_row(&self, title: &str) -> app_ui::geom::Rect { self.s.f.ui.tree.n.iter().filter_map(|e| if let app_ui::el::Kind::Text(q) = &e.kind && q.spans.iter().map(|s| s.text.as_str()).collect::<String>() == title && e.r.x > 1200.0 { Some(e.r) } else { None }).last().unwrap_or_else(|| panic!("{title} is not in the list")) }
}

#[test]
fn a_housing_step_by_step() {
    let mut d = Desk::opened("howto-housing", &housing());
    d.instructions();
    assert_eq!(d.titles(), ["Begin with Floor", "Motor", "2 × Wall", "Lid"].map(String::from), "{}", d.app().howto_told().unwrap());
    let told = d.app().howto_told().unwrap();
    assert!(told.contains("Tools: Hex key 2.5 mm") && told.contains("Fasten with 2 × Cap screw M3 × 8"), "{told}");
    // only what is there already shows, and it begins with the first
    let seen = |d: &Desk| d.app().work().unwrap().scene.items.iter().filter(|i| i.visible).count();
    assert_eq!(seen(&d), 1);
    assert!(d.says("Step 1 of 4") && d.says("Save as PDF"));
    d.go("key Right; wait 800");
    assert_eq!(seen(&d), 2);
    // it stands above its place, and comes down when it plays
    let high = |d: &Desk| d.app().work().unwrap().scene.items[3].place.point(Vec3::ZERO).z;
    assert!(high(&d) > 10.0);
    d.go("key Space; wait 9000");
    assert!((high(&d) - 5.0).abs() < 1e-9 && seen(&d) == 7, "{} {}", high(&d), seen(&d));
    // a click on a part leads to its step
    let c = d.joined().doc.mech.components()[3].id;
    d.s.f.app.asm_pick(Some(crate::asm::On::Comp(c)), false);
    assert_eq!(d.steps_page().at, (0, 1));
    d.go("key Esc; wait 800");
    assert!(d.app().howto().is_none() && seen(&d) == 7 && !d.says("Save as PDF"));
}
/// A cable comes last: it is named, and not drawn through what is not there yet.
/// What the boards look like is drawn beside their bodies. It waits for its step too, and what comes in from above is seen whole.
#[test]
fn a_board_waits_for_its_step() {
    let mut d = Desk::new("howto-boards");
    d.bring_case();
    d.instructions();
    let n = d.order().parts[0].pages.len();
    assert!(n == 4, "{:?}", d.titles());
    for k in 0..n {
        let w = d.app().work().unwrap();
        assert_eq!(w.drawn.len(), 2);
        for (i, r) in &w.drawn { let on = w.scene.items[*i].visible; assert!(w.scene.items[r.clone()].iter().all(|q| q.visible == on), "step {}: a board shows before it is there", k + 1); }
        let on = w.drawn.iter().filter(|q| w.scene.items[q.0].visible).count();
        assert!(k > 0 || on == 0, "{on} boards at the beginning");
        let (wide, high) = (f64::from(w.room.w), f64::from(w.room.h));
        let (b, eye) = (w.scene.bounds(), w.eye());
        for i in 0..8 { let p = Vec3::new(if i & 1 == 0 { b.min.x } else { b.max.x }, if i & 2 == 0 { b.min.y } else { b.max.y }, if i & 4 == 0 { b.min.z } else { b.max.z }); let (x, y, _) = eye.project(p); assert!(x > 0.0 && y > 0.0 && x < wide && y < high, "step {}: {x:.0} {y:.0} lies outside", k + 1); }
        d.go("key Right; wait 1500");
    }
}
#[test]
fn a_cable_comes_last() {
    let mut d = Desk::cabled("howto-cable");
    let (name, drawn) = (d.joined().doc.cables.values().next().unwrap().name.clone(), |d: &Desk| d.joined().cables.shown().count());
    assert_eq!(drawn(&d), 1);
    d.instructions();
    assert_eq!(drawn(&d), 0);
    let p = d.order();
    let all: Vec<&app_build::show::Page> = p.parts.iter().flat_map(|p| &p.pages).collect();
    let said: Vec<bool> = all.iter().map(|p| p.words.iter().any(|w| w.contains(&format!("Then put in {name}")))).collect();
    assert!(said.iter().rev().enumerate().all(|(i, s)| *s == (i == 0)), "{}", d.app().howto_told().unwrap());
    d.go("key Esc; wait 800");
    assert_eq!(drawn(&d), 1);
}
#[test]
fn a_step_is_dragged_and_told_when_it_does_not_get_in() {
    let mut d = Desk::opened("howto-drag", &housing());
    d.instructions();
    assert!(d.joined().doc.howto.none());
    // the lid before the motor
    let (lid, motor) = (d.step_row("Lid"), d.step_row("Motor"));
    d.go(&format!("drag {} {} 0 {}; wait 1500", lid.mid().x, lid.mid().y, motor.mid().y - lid.mid().y));
    assert_eq!(d.titles(), ["Begin with Floor", "Lid", "Motor", "2 × Wall"].map(String::from), "{}", d.told());
    assert!(!d.joined().doc.howto.none() && d.says("You changed this order"));
    d.go("click Motor#1; wait 800");
    d.s.f.app.howto_go((0, 2), false);
    d.go("wait 800");
    let said = d.app().howto_told().unwrap();
    assert!(!said.contains("Careful") || d.says("Find a place for it"), "{said}");
    // back, and once more
    d.go("key Ctrl Z; wait 1000");
    assert_eq!(d.titles()[1], "Motor");
    d.go("key Ctrl Y; wait 1000");
    assert_eq!(d.titles()[1], "Lid");
    // it is in the file
    let q = Project::read(&d.app().project().write()).unwrap();
    let a = q.items.iter().find_map(|i| i.assembly()).unwrap();
    assert_eq!(a.howto, d.joined().doc.howto);
    d.go("click Work it out anew; wait 1000");
    assert!(d.joined().doc.howto.none() && d.titles()[1] == "Motor");
    // words and a view of one's own
    d.s.f.app.howto_go((0, 3), false);
    d.s.f.app.howto_say(0, 3, |q| q.note = "Hand tight".into());
    d.go("wait 1000; click Use this view; wait 1000");
    let k = &d.joined().doc.howto.built[0].steps[3];
    assert!(k.note == "Hand tight" && k.view.is_some(), "{k:?}");
    assert!(d.app().howto_told().unwrap().contains("Hand tight"));
    // the screws get a step of their own, and go back into the one before
    d.go("click Split; wait 300; click 2 × Cap screw M3 × 8 in a step of its own; wait 1000");
    assert_eq!(d.titles().len(), 5, "{:?}", d.titles());
    d.s.f.app.howto_go((0, 4), false);
    d.go("wait 500; click Join with the one before; wait 1000");
    assert_eq!(d.titles().len(), 4);
    // a part that is put in later finds its step by itself
    let motor = d.joined().doc.mech.components()[3].id;
    let two = d.s.f.app.asm_edit(|a| Ok(a.copy(motor, V3::new(0.0, 0.0, 0.0)))).flatten().unwrap();
    d.s.f.app.asm_edit(|a| a.mech.set_place(two, Place::shift(0.0, 0.0, 60.0)).map_err(|e| e.why));
    d.go("wait 1500");
    let p = d.order();
    assert!(p.ways.iter().flatten().flatten().all(|w| w.through.is_empty()) && p.ids.iter().any(|i| i.0 == two.number()));
}
#[test]
fn it_is_blocked_and_a_place_is_found() {
    // four walls, so that the motor only gets in from above
    let mut p = housing();
    let end = p.add(What::Part(block("End", [0.0, 0.0], [4.0, 52.0, 35.0])));
    let Some(What::Assembly(a)) = p.items.iter_mut().map(|i| &mut i.what).find(|w| matches!(w, What::Assembly(_))) else { panic!() };
    for x in [-38.0, 38.0] { a.insert("End", Comp { of: Of::Part(end), ..Comp::default() }, Place::shift(x, 0.0, 5.0)); }
    let mut d = Desk::opened("howto-mend", &p);
    d.instructions();
    let t = d.titles();
    let (m, l) = (t.iter().position(|t| t == "Motor").unwrap(), t.iter().position(|t| t == "Lid").unwrap());
    assert!(m < l && l + 1 == t.len(), "{t:?}");
    d.s.f.app.howto_shift(0, m, l);
    d.go("wait 1500");
    d.s.f.app.howto_go((0, l), false);
    d.go("wait 800");
    assert!(d.says("Find a place for it"), "{}", d.app().howto_told().unwrap());
    d.go("click Find a place for it; wait 1500");
    let p = d.order();
    assert!(p.ways.iter().flatten().flatten().all(|w| w.through.is_empty()), "{}", d.app().howto_told().unwrap());
}

// ---- five public assemblies ----

/// A line of a page: how many of what, and from where.
#[derive(Debug, PartialEq)]
struct Read { count: usize, name: String, from: Option<Vec3> }
#[derive(Debug)]
struct Sheet { chapter: String, times: usize, takes: Vec<Read> }
const WAYS: [(&str, Vec3); 6] = [("from above", Vec3::Z), ("from below", Vec3 { x: 0.0, y: 0.0, z: -1.0 }), ("from the left", Vec3 { x: -1.0, y: 0.0, z: 0.0 }), ("from the right", Vec3::X), ("from behind", Vec3::Y), ("from the front", Vec3 { x: 0.0, y: -1.0, z: 0.0 })];
fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> { let i = s.find(a)? + a.len(); let j = s[i..].find(b)? + i; Some(&s[i..j]) }
fn plain(s: &str) -> String { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&") }
/// Reads the page for the browser like somebody who has nothing else.
fn read(html: &str) -> Vec<Sheet> {
    let mut out = vec![];
    let (mut chapter, mut times) = (String::new(), 1);
    for s in html.split("<section class=\"").skip(1) {
        if let Some(h) = s.strip_prefix("chapter\">") {
            chapter = plain(between(h, "<h2>", "</h2>").unwrap().split_once(": ").unwrap().1);
            times = between(h, "<p class=\"times\">Make ", " of these").map_or(1, |n| n.parse().unwrap());
        } else if s.starts_with("step\"") {
            let list = between(s, "<ul class=\"parts\">", "</ul>").unwrap();
            let say = plain(between(s, "<div class=\"say\">", "</div>").unwrap());
            // what is said about this one ends with the sentence or with the next one
            let from = |name: &str| { let i = say.find(name)? + name.len(); let end = say[i..].find(['.', ',', '×']).map_or(say.len(), |e| i + e); WAYS.iter().find(|w| say[i..end].contains(w.0)).map(|w| w.1) };
            let takes = list.split("<li").skip(1).map(|l| Read { count: between(l, "<b>", " ×</b>").unwrap().parse().unwrap(), name: plain(between(l, "<span class=\"name\">", "</span>").unwrap()), from: None }).map(|r| Read { from: from(&r.name), ..r }).collect();
            out.push(Sheet { chapter: chapter.clone(), times, takes });
        }
    }
    out
}
/// Nobody goes through anybody on the way in, looked at step by step, and each comes once.
fn sound(w: &World, p: &Plan) -> usize {
    let mut looks = 0;
    for (c, ch) in p.chapters.iter().enumerate() {
        let mut there: Vec<usize> = vec![];
        for (s, ws) in ch.steps.iter().zip(&p.ways[c]) { for (q, way) in s.puts.iter().zip(ws) {
            let u = World::units_of(&p.chapters, *q);
            let name = |i: usize| &w.units[i].name;
            assert!(way.through.is_empty(), "{} goes through {:?}", name(u[0]), way.through.iter().map(|i| name(*i)).collect::<Vec<_>>());
            let hit = w.runs_into(&u, way, &there, 40);
            assert!(hit.is_empty(), "{:?}", hit.iter().map(|h| (name(h.0), name(h.1), h.2)).collect::<Vec<_>>());
            looks += u.len() * there.len();
            there.extend(u);
        } }
    }
    let mut all = World::units_of(&p.chapters, Put::Chapter(p.chapters.len() - 1));
    all.sort_unstable();
    assert_eq!(all, (0..w.units.len()).collect::<Vec<_>>());
    looks
}
/// The whole way: the order, the pages, and somebody who builds it in the window from them.
fn built_from_its_pages(d: &mut Desk) {
    let begun = std::time::Instant::now();
    d.instructions();
    let p = d.order();
    let t = begun.elapsed();
    println!("{}", d.app().howto_told().unwrap());
    let looks = sound(&p.world, &p);
    let html = String::from_utf8(make(&p, To::Html, false, &AtomicUsize::new(0), &AtomicBool::new(false)).unwrap()).unwrap();
    if let Some(f) = std::env::var_os("SHOW") { let f = PathBuf::from(f); let n = crate::files::safe(&p.title); std::fs::write(f.join(format!("{n}.html")), &html).unwrap(); std::fs::write(f.join(format!("{n}.pdf")), make(&p, To::Pdf, false, &AtomicUsize::new(0), &AtomicBool::new(false)).unwrap()).unwrap(); }
    let sheets = read(&html);
    assert_eq!(sheets.len(), p.steps());
    // an empty assembly beside it, and all parts still in their box
    let old = d.app().here;
    let was = d.joined().doc.clone();
    let mut stock: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for u in 0..p.world.units.len() { stock.entry(p.story().name(Put::Unit(u))).or_default().push(u); }
    let id = d.s.f.app.add_assembly(Assembly::new("Built from the pages"));
    d.s.f.app.go(Some(id));
    d.go("wait 300");
    let mut made: BTreeMap<String, Vec<Vec<usize>>> = BTreeMap::new();
    let mut now: Vec<usize> = vec![];
    let mut placed: BTreeMap<usize, Vec<CompId>> = BTreeMap::new();
    let (mut chapter, mut taken, mut moves) = (String::new(), 0, 0);
    for (i, s) in sheets.iter().enumerate() {
        if s.chapter != chapter { chapter.clone_from(&s.chapter); now.clear(); }
        for r in &s.takes {
            // something that was built before lies ready, once for each time it was made
            let units: Vec<Vec<usize>> = if let Some(l) = made.get_mut(&r.name).filter(|l| !l.is_empty()) { (0..r.count).map(|_| l.remove(0)).collect() } else {
                let l = stock.get_mut(&r.name).unwrap_or_else(|| panic!("page {} asks for {}, and there is none", i + 1, r.name));
                assert!(l.len() >= r.count * s.times, "page {} asks for {} × {}, and {} are left", i + 1, r.count, r.name, l.len());
                // the ones that belong to this place, as the drawing shows them
                let here: Vec<usize> = { let g = p.parts.iter().flat_map(|q| q.pages.iter().map(move |g| (q, g))).nth(i).unwrap(); p.chapters[g.0.chapter].steps[g.1.step].puts.iter().filter_map(|q| if let Put::Unit(u) = q { Some(*u) } else { None }).filter(|u| l.contains(u)).take(r.count).collect() };
                assert_eq!(here.len(), r.count, "page {}: {}", i + 1, r.name);
                l.retain(|u| !here.contains(u));
                here.into_iter().map(|u| vec![u]).collect()
            };
            for us in units {
                for u in &us { if !placed.contains_key(u) { placed.insert(*u, d.take_one(&was, &p, *u)); taken += 1; } }
                // it comes from where the page says, and the window sees nothing in its way
                if let (Some(from), false) = (r.from, now.is_empty()) { if d.comes_in(&us, &now, &placed, &p, from) { moves += 1; } }
                now.extend(us);
            }
        }
        // the last page of a thing: it lies ready
        if sheets.get(i + 1).is_none_or(|n| n.chapter != s.chapter) {
            made.entry(s.chapter.clone()).or_default().push(now.clone());
            // and the others that are built just like it
            let part = &p.parts.iter().scan(0, |n, q| { *n += q.pages.len(); Some((*n, q)) }).find(|q| i < q.0).unwrap().1;
            for c in part.alike.iter().skip(1) { let us = World::units_of(&p.chapters, Put::Chapter(*c)); for u in &us { let n = p.story().name(Put::Unit(*u)); stock.get_mut(&n).unwrap().retain(|q| q != u); placed.insert(*u, d.take_one(&was, &p, *u)); taken += 1; } made.entry(p.chapters[*c].name.clone()).or_default().push(us); }
        }
    }
    d.go("wait 1500");
    assert!(stock.values().all(Vec::is_empty), "left in the box: {:?}", stock.iter().filter(|s| !s.1.is_empty()).map(|s| (s.0, s.1.len())).collect::<Vec<_>>());
    assert_eq!(taken, p.world.units.len());
    // it is the same thing: as much of everything, at the same places
    let (new, old) = (d.joined().bounds(None), d.app().works.iter().find(|w| Some(w.id) == old).unwrap().asm.as_ref().unwrap());
    let all = p.world.boxes.iter().fold(kern_math::Aabb3::EMPTY, |a, b| a.union(*b));
    assert!((new.min - all.min).norm() < 1e-3 && (new.max - all.max).norm() < 1e-3, "{new:?} {all:?}");
    let (a, b) = (d.joined().mass(None), old.mass(None));
    let hidden: f64 = old.pieces.iter().enumerate().filter(|(i, _)| p.units[*i].is_none()).map(|(_, q)| q.is().volume).sum();
    assert!((a.0 + hidden - b.0).abs() < 1e-6 * b.0.max(1.0), "{} {} {hidden}", a.0, b.0);
    println!("{}: {} parts in {} steps, order in {:.1} s, {looks} pairs looked at on their way, {moves} moves in the window", p.title, taken, p.steps(), t.as_secs_f64());
}
impl Desk {
    /// Takes one part out of the box and puts it to its place in the assembly that is open.
    fn take_one(&mut self, was: &Assembly, p: &Plan, u: usize) -> Vec<CompId> {
        let old = self.app().works.iter().find(|w| w.asm.as_ref().is_some_and(|a| a.doc.mech.components().len() == was.mech.components().len() && a.doc.name == was.name && a.pieces.len() == p.units.len())).unwrap().asm.as_ref().unwrap();
        // something that comes ready made is several of them
        let mut seen: Vec<(CompId, crate::asm::Which, Transform)> = vec![];
        let own: Vec<(Comp, Transform)> = old.pieces.iter().enumerate().filter(|q| p.units[q.0] == Some(u)).filter_map(|(_, q)| {
            if seen.iter().any(|s| s.0 == q.comp && s.1 == q.which && s.2 == q.local) { return None; }
            seen.push((q.comp, q.which, q.local));
            Some((Comp { of: Of::Part(q.which.0), row: q.which.1, only: q.only, ..Comp::default() }, q.local.then(&old.doc.mech.world(q.comp).transform())))
        }).collect();
        let name = p.world.units[u].name.clone();
        self.s.f.app.asm_edit(move |d| Ok(own.into_iter().map(|(comp, t)| d.insert(&name, comp, Place::from_transform(&t).unwrap())).collect())).unwrap()
    }
    /// Moves it in along the way the page names, and the window's own "Stop at contact" looks whether it touches what is there. `false`
    /// for a way with a corner in it, or aslant: the page draws that, and does not say it in words.
    fn comes_in(&mut self, us: &[usize], there: &[usize], placed: &BTreeMap<usize, Vec<CompId>>, p: &Plan, from: Vec3) -> bool {
        let Some(w) = p.chapters.iter().zip(&p.ways).flat_map(|(c, w)| c.steps.iter().zip(w)).flat_map(|(s, w)| s.puts.iter().zip(w)).find(|(q, _)| World::units_of(&p.chapters, **q) == us).map(|q| q.1) else { return false };
        if w.legs.len() != 1 || w.last().normalized().is_none_or(|d| d.dot(from) < 0.999) { return false; }
        let all: BTreeSet<CompId> = us.iter().flat_map(|u| placed[u].clone()).collect();
        let rest: BTreeSet<CompId> = there.iter().flat_map(|u| placed[u].clone()).collect();
        let home = self.joined().doc.mech.clone();
        let put = |d: &mut Self, k: f64| {
            let by = w.last() * k;
            let to: Vec<(CompId, Place)> = all.iter().map(|c| { let h = home.world(*c); (*c, Place { at: h.at + V3::new(by.x, by.y, by.z), ..h }) }).collect();
            d.s.f.app.asm_edit(|a| { for (c, to) in to { a.mech.set_place(c, to).map_err(|e| e.why)?; } Ok(()) }).unwrap();
        };
        let hits = |d: &Self, was: &app_doc::app_joint::Assembly, before: &BTreeSet<(usize, usize)>| { let mut l = before.clone(); while let Some(h) = d.joined().runs_into(was, &l) { l.insert(h); } l };
        // a ring springs over the edge of its groove, and the window takes everything for stiff
        let springs: BTreeSet<CompId> = placed.iter().filter(|q| p.world.units[*q.0].bite.is_some_and(|b| b.deep > 3.0)).flat_map(|q| q.1.clone()).collect();
        // a thread in its hole overlaps at its place already
        put(self, 1.0);
        let away = self.joined().doc.mech.clone();
        put(self, 0.0);
        let own = hits(self, &away, &BTreeSet::new());
        // a belt that is drawn into its wheel is in all bodies of that wheel
        let two = |a: &Asm, h: &(usize, usize)| { let (x, y) = (a.pieces[h.0].comp, a.pieces[h.1].comp); (x.min(y), x.max(y)) };
        let known: BTreeSet<(CompId, CompId)> = own.iter().map(|h| two(self.joined(), h)).collect();
        for k in [0.8, 0.4, 0.15, 0.04] {
            put(self, k);
            let a = self.joined();
            let new: Vec<String> = hits(self, &home, &own).difference(&own).filter(|h| !known.contains(&two(a, h))).map(|h| [a.pieces[h.0].comp, a.pieces[h.1].comp]).filter(|c| c.iter().any(|c| all.contains(c)) && c.iter().any(|c| rest.contains(c)) && !c.iter().any(|c| springs.contains(c))).map(|c| c.map(|c| a.doc.mech.component(c).map_or(String::new(), |c| c.name.clone())).join(" and ")).collect();
            assert!(new.is_empty(), "in the window, {:.1} mm before its place: {new:?}", w.last().norm() * k);
        }
        put(self, 0.0);
        true
    }
}
fn file(name: &str) -> Option<PathBuf> { let f = PathBuf::from(std::env::var_os("HOWTO_FILES")?).join(name); f.is_file().then_some(f) }

#[test]
fn the_barrier_is_built_from_its_pages() {
    let mut d = Desk::new("howto-barrier");
    // the program saves into what it opens, so it gets a copy
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/barrier");
    std::fs::create_dir_all(&d.home).unwrap();
    for f in ["barrier.cad", "barrier.kicad_pcb", "barrier.kicad_pro", "barrier.kicad_sch"] { std::fs::copy(from.join(f), d.home.join(f)).unwrap(); }
    let f = d.home.join("barrier.cad");
    d.go(&format!("open {}; wait 1500", f.display()));
    built_from_its_pages(&mut d);
}
/// The other four are large and public, and not in this repository: `HOWTO_FILES` names a folder with them (docs/ASSEMBLY.md says which).
fn public(name: &str) {
    let Some(from) = file(&format!("{name}.cad")).or_else(|| file(&format!("{name}.stp"))) else { return };
    let mut d = Desk::new(&format!("howto-{name}"));
    std::fs::create_dir_all(&d.home).unwrap();
    let f = d.home.join(from.file_name().unwrap());
    std::fs::copy(from, &f).unwrap();
    d.go(&format!("open {}; wait 1500", f.display()));
    if d.app().works.iter().all(|w| w.asm.is_none()) { d.s.f.app.assembly_of_bodies(); d.go("wait 1500"); }
    built_from_its_pages(&mut d);
}
#[test]
fn a_public_belt_tensioner() { public("timing_assembly_tensioner"); }
#[test]
fn a_public_sprocket_slide() { public("sprocket_slide_tensioner"); }
#[test]
fn a_public_belt_drive() { public("Task_Board_belt_drive_Assembled"); }
#[test]
fn a_public_task_board() { public("taskboard_5_assembly"); }
#[test]
fn a_public_bracket() { public("as1"); }
/// Prints how deep two parts stand in each other along the axes, to see why something does not get in.
#[test]
fn why() {
    let Ok(n) = std::env::var("WHY") else { return };
    let from = file(&n).unwrap();
    let mut d = Desk::new("howto-why");
    std::fs::create_dir_all(&d.home).unwrap();
    let f = d.home.join(from.file_name().unwrap());
    std::fs::copy(from, &f).unwrap();
    d.go(&format!("open {}; wait 1500", f.display()));
    if d.app().works.iter().all(|w| w.asm.is_none()) { d.s.f.app.assembly_of_bodies(); d.go("wait 1500"); }
    let clock = std::time::Instant::now();
    d.instructions();
    let p = d.order();
    println!("{}\nin {:.1} s", d.app().howto_told().unwrap(), clock.elapsed().as_secs_f64());
    if std::env::var_os("QUICK").is_some() { return; }
    let w = &p.world;
    for (i, u) in w.units.iter().enumerate() { let s = w.boxes[i].size(); if std::env::var_os("FACES").is_some() { for b in &u.bodies { println!("   {:?}", b.skin.under.iter().take(12).collect::<Vec<_>>()); } } println!("{i} {} fix {} bodies {} box {:.2} {:.2} {:.2} at {:?}", u.name, u.fix, u.bodies.len(), s.x, s.y, s.z, w.boxes[i].center()); }
    let mut there: Vec<usize> = vec![];
    for (c, ch) in p.chapters.iter().enumerate() { for (s, ws) in ch.steps.iter().zip(&p.ways[c]) { for (q, way) in s.puts.iter().zip(ws) {
        for u in World::units_of(&p.chapters, *q) {
            let hit = w.runs_into(&[u], way, &there, 40);
            let asked: Vec<usize> = std::env::var("PAIR").ok().map_or(vec![], |q| there.iter().copied().filter(|o| { let (a, b) = q.split_once('+').unwrap(); let n = [&w.units[u].name, &w.units[*o].name]; n.iter().any(|n| n.contains(a)) && n.iter().any(|n| n.contains(b)) }).collect());
            for o in way.through.iter().copied().chain(hit.iter().map(|h| h.1)).chain(asked).collect::<BTreeSet<_>>() { for x in [Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y].into_iter().chain(way.legs.last().and_then(|l| l.normalized())) {
                let deep: Vec<String> = [0.0, 0.05, 0.2, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0].iter().map(|t| w.units[u].bodies.iter().flat_map(|a| w.units[o].bodies.iter().filter_map(move |b| a.depth(b, x * *t, false))).map(|d| d.0).fold(0.0, f64::max)).map(|d| format!("{d:.3}")).collect();
                println!("{} in {} along {:.2} {:.2} {:.2}: {}", w.units[u].name, w.units[o].name, x.x, x.y, x.z, deep.join(" "));
            } }
            there.push(u);
        }
    } } }
}
