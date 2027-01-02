//! Questions as the document asks them, from faces with names to words.
use app_doc::names::{Body as Name, Face, Side};
use app_doc::tables::material;
use app_doc::trial::*;
use app_solve::cells::{P, Skin, made};
use app_stage::Mesh;
use app_stage::mesh::corner;
use app_trial::{Ask, Body, Lack, Round, Trust};
use kern_math::Vec3;
use std::sync::Arc;

fn face(step: u32, i: u32, near: P) -> Face { Face { step, side: Side::Tip, copy: i, comp: 0, near } }
fn body(step: u32, s: &Skin, m: &str, rounds: &[(u32, Round)]) -> Body {
    let v: Vec<Vec3> = s.pts.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect();
    let (mut c, mut tri) = (vec![], vec![]);
    for (t, f) in s.tri.iter().zip(&s.face) { let q = t.map(|i| v[i as usize]); let n = (q[1] - q[0]).cross(q[2] - q[0]).normalized().unwrap_or(Vec3::Z); tri.push([0, 1, 2].map(|k| c.len() as u32 + k)); c.extend(q.map(|p| corner(p, n, *f))); }
    let faces = s.face.iter().max().map_or(0, |f| *f + 1);
    let near = |f: u32| { let t = s.face.iter().position(|g| *g == f).map(|t| s.corners(t)[0]); t.unwrap_or_default() };
    Body { comp: 0, stock: None, id: Name { step, piece: 0 }, mesh: Arc::new(Mesh::new(c, tri, faces as usize, vec![])), faces: (0..faces).map(|i| face(step, i, near(i))).collect(), rounds: (0..faces).map(|i| rounds.iter().find(|r| r.0 == i).map(|r| r.1)).collect(), material: material(m) }
}
fn near(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: {ours:.4}, known {known:.4}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!((ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
fn hold(b: &Body, i: usize, grip: Grip) -> Hold { Hold { id: 100 + i as u32, faces: vec![b.faces[i]], grip } }
fn load(b: &Body, i: usize, push: Push, size: f64, way: Way) -> Load { Load { id: 1 + i as u32, faces: vec![b.faces[i]], push, size, way, even: false } }
fn ask(bodies: Vec<Body>, holds: Vec<Hold>, loads: Vec<Load>) -> Ask { Ask { bodies, trial: Trial { holds, cases: vec![Case { id: 9, loads, ..Case::default() }], ..Trial::default() }, moves: vec![], boards: vec![] } }

/// A shelf of aluminium in a wall: what everybody can work out by hand.
#[test]
fn a_shelf() {
    let b = body(1, &made::block([0.0; 3], [100.0, 20.0, 10.0]), "al6061", &[]);
    let mut q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![load(&b, 1, Push::Force, 200.0, Way::To([0.0, -90.0]))]);
    let rough = q.answer(true, &mut |_| true).unwrap();
    let a = q.answer(false, &mut |_| true).unwrap();
    let s = a.strain.as_ref().unwrap();
    // near the wall the shelf cannot get narrower, so the hardest place is a little away from it
    let arm = 100.0 - s.peak.place.at[0];
    assert!(arm > 94.0);
    let bend = 6.0 * arm / (20.0 * 100.0);
    println!("{:?} {} cubes of {:.2}, {:.2} s, rough {:.2} s", s.peak, a.cells, a.size, a.seconds, rough.seconds);
    near("stress", s.peak.stress * q.times(), bend * 200.0, 0.04);
    near("moves", s.pushed * q.times(), 200.0 * 1e6 / (3.0 * 69e3 * 20.0 * 1000.0 / 12.0), 0.03);
    near("rough moves", rough.strain.unwrap().pushed, s.pushed, 0.03);
    near("taken", s.taken[0].1[2], -1.0, 1e-3);
    near("turned", s.taken[0].2[1].abs(), 100.0, 0.01);
    assert!(matches!(s.peak.trust, Trust::Settled(_)));
    // another size is the same answer; another direction is not
    let key = q.key();
    q.trial.cases[0].loads[0].size = 300.0;
    assert_eq!(q.key(), key);
    q.trial.cases[0].loads[0].way = Way::Out;
    assert_ne!(q.key(), key);
}
#[test]
fn what_is_missing_is_said() {
    let b = body(1, &made::block([0.0; 3], [40.0, 20.0, 10.0]), "steel", &[]);
    let l = || load(&b, 1, Push::Force, 10.0, Way::Out);
    let no = |q: Ask| q.answer(true, &mut |_| true).err();
    assert_eq!(no(ask(vec![], vec![], vec![])), Some(Lack::Empty));
    assert_eq!(no(ask(vec![b.clone()], vec![], vec![l()])), Some(Lack::NoHold));
    assert_eq!(no(ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![])), Some(Lack::NoLoad));
    assert_eq!(no(ask(vec![b.clone()], vec![hold(&b, 1, Grip::Fixed)], vec![l()])), Some(Lack::Same));
    assert_eq!(no(ask(vec![b.clone()], vec![Hold { faces: vec![face(7, 0, [0.0; 3])], ..hold(&b, 0, Grip::Fixed) }], vec![l()])), Some(Lack::GoneHold));
    assert!(matches!(no(ask(vec![b.clone()], vec![hold(&b, 0, Grip::Slides)], vec![l()])), Some(Lack::Loose { .. })));
    assert_eq!(ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![l()]).answer(true, &mut |_| false).err(), Some(Lack::Stopped));
}
/// An arm that is thinner behind a corner, once as sharp as it can be drawn and once with the round that a sharp one is taken for.
#[test]
fn a_sharp_corner_is_taken_for_a_small_round() {
    let arm = |r: f64| {
        let k = 24usize;
        // the line from the hold along the upper side; the lower side is flat
        let line: Vec<[f64; 2]> = if r > 0.0 { let mut l = vec![[0.0, 16.0], [20.0, 16.0]]; for i in 0..=k { let a = i as f64 / k as f64 * std::f64::consts::FRAC_PI_2; l.push([20.0 + r - r * a.cos(), 8.0 + r - r * a.sin()]); } l.push([60.0, 8.0]); l } else { vec![[0.0, 16.0], [20.0, 16.0], [20.0, 8.0], [60.0, 8.0]] };
        prism(&line, 10.0)
    };
    let work = |r: f64| { let b = body(1, &arm(r), "steel", &[]); let q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![load(&b, 1, Push::Force, 100.0, Way::To([0.0, -90.0]))]); let a = q.answer(false, &mut |_| true).unwrap(); let s = a.strain.unwrap(); println!("r {r}: {:?}, cubes of {:.2}, {:.1} s", s.peak, a.size, a.seconds); s.peak };
    let (sharp, round) = (work(0.0), work(app_trial::ROUND));
    assert_eq!(sharp.trust, Trust::Sharp);
    assert!(matches!(round.trust, Trust::Settled(_)));
    near("sharp for round", sharp.stress, round.stress, 0.12);
}
/// What lies below a line, from its first to its last place: face 0 at its beginning, 1 at its end, 2 the two sides, 3 below, then the line.
fn prism(line: &[[f64; 2]], wide: f64) -> Skin {
    let mut s = Skin { pts: vec![], tri: vec![], face: vec![] };
    let mut put = |q: [P; 4], f: u32| { let n = s.pts.len() as u32; s.pts.extend(q); s.tri.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]); s.face.extend([f, f]); };
    let (a, z) = (line[0], line[line.len() - 1]);
    put([[a[0], 0.0, 0.0], [a[0], 0.0, a[1]], [a[0], wide, a[1]], [a[0], wide, 0.0]], 0);
    put([[z[0], 0.0, 0.0], [z[0], wide, 0.0], [z[0], wide, z[1]], [z[0], 0.0, z[1]]], 1);
    put([[a[0], 0.0, 0.0], [a[0], wide, 0.0], [z[0], wide, 0.0], [z[0], 0.0, 0.0]], 3);
    for (i, w) in line.windows(2).enumerate() {
        let (p, q) = (w[0], w[1]);
        put([[p[0], 0.0, p[1]], [q[0], 0.0, q[1]], [q[0], wide, q[1]], [p[0], wide, p[1]]], 4 + i as u32);
        if q[0] - p[0] > 1e-9 { put([[p[0], 0.0, 0.0], [q[0], 0.0, 0.0], [q[0], 0.0, q[1]], [p[0], 0.0, p[1]]], 2); put([[p[0], wide, 0.0], [p[0], wide, p[1]], [q[0], wide, q[1]], [q[0], wide, 0.0]], 2); }
    }
    s
}
/// A chip on a plate in still air: what goes in goes out, and the mean warmth is what the formula for a wall says.
#[test]
fn a_warm_plate() {
    let b = body(1, &made::block([0.0; 3], [100.0, 4.0, 100.0]), "al6061", &[]);
    let mut q = ask(vec![b.clone()], vec![], vec![]);
    q.trial.asks = Asks::Heat;
    assert_eq!(q.answer(true, &mut |_| true).err(), Some(Lack::NoHeat));
    q.trial.warms = vec![Warm { id: 5, faces: vec![b.faces[2]], kind: Warmth::Heats, size: 5.0 }];
    let w = q.answer(true, &mut |_| true).unwrap().warmed.unwrap();
    println!("{w:?}");
    near("into the air", w.air, 5.0, 1e-3);
    // 0.0116 m² are left for the air, and a tenth of the rays
    let takes = |t: f64| 0.0116 * (1.42 * (t / 0.1).powf(0.25) * t + 0.1 * 5.670374e-8 * ((t + 298.15).powi(4) - 298.15f64.powi(4)));
    let (mut lo, mut hi) = (0.0, 500.0);
    for _ in 0..60 { let m = (lo + hi) / 2.0; if takes(m) < 5.0 { lo = m; } else { hi = m; } }
    near("warmer than the air", (w.most.1 + w.least.1) / 2.0 - 25.0, lo, 0.02);
    let until = w.until.unwrap();
    near("minutes", until / 60.0, 3.0 * 40.0 * 2.7 * 0.896 * lo / 5.0 / 60.0, 0.02);
    // a fan helps a lot
    q.trial.wind = 3.0;
    assert!(q.answer(true, &mut |_| true).unwrap().warmed.unwrap().most.1 - 25.0 < 0.5 * lo);
}
/// A bar between two walls that gets warm presses on them.
#[test]
fn warmth_bends_too() {
    let b = body(1, &made::block([0.0; 3], [50.0, 10.0, 10.0]), "steel", &[]);
    let mut q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Slides), hold(&b, 1, Grip::Slides), hold(&b, 2, Grip::Slides), hold(&b, 4, Grip::Slides)], vec![]);
    q.trial.both = true;
    q.trial.warms = vec![Warm { id: 5, faces: vec![b.faces[5]], kind: Warmth::Kept, size: 70.0 }];
    q.trial.air = 70.0;
    let a = q.answer(true, &mut |_| true).unwrap();
    near("pressed", a.strain.unwrap().peak.stress, 210e3 * 12e-6 * 50.0, 0.01);
}
/// Two blocks on each other are one arm; one that lies somewhere else is left out.
#[test]
fn what_touches_is_glued() {
    let a = body(1, &made::block([0.0; 3], [50.0, 20.0, 10.0]), "al6061", &[]);
    let b = body(2, &made::block([50.0, 0.0, 0.0], [100.0, 20.0, 10.0]), "al6061", &[]);
    let c = body(3, &made::block([0.0, 50.0, 0.0], [10.0, 60.0, 10.0]), "steel", &[]);
    let q = ask(vec![a.clone(), b.clone(), c], vec![hold(&a, 0, Grip::Fixed)], vec![load(&b, 1, Push::Force, 200.0, Way::To([0.0, -90.0]))]);
    let r = q.answer(true, &mut |_| true).unwrap();
    assert!(r.drawn[0].is_some() && r.drawn[1].is_some() && r.drawn[2].is_none());
    near("moves", r.strain.unwrap().pushed * q.times(), 200.0 * 1e6 / (3.0 * 69e3 * 20.0 * 1000.0 / 12.0), 0.03);
}
/// Two blocks that touch with a part of a face get as warm as the same shape in one piece: air still gets to the rest of that face.
#[test]
fn a_joint_covers_only_where_it_is() {
    let (a, b) = (body(1, &made::block([0.0; 3], [20.0, 10.0, 40.0]), "al6061", &[]), body(2, &made::block([20.0, 0.0, 0.0], [60.0, 10.0, 8.0]), "al6061", &[]));
    let one = body(1, &prism(&[[0.0, 40.0], [20.0, 40.0], [20.0, 8.0], [60.0, 8.0]], 10.0), "al6061", &[]);
    let warm = |l: Vec<Body>, i: usize| { let on = l[0].faces[i]; let mut q = ask(l, vec![], vec![]); q.trial.asks = Asks::Heat; q.trial.warms = vec![Warm { id: 5, faces: vec![on], kind: Warmth::Heats, size: 5.0 }]; q.answer(true, &mut |_| true).unwrap().warmed.unwrap() };
    // the end at x = 0
    let (two, one) = (warm(vec![a, b], 0), warm(vec![one], 0));
    println!("{two:?}\n{one:?}");
    near("warmest", two.most.1 - 25.0, one.most.1 - 25.0, 0.02);
}
/// The same corner in an arm that is warm and cannot grow: also there a sharp one is taken for a small round.
#[test]
fn a_sharp_corner_that_gets_warm() {
    let work = |r: f64| {
        let k = 24usize;
        let line: Vec<[f64; 2]> = if r > 0.0 { let mut l = vec![[0.0, 16.0], [20.0, 16.0]]; for i in 0..=k { let a = i as f64 / k as f64 * std::f64::consts::FRAC_PI_2; l.push([20.0 + r - r * a.cos(), 8.0 + r - r * a.sin()]); } l.push([60.0, 8.0]); l } else { vec![[0.0, 16.0], [20.0, 16.0], [20.0, 8.0], [60.0, 8.0]] };
        let b = body(1, &prism(&line, 10.0), "steel", &[]);
        let mut q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed), hold(&b, 1, Grip::Fixed)], vec![]);
        q.trial.cases.clear();
        q.trial.both = true;
        q.trial.warms = vec![Warm { id: 5, faces: vec![b.faces[3]], kind: Warmth::Kept, size: 70.0 }];
        q.trial.air = 70.0;
        let s = q.answer(false, &mut |_| true).unwrap().strain.unwrap();
        println!("r {r}: {:?}", s.peak);
        s.peak
    };
    let (sharp, round) = (work(0.0), work(app_trial::ROUND));
    // 126 N/mm² would be in a straight bar, more in the thin end of this one
    assert!((sharp.place.at[0] - 20.0).abs() < 1.0 && (round.place.at[0] - 20.0).abs() < 1.0);
    near("sharp for round, warm", sharp.stress, round.stress, 0.15);
}
/// A post on a plate: three edges meet in its corners. The same with a round of 0.5 mm at its foot came to 12.9 N/mm² for 100 N.
#[test]
fn a_corner_where_three_edges_meet() {
    let (a, b) = (body(1, &made::block([0.0; 3], [80.0, 40.0, 8.0]), "al6061", &[]), body(2, &made::block([64.0, 5.0, 8.0], [76.0, 35.0, 48.0]), "al6061", &[]));
    let s = |f: Finely| {
        // the front of the plate holds, the top of the post is pressed
        let mut q = ask(vec![a.clone(), b.clone()], vec![hold(&a, 2, Grip::Fixed)], vec![load(&b, 5, Push::Force, 100.0, Way::To([0.0, -90.0]))]);
        q.trial.finely = f;
        let s = q.answer(false, &mut |_| true).unwrap().strain.unwrap();
        println!("{:?}", s.peak);
        s.peak
    };
    for f in [Finely::Quick, Finely::Good] { let p = s(f); assert_eq!(p.trust, Trust::Sharp); near("post", p.stress * 100.0, 12.9, 0.1); }
}
