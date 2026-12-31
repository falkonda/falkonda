//! What switching regulators send back into the cable that feeds the board, from 150 kHz to 30 MHz, against what
//! standards allow, and the filter that brings it below.
//!
//! A converter draws its current in steps. Most of it comes from the capacitors beside it, and the rest from the cable:
//! out of one wire and back into the other. The voltage at its coil jumps as well, and drives a current through the air
//! into the table that the device stands on, which comes back through both wires alike. The board is the same circuit
//! as for the noise on its supplies ([`crate::noise`]), seen from the plug and from each converter, so everything that
//! can be put in between is worked out without solving the board again.
//!
//! All of it is an estimate: see [`NO_LAB`].

mod board;
mod filter;
mod limits;
#[cfg(test)]
mod measured;
mod sender;
mod words;

pub use filter::{Coil, Filter, Group, Holds, Steady, Tried};
pub use words::{Bought, NO_LAB, Spot, against, hertz};
pub use limits::{Limit, Rule, Setup, decibels};
pub use sender::{Flow, Sender};

use ecad_board::NetId;
use ecad_sim::Complex;
use limits::turning;

/// From here on feeds are looked at for swings, in hertz.
pub(crate) const FROM_STEADY: f64 = 300.0;
/// Tones closer than this are heard together, in hertz.
const TOGETHER: f64 = 9e3;
/// The loop in which a converter switches lies beside the one that the cable makes, and passes a part of itself on, in
/// henries. Without it the best capacitors would look far too good.
const BESIDE: f64 = 1e-9;

/// The board between its plug, which is the first, and its converters: the volts at each for an ampere into each.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ports {
    pub hertz: Vec<f64>,
    pub count: usize,
    /// For each frequency, one row after the other.
    pub ohms: Vec<Vec<Complex>>,
}

impl Ports {
    /// All of them at a frequency between those that were solved.
    fn at(&self, hertz: f64, from: usize, to: usize) -> Complex {
        let grid = &self.hertz;
        let next = grid.partition_point(|&g| g < hertz).clamp(1, grid.len() - 1);
        let part = (hertz / grid[next - 1]).ln() / (grid[next] / grid[next - 1]).ln();
        let part = part.clamp(0.0, 1.0);
        let i = from * self.count + to;
        self.ohms[next - 1][i] * (1.0 - part).into() + self.ohms[next][i] * part.into()
    }

    /// The volts at the plug for an ampere of a converter, with `cable` at the plug.
    fn reaches(&self, hertz: f64, converter: usize, cable: Complex) -> Complex {
        let passed = self.at(hertz, converter + 1, 0) + turning(hertz) * BESIDE.into();
        passed * cable / (self.at(hertz, 0, 0) + cable)
    }

    /// The most ohms that a converter sees in its supply, with `cable` at the plug.
    fn seen(&self, hertz: f64, cable: Complex) -> f64 {
        let own = |i: usize| {
            let across = self.at(hertz, i, 0);
            self.at(hertz, i, i) - across * across / (self.at(hertz, 0, 0) + cable)
        };
        (1..self.count).map(|i| own(i).magnitude()).fold(0.0, f64::max)
    }
}

/// A tone on the cable, as a receiver hears it on the louder wire.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Line {
    pub hertz: f64,
    /// In decibels over a microvolt. Such a tone is steady, so all detectors tell the same.
    pub level: f64,
    /// Of that, what goes out in one wire and back in the other, and what goes the same way in both.
    pub apart: f64,
    pub alike: f64,
    /// The converter that makes it.
    pub part: u32,
}

/// A place where power comes in, and what goes out of it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub net: NetId,
    pub part: u32,
    pub volts: f64,
    /// The lowest that comes in. There converters take the most.
    pub lowest: f64,
    pub amps: f64,
    /// What all converters take together, in watts.
    pub watts: f64,
    /// Whether nothing but this supply and ground goes through its plug. A choke in both wires does nothing where a
    /// third one leads past it.
    pub is_alone: bool,
    pub senders: Vec<Sender>,
    /// How often the fastest converter switches, also of those whose noise isn't known.
    pub(crate) fastest: f64,
    pub(crate) ports: Ports,
}

/// All places where power comes in.
#[derive(Clone, Debug, Default)]
pub struct Conducted {
    pub entries: Vec<Entry>,
    /// What isn't counted, and why.
    pub left_out: Vec<(u32, String)>,
    /// Whether the board has a plane of ground.
    pub has_plane: bool,
}

impl Entry {
    /// The ohms that all converters together look like, without the sign.
    fn takes(&self) -> f64 {
        self.lowest * self.lowest / self.watts.max(1e-3)
    }

    /// All tones on the cable behind a filter.
    pub fn heard(&self, setup: &Setup, filter: &Filter) -> Vec<Line> {
        let mut out: Vec<(Line, f64, f64)> = Vec::new();
        for (i, sender) in self.senders.iter().enumerate() {
            for tone in sender.tones() {
                let s = turning(tone.hertz);
                let (wire, hears) = (setup.ohms(s), setup.hears(s).magnitude());
                let both = wire + wire;
                let cable = both + s * setup.cable[0].into();
                let between = filter.between(s, cable, 1.0, 1.0);
                let at_board = self.ports.reaches(tone.hertz, i, between.ohms);
                let apart = tone.amps * hears * (at_board * between.left * wire / cable).magnitude();
                // Through the air into the table, and back through both wires side by side.
                let choke = filter.choke.map_or(Complex::default(), |c| c.ohms(s));
                let half = wire * 0.5.into();
                let back = half + s * setup.cable[1].into() + choke;
                let air = Complex::from(1.0) / (s * sender.stray.max(1e-18).into());
                let alike = tone.volts * hears * (half / (air + back)).magnitude();
                let line = Line { hertz: tone.hertz, level: 0.0, apart: 0.0, alike: 0.0, part: sender.part };
                out.push((line, apart, alike));
            }
        }
        out.sort_by(|a, b| a.0.hertz.total_cmp(&b.0.hertz));
        let near = |i: usize| {
            let own = out[i].0;
            out.iter().filter(move |o| (o.0.hertz - own.hertz).abs() < TOGETHER)
        };
        let whole = |i: usize| {
            let (apart, alike) = near(i).fold((0.0, 0.0), |sum, o| (sum.0 + o.1, sum.1 + o.2));
            let level = decibels(apart + alike);
            Line { level, apart: decibels(apart), alike: decibels(alike), ..out[i].0 }
        };
        (0..out.len()).map(whole).collect()
    }

    /// The tone that is the farthest above its limit, and by how much.
    pub fn loudest(&self, rule: Rule, filter: &Filter) -> Option<(Line, f64)> {
        let own = self.heard(&rule.bench(), filter).into_iter();
        let own = own.filter_map(|l| Some((l, l.level - rule.at(l.hertz)?.mean)));
        own.max_by(|a, b| a.1.total_cmp(&b.1))
    }
}
