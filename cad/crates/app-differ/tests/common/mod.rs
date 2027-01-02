//! A project with everything in it, and changes to it as people make them. Each change knows how to tell whether it is still there.
#![allow(dead_code)]
use app_differ::{At, Kind};
use app_doc::assembly::{Comp, Of, Pose};
use app_doc::howto::{Built, Goes};
use app_doc::names::Side;
use app_doc::remark::Remark;
use app_doc::sets::GearSet;
use app_doc::steps::*;
use app_doc::{Assembly, Body, BodyLook, Cable, Edge, Face, Param, Part, Project, Wear, What, part, trial};
use app_joint::{CompId, Connector, JointId, Kind as Joins, Place, Vec3};
use app_sketch::{ConId, ConKind, EntityId, Place as On2, Point2, PointId};
use std::sync::Arc;

pub struct Dice(pub u64);
impl Dice {
    pub fn next(&mut self) -> u64 { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); self.0 >> 33 }
    pub fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }
    pub fn size(&mut self) -> f64 { 1.0 + self.below(4000) as f64 / 100.0 }
}

pub fn project() -> Project {
    let mut p = Project::read(include_str!("../../../app-doc/assets/upper-link.cad")).expect("the example");
    {
        let q = p.items[0].part_mut().unwrap();
        // a sketch that is free to be drawn in
        let mut k = app_sketch::Sketch::new();
        let c: Vec<PointId> = [(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)].into_iter().map(|(x, y)| k.add_point(Point2::new(x + 200.0, y)).unwrap()).collect();
        let l: Vec<EntityId> = (0..4).map(|i| k.line(c[i], c[(i + 1) % 4]).unwrap()).collect();
        for (i, e) in l.iter().enumerate() { k.add(if i % 2 == 0 { ConKind::Level(app_sketch::Span::Line(*e)) } else { ConKind::Upright(app_sketch::Span::Line(*e)) }).unwrap(); }
        k.add(ConKind::Len(l[0]).sum(30.0, "thick + 10").name("plate_wide")).unwrap();
        k.add(ConKind::Len(l[1]).value(20.0)).unwrap();
        k.circle(On2::At(Point2::new(215.0, 10.0)), 4.0).unwrap();
        q.params.push(Param { id: "spare".into(), v: 7.0.into(), note: String::new() });
        q.now = q.steps.len();
        let s = q.add(Does::Sketch(Sketch { draw: Drawing(k), texts: vec![Lettering { id: 1, on: 0, words: "up {thick}".into(), ..Lettering::default() }], ..Sketch::default() }));
        let e = q.add(Does::Extrude(Extrude { of: s, shapes: vec![Region { lines: l.iter().map(|l| l.number()).collect(), at: [200.5, 0.5] }], h: "wall".into(), result: Blend::New, ..Extrude::default() }));
        q.add(Does::Pattern(Pattern { what: vec![5], how: Array::Grid(Grid::default()), skip: vec![(1, 0)], ..Pattern::default() }));
        q.set_look(Body { step: e, piece: 0 }, BodyLook { name: "Plate".into(), ..BodyLook::default() });
        q.set_face(Face { step: 2, side: Side::End(1), copy: 0, comp: 0, near: [0.0; 3] }, Some(Wear::Paint([200, 30, 30])));
        let id = q.trial.id();
        q.charts.push(app_doc::metal::Chart { name: "Shop".into(), rows: [30.0, 90.0].map(|angle| app_doc::metal::Sample { r: 2.0, angle, v: 1.0 }).to_vec(), ..Default::default() });
        q.trial.holds.push(trial::Hold { id, faces: vec![Face { step: 5, side: Side::Bore, copy: 0, comp: 0, near: [0.0; 3] }], grip: trial::Grip::Fixed });
        let id = q.trial.id();
        q.trial.case_mut().loads.push(trial::Load { id, faces: vec![Face { step: 6, side: Side::Bore, copy: 0, comp: 0, near: [0.0; 3] }], ..trial::Load::default() });
        let mut s = app_paper::Sheet::new(app_paper::Paper::A3, false);
        s.title.title = "Link".into();
        let v = s.add(app_paper::What::From(app_paper::Look::ABOVE), kern_math::Vec2::new(120.0, 120.0));
        s.add(app_paper::What::From(app_paper::Look::FRONT), kern_math::Vec2::new(120.0, 220.0));
        s.measure(v, app_paper::Measure::Diameter { of: app_paper::Ref { body: 2 << 32, part: app_paper::Part::Rim, id: 77, near: Vec3::X } });
        q.sheets.push(Arc::new(s));
    }
    let block = |p: &mut Project, name: &str, w: f64| { let mut q = Part::new(name); q.add(Does::Simple(Simple { w: w.into(), ..Simple::default() })); p.add(What::Part(q)) };
    let (base, arm) = (block(&mut p, "Base", 80.0), block(&mut p, "Arm", 120.0));
    { let q = p.item_mut(arm).unwrap().part_mut().unwrap(); q.params.push(Param { id: "wide".into(), v: 5.0.into(), note: String::new() }); q.add_variant(None); }
    let mut a = Assembly::new("Robot");
    let b = a.insert("Base", Comp { of: Of::Part(base), ..Comp::default() }, Place::HOME);
    let c = a.insert("Arm", Comp { of: Of::Part(arm), ..Comp::default() }, Place::shift(100.0, 0.0, 0.0));
    a.insert("Loose arm", Comp { of: Of::Part(arm), ..Comp::default() }, Place::shift(0.0, 300.0, 0.0));
    let up = |c, z| Connector::along(c, Vec3::new(0.0, 0.0, z), Vec3::Z);
    a.mech.add(Joins::Turning.between(up(b, 20.0), up(c, 0.0)).name("Shoulder").limits(-90.0, 90.0)).unwrap();
    a.poses.push(a.pose("Start"));
    a.howto.built.push(Built { name: "Robot".into(), steps: vec![app_doc::howto::Did { puts: vec![Goes::One((b.number(), 0)), Goes::One((c.number(), 0))], ..Default::default() }] });
    let w = a.insert("Wheel", Comp { of: Of::Part(base), ..Comp::default() }, Place::shift(0.0, 600.0, 0.0));
    a.repeat(&[w], app_doc::many::Way::Rows(app_doc::many::Rows { n: 3, gap: 90.0, ..Default::default() }));
    a.follow();
    a.mech.solve();
    a.add_setup(None);
    a.keep_setup();
    a.remarks.push(Remark::new(b.number(), Vec3::new(1.0, 2.0, 3.0), Vec3::Z, "Oil here"));
    a.duties.insert(1, app_doc::machine::Duty { on: vec![b.number()], made: 0, asks: app_doc::machine::Asks::Shaft(Default::default()) });
    let id = p.add(What::Assembly(a));
    geared(&mut p, id, GearSet::default()).unwrap();
    p.items[0].part_mut().unwrap().remarks.push(Remark::new(0, Vec3::new(1.0, 2.0, 3.0), Vec3::Z, "Keep clean"));
    p
}

