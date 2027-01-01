//! Parts that push each other, against what is known by heart.

use app_joint::*;
use app_run::near::{Shape, block, round, surface};
use app_run::*;
use std::f64::consts::TAU;
use std::sync::Arc;

const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);
#[track_caller]
fn near(a: f64, b: f64, by: f64, what: &str) { assert!((a - b).abs() <= by, "{what}: {a} is not {b}"); }

/// Parts in the world: what they are, how heavy, where, and whether they are loose.
#[derive(Default)]
struct World { a: Assembly, things: Vec<Thing>, weights: Vec<(CompId, Weight)>, loose: Vec<CompId> }
impl World {
    fn add(&mut self, shape: Shape, grams: f64, at: Place, grip: f64) -> CompId {
        let c = self.a.part("Part");
        self.a.set_world(c, at).unwrap();
        let w = filled(&shape, 1.0).map_or_else(|| { let r = shape.radius; Weight { about: [0.4 * grams * r * r, 0.4 * grams * r * r, 0.4 * grams * r * r, 0.0, 0.0, 0.0], ..Weight::point(grams, Vec3::ZERO) } }, |w| filled(&shape, grams / w.grams).unwrap());
        self.weights.push((c, w));
        self.things.push(Thing { comp: c, shape: Arc::new(shape), grip, bounce: 0.0 });
        c
    }
    fn fixed(&mut self, shape: Shape, at: Place, grip: f64) -> CompId { let c = self.add(shape, 1.0, at, grip); self.a.set_ground(c, true).unwrap(); c }
    fn loose(&mut self, shape: Shape, grams: f64, at: Place, grip: f64) -> CompId { let c = self.add(shape, grams, at, grip); self.loose.push(c); c }
    fn machine(&self, led: &[Val]) -> (Machine, Told) {
        let mut m = Machine::new(&self.a, led, &self.weights, DOWN).unwrap();
        let t = m.touch(&self.a, self.things.clone(), &self.loose);
        (m, t)
    }
    fn at(&self, m: &mut Machine, c: CompId) -> Place { m.ride().place(&self.a, c).unwrap() }
}
fn high(z: f64) -> Place { Place::shift(0.0, 0.0, z) }
fn on(m: &mut Machine, seconds: f64, dt: f64) { for _ in 0..(seconds / dt).round() as usize { m.go(dt, &[]); } }

fn tube(inner: f64, outer: f64, half: f64, n: u32) -> Shape {
    let mut v = vec![];
    for i in 0..n { let (s, c) = (TAU * f64::from(i) / f64::from(n)).sin_cos(); for (r, y) in [(inner, -half), (outer, -half), (outer, half), (inner, half)] { v.push([r * c, y, -r * s]); } }
    let mut f = vec![];
    for i in 0..n { let j = (i + 1) % n; for k in 0..4 { let (a, b, c, d) = (4 * i + k, 4 * i + (k + 1) % 4, 4 * j + k, 4 * j + (k + 1) % 4); f.extend([[a, c, b], [b, c, d]]); } }
    surface(&v, &f).unwrap()
}

#[test]
fn it_falls_and_lies_still() {
    let mut w = World::default();
    w.fixed(block([1000.0, 1000.0, 10.0]), Place::HOME, 0.5);
    let c = w.loose(block([10.0; 3]), 20.0, high(520.0), 0.5);
    let (mut m, t) = w.machine(&[]);
    assert_eq!(t, Told::default());
    on(&mut m, 0.3, 1e-3);
    near(w.at(&mut m, c).at.z, 520.0 - 500.0 * EARTH * 0.09, 1e-9, "a parabola, exactly");
    on(&mut m, 0.5, 1e-3);
    near(w.at(&mut m, c).at.z, 20.0, 1e-5, "lies on it");
    let force: f64 = m.pushes().iter().map(|p| p.force.z).sum();
    near(force, 0.02 * EARTH, 1e-6, "as hard as its weight");
    let was = w.at(&mut m, c);
    on(&mut m, 20.0, 1e-3);
    let is = w.at(&mut m, c);
    assert!(is.at.dist(was.at) < 1e-6 && is.angle_to(&was) < 1e-6, "it crept by {} mm", is.at.dist(was.at));
}

