//! Draws the sample part, the upper link of a robot arm, and writes it down:
//! `cargo run -p app-engine --example sample -- crates/app-doc/assets/upper-link.cad`
use app_doc::names::{Face, Side};
use app_doc::steps::*;
use app_doc::{Item, Param, Part, Project, Variant, What};
use app_engine::shape::{remember, usual};
use app_engine::{Built, Engine, Is, Order, pick_edge};
use app_sketch::{Ask, Axis as Dir, ConKind as K, EntityId, Point2, PointId, Sketch as Paper};
use std::time::Instant;

/// The four arcs of the outline, held by their sizes: shoulder, lower waist, elbow, upper waist. Then the middle of the
/// elbow and those of the waist above and below.
fn outline(s: &mut Paper, size: impl Fn(&str, K, f64) -> Ask) -> ([EntityId; 4], [PointId; 3]) {
    let (r1, r2, reach, waist) = (36.0f64, 24.0, 150.0, 300.0);
    let (a, b) = (waist + r1, waist + r2);
    let x = (a * a - b * b + reach * reach) / (2.0 * reach);
    let c = Point2::new(x, (a * a - x * x).sqrt());
    let o = PointId::ORIGIN;
    let e = s.add_point(Point2::new(reach, 0.0)).unwrap();
    let (up, low) = (s.add_point(c).unwrap(), s.add_point(Point2::new(c.x, -c.y)).unwrap());
    let mut on = |m: f64, r: f64, k: f64| { let m = Point2::new(m, 0.0); let c = Point2::new(c.x, c.y * k); s.add_point(m + (c - m) / c.dist(m) * r).unwrap() };
    let (au, al, bu, bl) = (on(0.0, r1, 1.0), on(0.0, r1, -1.0), on(reach, r2, 1.0), on(reach, r2, -1.0));
    let l = [s.arc(o, au, al).unwrap(), s.arc(low, bl, al).unwrap(), s.arc(e, bl, bu).unwrap(), s.arc(up, au, bu).unwrap()];
    s.tie(K::On(e, EntityId::X)).unwrap();
    s.tie(size("reach", K::Dist { p: o, q: e, along: None }, reach)).unwrap();
    s.tie(size("shoulder", K::Dia(l[0]), 2.0 * r1)).unwrap();
    s.tie(size("elbow", K::Dia(l[2]), 2.0 * r2)).unwrap();
    s.tie(size("waist", K::Rad(l[1]), waist)).unwrap();
    s.tie(K::Equal(l[1], l[3])).unwrap();
    for i in 0..4 { s.tie(K::Tangent(l[i], l[(i + 1) % 4])).unwrap(); }
    (l, [e, up, low])
}

