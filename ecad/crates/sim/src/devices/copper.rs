//! The copper of a net between its pins. The first node takes back what goes in at all others:
//!
//! `v(i) - v(0) = sum of R(i,j) i(j) + L(i,j) di(j)/dt`
//!
//! The currents are among the unknowns. As conductances, milliohms beside a node of ten megohms would leave too
//! few digits for what is behind an amplifier.

use super::{Device, Setup};
use crate::matrix::{Complex, Entry};
use crate::state::{Sim, SmallSignal, State};
use ecad_spice::Element;

#[derive(Clone)]
pub struct Copper {
    /// The first is where the currents come back.
    nodes: Vec<usize>,
    currents: Vec<usize>,
    rows: Vec<Row>,
    /// Row by row, for all nodes but the first.
    ohms: Vec<f64>,
    henries: Vec<f64>,
    /// In seconds. What is quicker sees a resistor instead of a coil.
    lag: f64,
}

#[derive(Clone)]
struct Row {
    /// The current in the equations of its node and of the first.
    leaves: [Entry; 2],
    /// Both voltages in the equation of the current.
    across: [Entry; 2],
    others: Vec<Entry>,
    flux: Option<State>,
}

impl Copper {
    pub fn new(setup: &mut Setup, element: &Element, ohms: &[f64], henries: &[f64], quickest: f64) -> Copper {
        let nodes = element.nodes.clone();
        let count = nodes.len() - 1;
        let currents: Vec<usize> = (1..=count).map(|i| setup.inner_current(element, &i.to_string())).collect();
        let rows = (0..count)
            .map(|i| {
                let (node, own) = (nodes[i + 1], currents[i]);
                let is_coil = henries.get(i * count..(i + 1) * count).is_some_and(|r| r.iter().any(|&l| l != 0.0));
                Row {
                    leaves: [setup.entries.at(node, own), setup.entries.at(nodes[0], own)],
                    across: [setup.entries.at(own, node), setup.entries.at(own, nodes[0])],
                    others: currents.iter().map(|&other| setup.entries.at(own, other)).collect(),
                    flux: is_coil.then(|| setup.charge()),
                }
            })
            .collect();
        let lag = if quickest > 0.0 { 1.0 / (std::f64::consts::TAU * quickest) } else { 0.0 };
        Copper { nodes, currents, rows, ohms: ohms.to_vec(), henries: henries.to_vec(), lag }
    }
}

impl Device for Copper {
    fn load(&mut self, sim: &mut Sim) {
        let count = self.rows.len();
        let is_still = sim.is_dc();
        let initial = sim.takes_initial();
        for (i, row) in self.rows.iter().enumerate() {
            let own = i * count..(i + 1) * count;
            let ohms = &self.ohms[own.clone()];
            sim.matrix[row.leaves[0]] += 1.0;
            sim.matrix[row.leaves[1]] -= 1.0;
            let mut slope = 0.0;
            let mut henries: &[f64] = &[];
            if let Some(state) = row.flux.filter(|_| !is_still) {
                henries = &self.henries[own];
                let mut flux = 0.0;
                if !initial {
                    let mut left = sim.voltage(self.nodes[i + 1], self.nodes[0]);
                    for ((&current, l), r) in self.currents.iter().zip(henries).zip(ohms) {
                        flux += l * sim.x[current];
                        left -= r * sim.x[current];
                    }
                    flux -= self.lag * left;
                }
                sim.charge(state, flux);
                slope = sim.ag[0];
                let past = sim.history(state);
                sim.right[self.currents[i]] += past;
            }
            let all = 1.0 + slope * self.lag;
            sim.matrix[row.across[0]] += all;
            sim.matrix[row.across[1]] -= all;
            for (j, &entry) in row.others.iter().enumerate() {
                sim.matrix[entry] -= all * ohms[j] + slope * henries.get(j).unwrap_or(&0.0);
            }
        }
    }

    fn load_small(&self, _: &Sim, small: &mut SmallSignal) {
        let count = self.rows.len();
        for (i, row) in self.rows.iter().enumerate() {
            let lag = if row.flux.is_some() { self.lag } else { 0.0 };
            small.add(row.leaves[0], 1.0, 0.0);
            small.add(row.leaves[1], -1.0, 0.0);
            small.add(row.across[0], 1.0, lag);
            small.add(row.across[1], -1.0, -lag);
            for (j, &entry) in row.others.iter().enumerate() {
                let (ohms, henries) = (self.ohms[i * count + j], self.henries.get(i * count + j).unwrap_or(&0.0));
                small.add(entry, -ohms, -lag * ohms - henries);
            }
        }
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        match terminal {
            0 => -self.currents.iter().map(|&c| sim.x[c]).sum::<f64>(),
            _ => sim.x[self.currents[terminal - 1]],
        }
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        match terminal {
            0 => self.currents.iter().fold(Complex::default(), |sum, &c| sum - x[c]),
            _ => x[self.currents[terminal - 1]],
        }
    }
}
