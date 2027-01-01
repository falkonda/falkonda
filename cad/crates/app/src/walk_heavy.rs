//! Large parts at the desk: what each thing costs that a hand does, in milliseconds. It holds nobody up in `cargo test`:
//! `cargo test --release -p app --lib walk_heavy -- --ignored --nocapture` (`ONLY=holes` for one of them), with nothing beside it.
use crate::walk::Desk;
use app_doc::steps::*;
use app_doc::{Part, Num};
use std::time::Instant;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }
/// How long it takes, together with the frame that shows it. The worst one of all counts, as that is what one feels.
fn hands(d: &mut Desk, name: &str) {
    let (w, h) = (d.s.size.w as f32, d.s.size.h as f32);
    let each = |d: &mut Desk, what: &str, n: usize, does: &mut dyn FnMut(&mut Desk, usize)| {
        let mut l: Vec<f64> = (0..n).map(|i| { let t = Instant::now(); does(d, i); let _ = d.s.f.tick(); d.s.f.view(); ms(t) }).collect();
        l.sort_by(f64::total_cmp);
        println!("{name:>10}  {what:<22} usual {:7.2} ms, worst {:7.2} ms", l[n / 2], l[n - 1]);
    };
    d.go("key Esc; key Esc; key Shift F; wait 1500");
    each(d, "pointer moves", 120, &mut |d, i| d.s.f.moved(app_ui::geom::pt(w * 0.3 + i as f32 * w * 0.003, h * 0.4 + (i % 9) as f32 * 12.0)));
    each(d, "view turns", 60, &mut |d, i| { if i == 0 { d.s.f.down(1); } d.s.f.moved(app_ui::geom::pt(w * 0.5 + i as f32 * 3.0, h * 0.5 + i as f32)); });
    d.s.f.release(1);
    let t = Instant::now(); d.go(&format!("click {} {}; wait 300", w * 0.5, h * 0.5)); println!("{name:>10}  {:<22} {:7.1} ms", "click and what follows", ms(t));
    let t = Instant::now(); d.go("key Esc; key Ctrl A; wait 300"); println!("{name:>10}  {:<22} {:7.1} ms", "pick everything", ms(t));
    d.go("key Esc; key Esc");
}
fn show(name: &str, p: Part, first: impl Fn(&mut Part)) -> Desk {
    let mut d = Desk::empty(&format!("heavy-{name}"));
    let t = Instant::now();
    d.s.f.app.edit(|q| { *q = p.clone(); Ok(()) }).unwrap();
    let e = ms(t);
    d.s.rest().unwrap();
    println!("{name:>10}  {:<22} {:7.1} ms, of it the window {e:.1} ms", "built anew", ms(t));
    let w = d.app().work().unwrap();
    if let Some(b) = w.built.as_ref().and_then(|b| b.steps.iter().find(|s| !matches!(s.is, app_engine::Is::Fine))) { println!("{name:>10}  step {}: {:?}", b.id, b.is); }
    println!("{name:>10}  {} steps, {} bodies, {} faces, {:.0} mm³", w.part.steps.len(), w.shown.len(), w.shown.iter().map(|s| s.seen.faces.len()).sum::<usize>(), d.volume());
    let t = Instant::now(); d.s.f.app.edit(|q| { first(q); Ok(()) }).unwrap(); d.s.rest().unwrap();
    println!("{name:>10}  {:<22} {:7.1} ms, {}", "first number changed", ms(t), d.told());
    let t = Instant::now(); d.go("key Ctrl Z"); println!("{name:>10}  {:<22} {:7.1} ms", "undone", ms(t));
    hands(&mut d, name);
    let t = Instant::now(); d.s.f.app.save_all(); println!("{name:>10}  {:<22} {:7.1} ms", "saved", ms(t));
    d
}
fn plate(w: f64, l: f64) -> Part { let mut p = Part::new("Heavy"); p.add(Does::Simple(Simple { w: w.into(), l: l.into(), h: 6.0.into(), ..Default::default() })); p }
fn taller(p: &mut Part) { if let Does::Simple(s) = &mut std::sync::Arc::make_mut(&mut p.steps[0]).does { s.h = Num::from(7.0); } }

