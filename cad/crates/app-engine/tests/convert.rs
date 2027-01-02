//! A block becomes a sheet, forms are pressed into it, and a sheet goes from one line to another one.
mod common;
use app_doc::metal::{Convert, Corner, Morph, Plate, Press, Relief, Rule, Stamp};
use app_doc::steps::{Blend, Does, Drawing, Num, On, Pick, Simple, Sketch as Drawn, Spot};
use app_doc::{Edge, Face, Part};
use app_engine::metal::{Blank, Metal, unfold};
use app_engine::{Built, Engine, Is, Order, pick_edge};
use app_sketch::{Point2, Sketch};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_occt::show::{Sits, lies};
use kern_script::Kernel;
use std::f64::consts::PI;

fn n(v: f64) -> Num { v.into() }
fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(b: &Built) {
    for s in &b.steps { assert!(matches!(s.is, Is::Fine), "step {}: {:?}", s.id, s.is); assert!(s.remarks.is_empty(), "{:?}", s.remarks); }
    for q in &b.bodies { assert_eq!(Occt.check(&q.body).unwrap(), Vec::<String>::new()); }
}
fn fails(b: &Built) -> String { b.steps.iter().find_map(|s| if let Is::Fails(f) = &s.is { Some(f.why.english().to_string()) } else { None }).unwrap_or_default() }
#[track_caller]
fn edge(b: &Built, at: [f64; 3]) -> Edge {
    let at = Vec3::new(at[0], at[1], at[2]);
    let (s, i, d) = b.bodies.iter().flat_map(|s| s.body.edges().unwrap().iter().enumerate().map(move |(i, e)| (s, i, e.mid.dist(at)))).min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    assert!(d < 1.0, "no edge near {at:?}, the next one is {d} away");
    let Some(Pick::Edge(e)) = pick_edge(s, i) else { panic!() };
    e
}
#[track_caller]
fn face(b: &Built, at: [f64; 3], n: [f64; 3]) -> Face {
    let (at, n) = (Vec3::new(at[0], at[1], at[2]), Vec3::new(n[0], n[1], n[2]));
    let s = &b.bodies[0];
    let i = lies(&s.body).unwrap().iter().enumerate().filter(|(_, l)| matches!(l.sits, Sits::Plane { o, n: m } if m.dot(n) > 0.999 && (o - at).dot(n).abs() < 1e-3)).map(|(i, _)| (i, s.body.faces().unwrap()[i].mid.dist(at))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
    s.faces[i]
}
/// Laid flat, and bent up again it is the body: every place of every border lies on its face.
#[track_caller]
fn blank(b: &Built) -> Blank {
    let s = &b.bodies[0];
    let q = unfold(&s.body, b.metals.get(&s.id).unwrap_or(&Metal::default()), None).unwrap_or_else(|f| panic!("{f:?}"));
    assert!(!q.more, "there is more than the sheet");
    let all = lies(&s.body).unwrap();
    let full = |_: usize| 1.0;
    let at = q.stands(&full);
    for (i, z) in q.zones.iter().enumerate() { if z.bend.is_some_and(|b| q.bends[b].r == 0.0) { continue; } for p in z.rings.iter().flatten() {
        let v = q.place(i, &at[i], &full, *p, 0.0);
        let off = match all[z.face].sits { Sits::Plane { o, n } => (v - o).dot(n).abs(), Sits::Cylinder { o, axis, r } => ((v - o).cross(axis).norm() - r).abs(), _ => f64::INFINITY };
        assert!(off < 1e-5, "a place of face {} is {off} off", z.face);
    } }
    q
}
fn block(x: f64, y: f64, z: f64) -> Part { let mut p = Part::new("Block"); p.add(Does::Simple(Simple { w: n(x), l: n(y), h: n(z), ..Default::default() })); p }
fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-5 }
/// The bottom edges of a block.
fn sides(b: &Built, x: f64, y: f64) -> Vec<Pick> { [[0.0, -0.5 * y], [0.5 * x, 0.0], [0.0, 0.5 * y], [-0.5 * x, 0.0]].map(|q| Pick::Edge(edge(b, [q[0], q[1], 0.0]))).to_vec() }

