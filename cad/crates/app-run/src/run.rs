//! Board and assembly go on side by side, in steps of a thousandth of a second or less: the board gets to know how heavy its motors
//! have it, the assembly how far they turned, and whatever a joint presses, turns or is felt by goes back to the board.

use crate::machine::{Halves, Machine};
use app_joint::{Assembly, CompId, Val, Vec3};
use std::f64::consts::TAU;

/// The longest step, in seconds, the shortest, and how far a joint may turn in one: 3 degrees.
const STEP: f64 = 1e-3;
const LEAST: f64 = 5e-5;
const FAR: f64 = 0.05;

/// What a mechanism does to a shaft, as felt there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Burden {
    /// What has to be brought to speed, in kg·m².
    pub inertia: f64,
    /// What turns it, in Nm: above zero onwards.
    pub torque: f64,
    /// What brakes it either way, in Nm.
    pub friction: f64,
    /// It gets no further back, or no further on.
    pub ends: [bool; 2],
}
/// A shaft now: how far it has turned in radians, radians a second, and the mass of the motor itself that turns, in kg·m².
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shaft { pub angle: f64, pub speed: f64, pub own: f64 }

/// Something with motors that runs by itself, such as a circuit board with its program.
pub trait Power {
    /// Goes on for so many seconds.
    fn run(&mut self, seconds: f64) -> Result<(), String>;
    /// One of its motors. None while nobody knows yet that one is there, such as a servo that has got no pulse.
    fn shaft(&self, motor: usize) -> Option<Shaft>;
    fn burden(&mut self, motor: usize, b: Burden);
    /// Presses, switches or turns something, from 0 to 1, or lets a sensor feel something.
    fn give(&mut self, to: Port, value: f64);
}
/// Where something goes in: a button, switch or knob by its place among them, or what a sensor feels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Port { Hand(usize), Feel(usize) }

/// A motor that turns a joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    pub motor: usize,
    pub joint: Val,
    /// How far the joint goes for one turn of the shaft, in degrees or mm. Below zero if it goes the other way.
    pub per: f64,
    /// What gears and bearings brake, felt at the joint, in Nm or N.
    pub friction: f64,
    /// The shaft of a servo stands where it stands: its angle is that of the joint, counted from here in degrees or mm. For other motors
    /// the joint begins where it is.
    pub zero: Option<f64>,
}
/// What a joint does to the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Act { pub joint: Val, pub to: Port, pub does: Does }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// Presses it from the one place to the other, and lets it go outside of them.
    Press { from: f64, to: f64 },
    /// The first place gives the first number, the second one the second, and so on in between and not beyond.
    Turn { from: f64, to: f64, first: f64, last: f64 },
}
impl Does {
    pub fn gives(&self, v: f64) -> f64 {
        match *self {
            Self::Press { from, to } => f64::from(u8::from(v >= from.min(to) && v <= from.max(to))),
            Self::Turn { from, to, first, last } => { let t = if to == from { 0.0 } else { ((v - from) / (to - from)).clamp(0.0, 1.0) }; first + (last - first) * t }
        }
    }
}

/// Everything that runs.
pub struct Run<P> {
    pub power: P,
    machine: Machine,
    /// As the joints stood at the start. Only for asking the [`Machine`] about it.
    form: Assembly,
    drives: Vec<Led>,
    acts: Vec<(Act, Option<f64>)>,
    /// How hard each motor pushed its joint in the last step.
    push: Vec<f64>,
    /// The longest step, in seconds. Shorter ones are more exact, and take longer.
    pub step: f64,
    last: Vec<Burden>,
    loads: Vec<f64>,
    time: f64,
    grab: Option<Grab>,
}
#[derive(Clone, Copy, Debug)]
struct Led { is: Drive, unit: f64, /** What the joint goes for one radian. */ k: f64, /** Where the joint is when the shaft stands at zero. None as long as nobody knows. */ from: Option<f64>, now: Shaft }
#[derive(Clone, Copy, Debug)]
struct Grab { comp: CompId, at: Vec3, to: Vec3 }

/// How fast something in the hand follows it, in radians a second, and the most that a hand pulls, in N.
const PULLS: f64 = 25.0;
const HAND: f64 = 60.0;

impl<P: Power> Run<P> {
    /// The machine has to lead the joints of the drives, in the same order, and to be made from this assembly.
    pub fn new(power: P, machine: Machine, form: Assembly, drives: Vec<Drive>, acts: Vec<Act>) -> Self {
        let unit = |v: Val| match form.joint(v.joint).and_then(|j| j.kind.values().get(v.k as usize)) { Some((app_joint::Unit::Mm, _)) => 1e-3, _ => std::f64::consts::PI / 180.0 };
        let drives: Vec<Led> = drives.into_iter().map(|is| Led { is, unit: unit(is.joint), k: is.per * unit(is.joint) / TAU, from: None, now: Shaft::default() }).collect();
        let n = drives.len();
        let mut out = Self { power, machine, form, drives, acts: acts.into_iter().map(|a| (a, None)).collect(), push: vec![0.0; n], step: STEP, loads: vec![0.0; n], last: vec![Burden::default(); n], time: 0.0, grab: None };
        out.look();
        out.act();
        out
    }
    pub fn time(&self) -> f64 { self.time }
    pub fn machine(&mut self) -> &mut Machine { &mut self.machine }
    /// Where a number of a joint stands, in degrees or mm.
    pub fn value(&mut self, v: Val) -> Option<f64> { self.machine.ride().read(&self.form, v) }
    /// What hangs on each driven shaft now.
    pub fn burdens(&self) -> &[Burden] { &self.last }
    /// What pulls at each driven joint, in Nm or N: above zero onwards. Its motor has to push as hard the other way to hold it.
    pub fn loads(&self) -> &[f64] { &self.loads }
    /// The assembly as it stands now.
    pub fn show(&mut self, a: &mut Assembly) { self.machine.ride().show(a); }