#[test]
#[ignore = "measures, and wants the computer for itself"]
fn heavy() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let on = |n: &str| only.is_empty() || only == n;
    // holes of a pattern, by their number: does twice as much take twice as long?
    for n in [10u32, 20, 30] { if on("holes") {
        let mut p = plate(320.0, 320.0);
        let top = p.add(Does::Plane(Plane { d: 6.0.into(), ..Default::default() }));
        let h = p.add(Does::Hole(Hole { on: On::Plane(top), fit: Fit::Plain, d: 5.0.into(), spots: vec![Spot { x: (-150.0).into(), y: (-150.0).into(), ..Default::default() }], ..Default::default() }));
        p.add(Does::Pattern(Pattern { what: vec![h], how: Array::Grid(Grid { n: f64::from(n).into(), gap: 10.0.into(), m: f64::from(n).into(), gap2: 10.0.into(), ..Default::default() }), ..Default::default() }));
        show(&format!("{} holes", n * n), p, taller);
    } }
    // 200 steps, one on the other
    if on("steps") {
        let mut p = plate(300.0, 200.0);
        for i in 0..200 { p.add(Does::Simple(Simple { x: (f64::from(i % 20) * 14.0 - 133.0).into(), y: (f64::from(i / 20) * 18.0 - 81.0).into(), w: 8.0.into(), l: 8.0.into(), h: (8.0 + f64::from(i % 5)).into(), ..Default::default() })); }
        show("steps", p, taller);
    }
    // a staircase of so many lines that all hang on each other, and one corner of it pulled
    for n in std::env::var("LINES").ok().and_then(|n| n.parse().ok()).map_or(vec![50u32, 200, 400], |n| vec![n]) { if on("sketch") {
        use app_doc::app_sketch::{ConKind as K, Point2, Span, Sketch as Paper};
        let name = format!("{n} lines");
        let mut k = Paper::new();
        let at = |i: u32| Point2::new(f64::from(i.div_ceil(2)) * 2.0 - f64::from(n) / 2.0, f64::from(i / 2) * 1.5 - f64::from(n) / 3.0);
        let mut p = k.add_point(at(0)).unwrap();
        for i in 0..n {
            let q = k.add_point(at(i + 1)).unwrap();
            let l = k.line(p, q).unwrap();
            k.tie(if i % 2 == 0 { K::Level(Span::Line(l)) } else { K::Upright(Span::Line(l)) }).unwrap();
            p = q;
        }
        let mut d = Desk::empty("heavy-sketch");
        let id = d.s.f.app.edit(|q| Ok(q.add(Does::Sketch(Sketch { draw: Drawing(k), ..Default::default() })))).unwrap();
        d.s.rest().unwrap();
        let t = Instant::now(); d.s.f.app.open_sketch(id); d.s.rest().unwrap(); println!("{name:>10}  {:<22} {:7.1} ms", "opened", ms(t));
        assert_eq!(d.app().session().unwrap().sk.entities().len(), n as usize);
        d.go("key F; key Esc; wait 500");
        let f = d.app().flat().unwrap();
        let c = f.px(at(n / 2));
        d.s.f.moved(c); d.s.f.down(0);
        let mut l: Vec<f64> = (0..30).map(|i| { let t = Instant::now(); d.s.f.moved(app_ui::geom::pt(c.x + i as f32 * 2.0, c.y + i as f32)); let _ = d.s.f.tick(); d.s.f.view(); ms(t) }).collect();
        let t = Instant::now(); d.s.f.release(0); let _ = d.s.f.tick(); d.s.f.view(); println!("{name:>10}  {:<22} {:7.1} ms", "the hand opens", ms(t));
        l.sort_by(f64::total_cmp);
        println!("{name:>10}  {:<22} usual {:7.2} ms, worst {:7.2} ms", "corner pulled", l[15], l[29]);
        let t = Instant::now(); d.s.rest().unwrap(); println!("{name:>10}  {:<22} {:7.1} ms", "let go", ms(t));
        assert!((d.app().flat().unwrap().px(at(n / 2)).x - c.x).abs() < 1.0);
        let t = Instant::now(); d.go("key Enter"); println!("{name:>10}  {:<22} {:7.1} ms, {}", "left", ms(t), d.told());
    } }
    // 300 bodies beside each other
    if on("bodies") {
        let mut p = plate(8.0, 8.0);
        let b = app_doc::Body { step: p.steps[0].id, piece: 0 };
        p.add(Does::Pattern(Pattern { bodies: vec![b], how: Array::Grid(Grid { n: 20.0.into(), gap: 12.0.into(), m: 15.0.into(), gap2: 12.0.into(), ..Default::default() }), ..Default::default() }));
        show("bodies", p, taller);
    }
    // an assembly with 200 screws, and before that with 200 empty holes that are offered
    if on("screws") {
        let at: Vec<(f64, f64)> = (0..200).map(|i| (f64::from(i % 20) * 2.9 - 27.5, f64::from(i / 20) * 3.8 - 17.0)).collect();
        let h = |fit| crate::walk_fasten::hole(fit, "M1.6", Head::None, &at);
        let mut d = Desk::pile("heavy-screws", &[(8.0, vec![h(Fit::Thread)]), (3.0, vec![h(Fit::Clear)])]);
        let t = Instant::now(); d.go("key F; wait 1500"); println!("{:>10}  {:<22} {:7.1} ms", "screws", "holes found", ms(t));
        let mut l: Vec<f64> = (0..30).map(|i| { let t = Instant::now(); d.s.f.moved(app_ui::geom::pt(700.0 + i as f32 * 9.0, 420.0)); d.s.f.app.dirty = true; let _ = d.s.f.tick(); d.s.f.view(); ms(t) }).collect();
        l.sort_by(f64::total_cmp);
        println!("{:>10}  {:<22} usual {:7.2} ms, worst {:7.2} ms", "screws", "with the holes offered", l[15], l[29]);
        let t = Instant::now(); d.go("click Fill 200 holes; wait 3000"); println!("{:>10}  {:<22} {:7.1} ms", "screws", "all put in", ms(t));
        hands(&mut d, "screws");
    }
}

