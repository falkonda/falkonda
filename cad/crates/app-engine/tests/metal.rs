//! Sheet metal: bent, laid flat again, and said as a script.
mod common;
use app_doc::metal::{Corner, Curl, Flange, Fold, Form, Hem, Relief, Rule, Seat, Plate};
use app_doc::steps::{Blend, Does, Drawing, Fit, Head, Hole, Num, On, Pick, Sketch as Drawn, Spot, To};
use app_doc::{Edge, Part};
use app_engine::metal::{Blank, Metal, unfold};
use app_engine::{Built, Engine, Is, Order, pick_edge};
use app_sketch::Sketch;
use kern_math::Vec3;
use kern_occt::Occt;
use kern_occt::show::{Sits, lies};
use kern_script::Kernel;
use std::f64::consts::PI;

fn build(e: &Engine, p: &Part) -> Built { e.build(p, &Order::default()).unwrap() }
#[track_caller]
fn fine(b: &Built) {
    for s in &b.steps { assert!(matches!(s.is, Is::Fine), "step {}: {:?}", s.id, s.is); }
    for q in &b.bodies { assert_eq!(Occt.check(&q.body).unwrap(), Vec::<String>::new()); }
}
fn volume(b: &Built) -> f64 { b.bodies.iter().map(|b| b.body.mass().unwrap().volume).sum() }
/// The edge whose middle is nearest to a place.
#[track_caller]
fn edge(b: &Built, at: [f64; 3]) -> Edge {
    let at = Vec3::new(at[0], at[1], at[2]);
    let (s, i, d) = b.bodies.iter().flat_map(|s| s.body.edges().unwrap().iter().enumerate().map(move |(i, e)| (s, i, e.mid.dist(at)))).min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    assert!(d < 4.5, "no edge near {at:?}, the next one is {d} away");
    let Some(Pick::Edge(e)) = pick_edge(s, i) else { panic!() };
    e
}
fn rect(w: f64, l: f64, rule: Rule) -> Part { let mut p = Part::new("Sheet"); p.add(Does::Plate(Plate { w: w.into(), l: l.into(), rule, ..Default::default() })); p }
fn n(v: f64) -> Num { v.into() }
/// Laid flat, with everything checked that holds for every sheet.
#[track_caller]
fn blank(b: &Built) -> Blank {
    let s = &b.bodies[0];
    let m = b.metals.get(&s.id).cloned().unwrap_or_default();
    let q = unfold(&s.body, &m, None).unwrap_or_else(|f| panic!("{f:?}"));
    assert!(!q.more, "there is more than the sheet");
    // bent up in full it is the body again
    let all = lies(&s.body).unwrap();
    let full = |_: usize| 1.0;
    let at = q.stands(&full);
    for (i, z) in q.zones.iter().enumerate() {
        for p in z.rings.iter().flatten() {
            let v = q.place(i, &at[i], &full, *p, 0.0);
            let off = match all[z.face].sits { Sits::Plane { o, n } => (v - o).dot(n).abs(), Sits::Cylinder { o, axis, r } => ((v - o).cross(axis).norm() - r).abs(), _ => f64::INFINITY };
            assert!(off < 1e-5, "a place of face {} is {off} off", z.face);
        }
    }
    // and half way nothing tears
    let half = |_: usize| 0.4;
    let at = q.stands(&half);
    for (i, z) in q.zones.iter().enumerate() {
        for (j, w) in q.zones.iter().enumerate().skip(i + 1) {
            for p in z.rings.iter().flatten() { for r in w.rings.iter().flatten() { if p.dist(*r) < 1e-7 && w.bend != z.bend {
                let (a, c) = (q.place(i, &at[i], &half, *p, 0.0), q.place(j, &at[j], &half, *r, 0.0));
                // only a corner may touch without holding together
                if a.dist(c) > 1e-4 { assert!(q.rings.iter().flatten().any(|b| b.start().dist(*p) < 1e-3), "torn at {p:?}"); }
            } } }
        }
    }
    q
}
fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-5 }
const BA: f64 = PI / 2.0 * (2.0 + 0.44 * 2.0);

