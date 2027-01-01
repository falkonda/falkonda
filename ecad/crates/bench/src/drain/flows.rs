//! Follows the currents of a circuit back to its battery.
//!
//! All that a battery gives goes to ground in the end. So whatever leads a current to ground is what takes it,
//! and the only question is how many amperes of the battery one of its amperes is. Behind a linear regulator
//! that is one, behind one that switches it is less or more, by what goes in and comes out there.

use std::collections::HashMap;

/// An element of the circuit with the mean current into each of its terminals.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Branch {
    /// Its nodes. Ground is 0.
    pub ends: Vec<usize>,
    pub amps: Vec<f64>,
    pub is: Is,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Is {
    /// What comes in goes on.
    Plain,
    /// It only keeps charge for later.
    Store,
    Battery,
    /// Brings no power although it seems to come from ground, or takes none.
    Nothing,
    /// The input of a regulator, and its output. The number says which one.
    In(usize),
    Out(usize),
}

/// How many amperes of the battery one ampere is.
pub(crate) struct Gains {
    nodes: Vec<f64>,
    outs: HashMap<usize, f64>,
}

/// Less than this is what the solver leaves over.
const NONE: f64 = 1e-13;

impl Gains {
    /// `idle` is what regulators take for themselves.
    pub fn of(count: usize, all: &[Branch], idle: &HashMap<usize, f64>) -> Gains {
        let mut gains = Gains { nodes: vec![0.0; count], outs: HashMap::new() };
        // What comes into each node, and from which branch.
        let mut into: Vec<Vec<(f64, usize)>> = vec![Vec::new(); count];
        for (i, b) in all.iter().enumerate() {
            if matches!(b.is, Is::Store | Is::Nothing | Is::In(_)) {
                continue;
            }
            for (&node, &amps) in b.ends.iter().zip(&b.amps) {
                if node != 0 && amps < -NONE {
                    into[node].push((-amps, i));
                }
            }
        }
        // Each round goes one part further from the battery.
        for _ in 0..count.clamp(20, 400) {
            for (i, b) in all.iter().enumerate() {
                let Is::In(k) = b.is else { continue };
                let taken: f64 = b.amps.iter().filter(|a| **a > 0.0).sum();
                let own = idle.get(&k).copied().unwrap_or(0.0).min(taken);
                let out = all.iter().find(|o| o.is == Is::Out(k));
                let given = out.map_or(0.0, |o| o.amps.iter().filter(|a| **a > 0.0).sum::<f64>());
                let share = if given > NONE { (taken - own) / given } else { 0.0 };
                let gain = gains.feeds(&all[i]) * share;
                gains.outs.insert(k, gain);
            }
            let mut most: f64 = 0.0;
            for node in 1..count {
                let sum: f64 = into[node].iter().map(|n| n.0).sum();
                if sum <= NONE {
                    continue;
                }
                let new = into[node].iter().map(|(amps, i)| amps * gains.gives(&all[*i])).sum::<f64>() / sum;
                most = most.max((new - gains.nodes[node]).abs());
                gains.nodes[node] = new;
            }
            if most < 1e-6 {
                break;
            }
        }
        gains
    }

    pub fn at(&self, node: usize) -> f64 {
        if node == 0 { 0.0 } else { self.nodes[node] }
    }

    /// Of what flows into a branch.
    pub fn feeds(&self, b: &Branch) -> f64 {
        let own = b.ends.iter().zip(&b.amps).filter(|(_, a)| **a > NONE);
        let (sum, gain) = own.fold((0.0, 0.0), |s, (n, a)| (s.0 + a, s.1 + a * self.at(*n)));
        if sum > 0.0 { gain / sum } else { 0.0 }
    }

    /// Of what comes out of it.
    fn gives(&self, b: &Branch) -> f64 {
        match b.is {
            Is::Battery => 1.0,
            Is::Out(k) => self.outs.get(&k).copied().unwrap_or(0.0),
            _ => self.feeds(b),
        }
    }
}

/// What a branch leads to ground, in amperes there.
pub(crate) fn sinks(b: &Branch) -> f64 {
    if b.is != Is::Plain {
        return 0.0;
    }
    let to: f64 = b.ends.iter().zip(&b.amps).filter(|(n, _)| **n == 0).map(|(_, a)| -a).sum();
    to.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two(a: usize, b: usize, amps: f64, is: Is) -> Branch {
        Branch { ends: vec![a, b], amps: vec![amps, -amps], is }
    }

    /// A battery, a diode, a converter that makes 100 mA out of 60 and takes 1 for itself, and behind it a
    /// linear regulator with a lamp.
    #[test]
    fn currents_are_followed_back() {
        let all = [
            two(1, 0, -0.061, Is::Battery),
            two(1, 2, 0.061, Is::Plain),
            two(2, 0, 0.061, Is::In(7)),
            two(0, 3, 0.1, Is::Out(7)),
            two(3, 0, 0.08, Is::Plain),
            two(3, 0, 0.02, Is::In(8)),
            two(0, 4, 0.02, Is::Out(8)),
            two(4, 5, 0.02, Is::Plain),
            two(5, 0, 0.02, Is::Plain),
            // A capacitor that is filled meanwhile takes nothing in the end.
            two(3, 0, 0.003, Is::Store),
        ];
        let gains = Gains::of(6, &all, &HashMap::from([(7, 0.001)]));
        assert!((gains.at(2) - 1.0).abs() < 1e-9);
        assert!((gains.at(3) - 0.6).abs() < 1e-9);
        assert!((gains.feeds(&all[8]) - 0.6).abs() < 1e-9);
        let sum: f64 = all.iter().map(|b| sinks(b) * gains.feeds(b)).sum();
        assert!((sum + 0.001 - 0.061).abs() < 1e-9);
    }
}
