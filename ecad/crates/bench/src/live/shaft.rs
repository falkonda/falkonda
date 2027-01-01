//! The shafts of motors on a running board, for whoever knows what hangs on them: a wheel, an arm, a
//! door. That one tells how heavy it is and what pulls at it, and gets to know how far it turned.
//!
//! In the circuit of a [`Motor`] a voltage stands for a speed, so with the volts for one radian a
//! second, `k`, a current of 1 A is a torque of `k` Nm, and a capacitor of 1 F a mass of `k²` kg m².
//! That is what a motor really does: it turns electric power into mechanical power and back.

use super::Live;
use super::motor::{Motor, Sort, Spin};
use std::f64::consts::{PI, SQRT_2};
use std::fmt::Write;

/// How far a standing shaft gives before it slides, in radians, or in electrical ones for motors that
/// follow a field. Gears and grease do that too.
const GIVES: f64 = 0.003;
/// How much of that swinging is lost, in seconds.
const SOAKS: f64 = 5e-3;
/// At an end it gets no further than this part of its speed.
const YIELDS: f64 = 1e-5;
/// A mass is only told anew if it changed by this part of all that turns: each time costs small steps.
const NOTICED: f64 = 0.02;

/// What a mechanism does to a shaft, as felt there.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Burden {
    /// What has to be brought to speed, in kg m².
    pub inertia: f64,
    /// What turns it, in Nm: above zero onwards, below zero back.
    pub torque: f64,
    /// What brakes it whichever way it goes, in Nm.
    pub friction: f64,
    /// It stands at an end and gets no further back, or no further on.
    pub ends: [bool; 2],
}

/// The shaft of a motor now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shaft {
    pub part: u32,
    pub sort: Sort,
    /// How far it has turned since the start, in radians. That of a servo counts from its own zero.
    pub angle: f64,
    /// Radians a second.
    pub speed: f64,
    /// Where the pulses of a servo ask it to be, seen as `angle` is. A motor is asked for nothing, it is where it is.
    pub asked: f64,
    /// What turns inside of the motor itself, in kg m². Zero for a servo, which holds its pace anyway.
    pub own: f64,
    /// The most that it can move, in Nm.
    pub most: f64,
}

impl Motor {
    /// Volts that its turning makes for each radian a second of its shaft, which is also Nm for each
    /// ampere.
    fn volts_a_turn(&self) -> f64 {
        self.pairs() / self.figures(true).turn
    }

    /// The most that it can move, in Nm.
    fn most(&self) -> f64 {
        let both = if self.sort == Sort::Stepper { SQRT_2 } else { 1.0 };
        both * self.made.amps * self.volts_a_turn()
    }

    /// Writes what else turns, pulls and holds, and a friction that really holds what stands.
    pub(super) fn write_burden(&self, out: &mut String) {
        let m = self.part;
        let still = GIVES * self.volts_a_turn() / if self.has_angle() { self.pairs() } else { 1.0 };
        let stiff = self.made.amps / (YIELDS * self.made.volts);
        let _ = writeln!(
            out,
            "Bmo{m}r 0 mo{m}r I=1e-3*(v(mo{m}w)-v(mo{m}r)*abs(v(mo{m}w)))/{still:e}\n\
             Cmo{m}r mo{m}r 0 1e-3 IC=0\nRmo{m}r mo{m}r 0 1e9\n\
             Bmo{m}f mo{m}w 0 I=v(mo{m}f)*(v(mo{m}r)+{SOAKS:e}*(v(mo{m}w)-v(mo{m}r)*abs(v(mo{m}w)))/{still:e})\n\
             Imo{m}l 0 mo{m}w 0\n\
             Imo{m}e 0 mo{m}e 0\nRmo{m}e mo{m}e 0 1\nImo{m}o 0 mo{m}o 0\nRmo{m}o mo{m}o 0 1\n\
             Bmo{m}e mo{m}w 0 I={stiff:e}*(v(mo{m}e)*min(v(mo{m}w),0)+v(mo{m}o)*max(v(mo{m}w),0))"
        );
    }
}