#[test]
fn a_side_goes_up_and_comes_down_again() {
    let e = Engine::default();
    for (seat, reach, flat) in [(Seat::Inside, 60.0, 60.0 + 20.0 - 8.0 + BA), (Seat::Outside, 62.0, 62.0 + 20.0 - 8.0 + BA), (Seat::Beyond, 64.0, 64.0 + 20.0 - 8.0 + BA)] {
        for flip in [false, true] {
            let mut p = rect(100.0, 60.0, Rule::default());
            let b = build(&e, &p);
            p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0, 2.0])], seat: seat.clone(), flip, ..Default::default() }));
            let b = build(&e, &p);
            fine(&b);
            let q = b.bodies[0].body.bounds().unwrap().size();
            assert!(near(q.x, 100.0) && near(q.y, reach) && near(q.z, 20.0), "{q:?}");
            let q = blank(&b);
            assert!(near(q.size.x, 100.0) && near(q.size.y, flat), "{:?} not {flat}", q.size);
            assert_eq!((q.bends.len(), q.rings.len()), (1, 1));
            assert!(near(q.bends[0].long(), 100.0) && near(q.bends[0].takes, BA) && near(q.bends[0].less, 8.0 - BA) && q.bends[0].up);
            assert!(near(q.area, 100.0 * flat));
            common::said(&e, &p, &b);
        }
    }
}

#[test]
fn four_sides_make_a_tray() {
    let e = Engine::default();
    for relief in [Relief::Round, Relief::Square, Relief::Tear] {
        for corner in [Corner::Over, Corner::Mitre, Corner::Open] {
            for angle in [90.0, 60.0, 115.0] {
                let mut p = rect(100.0, 60.0, Rule { relief: relief.clone(), ..Default::default() });
                let b = build(&e, &p);
                let edges = [[0.0, 30.0], [50.0, 0.0], [0.0, -30.0], [-50.0, 0.0]].map(|q| edge(&b, [q[0], q[1], 2.0])).to_vec();
                p.add(Does::Flange(Flange { edges: edges.clone(), angle: n(angle), corner: corner.clone(), ..Default::default() }));
                let b = build(&e, &p);
                let q = blank_named(&b, &format!("{relief:?} {corner:?} {angle}"));
                assert_eq!((q.bends.len(), q.rings.len()), (4, 1));
                assert!(!q.cares(None).iter().any(|c| c.kind == app_engine::metal::Trouble::Over), "{relief:?} {corner:?} {angle}");
                if angle == 90.0 {
                    common::said(&e, &p, &b);
                    let z = b.bodies[0].body.bounds().unwrap().size();
                    assert!(near(z.x, 100.0) && near(z.y, 60.0), "{z:?}");
                    // one after the other gives the same tray
                    if corner == Corner::Over {
                        let mut o = rect(100.0, 60.0, Rule { relief: relief.clone(), ..Default::default() });
                        for at in [[0.0, 30.0], [50.0, 0.0], [0.0, -30.0], [-50.0, 0.0]] { let c = build(&e, &o); fine(&c); let it = edge(&c, [at[0], at[1], 2.0]); o.add(Does::Flange(Flange { edges: vec![it], ..Default::default() })); }
                        let c = build(&e, &o);
                        let w = blank_named(&c, &format!("{relief:?} one by one"));
                        assert!((volume(&b) - volume(&c)).abs() < 1.0, "{relief:?}: {} and {}", volume(&b), volume(&c));
                        assert!(w.bends.len() == 4 && w.size.dist(q.size) < 1e-4);
                    }
                }
            }
        }
    }
}
#[track_caller]
fn blank_named(b: &Built, what: &str) -> Blank { for s in &b.steps { assert!(matches!(s.is, Is::Fine), "{what}: step {}: {:?}", s.id, s.is); } fine(b); eprintln!("{what}"); blank(b) }

#[test]
fn a_short_side_gets_its_relief() {
    let e = Engine::default();
    for relief in [Relief::Round, Relief::Square, Relief::Tear] {
        for seat in [Seat::Inside, Seat::Beyond] {
            let mut p = rect(100.0, 60.0, Rule { relief: relief.clone(), slot: Some(n(3.0)), ..Default::default() });
            let b = build(&e, &p);
            p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0, 2.0])], from: n(20.0), upto: n(30.0), seat: seat.clone(), ..Default::default() }));
            let b = build(&e, &p);
            let q = blank_named(&b, &format!("{relief:?} {seat:?}"));
            assert!(near(q.bends[0].long(), 50.0));
            common::said(&e, &p, &b);
        }
    }
}