#[test]
fn a_block_becomes_a_tray() {
    let e = Engine::default();
    for relief in [Relief::Round, Relief::Square, Relief::Tear] {
        for corner in [Corner::Over, Corner::Mitre, Corner::Open] {
            for flip in [false, true] {
                let what = format!("{relief:?} {corner:?} {flip}");
                let mut p = block(100.0, 60.0, 20.0);
                let b = build(&e, &p);
                p.add(Does::Convert(Convert { face: Some(face(&b, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0])), bends: sides(&b, 100.0, 60.0), flip, corner: corner.clone(), rule: Rule { relief: relief.clone(), ..Default::default() } }));
                let b = build(&e, &p);
                eprintln!("{what}");
                fine(&b);
                let q = blank(&b);
                let z = b.bodies[0].body.bounds().unwrap().size();
                let more = if flip { 2.0 } else { 0.0 };
                assert!(near(z.x, 100.0 + 2.0 * more) && near(z.y, 60.0 + 2.0 * more) && near(z.z, 20.0 + more), "{what}: {z:?}");
                assert_eq!((q.bends.len(), q.rings.len()), (4, 1), "{what}");
                // both outside heights and the floor, less what every bend saves
                let less = 2.0 * 4.0 - PI / 2.0 * (2.0 + 0.44 * 2.0);
                let want = [100.0, 60.0].map(|v| v + 2.0 * more + 2.0 * (20.0 + more) - 2.0 * less);
                assert!(near(q.size.x, want[0]) && near(q.size.y, want[1]), "{what}: {:?} and not {want:?}", q.size);
                common::said(&e, &p, &b);
            }
        }
    }
}

#[test]
fn a_bracket_out_of_a_step() {
    // an L seen from the side: one corner goes out, one goes in, and a part of a side stands beyond the bend
    let e = Engine::default();
    let mut p = Part::new("Step");
    let mut sk = Sketch::new();
    let c = [(0.0, 0.0), (80.0, 0.0), (80.0, 20.0), (40.0, 20.0), (40.0, 50.0), (0.0, 50.0)].map(|q| Point2::new(q.0, q.1));
    for i in 0..6 { sk.line(c[i], c[(i + 1) % 6]).unwrap(); }
    let s = p.add(Does::Sketch(Drawn { on: On::Front, draw: Drawing(sk), ..Default::default() }));
    p.add(Does::Extrude(app_doc::steps::Extrude { of: s, h: n(30.0), ..Default::default() }));
    let b = build(&e, &p);
    let y = b.bodies[0].body.bounds().unwrap();
    let m = 0.5 * (y.min.y + y.max.y);
    // right end, the step, the upright, the top
    let bends = vec![Pick::Edge(edge(&b, [80.0, m, 20.0])), Pick::Edge(edge(&b, [40.0, m, 20.0])), Pick::Edge(edge(&b, [40.0, m, 50.0]))];
    for flip in [false, true] {
        let mut p = p.clone();
        p.add(Does::Convert(Convert { face: Some(face(&b, [60.0, m, 20.0], [0.0, 0.0, 1.0])), bends: bends.clone(), flip, ..Default::default() }));
        let b = build(&e, &p);
        fine(&b);
        let q = blank(&b);
        assert_eq!(q.bends.len(), 3);
        // the lengths along the skin of the block, each bend less by its two tangents and more by its arc
        let (ba, t) = (PI / 2.0 * 2.88, 2.0);
        let (o, i) = if flip { (2.0, 4.0) } else { (4.0, 2.0) };
        let want = 20.0 + 40.0 + 30.0 + 40.0 - 2.0 * (o + i + o) + 3.0 * ba;
        let _ = t;
        assert!(near(q.size.x.max(q.size.y), want), "{flip}: {:?} and not {want}", q.size);
        common::said(&e, &p, &b);
    }
}

#[test]
fn a_ring_is_refused_and_said() {
    let e = Engine::default();
    let mut p = block(100.0, 60.0, 20.0);
    let b = build(&e, &p);
    let mut bends = sides(&b, 100.0, 60.0);
    bends.push(Pick::Edge(edge(&b, [50.0, 30.0, 10.0])));
    p.add(Does::Convert(Convert { face: Some(face(&b, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0])), bends, ..Default::default() }));
    assert!(fails(&build(&e, &p)).contains("ring"), "{}", fails(&build(&e, &p)));
}

