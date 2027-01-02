//! Several bodies together: screws that are found and tightened, pressed rings, what comes again and again, what swings and what gives way.
use app_doc::names::{Body as Name, Face, Side};
use app_doc::tables::material;
use app_doc::trial::*;
use app_solve::cells::{Skin, made};
use app_stage::Mesh;
use app_stage::mesh::corner;
use app_trial::{Answer, Ask, Body, Lack, Round, Stock, Weak, Why};
use kern_math::Vec3;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn body(comp: u32, s: &Skin, m: &str, rounds: &[(u32, Round)]) -> Body {
    let v: Vec<Vec3> = s.pts.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect();
    let (mut c, mut tri) = (vec![], vec![]);
    for (t, f) in s.tri.iter().zip(&s.face) { let q = t.map(|i| v[i as usize]); let n = (q[1] - q[0]).cross(q[2] - q[0]).normalized().unwrap_or(Vec3::Z); tri.push([0, 1, 2].map(|k| c.len() as u32 + k)); c.extend(q.map(|p| corner(p, n, *f))); }
    let faces = s.face.iter().max().map_or(0, |f| *f + 1);
    let near = |f: u32| { let t = s.face.iter().position(|g| *g == f).map(|t| s.corners(t)[0]); t.unwrap_or_default() };
    Body { comp, id: Name { step: 1, piece: 0 }, stock: None, mesh: Arc::new(Mesh::new(c, tri, faces as usize, vec![])), faces: (0..faces).map(|i| Face { step: 1, side: Side::Tip, copy: i, comp, near: near(i) }).collect(), rounds: (0..faces).map(|i| rounds.iter().find(|r| r.0 == i).map(|r| r.1)).collect(), material: material(m) }
}
fn near(what: &str, ours: f64, known: f64, most: f64) { println!("{what}: {ours:.4}, known {known:.4}, {:+.2} %", (ours / known - 1.0) * 100.0); assert!(std::env::var("SEE").is_ok() || (ours / known - 1.0).abs() <= most, "{what}: {ours} instead of {known}"); }
fn hold(b: &Body, i: usize, grip: Grip) -> Hold { Hold { id: 100 + i as u32, faces: vec![b.faces[i]], grip } }
fn load(b: &Body, i: usize, push: Push, size: f64, way: Way) -> Load { Load { id: 1 + i as u32, faces: vec![b.faces[i]], push, size, way, even: false } }
fn ask(bodies: Vec<Body>, holds: Vec<Hold>, loads: Vec<Load>) -> Ask { Ask { bodies, trial: Trial { holds, cases: vec![Case { id: 9, loads, ..Case::default() }], ..Trial::default() }, boards: vec![], moves: vec![] } }
fn run(q: &Ask, rough: bool) -> Answer { let a = q.answer(rough, &mut |_| true).unwrap(); println!("{} cubes, {:.1} s, {:?}", a.cells, a.seconds, a.strain.as_ref().map(|s| (s.peak, s.holds, s.gives.as_ref().map(|g| g.times)))); for p in &a.pairs { println!("  {p:?}"); } for b in &a.bolts { println!("  {b:?}"); } a }