#[test]
fn edges_are_folded_over() {
    let e = Engine::default();
    for (curl, d) in [(Curl::Closed, 0.0), (Curl::Open, 3.0), (Curl::Drop, 3.0), (Curl::Rolled, 6.0)] {
        for all in [false, true] {
            let mut p = rect(100.0, 60.0, Rule { t: n(1.0), r: n(1.0), ..Default::default() });
            let b = build(&e, &p);
            let edges = [[0.0, 30.0], [50.0, 0.0], [0.0, -30.0], [-50.0, 0.0]].map(|q| edge(&b, [q[0], q[1], 1.0]));
            p.add(Does::Hem(Hem { edges: edges[..if all { 4 } else { 1 }].to_vec(), curl: curl.clone(), l: n(10.0), d: n(d), ..Default::default() }));
            let b = build(&e, &p);
            let q = blank_named(&b, &format!("{curl:?} {all}"));
            assert_eq!(q.bends.len(), if all { 4 } else { 1 });
            let z = b.bodies[0].body.bounds().unwrap().size();
            assert!(near(z.y, 60.0) && near(z.x, 100.0), "{curl:?} {z:?}");
            common::said(&e, &p, &b);
        }
    }
}

fn drawn(p: &mut Part, on: On, draw: impl Fn(&mut Sketch)) -> u32 { let mut s = Sketch::new(); draw(&mut s); p.add(Does::Sketch(Drawn { on, draw: Drawing(s), ..Default::default() })) }
fn row(s: &mut Sketch, all: &[[f64; 2]]) { for w in all.windows(2) { s.line(w[0], w[1]).unwrap(); } }

#[test]
fn a_line_from_the_side_becomes_a_sheet() {
    let e = Engine::default();
    for flip in [false, true] {
        let mut p = Part::new("Hat");
        let of = drawn(&mut p, On::Front, |s| row(s, &[[-40.0, 0.0], [-20.0, 0.0], [-20.0, 25.0], [20.0, 25.0], [20.0, 0.0], [40.0, 0.0]]));
        p.add(Does::Plate(Plate { form: Form::Path, of, flip, ..Default::default() }));
        let b = build(&e, &p);
        fine(&b);
        let q = blank(&b);
        assert_eq!(q.bends.len(), 4);
        // the way along the outside of two corners and the inside of the others
        let long = 20.0 + 25.0 + 40.0 + 25.0 + 20.0 + 2.0 * (BA - 8.0) + 2.0 * (BA - 4.0);
        assert!(near(q.size.x.max(q.size.y), long), "{:?} not {long}", q.size);
        common::said(&e, &p, &b);
    }
}

#[test]
fn what_is_folded_along_a_line_unfolds_to_what_it_was() {
    let e = Engine::default();
    for (jog, flip, down) in [(None, false, false), (None, true, true), (Some(12.0), false, false), (Some(12.0), true, true)] {
        let mut p = rect(100.0, 60.0, Rule::default());
        // a hole that goes along
        p.add(Does::Hole(Hole { spots: vec![Spot { x: n(35.0), y: n(5.0) }], fit: Fit::Plain, head: Head::None, d: n(8.0), on: On::Face(app_doc::Face { step: 1, side: app_doc::Side::End(1), copy: 0, comp: 0, near: [0.0, 0.0, 2.0] }), ..Default::default() }));
        let b = build(&e, &p);
        fine(&b);
        let was = blank(&b);
        let of = drawn(&mut p, On::Face(app_doc::Face { step: 1, side: app_doc::Side::End(1), copy: 0, comp: 0, near: [0.0, 0.0, 2.0] }), |s| row(s, &[[5.0, -40.0], [5.0, 40.0]]));
        p.add(Does::Fold(Fold { of, jog: jog.map(n), flip, down, ..Default::default() }));
        let b = build(&e, &p);
        let q = blank_named(&b, &format!("{jog:?} {flip} {down}"));
        assert!(q.size.dist(was.size) < 1e-5 && near(q.area, was.area) && q.rings.len() == 2, "{:?} {:?}", q.size, was.size);
        assert_eq!(q.bends.len(), if jog.is_some() { 2 } else { 1 });
        common::said(&e, &p, &b);
        // the edges of what moved are still there for the next step
        let far = b.bodies[0].body.edges().unwrap().iter().map(|e| e.mid).max_by(|a, b| a.z.abs().total_cmp(&b.z.abs())).unwrap();
        assert!(edge(&b, [far.x, far.y, far.z]).a.step >= 1);
    }
}

