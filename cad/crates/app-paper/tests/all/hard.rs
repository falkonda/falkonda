//! Attacks: nothing may panic, hang or write a number that is none, whatever the bodies and the sheet are like.
use app_paper::*;
use crate::common::*;
use kern_math::{Transform, Vec2, Vec3};
use std::time::{Duration, Instant};

const FAR: f64 = f64::INFINITY;

fn finite(t: &str, name: &str) { for w in ["NaN", "nan", "inf", "Inf"] { assert!(!t.contains(w), "{name}: {w} in a file"); } }

/// Everything that can be done with bodies, one after the other.
fn everything(b: &[Body], name: &str) {
    let start = Instant::now();
    let s = Solids::new(b);
    let mut rnd = Rnd(3);
    for l in [Look::FRONT, Look::ABOVE, Look::RIGHT, Look::iso(), rnd.look()] {
        let f = s.view(&l, How::default());
        for i in &f.lines { assert!(i.trace.is_finite(), "{name}: {i:?}"); }
        let c = s.bounds();
        let near = if c.is_empty() { 0.0 } else { c.center().dot(l.to) };
        let f = s.section(&l, v2(1.0, 0.0), &[Slice { from: -FAR, to: FAR, near }], How::default());
        for i in &f.lines { assert!(i.trace.is_finite(), "{name}: {i:?}"); }
        assert!(f.cuts.iter().all(|c| c.area().is_finite()), "{name}");
        finite(&view_dxf(&f, true, true), name);
    }
    let mut p = Sheet::propose(&s, &Wish::default());
    let _ = p.missing(&s);
    p.follow(&s);
    p.arrange(&s, Arrange::New);
    let d = p.draw(&s);
    for i in &d.items { assert!(i.bounds().min.is_finite() && i.bounds().max.is_finite(), "{name}: {i:?}"); }
    finite(&d.svg(), name);
    finite(&d.dxf(), name);
    let f = d.pdf();
    assert!(f.starts_with(b"%PDF"));
    assert_eq!(Sheet::from_text(&p.to_text()).as_ref(), Ok(&p), "{name}");
    for i in 0..s.len() { let _ = s.outline(i, None); }
    assert!(start.elapsed() < Duration::from_secs(60), "{name} takes {:?}", start.elapsed());
}

#[test]
fn touching_bodies() {
    // side by side, on top of each other, the same one twice, one inside of the other
    let at = |x: f64, y: f64, z: f64, i: u64| placed(block(20.0, 20.0, 10.0), i, Transform::translation(v3(x, y, z)));
    everything(&[at(0.0, 0.0, 0.0, 1), at(20.0, 0.0, 0.0, 2)], "beside");
    everything(&[at(0.0, 0.0, 0.0, 1), at(0.0, 0.0, 10.0, 2), at(0.0, 0.0, 20.0, 3)], "stacked");
    everything(&[at(0.0, 0.0, 0.0, 1), at(0.0, 0.0, 0.0, 2)], "twice");
    everything(&[at(0.0, 0.0, 0.0, 1), placed(block(10.0, 10.0, 5.0), 2, Transform::translation(v3(5.0, 5.0, 2.0)))], "inside");
    // two blocks side by side are seen as a box with one line where they meet
    let s = Solids::new(&[at(0.0, 0.0, 0.0, 1), at(20.0, 0.0, 0.0, 2)]);
    let f = s.view(&Look::FRONT, How::default());
    let len: f64 = f.lines.iter().filter(|i| i.kind == Kind::Visible).map(|i| i.trace.len()).sum();
    near(len, 100.0 + 10.0, 1e-6, "lines");
    assert!(f.lines.iter().all(|i| i.kind == Kind::Visible), "{:?}", f.lines);
    // of a stack one sees every joint, and of the second block below nothing from above
    let s = Solids::new(&[at(0.0, 0.0, 0.0, 1), at(0.0, 0.0, 10.0, 2)]);
    let f = s.view(&Look::ABOVE, How::default());
    near(f.lines.iter().map(|i| i.trace.len()).sum(), 80.0, 1e-6, "from above");
}

