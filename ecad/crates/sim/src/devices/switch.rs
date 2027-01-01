//! Switches worked by a voltage or a current.

use super::ideal::limited;
use super::{Device, Pair, Setup, into};
use crate::matrix::{Complex, Entry};
use crate::state::{Phase, Sim, SmallSignal, State};
use ecad_spice::{Element, Settings};

/// What a switch does. Between its thresholds it depends on where it came from.
const OFF: f64 = 0.0;
const ON: f64 = 1.0;
const STAYS_OFF: f64 = 2.0;
const STAYS_ON: f64 = 3.0;

#[derive(Clone)]
pub struct Switch {
    pair: Pair,
    /// Two nodes, or a current and ground.
    control: [usize; 2],
    threshold: f64,
    /// Below zero, the switch changes slowly between the thresholds instead of late.
    hysteresis: f64,
    on: f64,
    off: f64,
    starts_on: bool,
    /// What it does, and the value that works it.
    state: State,
}

impl Switch {
    pub fn new(
        setup: &mut Setup,
        element: &Element,
        through: Option<usize>,
        starts_on: bool,
    ) -> Switch {
        let model = setup.model(element);
        let (control, threshold, hysteresis) = match through {
            Some(element) => ([setup.currents[element], 0], "it", "ih"),
            None => ([element.nodes[2], element.nodes[3]], "vt", "vh"),
        };
        let conductance = |name, default| model.get(name).map_or(default, |r| 1.0 / r);
        Switch {
            pair: setup.pair(element.nodes[0], element.nodes[1]),
            control,
            threshold: model.or(threshold, 0.0),
            hysteresis: model.or(hysteresis, 0.0),
            on: conductance("ron", 1.0),
            off: conductance("roff", 1e-12),
            starts_on,
            state: setup.states(2),
        }
    }

    fn conductance(&self, sim: &Sim) -> f64 {
        let state = sim.states[0][self.state];
        if state == ON || state == STAYS_ON { self.on } else { self.off }
    }
}

impl Device for Switch {
    fn load(&mut self, sim: &mut Sim) {
        let value = sim.voltage(self.control[0], self.control[1]);
        let (now, last) = (*sim.now(self.state), sim.last(self.state));
        let reach = self.hysteresis.abs();
        let above = value > self.threshold + reach;
        let below = value < self.threshold - reach;
        let state = match sim.phase {
            Phase::SmallSignal => now,
            Phase::Junction | Phase::Fix if self.starts_on => {
                if above {
                    ON
                } else {
                    STAYS_ON
                }
            }
            Phase::Junction | Phase::Fix => {
                if below {
                    OFF
                } else {
                    STAYS_OFF
                }
            }
            _ if above => ON,
            _ if below => OFF,
            Phase::Float if self.hysteresis > 0.0 => now,
            _ if self.hysteresis > 0.0 => last,
            _ if last == STAYS_OFF || last == STAYS_ON => last,
            Phase::Float => {
                if last == ON {
                    STAYS_OFF
                } else {
                    STAYS_ON
                }
            }
            _ => {
                if last == ON {
                    OFF
                } else {
                    ON
                }
            }
        };
        if sim.phase == Phase::Float && state != now {
            sim.unsettled = true;
        }
        *sim.now(self.state) = state;
        *sim.now(self.state + 1) = value;
        let conductance = self.conductance(sim);
        self.pair.conduct(sim, conductance);
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        self.pair.small(small, self.conductance(sim), 0.0);
    }

    /// Comes close to a threshold with short steps.
    fn limit_step(&self, sim: &Sim, step: &mut f64) {
        let value = sim.states[0][self.state + 1];
        let change = value - sim.last(self.state + 1);
        let limit = if sim.states[0][self.state] == OFF {
            let left = self.threshold + self.hysteresis - value;
            if left <= 0.0 || change <= 0.0 {
                return;
            }
            left * 0.75 + 0.05
        } else {
            let left = self.threshold - self.hysteresis - value;
            if left >= 0.0 || change >= 0.0 {
                return;
            }
            left * 0.75 - 0.05
        };
        *step = step.min(limit / change * sim.deltas[0]);
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        let current = self.pair.voltage(sim) * self.conductance(sim);
        into(terminal, current)
    }

    fn small_current(&self, sim: &Sim, _: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        into(terminal, Complex::from(self.conductance(sim)) * self.pair.small_voltage(x))
    }
}

