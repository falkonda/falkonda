//! Whole prints of shapes whose numbers can be worked out by hand.
use crate::skin::tests::Build;
use crate::*;

fn run(b: &Build, o: &Settings) -> Print { slice(b.shape(), None, o, &Watch::default()).unwrap() }
fn plain() -> Settings { Settings { support: false, foot: 0.0, first: 0.2, ..Settings::default() } }

#[test]
fn a_solid_block_takes_its_own_volume() {
    let b = Build::default().block([0.0; 3], [30.0, 20.0, 10.0]);
    let p = run(&b, &Settings { infill: 1.0, ..plain() });
    assert_eq!((p.layers.len(), p.notes.len()), (50, 0));
    assert!((p.solid - 6000.0).abs() < 1e-6 && (p.touch - 600.0).abs() < 1e-6);
    assert!((p.vol / 6000.0 - 1.0).abs() < 0.03, "{}", p.vol);
    assert!((p.height() - 10.0).abs() < 1e-9);
    // 18 % inside, without a floor and a roof, is walls plus 18 % of the rest
    let q = run(&b, &Settings { top: 0, bottom: 0, ..plain() });
    let inside = (30.0 - 2.0 * 1.3) * (20.0 - 2.0 * 1.3);
    let want = (600.0 - inside + 0.18 * inside) * 10.0;
    assert!((q.vol / want - 1.0).abs() < 0.04, "{} {want}", q.vol);
    // the strands that join the lines along the wall come on top
    for (k, more) in [(Pattern::Lines, 0.05), (Pattern::Triangles, 0.13)] { let r = run(&b, &Settings { top: 0, bottom: 0, pattern: k, ..plain() }); assert!((r.vol / want - 1.0).abs() < more, "{k:?} {} {want}", r.vol); }
}
#[test]
fn floors_and_roofs_are_closed() {
    let p = run(&Build::default().block([0.0; 3], [30.0, 20.0, 10.0]), &plain());
    let solid = |i: usize| p.layers[i].steps.iter().any(|s| s.run.kind == Kind::Solid);
    let loose = |i: usize| p.layers[i].steps.iter().any(|s| s.run.kind == Kind::Infill);
    let n = p.layers.len();
    assert!((0..4).all(|i| solid(i) && !loose(i)) && (4..n - 5).all(|i| !solid(i) && loose(i)) && (n - 5..n).all(|i| solid(i) && !loose(i)));
    // a step half way up gets a roof of five layers on its lower half
    let p = run(&Build::default().block([0.0; 3], [30.0, 20.0, 5.0]).block([0.0, 0.0, 5.0], [12.0, 20.0, 10.0]), &plain());
    let solid = |i: usize| p.layers[i].steps.iter().any(|s| s.run.kind == Kind::Solid);
    assert!(!solid(19) && (20..25).all(solid) && !solid(25));
}
#[test]
fn a_table_is_held_up() {
    let b = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-15.0, -15.0, 20.0], [25.0, 25.0, 24.0]);
    let p = run(&b, &Settings { support: true, prop: Prop::Pillars, ..plain() });
    let held = p.sum(Kind::Support);
    // 1500 mm² hang 20 mm high, filled by a fifth
    assert!(held.vol > 1500.0 * 20.0 * 0.12 && held.vol < 1500.0 * 20.0 * 0.32, "{}", held.vol);
    assert!(!p.notes.iter().any(|n| matches!(n, Note::Hangs { .. })), "{:?}", p.notes);
    // one layer stays empty between the support and the table, and the support stays 0.2 mm away (its lines half a strand more) from the leg
    let has = |i: usize| p.layers[i].steps.iter().any(|s| s.run.kind == Kind::Support);
    assert!(has(0) && has(98) && !has(99) && !has(100));
    let c = 128.0f32;
    for l in &p.layers { for s in l.steps.iter().filter(|s| s.run.kind == Kind::Support) { for q in &s.run.p { let d = ((q[0] - c).abs() - 5.0).max(0.0).hypot(((q[1] - c).abs() - 5.0).max(0.0)); assert!(d > 0.41, "{d}"); } } }
    let q = run(&b, &plain());
    assert!(q.sum(Kind::Support).vol == 0.0 && q.notes.iter().any(|n| matches!(n, Note::Hangs { by, .. } if *by > 5.0)), "{:?}", q.notes);
}
/// The support of a higher one goes on beside a lower one that is held just as well.
#[test]
fn tables_of_two_heights_are_held_up() {
    let b = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-10.0, -10.0, 10.0], [20.0, 20.0, 14.0]).block([40.0, 0.0, 0.0], [50.0, 10.0, 20.0]).block([30.0, -10.0, 16.0], [60.0, 20.0, 20.0]);
    for prop in [Prop::Pillars, Prop::Trees] { let p = run(&b, &Settings { support: true, prop, ..plain() }); assert!(!p.notes.iter().any(|n| matches!(n, Note::Hangs { .. })), "{prop:?} {:?}", p.notes); }
}
/// Long thin walls are quick. And what fits no printer is known without trying its sides.
#[test]
fn a_very_long_wall_is_quick() {
    let wall = |long: f64| Build::default().block([0.0; 3], [long, 1.2, 1.0]);
    // 0.12 s, and 0.97 s as long as the points were put in one by one; the best of three, as others may use the computer too
    let t = (0..3).map(|_| { let t = std::time::Instant::now(); run(&wall(2500.0), &plain()); t.elapsed().as_secs_f64() }).fold(f64::MAX, f64::min);
    assert!(t < 0.6, "{t:.2} s");
    assert!(crate::giant(wall(1500.0).shape(), &plain()) && !crate::giant(wall(300.0).shape(), &plain()));
}
#[test]
fn a_gate_is_bridged() {
    let gate = |wide: f64| Build::default().block([0.0; 3], [8.0, 10.0, 10.0]).block([8.0 + wide, 0.0, 0.0], [16.0 + wide, 10.0, 10.0]).block([0.0, 0.0, 10.0], [16.0 + wide, 10.0, 14.0]);
    let p = run(&gate(10.0), &Settings { support: true, ..plain() });
    assert!(p.sum(Kind::Support).vol == 0.0 && p.layers[50].steps.iter().any(|s| s.run.bridge) && !p.layers[51].steps.iter().any(|s| s.run.bridge));
    let len = p.notes.iter().find_map(|n| if let Note::Bridge { len, .. } = n { Some(*len) } else { None });
    assert!(len.is_some_and(|l| (l - 10.0).abs() < 0.1), "{:?}", p.notes);
    // the strands run across the gap, not along it
    for s in p.layers[50].steps.iter().filter(|s| s.run.bridge) { let long = s.run.p.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max); assert!(long > 10.0); }
    let p = run(&gate(20.0), &Settings { support: true, ..plain() });
    assert!(p.sum(Kind::Support).vol > 0.0);
}
#[test]
fn small_layers_are_slowed_down() {
    let p = run(&Build::default().block([0.0; 3], [5.0, 5.0, 10.0]), &plain());
    assert!(p.layers[1..].iter().all(|l| l.slow > 1.0 && l.time > 5.9 && l.time < 6.4), "{:?}", p.layers.iter().map(|l| (l.slow, l.time)).collect::<Vec<_>>());
    assert!((p.layers.iter().map(|l| l.time).sum::<f64>() - p.time).abs() < 1e-6);
    assert!(p.notes.iter().any(|n| matches!(n, Note::Loose { .. })));
}
#[test]
fn holes_are_made_wider() {
    let b = Build::default().drilled([0.0; 3], [30.0, 30.0, 6.0], [15.0, 15.0], 4.0, 96);
    let hole = |o: &Settings| { let p = run(&b, o); let c = 128.0f32; let r = p.layers[10].steps.iter().filter(|s| s.run.kind == Kind::Outer).map(|s| s.run.clone()).min_by(|a, b| a.len.total_cmp(&b.len)).unwrap(); r.p.iter().map(|q| (q[0] - c).hypot(q[1] - c)).fold(0.0, f32::max) as f64 };
    // the middle of the strand runs half a strand outside of the hole
    assert!((hole(&plain()) - 4.225).abs() < 0.01, "{}", hole(&plain()));
    assert!((hole(&Settings { hole: 0.2, ..plain() }) - 4.325).abs() < 0.01);
}
#[test]
fn what_does_not_fit_is_said() {
    let o = plain();
    let long = run(&Build::default().block([0.0; 3], [300.0, 10.0, 5.0]), &o);
    assert!(matches!(long.notes[0], Note::TooLong { turn: Some(a), .. } if a > 30 && a < 60), "{:?}", long.notes);
    assert!(matches!(run(&Build::default().block([0.0; 3], [400.0, 10.0, 5.0]), &o).notes[0], Note::TooLong { turn: None, .. }));
    assert!(run(&Build::default().block([0.0; 3], [100.0, 100.0, 300.0]), &Settings { layer: 0.6, ..plain() }).notes.contains(&Note::TooTall));
    assert_eq!(slice(Shape { points: &[], tri: &[] }, None, &o, &Watch::default()).unwrap().notes, [Note::Empty]);
    let mut m = AS_DRAWN;
    m[3] = -3.0;
    assert_eq!(slice(Build::default().block([0.0; 3], [30.0, 30.0, 5.0]).shape(), Some(&m), &o, &Watch::default()).unwrap().notes, [Note::OverTheEdge]);
    let w = Watch::default();
    w.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(slice(Build::default().block([0.0; 3], [30.0, 30.0, 5.0]).shape(), None, &o, &w).is_none());
}
#[test]
fn every_strand_lies_in_the_part_or_is_support() {
    // a ball on a plate with a hole: everything leans, closes and opens
    let ball: Vec<[f64; 2]> = (0..=40).map(|i| { let a = (i as f64 / 40.0 - 0.5) * std::f64::consts::PI; [(9.0 * a.cos()).max(1e-4), 16.0 + 9.0 * a.sin()] }).collect();
    let b = Build::default().drilled([-20.0, -20.0, 0.0], [20.0, 20.0, 8.0], [10.0, 10.0], 5.0, 64).turned([-8.0, -8.0], &ball, 80);
    let p = run(&b, &Settings { support: true, ..plain() });
    let c = 128.0;
    for l in &p.layers {
        let z = l.z - l.h / 2.0;
        let r = (81.0 - (z - 16.0).powi(2)).max(0.0).sqrt();
        for s in &l.steps { if s.run.kind == Kind::Support { continue; } for q in &s.run.p {
            let (x, y) = (q[0] as f64 - c, q[1] as f64 - c);
            let plate = z < 8.0 && x.abs() < 19.8 && y.abs() < 19.8 && (x - 10.0).hypot(y - 10.0) > 5.15;
            assert!(plate || (x + 8.0).hypot(y + 8.0) < r, "{:?} at {x} {y} {z}", s.run.kind);
        } }
    }
    assert!((p.vol / p.solid) < 1.0 && p.vol / p.solid > 0.35, "{}", p.vol / p.solid);
}
#[test]
fn the_text_for_the_printer_says_the_same() {
    // a part with everything: a thin wall, a hole, a roof that hangs, a small tower
    let b = Build::default().drilled([0.0; 3], [40.0, 30.0, 6.0], [15.0, 15.0], 4.0, 64).block([30.0, 5.0, 6.0], [30.9, 25.0, 16.0]).block([2.0, 2.0, 6.0], [6.0, 6.0, 20.0]).block([2.0, 2.0, 20.0], [14.0, 6.0, 22.0]);
    for (m, f) in [("mk4s", "petg"), ("mini", "pla"), ("v3se", "tpu"), ("k1max", "asa"), ("sv08", "cf"), ("p1s", "pla")] {
        let (m, f) = (printer(m), filament(f));
        let o = Settings { support: true, brim: 3.0, ..Settings::default() }.on(m, f);
        let p = run(&b, &o);
        let text = gcode(&p, m, f, "A part", "the test");
        let r = back::read(&text, o.accel, o.corner, true);
        assert!(r.kinds.iter().any(|k| k == "Skirt/Brim") && r.kinds.iter().any(|k| k == "Support material") && r.kinds.iter().any(|k| k == "Bridge infill") == p.layers.iter().any(|l| l.steps.iter().any(|s| s.run.bridge)));
        let start = r.by["Custom"];
        assert!(((r.vol - start[1]) / p.vol - 1.0).abs() < 0.002, "{}: {} {}", m.id, r.vol - start[1], p.vol);
        assert_eq!((r.layers, r.pulls), (p.layers.len(), p.pulls + 1));
        assert!((r.time / (p.time + start[2]) - 1.0).abs() < 0.03, "{}: {:.0} s read, {:.0} s counted", m.id, r.time, p.time);
        for k in [(Kind::Outer, "External perimeter"), (Kind::Support, "Support material"), (Kind::Infill, "Internal infill")] { let (a, b) = (p.sum(k.0), r.by[k.1]); assert!((b[0] / a.len - 1.0).abs() < 0.002 && (b[1] / a.vol - 1.0).abs() < 0.002 && (b[2] / a.time - 1.0).abs() < 0.05, "{}: {a:?} {b:?}", k.1); }
        // it stays on the plate, starts warm and ends cold
        assert!(r.box_[0] > 0.0 && r.box_[1] > 0.0 && r.box_[2] < o.plate[0] && r.box_[3] < o.plate[1]);
        let first = text.find(";LAYER_CHANGE").unwrap();
        assert!(text[..first].contains(&format!("{}", f.nozzle)) && text[..first].contains(&format!("{}", f.bed)));
        let last = &text[text.rfind(";TYPE:Custom").unwrap()..];
        assert!(last.contains("M104 S0") && last.contains("M140 S0") || last.contains("END_PRINT"));
        // no strand is laid in the air: under each there is one of the layer below, or the plate
        for s in &r.strands { assert!(s.cut > 0.02 && s.cut < 0.25, "{s:?}"); }
    }
}
#[test]
fn a_print_without_room_beside_it_has_no_line_to_start_with() {
    let m = printer("mini");
    let o = Settings { infill: 0.0, support: false, walls: 1, layer: 0.6, first: 0.4, width: 0.7, ..Settings::default() }.on(m, filament("pla"));
    let p = run(&Build::default().block([0.0; 3], [179.0, 179.0, 2.0]), &o);
    let t = gcode(&p, m, filament("pla"), "Full\nplate", "x");
    assert!(!t.lines().any(|l| l.starts_with('G') && (l.contains("NaN") || l.contains("inf"))) && t.starts_with("; Full plate"));
    assert_eq!(back::read(&t, 1000.0, Corner::Jump(8.0), false).by.get("Custom"), None);
}
#[test]
fn a_thin_wall_is_told_and_a_sliver_is_not() {
    let p = run(&Build::default().block([0.0; 3], [30.0, 0.6, 10.0]).block([0.0; 3], [30.0, 20.0, 2.0]), &plain());
    assert!(p.notes.iter().any(|n| matches!(n, Note::Thin { t, lost: false, .. } if (*t - 0.6).abs() < 0.02)), "{:?}", p.notes);
    let p = run(&Build::default().block([0.0; 3], [30.0, 0.2, 10.0]).block([0.0; 3], [30.0, 20.0, 2.0]), &plain());
    assert!(p.notes.iter().any(|n| matches!(n, Note::Thin { lost: true, .. })), "{:?}", p.notes);
    let p = run(&Build::default().block([0.0; 3], [30.0, 0.6, 2.2]).block([0.0; 3], [30.0, 20.0, 2.0]), &plain());
    assert!(!p.notes.iter().any(|n| matches!(n, Note::Thin { .. })), "{:?}", p.notes);
}