    /// Takes hold of a component at a point of it, and pulls that to a point of the world. `None` lets go.
    pub fn grab(&mut self, what: Option<(CompId, Vec3, Vec3)>) { self.grab = what.map(|(comp, at, to)| Grab { comp, at, to }); }
    /// How hard the hand pulls, in N.
    pub fn pulls(&mut self) -> f64 { self.machine.hand.map_or(0.0, |h| h.2.norm()) }

    /// Learns where the shafts are.
    fn look(&mut self) {
        for (i, d) in self.drives.iter_mut().enumerate() {
            let Some(s) = self.power.shaft(d.is.motor) else { continue };
            if d.from.is_none() { d.from = Some(match d.is.zero { Some(z) => z * d.unit, None => self.machine.at[i] - d.k * s.angle }); }
            d.now = s;
        }
    }
    /// Tells the board what the joints do to it, if that has changed.
    fn act(&mut self) {
        for (a, was) in &mut self.acts {
            let Some(v) = self.machine.ride().read(&self.form, a.joint) else { continue };
            let v = a.does.gives(v);
            if was.is_none_or(|w| (w - v).abs() > 1e-6 * (1.0 + w.abs())) { self.power.give(a.to, v); *was = Some(v); }
        }
    }
    /// The hand pulls like a spring that does not swing.
    fn hold(&mut self) {
        self.machine.hand = None;
        let Some(g) = self.grab else { return };
        let Some((body, at)) = self.machine.point(&self.form, g.comp, g.at) else { return };
        let (p, v, m) = self.machine.moves(body, at);
        let f = ((g.to - p) * PULLS * PULLS - v * 2.0 * PULLS) * m * 1e-3;
        let l = f.norm();
        self.machine.hand = Some((body, at, if l > HAND { f * (HAND / l) } else { f }));
    }

    /// Goes on for so many seconds.
    pub fn run(&mut self, seconds: f64) -> Result<(), String> {
        let end = self.time + seconds;
        while self.time < end - 1e-9 {
            let fast = self.machine.pace();
            let dt = (FAR / fast.max(1e-9)).clamp(LEAST, self.step.max(LEAST)).min(end - self.time);
            self.on(dt)?;
        }
        Ok(())
    }
    /// What each led joint has to bring to speed without its motor and with it, and what moves it, as long as nothing touches.
    fn bear(&mut self) -> (Vec<(f64, f64, f64)>, Vec<[bool; 2]>) {
        let felt = self.machine.feel();
        let n = self.drives.len();
        // The motors turn masses of their own as well. With those, what one shaft feels of all others is exact as long as their motors go
        // on pushing as they did, and motors do not change that quickly
        let mut mass = felt.mass.clone();
        for (i, d) in self.drives.iter().enumerate() { if d.k != 0.0 { mass[i * n + i] += d.now.own / (d.k * d.k); } }
        let halves = if n > 1 { Halves::new(mass.clone(), n) } else { None };
        let told = (0..n).map(|i| {
            let (mut whole, mut load) = (felt.mass[i * n + i], felt.load[i]);
            if let Some(h) = &halves {
                let mut row = vec![0.0; n];
                row[i] = 1.0;
                h.solve(&mut row);
                load = (0..n).map(|j| row[j] * (felt.load[j] + if i == j { 0.0 } else { self.push[j] })).sum::<f64>() / row[i];
                whole = (1.0 / row[i] - (mass[i * n + i] - felt.mass[i * n + i])).max(0.0);
            }
            (whole, whole + mass[i * n + i] - felt.mass[i * n + i], load)
        }).collect();
        self.loads.clone_from(&felt.load);
        (told, felt.ends)
    }
    fn on(&mut self, dt: f64) -> Result<(), String> {
        self.hold();
        let n = self.drives.len();
        // the whole mass that each shaft has to bring to speed, and what turns it besides its motor
        let (told, ends) = if self.machine.touch.is_some() {
            let own: Vec<f64> = self.drives.iter().map(|d| if d.k != 0.0 { d.now.own / (d.k * d.k) } else { 0.0 }).collect();
            let told = self.machine.bears(dt, &own, &self.push);
            self.loads = told.iter().map(|t| t.1).collect();
            (told.iter().zip(&own).map(|(t, o)| ((t.0 - o).max(0.0), t.0.max(*o), t.1)).collect(), self.machine.ends())
        } else { self.bear() };
        for i in 0..n {
            let (d, (whole, _, load)) = (self.drives[i], told[i]);
            let ends = if d.k < 0.0 { [ends[i][1], ends[i][0]] } else { ends[i] };
            let b = Burden { inertia: whole * d.k * d.k, torque: load * d.k, friction: d.is.friction * d.k.abs(), ends };
            self.power.burden(d.is.motor, b);
            self.last[i] = b;
        }
        self.power.run(dt)?;
        self.look();
        let to: Vec<(f64, f64)> = self.drives.iter().enumerate().map(|(i, d)| d.from.map_or((self.machine.at[i], 0.0), |from| (from + d.k * d.now.angle, d.k * d.now.speed))).collect();
        let was: Vec<f64> = self.machine.speed[..n].to_vec();
        self.machine.go(dt, &to);
        let gain: Vec<f64> = self.machine.speed.iter().zip(&was).map(|(v, w)| (v - w) / dt).collect();
        for i in 0..n { self.push[i] = told[i].1 * gain[i] - told[i].2; }
        self.time += dt;
        self.act();
        Ok(())
    }
}