/// One change: where it has to show up, some of the words, and whether it is in a version.
pub struct Edit { pub what: String, pub kind: Kind, pub words: String, pub at: Option<At>, pub holds: Box<dyn Fn(&Project) -> bool>, /** Steps of the first part and components that it is about. Who takes them out himself has undone it, also if the other one brings them back. */ pub about: (Vec<u32>, Vec<u32>) }

fn on(c: CompId, e: Option<Edit>) -> Option<Edit> { e.map(|mut e| { e.about.1.push(c.number()); e }) }

fn link(p: &Project) -> &Part { p.items[0].part().unwrap() }
fn robot(p: &Project) -> Option<&Assembly> { p.items.iter().find_map(|i| i.assembly()) }
/// Its parts have the teeth, and its axes the distance, that its numbers say.
pub fn fits(p: &Project, a: &Assembly, g: &GearSet) -> bool {
    let plan = g.plan().unwrap();
    let teeth = plan.parts.iter().zip(&g.comps).all(|(m, c)| matches!(a.of(CompId::new(*c)), Of::Part(i) if p.item(*i).and_then(|i| i.part()).is_some_and(|q| q.steps.iter().any(|s| matches!(&s.does, Does::Gear(x) if *x == m.gear)))));
    let at = |i: usize| a.mech.world(CompId::new(g.comps[i])).at;
    teeth && g.links.iter().all(|l| a.mech.link_of(app_joint::LinkId::new(*l)).is_some()) && ((at(1) - at(2)).norm() - (plan.parts[1].at.at - plan.parts[2].at.at).norm()).abs() < 1e-6
}
fn by_name<'a>(p: &'a Part, n: &str) -> Option<&'a Arc<Step>> { p.steps.iter().find(|s| s.name == n) }

pub const KINDS: usize = 86;
/// A set of gears without the window.
fn geared(p: &mut Project, id: u32, g: GearSet) -> Option<u32> {
    let plan = g.plan().ok()?;
    let parts: Vec<u32> = plan.parts.iter().map(|m| p.add(What::Part(Part::of_gear(m.name, "", m.gear.clone())))).collect();
    let What::Assembly(a) = &mut p.item_mut(id)?.what else { return None };
    let k = a.lay_gears(None, g, &plan, &parts).ok();
    a.follow();
    a.mech.solve();
    a.keep_setup();
    k
}