#[test]
fn very_small_and_very_large() {
    for (k, name) in [(1e-3, "a thousandth"), (1e3, "a thousand times"), (1e5, "a hundred thousand times")] {
        let grow = |b: Body| placed(b, 1, Transform::scaling(Vec3::ZERO, k).unwrap());
        for (n, b) in [("plate", plate()), ("shaft", shaft())] {
            everything(&[grow(b.clone())], &format!("{n} {name}"));
            // it looks the same, only larger
            let (a, c) = (Solids::new(std::slice::from_ref(&b)).view(&Look::ABOVE, How::default()), Solids::new(&[grow(b)]).view(&Look::ABOVE, How::default()));
            assert_eq!(a.lines.len(), c.lines.len(), "{n} {name}");
            let sum = |f: &Flat| f.lines.iter().map(|i| i.trace.len()).sum::<f64>();
            assert!((sum(&a) * k / sum(&c) - 1.0).abs() < 1e-6, "{n} {name}");
        }
    }
    // far away from the origin
    for x in [1e4, 1e6] {
        let b = placed(plate(), 1, Transform::translation(v3(x, -x, x)));
        everything(std::slice::from_ref(&b), "far away");
        assert_eq!(Solids::new(&[b]).view(&Look::ABOVE, How::default()).lines.len(), Solids::new(&[plate()]).view(&Look::ABOVE, How::default()).lines.len(), "{x}");
    }
}

#[test]
fn tiny_holes_and_thin_walls() {
    let b = pull(&rounded(0.0, 0.0, 1000.0, 600.0, 0.0), 20.0, &[hole(100.0, 100.0, 0.05, 20.0), hole(500.0, 300.0, 200.0, 20.0), hole(900.0, 500.0, 0.4, 5.0)], step());
    everything(std::slice::from_ref(&b), "tiny holes");
    let s = Solids::new(std::slice::from_ref(&b));
    let f = s.view(&Look::ABOVE, How::default());
    for r in [0.05, 0.4, 200.0] { assert!(f.lines.iter().any(|i| i.kind == Kind::Visible && matches!(i.trace, Trace::Arc { r: q, .. } if (q - r).abs() < 1e-9)), "{r}"); }
    for t in [1e-2, 1e-4] { everything(&[tube(50.0, t, 100.0)], "thin tube"); everything(&[block(200.0, 100.0, t)], "foil"); }
    let f = Solids::new(&[tube(50.0, 1e-2, 100.0)]).view(&Look::ABOVE, How::default()).lines.iter().filter(|i| i.trace.is_closed()).count();
    assert_eq!(f, 2);
    everything(&[block(2000.0, 1.0, 1.0)], "needle");
}

#[test]
fn mirrored_and_turned() {
    let m = Transform::mirror(Vec3::ZERO, Vec3::X).unwrap();
    let b = placed(plate(), 1, m);
    everything(std::slice::from_ref(&b), "mirrored");
    let (a, c) = (Solids::new(&[plate()]).view(&Look::ABOVE, How::default()), Solids::new(&[b]).view(&Look::ABOVE, How::default()));
    let sum = |f: &Flat, k: Kind| f.lines.iter().filter(|i| i.kind == k).map(|i| i.trace.len()).sum::<f64>();
    for k in [Kind::Visible, Kind::Hidden] { near(sum(&a, k), sum(&c, k), 1e-6, "mirrored"); }
    for (n, b) in zoo() { everything(&[tilted(b)], &format!("{n} tilted")); }
}