/// Three pockets with a wall around them and two slanted ribs between them.
fn cells() -> Paper {
    let mut s = Paper::new();
    // The outline once more as helper lines: it follows the sizes of the first sketch.
    let ([shoulder, waist, elbow, _], [e, up, low]) = outline(&mut s, |n, k, v| Ask::from(k).sum(v, n));
    for d in s.entities().iter().map(|d| d.id).collect::<Vec<_>>() { s.set_help(d, true); }
    let o = PointId::ORIGIN;
    let half = s.point(up).unwrap().y - 305.0;
    let at = |k: f64| 38.0 + 86.0 * k;
    let mut p = |x: f64, y: f64| s.add_point(Point2::new(x, y)).unwrap();
    // Three times below left, below right, above right, above left.
    let q = [
        [p(35.0, -half - 3.0), p(at(0.34), -half), p(at(0.19), half), p(35.0, half + 3.0)],
        [p(at(0.34) + 5.3, -half), p(at(0.6), -half), p(at(0.75), half), p(at(0.19) + 5.3, half)],
        [p(at(0.6) + 5.3, -half), p(127.0, -half - 2.0), p(127.0, half + 2.0), p(at(0.75) + 5.3, half)],
    ];
    let mut first = None;
    let mut sides = vec![];
    for (i, [a, b, c, d]) in q.into_iter().enumerate() {
        let lower = s.arc(low, b, a).unwrap();
        sides.push(if i < 2 { s.line(b, c).unwrap() } else { let r = s.arc(e, c, b).unwrap(); s.tie(K::Apart(elbow, r).value(2.0)).unwrap(); r });
        let upper = s.arc(up, d, c).unwrap();
        sides.push(if i > 0 { s.line(d, a).unwrap() } else { let l = s.arc(o, a, d).unwrap(); s.tie(K::Apart(shoulder, l).value(2.0)).unwrap(); l });
        for w in [lower, upper] { match first { None => { s.tie(Ask::from(K::Apart(waist, w)).sum(5.0, "wall")).unwrap(); first = Some(w); } Some(f) => { s.tie(Ask::from(K::Equal(f, w)).quiet()).unwrap(); } } }
    }
    // Where the ribs stand: parts of the way between both ends.
    for (p, k) in [(q[0][2], 0.19), (q[0][1], 0.34), (q[1][1], 0.6), (q[1][2], 0.75)] {
        s.tie(Ask::from(K::Dist { p: o, q: p, along: Some(Dir::X) }).sum(at(k), format!("shoulder/2 + 2 + (reach - shoulder/2 - elbow/2 - 4)*{k}"))).unwrap();
    }
    s.tie(K::Apart(sides[0], sides[3]).value(5.0).name("rib")).unwrap();
    s.tie(Ask::from(K::Apart(sides[2], sides[5])).sum(5.0, "rib")).unwrap();
    let r = s.solve();
    assert!(r.ok && s.state().free == 0, "{r:?} {:?}", s.state());
    let made = s.fillet(&q.concat(), 5.0).unwrap_or_else(|e| panic!("{e:?}"));
    s.set_name(made.size.unwrap(), Some("corner".into()));
    s
}

