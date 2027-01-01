//! The diode that LTspice makes of straight lines: a resistance forward, one when it blocks and one
//! when it breaks through.

use super::{Device, Pair, Setup, into};
use crate::matrix::Complex;
use crate::state::{Sim, SmallSignal};
use ecad_spice::{Element, Settings};

/// Resistances of nothing are taken as this, so that currents stay known.
const LEAST: f64 = 1e-4;

/// Whether a model is one of straight lines.
pub fn is_ideal(model: &Settings) -> bool {
    ["ron", "roff", "vfwd", "vrev", "rrev"].iter().any(|name| model.has(name))
}

/// A knee: from a voltage on it conducts, in a curve over some volts, up to a limit.
#[derive(Clone)]
struct Knee {
    volts: f64,
    conductance: f64,
    /// Over how many volts the line bends.
    bend: f64,
    limit: Option<f64>,
}

impl Knee {
    /// The current beyond the knee and its slope.
    fn current(&self, volts: f64) -> (f64, f64) {
        let over = volts - self.volts;
        if over <= 0.0 {
            return (0.0, 0.0);
        }
        let (current, slope) = if over < self.bend {
            let slope = self.conductance * over / self.bend;
            (0.5 * slope * over, slope)
        } else {
            (self.conductance * (over - 0.5 * self.bend), self.conductance)
        };
        limited(current, slope, self.limit)
    }
}

/// A current that comes close to a limit but never over it.
pub fn limited(current: f64, slope: f64, limit: Option<f64>) -> (f64, f64) {
    match limit {
        Some(limit) => {
            let part = (current / limit).tanh();
            (limit * part, slope * (1.0 - part * part))
        }
        None => (current, slope),
    }
}

#[derive(Clone)]
pub struct Ideal {
    pair: Pair,
    off: f64,
    forward: Knee,
    backward: Option<Knee>,
    count: f64,
}

impl Ideal {
    pub fn new(setup: &mut Setup, element: &Element) -> Ideal {
        let model = setup.model(element);
        let on = model.or("ron", 1.0).max(LEAST);
        let limit = |name| model.get(name).filter(|limit: &f64| *limit > 0.0);
        let knee = |volts, ohms: f64, bend, most| Knee {
            volts,
            conductance: 1.0 / ohms,
            bend: model.or(bend, 0.0).max(0.0),
            limit: limit(most),
        };
        let forward = knee(model.or("vfwd", 0.0), on, "epsilon", "ilimit");
        let backward = model.get("vrev").map(|volts| {
            knee(volts, model.or("rrev", on).max(LEAST), "revepsilon", "revilimit")
        });
        let count = element.settings.or("m", 1.0) * element.settings.or("area", 1.0);
        let off = model.get("roff").map_or(setup.options.gmin, |ohms| 1.0 / ohms.max(LEAST));
        let pair = setup.pair(element.nodes[0], element.nodes[1]);
        Ideal { pair, off, forward, backward, count }
    }

    fn law(&self, volts: f64) -> (f64, f64) {
        let (forward, up) = self.forward.current(volts);
        let (backward, down) = self.backward.as_ref().map_or((0.0, 0.0), |k| k.current(-volts));
        let current = volts * self.off + forward - backward;
        (self.count * current, self.count * (self.off + up + down))
    }
}

impl Device for Ideal {
    fn load(&mut self, sim: &mut Sim) {
        let volts = self.pair.voltage(sim);
        let (current, slope) = self.law(volts);
        self.pair.conduct(sim, slope);
        self.pair.draw(sim, current - slope * volts);
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        self.pair.small(small, self.law(self.pair.voltage(sim)).1, 0.0);
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        into(terminal, self.law(self.pair.voltage(sim)).0)
    }

    fn small_current(&self, sim: &Sim, _: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        let slope = self.law(self.pair.voltage(sim)).1;
        into(terminal, Complex::from(slope) * self.pair.small_voltage(x))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knee_bends_and_ends() {
        let knee = Knee { volts: 1.0, conductance: 0.5, bend: 0.2, limit: None };
        assert_eq!(knee.current(1.0), (0.0, 0.0));
        let (current, slope) = knee.current(1.2);
        assert!((current - 0.05).abs() < 1e-12 && (slope - 0.5).abs() < 1e-12);
        assert!((knee.current(3.2).0 - 1.05).abs() < 1e-12);
        let (current, slope) = Knee { limit: Some(0.3), ..knee }.current(100.0);
        assert!((current - 0.3).abs() < 1e-9 && slope < 1e-9);
    }
}