#[test]
fn every_form_is_pressed_and_found_again() {
    let e = Engine::default();
    for press in Press::ALL {
        for flip in [false, true] {
            for on in [On::Top, On::Plane(0)] {
                let mut p = Part::new("Sheet");
                p.add(Does::Plate(Plate { w: n(120.0), l: n(80.0), rule: Rule { t: n(1.0), r: n(1.0), ..Default::default() }, ..Default::default() }));
                let b = build(&e, &p);
                let on = if on == On::Top { On::Face(face(&b, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0])) } else { On::Top };
                let (l, w, h): (f64, f64, f64) = match press { Press::Collar => (0.0, 0.0, 1.5), Press::Dimple => (0.0, 9.0, 0.0), Press::Emboss => (30.0, 16.0, 3.0), Press::Bead => (40.0, 10.0, 2.5), Press::Bridge => (24.0, 8.0, 4.0), Press::Louver => (40.0, 10.0, 5.0) };
                p.add(Does::Stamp(Stamp { on, spots: vec![Spot { x: n(-25.0), y: n(10.0) }, Spot { x: n(25.0), y: n(10.0) }], press: press.clone(), l: n(l.max(1.0)), w: n(w.max(1.0)), h: n(h.max(1.0)), flip, turn: n(15.0), ..Default::default() }));
                let what = format!("{press:?} {flip}");
                eprintln!("{what}");
                let b = build(&e, &p);
                fine(&b);
                let q = blank(&b);
                assert_eq!(q.forms.len(), 2, "{what}");
                assert!(near(q.size.x, 120.0) && near(q.size.y, 80.0), "{what}: {:?}", q.size);
                for f in &q.forms {
                    assert_eq!(f.press, press, "{what}");
                    let bounds = b.bodies[0].body.bounds().unwrap();
                    let tall = (bounds.max.z - 1.0).max(-bounds.min.z);
                    assert!(near(f.tall, tall), "{what}: {} and not {tall}", f.tall);
                    assert!(near(f.mid().dist(Point2::new(60.0, 50.0)), 25.0) || near(f.mid().dist(Point2::new(60.0, 30.0)), 25.0) || (f.mid().dist(Point2::new(60.0, 50.0)) - 25.0).abs() < 3.0 || (f.mid().dist(Point2::new(60.0, 30.0)) - 25.0).abs() < 3.0, "{what}: {:?}", f.mid());
                    assert_eq!(f.pilot.is_some(), matches!(press, Press::Dimple | Press::Collar), "{what}");
                }
                assert_eq!(q.rings.len(), if matches!(press, Press::Dimple | Press::Collar) { 3 } else { 1 }, "{what}");
                // the metal of a collar comes out of its hole
                if let (Some((_, d)), Press::Collar) = (q.forms[0].pilot, &press) { let v = b.bodies[0].body.mass().unwrap().volume; assert!((9600.0 - PI * d * d / 2.0 - v).abs() < 0.15, "{what}: {v} with {d}"); }
                // a dimple is bent: 45° with a mean radius of 1, then what is left of the cone
                if let (Some((_, d)), Press::Dimple) = (q.forms[0].pilot, &press) { let b = (PI / 8.0).tan() * 1.5; let want = 2.0 * (4.5 + b - PI / 4.0 - (4.7 * 0.5f64.sqrt() - b)); assert!((d - want).abs() < 0.03, "{what}: {d} and not {want}"); }
                common::said(&e, &p, &b);
            }
        }
    }
}

