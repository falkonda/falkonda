//! One part in many sizes: every size is what its numbers say, and many of them cost little more than one.
use app_doc::sizes::csv;
use app_doc::steps::*;
use app_doc::{At, Key, Param, Part};
use app_engine::family::family;
use app_engine::{Built, Engine, Is, Order, pick_edge};
use app_sketch::{Ask, ConKind, Sketch as Paper};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::Cancel;
use std::f64::consts::PI;
use std::time::Instant;

fn volume(b: &Built) -> f64 { b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum() }
/// The same without the shapes, as another thread gives it back.
fn told(p: &Part, b: &Built) -> (f64, Option<(String, String)>) { (if b.bodies.is_empty() { 0.0 } else { volume(b) }, b.trouble(p).map(|t| (t.0.into(), t.1.into()))) }

/// A plate drawn with named sizes, with a hole, a boss that only some sizes have, rounded corners, and a hole in the boss.
fn plate() -> (Part, [u32; 3]) {
    let mut p = Part::new("Plate");
    p.params.push(Param { id: "thick".into(), v: "8".into(), note: String::new() });
    p.params.push(Param { id: "corner".into(), v: "4".into(), note: String::new() });
    let mut k = Paper::new();
    let r = k.rect_around([0.0, 0.0], [40.0, 25.0]).unwrap();
    k.tie(Ask::from(ConKind::Len(r.ents[0])).name("wide")).unwrap();
    k.tie(Ask::from(ConKind::Len(r.ents[1])).name("deep")).unwrap();
    let c = k.circle([0.0, 0.0], 5.0).unwrap();
    k.tie(Ask::from(ConKind::Dia(c)).name("bore")).unwrap();
    let s = p.add(Does::Sketch(Sketch { on: On::Top, draw: Drawing(k), ..Default::default() }));
    let e = p.add(Does::Extrude(Extrude { of: s, h: "thick".into(), ..Default::default() }));
    let b = Engine::default().build(&p, &Order::default()).unwrap();
    let all = (0..b.bodies[0].body.edges().unwrap().len()).filter_map(|i| pick_edge(&b.bodies[0], i)).filter(|q| if let Pick::Edge(e) = q { e.near[2] > 1.0 && e.near[2] < 7.0 && e.near[0].abs() > 30.0 } else { false }).collect::<Vec<_>>();
    assert_eq!(all.len(), 4);
    let r = p.add(Does::Round(Round { at: all, r: "corner".into(), ..Default::default() }));
    let boss = p.add(Does::Simple(Simple { x: 0.0.into(), y: "deep / 2 - 8".into(), w: 10.0.into(), l: 6.0.into(), h: "thick + 5".into(), ..Default::default() }));
    p.step_mut(boss).unwrap().name = "Boss".into();
    (p, [e, r, boss])
}
fn by_hand(w: f64, d: f64, bore: f64, t: f64, r: f64, boss: bool) -> f64 { (w * d - PI * bore * bore / 4.0 - (4.0 - PI) * r * r) * t + if boss { 10.0 * 6.0 * 5.0 } else { 0.0 } }

const TEN: [(f64, f64, f64, f64, bool); 10] = [(60.0, 40.0, 6.0, 5.0, true), (80.0, 50.0, 10.0, 8.0, true), (80.0, 50.0, 10.0, 8.0, false), (100.0, 50.0, 12.0, 8.0, true), (120.0, 60.0, 16.0, 10.0, false), (140.5, 60.0, 16.0, 10.0, true), (160.0, 80.0, 20.0, 12.0, false), (200.0, 100.0, 25.0, 12.0, true), (250.0, 100.0, 25.0, 15.0, false), (300.0, 120.0, 30.25, 20.0, true)];
fn table(l: &[(f64, f64, f64, f64, bool)]) -> String { let mut r = vec![["Name", "wide", "deep", "bore", "thick", "Boss"].map(String::from).to_vec()]; r.extend(l.iter().enumerate().map(|(i, q)| vec![format!("P{i}"), q.0.to_string(), q.1.to_string(), q.2.to_string(), q.3.to_string(), if q.4 { "yes" } else { "no" }.into()])); csv(&r) }
fn rows(p: &Part) -> Vec<Part> { (0..p.variants.len()).filter_map(|i| p.row(i)).collect() }

#[test]
fn ten_sizes_come_to_what_they_are_by_hand() {
    let (mut p, [_, round, _]) = plate();
    p.take_sizes(&table(&TEN)).unwrap();
    let engine = Engine::default();
    let all = rows(&p);
    let l = family(&engine, &all, &Cancel::default(), |i, b| { assert!(b.trouble(&all[i]).is_none(), "{i}: {:?}", b.trouble(&all[i])); volume(&b) });
    for (q, v) in TEN.iter().zip(&l) { let (v, h) = (v.unwrap(), by_hand(q.0, q.1, q.2, q.3, 4.0, q.4)); println!("{q:?}: {v:.4} by hand {h:.4}"); assert!((v - h).abs() < 1e-6 * h, "{q:?}: {v} by hand {h}"); }
    // a step that is changed is another one in all of them
    p.set_text(&At::Step(round, Key::new("r")), "6").unwrap();
    let l = family(&engine, &rows(&p), &Cancel::default(), |_, b| volume(&b));
    for (q, v) in TEN.iter().zip(&l) { let h = by_hand(q.0, q.1, q.2, q.3, 6.0, q.4); assert!((v.unwrap() - h).abs() < 1e-6 * h, "{q:?}: {v:?} by hand {h}"); }
}