#[test]
fn sides_grow_out_of_sides() {
    let e = Engine::default();
    let mut p = rect(100.0, 60.0, Rule { t: n(1.5), r: n(1.5), ..Default::default() });
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: [[0.0, 30.0], [50.0, 0.0], [0.0, -30.0], [-50.0, 0.0]].map(|q| edge(&b, [q[0], q[1], 1.5])).to_vec(), h: n(30.0), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    // a rim inwards along the upper edges
    let top = |x: f64, y: f64| edge(&b, [x, y, 30.0]);
    p.add(Does::Flange(Flange { edges: vec![top(0.0, 28.5), top(48.5, 0.0), top(0.0, -28.5), top(-48.5, 0.0)], h: n(12.0), corner: Corner::Mitre, ..Default::default() }));
    let b = build(&e, &p);
    let q = blank_named(&b, "rim");
    assert_eq!(q.bends.len(), 8);
    let z = b.bodies[0].body.bounds().unwrap().size();
    assert!(near(z.x, 100.0) && near(z.y, 60.0) && near(z.z, 30.0), "{z:?}");
    common::said(&e, &p, &b);
}

#[test]
fn a_hole_may_lie_in_a_bend() {
    let e = Engine::default();
    let mut p = rect(100.0, 60.0, Rule::default());
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0, 2.0])], h: n(30.0), ..Default::default() }));
    p.add(Does::Simple(app_doc::steps::Simple { shape: app_doc::steps::Outline::Circle, y: n(22.0), d: n(10.0), result: Blend::Cut, to: To::Both, h: n(200.0), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let q = blank(&b);
    assert_eq!(q.rings.len(), 2);
    let hole = app_engine::metal::points(&q.rings[1], 0.001);
    assert!(app_engine::metal::area(&hole) < -78.0, "{}", app_engine::metal::area(&hole));
    assert!(q.cares(None).iter().any(|c| c.kind == app_engine::metal::Trouble::Near && c.is == 0.0));
}

#[test]
fn what_is_no_sheet_says_so() {
    let e = Engine::default();
    let mut p = Part::new("Block");
    p.add(Does::Simple(app_doc::steps::Simple { w: n(40.0), l: n(30.0), h: n(20.0), ..Default::default() }));
    let b = build(&e, &p);
    let f = unfold(&b.bodies[0].body, &Metal::default(), None).unwrap_err();
    assert!(f.why.contains("not a sheet"), "{:?}", f.why);
    // a pipe is closed all around
    let mut p = Part::new("Pipe");
    let of = drawn(&mut p, On::Top, |s| { for r in [0.0, 2.0] { let (a, b) = (30.0 - r, 20.0 - r); row(s, &[[-a, -b], [a, -b], [a, b], [-a, b], [-a, -b]]); } });
    p.add(Does::Extrude(app_doc::steps::Extrude { of, h: n(50.0), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let m = Metal { t: Metal::guess(&b.bodies[0].body).unwrap(), ..Default::default() };
    assert!(near(m.t, 2.0));
    // a surface says what makes a sheet of it
    let mut p = Part::new("Skin");
    let of = drawn(&mut p, On::Top, |s| { row(s, &[[0.0, 0.0], [50.0, 0.0], [50.0, 2.0], [0.0, 2.0]]); });
    p.add(Does::Extrude(app_doc::steps::Extrude { of, h: n(30.0), result: Blend::Skin, ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    assert_eq!(Metal::guess(&b.bodies[0].body), None);
    assert!(unfold(&b.bodies[0].body, &Metal::default(), None).unwrap_err().why.contains("Thicken"));
    let mut q = p.clone();
    q.add(Does::Flange(Flange { edges: vec![edge(&b, [25.0, 0.0, 30.0])], h: n(20.0), ..Default::default() }));
    let b = build(&e, &q);
    let Is::Fails(f) = &b.steps[2].is else { panic!() };
    assert!(f.why.contains("Thicken"), "{f:?}");
    let mut q = p.clone();
    let of = drawn(&mut q, On::Front, |s| { row(s, &[[0.0, 15.0], [50.0, 15.0]]); });
    q.add(Does::Fold(Fold { of, ..Default::default() }));
    let b = build(&e, &q);
    let Is::Fails(f) = &b.steps[3].is else { panic!() };
    assert!(f.why.contains("Thicken"), "{f:?}");
    // too low a side says what would work
    let mut p = rect(100.0, 60.0, Rule::default());
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0, 2.0])], h: n(3.0), ..Default::default() }));
    let b = build(&e, &p);
    let Is::Fails(f) = &b.steps[1].is else { panic!() };
    assert!(e.helps(&p, 2, &f.fixes[0], &Order::default()), "{f:?}");
    // and so does one that runs into another
    let mut p = rect(100.0, 60.0, Rule::default());
    let b = build(&e, &p);
    p.add(Does::Flange(Flange { edges: [[0.0, 30.0], [50.0, 0.0]].map(|q| edge(&b, [q[0], q[1], 2.0])).to_vec(), h: n(30.0), ..Default::default() }));
    let b = build(&e, &p);
    fine(&b);
    let it = edge(&b, [0.0, 28.0, 30.0]);
    p.add(Does::Flange(Flange { edges: vec![it], h: n(12.0), ..Default::default() }));
    let b = build(&e, &p);
    assert!(matches!(&b.steps[2].is, Is::Fails(f) if f.why.contains("runs into")), "{:?}", b.steps[2].is);
}

/// A bent sheet: 100 x 60, 20 high at the back, with a K factor of its own.
fn bent_sheet(e: &Engine, k: f64) -> (Part, app_doc::Body) {
    let mut p = rect(100.0 * k, 60.0 * k, Rule { t: n(2.0 * k), r: n(3.0 * k), k: n(0.33), slot: Some(n(2.0 * k)), ..Default::default() });
    let b = build(e, &p);
    p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0 * k, 2.0 * k])], h: n(20.0 * k), ..Default::default() }));
    (p, b.bodies[0].id)
}
/// Every body laid flat: its size, the bends and what they take.
#[track_caller]
fn flats(b: &Built) -> Vec<(f64, f64, f64, Vec<f64>)> {
    fine(b);
    b.bodies.iter().map(|s| {
        let m = b.metals.get(&s.id).unwrap_or_else(|| panic!("nothing is known of {:?}", s.id));
        let q = unfold(&s.body, m, None).unwrap_or_else(|f| panic!("{f:?}"));
        (q.size.x.max(q.size.y), q.size.x.min(q.size.y), q.area, q.bends.iter().map(|b| b.takes).collect())
    }).collect()
}
#[track_caller]
fn alike(a: &(f64, f64, f64, Vec<f64>), b: &(f64, f64, f64, Vec<f64>)) { assert!(near(a.0, b.0) && near(a.1, b.1) && (a.2 - b.2).abs() < 1e-3 && a.3.len() == b.3.len() && a.3.iter().zip(&b.3).all(|(a, b)| near(*a, *b)), "{a:?} instead of {b:?}"); }