#[test]
fn a_sheet_goes_from_a_square_to_a_circle() {
    let e = Engine::default();
    let mut p = Part::new("Transition");
    // half a square with rounded corners below, half a circle above, open to the same side
    let mut a = Sketch::new();
    let q = |x: f64, y: f64| Point2::new(x, y);
    a.line(q(-40.0, 0.0), q(-40.0, 30.0)).unwrap();
    a.arc(q(-30.0, 30.0), q(-30.0, 40.0), q(-40.0, 30.0)).unwrap();
    a.line(q(-30.0, 40.0), q(30.0, 40.0)).unwrap();
    a.arc(q(30.0, 30.0), q(40.0, 30.0), q(30.0, 40.0)).unwrap();
    a.line(q(40.0, 30.0), q(40.0, 0.0)).unwrap();
    let mut c = Sketch::new();
    c.arc(q(0.0, 0.0), q(25.0, 0.0), q(-25.0, 0.0)).unwrap();
    let from = p.add(Does::Sketch(Drawn { on: On::Top, draw: Drawing(a), ..Default::default() }));
    let plane = p.add(Does::Plane(app_doc::steps::Plane { from: app_doc::steps::On::Top, d: n(60.0), ..Default::default() }));
    let to = p.add(Does::Sketch(Drawn { on: On::Plane(plane), draw: Drawing(c), ..Default::default() }));
    for flip in [false, true] {
        let mut p = p.clone();
        p.add(Does::Morph(Morph { from, to, n: n(6.0), flip, rule: Rule { t: n(1.0), r: n(1.0), ..Default::default() } }));
        let b = build(&e, &p);
        fine(&b);
        let q = blank(&b);
        assert!(q.bends.len() >= 12, "{}", q.bends.len());
        assert!((q.area * 1.0 / b.bodies[0].body.mass().unwrap().volume - 1.0).abs() < 0.01);
        common::said(&e, &p, &b);
    }
    let _ = Blend::New;
}

/// A closed line of a sketch pulled up from the ground.
fn pulled(c: &[(f64, f64)], on: On, h: f64) -> Part {
    let mut p = Part::new("Pulled");
    let mut sk = Sketch::new();
    for i in 0..c.len() { let q = |i: usize| Point2::new(c[i % c.len()].0, c[i % c.len()].1); sk.line(q(i), q(i + 1)).unwrap(); }
    let s = p.add(Does::Sketch(Drawn { on, draw: Drawing(sk), ..Default::default() }));
    p.add(Does::Extrude(app_doc::steps::Extrude { of: s, h: n(h), ..Default::default() }));
    p
}

#[test]
fn bends_without_a_radius_are_laid_flat() {
    let e = Engine::default();
    // a channel, a Z and a shallow V, 2 mm thick, drawn with sharp corners; all lengths inside plus what K says for a radius of nothing
    let v = |a: f64| 2.0 * (a.to_radians() / 2.0).tan();
    let ba = |a: f64| a.to_radians() * 0.44 * 2.0;
    let (s, c) = 30f64.to_radians().sin_cos();
    for (name, line, want, bends) in [
        ("channel", vec![(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (48.0, 30.0), (48.0, 2.0), (2.0, 2.0), (2.0, 20.0), (0.0, 20.0)], 46.0 + 28.0 + 18.0 + 2.0 * ba(90.0), 2),
        ("z", vec![(0.0, 0.0), (40.0, 0.0), (40.0, 28.0), (70.0, 28.0), (70.0, 30.0), (38.0, 30.0), (38.0, 2.0), (0.0, 2.0)], 38.0 + 26.0 + 30.0 + 2.0 * ba(90.0), 2),
        ("v", vec![(0.0, 0.0), (40.0, 0.0), (40.0 + 50.0 * c, 50.0 * s), (40.0 + 50.0 * c - 2.0 * s, 50.0 * s + 2.0 * c), (40.0 - v(30.0), 2.0), (0.0, 2.0)], 90.0 - 2.0 * v(30.0) + ba(30.0), 1),
    ] {
        let p = pulled(&line, On::Front, 25.0);
        let b = build(&e, &p);
        fine(&b);
        let s = &b.bodies[0];
        for f in 0..s.faces.len() {
            let Ok(q) = unfold(&s.body, &Metal::default(), Some(f)) else { continue };
            assert!(!q.more && q.rings.len() == 1 && q.bends.len() == bends, "{name}: {q:?}");
            let long = q.size.x.max(q.size.y);
            assert!(near(long, want) && near(q.size.x.min(q.size.y), 25.0), "{name}: {:?} and not {want}", q.size);
            assert!(near(q.area, want * 25.0), "{name}: {}", q.area);
            assert!(q.bends.iter().all(|b| b.r == 0.0));
        }
        assert!(unfold(&s.body, &Metal::default(), None).is_ok());
    }
    // a tray with four sharp sides, its corners open: two walls stop short
    let mut p = block(100.0, 60.0, 20.0);
    let b = build(&e, &p);
    p.add(Does::Shell(app_doc::steps::Shell { open: vec![face(&b, [0.0, 0.0, 20.0], [0.0, 0.0, 1.0])], t: n(2.0), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let why = unfold(&b.bodies[0].body, &Metal::default(), None).unwrap_err().why;
    assert!(why.contains("closes on itself"), "{}", why.english());
    for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] { p.add(Does::Simple(Simple { x: n(49.0 * x), y: n(29.0 * y), w: n(2.4), l: n(2.4), h: n(25.0), on: On::Top, flip: true, result: Blend::Cut, ..Default::default() })); }
    let b = build(&e, &p);
    fine(&b);
    let q = unfold(&b.bodies[0].body, &Metal::default(), None).unwrap();
    let want = [96.0, 56.0].map(|v| v + 2.0 * (18.0 + ba(90.0)));
    assert!(!q.more && q.bends.len() == 4 && q.rings.len() == 1, "{q:?}");
    assert!(near(q.size.x, want[0]) && near(q.size.y, want[1]), "{:?} and not {want:?}", q.size);
}

#[test]
fn a_bend_table_goes_before_the_k_factor() {
    use app_doc::metal::{Chart, Flange, Gives, Sample};
    let e = Engine::default();
    let mut p = Part::new("Sheet");
    p.add(Does::Plate(Plate { w: n(100.0), l: n(60.0), ..Default::default() }));
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0, 2.0])], ..Default::default() }));
    let row = |r: f64, angle: f64, v: f64| Sample { r, angle, v };
    p.charts.push(Chart { name: "Shop".into(), t: 2.0, gives: Gives::Deduction, rows: vec![row(2.0, 90.0, 3.5), row(2.0, 45.0, 1.2)], ..Default::default() });
    let q = blank(&build(&e, &p));
    assert!(near(q.size.y, 60.0 + 20.0 - 3.5) && near(q.bends[0].less, 3.5), "{:?}", q.size);
    // one for another thickness says nothing, and one for its own material goes first
    p.charts[0].t = 3.0;
    assert!(near(blank(&build(&e, &p)).bends[0].less, 8.0 - PI / 2.0 * 2.88));
    p.charts[0].t = 2.0;
    p.charts.push(Chart { rows: vec![row(2.0, 90.0, 3.7)], of: "steel".into(), ..p.charts[0].clone() });
    p.material = "steel".into();
    assert!(near(blank(&build(&e, &p)).bends[0].less, 3.7));
}