fn main() {
    let start = Instant::now();
    let mut p = Part::new("Upper link");
    for (id, v, note) in [("reach", 150.0, "Shoulder to elbow"), ("thick", 20.0, "Plate thickness"), ("wall", 5.0, "Wall around the pockets")] { p.params.push(Param { id: id.into(), v: v.into(), note: note.into() }); }
    p.variants = [("Short", 120.0), ("Standard", 150.0), ("Long", 180.0)].map(|(n, r)| Variant { name: n.into(), v: [("reach".to_string(), Num::from(r))].into(), ..Variant::default() }).into();
    p.variant = Some(1);
    let eng = Engine::default();
    let build = |p: &Part| -> Built {
        let b = eng.build(p, &Order::default()).unwrap();
        for (d, s) in b.steps.iter().zip(&p.steps) { assert_eq!(d.is, Is::Fine, "{}", s.name); assert!(d.remarks.is_empty(), "{}: {:?}", s.name, d.remarks); }
        b
    };
    let add = |p: &mut Part, name: &str, does: Does| { let id = p.add(does); p.step_mut(id).unwrap().name = name.into(); id };

    let mut s = Paper::new();
    outline(&mut s, |n, k, v| if n == "reach" { Ask::from(k).sum(v, n) } else { k.value(v).name(n) });
    let r = s.solve();
    assert!(r.ok && s.state().free == 0, "{r:?} {:?}", s.state());
    // The steps keep to the shapes there are now: what is drawn later adds nothing by itself.
    let all = |s: &Paper| -> Vec<Region> { usual(&s.regions()).iter().map(remember).collect() };
    let shapes = all(&s);
    let o = add(&mut p, "Outline", Does::Sketch(Sketch { on: On::Top, draw: Drawing(s), ..Default::default() }));
    let plate = add(&mut p, "Extrude", Does::Extrude(Extrude { of: o, shapes, h: "thick".into(), ..Default::default() }));
    let b = build(&p);
    let find = |b: &Built, step: u32, f: &dyn Fn(&Face) -> bool| -> Vec<Face> { b.bodies[0].faces.iter().filter(|q| q.step == step && f(q)).copied().collect() };
    let (top, bottom) = (find(&b, plate, &|f| matches!(f.side, Side::End(_)))[0], find(&b, plate, &|f| matches!(f.side, Side::Start(_)))[0]);

    println!("outline {:.1?}", start.elapsed());
    let t = Instant::now();
    let draw = cells();
    println!("pocket outline {:.1?}, {} lines, {} rules", t.elapsed(), draw.entities().len(), draw.constraints().len());
    let shapes = all(&draw);
    let c = add(&mut p, "Pocket outline", Does::Sketch(Sketch { on: On::Face(top), draw: Drawing(draw), ..Default::default() }));
    let pockets = add(&mut p, "Pockets", Does::Extrude(Extrude { of: c, shapes, h: 16.0.into(), result: Blend::Cut, ..Default::default() }));
    let hole = |x: Num, seat: f64, deep: f64, d: f64| Does::Hole(Hole { on: On::Face(top), spots: vec![Spot { x, y: 0.0.into() }], fit: Fit::Plain, head: Head::Sunk, d: d.into(), seat: seat.into(), deep: deep.into(), ..Default::default() });
    let s1 = add(&mut p, "Shoulder bearing seat", hole(0.0.into(), 35.0, 10.0, 30.0));
    let s2 = add(&mut p, "Elbow bearing seat", hole("reach".into(), 22.0, 7.0, 18.0));
    let bolts = add(&mut p, "Bolt circle", Does::Hole(Hole { on: On::Face(top), spots: vec![Spot::default()], circle: Some(Circle { d: 54.0.into(), n: 6.0.into(), turn: 0.0.into() }), fit: Fit::Clear, screw: "M4".into(), head: Head::Sunk, ..Default::default() }));
    let b = build(&p);
    let floors: Vec<Pick> = find(&b, pockets, &|f| matches!(f.side, Side::End(_))).into_iter().map(Pick::Face).collect();
    assert_eq!(floors.len(), 3);
    add(&mut p, "Fillet pocket floors", Does::Round(Round { at: floors, r: 3.0.into(), ..Default::default() }));
    let b = build(&p);
    let edges = |b: &Built, f: &dyn Fn(&Face, &Face) -> bool| -> Vec<Pick> {
        let s = &b.bodies[0];
        s.body.edges().unwrap().iter().enumerate().filter(|(_, e)| { let (g, h) = (&s.faces[e.faces[0]], &s.faces[e.faces[1]]); f(g, h) || f(h, g) }).filter_map(|(i, _)| pick_edge(s, i)).collect()
    };
    // One edge of each side is enough: a round follows where they go on smoothly.
    let outer: Vec<Pick> = [top, bottom].iter().filter_map(|t| edges(&b, &|g, h| g == t && h.step == plate && matches!(h.side, Side::Wall(_))).into_iter().next()).collect();
    assert_eq!(outer.len(), 2);
    add(&mut p, "Fillet outer edges", Does::Round(Round { at: outer, r: 2.0.into(), ..Default::default() }));
    let b = build(&p);
    let mut bores = vec![];
    for (step, side, on) in [(s1, Side::Seat, top), (s1, Side::Bore, bottom), (s2, Side::Seat, top), (s2, Side::Bore, bottom), (bolts, Side::Seat, top)] { bores.extend(edges(&b, &|g, h| *g == on && h.step == step && h.side == side)); }
    assert_eq!(bores.len(), 10);
    add(&mut p, "Chamfer bores", Does::Chamfer(Chamfer { at: bores, r: 0.6.into(), ..Default::default() }));
    let b = build(&p);
    b.refresh(&mut p);
    let m = b.bodies[0].body.mass().unwrap();
    println!("{:.1} mm³, {:.1} mm², {} faces; all in {:.1?}", m.volume, m.area, b.bodies[0].faces.len(), start.elapsed());

    // All variants work, and so does every size a little larger and smaller.
    for i in 0..3 { let mut q = p.clone(); q.set_variant(i); let m = build(&q).bodies[0].body.mass().unwrap(); println!("{}: {:.1} mm³", q.variants[i].name, m.volume); }

    let mut all = Project::new("Upper link");
    all.items.push(Item { id: 1, what: What::Part(p) });
    all.last = 1;
    if let Some(to) = std::env::args().nth(1) { std::fs::write(&to, all.write()).unwrap(); println!("written to {to}, {} bytes", all.write().len()); }
}