#[test]
fn a_slope_lets_go_when_it_should() {
    for (deg, grip, slides) in [(20.0_f64, 0.365_f64, false), (20.0, 0.362, true), (35.0, 0.3, true), (35.0, 0.0, true), (35.0, 0.71, false)] {
        let a = deg.to_radians();
        let turn = |p: Place| Place { at: p.at, ..Place::turned(Vec3::ZERO, Vec3::Y, deg).unwrap() };
        let mut w = World::default();
        w.fixed(block([5000.0, 1000.0, 100.0]), turn(Place::HOME), grip);
        let c = w.loose(block([100.0, 100.0, 20.0]), 500.0, turn(Place::shift(120.0 * a.sin(), 0.0, 120.0 * a.cos())), grip);
        let (mut m, _) = w.machine(&[]);
        let from = w.at(&mut m, c).at;
        on(&mut m, 0.5, 1e-3);
        let way = w.at(&mut m, c).at.dist(from);
        // speeds change at the start of each step, so a way is longer by one step in so many
        let want = if slides { 500.0 * EARTH * (a.sin() - grip * a.cos()) * 0.25 * 1.002 } else { 0.0 };
        near(way, want, 1e-4 * want + 1e-5, &format!("{deg}° with {grip}"));
    }
}

#[test]
fn nothing_goes_through_a_thin_sheet() {
    let mut w = World::default();
    w.fixed(block([1000.0, 1000.0, 0.05]), Place::HOME, 0.0);
    let c = w.loose(round([0.0; 3], [0.0; 3], 10.0), 100.0, high(500.0), 0.0);
    let (mut m, _) = w.machine(&[]);
    assert!(m.throw(&w.a, c, Vec3::new(0.0, 0.0, -700.0), Vec3::ZERO));
    let mut least = f64::INFINITY;
    for _ in 0..100 { m.go(1e-3, &[]); least = least.min(w.at(&mut m, c).at.z); }
    near(least, 10.05, 1e-6, "as near as it gets");
}

#[test]
fn a_ball_jumps_back_as_high_as_it_should() {
    let mut w = World::default();
    w.fixed(block([1000.0, 1000.0, 10.0]), Place::HOME, 0.3);
    let c = w.loose(round([0.0; 3], [0.0; 3], 10.0), 100.0, high(520.0), 0.3);
    for t in &mut w.things { t.bounce = 0.8; }
    let (mut m, _) = w.machine(&[]);
    let (mut top, mut last, mut hit) = (0.0f64, 520.0, false);
    for _ in 0..5000 { m.go(2e-4, &[]); let z = w.at(&mut m, c).at.z; if hit { if z < last { break; } top = z; } else if z > last { hit = true; } last = z; }
    near(top - 20.0, 500.0 * 0.64, 1.0, "how high");
}

/// A ring that hangs on a pin rolls on it to and fro.
#[test]
fn a_ring_hangs_on_a_pin() {
    let (r, big, h, thin) = (20.0, 30.0, 5.0, 5.0);
    let lever = r - thin;
    let a = 0.15_f64;
    let mut w = World::default();
    w.fixed(round([0.0, -50.0, 0.0], [0.0, 50.0, 0.0], thin), Place::HOME, 0.5);
    let c = w.loose(tube(r, big, h, 128), 100.0, Place::shift(lever * a.sin(), 0.0, -lever * a.cos()), 0.5);
    let (mut m, told) = w.machine(&[]);
    assert_eq!(told, Told::default(), "the hole is open");
    let about = 0.5 * (r * r + big * big);
    let (mut last, mut hits, mut t) = (1.0, vec![], 0.0);
    while hits.len() < 5 {
        m.go(5e-4, &[]);
        t += 5e-4;
        let p = w.at(&mut m, c).at;
        if last < 0.0 && p.x >= 0.0 { hits.push(t - 5e-4 * p.x / (p.x - last)); }
        last = p.x;
        near(p.x.hypot(p.z), lever, 0.02, "how far away");
        assert!(t < 5.0);
    }
    let want = TAU * (lever * 1e-3 * (1.0 + about / (r * r)) / EARTH).sqrt();
    near((hits[4] - hits[0]) / 4.0, want, 0.01 * want, "one swing");
}