#[test]
fn nothing_and_nonsense() {
    everything(&[], "nothing");
    everything(&[Body::default(), Body::default()], "empty bodies");
    let one = |f: &dyn Fn(&mut Body)| { let mut b = plate(); f(&mut b); b };
    let nan = f64::NAN;
    let list: Vec<(&str, Body)> = vec![
        ("no edges", one(&|b| b.edges.clear())),
        ("no faces", one(&|b| b.faces.clear())),
        ("no triangles", one(&|b| b.tri.clear())),
        ("no normals", one(&|b| b.out.clear())),
        ("no face numbers", one(&|b| b.face.clear())),
        ("no points", one(&|b| b.at.clear())),
        ("numbers too high", one(&|b| { for t in b.tri.iter_mut().step_by(7) { t[1] = u32::MAX; } for f in b.face.iter_mut().step_by(5) { *f = 4_000_000; } for e in &mut b.edges { e.faces[1] = usize::MAX; } })),
        ("points that are none", one(&|b| for p in b.at.iter_mut().step_by(11) { p.y = nan; })),
        ("points at the end of the world", one(&|b| for p in b.at.iter_mut().step_by(13) { p.x = f64::INFINITY; })),
        ("very far points", one(&|b| b.at[5].x = 1e300)),
        ("wrong surfaces", one(&|b| { for (i, f) in b.faces.iter_mut().enumerate() { f.sits = match i % 6 { 0 => Sits::Sphere { o: Vec3::ZERO, r: -1.0 }, 1 => Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::ZERO, r: 1.0 }, 2 => Sits::Plane { o: v3(nan, 0.0, 0.0), n: Vec3::Z }, 3 => Sits::Torus { o: Vec3::ZERO, axis: Vec3::Z, major: 1e300, minor: 0.0 }, 4 => Sits::Cone { tip: Vec3::ZERO, axis: Vec3::Z, half: 3.0 }, _ => Sits::Cylinder { o: v3(3.0, 1.0, 2.0), axis: Vec3::X, r: 7.0 } }; } })),
        ("wrong edges", one(&|b| for (i, e) in b.edges.iter_mut().enumerate() { match i % 5 { 0 => e.pts.clear(), 1 => e.pts.truncate(1), 2 => e.pts[0].z = nan, 3 => e.curve = Curve::Circle { o: Vec3::ZERO, axis: Vec3::X, r: 1e-300 }, _ => { let p = e.pts[0]; for q in &mut e.pts { *q = p; } } } })),
        ("triangles in one point", one(&|b| for t in b.tri.iter_mut().step_by(3) { t[2] = t[0]; })),
        ("half of the triangles", one(&|b| { let mut i = 0; b.tri.retain(|_| { i += 1; i % 2 == 0 }); })),
        ("turned triangles", one(&|b| for t in b.tri.iter_mut().step_by(2) { t.swap(0, 1); })),
        ("every triangle twice", one(&|b| { let t = b.tri.clone(); b.tri.extend(t); })),
        ("a strange thread", one(&|b| for f in &mut b.faces { f.thread = Some(Thread { name: "M×".into(), d: nan, depth: Some(-3.0) }); })),
        ("a mass that is none", one(&|b| b.mass = Some(nan))),
    ];
    for (name, b) in list {
        everything(std::slice::from_ref(&b), name);
        // and the user is told
        let s = Solids::new(std::slice::from_ref(&b));
        if ["points that are none", "wrong edges", "numbers too high", "no points"].contains(&name) { assert!(!s.faults().is_empty() && s.faults().iter().all(|f| f.ends_with(".")), "{name}: {:?}", s.faults()); }
    }
}

#[test]
fn bodies_damaged_at_random() {
    let mut rnd = Rnd(99);
    let l = zoo();
    for i in 0..60 {
        let (name, mut b) = l[i % l.len()].clone();
        for _ in 0..1 + (rnd.next() * 12.0) as usize {
            let any = |r: &mut Rnd, n: usize| (r.next() * n as f64) as usize % n.max(1);
            match (rnd.next() * 8.0) as u32 {
                0 => { let k = any(&mut rnd, b.tri.len()); b.tri.remove(k); }
                1 => { let (k, n) = (any(&mut rnd, b.tri.len()), b.at.len()); b.tri[k][1] = any(&mut rnd, n) as u32; }
                2 => { let k = any(&mut rnd, b.at.len()); b.at[k] = rnd.dir() * rnd.between(0.0, 50.0); }
                3 => { let (k, n) = (any(&mut rnd, b.face.len()), b.faces.len()); b.face[k] = any(&mut rnd, n) as u32; }
                4 if !b.edges.is_empty() => { let k = any(&mut rnd, b.edges.len()); b.edges.remove(k); }
                5 if !b.edges.is_empty() => { let (k, n) = (any(&mut rnd, b.edges.len()), b.faces.len()); b.edges[k].faces = [any(&mut rnd, n), any(&mut rnd, n)]; }
                6 => { let (k, j) = (any(&mut rnd, b.faces.len()), any(&mut rnd, b.faces.len())); b.faces[k].sits = b.faces[j].sits; }
                _ if !b.edges.is_empty() => { let (k, j) = (any(&mut rnd, b.edges.len()), any(&mut rnd, b.edges.len())); b.edges[k].curve = b.edges[j].curve; }
                _ => {}
            }
        }
        everything(&[b], &format!("{name}, damaged {i} times"));
    }
}

