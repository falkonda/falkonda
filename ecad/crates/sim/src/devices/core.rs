//! Windings on one magnetic core, after Jiles and Atherton as PSpice has it (CORE, level 2).
//!
//! The value of each inductor is its number of turns. Each winding follows the magnetization of the whole
//! core by itself; all come to the same, as they see the same currents.

use super::{Branch, Device, Setup};
use crate::matrix::{Complex, Entry};
use crate::state::{Goal, Sim, SmallSignal, State};
use ecad_spice::{Element, Kind, Settings};

const FREE_SPACE: f64 = 4e-7 * std::f64::consts::PI;
/// Room among the states: the field in the core and its magnetization.
const FIELD: usize = 0;
const MAGNETIZATION: usize = 1;
/// In how many steps a change is followed at most.
const STEPS: f64 = 2000.0;

/// Sizes in metres, fields in amperes per metre.
#[derive(Clone, Copy, Debug)]
struct Law {
    area: f64,
    path: f64,
    gap: f64,
    saturation: f64,
    /// The field that aligns half of the domains.
    shape: f64,
    /// What holds the walls of the domains.
    pinning: f64,
    /// Which part of a change goes back by itself.
    flexing: f64,
}

impl Law {
    fn new(model: &Settings) -> Result<Law, String> {
        let level = model.or("level", 2.0);
        if level != 1.0 && level != 2.0 {
            return Err(format!("cores of level {level} are not supported yet"));
        }
        let law = Law {
            area: model.or("area", 0.1) * 1e-4 * model.or("pack", 1.0),
            path: model.or("path", 1.0) * 1e-2,
            gap: model.or("gap", 0.0) * 1e-2,
            saturation: model.or("ms", 1e6),
            shape: model.or("a", 1e3),
            pinning: model.or("k", 500.0),
            flexing: model.or("c", 0.2),
        };
        let sizes = [law.area, law.path, law.saturation, law.shape, law.pinning];
        if sizes.iter().any(|&size| size <= 0.0) || law.gap < 0.0 || law.flexing < 0.0 {
            return Err("the model of its core has a value that must be above zero".to_string());
        }
        Ok(law)
    }

    /// How much the magnetization grows with the field if that goes this way.
    fn growth(&self, field: f64, magnetization: f64, direction: f64) -> f64 {
        let bent = field.abs() + self.shape;
        let lossless = self.saturation * field / bent;
        let free = self.saturation * self.shape / (bent * bent);
        let held = ((lossless - magnetization) * direction).max(0.0) / self.pinning;
        (held + self.flexing * free) / (1.0 + self.flexing)
    }

    /// The field by the ampere turns: the gap needs its part of them.
    fn field_growth(&self, growth: f64) -> f64 {
        1.0 / (self.path + self.gap + growth * self.gap)
    }

    /// Follows the core from one field and magnetization until it holds so many ampere turns.
    fn follow(&self, [mut field, mut magnetization]: [f64; 2], turns: f64) -> [f64; 2] {
        let before = field * (self.path + self.gap) + magnetization * self.gap;
        let change = turns - before;
        if change == 0.0 {
            return [field, magnetization];
        }
        let direction = change.signum();
        // The finest detail of the curve is as wide as the shape or the pinning.
        let finest = 0.05 * self.shape.min(self.pinning) * (self.path + self.gap);
        let count = (change.abs() / finest).ceil().clamp(1.0, STEPS);
        let step = change / count;
        for _ in 0..count as usize {
            let growth = self.growth(field, magnetization, direction);
            let by = self.field_growth(growth);
            let half = [field + 0.5 * step * by, magnetization + 0.5 * step * by * growth];
            let growth = self.growth(half[0], half[1], direction);
            let by = self.field_growth(growth);
            field += step * by;
            magnetization += step * by * growth;
        }
        [field, magnetization]
    }

    fn flux(&self, [field, magnetization]: [f64; 2]) -> f64 {
        FREE_SPACE * self.area * (field + magnetization)
    }

    /// How much the flux grows with the ampere turns.
    fn permeance(&self, [field, magnetization]: [f64; 2], direction: f64) -> f64 {
        let growth = self.growth(field, magnetization, direction);
        FREE_SPACE * self.area * (1.0 + growth) * self.field_growth(growth)
    }
}

#[derive(Clone)]
pub struct Winding {
    branch: Branch,
    law: Law,
    turns: f64,
    /// The inductance of the flux that stays with this winding alone.
    stray: f64,
    /// Which part of the flux of the core goes through the winding.
    factor: f64,
    /// All windings of the core with this one: the entry of the current in the equation of this
    /// one, the current, the turns, the initial current.
    all: Vec<(Entry, usize, f64, f64)>,
    initial: f64,
    own: Entry,
    flux: State,
    state: State,
    /// How much the flux grows with the ampere turns for small signals.
    small: f64,
}