#[test]
fn a_heavy_thing_stands_on_a_light_one() {
    for (light, heavy) in [(100.0, 100.0), (10.0, 10_000.0), (1.0, 100_000.0)] {
        let mut w = World::default();
        w.fixed(block([1000.0, 1000.0, 10.0]), Place::HOME, 0.5);
        let one = w.loose(block([50.0; 3]), light, high(60.0), 0.5);
        let two = w.loose(block([50.0; 3]), heavy, high(160.0), 0.5);
        let (mut m, _) = w.machine(&[]);
        on(&mut m, 2.0, 1e-3);
        let (a, b) = (w.at(&mut m, one).at.z, w.at(&mut m, two).at.z);
        assert!((a - 60.0).abs() < 0.01 && (b - 160.0).abs() < 0.01, "{heavy} on {light}: {a} {b}");
    }
}

#[test]
fn a_tower_stands() {
    let mut w = World::default();
    w.fixed(block([1000.0, 1000.0, 10.0]), Place::HOME, 0.4);
    let all: Vec<CompId> = (0..10).map(|i| w.loose(block([20.0, 20.0, 10.0]), 50.0, high(20.0 + 20.0 * f64::from(i)), 0.4)).collect();
    let (mut m, _) = w.machine(&[]);
    on(&mut m, 3.0, 1e-3);
    for (i, c) in all.iter().enumerate() { let p = w.at(&mut m, *c).at; assert!(p.dist(Vec3::new(0.0, 0.0, 20.0 + 20.0 * i as f64)) < 0.02, "{i} is at {p:?}"); }
}

#[test]
fn a_spinning_thing_keeps_its_spin() {
    // the middle axis of a brick is no good one to spin about: it tumbles, and its spin and its energy stay
    let mut w = World::default();
    let c = w.loose(block([10.0, 30.0, 50.0]), 100.0, Place::HOME, 0.4);
    let (mut m, _) = w.machine(&[]);
    m.pull = Vec3::ZERO;
    m.throw(&w.a, c, Vec3::ZERO, Vec3::new(0.01, 10.0, 0.01));
    let e = m.energy();
    let mut turned = 0.0f64;
    for _ in 0..20_000 { m.go(1e-4, &[]); turned = turned.max(w.at(&mut m, c).dir(Vec3::Y).angle(Vec3::Y)); }
    assert!(turned > 3.0, "it tumbles: {turned}");
    near(m.energy(), e, 0.01 * e, "energy");
}

#[test]
fn an_arm_carries_a_loose_thing_and_throws_it() {
    // a table on a slide, led to and fro, and a box on it that sticks as long as its grip allows
    let mut w = World::default();
    let frame = w.a.part("Frame");
    w.a.set_ground(frame, true).unwrap();
    let table = w.add(block([200.0, 100.0, 5.0]), 1000.0, Place::HOME, 0.4);
    let j = w.a.tie(Kind::Sliding.between(Connector::along(frame, Vec3::ZERO, Vec3::X), Connector::along(table, Vec3::ZERO, Vec3::X))).unwrap();
    let c = w.loose(block([10.0; 3]), 100.0, high(15.0), 0.4);
    for (gain, sticks) in [(3.9, true), (4.0, false)] {
        let (mut m, _) = w.machine(&[j.into()]);
        let (mut v, mut q) = (0.0, 0.0);
        for _ in 0..200 { v += gain * 1e-3; q += v * 1e-3; m.go(1e-3, &[(q, v)]); }
        let on = w.at(&mut m, c).at.x - w.at(&mut m, table).at.x;
        let want = if sticks { 0.0 } else { -500.0 * (gain - 0.4 * EARTH) * 0.04 };
        near(on, want, 1e-2 * want.abs() + 1e-5, "left behind");
        near(w.at(&mut m, c).at.z, 15.0, 1e-4, "on the table");
    }
}

/// Two rods that hang loose from one another, thrown up as a whole: the way of their middle is a parabola.
#[test]
fn a_chain_in_the_air() {
    let mut w = World::default();
    let one = w.add(block([50.0, 5.0, 5.0]), 100.0, Place::shift(50.0, 0.0, 0.0), 0.3);
    let two = w.add(block([50.0, 5.0, 5.0]), 200.0, Place::shift(152.0, 0.0, 0.0), 0.3);
    w.a.tie(Kind::Turning.between(Connector::along(one, Vec3::new(51.0, 0.0, 0.0), Vec3::Y), Connector::along(two, Vec3::new(-51.0, 0.0, 0.0), Vec3::Y))).unwrap();
    w.loose.push(one);
    let (mut m, told) = w.machine(&[]);
    assert!(told.fast.is_empty());
    m.rubs = 0.0;
    m.speed[0] = 3.0;
    m.throw(&w.a, one, Vec3::new(0.0, 0.1, 1.0), Vec3::new(1.0, 2.0, 3.0));
    let middle = |m: &mut Machine| (w.at(m, one).at * 100.0 + w.at(m, two).at * 200.0) / 300.0;
    let (e, a) = (m.energy(), middle(&mut m));
    let dt = 1e-4;
    m.go(dt, &[]);
    let v = (middle(&mut m) - a) / dt;
    for _ in 0..3999 { m.go(dt, &[]); }
    let want = a + v * 0.4 + Vec3::new(0.0, 0.0, -500.0 * EARTH * 0.16);
    assert!(middle(&mut m).dist(want) < 0.5, "{:?} is not {want:?}", middle(&mut m));
    near(m.energy(), e, 0.01 * e.abs(), "energy");
}