#[test]
fn a_sheet_full_of_nonsense() {
    let b = plate();
    let s = Solids::new(std::slice::from_ref(&b));
    let good = Sheet::propose(&s, &Wish::default());
    let bad = [f64::NAN, FAR, -FAR, 0.0, -1.0, 1e300, 1e-300, 1e3, 1e-4];
    let see = |p: &Sheet, what: &str| {
        let t = Instant::now();
        let d = p.draw(&s);
        finite(&d.svg(), what);
        finite(&d.dxf(), what);
        assert!(d.pdf().starts_with(b"%PDF") && t.elapsed() < Duration::from_secs(30), "{what} {:?}", t.elapsed());
        let _ = p.missing(&s);
        let mut q = p.clone();
        q.arrange(&s, Arrange::All);
        q.follow(&s);
    };
    for x in bad {
        let mut p = good.clone();
        p.scale = x;
        see(&p, "scale");
        let mut p = good.clone();
        p.pen = x;
        see(&p, "pen");
        let mut p = good.clone();
        p.views[0].at = v2(x, 100.0);
        p.views[0].scale = Some(x);
        p.views[0].breaks = vec![Break { up: false, from: x, to: 10.0 }, Break { up: true, from: 10.0, to: x }];
        p.move_view(p.views[0].id, v2(x, x));
        see(&p, "view");
        let mut p = good.clone();
        for q in &mut p.sizes { q.at = Some(v2(x, x)); q.held = true; q.tolerance = Tolerance::Limits { up: x, lo: -x }; }
        see(&p, "sizes");
        let mut p = good.clone();
        let v = p.views[0].id;
        p.add(What::Detail { of: v, at: Ref::place(v3(x, 0.0, 0.0)), r: x }, v2(x, 0.0));
        p.add(What::Section { of: v, from: v2(x, 0.0), cut: Cutting { through: vec![Pass { at: Ref::place(v3(0.0, x, 0.0)), until: Some(Ref::place(v3(x, x, x))) }; 3], half: Some(Half::High), way: vec![] } }, v2(1.0, 1.0));
        p.measure(v, Measure::Finish { of: Ref::place(v3(x, x, x)), ra: x, machined: Machined::Any });
        p.measure(v, Measure::Distance { a: Ref::place(v3(x, x, x)), b: Ref::place(Vec3::ZERO), along: Along::Straight });
        see(&p, "detail and section");
    }
    // a view of a view that is gone, one of itself, and sizes without a view
    let mut p = good.clone();
    p.add(What::Beside { of: ViewId(999), from: v2(1.0, 0.0), onto: None }, v2(0.0, 0.0));
    let own = p.views[1].id;
    p.views[1].what = What::Beside { of: own, from: v2(1.0, 0.0), onto: None };
    p.measure(ViewId(999), Measure::Note { of: None, text: "x".into() });
    see(&p, "loose ends");
    // very long words, and letters nobody has
    let mut p = good.clone();
    p.title.title = "മലയാളം ".repeat(200);
    let v = p.views[0].id;
    p.measure(v, Measure::Note { of: None, text: "x\n".repeat(300) });
    p.views[0].name = "\u{0}\u{7}<&>\"".into();
    see(&p, "words");
    // nothing on the sheet has a place outside of all numbers
    let far = p.draw(&s).pick(v2(FAR, f64::NAN), 1.0).is_none();
    assert!(far);
    let _: Vec2 = good.cell_box(Cell::Title).mid();
}

#[test]
fn a_wall_of_steps_seen_from_the_front() {
    // many faces exactly edge-on and exactly behind each other
    let mut p: Vec<(f64, f64)> = vec![(0.0, 0.0), (100.0, 0.0)];
    for i in 0..20 { p.extend([(100.0 - 5.0 * i as f64, 2.0 * (i + 1) as f64), (95.0 - 5.0 * i as f64, 2.0 * (i + 1) as f64)]); }
    let b = pull(&poly(&p), 30.0, &[], step());
    everything(std::slice::from_ref(&b), "steps");
    let s = Solids::new(std::slice::from_ref(&b));
    // from the side every step is one line, nothing is hidden and nothing is there twice
    let f = s.view(&Look::RIGHT, How::default());
    assert!(f.lines.iter().all(|i| i.kind == Kind::Visible));
    near(f.lines.iter().map(|i| i.trace.len()).sum(), 21.0 * 30.0 + 80.0, 1e-6, "lines");
}