/// `tag` is in the name of whatever is new. `None`: this change cannot be made any more.
pub fn change(p: &mut Project, which: usize, tag: &str, d: &mut Dice) -> Option<Edit> {
    let was: Vec<_> = p.items.iter().map(|i| i.part().map(Part::row_names)).collect();
    let e = one(p, which, tag, d);
    // as the window does after each change
    for (i, w) in p.items.iter_mut().zip(was) { if let (Some(q), Some(w)) = (i.part_mut(), w) { q.keep_named(&w); } }
    e
}
fn one(p: &mut Project, which: usize, tag: &str, d: &mut Dice) -> Option<Edit> {
    let v = d.size();
    let text = app_doc::sums::number(v);
    let done = |what: &str, kind: Kind, words: &str, at: Option<At>, holds: Box<dyn Fn(&Project) -> bool>| Some(Edit { what: format!("{what} ({tag})"), kind, words: words.into(), at, holds, about: Default::default() });
    let t = tag.to_string();
    if which >= 36 {
        let e = assembly(p, which, tag, d);
        // as the window does after each change
        for i in &mut p.items { if let What::Assembly(a) = &mut i.what { a.sweep(); if a.follow() { a.mech.solve(); } a.keep_setup(); } }
        return e;
    }
    let q = p.items[0].part_mut()?;
    let pick = |q: &Part, d: &mut Dice, f: &dyn Fn(&Step) -> bool| { let l: Vec<u32> = q.steps.iter().filter(|s| f(s)).map(|s| s.id).collect(); (!l.is_empty()).then(|| l[d.below(l.len())]) };
    let name = |q: &Part, id: u32| q.step(id).map(|s| s.name.clone()).unwrap_or_default();
    match which {
        0 => { let id = q.params.get(d.below(q.params.len()))?.id.clone(); if q.differs(&id) { return None; } q.set_text(&part::At::Param(id.clone()), &text).ok()?; done("value of a parameter", Kind::Size, &text.clone(), Some(At::Param(id.clone())), Box::new(move |p| link(p).params.iter().any(|q| q.v.0 == text))) }
        1 => { let id = format!("new_{t}"); q.params.push(Param { id: id.clone(), v: v.into(), note: String::new() }); done("new parameter", Kind::Size, &text.clone(), Some(At::Param(id.clone())), Box::new(move |p| link(p).params.iter().any(|q| q.id == id && q.v.0 == text))) }
        2 => { let id = q.params.get(d.below(q.params.len()))?.id.clone(); let to = format!("n_{t}"); q.rename_param(&id, &to).ok()?; done("parameter renamed", Kind::Size, "Was called", Some(At::Param(to.clone())), Box::new(move |p| link(p).params.iter().any(|q| q.id == to))) }
        3 => { let id = q.params.iter().find(|x| q.users_of(&x.id).is_empty() && q.values().get(&x.id).is_some())?.id.clone(); q.remove_param(&id).ok()?; done("parameter taken out", Kind::Size, "", Some(At::Param(id.clone())), Box::new(move |p| !link(p).params.iter().any(|q| q.id == id))) }
        4 | 5 => {
            let id = pick(q, d, &|s| !s.numbers().is_empty())?;
            let ks: Vec<Key> = q.step(id)?.numbers().iter().map(|n| n.0).collect();
            let k = ks[d.below(ks.len())];
            let new = if which == 5 { q.params.first().map(|p| format!("{} / {}", p.id, v))? } else { text.clone() };
            let s = q.step_mut(id)?;
            *s.numbers_mut().into_iter().find(|n| n.0 == k)?.1 = Num(new.clone());
            let (n, shown) = (s.name.clone(), if which == 5 { new.clone() } else { text });
            let _ = n;
            done("number of a step", Kind::Step, &shown, Some(At::Step(id)), Box::new(move |p| link(p).steps.iter().any(|s| s.numbers().iter().any(|x| x.0 == k && (x.1.0 == new || which == 5 && x.1.0.ends_with(&new[new.find('/').unwrap_or(0)..]))))))
        }
        6 => { let id = pick(q, d, &|_| true)?; let n = format!("Called {t}"); q.step_mut(id)?.name = n.clone(); done("name of a step", Kind::Step, &n.clone(), Some(At::Step(id)), Box::new(move |p| by_name(link(p), &n).is_some())) }
        7 => { let id = pick(q, d, &|s| !s.off)?; q.step_mut(id)?.off = true; done("step switched off", Kind::Step, "Switched off", Some(At::Step(id)), Box::new(move |p| link(p).steps.iter().any(|s| s.off))) }
        8 => { let id = pick(q, d, &|_| true)?; let n = format!("note {t}"); q.step_mut(id)?.note = n.clone(); done("note of a step", Kind::Step, "Note", Some(At::Step(id)), Box::new(move |p| link(p).steps.iter().any(|s| s.note == n))) }
        9 => { let id = pick(q, d, &|s| matches!(s.does, Does::Extrude(_) | Does::Hole(_)))?; let now = { let f = q.step_mut(id)?.does.flip_mut()?; *f = !*f; *f }; done("turned around", Kind::Step, "Turned around", Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| s.does.clone().flip_mut().is_some_and(|f| *f == now)))) }
        10 | 11 => {
            let on = if which == 10 { On::Top } else { On::Face(Face { step: pick(q, d, &|s| s.id == 2)?, side: Side::End(1), copy: 0, comp: 0, near: [1.0; 3] }) };
            q.now = d.below(3) + q.steps.len().saturating_sub(2);
            if let On::Face(f) = &on { if q.index(f.step)? >= q.now { return None; } }
            let id = q.add(Does::Hole(Hole { on, spots: vec![Spot { x: v.into(), y: 0.0.into() }], fit: Fit::Plain, ..Hole::default() }));
            let n = format!("Hole {t}"); q.step_mut(id)?.name = n.clone(); q.now = q.steps.len();
            done("new hole", Kind::Step, "", None, Box::new(move |p| by_name(link(p), &n).is_some_and(|s| matches!(&s.does, Does::Hole(h) if h.spots[0].x.0 == text))))
        }
        12 => {
            // two that build on each other
            q.now = q.steps.len();
            let a = q.add(Does::Simple(Simple { x: v.into(), result: Blend::New, ..Simple::default() }));
            let (m, n) = (format!("Box {t}"), format!("Edge {t}"));
            q.step_mut(a)?.name = m.clone();
            let f = |side| Face { step: a, side, copy: 0, comp: 0, near: [0.0; 3] };
            let b = q.add(Does::Round(Round { at: vec![Pick::Edge(Edge::new(f(Side::End(0)), f(Side::Wall(1)), [v, 0.0, 10.0]))], ..Round::default() }));
            q.step_mut(b)?.name = n.clone();
            q.set_look(Body { step: a, piece: 0 }, BodyLook { name: m.clone(), ..BodyLook::default() });
            done("new box with a fillet", Kind::Step, "", None, Box::new(move |p| { let q = link(p); let (Some(a), Some(b)) = (by_name(q, &m), by_name(q, &n)) else { return false }; b.uses().contains(&a.id) && matches!(&a.does, Does::Simple(s) if s.x.0 == text) && q.look(Body { step: a.id, piece: 0 }).name == m }))
        }
        13 => { let id = pick(q, d, &|s| q.users(s.id).is_empty())?; let n = name(q, id); q.remove(&[id]); done("step taken out", Kind::Step, "", Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| s.name != n))) }
        14 => { let id = pick(q, d, &|s| { let (lo, hi, ..) = q.span(s.id); hi - lo > 2 })?; let (lo, hi, ..) = q.span(id); let at = lo + d.below(hi - lo + 1); let was: Vec<u32> = q.steps.iter().map(|s| s.id).collect(); if !q.move_step(id, at) { return None; } q.now = q.steps.len(); let order: Vec<u32> = q.steps.iter().map(|s| s.id).collect(); let i = order.iter().position(|x| *x == id)?; let k = was.iter().position(|x| *x == id)?; let (b, a) = (i.checked_sub(1).map(|i| order[i]).filter(|o| was[k..].contains(o)), order.get(i + 1).copied().filter(|o| was[..k].contains(o))); let near: Vec<u32> = b.into_iter().chain(a).chain([id]).collect(); done("step moved", Kind::Step, "Comes", None, Box::new(move |p| { let q = link(p); let Some(i) = q.index(id) else { return true }; let ix = |o: Option<u32>| o.and_then(|o| q.index(o)); ix(b).is_none_or(|b| b < i) && ix(a).is_none_or(|a| a > i) })).map(|mut e| { e.about.0 = near; e }) }
        15 | 16 => {
            let id = pick(q, d, &|s| s.sketch().is_some_and(|k| k.constraints().iter().any(|c| c.kind.is_size() && c.text.is_none())))?;
            let k = q.step_mut(id)?.sketch_mut()?;
            let c: Vec<ConId> = k.constraints().iter().filter(|c| c.kind.is_size() && c.text.is_none()).map(|c| c.id).collect();
            let c = c[d.below(c.len())];
            let w = k.constraint(c)?.value * (1.0 + v / 400.0);
            k.set(c, w).ok()?;
            let w = k.constraint(c)?.value;
            done("size in a sketch", Kind::Step, &app_doc::sums::number(w), Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| s.sketch().is_some_and(|k| k.constraint(c).is_none_or(|c| (c.value - w).abs() < 1e-3)))))
        }
        17 | 18 => {
            // something new in a sketch of everybody
            let id = pick(q, d, &|s| s.name != "Pocket outline" && s.sketch().is_some())?;
            let k = q.step_mut(id)?.sketch_mut()?;
            let at = Point2::new(300.0 + v, 50.0 + d.size());
            let e = if which == 17 { k.circle(On2::At(at), 1.5).ok()? } else { k.line(On2::At(at), On2::At(at + app_sketch::Point2::new(5.0, 1.0) - Point2::ZERO)).ok()? };
            if which == 17 { k.add(ConKind::Dia(e).value(3.0)).ok()?; }
            done("drawn in a sketch", Kind::Step, if which == 17 { "circle more" } else { "line more" }, Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| s.sketch().is_some_and(|k| k.entities().iter().any(|e| e.what.points().next().and_then(|p| k.point(p)).is_some_and(|q| q.dist(at) < 1e-3) && (which == 18 || k.constraints().iter().any(|c| c.kind == ConKind::Dia(e.id))))))))
        }
        // two people who move it to the same thousandth of a millimetre have done the same
        19 => { let id = q.steps.iter().find(|s| s.sketch().is_some_and(|k| k.entities().iter().any(|e| e.what.is_round() && k.constraints().iter().all(|c| !c.kind.entities().any(|x| x == e.id)))))?.id; let k = q.step_mut(id)?.sketch_mut()?; let e = k.entities().iter().find(|e| matches!(e.what, app_sketch::Entity::Circle { .. }) && k.constraints().iter().all(|c| !c.kind.entities().any(|x| x == e.id)))?; let c = e.what.centre()?; let at = k.point(c)? + (Point2::new(v / 10.0, 0.3) - Point2::ZERO); k.move_point(c, at).ok()?; done("point moved", Kind::Step, "moved", Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| s.sketch().is_some_and(|k| k.point(c).is_some_and(|q| q.dist(at) < 1.5e-3))))) }
        20 => { let id = pick(q, d, &|s| matches!(&s.does, Does::Round(r) if r.at.len() > 1))?; let n = { let Does::Round(r) = &mut q.step_mut(id)?.does else { return None }; let i = d.below(r.at.len()); r.at.remove(i) }; done("face no longer chosen", Kind::Step, "fewer", Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| matches!(&s.does, Does::Round(r) if !r.at.contains(&n))))) }
        21 => { let id = pick(q, d, &|s| matches!(s.does, Does::Round(_)))?; let f = Face { step: 2, side: Side::Wall(1000 + d.below(5000) as u32), copy: 0, comp: 0, near: [v; 3] }; let Does::Round(r) = &mut q.step_mut(id)?.does else { return None }; r.at.push(Pick::Face(f)); done("one more face chosen", Kind::Step, "more", Some(At::Step(id)), Box::new(move |p| link(p).step(id).is_none_or(|s| matches!(&s.does, Does::Round(r) if r.at.contains(&Pick::Face(f)))))) }
        22 => { const M: [&str; 4] = ["steel", "brass", "al7075", "petg"]; let m = M[d.below(4)]; if q.material == m || app_doc::materials::material(m).id != m { return None; } q.material = m.into(); done("material", Kind::Part, "Material", Some(At::Material), Box::new(move |p| link(p).material == m)) }
        23 => { let b = Body { step: 2, piece: 0 }; let mut l = q.look(b); l.name = format!("Body {t}"); let n = l.name.clone(); q.set_look(b, l); done("name of a body", Kind::Body, "Name", Some(At::Body(b)), Box::new(move |p| link(p).look(b).name == n)) }
        24 => { let b = Body { step: 2, piece: 0 }; let c = Wear::Paint([d.below(255) as u8, d.below(255) as u8, 9]); q.set_wear(b, Some(c)); done("colour of a body", Kind::Body, "Colour", Some(At::Body(b)), Box::new(move |p| link(p).look(b).wear() == Some(c))) }
        25 => { let f = Face { step: 2, side: Side::Wall(1 + d.below(4) as u32), copy: 0, comp: 0, near: [0.0; 3] }; let c = Wear::Paint([d.below(255) as u8, 7, d.below(255) as u8]); q.set_face(f, Some(c)); done("colour of a face", Kind::Color, "Colour", Some(At::Face(f)), Box::new(move |p| link(p).step(2).is_none() || link(p).faces.get(&f) == Some(&c))) }
        26 => { let n = format!("Variant {t}"); let i = q.add_variant(None); q.variants[i].name = n.clone(); done("new variant", Kind::Variant, "", Some(At::Variant(n.clone())), Box::new(move |p| link(p).variants.iter().any(|v| v.name == n))) }
        27 => { let i = (0..q.variants.len()).find(|i| Some(*i) != q.variant && !q.variants[*i].v.is_empty())?; let (n, k) = (q.variants[i].name.clone(), q.variants[i].v.keys().next()?.clone()); q.variants[i].v.insert(k.clone(), v.into()); done("value in a variant", Kind::Variant, &text.clone(), Some(At::Variant(n.clone())), Box::new(move |p| link(p).variants.iter().any(|v| v.name == n && v.v.values().any(|x| x.0 == text)))) }
        28 => { let id = q.trial.id(); q.trial.case_mut().loads.push(trial::Load { id, faces: vec![Face { step: 2, side: Side::End(1), copy: 0, comp: 0, near: [0.0; 3] }], size: v, ..trial::Load::default() }); done("one more load", Kind::Trial, "", Some(At::Trial), Box::new(move |p| link(p).trial.cases.iter().any(|c| c.loads.iter().any(|l| l.size == v)))) }
        29 => { q.print.infill = v.round(); let v = v.round(); done("filling", Kind::Print, "Filling", Some(At::Print), Box::new(move |p| link(p).print.infill == v)) }
        30 => { q.mill.ridge = v; done("ridges", Kind::Mill, "", Some(At::Mill), Box::new(move |p| link(p).mill.ridge == v)) }
        31 => { let s = Arc::make_mut(q.sheets.get_mut(0)?); let view = s.views.first()?.id; s.measure(view, app_paper::Measure::Note { of: None, text: format!("say {t}") }); done("note in a drawing", Kind::Drawing, "more", Some(At::Sheet(0)), { let t = format!("\"say {t}\""); Box::new(move |p| link(p).sheets.iter().any(|s| s.to_text().contains(&t))) }) }
        32 => { let s = Arc::make_mut(q.sheets.get_mut(0)?); s.title.number = format!("Firm {t}"); done("title block", Kind::Drawing, "Number", Some(At::Sheet(0)), { let t = format!("Firm {t}"); Box::new(move |p| link(p).sheets.iter().any(|s| s.title.number == t)) }) }
        33 => { let s = Arc::make_mut(q.sheets.get_mut(0)?); let i = d.below(s.views.len()); s.views[i].at.x += v; let (id, x) = (s.views[i].id, s.views[i].at.x); done("view moved", Kind::Drawing, "changed", Some(At::Sheet(0)), Box::new(move |p| link(p).sheets.iter().any(|s| s.view(id).is_some_and(|v| v.at.x == x)))) }
        34 => { q.pic.lens = v; done("lens of the picture", Kind::Picture, "", Some(At::Picture), Box::new(move |p| link(p).pic.lens == v)) }
        35 => { q.now = q.steps.len(); let n = format!("Words {t}"); let id = q.add(Does::Letters(Letters { words: n.clone(), ..Letters::default() })); q.step_mut(id)?.name = n.clone(); done("new text", Kind::Step, "", None, Box::new(move |p| by_name(link(p), &n).is_some_and(|s| s.words() == Some(&n)))) }
        _ => None,
    }
}