/// A square plate, `wide` from side to side, with a hole in the middle. Faces: 0 the hole, 1 to 4 the sides to the right, back, left, front, 5 below, 6 above.
fn plate(wide: f64, r: f64, z0: f64, z1: f64) -> Skin {
    let n = 96u32;
    let mut s = Skin { pts: vec![], tri: vec![], face: vec![] };
    for z in [z0, z1] { for out in [false, true] { for i in 0..n { let a = f64::from(i) * TAU / f64::from(n) - PI / 4.0; let (x, y) = (a.cos(), a.sin()); let l = if out { wide / 2.0 / x.abs().max(y.abs()) } else { r }; s.pts.push([l * x, l * y, z]); } } }
    let mut put = |a: u32, b: u32, c: u32, d: u32, f: u32| { s.tri.extend([[a, b, c], [a, c, d]]); s.face.extend([f, f]); };
    for i in 0..n { let j = (i + 1) % n; let p = |ring: u32, i: u32| ring * n + i;
        put(p(0, j), p(0, i), p(2, i), p(2, j), 0);
        put(p(1, i), p(1, j), p(3, j), p(3, i), 1 + i / (n / 4));
        put(p(0, i), p(0, j), p(1, j), p(1, i), 5);
        put(p(2, i), p(3, i), p(3, j), p(2, j), 6);
    }
    assert!(s.volume() > 0.0);
    s
}
fn bore(r: f64) -> (u32, Round) { (0, Round { o: [0.0; 3], axis: [0.0, 0.0, 1.0], r, hollow: true }) }
/// A tube. Faces: 0 inside, 1 outside, 2 below, 3 above.
fn tube(a: f64, b: f64, h: f64) -> Skin {
    let n = 96u32;
    let mut s = Skin { pts: vec![], tri: vec![], face: vec![] };
    for (r, z) in [(a, 0.0), (b, 0.0), (b, h), (a, h)] { for i in 0..n { let w = f64::from(i) * TAU / f64::from(n); s.pts.push([r * w.cos(), r * w.sin(), z]); } }
    for k in 0..4 { for i in 0..n { let j = (i + 1) % n; let l = (k + 1) % 4; s.tri.extend([[k * n + i, k * n + j, l * n + j], [k * n + i, l * n + j, l * n + i]]); s.face.extend([[2, 1, 3, 0][k as usize]; 2]); } }
    if s.volume() < 0.0 { for t in &mut s.tri { t.swap(1, 2); } }
    s
}
/// An M8 screw as the library draws it, about: only its place and sizes count.
fn m8(comp: u32, top: f64, len: f64) -> Body {
    let mut b = body(comp, &tube(0.5, 4.0, len), "steel", &[]);
    for v in &mut Arc::get_mut(&mut b.mesh).unwrap().v { v[2] += (top - len) as f32; }
    b.stock = Some(Stock::Screw { o: [0.0, 0.0, top], z: [0.0, 0.0, 1.0], d: 8.0, pitch: 1.25, len, wide: 13.0, high: 8.0, cone: false });
    b
}
/// A plate lies on another and is screwed into it.
fn screwed(loads: impl Fn(&Body) -> Vec<Load>) -> Ask {
    let low = body(1, &plate(40.0, 4.0, 0.0, 15.0), "steel", &[bore(4.0)]);
    let top = body(2, &plate(40.0, 4.5, 15.0, 27.0), "steel", &[bore(4.5)]);
    let h = vec![hold(&low, 5, Grip::Fixed)];
    let l = loads(&top);
    let mut q = ask(vec![low, top, m8(3, 27.0, 25.0)], h, l);
    q.trial.finely = Finely::Quick;
    q
}
#[test]
fn a_screw_is_found_and_tightened() {
    let q = screwed(|t| vec![load(t, 6, Push::Force, 5000.0, Way::Out)]);
    let a = run(&q, false);
    let b = a.bolts[0];
    let area = PI / 4.0 * (8.0f64 - 0.938_194 * 1.25).powi(2);
    assert!(b.held && b.grips);
    near("tightened to", b.tight, 0.7 * 640.0 * area, 0.01);
    near("stands", b.stands, 640.0 * area, 1e-9);
    // the plates take most of what pulls, until they come apart
    let share = (b.pulls - b.tight) / 5000.0;
    println!("share of the pull {share:.3}, holds {:?}", a.strain.as_ref().unwrap().holds);
    assert!(share > 0.0 && share < 0.4, "{share}");
    let p = a.pairs.iter().find(|p| (p.a, p.b) == (0, 1)).unwrap();
    assert_eq!((p.how, p.why), (How::Rubs, Why::Screwed));
    near("what still presses", p.presses, b.pulls - 5000.0, 0.02);
    assert!(q.times() == 1.0 && !p.slips);
}
#[test]
fn friction_holds() { let (p, could) = side(0.6); assert!(!p.slips); near("could hold", p.could, could, 0.05); near("holds", p.holds, 0.6 * could, 0.1); }
#[test]
fn it_slips() { let (p, _) = side(1.5); assert!(p.slips, "{p:?}"); }
#[test]
fn far_too_much() {
    let could = 0.15 * 0.7 * 640.0 * PI / 4.0 * (8.0f64 - 0.938_194 * 1.25).powi(2);
    let no = screwed(|t| vec![load(t, 1, Push::Force, 4.0 * could, Way::To([0.0, 0.0]))]).answer(false, &mut |_| true);
    let Err(app_trial::Lack::Slips { a: 0 | 1, b: 0 | 1, could: c }) = no else { panic!("{:?}", no.map(|a| a.pairs)) };
    near("could hold", c, could, 0.12);
}
/// The upper plate is pushed to one side with a share of what friction can hold.
fn side(much: f64) -> (app_trial::Pair, f64) {
    let could = 0.15 * 0.7 * 640.0 * PI / 4.0 * (8.0f64 - 0.938_194 * 1.25).powi(2);
    let a = run(&screwed(|t| vec![load(t, 1, Push::Force, much * could, Way::To([0.0, 0.0]))]), false);
    (*a.pairs.iter().find(|p| (p.a, p.b) == (0, 1)).unwrap(), could)
}
/// Without a thread below the screw holds nothing, and the program says so.
#[test]
fn a_screw_without_a_nut() {
    let mut q = screwed(|t| vec![load(t, 6, Push::Force, 100.0, Way::Into)]);
    let low = body(1, &plate(40.0, 4.5, 0.0, 15.0), "steel", &[bore(4.5)]);
    q.bodies[0] = low;
    let a = run(&q, true);
    assert!(!a.bolts[0].held && a.drawn[2].is_none());
    assert_eq!(a.pairs[0].how, How::Glued);
    // two parts that a joint lets move
    q.moves = vec![(0, 1)];
    q.trial.cases[0].loads[0].way = Way::Out;
    let l = q.answer(false, &mut |_| true).map(|a| println!("{:?} {:?}", a.pairs, a.strain)).err();
    assert!(matches!(l, Some(Lack::Loose { body: 1, .. })), "{l:?}");
}
/// Two plates turn on a pin that nobody drew: it takes forces, and no twist.
#[test]
fn a_pin_that_is_only_thought_of() {
    let low = body(1, &plate(40.0, 5.0, 0.0, 8.0), "steel", &[bore(5.0)]);
    let top = body(2, &plate(40.0, 5.0, 9.0, 17.0), "steel", &[bore(5.0)]);
    let (o, z) = ([0.0, 0.0, 30.0], [0.0, 0.0, 2.0]);
    let pin = app_trial::pin(&[low.clone(), top.clone()], &[0], &[1], o, z, 7).unwrap();
    assert!((pin.skin().volume() / (PI * 25.0 * 17.0) - 1.0).abs() < 0.01 && pin.rounds.iter().flatten().count() == 2);
    // asked again it is the same one, and where something goes through there is none
    assert_eq!(app_trial::pin(&[low.clone(), top.clone()], &[0], &[1], o, z, 7).unwrap().mesh.id, pin.mesh.id);
    let shaft = body(3, &tube(2.0, 5.0, 17.0), "steel", &[(1, Round { o: [0.0; 3], axis: [0.0, 0.0, 1.0], r: 5.0, hollow: false })]);
    assert!(app_trial::pin(&[low.clone(), top.clone(), shaft], &[0], &[1], o, z, 7).is_none());
    // the upper one leans on one side only, and is twisted
    let mut q = ask(vec![low.clone(), top.clone(), pin], vec![hold(&low, 5, Grip::Fixed)], vec![load(&top, 6, Push::Twist, 2.0, Way::Into)]);
    q.moves = vec![(1, 2), (0, 1)];
    q.trial.finely = Finely::Quick;
    let l = q.answer(false, &mut |_| true).err();
    assert!(matches!(l, Some(Lack::Loose { body: 1 | 2, .. })), "{l:?}");
    q.trial.holds.push(Hold { id: 200, ..hold(&top, 1, Grip::Slides) });
    let a = run(&q, false);
    let twist = |id: u32| a.strain.as_ref().unwrap().taken.iter().find(|t| t.0 == id).unwrap().2[2].abs();
    println!("{:?}", a.strain.as_ref().unwrap().taken);
    near("the side takes the twist", twist(200), 2000.0, 0.02);
    assert!(twist(105) < 40.0, "{}", twist(105));
    assert!(a.drawn[2].is_none() && a.drawn[1].is_some());
    // said to be firm, the pin takes it, too
    q.trial.set_touch((1, Name { step: 7, piece: 0 }), (2, Name { step: 1, piece: 0 }), Some(How::Glued));
    q.trial.holds.truncate(1);
    let a = run(&q, false);
    near("the pin takes the twist", a.strain.as_ref().unwrap().taken[0].2[2].abs(), 2000.0, 0.02);
}
/// A ring pressed onto a hollow shaft, drawn with one size: Lamé.
#[test]
fn a_pressed_ring() {
    let (a, b, c, over) = (10.0f64, 20.0f64, 32.0f64, 0.03f64);
    // a quarter: faces 1 outside, 0 inside, 2 and 3 where it was cut, 4 below, 5 above
    let quarter = |a: f64, b: f64, h: f64| made::warp([1, 48, 1], |q| { let (l, w) = (a + q[0] * (b - a), q[1] * PI / 2.0); [l * w.cos(), l * w.sin(), q[2] * h] });
    let round = |i, r, hollow| (i, Round { o: [0.0; 3], axis: [0.0, 0.0, 1.0], r, hollow });
    let shaft = body(1, &quarter(a, b, 10.0), "steel", &[round(0, a, true), round(1, b, false)]);
    let ring = body(2, &quarter(b, c, 10.0), "steel", &[round(0, b, true), round(1, c, false)]);
    let holds = [&shaft, &ring].iter().enumerate().flat_map(|(k, b)| [2, 3, 4].map(|i| Hold { id: (100 * k + i) as u32, ..hold(b, i, Grip::Slides) })).collect();
    let mut q = ask(vec![shaft.clone(), ring.clone()], holds, vec![load(&ring, 5, Push::Force, 1.0, Way::Into)]);
    q.trial.set_touch((1, Name { step: 1, piece: 0 }), (2, Name { step: 1, piece: 0 }), Some(How::Fit(over)));
    let e = material("steel").stiffness;
    let nu = material("steel").poisson;
    let free = over / 2.0 / b / ((((c * c + b * b) / (c * c - b * b) + nu) + ((b * b + a * a) / (b * b - a * a) - nu)) / e);
    let p = match q.answer(true, &mut |_| true) { Ok(a) => a.pairs[0], Err(l) => panic!("{l:?}") };
    println!("{p:?}");
    near("pressure", p.presses / p.area, free, 0.03);
}
/// A shelf that is loaded again and again: stress, surface and size by hand.
#[test]
fn how_often_it_lasts() {
    let b = body(0, &made::block([0.0; 3], [100.0, 20.0, 10.0]), "steel", &[]);
    let mut q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![load(&b, 1, Push::Force, 500.0, Way::To([0.0, -90.0]))]);
    assert!({ let a = run(&q, true); q.life(&a).is_none() });
    q.trial.cases[0].comes = Comes::Swings;
    let a = run(&q, true);
    let l = q.life(&a).unwrap();
    let s = a.strain.as_ref().unwrap().peak.stress * 500.0;
    near("to and fro", l.sways, s, 0.03);
    let t = material("steel").tires().unwrap();
    let left = app_doc::tired::surface(q.trial.skin, t.breaks) * app_doc::tired::LARGER * app_doc::tired::SURE;
    near("times", l.times, t.lasts(l.sways, 0.0, left), 1e-6);
    println!("{l:?}");
    assert!(matches!(l.weak, Weak::Place(_)));
    // half the stress goes to and fro if it only comes and goes: that lasts longer. No other question for the sums
    let key = q.key();
    q.trial.cases[0].comes = Comes::Pulses;
    assert_eq!(q.key(), key);
    let m = q.life(&a).unwrap();
    assert!(m.times > l.times && m.room > l.room);
    near("room", { q.trial.cases[0].loads[0].size *= m.room; q.life(&a).unwrap().room }, 1.0, 1e-3);
    // nobody knows it for a printed part
    q.bodies[0].material = material("pla");
    assert!(q.life(&a).is_none());
}
/// A steel ruler that is pressed at its end: Euler.
#[test]
fn a_ruler_gives_way() {
    let (l, w, t) = (200.0, 20.0, 1.0);
    let b = body(0, &made::block([0.0; 3], [l, w, t]), "steel", &[]);
    let q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![load(&b, 1, Push::Force, 10.0, Way::Into)]);
    let a = run(&q, false);
    let s = a.strain.unwrap();
    let g = s.gives.unwrap();
    near("gives way at", g.times, PI * PI * material("steel").stiffness * w * t.powi(3) / 12.0 / (4.0 * l * l), 0.03);
    assert!(g.drawn[0].is_some() && s.holds > g.times * 5.0);
}
#[test]
fn how_it_swings() {
    let (l, w, t) = (200.0, 20.0, 2.0);
    let b = body(0, &made::block([0.0; 3], [l, w, t]), "steel", &[]);
    let m = material("steel");
    let mut q = ask(vec![b.clone()], vec![hold(&b, 0, Grip::Fixed)], vec![]);
    q.trial.asks = Asks::Swing;
    let s = run(&q, true).swung.unwrap();
    let one = |k: f64| k * k / TAU * (m.stiffness * t * t / 12.0 / (m.density * 1e-9 * l.powi(4))).sqrt();
    near("held at one end", s.ways[0].hz, one(1.875_104), 0.02);
    q.trial.holds.clear();
    let s = run(&q, false).swung.unwrap();
    assert_eq!((s.free, s.ways.len()), (6, 6));
    near("in the air", s.ways[0].hz, one(4.730_04), 0.02);
}