#[test]
fn blocks_of_many_shapes_become_sheets() {
    let e = Engine::default();
    // corners that are not square, and sides that lean
    for (i, c) in [vec![(-40.0, -30.0), (40.0, -30.0), (40.0, 20.0), (0.0, 45.0), (-40.0, 20.0)], vec![(-40.0, -30.0), (55.0, -30.0), (25.0, 30.0), (-25.0, 30.0)], vec![(0.0, -30.0), (40.0, 30.0), (-40.0, 30.0)], vec![(0.0, 0.0), (80.0, 0.0), (80.0, 30.0), (30.0, 30.0), (30.0, 70.0), (0.0, 70.0)]].into_iter().enumerate() {
        for relief in [Relief::Round, Relief::Square, Relief::Tear] { for corner in [Corner::Over, Corner::Mitre, Corner::Open] { for flip in [false, true] {
            let mut p = pulled(&c, On::Top, 15.0);
            let b = build(&e, &p);
            let k = c.len();
            let bends: Vec<Pick> = (0..k).map(|i| Pick::Edge(edge(&b, [0.5 * (c[i].0 + c[(i + 1) % k].0), 0.5 * (c[i].1 + c[(i + 1) % k].1), 0.0]))).collect();
            p.add(Does::Convert(Convert { face: Some(face(&b, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0])), bends, flip, corner: corner.clone(), rule: Rule { t: n(1.5), r: n(1.5), relief: relief.clone(), ..Default::default() } }));
            eprintln!("{i} {relief:?} {corner:?} {flip}");
            let b = build(&e, &p);
            fine(&b);
            let q = blank(&b);
            assert_eq!((q.bends.len(), q.rings.len()), (k, 1));
            let over: Vec<_> = q.cares(None).into_iter().filter(|c| c.kind == app_engine::metal::Trouble::Over).collect();
            // two sides in a corner that goes in want the same piece of the sheet, and that is said
            assert!(over.is_empty() != (i == 3), "{over:?} {:?}", q.rings[0]);
        } } }
    }
}

