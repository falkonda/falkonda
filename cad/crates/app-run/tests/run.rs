//! Motors made of a few lines of arithmetic, in place of a board: what comes out can be worked out by hand.

use app_joint::*;
use app_run::*;
use std::f64::consts::{PI, TAU};

const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);
#[track_caller]
fn near(a: f64, b: f64, part: f64, what: &str) { assert!((a - b).abs() <= part * b.abs().max(1e-9), "{what}: {a} is not {b}"); }

/// A motor with brushes: its torque falls with its speed.
#[derive(Clone, Default)]
struct Motor { stall: f64, fast: f64, own: f64, on: f64, is: Shaft, has: Burden }
#[derive(Clone, Default)]
struct Box { motors: Vec<Motor>, hands: Vec<f64>, given: Vec<(Port, f64)>, /** A button that turns the first motor round. */ turns: bool }
impl Power for Box {
    fn run(&mut self, seconds: f64) -> Result<(), String> {
        for m in &mut self.motors {
            let steps = 20;
            let dt = seconds / f64::from(steps);
            for _ in 0..steps {
                let (j, k) = (m.own + m.has.inertia, m.stall / m.fast);
                // the brake of the motor is counted ahead, so that small masses do not shake
                let push = m.on * m.stall + m.has.torque;
                let free = (m.is.speed * j / dt + push) / (j / dt + k);
                let most = m.has.friction / (j / dt + k);
                m.is.speed = if free.abs() <= most { 0.0 } else { free - most * free.signum() };
                if m.has.ends[0] { m.is.speed = m.is.speed.max(0.0); }
                if m.has.ends[1] { m.is.speed = m.is.speed.min(0.0); }
                m.is.angle += m.is.speed * dt;
            }
        }
        Ok(())
    }
    fn shaft(&self, motor: usize) -> Option<Shaft> { self.motors.get(motor).map(|m| Shaft { own: m.own, ..m.is }) }
    fn burden(&mut self, motor: usize, b: Burden) { assert!(b.inertia.is_finite() && b.torque.is_finite() && b.inertia >= 0.0, "{b:?}"); self.motors[motor].has = b; }
    fn give(&mut self, to: Port, value: f64) {
        self.given.push((to, value));
        if let Port::Hand(i) = to { self.hands[i] = value; if self.turns && value > 0.5 { let m = &mut self.motors[0]; m.on = -m.on; } }
    }
}
fn motor(stall: f64, fast: f64) -> Motor { Motor { stall, fast, own: 1e-6, on: 1.0, ..Motor::default() } }

/// Rods of 200 mm and 100 g on each other, about y.
fn chain(n: usize) -> (Assembly, Vec<(CompId, Weight)>, Vec<JointId>) {
    let mut a = Assembly::new();
    let base = a.part("Base");
    a.set_ground(base, true).unwrap();
    let (mut on, mut at, mut w, mut j) = (base, Vec3::ZERO, vec![], vec![]);
    for i in 0..n {
        let rod = a.part(format!("Rod {i}"));
        a.set_world(rod, Place::shift(200.0 * i as f64, 0.0, 0.0)).unwrap();
        j.push(a.tie(Kind::Turning.between(Connector::along(on, at, Vec3::Y), Connector::along(rod, Vec3::ZERO, Vec3::Y))).unwrap());
        w.push((rod, Weight::block(100.0, Vec3::new(200.0, 1e-3, 1e-3), Vec3::new(100.0, 0.0, 0.0))));
        (on, at) = (rod, Vec3::new(200.0, 0.0, 0.0));
    }
    assert!(a.solve().ok);
    (a, w, j)
}
fn go(a: &Assembly, w: &[(CompId, Weight)], drives: Vec<Drive>, acts: Vec<Act>, b: Box, down: Vec3) -> Run<Box> {
    let led: Vec<Val> = drives.iter().map(|d| d.joint).collect();
    Run::new(b, Machine::new(a, &led, w, down).unwrap(), a.clone(), drives, acts)
}
fn drive(motor: usize, joint: impl Into<Val>, per: f64) -> Drive { Drive { motor, joint: joint.into(), per, friction: 0.0, zero: None } }