// ---- with motors ----

#[derive(Clone, Default)]
struct Motor { stall: f64, fast: f64, own: f64, on: f64, is: Shaft, has: Burden }
#[derive(Clone, Default)]
struct Motors(Vec<Motor>);
impl Power for Motors {
    fn run(&mut self, seconds: f64) -> Result<(), String> {
        for m in &mut self.0 {
            let dt = seconds / 20.0;
            for _ in 0..20 {
                let (j, k) = (m.own + m.has.inertia, m.stall / m.fast);
                m.is.speed = (m.is.speed * j / dt + m.on * m.stall + m.has.torque) / (j / dt + k);
                if m.has.ends[0] { m.is.speed = m.is.speed.max(0.0); }
                if m.has.ends[1] { m.is.speed = m.is.speed.min(0.0); }
                m.is.angle += m.is.speed * dt;
            }
        }
        Ok(())
    }
    fn shaft(&self, i: usize) -> Option<Shaft> { self.0.get(i).map(|m| Shaft { own: m.own, ..m.is }) }
    fn burden(&mut self, i: usize, b: Burden) { assert!(b.inertia.is_finite() && b.torque.is_finite() && b.inertia >= 0.0, "{b:?}"); self.0[i].has = b; }
    fn give(&mut self, _: Port, _: f64) {}
}
fn motor(stall: f64, fast: f64) -> Motor { Motor { stall, fast, own: 1e-6, on: 1.0, ..Motor::default() } }
fn slide(w: &mut World, part: CompId, from: Vec3, way: Vec3) -> JointId {
    let frame = w.a.part("Frame");
    w.a.set_ground(frame, true).unwrap();
    w.a.tie(Kind::Sliding.between(Connector::along(frame, from, way), Connector::along(part, Vec3::ZERO, way))).unwrap()
}

#[test]
fn a_motor_runs_against_a_wall() {
    // a slide on a spindle of 5 mm a turn runs 50 mm, up to a wall that nobody told it of
    let mut w = World::default();
    let s = w.add(block([10.0; 3]), 200.0, Place::HOME, 0.3);
    let j = slide(&mut w, s, Vec3::ZERO, Vec3::X);
    w.fixed(block([10.0, 50.0, 50.0]), Place::shift(70.0, 0.0, 0.0), 0.3);
    let (m, _) = w.machine(&[j.into()]);
    let mut r = Run::new(Motors(vec![motor(0.01, 500.0)]), m, w.a.clone(), vec![Drive { motor: 0, joint: j.into(), per: 5.0, friction: 0.0, zero: None }], vec![]);
    let mut far = 0.0f64;
    for _ in 0..300 { r.run(0.01).unwrap(); far = far.max(r.value(j.into()).unwrap()); }
    near(far, 50.0, 2e-3, "no further than the wall");
    near(r.value(j.into()).unwrap(), 50.0, 1e-4, "it stands there");
    assert!(r.power.0[0].is.speed.abs() < 1e-3);
    // the wall holds what the motor pushes with: 0.01 Nm on 5 mm a turn
    let f = r.machine().pushes().iter().map(|p| p.force.x.abs()).sum::<f64>();
    near(f, 0.01 * TAU / 5e-3, 0.02, "how hard");
    // and it can go back at once
    r.power.0[0].on = -1.0;
    r.run(0.1).unwrap();
    assert!(r.value(j.into()).unwrap() < 47.0);
}