#[test]
fn a_size_that_gives_nothing_says_why() {
    let (mut p, [pull, round, boss]) = plate();
    p.take_sizes("n\twide\tthick\nfine\t80\t8\nflat\t80\t0\nsmall\t7\t8\nsum\t80\tmissing\n").unwrap_err();
    p.take_sizes("n\twide\tthick\tbore\tcorner\nfine\t80\t8\t10\t4\nflat\t80\t0\t10\t4\nround\t80\t8\t10\t70\nempty\t80\t8\t10\t4\nno plate\t80\t8\t10\t4\nnarrow\t7\t8\t2\t4").unwrap();
    for s in [pull, boss] { p.switch_in(3, s, true); }
    p.switch_in(4, pull, true);
    let all = rows(&p);
    let l = family(&Engine::default(), &all, &Cancel::default(), |i, b| { let t = told(&all[i], &b); (t.0, t.1, b.left_out(round), b.failed()) });
    let l: Vec<_> = l.into_iter().map(Option::unwrap).collect();
    println!("{l:?}");
    assert!(l[0].1.is_none() && l[0].3 == 0);
    assert!(l[1].1.as_ref().unwrap().1.contains("no height"));
    assert!(l[2].1.as_ref().is_some_and(|b| b.0 == p.step(round).unwrap().name), "corners without room");
    println!("{:?}", l[2].1);
    assert_eq!(l[3].1.as_ref().unwrap(), &("No solid".to_string(), format!("nothing is left without {} and Boss", p.step(pull).unwrap().name)));
    // the corners go with the plate they are on, and that is no mistake
    assert_eq!((l[4].1.as_ref(), l[4].2, l[4].3), (None, Some(pull), 0));
    assert!((l[4].0 - 10.0 * 6.0 * 13.0).abs() < 1e-6);
    // rounds wider than half the plate meet in a point, and the tip beyond it is not there
    let (r, h) = (4f64, 0.5f64);
    let tip = r * h - (h * (r * r - h * h).sqrt() + r * r * (h / r).asin()) / 2.0;
    let over = by_hand(7.0, 50.0, 2.0, 8.0, r, false) + 4.0 * 8.0 * tip + 10.0 * 6.0 * 13.0 - 7.0 * 6.0 * 8.0;
    assert!(l[5].1.is_none() && (l[5].0 - over).abs() < 1e-6 * over, "{:?}", l[5]);
}

#[test]
fn stopped_is_stopped() {
    let (mut p, _) = plate();
    p.take_sizes(&table(&TEN)).unwrap();
    let c = Cancel::default();
    c.cancel();
    assert!(family(&Engine::default(), &rows(&p), &c, |_, b| volume(&b)).iter().all(Option::is_none));
    assert!(family(&Engine::default(), &[], &Cancel::default(), |_, b| volume(&b)).is_empty());
}

/// How long thirty sizes take, and thirty single parts one after another, each with nothing kept from before. Not a test, because it is about
/// the computer too: `cargo test --release -p app-engine --test family -- --ignored --nocapture`.
#[test]
#[ignore = "measures"]
fn thirty_sizes_against_thirty_parts() {
    let one = |p: &Part| { let t = Instant::now(); let b = Engine::default().build(p, &Order::default()).unwrap(); assert!(b.steps.iter().all(|s| matches!(s.is, Is::Fine | Is::Off | Is::Waits(_)))); std::hint::black_box(volume(&b)); t.elapsed().as_secs_f64() * 1e3 };
    let run = |name: &str, p: &Part| {
        let all = rows(p);
        for _ in 0..3 { one(&all[0]); }
        let mut best = (f64::MAX, f64::MAX);
        for _ in 0..3 {
            let single: f64 = all.iter().map(one).sum();
            let t = Instant::now();
            assert!(family(&Engine::default(), &all, &Cancel::default(), |_, b| volume(&b)).iter().all(Option::is_some));
            best = (best.0.min(single), best.1.min(t.elapsed().as_secs_f64() * 1e3));
        }
        println!("{name}: 30 single parts {:.0} ms, the family {:.0} ms, 1/{:.1}", best.0, best.1, best.0 / best.1);
    };
    // the sample of the program, with pockets, seats and rounds
    let link = app_doc::Project::read(include_str!("../../app-doc/assets/upper-link.cad")).unwrap();
    let mut c = link.items[0].part().unwrap().clone();
    c.take_sizes(&format!("n\treach\n{}", (0..30).map(|i| format!("R{i}\t{}\n", 130 + i * 2)).collect::<String>())).unwrap();
    while c.variants.len() > 30 { c.remove_variant(0); }
    run("the link of a robot, another length each", &c);
    let (p, [_, _, boss]) = plate();
    // every number another one in every size: nothing can be shared
    let l: Vec<_> = (0..30).map(|i| { let f = 1.0 + f64::from(i) * 0.1; (80.0 * f, 50.0 * f, 10.0 * f, 8.0 * f, i % 2 == 0) }).collect();
    let mut a = p.clone();
    a.take_sizes(&table(&l)).unwrap();
    run("every number differs", &a);
    // usual: the last steps differ, as the height of a boss or the size of a hole
    let mut b = p.clone();
    b.params.push(Param { id: "high".into(), v: "20".into(), note: String::new() });
    b.set_text(&At::Step(boss, Key::new("h")), "high").unwrap();
    b.take_sizes(&format!("n\thigh\n{}", (0..30).map(|i| format!("H{i}\t{}\n", 15 + i)).collect::<String>())).unwrap();
    run("only the boss differs", &b);
}
