//! The silicon at both ends of a way: usual values, or what the chip's maker says in its file.

use crate::channel::Channel;
use crate::models::{Because, Models, Taken};
use crate::traffic::Traffic;
use ecad_advice::Advisor;
use ecad_board::NetId;
use ecad_ibis::{Buffer, Meeting, Play, Seat, Side};
use ecad_roles::PadRef;
use ecad_wave::{Branch, Edges, Node, STEPS};
use std::sync::Arc;

/// The line that a pin is measured at, in ohms.
const LINE: f64 = 50.0;
/// A receiver that ends its line with more ohms than this doesn't end it.
const OPEN: f64 = 1000.0;
/// So many steps for the time of an edge.
const FINE: f64 = 24.0;
/// So many steps at most, as a power of two.
const MOST: usize = 1 << 14;
/// Up to so many times the frequency that belongs to an edge the way is looked at.
const HIGHEST: f64 = 3.0;

/// The silicon of a chip on a line.
#[derive(Clone, Debug)]
pub(crate) struct Die {
    pub net: NetId,
    pub node: Node,
    /// What is in the circuit at it.
    pub farads: f64,
    pub sends: Option<Arc<Worked>>,
    pub hears: Option<Arc<Worked>>,
    /// Whether its maker says that it can't do the one or the other.
    pub never_sends: bool,
    pub never_hears: bool,
}

/// A pin of a file with what it is for a line, in the few numbers that usual values have too.
#[derive(Debug)]
pub(crate) struct Worked {
    pub taken: Taken,
    pub buffer: Buffer,
    /// Of one that sends: ohms, volts between a zero and a one without load, and seconds from 10 % to 90 % at 50 ohms.
    pub ohms: f64,
    pub volts: f64,
    pub edge: f64,
    /// How long after it was told it is half way there, at 50 ohms.
    pub late: f64,
    /// Of one that listens, if it ends the line.
    pub end: Option<f64>,
}

impl Worked {
    pub fn new(taken: Taken, side: Side) -> Option<Worked> {
        let buffer = taken.buffer(side)?;
        let middle = buffer.supply / 2.0;
        if side == Side::Hears {
            let ohms = 1.0 / buffer.amps(middle, [0.0; 2]).1.max(1e-9);
            return Some(Worked { taken, buffer, ohms: 0.0, volts: 0.0, edge: 0.0, late: 0.0, end: (ohms < OPEN).then_some(ohms) });
        }
        let swing = [false, true].map(|h| buffer.volts(buffer.rest(h), LINE, middle));
        let swing = swing[1] - swing[0];
        let free = [false, true].map(|h| buffer.volts(buffer.rest(h), 1e6, middle));
        let ohms = (buffer.ohms(true) + buffer.ohms(false)) / 2.0;
        // The quicker of both edges is what neighbours hear.
        let steps = 4000;
        let every = buffer.lasts() / steps as f64;
        let time = |up: bool| {
            let got = buffer.alone(LINE, middle, 0.0, !up, &[(0.0, up)], every, steps);
            let (first, last) = (got[0], got[steps - 1]);
            let when = |part: f64| got.iter().position(|v| (v - first) / (last - first) >= part).unwrap_or(0) as f64 * every;
            (when(0.9) - when(0.1), when(0.5))
        };
        let (up, down) = (time(true), time(false));
        let edge = up.0.min(down.0).max(every);
        if !(swing > 0.0 && ohms.is_finite() && ohms > 0.0) {
            return None;
        }
        Some(Worked { taken, buffer, ohms, volts: free[1] - free[0], edge, late: (up.1 + down.1) / 2.0, end: None })
    }
}

/// Who stands behind the numbers of one end of a way.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Named {
    pub model: String,
    pub file: String,
    pub because: Because,
}

impl Named {
    fn of(w: &Worked) -> Named {
        Named { model: w.taken.model().name.clone(), file: w.taken.file.name.clone(), because: w.taken.because }
    }
}

/// Both ends of a way. Without a model on either side usual values do for all.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ends {
    pub sends: Vec<Arc<Worked>>,
    pub hears: Vec<Arc<Worked>>,
    /// What the silicon holds, by port.
    pub farads: Vec<f64>,
    /// Between the lines of a pair, where the receiver is said to end them and its file does not.
    pub across: Option<f64>,
}

impl Ends {
    /// The names of what sends and what listens. `None` stands for usual values.
    pub fn named(&self) -> [Option<Named>; 2] {
        [self.sends.first(), self.hears.first()].map(|w| w.map(|w| Named::of(w)))
    }

    pub fn has_model(&self) -> bool {
        !self.sends.is_empty() || !self.hears.is_empty()
    }

    /// Usual values with what the files say in their place, where they say something.
    pub fn traffic(&self, usual: Traffic, is_pair: bool) -> Traffic {
        let mut out = usual;
        if let Some(s) = self.sends.first() {
            (out.ohms, out.edge) = (s.ohms, s.edge);
            out.volts = if is_pair { 2.0 * s.volts } else { s.volts };
        }
        if let Some(h) = self.hears.first() {
            out.end = h.end.or(self.across.map(|a| a / 2.0));
        }
        out
    }

    /// The volts below which a receiver sees a zero and above which a one, if its file says so.
    pub fn wants(&self) -> Option<[f64; 2]> {
        let h = &self.hears.first()?.buffer;
        h.low.zip(h.high).filter(|(l, h)| h > l).map(|(l, h)| [l, h])
    }