#[test]
fn a_scaled_sheet_is_one_drawn_that_size() {
    let e = Engine::default();
    for k in [2.0, 0.5, 1.015] {
        let (p, _) = bent_sheet(&e, k);
        let drawn = flats(&build(&e, &p));
        assert_eq!(drawn[0].3.len(), 1);
        for copy in [false, true] {
            let (mut p, body) = bent_sheet(&e, 1.0);
            let small = flats(&build(&e, &p));
            p.add(Does::Move(app_doc::steps::Move { bodies: vec![body], size: n(k * 100.0), x: n(if copy { 500.0 } else { 0.0 }), copy, ..Default::default() }));
            let l = flats(&build(&e, &p));
            assert_eq!(l.len(), 1 + usize::from(copy));
            alike(l.last().unwrap(), &drawn[0]);
            if copy { alike(&l[0], &small[0]); }
        }
    }
}

#[test]
fn a_side_goes_on_a_scaled_sheet() {
    let e = Engine::default();
    for k in [2.0, 0.5] {
        // bent and then scaled further on, against everything drawn at once
        let side = |p: &mut Part| { let b = build(&e, p); let q = b.bodies[0].body.bounds().unwrap(); let low = q.min.z + 2.0 * k; p.add(Does::Flange(Flange { edges: vec![edge(&b, [(q.min.x + q.max.x) / 2.0, q.min.y, low])], h: n(15.0), ..Default::default() })); };
        let (mut drawn, _) = bent_sheet(&e, k);
        side(&mut drawn);
        let (mut p, body) = bent_sheet(&e, 1.0);
        p.add(Does::Move(app_doc::steps::Move { bodies: vec![body], size: n(k * 100.0), ..Default::default() }));
        side(&mut p);
        let (a, b) = (build(&e, &p), build(&e, &drawn));
        alike(&flats(&a)[0], &flats(&b)[0]);
        assert_eq!(flats(&a)[0].3.len(), 2);
        assert!((volume(&a) - volume(&b)).abs() < 1e-3);
    }
}