#[test]
fn a_motor_with_a_gear_lifts_as_fast_as_it_should() {
    // 1:50, a drum of 40 mm lifts 2 kg: 0.02 m · 2 kg · g / 50 on the shaft
    let mut a = Assembly::new();
    let (frame, load) = (a.part("Frame"), a.part("Load"));
    a.set_ground(frame, true).unwrap();
    let j = a.tie(Kind::Sliding.between(Connector::along(frame, Vec3::ZERO, Vec3::Z), Connector::along(load, Vec3::ZERO, Vec3::Z)).limits(0.0, 300.0)).unwrap();
    let per = PI * 40.0 / 50.0;
    let (stall, fast) = (0.02, 1000.0);
    let mut r = go(&a, &[(load, Weight::point(2000.0, Vec3::ZERO))], vec![drive(0, j, per)], vec![], Box { motors: vec![motor(stall, fast)], ..Box::default() }, DOWN);
    r.run(0.5).unwrap();
    let torque = 2.0 * EARTH * 0.02 / 50.0;
    let speed = fast * (1.0 - torque / stall);
    near(r.power.shaft(0).unwrap().speed, speed, 1e-3, "speed");
    near(r.loads()[0], -2.0 * EARTH, 1e-3, "what it carries");
    // from standing it takes a moment, then it goes evenly
    let v = r.value(j.into()).unwrap();
    r.run(0.5).unwrap();
    near(r.value(j.into()).unwrap() - v, 0.5 * speed / TAU * per, 1e-3, "way");
    // up to the end, and there it stands
    r.run(5.0).unwrap();
    near(r.value(j.into()).unwrap(), 300.0, 1e-6, "end");
    assert!(r.power.shaft(0).unwrap().speed.abs() < 1e-9);
    // without power it comes down again, and faster than the motor would run by itself it does not get
    r.power.motors[0].on = 0.0;
    r.run(2.0).unwrap();
    assert!(r.value(j.into()).unwrap() < 280.0);
    r.run(60.0).unwrap();
    near(r.value(j.into()).unwrap() + 1.0, 1.0, 1e-6, "down");
    // the other way round the drum it is the same with signs changed
    let mut r = go(&a, &[(load, Weight::point(2000.0, Vec3::ZERO))], vec![drive(0, j, -per)], vec![], Box { motors: vec![Motor { on: -1.0, ..motor(stall, fast) }], ..Box::default() }, DOWN);
    r.run(0.5).unwrap();
    near(r.power.shaft(0).unwrap().speed, -speed, 1e-3, "speed the other way");
    r.run(8.0).unwrap();
    near(r.value(j.into()).unwrap(), 300.0, 1e-6, "end the other way");
}

#[test]
fn what_is_too_heavy_does_not_go_up() {
    // an arm that needs 0.098 Nm to be held level, and a motor that has 0.05
    let (a, w, j) = chain(1);
    let mut r = go(&a, &w, vec![drive(0, j[0], -360.0)], vec![], Box { motors: vec![Motor { fast: 5.0, ..motor(0.05, 5.0) }], ..Box::default() }, DOWN);
    r.run(6.0).unwrap();
    // it hangs where its weight on the lever is as much as the motor has. Up is below zero here
    let t = r.value(j[0].into()).unwrap().to_radians();
    near((0.1 * EARTH * 0.1) * t.cos(), 0.05, 1e-3, "balance");
    // friction holds it although nothing pushes any more
    let mut d = drive(0, j[0], -360.0);
    d.friction = 0.2;
    let mut r = go(&a, &w, vec![d], vec![], Box { motors: vec![Motor { on: 0.0, ..motor(0.05, 5.0) }], ..Box::default() }, DOWN);
    r.run(3.0).unwrap();
    assert!(r.value(j[0].into()).unwrap().abs() < 1e-9);
}

/// The same two arms, worked out with everything at once and in tiny steps.
fn known(stall: [f64; 2], fast: [f64; 2], seconds: f64) -> [f64; 2] {
    let (m, l, own) = (0.1, 0.2, 1e-6);
    let (mut q, mut v) = ([0.0f64; 2], [0.0f64; 2]);
    let dt = 1e-6;
    for _ in 0..(seconds / dt) as usize {
        let (s, c) = q[1].sin_cos();
        let i = m * l * l / 3.0;
        let (a, b, d) = (i + m * l * l + i + m * l * l * c + own, i + m * l * l / 2.0 * c, i + own);
        let h = m * l * l / 2.0 * s;
        // about y the weight pulls onwards
        let g2 = m * EARTH * l / 2.0 * (q[0] + q[1]).cos();
        let g1 = m * EARTH * l * 1.5 * q[0].cos() + g2;
        let t = [stall[0] * (1.0 - v[0] / fast[0]) + g1 + h * (2.0 * v[0] * v[1] + v[1] * v[1]), stall[1] * (1.0 - v[1] / fast[1]) + g2 - h * v[0] * v[0]];
        let det = a * d - b * b;
        v[0] += (d * t[0] - b * t[1]) / det * dt;
        v[1] += (a * t[1] - b * t[0]) / det * dt;
        q[0] += v[0] * dt;
        q[1] += v[1] * dt;
    }
    q
}
#[test]
fn two_arms_that_throw_each_other_about() {
    // no gears: the second motor feels every move of the first one, the hardest case there is
    let (a, w, j) = chain(2);
    let (stall, fast) = ([-0.6, 0.3], [-20.0, 30.0]);
    let make = || go(&a, &w, vec![drive(0, j[0], 360.0), drive(1, j[1], 360.0)], vec![], Box { motors: vec![Motor { fast: 20.0, on: -1.0, ..motor(0.6, 20.0) }, motor(0.3, 30.0)], ..Box::default() }, DOWN);
    for (step, off) in [(1e-3, 0.013), (1e-4, 0.002)] {
        for t in [0.1, 0.3, 0.6] {
            let mut r = make();
            r.step = step;
            r.run(t).unwrap();
            let want = known(stall, fast, t);
            for i in 0..2 { let (got, want) = (r.value(j[i].into()).unwrap(), want[i].to_degrees()); assert!((got - want).abs() < off * (10.0 + want.abs()), "after {t} s arm {i} is at {got} and not at {want}, in steps of {step} s"); }
        }
    }
}