fn assembly(p: &mut Project, which: usize, tag: &str, d: &mut Dice) -> Option<Edit> {
    let v = d.size();
    let done = |what: &str, kind: Kind, words: &str, at: Option<At>, holds: Box<dyn Fn(&Project) -> bool>| Some(Edit { what: format!("{what} ({tag})"), kind, words: words.into(), at, holds, about: Default::default() });
    if (76..80).contains(&which) {
        use app_doc::metal::{Chart, Gives, Sample};
        let q = p.items[0].part_mut()?;
        let link = |p: &Project| p.items[0].part().unwrap().clone();
        return match which {
            76 => { let c = Chart { name: format!("Table {tag}"), t: 1.5, rows: vec![Sample { r: 2.0, angle: 90.0, v }], ..Chart::default() }; let k = c.key(); q.charts.push(c); done("new bend table", Kind::Metal, "Bend table", Some(At::Chart(k.clone())), Box::new(move |p| link(p).charts.iter().any(|c| c.key() == k))) }
            77 => { let c = q.charts.first_mut()?; let k = c.key(); let i = d.below(c.rows.len()); c.rows.get_mut(i)?.v = v; done("value in a bend table", Kind::Metal, "", Some(At::Chart(k)), Box::new(move |p| link(p).charts.iter().any(|c| c.rows.iter().any(|r| r.v == v)))) }
            78 => { let c = q.charts.first_mut()?; if c.gives == Gives::K { return None; } c.gives = Gives::K; let k = c.key(); done("bend table of another kind", Kind::Metal, "", Some(At::Chart(k)), Box::new(move |p| link(p).charts.first().is_some_and(|c| c.gives == Gives::K))) }
            _ => { let n = ["goose", "deep", "acute", "straight"][d.below(4)]; if q.brake.punch == n { return None; } q.brake.punch = n.into(); done("upper tool", Kind::Metal, "", Some(At::Brake), Box::new(move |p| link(p).brake.punch == n)) }
        };
    }
    if which == 52 || which == 53 { let q = p.items[0].part_mut()?; let key = At::Note("0 1 2 3 1".into()); if which == 52 { let w = format!("Note {tag}"); let s = w.clone(); q.remarks.push(Remark::new(0, Vec3::new(v, 0.0, d.size()), Vec3::Z, &w)); return done("new note", Kind::Note, "", None, Box::new(move |p| link(p).remarks.iter().any(|r| r.words == s))); } let w = format!("Say {tag}"); let s = w.clone(); q.remarks.first_mut()?.words = w; return done("words of a note", Kind::Note, "Words", Some(key), Box::new(move |p| link(p).remarks.iter().any(|r| r.words == s))); }
    if which == 36 { let n = format!("Project {tag}"); p.name = n.clone(); return done("name of the project", Kind::Part, "Name of the project", Some(At::Project), Box::new(move |p| p.name == n)); }
    if which == 37 { let n = format!("Part {tag}"); let mut q = Part::new(&n); q.add(Does::Simple(Simple { w: v.into(), ..Simple::default() })); p.add(What::Part(q)); return done("new part", Kind::Part, "1 step", Some(At::Item), Box::new(move |p| p.items.iter().any(|i| i.name() == n && i.part().is_some_and(|q| q.steps.len() == 1)))); }
    if (80..83).contains(&which) {
        let q = p.items[0].part_mut()?;
        let link = |p: &Project| p.items[0].part().unwrap().clone();
        let f = Face { step: 2, side: Side::Wall(1000 + d.below(5000) as u32), copy: 0, comp: 0, near: [v; 3] };
        return match which {
            80 => { q.cloth.allow = v; done("seam allowance of a flat pattern", Kind::Cloth, "Seam allowance", Some(At::Cloth), Box::new(move |p| link(p).cloth.allow == v)) }
            81 => { q.cloth.faces.push(f); done("face of a flat pattern", Kind::Cloth, "", Some(At::Cloth), Box::new(move |p| link(p).cloth.faces.contains(&f))) }
            _ => { use app_doc::wood::Grain; let b = Body { step: 2, piece: 0 }; let g = [Grain::Long, Grain::Wide, Grain::None][d.below(3)].clone(); let l = q.look(b); if l.grain == g { return None; } q.set_look(b, BodyLook { grain: g.clone(), ..l }); done("grain of a body", Kind::Body, "Grain", Some(At::Body(b)), Box::new(move |p| link(p).step(2).is_none() || link(p).look(b).grain == g)) }
        };
    }
    if which == 84 || which == 85 {
        use app_doc::print::{Here, Mate, Spot};
        let q = p.items[0].part_mut()?;
        let link = |p: &Project| p.items[0].part().unwrap().print.clone();
        if which == 84 { q.print.vary = !q.print.vary; let on = q.print.vary; return done("thinner layers where it leans", Kind::Print, "Thinner where it leans", Some(At::Print), Box::new(move |p| link(p).vary == on)); }
        let s = Spot { at: [v, 1.0, 2.0], does: Here::Support, ..Spot::default() };
        q.print.spots.push(s.clone());
        if q.print.mates.is_empty() { q.print.mates.push(Mate { body: Body { step: 2, piece: 1 }, color: "#c43a33".into() }); }
        return done("place held up in a print", Kind::Print, "", Some(At::Print), Box::new(move |p| link(p).spots.contains(&s)));
    }
    if which == 83 {
        use app_doc::machine::{AskShaft, Asks, Duty};
        let What::Assembly(a) = &mut p.items.iter_mut().find(|i| i.assembly().is_some())?.what else { return None };
        let all: Vec<u32> = a.comps.keys().copied().collect();
        let (k, c) = (a.duties.keys().max().map_or(1, |k| k + 1), all[d.below(all.len())]);
        a.duties.insert(k, Duty { on: vec![c], made: 0, asks: Asks::Shaft(AskShaft { speed: v, ..AskShaft::default() }) });
        return on(CompId::new(c), done("new shaft on a component", Kind::Duty, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.duties.values().any(|d| matches!(&d.asks, Asks::Shaft(q) if q.speed == v))))));
    }
    if which == 74 || which == 75 {
        use app_doc::machine::{AskShaft, Asks, Duty};
        let What::Assembly(a) = &mut p.items.iter_mut().find(|i| i.assembly().is_some())?.what else { return None };
        let (k, on) = (a.duties.keys().max().map_or(1, |k| k + 1), *a.comps.keys().next()?);
        if which == 75 && let Some((k, Duty { asks: Asks::Shaft(q), .. })) = a.duties.iter_mut().next() {
            (q.speed, q.safe) = (v, 2.5);
            let k = *k;
            return done("what a shaft has to do", Kind::Duty, &app_doc::sums::number(v), Some(At::Duty(k)), Box::new(move |p| robot(p).is_some_and(|a| a.duties.get(&k).is_none_or(|d| matches!(&d.asks, Asks::Shaft(q) if q.speed == v)))));
        }
        a.duties.insert(k, Duty { on: vec![on], made: 0, asks: Asks::Shaft(AskShaft { speed: v, ..AskShaft::default() }) });
        return done("new shaft that is looked after", Kind::Duty, "", None, Box::new(move |p| robot(p).is_some_and(|a| !a.comps.contains_key(&on) || a.duties.values().any(|d| matches!(&d.asks, Asks::Shaft(q) if q.speed == v)))));
    }
    if which == 72 || which == 73 {
        let id = p.items.iter().find(|i| i.assembly().is_some())?.id;
        let z = [17 + d.below(9) as u32, 40 + d.below(40) as u32, 0];
        if which == 73 {
            geared(p, id, GearSet { z, torque: v, ..GearSet::default() })?;
            return done("new set of gears", Kind::Gear, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.gears.values().any(|g| g.torque == v && g.z == z && fits(p, a, g)))));
        }
        let What::Assembly(a) = &mut p.item_mut(id)?.what else { return None };
        let (k, g) = a.gears.iter_mut().next()?;
        let k = *k;
        g.z = z;
        p.follow_gears(id, k).ok()?;
        return done("teeth of a set", Kind::Gear, "Teeth", Some(At::Gears(k)), Box::new(move |p| robot(p).is_some_and(|a| a.gears.get(&k).is_some_and(|g| g.z == z && fits(p, a, g)))));
    }
    let arm = p.items.iter().find(|i| i.part().is_some_and(|q| q.name == "Arm")).map(|i| i.id);
    if which == 38 { let id = arm?; let q = p.item_mut(id)?.part_mut()?; let s = q.steps.first()?.id; *q.step_mut(s)?.numbers_mut()[1].1 = v.into(); return done("number of another part", Kind::Step, &app_doc::sums::number(v), Some(At::Step(s)), Box::new(move |p| p.item(id).is_none_or(|i| i.part().is_some_and(|q| q.steps[0].numbers()[1].1.0 == app_doc::sums::number(v))))); }
    if which == 67 {
        // a new size of a part, and a component that shows it
        let (item, n) = (arm?, format!("Size {tag}"));
        let q = p.item_mut(item)?.part_mut()?;
        let i = q.add_variant(None);
        q.variants[i].name = n.clone();
        let no = q.no_of(i);
        let a = p.items.iter_mut().find_map(|i| if let What::Assembly(a) = &mut i.what { Some(a) } else { None })?;
        let c = *a.comps.iter().filter(|c| matches!(c.1.of, Of::Part(i) if i == item)).map(|c| c.0).nth(d.below(2))?;
        if a.copy_of(CompId::new(c)).is_some() { return None; }
        a.comps.get_mut(&c)?.row = Some(no);
        return on(CompId::new(c), done("size shown by a component", Kind::Component, "", Some(At::Comp(c)), Box::new(move |p| robot(p).is_some_and(|a| a.mech.component(CompId::new(c)).is_none() || a.comps.get(&c).and_then(|c| c.row).is_some_and(|r| p.item(item).and_then(|i| i.part()).is_some_and(|q| q.place_of(r).is_some_and(|i| q.variants[i].name == n)))))));
    }
    if which == 69 {
        // a new step in a part, and a load of the assembly on its face
        let (item, n) = (arm?, format!("Knob {tag}"));
        let q = p.item_mut(item)?.part_mut()?;
        q.now = q.steps.len();
        let s = q.add(Does::Simple(Simple { w: v.into(), ..Simple::default() }));
        q.step_mut(s)?.name = n.clone();
        let a = p.items.iter_mut().find_map(|i| if let What::Assembly(a) = &mut i.what { Some(a) } else { None })?;
        let c = *a.comps.iter().find(|c| matches!(c.1.of, Of::Part(i) if i == item))?.0;
        let id = a.trial.id();
        a.trial.case_mut().loads.push(trial::Load { id, faces: vec![Face { step: s, side: Side::End(1), copy: 0, comp: c, near: [0.0; 3] }], size: v, ..trial::Load::default() });
        return done("load on a new step", Kind::Trial, "", Some(At::Trial), Box::new(move |p| robot(p).is_some_and(|a| a.trial.cases.iter().flat_map(|c| &c.loads).any(|l| l.size == v && p.item(item).and_then(|i| i.part()).is_some_and(|q| q.step(l.faces[0].step).is_some_and(|s| s.name == n))))));
    }
    if which == 68 {
        // a step that is off in one size only
        let q = p.items[0].part_mut()?;
        let i = (0..q.variants.len()).find(|i| Some(*i) != q.variant)?;
        let (n, s) = (q.variants[i].name.clone(), q.steps.iter().rev().find(|s| matches!(s.does, Does::Round(_)))?.id);
        q.switch_by_row(s);
        let off = !q.off_in(i, s);
        q.switch_in(i, s, off);
        return done("step off in a size", Kind::Variant, "is o", Some(At::Variant(n.clone())), Box::new(move |p| { let q = link(p); q.variants.iter().position(|v| v.name == n).is_none_or(|i| q.step(s).is_none() || q.off_in(i, s) == off) }));
    }
    let a = p.items.iter_mut().find_map(|i| if let What::Assembly(a) = &mut i.what { Some(a) } else { None })?;
    let comps: Vec<CompId> = a.mech.components().iter().map(|c| c.id).collect();
    let c = comps[d.below(comps.len())];
    let j = a.mech.joints().first().map(|j| j.id);
    let n = format!("X {tag}");
    match which {
        39 => { a.mech.rename(c, n.clone()).ok()?; done("name of a component", Kind::Component, "Name", Some(At::Comp(c.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.components().iter().any(|c| c.name == n)))) }
        40 => { let c = a.insert(&n, Comp { of: Of::Part(arm?), ..Comp::default() }, Place::shift(v, 9.0, 0.0)); let id = a.mech.component(c)?.name.clone(); done("new component", Kind::Component, "Shows", None, Box::new(move |p| robot(p).is_some_and(|a| a.mech.components().iter().any(|c| c.name == id && (c.place.at.x - v).abs() < 1e-9 && matches!(a.of(c.id), Of::Part(_)))))) }
        41 => { let c = comps.into_iter().find(|c| a.mech.joints_of(*c).next().is_none())?; a.remove(&[c]); done("component taken out", Kind::Component, "", Some(At::Comp(c.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.component(c).is_none()))) }
        42 => { a.mech.set_limits(j?, Some(-v), Some(v)).ok()?; let j = j?; done("limits of a joint", Kind::Joint, "Limits", Some(At::Joint(j.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.joint(j).is_none_or(|j| j.values()[0].hi.is_some_and(|h| (h - v).abs() < 1e-6))))) }
        43 => { a.mech.set_on(j?, false).ok()?; let j = j?; done("joint switched off", Kind::Joint, "Switched off", Some(At::Joint(j.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.joint(j).is_none_or(|j| !j.on)))) }
        44 => { a.mech.edit(j?, |j| j.name = n.clone()).ok()?; done("name of a joint", Kind::Joint, "Name", Some(At::Joint(j?.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.joints().iter().any(|j| j.name == n)))) }
        45 => { let mut q = a.pose(&n); q.secs = v; a.poses.push(q); done("new position", Kind::Pose, "", Some(At::Pose(n.clone())), Box::new(move |p| robot(p).is_some_and(|a| a.poses.iter().any(|q: &Pose| q.name == n && q.secs == v)))) }
        46 => { let w = Wear::Paint([d.below(255) as u8, 1, 2]); let q = a.comps.get_mut(&c.number())?; q.set_wear(Some(w)); on(c, done("colour of a component", Kind::Component, "", Some(At::Comp(c.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.component(c).is_none() || a.comp(c).wear() == Some(w))))) }
        47 => { let k = a.cables.keys().max().map_or(1, |k| k + 1); a.cables.insert(k, Cable { name: n.clone(), d: Some(v), stops: vec![app_doc::cables::Stop { id: 1, on: c.number(), ..Default::default() }, app_doc::cables::Stop { id: 2, on: comps[1].number(), at: [v, 0.0, 0.0], ..Default::default() }], ..Cable::default() }); done("new cable", Kind::Cable, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.cables.values().any(|c| c.name == n)))) }
        48 => { let c = comps.into_iter().find(|c| a.mech.joints_of(*c).next().is_none())?; let mut w = a.mech.world(c); w.at.x += v; a.mech.set_world(c, w).ok()?; on(c, done("component moved", Kind::Component, "Moved", Some(At::Comp(c.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.component(c).is_none_or(|c| (c.place.at.x - w.at.x).abs() < 1e-9))))) }
        49 => { let b = comps.iter().copied().find(|c| a.mech.joints_of(*c).next().is_none())?; let g = comps[0]; let k = a.mech.add(Joins::Rigid.between(Connector::along(g, Vec3::new(v, 0.0, 0.0), Vec3::Z), Connector::along(b, Vec3::ZERO, Vec3::Z)).name(n.clone())).ok()?.id; a.grips.insert(k.number(), Default::default()); done("new joint", Kind::Joint, "Rigid", None, Box::new(move |p| robot(p).is_some_and(|a| a.mech.joints().iter().any(|j| j.name == n)))) }
        50 => { let h = a.howto.built.first_mut()?.steps.first_mut()?; h.title = n.clone(); done("title of a building step", Kind::HowTo, "Title", Some(At::HowTo), Box::new(move |p| robot(p).is_some_and(|a| a.howto.built.iter().any(|b| b.steps.iter().any(|s| s.title == n))))) }
        51 => { a.runs.grip = v; done("friction", Kind::Runs, "", Some(At::Runs), Box::new(move |p| robot(p).is_some_and(|a| a.runs.grip == v))) }
        54 => { let w = format!("Note {tag}"); let s = w.clone(); a.remarks.push(Remark::new(c.number(), Vec3::new(v, 0.0, d.size()), Vec3::Z, &w)); done("new note on a component", Kind::Note, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.remarks.iter().any(|r| r.words == s)))) }
        55 => { a.remarks.first()?; a.remarks.remove(0); done("note taken out", Kind::Note, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.remarks.iter().all(|r| r.words != "Oil here")))) }
        56 => { let id = a.add_setup(None); a.setups.last_mut()?.name = n.clone(); let _ = id; done("new variant of an assembly", Kind::Variant, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.setups.iter().any(|s| s.name == n)))) }
        57 => { let (s, nm) = a.setups.iter().find(|s| Some(s.id) != a.setup && !s.out.contains(&c.number())).map(|s| (s.id, s.name.clone()))?; let was = a.setup?; a.use_setup(s); a.comps.get_mut(&c.number())?.out = true; a.keep_setup(); a.use_setup(was); on(c, done("left out of a variant", Kind::Variant, "left out", Some(At::Setup(s)), Box::new(move |p| robot(p).is_some_and(|a| a.mech.component(c).is_none() || a.setups.iter().any(|q| (q.id == s || q.name == nm) && q.out.contains(&c.number())))))) }
        58 => { let k = a.setup?; if a.comp(c).out { return None; } a.comps.get_mut(&c.number())?.out = true; a.keep_setup(); on(c, done("left out of the open variant", Kind::Component, "", Some(At::Comp(c.number())), Box::new(move |p| robot(p).is_some_and(|a| a.mech.component(c).is_none() || a.setups.iter().any(|q| q.id == k && q.out.contains(&c.number())))))) }
        59 => { let s = a.setups.iter_mut().last()?; s.name = n.clone(); let id = s.id; done("name of a variant", Kind::Variant, "Name", Some(At::Setup(id)), Box::new(move |p| robot(p).is_some_and(|a| a.setups.iter().any(|s| s.name == n)))) }
        60 => { let m = a.manys.first_mut()?; let id = m.id; let app_doc::many::Way::Rows(r) = &mut m.way else { return None }; r.n = 2 + d.below(6) as u32; let k = r.n; done("count of a pattern", Kind::Many, "Count", Some(At::Many(id)), Box::new(move |p| robot(p).is_some_and(|a| a.many(id).is_some_and(|m| m.way.count() == k as usize && m.places().len() == m.copies().count() + m.out.len() && m.copies().all(|c| a.mech.component(c.1).is_some()))))) }
        61 => { let m = a.manys.first_mut()?; let id = m.id; let app_doc::many::Way::Rows(r) = &mut m.way else { return None }; r.gap = 80.0 + v; done("distance in a pattern", Kind::Many, "Distance", Some(At::Many(id)), Box::new(move |p| robot(p).is_some_and(|a| a.many(id).is_some_and(|m| matches!(&m.way, app_doc::many::Way::Rows(r) if r.gap == 80.0 + v))))) }
        62 => { let b = comps.iter().copied().find(|c| a.copy_of(*c).is_none() && a.repeats(*c).next().is_none() && a.mech.joints_of(*c).next().is_none())?; let id = a.repeat(&[b], app_doc::many::Way::Ring(app_doc::many::Ring { n: 2 + d.below(3) as u32, ..Default::default() })); a.many_mut(id)?.name = n.clone(); done("new pattern", Kind::Many, "", None, Box::new(move |p| robot(p).is_some_and(|a| a.manys.iter().any(|m| m.name == n && m.copies().count() + 1 == m.way.count())))) }
        63 => { let (id, of) = { let m = a.manys.first()?; (m.id, m.of.clone()) }; a.end_many(id, d.below(2) == 0); done("pattern ended", Kind::Many, "", Some(At::Many(id)), Box::new(move |p| robot(p).is_some_and(|a| a.many(id).is_none_or(|m| m.of != of)))) }
        64 => { let mut m = a.robot.muscle(j?.number()); m.damping = v; a.robot.set_muscle(j?.number(), m); done("damping of a joint", Kind::Runs, "friction", Some(At::Robot), Box::new(move |p| robot(p).is_some_and(|a| a.robot.muscles.values().any(|m| m.damping == v)))) }
        65 => { let mut l = a.robot.limb(c.number()); l.heft = Some(app_doc::robot::Heft { grams: v, ..Default::default() }); a.robot.set_limb(c.number(), l); on(c, done("weight for simulators", Kind::Runs, "weighs", Some(At::Robot), Box::new(move |p| robot(p).is_some_and(|a| a.robot.limbs.values().any(|l| l.heft.as_ref().is_some_and(|h| h.grams == v)))))) }
        66 => { let id = a.trial.id(); a.trial.case_mut().loads.push(trial::Load { id, faces: vec![Face { step: 2, side: Side::End(1), copy: 0, comp: c.number(), near: [0.0; 3] }], size: v, ..trial::Load::default() }); done("load on an assembly", Kind::Trial, "", Some(At::Trial), Box::new(move |p| robot(p).is_some_and(|a| a.trial.cases.iter().any(|c| c.loads.iter().any(|l| l.size == v))))) }
        70 => { let spot = |c: CompId| app_doc::stack::Spot { part: (c.number(), 0), ..Default::default() }; a.stacks.add(app_doc::stack::Stack { name: n.clone(), a: spot(c), b: spot(c), ..Default::default() }); on(c, done("new stack-up", Kind::Stack, "", Some(At::Stacks), Box::new(move |p| robot(p).is_some_and(|a| a.stacks.list.iter().any(|s| s.name == n))))) }
        71 => { let base = a.comps.values().find_map(|c| if let Of::Part(i) = c.of { Some(i) } else { None })?; a.stacks.tell(app_doc::stack::Told { of: (base, None), up: v, ..Default::default() }, true); done("tolerance of a size", Kind::Stack, "", Some(At::Stacks), Box::new(move |p| robot(p).is_some_and(|a| a.stacks.told.iter().any(|t| t.up == v)))) }
        _ => { let _ = JointId::new(0); None }
    }
}