/// The core around which an inductor is wound, if there is one.
pub fn winding(
    setup: &mut Setup,
    at: usize,
    element: &Element,
) -> Option<Result<Winding, String>> {
    let circuit = setup.circuit;
    let (core, windings, factor) = circuit.elements.iter().find_map(|core| match &core.kind {
        Kind::Core { windings, factor } if windings.contains(&at) => Some((core, windings, *factor)),
        _ => None,
    })?;
    let law = match Law::new(setup.model(core)) {
        Ok(law) => law,
        Err(error) => return Some(Err(error)),
    };
    let branch = setup.branch(at);
    let value = |at: usize, name: &str| circuit.elements[at].settings.or(name, 0.0);
    let all = windings
        .iter()
        .map(|&other| {
            let current = setup.currents[other];
            let entry = setup.entries.at(branch.current, current);
            (entry, current, value(other, "l"), value(other, "ic"))
        })
        .collect();
    let turns = element.settings.or("l", 0.0);
    Some(Ok(Winding {
        own: setup.entries.at(branch.current, branch.current),
        branch,
        turns,
        stray: (1.0 - factor) * turns * turns * law.permeance([0.0; 2], 0.0),
        factor,
        all,
        initial: value(at, "ic"),
        flux: setup.charge(),
        state: setup.states(2),
        small: 0.0,
        law,
    }))
}

impl Winding {
    fn link(&self) -> f64 {
        self.factor * self.turns
    }
}

impl Device for Winding {
    fn load(&mut self, sim: &mut Sim) {
        self.branch.load(sim);
        let initial = sim.takes_initial();
        let current = |sim: &Sim, at: usize, start: f64| if initial { start } else { sim.x[at] };
        let ampere_turns: f64 =
            self.all.iter().map(|&(_, at, turns, start)| turns * current(sim, at, start)).sum();
        // At rest the core comes from no field at all.
        let past = match sim.goal {
            Goal::Transient => [FIELD, MAGNETIZATION].map(|at| sim.last(self.state + at)),
            _ => [0.0; 2],
        };
        let new = self.law.follow(past, ampere_turns);
        for (at, value) in [FIELD, MAGNETIZATION].into_iter().zip(new) {
            *sim.now(self.state + at) = value;
        }
        if sim.is_dc() {
            self.small = self.law.permeance(new, 0.0);
            return;
        }
        let own = current(sim, self.branch.current, self.initial);
        let flux = self.link() * self.law.flux(new) + self.stray * own;
        let before = past[0] * (self.law.path + self.law.gap) + past[1] * self.law.gap;
        let slope = sim.ag[0] * self.link() * self.law.permeance(new, (ampere_turns - before).signum());
        let mut rest = sim.charge(self.flux, flux) - sim.ag[0] * self.stray * own;
        sim.matrix[self.own] -= sim.ag[0] * self.stray;
        for &(entry, at, turns, start) in &self.all {
            sim.matrix[entry] -= slope * turns;
            rest -= slope * turns * current(sim, at, start);
        }
        sim.right[self.branch.current] += rest;
    }

    fn load_small(&self, _: &Sim, small: &mut SmallSignal) {
        self.branch.small(small);
        small.add(self.own, 0.0, -self.stray);
        for &(entry, _, turns, _) in &self.all {
            small.add(entry, 0.0, -self.link() * self.small * turns);
        }
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        super::into(terminal, sim.x[self.branch.current])
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        super::into(terminal, x[self.branch.current])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ferrite of a pot core.
    const FERRITE: Law = Law {
        area: 0.371e-4,
        path: 7.32e-2,
        gap: 0.0,
        saturation: 420e3,
        shape: 26.0,
        pinning: 18.0,
        flexing: 1.05,
    };

    #[test]
    fn the_curve_is_a_loop() {
        let most = 200.0 * FERRITE.path;
        let mut state = [0.0; 2];
        let mut crossings = Vec::new();
        for turn in 0..6 {
            let end = if turn % 2 == 0 { most } else { -most };
            let from = if turn == 0 { 0.0 } else { -end };
            for step in 1..=400 {
                let last = state;
                state = FERRITE.follow(state, from + (end - from) * step as f64 / 400.0);
                if last[0].signum() != state[0].signum() && turn > 0 {
                    crossings.push(FERRITE.flux(state) / FERRITE.area);
                }
            }
            assert!(state[1].abs() < FERRITE.saturation);
        }
        // What stays without a field is the same in both directions, and against the way.
        let [.., a, b] = crossings[..] else { panic!("{crossings:?}") };
        assert!((a + b).abs() < 0.03 && a.abs() > 0.05 && a.abs() < 0.3, "{crossings:?}");
        // On the way down from the peak, some of it is still there.
        assert!(crossings[0] > 0.0);
    }

    #[test]
    fn small_and_large_steps_agree() {
        let gapped = Law { gap: 0.05e-2, ..FERRITE };
        for law in [FERRITE, gapped] {
            let at_once = law.follow([0.0; 2], 8.0);
            let mut state = [0.0; 2];
            for step in 1..=100 {
                state = law.follow(state, 0.08 * step as f64);
            }
            assert!((state[1] / at_once[1] - 1.0).abs() < 1e-3, "{state:?} {at_once:?}");
            let turns = at_once[0] * (law.path + law.gap) + at_once[1] * law.gap;
            assert!((turns - 8.0).abs() < 1e-6);
        }
        // A gap takes most of the field away from the core.
        assert!(gapped.follow([0.0; 2], 8.0)[0] < 0.3 * FERRITE.follow([0.0; 2], 8.0)[0]);
    }
}