/// Whether a model is one of PSpice's, which names a voltage or a current for on and one for off.
pub fn is_gliding(model: &Settings) -> bool {
    ["von", "voff", "ion", "ioff"].iter().any(|name| model.has(name))
}

/// A switch of PSpice. Between off and on its resistance follows a smooth curve, equal steps of which are
/// equal factors.
#[derive(Clone)]
pub struct Glide {
    pair: Pair,
    /// The entries for what works it, in the equations of both ends.
    entries: [[Entry; 2]; 2],
    /// Two nodes, or a current and ground.
    control: [usize; 2],
    /// What works it when it is fully on and fully off.
    on: f64,
    off: f64,
    /// The logarithms of its resistance then.
    logs: [f64; 2],
    count: f64,
    /// Those of LTspice have a voltage in series, which drives a current from the second end to the first
    /// behind it, and a current that they never let through more of.
    volts: f64,
    limit: Option<f64>,
}

impl Glide {
    pub fn new(setup: &mut Setup, element: &Element, through: Option<usize>) -> Glide {
        let model = setup.model(element);
        let (control, on, off) = match through {
            Some(element) => ([setup.currents[element], 0], ("ion", 1e-3), "ioff"),
            None => ([element.nodes[2], element.nodes[3]], ("von", 1.0), "voff"),
        };
        let (mut on, mut off) = (model.or(on.0, on.1), model.or(off, 0.0));
        if (on - off).abs() < 1e-12 {
            (on, off) = (on + 1e-3, off - 1e-3);
        }
        let log = |name, default| model.or(name, default).clamp(1e-9, 1e15).ln();
        let ends = [element.nodes[0], element.nodes[1]];
        Glide {
            pair: setup.pair(ends[0], ends[1]),
            entries: ends.map(|end| control.map(|by| setup.entries.at(end, by))),
            control,
            on,
            off,
            logs: [log("ron", 1.0), log("roff", 1e6)],
            count: element.settings.or("m", 1.0),
            volts: model.or("vser", 0.0),
            limit: model.get("ilimit").filter(|limit| *limit > 0.0),
        }
    }

    /// The current through it, and how it changes with its voltage and with what works it.
    fn law(&self, sim: &Sim) -> [f64; 3] {
        let (conductance, change) = self.conductance(sim);
        let volts = self.pair.voltage(sim) + self.volts;
        let limit = self.limit.map(|limit| limit * self.count);
        let (current, share) = limited(conductance * volts, 1.0, limit);
        [current, conductance * share, change * volts * share]
    }

    /// The conductance, and how it changes with what works the switch.
    fn conductance(&self, sim: &Sim) -> (f64, f64) {
        let [on, off] = self.logs;
        let part = (sim.voltage(self.control[0], self.control[1]) - self.off) / (self.on - self.off);
        if part <= 0.0 || part >= 1.0 {
            let log = if part <= 0.0 { off } else { on };
            return (self.count * (-log).exp(), 0.0);
        }
        let bend = part * part * (3.0 - 2.0 * part);
        let conductance = self.count * (-(off + (on - off) * bend)).exp();
        let slope = 6.0 * part * (1.0 - part) / (self.on - self.off);
        (conductance, conductance * (off - on) * slope)
    }
}

impl Device for Glide {
    fn load(&mut self, sim: &mut Sim) {
        let [current, conductance, slope] = self.law(sim);
        self.pair.conduct(sim, conductance);
        for (row, sign) in self.entries.iter().zip([1.0, -1.0]) {
            sim.matrix[row[0]] += sign * slope;
            sim.matrix[row[1]] -= sign * slope;
        }
        let by = sim.voltage(self.control[0], self.control[1]);
        self.pair.draw(sim, current - conductance * self.pair.voltage(sim) - slope * by);
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        let [_, conductance, slope] = self.law(sim);
        self.pair.small(small, conductance, 0.0);
        for (row, sign) in self.entries.iter().zip([1.0, -1.0]) {
            small.add(row[0], sign * slope, 0.0);
            small.add(row[1], -sign * slope, 0.0);
        }
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        into(terminal, self.law(sim)[0])
    }

    fn small_current(&self, sim: &Sim, _: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        let [_, conductance, slope] = self.law(sim);
        let by = x[self.control[0]] - x[self.control[1]];
        let own = Complex::from(conductance) * self.pair.small_voltage(x);
        into(terminal, own + Complex::from(slope) * by)
    }
}