/// The places of what stands for the burden of a motor.
#[derive(Clone, Debug)]
pub(crate) struct Grip {
    pub is: Burden,
    /// The mass that the circuit knows of.
    told: f64,
    torque: usize,
    ends: [usize; 2],
}

impl Grip {
    pub fn new(motor: &Motor, circuit: &ecad_sim::Live) -> Option<Grip> {
        let at = |end: &str| circuit.element(&format!("imo{}{end}", motor.part));
        motor.is_joined.then_some(())?;
        Some(Grip { is: Burden::default(), told: 0.0, torque: at("l")?, ends: [at("e")?, at("o")?] })
    }

    /// What it adds to the capacitor that stands for the mass, and to the friction in amperes.
    pub fn adds(&self, motor: &Motor) -> (f64, f64) {
        let k = motor.volts_a_turn();
        (self.told / (k * k), self.is.friction / k)
    }
}

impl Spin {
    /// Gives what hangs on it to the circuit.
    fn bear(&mut self, burden: Burden, circuit: &mut ecad_sim::Live) {
        let k = self.motor.volts_a_turn();
        let own = self.motor.figures(true).farads * k * k;
        let Some(grip) = &mut self.grip else { return };
        let was = std::mem::replace(&mut grip.is, burden);
        circuit.nudge(grip.torque, burden.torque / k);
        for (k, element) in grip.ends.into_iter().enumerate() {
            if was.ends[k] != burden.ends[k] {
                circuit.set(element, f64::from(u8::from(burden.ends[k])));
            }
        }
        if (burden.inertia - grip.told).abs() > NOTICED * (own + grip.told) {
            grip.told = burden.inertia;
            self.tell(circuit);
        } else if was.friction != burden.friction {
            self.brake(circuit);
        }
    }

    fn shaft(&self, circuit: &ecad_sim::Live) -> Shaft {
        Shaft {
            part: self.motor.part,
            sort: self.motor.sort,
            angle: self.gone() / self.motor.pairs(),
            asked: self.gone() / self.motor.pairs(),
            speed: circuit.volts(self.speed_node()) / self.motor.volts_a_turn(),
            own: self.motor.figures(true).farads * self.motor.volts_a_turn().powi(2),
            most: self.motor.most(),
        }
    }
}

impl Live {
    /// The shafts of all motors and servos. A plug for a servo has one as soon as its pulses show it.
    pub fn shafts(&self) -> Vec<Shaft> {
        let now = self.time();
        let servos = self.host.world.devices.iter().filter_map(|d| {
            let (angle, most) = (d.act.turned(now)? * PI / 180.0, d.act.strength());
            let speed = d.act.turns_at(now) * PI / 180.0;
            let asked = d.act.asked().map_or(angle, |a| a * PI / 180.0);
            Some(Shaft { part: d.part, sort: Sort::Servo, angle, speed, asked, own: 0.0, most })
        });
        self.spins.iter().map(|s| s.shaft(&self.host.circuit)).chain(servos).collect()
    }

    /// Tells what hangs on the shaft of a part from now on. For a motor its part has to be among
    /// [`Bench::joined`](crate::Bench::joined). Gives false if nothing turns there.
    pub fn burden(&mut self, part: u32, burden: Burden) -> bool {
        if let Some(spin) = self.spins.iter_mut().find(|s| s.motor.part == part) {
            let is_joined = spin.motor.is_joined;
            spin.bear(burden, &mut self.host.circuit);
            return is_joined;
        }
        let now = self.time();
        let mut own = self.host.world.devices.iter_mut().filter(|d| d.part == part);
        own.any(|d| {
            let is_shaft = d.act.burden(now, burden.torque, burden.friction, burden.ends);
            d.due = d.act.due();
            is_shaft
        })
    }

    /// How strong a servo is, in Nm. Other motors are told by what they are made for.
    pub fn strengthen(&mut self, part: u32, most: f64) {
        let now = self.time();
        for d in self.host.world.devices.iter_mut().filter(|d| d.part == part) {
            d.act.strengthen(now, most);
            d.due = d.act.due();
        }
    }
}