#[test]
fn round_edges_and_holes_of_a_block_stay() {
    let e = Engine::default();
    let mut p = block(100.0, 60.0, 20.0);
    let b = build(&e, &p);
    let long = [Pick::Edge(edge(&b, [0.0, -30.0, 0.0])), Pick::Edge(edge(&b, [0.0, 30.0, 0.0]))];
    p.add(Does::Round(app_doc::steps::Round { at: long.to_vec(), r: n(5.0), ..Default::default() }));
    p.add(Does::Hole(app_doc::steps::Hole { spots: vec![Spot { x: n(20.0), y: n(5.0) }], d: n(8.0), on: On::Top, flip: true, ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let s = &b.bodies[0];
    let bends: Vec<Pick> = lies(&s.body).unwrap().iter().enumerate().filter(|(_, l)| matches!(l.sits, Sits::Cylinder { r, .. } if (r - 5.0).abs() < 1e-6)).map(|(i, _)| Pick::Face(s.faces[i])).collect();
    assert_eq!(bends.len(), 2);
    for flip in [false, true] {
        let mut p = p.clone();
        p.add(Does::Convert(Convert { face: Some(face(&b, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0])), bends: bends.clone(), flip, ..Default::default() }));
        let b = build(&e, &p);
        fine(&b);
        let q = blank(&b);
        let r = if flip { 5.0 } else { 3.0 };
        let want = 50.0 + 2.0 * 15.0 + PI * (r + 0.88);
        assert!(q.rings.len() == 2 && q.bends.len() == 2 && near(q.size.y, want) && near(q.size.x, 100.0), "{:?} and not {want}", q.size);
    }
}

#[test]
fn an_old_sheet_only_gets_its_numbers() {
    let e = Engine::default();
    let p = pulled(&[(0.0, 0.0), (50.0, 0.0), (50.0, 30.0), (48.0, 30.0), (48.0, 2.0), (0.0, 2.0)], On::Front, 25.0);
    let b = build(&e, &p);
    let mut q = p.clone();
    q.add(Does::Convert(Convert { face: Some(b.bodies[0].faces[0]), rule: Rule { k: n(0.3), ..Default::default() }, ..Default::default() }));
    let c = build(&e, &q);
    fine(&c);
    assert!(near(c.bodies[0].body.mass().unwrap().volume, b.bodies[0].body.mass().unwrap().volume));
    assert!(near(blank(&c).bends[0].takes, PI / 2.0 * 0.6));
}

#[test]
fn metal_beside_a_bend_gets_its_relief() {
    let e = Engine::default();
    let p = pulled(&[(0.0, 0.0), (80.0, 0.0), (80.0, 20.0), (40.0, 20.0), (40.0, 50.0), (0.0, 50.0)], On::Front, 30.0);
    let b = build(&e, &p);
    let y = b.bodies[0].body.bounds().unwrap().min.y;
    for relief in [Relief::Round, Relief::Square, Relief::Tear] { for flip in [false, true] { for all in [false, true] {
        let mut p = p.clone();
        let mut bends = vec![Pick::Edge(edge(&b, [60.0, y, 20.0]))];
        if all { bends.extend([Pick::Edge(edge(&b, [40.0, y, 35.0])), Pick::Edge(edge(&b, [20.0, y, 50.0])), Pick::Edge(edge(&b, [40.0, y, 0.0]))]); }
        p.add(Does::Convert(Convert { face: Some(face(&b, [20.0, y, 20.0], [0.0, -1.0, 0.0])), bends, flip, rule: Rule { relief: relief.clone(), ..Default::default() }, ..Default::default() }));
        eprintln!("{relief:?} {flip} {all}");
        let b = build(&e, &p);
        fine(&b);
        let q = blank(&b);
        assert_eq!((q.bends.len(), q.rings.len()), (if all { 4 } else { 1 }, 1));
        if !all {
            // the slot goes as far into the sheet as the bend does
            let deep = if flip { 2.0 } else { 4.0 };
            let (w, more) = match relief { Relief::Round => (2.0, PI / 2.0), Relief::Square => (2.0, 2.0), Relief::Tear => (0.1, 0.0) };
            let want = 80.0 * 20.0 + 40.0 * 30.0 - 40.0 * deep - w * deep - more + 40.0 * (PI / 2.0 * 2.88 + 30.0 - deep);
            assert!((q.area - want).abs() < 0.02, "{} and not {want}", q.area);
        }
    } } }
}