/// A post of 10 × 10 on its small end, 60 high.
fn post() -> Build { Build::default().block([0.0; 3], [10.0, 10.0, 60.0]) }
#[test]
fn the_best_side_of_plain_shapes() {
    let w = Watch::default();
    let o = Settings { infill: 0.18, support: true, ..Settings::default() };
    let all = |b: &Build| { let mut l: Vec<Side> = turns(b.shape()).iter().map(|t| weigh(b.shape(), t, &o, 0.7, &w).unwrap()).collect(); rank(&mut l); assert!(l[0].is(&guess(b.shape(), &o, 0.7)), "{:?}", l[0]); l };
    // a post is laid down: its layers run along it
    let b = post();
    let l = all(&b);
    assert!((l[0].high - 10.0).abs() < 1e-3 && l[0].strong > 0.99 && l[0].name == "On its side", "{:?}", l[0]);
    let up = l.iter().find(|s| s.is(&AS_DRAWN)).unwrap();
    assert!((up.high - 60.0).abs() < 1e-3 && (up.strong - 0.7).abs() < 0.01 && up.weak == "along its length", "{up:?}");
    assert!(why(&l).contains("strongest along the part"), "{:?}", why(&l));
    // the long side lies along the plate
    let p = slice(b.shape(), Some(&laid(b.shape(), &l[0].turn, 0.0, &o)), &o, &w).unwrap();
    assert!((p.hi[0] - p.lo[0] - 60.0).abs() < 1e-3 && (p.lo[0] + p.hi[0] - o.plate[0]).abs() < 1e-6 && p.lo[2].abs() < 1e-6);
    // four of the six are the same
    assert_eq!(few(&l, 3, &AS_DRAWN).len(), 2);
    // a table stands on its head, and that needs no support
    let t = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-15.0, -15.0, 20.0], [25.0, 25.0, 24.0]);
    let l = all(&t);
    assert!(l[0].turn[10] < -0.999 && l[0].support == 0.0 && l[0].name == "Upside down", "{:?}", l[0]);
    assert!(why(&l).starts_with("Needs no support"), "{:?}", why(&l));
    // a plate stays as it is drawn, though its other side is as good
    let l = all(&Build::default().block([0.0; 3], [60.0, 40.0, 5.0]));
    assert!(l[0].is(&AS_DRAWN) && l[0].name == "Flat on its back" && l[0].weak == "through its thickness", "{:?}", l[0]);
}
#[test]
fn a_wedge_finds_its_slope() {
    // a prism whose largest face leans: nothing sticks out of it, so it can lie on it
    let mut b = Build::default();
    let (p, q) = ([[0.0, 0.0], [40.0, 0.0], [0.0, 30.0]], 25.0);
    b.p = p.iter().flat_map(|a| [[a[0], 0.0, a[1]], [a[0], q, a[1]]]).map(|v| v.map(|v: f64| v as f32)).collect();
    b.t = vec![[0, 2, 4], [1, 5, 3], [0, 1, 3], [0, 3, 2], [2, 3, 5], [2, 5, 4], [4, 5, 1], [4, 1, 0]];
    assert!(Skin::new(b.shape(), None, [200.0; 3]).vol > 0.0);
    let l = turns(b.shape());
    let t = l.iter().find(|t| (t[10] + 0.8).abs() < 1e-3 && (t[8] + 0.6).abs() < 1e-3).expect("the slope");
    let m = laid(b.shape(), t, 0.0, &Settings::default());
    let (lo, hi) = around(b.shape(), &m);
    assert!((hi[2] - lo[2] - 24.0).abs() < 1e-3 && lo[2].abs() < 1e-6);
    for t in &l { let (x, y, z) = ([t[0], t[1], t[2]], [t[4], t[5], t[6]], [t[8], t[9], t[10]]); let d = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>(); assert!((d(x, x) - 1.0).abs() < 1e-9 && d(x, y).abs() < 1e-9 && d(y, z).abs() < 1e-9 && (d(z, z) - 1.0).abs() < 1e-9); }
}
#[test]
fn every_fix_repairs_what_it_is_offered_for() {
    let (on, of) = (printer("mk4s"), filament("petg"));
    let go = |b: &Build, o: &Settings, turn: f64| { let s = Settings { plate: on.plate, keep: on.keep, ..o.clone() }; slice(b.shape(), Some(&laid(b.shape(), &AS_DRAWN, turn, &s)), &s, &Watch::default()).unwrap() };
    let see = |b: &Build, o: &Settings, turn: f64| checks(&go(b, o, turn), on, of, &Also { round: false, roomier: roomier(b.shape(), &AS_DRAWN, on, o) });
    let has = |l: &[Check], f: &dyn Fn(&Fix) -> bool| l.iter().find_map(|c| c.fix.filter(|x| f(x)));
    // a thin post falls over; a brim holds it
    let b = Build::default().block([0.0; 3], [4.0, 4.0, 60.0]);
    let l = see(&b, &plain(), 0.0);
    let Some(Fix::Brim(w)) = has(&l, &|f| matches!(f, Fix::Brim(_))) else { panic!("{l:?}") };
    assert!(has(&see(&b, &Settings { brim: w, ..plain() }, 0.0), &|f| matches!(f, Fix::Brim(_))).is_none());
    // too long for the plate, but not across it
    let b = Build::default().block([0.0; 3], [260.0, 10.0, 10.0]);
    let l = see(&b, &plain(), 0.0);
    assert_eq!(l[0].grade, Grade::Bad);
    let Some(Fix::Turn(a)) = has(&l, &|f| matches!(f, Fix::Turn(_))) else { panic!("{l:?}") };
    assert!(see(&b, &plain(), a).iter().all(|c| c.grade != Grade::Bad));
    // too large for this printer altogether: the one that is offered takes it
    let b = Build::default().block([0.0; 3], [240.0, 230.0, 10.0]);
    let l = see(&b, &Settings { infill: 0.05, ..plain() }, 0.0);
    let Some(Fix::Printer(id, a)) = has(&l, &|f| matches!(f, Fix::Printer(..))) else { panic!("{l:?}") };
    let p = printer(id);
    let s = Settings { plate: p.plate, keep: p.keep, infill: 0.05, ..plain() };
    assert!(checks(&slice(b.shape(), Some(&laid(b.shape(), &AS_DRAWN, a, &s)), &s, &Watch::default()).unwrap(), p, of, &Also::default()).iter().all(|c| c.grade != Grade::Bad), "{id} {a}");
    // support, strands, holes
    let b = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-15.0, -15.0, 20.0], [25.0, 25.0, 24.0]);
    assert!(has(&see(&b, &plain(), 0.0), &|f| *f == Fix::Support).is_some() && see(&b, &Settings { support: true, ..plain() }, 0.0).iter().any(|c| c.say == "Every overhang is supported"));
    let b = Build::default().block([0.0; 3], [40.0, 0.7, 10.0]).block([0.0, 0.0, 0.0], [40.0, 20.0, 2.0]);
    let l = see(&b, &plain(), 0.0);
    let Some(Fix::Width(w)) = has(&l, &|f| matches!(f, Fix::Width(_))) else { panic!("{l:?}") };
    assert!((w - 0.35).abs() < 1e-9 && has(&see(&b, &Settings { width: w, ..plain() }, 0.0), &|f| matches!(f, Fix::Width(_))).is_none());
    let b = Build::default().drilled([0.0; 3], [30.0, 30.0, 5.0], [15.0, 15.0], 5.0, 64);
    assert!(has(&see(&b, &plain(), 0.0), &|f| *f == Fix::Holes).is_some() && has(&see(&b, &Settings { hole: on.hole, ..plain() }, 0.0), &|f| *f == Fix::Holes).is_none());
}
#[test]
fn the_picture_is_the_print() {
    let b = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-15.0, -15.0, 20.0], [25.0, 25.0, 24.0]);
    let p = run(&b, &Settings { support: true, prop: Prop::Pillars, brim: 3.0, ..plain() });
    let w = weave(&p, usize::MAX, &Watch::default()).unwrap();
    let n = p.layers.len();
    assert!(w.whole && w.braids.iter().all(|b| b.tri.iter().flatten().all(|i| (*i as usize) < b.v.len()) && b.v.iter().all(|c| c.iter().take(6).all(|v| v.is_finite()))));
    assert!((w.hi[2] as f64 - p.height()).abs() < 0.02 && w.lo[2] >= -1e-4 && (0.0..4.6).contains(&(w.hi[0] as f64 - p.hi[0])));
    // layer after layer it grows, and what is shown never lies above the layer that is shown
    let count = |r: &[Vec<std::ops::Range<u32>>]| r.iter().flatten().map(|r| r.len()).sum::<usize>();
    let high = |r: &[Vec<std::ops::Range<u32>>]| r.iter().zip(&w.braids).flat_map(|(r, b)| r.iter().flat_map(move |r| (r.start / 3..r.end / 3).flat_map(move |t| b.tri[t as usize].map(|i| b.v[i as usize][2])))).fold(0.0, f32::max);
    for i in [0, 1, 40, 99, n - 1] { let r = w.upto(i, None); assert!((high(&r) as f64 - p.layers[i].z).abs() < 0.03, "{i}"); }
    let (l, mut last) = (&p.layers[50], count(&w.upto(49, None)));
    for k in 0..=10 { let t = l.tip(k as f64 / 10.0).unwrap(); let c = count(&w.upto(50, Some(&t))); assert!(k == 0 || c >= last, "{k}"); last = c; }
    assert_eq!(l.tip(1.0).unwrap().at, l.steps[l.steps.len() - 1].run.end().map(f64::from));
    // with little room it is plainer, but it is all there
    let s = weave(&p, w.bytes() / 3, &Watch::default()).unwrap();
    assert!(s.bytes() < w.bytes() && (s.hi[2] - w.hi[2]).abs() < 0.02);
}
#[test]
fn the_corner_for_wiping_stays_free() {
    let (on, of) = (printer("p1s"), filament("petg"));
    let o = Settings { infill: 0.0, top: 1, bottom: 1, ..plain() }.on(on, of);
    let go = |w: f64, d: f64, o: &Settings| { let b = Build::default().block([0.0; 3], [w, d, 1.0]); let p = slice(b.shape(), Some(&laid(b.shape(), &AS_DRAWN, 0.0, o)), o, &Watch::default()).unwrap(); let l = checks(&p, on, of, &Also::default()); (p, l) };
    let free = |p: &Print| p.layers.iter().all(|l| l.steps.iter().all(|s| s.run.p.iter().all(|q| q[0] as f64 >= on.keep[0] || q[1] as f64 >= on.keep[1])));
    // as large as this, the middle of the plate does not do; a little beside it does
    let (p, l) = go(230.0, 230.0, &o);
    assert!(free(&p) && p.hi[0] < on.plate[0] && l.iter().all(|c| c.grade != Grade::Bad), "{l:?}");
    let (p, l) = go(250.0, 250.0, &o);
    assert!(!free(&p) && l[0].grade == Grade::Bad && l[0].say.contains("wipes its nozzle"), "{l:?}");
    // a brim that runs over the edge gets as wide as there is room
    let (_, l) = go(250.0, 20.0, &Settings { brim: 5.0, ..o.clone() });
    assert_eq!((l[0].grade, l[0].fix), (Grade::Bad, Some(Fix::Brim(2.0))), "{l:?}");
}
#[test]
fn no_scraps_of_support_on_the_plate() {
    // a foot that is a little smaller than what stands on it, one that leaves a whole strand in the air, and one much smaller
    let held = |d: f64| run(&Build::default().block([0.0; 3], [20.0, 20.0, 0.6]).block([-d, -d, 0.6], [20.0 + d, 20.0 + d, 5.0]), &Settings { support: true, ..plain() }).sum(Kind::Support).vol;
    assert_eq!(held(0.25), 0.0);
    assert!(held(0.6) > 5.0 && held(1.2) < 60.0, "{} {}", held(0.6), held(1.2));
    assert!(held(10.0) > 50.0, "{}", held(10.0));
    // what leans just as far as it may needs nothing, though the first layer is thicker
    let lean = |r: f64| run(&Build::default().turned([0.0; 2], &[[20.0, 0.0], [r, 4.0], [r, 10.0]], 96), &Settings { support: true, first: 0.28, ..plain() }).sum(Kind::Support).vol;
    assert_eq!(lean(24.0), 0.0);
    assert!(lean(30.0) > 10.0, "{}", lean(30.0));
}
/// Every wall has something below it, also where support ends at a slope, at a hole in a bridge, and above loose filling.
/// The judge itself: a wall across a gap that ends beside a strand that is held touches it there. One that ends further away hangs.
#[test]
fn an_end_beside_a_strand_is_held() {
    let file = |to: f64| {
        let e = |l: f64| l * 0.45 * 0.2 / 2.405;
        let mut s = String::from("M83\n;TYPE:External perimeter\n");
        // two blocks of three layers with 4 mm between them, then a wall from the left one that stops at `to`
        for k in 1..=3 { let z = 0.2 * f64::from(k); s += &format!(";LAYER_CHANGE\n;Z:{z}\n;HEIGHT:0.2\nG1 Z{z}\n;TYPE:External perimeter\n;WIDTH:0.45\n"); for x in [10.0, 9.6, 9.2, 14.0, 14.4, 14.8] { s += &format!("G1 X{x} Y5\nG1 X{x} Y15 E{:.5}\n", e(10.0)); } }
        s += &format!(";LAYER_CHANGE\n;Z:0.8\n;HEIGHT:0.2\nG1 Z0.8\n;TYPE:External perimeter\n;WIDTH:0.45\nG1 X14.3 Y5\nG1 X14.3 Y15 E{:.5}\nG1 X9.2 Y10\nG1 X{to} Y10 E{:.5}\n", e(10.0), e(to - 9.2));
        back::air(&back::read(&s, 5000.0, Corner::Jump(8.0), true))
    };
    let (touches, hangs) = (file(13.8), file(12.5));
    assert!(touches.loose == 0.0 && touches.bridged > 3.0, "{touches:?}");
    assert!(hangs.loose > 2.0 && hangs.spots.len() == 1, "{hangs:?}");
}
#[test]
fn no_wall_hangs_in_the_air() {
    let o = Settings { support: true, ..Settings::default() }.on(printer("mk4s"), filament("petg"));
    let b = || Build::default();
    let shapes = [("a cone upside down", b().turned([0.0; 2], &[[4.0, 0.0], [20.0, 9.0], [20.0, 12.0]], 96)),
        ("a ball", b().turned([0.0; 2], &(0..=32).map(|i| { let a = -1.35 + i as f64 * 2.9 / 32.0; [10.0 * a.cos(), 10.0 + 10.0 * a.sin()] }).collect::<Vec<_>>(), 64)),
        ("a table", b().block([0.0; 3], [10.0, 10.0, 8.0]).block([-15.0, -15.0, 8.0], [25.0, 25.0, 11.0])),
        ("steps that go in", b().block([0.0; 3], [30.0, 30.0, 5.0]).block([6.0, 6.0, 5.0], [24.0, 24.0, 9.0]).block([11.0, 11.0, 9.0], [19.0, 19.0, 14.0]))];
    for (n, s, prop) in shapes.iter().flat_map(|(n, s)| [(n, s, Prop::Pillars), (n, s, Prop::Trees)]) {
        let p = run(s, &Settings { prop, ..o.clone() });
        let a = back::air(&back::read(&gcode(&p, printer("mk4s"), filament("petg"), n, "t"), o.accel, o.corner, true));
        assert!(a.loose < 1.0, "{n}, {prop:?}: {:.1} mm of walls have nothing below, the longest {:.1} at {:?}", a.loose, a.worst, a.at);
    }
}
#[test]
fn trees_carry_a_table() {
    let b = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-15.0, -15.0, 20.0], [25.0, 25.0, 24.0]);
    let go = |prop: Prop| run(&b, &Settings { support: true, prop, ..plain() });
    let (t, p, a) = (go(Prop::Trees), go(Prop::Pillars), go(Prop::Auto));
    assert!(t.trees && a.trees && !p.trees && t.sum(Kind::Support).vol < 0.6 * p.sum(Kind::Support).vol, "{} {}", t.sum(Kind::Support).vol, p.sum(Kind::Support).vol);
    assert_eq!(a.vol, t.vol);
    // they stand beside the leg, 0.2 mm and half a strand away, and one layer stays empty below the table
    let has = |i: usize| t.layers[i].steps.iter().any(|s| s.run.kind == Kind::Support);
    assert!(has(0) && has(98) && !has(99) && !has(100));
    for l in &t.layers { for s in l.steps.iter().filter(|s| s.run.kind == Kind::Support) { for q in &s.run.p { let d = ((q[0] - 128.0).abs() - 5.0).max(0.0).hypot(((q[1] - 128.0).abs() - 5.0).max(0.0)); assert!(d > 0.41, "{d}"); } } }
    // they join: fewer stand on the plate than carry the roof
    let many = |i: usize| t.layers[i].steps.iter().filter(|s| s.run.kind == Kind::Support && s.run.closed).count();
    assert!(many(4) * 3 < many(92), "{} {}", many(4), many(92));
    // and a part without anything hanging gets none
    let q = run(&Build::default().block([0.0; 3], [10.0, 10.0, 20.0]), &Settings { support: true, prop: Prop::Trees, ..plain() });
    assert!(!q.trees && q.sum(Kind::Support).vol == 0.0);
}
#[test]
fn trees_stay_on_the_plate() {
    let (on, of) = (printer("p1s"), filament("petg"));
    let o = Settings { support: true, prop: Prop::Trees, infill: 0.0, top: 1, bottom: 1, brim: 2.0, ..plain() }.on(on, of);
    let b = Build::default().block([0.0; 3], [200.0, 20.0, 12.0]).block([0.0, -14.0, 12.0], [200.0, 34.0, 15.0]);
    let place = laid(b.shape(), &AS_DRAWN, 0.0, &Settings { plate: [256.0, 52.0, 256.0], keep: [0.0; 2], ..o.clone() });
    let p = slice(b.shape(), Some(&place), &o, &Watch::default()).unwrap();
    assert!(p.trees);
    for s in p.layers.iter().flat_map(|l| &l.steps) { for q in &s.run.p { assert!(s.run.kind == Kind::Brim || q[1] > 0.3 && !((q[0] as f64) < on.keep[0] && (q[1] as f64) < on.keep[1] && s.run.kind == Kind::Support && p.lo[0] > on.keep[0]), "{q:?} {:?}", s.run.kind); } }
}
/// A dome on a block: upright at the bottom, almost flat at the top, with a flat step at 5.07 mm.
fn dome() -> Build { Build::default().turned([0.0; 2], &[vec![[14.0, 0.0], [14.0, 5.07], [10.0, 5.07], [10.0, 8.0]], (1..=24).map(|i| { let a = i as f64 / 24.0 * 1.45; [10.0 * a.cos(), 8.0 + 10.0 * a.sin()] }).collect::<Vec<_>>()].concat(), 64) }
#[test]
fn layers_change_their_height() {
    let p = run(&dome(), &Settings { vary: Some([0.08, 0.28]), ..plain() });
    let of = |z: f64| p.layers.iter().find(|l| l.z >= z).unwrap().h;
    // thick where it is upright, thin where it lies almost flat, never a jump, and one ends at the step
    assert!(of(2.0) > 0.27 && of(17.5) < 0.12 && of(13.0) < of(9.0), "{} {} {} {}", of(2.0), of(9.0), of(13.0), of(17.5));
    assert!(p.layers.iter().any(|l| (l.z - 5.07).abs() < 1e-6));
    for l in p.layers.windows(2) { assert!((l[1].z - l[0].z - l[1].h).abs() < 1e-9 && l[1].h >= 0.045 && l[1].h <= 0.281, "{} {}", l[0].h, l[1].h); }
    let plain_ = run(&dome(), &plain());
    assert!((p.vol / plain_.vol - 1.0).abs() < 0.05 && (p.height() - plain_.height()).abs() < 0.15, "{} {}", p.vol, plain_.vol);
    // a part of the height with layers of its own
    let q = run(&dome(), &Settings { bands: vec![Band { from: 2.0, to: 4.0, layer: 0.1 }], ..plain() });
    assert!(q.layers.iter().all(|l| (l.h - if l.z > 2.05 && l.z < 4.05 { 0.1 } else { 0.2 }).abs() < 0.06), "{:?}", q.layers.iter().map(|l| (l.z, l.h)).collect::<Vec<_>>());
}
#[test]
fn places_have_their_own_ways() {
    let b = Build::default().block([0.0; 3], [40.0, 20.0, 10.0]);
    let at = |does: Does| vec![Zone { at: [10.0, 10.0, 5.0], r: 6.0, does }];
    let (p, q, less) = (run(&b, &plain()), run(&b, &Settings { zones: at(Does::Fill(1.0)), ..plain() }), run(&b, &Settings { zones: at(Does::Fill(0.05)), ..plain() }));
    // a ball of 12 mm across gets solid instead of 18 %, cut off where roof and floor are solid anyway
    let more = (q.vol - p.vol) / (4.0 / 3.0 * std::f64::consts::PI * 216.0 * 0.82);
    assert!(more > 0.8 && more < 1.25 && less.vol < p.vol - 20.0, "{more} {} {}", p.vol, less.vol);
    // held or not held, where somebody says so
    let t = Build::default().block([0.0; 3], [10.0, 10.0, 20.0]).block([-15.0, -15.0, 20.0], [25.0, 25.0, 24.0]);
    let go = |support: bool, zones: Vec<Zone>| run(&t, &Settings { support, zones, prop: Prop::Pillars, ..plain() }).sum(Kind::Support).vol;
    let corner = |does: Does| vec![Zone { at: [20.0, 20.0, 20.0], r: 8.0, does }];
    let (all, without, only) = (go(true, vec![]), go(true, corner(Does::Free)), go(false, corner(Does::Support)));
    assert!(without < all * 0.95 && only > 50.0 && only < all * 0.2 && ((without + only) / all - 1.0).abs() < 0.06, "{all} {without} {only}");
}
#[test]
fn seams_lie_where_they_should() {
    let b = Build::default().turned([0.0; 2], &[[10.0, 0.0], [10.0, 10.0]], 96);
    let starts = |o: &Settings| -> Vec<[f64; 2]> { run(&b, o).layers.iter().skip(1).flat_map(|l| &l.steps).filter(|s| s.run.kind == Kind::Outer).map(|s| s.run.start().map(f64::from)).collect() };
    let wide = |l: &[[f64; 2]]| { let f = |k: usize| l.iter().map(|p| p[k]).fold(f64::MIN, f64::max) - l.iter().map(|p| p[k]).fold(f64::MAX, f64::min); f(0).max(f(1)) };
    assert!(wide(&starts(&plain())) < 0.5 && wide(&starts(&Settings { seam: Seam::Back, ..plain() })) < 0.5);
    assert!(wide(&starts(&Settings { seam: Seam::Scattered, ..plain() })) > 15.0);
    // at the left of the part, chosen by a click
    let l = starts(&Settings { zones: vec![Zone { at: [-10.0, 0.0, 5.0], r: 8.0, does: Does::Seam }], ..plain() });
    assert!(l[l.len() / 2 - 15..l.len() / 2 + 15].iter().all(|p| p[0] < 118.5), "{l:?}");
}
#[test]
fn tops_are_smoothed() {
    let b = Build::default().block([0.0; 3], [30.0, 20.0, 5.0]).block([0.0, 0.0, 5.0], [12.0, 20.0, 10.0]);
    let (p, q) = (run(&b, &plain()), run(&b, &Settings { iron: true, ..plain() }));
    let has: Vec<usize> = q.layers.iter().enumerate().filter(|l| l.1.steps.iter().any(|s| s.run.kind == Kind::Iron)).map(|l| l.0).collect();
    assert_eq!(has, [24, 49]);
    let more = (q.vol - p.vol) / (600.0 * 0.2 * 0.15);
    assert!(more > 0.75 && more < 1.05 && q.time > p.time, "{more}");
}
#[test]
fn several_parts_and_colours() {
    let (a, b) = (Build::default().block([0.0; 3], [20.0, 20.0, 6.0]), Build::default().block([0.0; 3], [20.0, 20.0, 6.0]));
    let o = Settings { swap: Swap::Own, ..plain() };
    let to = |x: f64, y: f64, z: f64| { let mut m = AS_DRAWN; (m[3], m[7], m[11]) = (x, y, z); m };
    let go = |parts: &[(&Build, Place, u8)], o: &Settings| slice_all(&parts.iter().map(|(b, place, ink)| Part { shape: b.shape(), place: *place, ink: *ink }).collect::<Vec<_>>(), o, &Watch::default()).unwrap();
    let one = go(&[(&a, to(50.0, 50.0, 0.0), 0)], &o);
    // two of a kind are twice one
    let two = go(&[(&a, to(50.0, 50.0, 0.0), 0), (&b, to(90.0, 50.0, 0.0), 0)], &o);
    assert!((two.vol / one.vol - 2.0).abs() < 0.01 && two.swaps == 0 && two.tower.is_none(), "{} {} {}", two.vol, one.vol, two.swaps);
    // in two colours: one change for each layer, cleaned on a tower that stands beside them
    let c = go(&[(&a, to(50.0, 50.0, 0.0), 0), (&b, to(90.0, 50.0, 0.0), 1)], &o);
    let n = c.layers.len();
    assert_eq!((c.swaps, c.inks.len()), (n, 2));
    let t = c.tower.unwrap();
    assert!(t[0] > 110.0 || t[1] > 70.0 || t[2] < 50.0 || t[3] < 50.0, "{t:?}");
    assert!((c.vol - c.sum(Kind::Tower).vol - two.vol).abs() < 1.0 && c.sum(Kind::Tower).vol / n as f64 > 85.0, "{}", c.sum(Kind::Tower).vol / n as f64);
    for l in &c.layers { for s in &l.steps { if s.run.kind != Kind::Tower { assert_eq!(s.ink, u8::from(s.run.p[0][0] > 80.0)); } } }
    // letters of another colour let into the top: together they are the plain block, and the plate under them is closed
    let dot = Build::default().block([0.0; 3], [8.0, 8.0, 1.0]);
    let d = go(&[(&a, to(50.0, 50.0, 0.0), 0), (&dot, to(56.0, 56.0, 5.0), 1)], &Settings { swap: Swap::Hand, ..o.clone() });
    assert!((d.solid - 2400.0 - 64.0).abs() < 1e-6 && d.tower.is_none() && d.swaps == 5, "{}", d.swaps);
    assert!((d.vol / one.vol - 1.0).abs() < 0.03 && (d.inks[1] / 64.0 - 1.0).abs() < 0.1, "{} {} {:?}", d.vol, one.vol, d.inks);
    // everything above 3 mm in another colour: one change by hand
    let h = go(&[(&a, to(50.0, 50.0, 0.0), 0)], &Settings { change: vec![(3.0, 1)], swap: Swap::Hand, ..o.clone() });
    assert!(h.swaps == 1 && (h.vol - one.vol).abs() < 1e-6 && (h.time - one.time - 90.0).abs() < 1.0);
    assert!(h.layers.iter().all(|l| l.steps.iter().all(|s| s.ink == u8::from(l.z > 3.05))));
}
#[test]
fn tests_that_set_up_a_filament() {
    let (on, of) = (printer("mk4s"), filament("petg"));
    let base = Settings::default().on(on, of);
    for kind in Trial::ALL {
        let t = trial(kind, on, of, &base);
        let p = slice(t.shape(), None, &t.set, &Watch::default()).unwrap();
        assert!(p.notes.iter().all(|n| !matches!(n, Note::Gaps | Note::OverTheEdge | Note::TooLong { .. } | Note::Empty)) && p.time < 3.0 * 3600.0, "{kind:?} {:?} {}", p.notes, p.time);
        let text = gcode(&p, on, of, kind.name().english(), "t");
        let count = |s: &str| text.lines().filter(|l| l.starts_with(s)).count();
        match kind {
            Trial::Heat => { assert_eq!((t.floors[0], count("M104 S2"), learn(&t, 3.0)), (260.0, 7 + 1, Some(Learned::Nozzle(250.0)))); }
            Trial::Strings => { assert!(text.contains("G1 E-1.4 F") && text.contains("G1 E-0.2 F")); assert_eq!(learn(&t, 4.0), Some(Learned::Pull(0.6))); }
            Trial::Corners => { assert_eq!(count("M572 S0.0") + count("M572 S0.1"), 8 - 1 + 1); assert!(matches!(learn(&t, 8.0), Some(Learned::Press(v)) if v == 0.1)); }
            // one strand all around; 0.48 mm measured means a little too much
            Trial::Flow => { assert!(p.layers[40].steps.iter().all(|s| s.run.kind == Kind::Outer)); assert_eq!(learn(&t, 0.48), Some(Learned::Feed(0.938))); assert_eq!(learn(&t, 4.8), None); }
            Trial::Holes => { assert!(p.holes >= 6, "{}", p.holes); assert_eq!(learn(&t, 4.82), Some(Learned::Hole(0.18))); assert!((p.solid - 5.0 * (57.0 * 20.0 - std::f64::consts::PI / 4.0 * 250.0)).abs() < 200.0, "{}", p.solid); }
        }
        // what was pulled back always comes out again by as much
        let e: f64 = text.lines().skip_while(|l| !l.starts_with(";LAYER")).filter(|l| l.starts_with("G1 E")).filter_map(|l| l[4..].split(' ').next()?.parse::<f64>().ok()).sum();
        assert!(e.abs() < 4.0, "{kind:?} {e}");
    }
    // more or less plastic reaches the file, not the picture
    let b = Build::default().block([0.0; 3], [20.0, 20.0, 5.0]);
    let sum = |feed: f64| { let p = run(&b, &Settings { feed, ..plain() }); gcode(&p, on, of, "", "").lines().filter(|l| l.starts_with("G1 X")).filter_map(|l| l.split(" E").nth(1)?.parse::<f64>().ok()).sum::<f64>() };
    assert!((sum(0.9) / sum(1.0) - 0.9).abs() < 0.01);
}
#[test]
fn a_change_of_colour_reaches_the_file() {
    let b = Build::default().block([0.0; 3], [20.0, 20.0, 6.0]);
    let (on, pla, petg) = (printer("mk4s"), filament("pla"), filament("petg"));
    let p = run(&b, &Settings { change: vec![(3.0, 1)], ..plain() }.on(on, pla));
    let t = gcode_of(&p, on, &[pla, petg], "", "");
    assert!(t.matches("\nM600 ").count() == 1 && t.matches(";COLOR_CHANGE,2").count() == 1 && t.contains("M109 S245") && !t.contains("\nT1"));
    let p = run(&b, &Settings { change: vec![(3.0, 1)], swap: Swap::Own, ..plain() }.on(on, pla));
    let t = gcode_of(&p, on, &[pla, petg], "", "");
    assert!(t.contains("\nT0\n") && t.matches("\nT1\n").count() == 1 && t.contains(";TYPE:Wipe tower") && p.tower.is_some());
}