#[test]
fn copies_and_pieces_bend_like_the_sheet() {
    let e = Engine::default();
    let (p, body) = bent_sheet(&e, 1.0);
    let one = flats(&build(&e, &p));
    let mut q = p.clone();
    q.add(Does::Move(app_doc::steps::Move { bodies: vec![body], x: n(300.0), copy: true, ..Default::default() }));
    let mut m = p.clone();
    m.add(Does::Mirror(app_doc::steps::Mirror { bodies: vec![body], about: On::Right, join: false, ..Default::default() }));
    let mut r = p.clone();
    r.add(Does::Pattern(app_doc::steps::Pattern { bodies: vec![body], how: app_doc::steps::Array::Grid(app_doc::steps::Grid { n: n(3.0), gap: n(300.0), ..Default::default() }), ..Default::default() }));
    for (p, many) in [(q, 2), (m, 2), (r, 3)] {
        let b = build(&e, &p);
        for s in &b.steps { assert!(matches!(s.is, Is::Fine), "{:?}", s.is); }
        let l = b.bodies.iter().map(|s| b.metals.get(&s.id).map(|m| m.k)).collect::<Vec<_>>();
        assert_eq!(l, vec![Some(0.33); many]);
        for f in flats(&b) { alike(&f, &one[0]); }
    }
    // cut in two across the bend
    let mut s = p.clone();
    s.add(Does::Split(app_doc::steps::Split { by: On::Right, ..Default::default() }));
    let l = flats(&build(&e, &s));
    assert_eq!(l.len(), 2);
    for f in &l { assert!(near(f.2 * 2.0, one[0].2) && f.3.len() == 1 && near(f.3[0], one[0].3[0]), "{f:?}"); }
}

#[test]
fn a_flat_sheet_is_scaled_by_direction() {
    let e = Engine::default();
    let mut p = rect(100.0, 60.0, Rule { k: n(0.33), ..Default::default() });
    let body = build(&e, &p).bodies[0].id;
    p.add(Does::Move(app_doc::steps::Move { bodies: vec![body], each: true, sx: n(120.0), sz: n(150.0), ..Default::default() }));
    let b = build(&e, &p);
    let top = b.bodies[0].body.bounds().unwrap().max.z;
    p.add(Does::Flange(Flange { edges: vec![edge(&b, [0.0, 30.0, top])], ..Default::default() }));
    let b = build(&e, &p);
    let m = &b.metals[&body];
    assert!(near(m.t, 3.0) && near(m.r, 3.0) && m.k == 0.33, "{m:?}");
    let mut q = rect(120.0, 60.0, Rule { t: n(3.0), r: n(3.0), k: n(0.33), ..Default::default() });
    let c = build(&e, &q);
    q.add(Does::Flange(Flange { edges: vec![edge(&c, [0.0, 30.0, 3.0])], ..Default::default() }));
    alike(&flats(&b)[0], &flats(&build(&e, &q))[0]);
}

/// Through a STEP file, as it would come from somebody else: no steps, no rule, only faces.
/// `free`: every round face is written as a rational spline, which is how some programs say it.
fn sent(b: &kern_occt::Body, free: bool) -> kern_occt::Body {
    let cx = kern_script::kernel::Ctx::new(0, Default::default());
    let text = Occt.write(&cx, kern_script::kernel::Format::Step, &[kern_script::kernel::Part { name: "x", bodies: std::slice::from_ref(b) }]).unwrap();
    let text = if free { splined(&String::from_utf8(text).unwrap()).into_bytes() } else { text };
    let mut l = kern_occt::file::bodies(&cx, &text).unwrap();
    assert_eq!(l.len(), 1);
    l.pop().unwrap()
}