#[test]
fn a_switch_at_the_end_turns_it_round() {
    // a slide that runs between two buttons
    let mut a = Assembly::new();
    let (frame, slide) = (a.part("Frame"), a.part("Slide"));
    a.set_ground(frame, true).unwrap();
    let j = a.tie(Kind::Sliding.between(Connector::along(frame, Vec3::ZERO, Vec3::X), Connector::along(slide, Vec3::ZERO, Vec3::X)).limits(0.0, 100.0)).unwrap();
    a.go(j, 50.0).unwrap();
    let press = |hand, from, to| Act { joint: j.into(), to: Port::Hand(hand), does: Does::Press { from, to } };
    let feel = Act { joint: j.into(), to: Port::Feel(0), does: Does::Turn { from: 0.0, to: 100.0, first: 4.0, last: 24.0 } };
    let b = Box { motors: vec![motor(0.01, 500.0)], hands: vec![0.0; 2], turns: true, ..Box::default() };
    let mut r = go(&a, &[(slide, Weight::point(100.0, Vec3::ZERO))], vec![drive(0, j, 5.0)], vec![press(0, 98.0, 200.0), press(1, -100.0, 2.0), feel], b, DOWN);
    assert_eq!(r.power.given, [(Port::Hand(0), 0.0), (Port::Hand(1), 0.0), (Port::Feel(0), 14.0)]);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for _ in 0..200 { r.run(0.01).unwrap(); let v = r.value(j.into()).unwrap(); (lo, hi) = (lo.min(v), hi.max(v)); }
    assert!(lo < 2.0 && hi > 98.0, "{lo} {hi}");
    let presses: Vec<usize> = r.power.given.iter().filter_map(|(p, v)| if let (Port::Hand(i), true) = (p, *v == 1.0) { Some(*i) } else { None }).collect();
    assert!(presses.len() > 3 && presses.windows(2).all(|w| w[0] != w[1]), "one after the other: {presses:?}");
    // the sensor said where it was, all the way
    let felt: Vec<f64> = r.power.given.iter().filter_map(|(p, v)| (*p == Port::Feel(0)).then_some(*v)).collect();
    assert!(felt.len() > 100 && felt.windows(2).all(|w| (w[0] - w[1]).abs() < 0.2) && felt.iter().all(|v| (4.0..=24.0).contains(v)));
}

#[test]
fn a_hand_can_hold_and_push() {
    let (a, w, j) = chain(1);
    // hanging free, pulled up level by its tip
    let mut r = go(&a, &w, vec![], vec![], Box::default(), DOWN);
    r.machine().rubs = 1.0;
    r.grab(Some((w[0].0, Vec3::new(200.0, 0.0, 0.0), Vec3::new(200.0, 0.0, 0.0))));
    r.run(2.0).unwrap();
    let v = r.value(j[0].into()).unwrap();
    assert!(v > 0.0 && v < 25.0, "{v}");
    assert!((0.3..0.7).contains(&r.pulls()), "half of its weight: {}", r.pulls());
    r.grab(None);
    r.run(8.0).unwrap();
    near(r.value(j[0].into()).unwrap(), 90.0, 0.02, "hangs again");
    // a hand is not endlessly strong, wherever it goes
    r.grab(Some((w[0].0, Vec3::new(200.0, 0.0, 0.0), Vec3::new(1e7, 1e7, 1e7))));
    r.run(0.5).unwrap();
    assert!(r.pulls() <= 60.0 + 1e-9);
}

#[test]
fn a_servo_stands_where_it_stands() {
    let (a, w, j) = chain(1);
    let mut b = Box { motors: vec![Motor { on: 0.0, ..motor(1.0, 5.0) }], ..Box::default() };
    b.motors[0].is.angle = PI / 2.0;
    b.motors[0].has.ends = [true, true];
    let mut d = drive(0, j[0], 360.0);
    d.zero = Some(-45.0);
    let mut r = go(&a, &w, vec![d], vec![], b, Vec3::ZERO);
    r.run(0.01).unwrap();
    near(r.value(j[0].into()).unwrap(), 45.0, 1e-3, "the arm goes to where the servo is");
}