#[test]
fn a_motor_pushes_a_box_along() {
    let mut w = World::default();
    w.fixed(block([1000.0, 1000.0, 10.0]), high(-20.0), 0.4);
    // it is smooth, or it would press the box down as well
    let s = w.add(block([10.0, 10.0, 9.0]), 200.0, Place::HOME, 0.0);
    let j = slide(&mut w, s, Vec3::ZERO, Vec3::X);
    let c = w.loose(block([10.0; 3]), 2000.0, Place::shift(40.0, 0.0, 0.0), 0.4);
    let (m, _) = w.machine(&[j.into()]);
    let (stall, fast) = (0.02, 300.0);
    let mut r = Run::new(Motors(vec![motor(stall, fast)]), m, w.a.clone(), vec![Drive { motor: 0, joint: j.into(), per: 5.0, friction: 0.0, zero: None }], vec![]);
    r.run(1.0).unwrap();
    // it has to brake as much as the box holds on to the floor
    let brake = 0.4 * 2.0 * EARTH * 5e-3 / TAU;
    near(r.power.0[0].is.speed, fast * (1.0 - brake / stall), 0.5, "how fast");
    let gap = r.machine().ride().place(&w.a, c).unwrap().at.x - r.value(j.into()).unwrap();
    near(gap, 20.0, 1e-2, "right before it");
}

#[test]
fn a_gripper_lifts_a_ball() {
    // two jaws, each on its own motor, close on a ball, and a third motor lifts them
    let mut w = World::default();
    w.fixed(block([500.0, 500.0, 10.0]), high(-30.0), 0.6);
    let arm = w.a.part("Arm");
    let up = slide(&mut w, arm, Vec3::ZERO, Vec3::Z);
    let mut jaws = vec![];
    for s in [-1.0, 1.0] {
        let c = w.add(block([5.0, 20.0, 15.0]), 50.0, Place::shift(s * 40.0, 0.0, 0.0), 0.6);
        jaws.push(w.a.tie(Kind::Sliding.between(Connector::along(arm, Vec3::new(s * 40.0, 0.0, 0.0), Vec3::X), Connector::along(c, Vec3::ZERO, Vec3::X))).unwrap());
    }
    let ball = w.loose(round([0.0; 3], [0.0; 3], 20.0), 200.0, Place::shift(3.0, 0.0, 0.0), 0.6);
    let led = [up.into(), jaws[0].into(), jaws[1].into()];
    let (m, told) = w.machine(&led);
    assert_eq!(told, Told::default());
    let drive = |motor: usize, per: f64| Drive { motor, joint: led[motor], per, friction: 0.0, zero: None };
    let lift = Motor { on: 0.0, ..motor(0.05, 200.0) };
    let mut r = Run::new(Motors(vec![Motor { fast: 1e-3, ..lift.clone() }, motor(0.01, 100.0), motor(0.01, 100.0)]), m, w.a.clone(), vec![drive(0, 5.0), drive(1, 5.0), drive(2, -5.0)], vec![]);
    r.run(1.0).unwrap();
    let z = |r: &mut Run<Motors>| r.machine().ride().place(&w.a, ball).unwrap().at.z;
    near(z(&mut r), 0.0, 0.05, "still down");
    r.power.0[0] = Motor { on: 1.0, is: r.power.0[0].is, ..lift };
    r.run(0.5).unwrap();
    let (up_by, ball_by) = (r.value(up.into()).unwrap(), z(&mut r));
    assert!(up_by > 40.0, "{up_by}");
    near(ball_by, up_by, 0.3, "the ball comes along");
    // opened, it falls
    (r.power.0[1].on, r.power.0[2].on) = (-1.0, -1.0);
    r.run(0.3).unwrap();
    near(z(&mut r), 0.0, 0.05, "it fell down");
}

#[test]
fn without_contacts_it_is_the_same_as_before() {
    let mut w = World::default();
    let base = w.a.part("Base");
    w.a.set_ground(base, true).unwrap();
    let (mut on, mut at, mut j) = (base, Vec3::ZERO, vec![]);
    for i in 0..3 {
        let rod = w.add(block([100.0, 2.0, 2.0]), 100.0, Place::shift(100.0 + 200.0 * f64::from(i), 10.0 * f64::from(i), 0.0), 0.3);
        j.push(w.a.tie(Kind::Turning.between(Connector::along(on, at, Vec3::Y), Connector::along(rod, Vec3::new(-100.0, 0.0, 0.0), Vec3::Y))).unwrap());
        (on, at) = (rod, Vec3::new(100.0, 10.0, 0.0));
    }
    assert!(w.a.solve().ok);
    let led = [j[0].into(), j[1].into()];
    let run = |touch: bool| {
        let mut m = Machine::new(&w.a, &led, &w.weights, DOWN).unwrap();
        if touch { m.touch(&w.a, w.things.clone(), &[]); }
        let drive = |motor: usize| Drive { motor, joint: led[motor], per: 360.0, friction: 0.0, zero: None };
        let mut r = Run::new(Motors(vec![motor(0.6, 20.0), motor(0.3, 30.0)]), m, w.a.clone(), vec![drive(0), drive(1)], vec![]);
        r.run(0.5).unwrap();
        j.iter().map(|j| r.value((*j).into()).unwrap()).collect::<Vec<f64>>()
    };
    let (a, b) = (run(false), run(true));
    for (a, b) in a.iter().zip(&b) { near(*a, *b, 0.5, "a joint"); }
}