/// A STEP file with its cylinders as splines of degree 2 by 1, 2 m long.
fn splined(text: &str) -> String {
    let (head, tail) = text.split_once("DATA;").unwrap();
    let (data, end) = tail.split_once("ENDSEC;").unwrap();
    let all: Vec<(u32, String)> = data.split(';').filter_map(|l| { let (n, v) = l.trim().split_once('=')?; Some((n.trim().trim_start_matches('#').parse().ok()?, v.split_whitespace().collect::<Vec<_>>().join(" "))) }).collect();
    let say = |n: u32| all.iter().find(|l| l.0 == n).unwrap().1.as_str();
    let refs = |v: &str| -> Vec<u32> { v.split('#').skip(1).map(|s| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()).collect() };
    let triple = |n: u32| { let v = say(n); let v = &v[v.rfind('(').unwrap() + 1..]; let l: Vec<f64> = v.trim_end_matches([')', ' ']).split(',').map(|x| x.trim().parse().unwrap()).collect(); Vec3::new(l[0], l[1], l[2]) };
    let mut next = all.iter().map(|l| l.0).max().unwrap();
    let mut out = format!("{head}DATA;\n");
    for (n, v) in &all {
        if !v.starts_with("CYLINDRICAL_SURFACE") { out += &format!("#{n} = {v};\n"); continue; }
        let r: f64 = v.trim_end_matches(')').rsplit(',').next().unwrap().trim().parse().unwrap();
        let at = refs(say(refs(v)[0]));
        let (o, z, x) = (triple(at[0]), triple(at[1]).normalized().unwrap(), triple(at[2]).normalized().unwrap());
        let (y, w) = (z.cross(x), 0.5f64.sqrt());
        let mut rows = vec![];
        for i in 0..9 {
            let (c, s) = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0)][i];
            let p = o + x * (r * c) + y * (r * s);
            let two = [-1000.0, 1000.0].map(|h| { next += 1; let q = p + z * h; out += &format!("#{next} = CARTESIAN_POINT('',({:.12E},{:.12E},{:.12E}));\n", q.x, q.y, q.z); format!("#{next}") });
            rows.push(format!("({})", two.join(",")));
        }
        let weights = (0..9).map(|i| if i % 2 == 0 { "(1.,1.)".to_string() } else { format!("({w:.15},{w:.15})") }).collect::<Vec<_>>().join(",");
        out += &format!("#{n} = ( BOUNDED_SURFACE() B_SPLINE_SURFACE(2,1,({}),.UNSPECIFIED.,.F.,.F.,.F.) B_SPLINE_SURFACE_WITH_KNOTS((3,2,2,2,3),(2,2),(0.,1.,2.,3.,4.),(-1000.,1000.),.UNSPECIFIED.) GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_SURFACE(({weights})) REPRESENTATION_ITEM('') SURFACE() );\n", rows.join(","));
    }
    format!("{out}ENDSEC;{end}")
}