/// What every tool makes, built and drawn anew: the slowest ones first.
#[test]
#[ignore = "measures, and wants the computer for itself"]
fn each_tool() {
    let only = std::env::var("ONLY").ok();
    let mut l = vec![];
    for (name, open) in crate::walk_cards::CARDS.iter().filter(|c| only.as_ref().is_none_or(|o| c.0 == o)) {
        let Ok(p) = std::panic::catch_unwind(|| { let mut d = Desk::new("heavy-tool"); open(&mut d); d.go("key Enter"); d.app().work().map(|w| w.part.clone()) }) else { continue };
        let Some(p) = p else { continue };
        // for a profiler
        for _ in 0..std::env::var("AGAIN").ok().and_then(|n| n.parse().ok()).unwrap_or(0) { app_engine::Engine::default().build(&p, &app_engine::Order::default()); }
        let e = app_engine::Engine::default();
        let t = Instant::now();
        let Some(b) = e.build(&p, &app_engine::Order::default()) else { continue };
        let made = ms(t);
        for (i, b) in b.bodies.iter().enumerate() {
            let t = Instant::now();
            let Ok(s) = e.seen(b, app_engine::shown::fine_for(50.0)) else { println!("{name}: body {i} cannot be drawn"); continue };
            l.push((made, ms(t), s.mesh.tri.len(), s.faces.len(), *name));
        }
    }
    l.sort_by(|a, b| (b.0 + b.1).total_cmp(&(a.0 + a.1)));
    for (made, drawn, n, faces, name) in l { println!("{name:<24} made {made:7.1} ms, drawn {drawn:7.1} ms, {n:>7} triangles, {faces:>4} faces"); }
}