#[test]
fn a_box_full_of_things() {
    // all kinds of things thrown into a box: nothing gets out, nothing sinks in, and all of it comes to rest
    let mut seed = 11_u64;
    let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1_u64 << 53) as f64 };
    let mut w = World::default();
    w.fixed(block([60.0, 60.0, 5.0]), high(-5.0), 0.4);
    for (x, y) in [(65.0, 0.0), (-65.0, 0.0), (0.0, 65.0), (0.0, -65.0)] { w.fixed(block([if x == 0.0 { 70.0 } else { 5.0 }, if y == 0.0 { 70.0 } else { 5.0 }, 200.0]), Place::shift(x, y, 190.0), 0.4); }
    let mut all = vec![];
    for i in 0..36 {
        let shape = match i % 4 { 0 => block([10.0, 6.0, 4.0]), 1 => round([0.0; 3], [0.0; 3], 7.0), 2 => tube(6.0, 11.0, 4.0, 24), _ => round([0.0, 0.0, -8.0], [0.0, 0.0, 8.0], 4.0) };
        let at = Place { at: Vec3::new(f64::from(i % 3 - 1) * 35.0, f64::from(i / 3 % 3 - 1) * 35.0, 25.0 + 30.0 * f64::from(i / 9)), ..Place::turned(Vec3::ZERO, Vec3::new(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5), 360.0 * rnd()).unwrap() };
        all.push(w.loose(shape, 5.0 + 50.0 * rnd(), at, 0.4));
    }
    // a rod has a spin about itself as well
    for (_, x) in &mut w.weights { for i in 0..3 { x.about[i] = x.about[i].max(4.0 * x.grams); } }
    let (mut m, told) = w.machine(&[]);
    assert_eq!(told, Told::default());
    let (t, mut worst, mut slow) = (std::time::Instant::now(), 0.0f64, 0.0f64);
    let mut e = m.energy();
    for i in 0..3000 {
        let s = std::time::Instant::now();
        { let dt = (0.05 / m.pace()).min(1e-3); m.go(dt, &[]); }
        slow = slow.max(s.elapsed().as_secs_f64());
        
        let now = m.energy();
        assert!(now < e + 1e-6, "energy from nothing in step {i}: {}", now - e);
        e = now;
        if i % 50 == 0 {
            let at: Vec<Place> = w.things.iter().map(|t| m.ride().place(&w.a, t.comp).unwrap()).collect();
            let table = |p: &Place| { let (x, y, z) = (p.dir(Vec3::X), p.dir(Vec3::Y), p.dir(Vec3::Z)); ([x.x, y.x, z.x, x.y, y.y, z.y, x.z, y.z, z.z], [p.at.x, p.at.y, p.at.z]) };
            for a in 0..at.len() { for b in (a + 1).max(5)..at.len() {
                let (x, y) = (&w.things[a].shape, &w.things[b].shape);
                for n in near::near(x, table(&at[a]), y, table(&at[b]), 0.0, 50) { worst = worst.max(-n.dist); }
                assert!(!near::stands_in(x, table(&at[a]), y, table(&at[b])), "{a} and {b} stand in each other in step {i}");
            } }
        }
    }
    eprintln!("3 s took {:.2} s, the slowest step {:.1} ms, deepest {worst} mm", t.elapsed().as_secs_f64(), slow * 1e3);
    for c in &all { let p = w.at(&mut m, *c).at; assert!(p.x.abs() < 60.0 && p.y.abs() < 60.0 && p.z > 0.0 && p.z < 200.0, "{p:?}"); }
    assert!(worst < 0.05, "{worst}");
}
