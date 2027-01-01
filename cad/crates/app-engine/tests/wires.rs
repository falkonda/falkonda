//! Triangles of springs, tubes and lofts: closed, as exact as asked for, few, and there at once.
use app_doc::Part;
use app_doc::steps::*;
use app_engine::shown::{Fine, fine_for};
use app_engine::{Engine, Order};
use app_sketch::{Point2, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use std::collections::HashMap;
use std::time::Instant;

/// Draws the only body and says how many triangles it has and how many seconds they took.
#[track_caller]
fn drawn(name: &str, p: &Part, f: Fine) -> (usize, f64) {
    let e = Engine::default();
    let b = e.build(p, &Order::default()).unwrap();
    assert_eq!(b.bodies.len(), 1, "{name}: {:?}", b.steps.iter().map(|s| &s.is).collect::<Vec<_>>());
    let t = Instant::now();
    let s = e.seen(&b.bodies[0], f).unwrap();
    let t = t.elapsed().as_secs_f64();
    let at = |i: u32| { let v = s.mesh.v[i as usize]; [v[0], v[1], v[2]].map(f64::from) };
    let mut sides: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
    let mut volume = 0.0;
    for q in &s.mesh.tri {
        let [a, b, c] = q.map(at);
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let k = q.map(|i| at(i).map(|x| (x as f32 + 0.0).to_bits()));
        for (a, b) in [(k[0], k[1]), (k[1], k[2]), (k[2], k[0])] {
            if a != b { *sides.entry(if a < b { [a, b] } else { [b, a] }).or_default() += if a < b { 1 } else { -1 }; }
        }
    }
    let open = sides.values().filter(|n| **n != 0).count();
    let m = Occt.mass(&b.bodies[0].body).unwrap();
    println!("{name}: {} triangles in {t:.3} s, {open} open, volume {volume:.6} of {:.6}, may be {:.6} off", s.mesh.tri.len(), m.volume, m.area * f.chord);
    assert_eq!(open, 0, "{name}");
    assert!((volume - m.volume).abs() < m.area * f.chord, "{name}: {volume} instead of {}", m.volume);
    (s.mesh.tri.len(), t)
}
fn spring(wire: f64, wall: Option<f64>) -> Part {
    let mut p = Part::new("t");
    let along = p.add(Does::Curve(Curve { ..Default::default() }));
    p.add(Does::Sweep(Sweep { along, wire: Some(wire.into()), wall: wall.map(Into::into), result: Blend::New, ..Default::default() }));
    p
}

/// A wire of 0.01 mm took a minute, and one of 1 mm had 327,000 triangles.
#[test]
fn a_spring_is_drawn_at_once() {
    let f = fine_for(50.0);
    for d in [4.0, 1.0, 0.1, 0.01] {
        for f in [f, Fine { small: f.chord, ..f }, Fine { turn: 0.35, ..f }] {
            let (n, t) = drawn(&format!("wire {d}"), &spring(d, None), f);
            assert!(n < 90_000 && t < 5.0, "{d}: {n} triangles in {t} s");
        }
    }
    drawn("tube", &spring(4.0, Some(0.5)), f);
}

#[test]
fn lofts_are_closed() {
    let sheet = |p: &mut Part, on: On, z: f64, f: &dyn Fn(&mut Paper)| {
        let on = if z == 0.0 { on } else { On::Plane(p.add(Does::Plane(Plane { from: on, d: z.into(), ..Default::default() }))) };
        let mut s = Paper::new();
        f(&mut s);
        p.add(Does::Sketch(Sketch { on, draw: Drawing(s), ..Default::default() }))
    };
    let round = |x: f64, r: f64| move |s: &mut Paper| { s.circle(Point2::new(x, 0.0), r).unwrap(); };
    let square = |w: f64, l: f64| move |s: &mut Paper| { s.rect(Point2::new(-w, -l), Point2::new(w, l)).unwrap(); };
    let all: [(&str, Vec<Box<dyn Fn(&mut Paper)>>); 5] = [
        ("square to round", vec![Box::new(square(10.0, 10.0)), Box::new(round(0.0, 7.0))]),
        ("bottle", vec![Box::new(round(0.0, 20.0)), Box::new(round(0.0, 24.0)), Box::new(round(0.0, 8.0))]),
        ("bent", vec![Box::new(round(0.0, 10.0)), Box::new(round(15.0, 6.0)), Box::new(round(-5.0, 9.0)), Box::new(round(9.0, 2.0))]),
        ("squares", vec![Box::new(square(10.0, 20.0)), Box::new(square(25.0, 6.0)), Box::new(square(5.0, 5.0))]),
        ("thin", vec![Box::new(square(10.0, 0.05)), Box::new(square(10.0, 0.2)), Box::new(square(12.0, 0.05))]),
    ];
    for (name, l) in all {
        for size in [5.0, 50.0, 500.0] {
            let mut p = Part::new("t");
            let through = l.iter().enumerate().map(|(i, f)| sheet(&mut p, On::Top, 20.0 * i as f64, f)).collect();
            p.add(Does::Loft(Loft { through, ..Default::default() }));
            let (n, t) = drawn(&format!("{name}, {size}"), &p, fine_for(size));
            assert!(n < 150_000 && t < 5.0, "{name}: {n} triangles in {t} s");
        }
    }
}

/// Nothing but one round face, which had 34,000 triangles.
#[test]
fn a_ring_has_few_triangles() {
    let mut p = Part::new("t");
    p.add(Does::Solid(Solid { shape: Round3::Ring, d: 30.0.into(), d2: 6.0.into(), ..Default::default() }));
    let (n, _) = drawn("ring", &p, fine_for(50.0));
    assert!(n < 16_000, "{n}");
}

/// A real thread on a rod: a groove that winds round, cut off at both ends.
fn screw(d: f64, h: f64, size: &str) -> Part {
    let mut p = Part::new("t");
    let a = p.add(Does::Simple(Simple { shape: Outline::Circle, d: d.into(), h: h.into(), ..Default::default() }));
    let b = Engine::default().build(&p, &Order::default()).unwrap();
    let on = *b.bodies[0].faces.iter().find(|f| f.step == a && matches!(f.side, app_doc::Side::Wall(_))).unwrap();
    p.add(Does::Thread(Thread { on: vec![on], size: size.into(), real: true, ..Default::default() }));
    p
}
#[test]
fn a_thread_is_drawn_at_once() {
    let f = fine_for(30.0);
    let (n, t) = drawn("M10", &screw(10.0, 30.0, "M10"), f);
    assert!(n < 60_000 && t < 5.0, "{n} triangles in {t} s");
}