    /// Amperes from supplies through resistors to them. Nobody writes the volts at what ends the lines of a memory: they
    /// are half of its supply.
    pub fn feeds(&self, channel: &Channel, supply: f64) -> Vec<(Node, f64)> {
        channel.held.iter().map(|&(at, ohms, volts)| (at, volts.unwrap_or(supply / 2.0) / ohms)).collect()
    }

    /// Follows an edge up and one down from the silicon that sends to that which listens. `every` is how finely
    /// they are wanted, `lasting` how long echoes go to and fro.
    pub fn play(&self, channel: &Channel, ports: &[Node], traffic: &Traffic, every: f64, lasting: f64) -> Option<Edges> {
        let is_pair = ports.len() == 4;
        let count = ports.len() / 2;
        let supply = self.sends.first().or(self.hears.first())?.buffer.supply;
        let volts = if is_pair { traffic.volts / 2.0 } else { traffic.volts };
        let usual = Buffer::usual(traffic.ohms, volts, traffic.edge, 0.0);
        let sent = if self.sends.is_empty() { volts } else { supply };
        // What only ends a line does so at the middle of what is sent.
        let end = Buffer::resistor(if is_pair { 1e6 } else { traffic.end.unwrap_or(1e6) }, sent / 2.0);
        let mut network = channel.network.clone();
        let feeds = self.feeds(channel, sent);
        let across = if self.hears.is_empty() { traffic.end.map(|e| 2.0 * e) } else { self.across };
        if let Some(ohms) = across.filter(|_| is_pair) {
            network.branch(Branch::resistor(ohms), ports[2], ports[3]);
        }
        let seats: Vec<Seat> = ports.iter().zip(&self.farads).map(|(&at, &farads)| Seat { at, farads, is_in: true }).collect();
        let mut fine = every;
        while fine > traffic.edge / FINE {
            fine /= 2.0;
        }
        let long = self.sends.first().map_or(usual.lasts(), |s| s.buffer.lasts());
        let mut steps = (((lasting + long) / fine).ceil() as usize).next_power_of_two().max(256);
        while steps > MOST && fine < every {
            fine *= 2.0;
            steps /= 2;
        }
        let steps = steps.min(MOST);
        let highest = (HIGHEST / traffic.edge).min(0.45 / fine);
        let meeting = Meeting::fed(&network, &seats, &feeds, fine, steps, highest).ok()?;
        let skip = (every / fine).round() as usize;
        let one = |up: bool| -> Option<Vec<f64>> {
            let plays: Vec<Play> = (0..ports.len())
                .map(|i| {
                    if i >= count {
                        return Play::quiet(self.hears.get(i - count).map_or(&end, |h| &h.buffer));
                    }
                    let goes_up = up == (i == 0);
                    let buffer = self.sends.get(i).map_or(&usual, |s| &s.buffer);
                    Play { buffer, starts_high: !goes_up, changes: vec![(0.0, goes_up)] }
                })
                .collect();
            let got = meeting.play(&plays).ok()?;
            let heard = |k: usize| if is_pair { got[2][k] - got[3][k] } else { got[1][k] };
            Some((0..steps).step_by(skip).map(heard).collect())
        };
        Some(Edges { up: one(true)?, down: one(false)? })
    }
}

/// What the files say about a pad on a line. `None` if no file belongs to its chip, or if nothing in it is like the line.
pub(crate) fn worked(models: Option<&Models>, advisor: &Advisor, pad: PadRef, side: Side, traffic: &Traffic) -> Option<Arc<Worked>> {
    let models = models?;
    let taken = models.taken(advisor, pad, side, traffic)?;
    models.worked(taken, side)
}

/// In how many steps a time is cut that is as long as a bit.
pub(crate) fn step_of(bit: f64) -> f64 {
    bit / STEPS as f64
}

/// A model in one line of words: what it does, how strong and how steep it is.
pub fn in_words(file: &std::sync::Arc<ecad_ibis::File>, model: &ecad_ibis::Model, corner: ecad_ibis::Corner) -> String {
    let taken = |_| {
        let model = file.models.iter().position(|m| std::ptr::eq(m, model))?;
        Some(Taken { file: file.clone(), model, because: Because::Only, way: None, corner })
    };
    let mut out = model.name.clone();
    let one = |side: Side| Worked::new(taken(side)?, side);
    if let Some(w) = model.kind.sends().then(|| one(Side::Sends)).flatten() {
        out += &format!(": sends {:.2} V with {:.0} ohms, {:.2} ns steep", w.volts, w.ohms, w.edge * 1e9);
    } else if model.kind.sends() {
        out += ": sends, but has nothing here to say how";
    }
    if let Some(w) = model.kind.hears().then(|| one(Side::Hears)).flatten() {
        let end = w.end.map_or("ends nothing".to_owned(), |e| format!("ends the line with {e:.0} ohms"));
        let join = if model.kind.sends() { ";" } else { ":" };
        out += &format!("{join} listens, {end}, holds {:.1} pF", w.buffer.farads * 1e12);
        if let (Some(l), Some(h)) = (w.buffer.low, w.buffer.high) {
            out += &format!(", a zero below {l:.2} V and a one above {h:.2} V");
        }
    }
    if model.has_program {
        out += ". Its program for quick serial lines (AMI) is not run";
    }
    if model.is_external {
        out += ". Its own circuit ([External Model]) is not used, only the tables";
    }
    out
}