/// Twenty bent parts go out as STEP files and come back. Each is as long as a workshop works it out by hand: the sides up to their sharp
/// corners, less 2 tan(θ/2) (r + t) and plus θ (r + K t) for each bend, with r instead of r + t where the corner was drawn inside.
/// Half of them come back with every bend as a free-form surface, as some programs write it.
#[test]
fn twenty_parts_from_files_are_as_long_as_by_hand() {
    let e = Engine::default();
    // thickness, radius, K factor; the first side, then for each bend by how much it turns (left is more than 0) and the next side
    type Case = (f64, f64, f64, f64, &'static [(f64, f64)]);
    let all: [Case; 20] = [
        (2.0, 2.0, 0.44, 30.0, &[(90.0, 20.0)]),
        (1.0, 1.0, 0.44, 30.0, &[(90.0, 20.0), (90.0, 30.0)]),
        (1.5, 1.5, 0.38, 25.0, &[(90.0, 40.0), (-90.0, 25.0)]),
        (3.0, 2.0, 0.33, 50.0, &[(45.0, 40.0)]),
        (0.8, 0.5, 0.42, 12.0, &[(90.0, 20.0), (-90.0, 30.0), (-90.0, 20.0), (90.0, 12.0)]),
        (2.0, 5.0, 0.5, 60.0, &[(120.0, 45.0)]),
        (1.2, 1.2, 0.44, 15.0, &[(60.0, 33.0), (30.0, 41.0)]),
        (6.0, 9.0, 0.45, 120.0, &[(90.0, 80.0), (-45.0, 60.0)]),
        (1.0, 0.2, 0.3, 20.0, &[(90.0, 10.0), (90.0, 15.0), (90.0, 5.0)]),
        (2.5, 2.5, 0.41, 44.0, &[(-15.0, 51.0), (-75.0, 23.0)]),
        (1.5, 3.0, 0.44, 35.0, &[(135.0, 40.0)]),
        (4.0, 4.0, 0.4, 70.0, &[(30.0, 65.0), (-30.0, 70.0)]),
        (0.5, 0.5, 0.44, 8.0, &[(90.0, 9.0), (-90.0, 7.5), (90.0, 9.0), (-90.0, 8.0)]),
        (1.0, 10.0, 0.5, 60.0, &[(90.0, 60.0), (90.0, 60.0)]),
        (2.0, 1.0, 0.35, 28.0, &[(90.0, 100.0), (90.0, 28.0)]),
        (1.6, 1.6, 0.44, 16.3, &[(53.13, 27.9), (53.13, 16.3)]),
        (3.0, 6.0, 0.47, 90.0, &[(-100.0, 77.7)]),
        (2.0, 2.0, 0.44, 15.0, &[(45.0, 25.0), (45.0, 25.0), (45.0, 15.0)]),
        (10.0, 10.0, 0.42, 145.0, &[(90.0, 80.0)]),
        (1.27, 0.7366, 0.5, 19.05, &[(90.0, 50.8), (-90.0, 12.7)]),
    ];
    let mut worst = 0.0f64;
    for (i, (t, r, k, first, turns)) in all.into_iter().enumerate() {
        let mut p = Part::new("Path");
        let (mut at, mut way) = ([0.0, 0.0], 0.0f64);
        let mut row_of = vec![at];
        let mut go = |turn: f64, long: f64| { way += turn.to_radians(); at = [at[0] + long * way.cos(), at[1] + long * way.sin()]; row_of.push(at); };
        go(0.0, first);
        for (a, l) in turns { go(*a, *l); }
        let of = drawn(&mut p, On::Front, |s| row(s, &row_of));
        p.add(Does::Plate(Plate { form: Form::Path, of, wide: n(37.0), rule: Rule { t: n(t), r: n(r), k: n(k), ..Rule::default() }, ..Default::default() }));
        let b = build(&e, &p);
        fine(&b);
        let long = first + turns.iter().map(|(a, l)| { let th = a.abs().to_radians(); l + th * (r + k * t) - 2.0 * (th / 2.0).tan() * if *a > 0.0 { r + t } else { r } }).sum::<f64>();
        let body = sent(&b.bodies[0].body, i % 2 == 1);
        assert_eq!(body.faces().unwrap().iter().filter(|f| matches!(f.kind, kern_script::kernel::FaceKind::Other)).count(), if i % 2 == 1 { 2 * turns.len() } else { 0 }, "part {i}");
        let thick = Metal::guess(&body).unwrap();
        assert!((thick - t).abs() < 1e-6, "part {i}: {thick} thick");
        let q = unfold(&body, &Metal { t: thick, k, ..Metal::default() }, None).unwrap_or_else(|f| panic!("part {i}: {f:?}"));
        let (a, c) = (q.size.x.max(q.size.y), q.size.x.min(q.size.y));
        let (big, small) = (long.max(37.0), long.min(37.0));
        worst = worst.max((a - big).abs()).max((c - small).abs());
        assert!((a - big).abs() < 1e-3 && (c - small).abs() < 1e-3, "part {i}: {:?}, by hand {long}", q.size);
        assert_eq!(q.bends.len(), turns.len(), "part {i}");
        assert!((q.area - 37.0 * long).abs() < 0.05);
    }
    eprintln!("the worst of 20 is {worst:.6} mm off");
}
