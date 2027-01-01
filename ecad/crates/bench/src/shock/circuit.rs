//! Small circuits for what is over in a millionth of a second, and how they are solved.

use ecad_say::Said;
use crate::capacitor::Make;
use ecad_sim::{Error, Method, Samples, Simulation};
use ecad_spice::{Dialect, Netlist};
use std::fmt::Write;

/// From so many volts on it conducts, against so many ohms.
pub(crate) type Bend = (f64, f64);

/// Conducts nothing.
pub(crate) const NEVER: Bend = (f64::INFINITY, 1.0);
/// How round the bend of a diode is, in volts.
const ROUND: f64 = 0.05;

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Piece {
    Resistor(f64),
    /// Its value, how it is made, and its resistance and coil.
    Capacitor(f64, Make, f64, f64),
    /// With the resistance of its wire.
    Coil(f64, f64),
    /// What it does with a voltage from the first to the second node, and with one the other way.
    Clamp { up: Bend, down: Bend },
    /// Something far away that brings this voltage, against so many ohms. The second node is ground.
    Hold(f64, f64),
}

/// A piece between two nodes.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Joined {
    pub piece: Piece,
    pub from: String,
    pub to: String,
}

pub(crate) fn joined(piece: Piece, from: impl Into<String>, to: impl Into<String>) -> Joined {
    Joined { piece, from: from.into(), to: to.into() }
}

/// What a diode with a bend lets through at a voltage, in amperes.
pub(crate) fn through((volts, ohms): Bend, at: f64) -> f64 {
    if volts.is_infinite() {
        return 0.0;
    }
    let over = at - volts;
    (over + over.hypot(ROUND)) / 2.0 / ohms
}

/// Writes the pieces as text for a simulator.
pub(crate) fn write(pieces: &[Joined], out: &mut String) {
    for (i, Joined { piece, from, to }) in pieces.iter().enumerate() {
        let _ = match piece {
            Piece::Resistor(ohms) => writeln!(out, "R{i} {from} {to} {ohms:e}"),
            Piece::Capacitor(farads, make, ohms, henries) => writeln!(
                out,
                "L{i} {from} lx{i} {henries:e}\nR{i} lx{i} cx{i} {ohms:e}\nC{i} cx{i} {to} {}",
                make.write(*farads, &if to == "0" { format!("v(cx{i})") } else { format!("v(cx{i},{to})") })
            ),
            Piece::Coil(henries, ohms) => {
                writeln!(out, "L{i} {from} lx{i} {henries:e}\nR{i} lx{i} {to} {ohms:e}")
            }
            Piece::Hold(volts, ohms) => {
                writeln!(out, "V{i} hx{i} 0 {volts:e}\nR{i} hx{i} {from} {ohms:e}")
            }
            Piece::Clamp { up, down } => {
                let one = |(volts, ohms): Bend, a: &str, b: &str| {
                    let across = if b == "0" {
                        format!("v({a})")
                    } else if a == "0" {
                        format!("-v({b})")
                    } else {
                        format!("v({a},{b})")
                    };
                    let over = format!("({across}-{volts:e})");
                    format!("{:e}*({over}+sqrt({over}*{over}+{:e}))", 0.5 / ohms, ROUND * ROUND)
                };
                let ways = [(up, from, to, ""), (down, to, from, "-")];
                let ways = ways.iter().filter(|w| w.0.0.is_finite());
                let sum: String = ways.map(|(bend, a, b, sign)| format!("{}{}", if sign.is_empty() { "+" } else { sign }, one(**bend, a, b))).collect();
                match sum.is_empty() {
                    true => Ok(()),
                    false => writeln!(out, "B{i} {from} {to} I={}", sum.trim_start_matches('+')),
                }
            }
        };
    }
}

/// What came out over time.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub times: Vec<f64>,
    /// For each node and each element that was asked for.
    pub volts: Vec<Vec<f64>>,
    pub amps: Vec<Vec<f64>>,
}

/// Lets a circuit run from rest on, for so many seconds.
pub(crate) fn solve(text: &str, seconds: f64, volts: &[&str], amps: &[&str]) -> Result<Run, Said> {
    let step = seconds / 500.0;
    let text = format!("{text}.options rshunt=1e9\n.tran {step:e} {seconds:e} 0 {step:e}\n.end\n");
    let netlist = Netlist::parse(&text, Dialect::LTSPICE_PSPICE).map_err(|e| Said::name(e.to_string()))?;
    let mut simulation = Simulation::new(&netlist).map_err(|e| e.said())?;
    let options = simulation.options_mut();
    options.method = Method::Gear;
    // Thousands of volts for some nanoseconds: nobody needs a millionth of one.
    (options.vntol, options.abstol, options.reltol) = (1e-4, 1e-6, 2e-3);
    let mut probes = Vec::new();
    for node in volts.iter().filter(|n| **n != "0") {
        probes.push(simulation.voltage(node).ok_or_else(|| Said::name(format!("no node {node}")))?);
    }
    for name in amps {
        probes.push(simulation.current(name).ok_or_else(|| Said::name(format!("no element {name}")))?);
    }
    let analysis = netlist.analyses().map_err(|e| Said::name(e.to_string()))?;
    let analysis = analysis.into_iter().next().ok_or(Said::same("no analysis"))?;
    let results = match simulation.run(&analysis, &probes, &mut |_| true) {
        Ok(results) => results,
        Err(Error::Partly(why, _)) => return Err(why.said()),
        Err(why) => return Err(why.said()),
    };
    let mut samples = results.samples.into_iter().map(|s| match s {
        Samples::Real(values) => values,
        Samples::Complex(_) => Vec::new(),
    });
    let times = results.axis;
    let nothing = vec![0.0; times.len()];
    let mut next = |name: &&str| match *name {
        "0" => nothing.clone(),
        _ => samples.next().unwrap_or_default(),
    };
    let volts = volts.iter().map(&mut next).collect();
    let amps = amps.iter().map(&mut next).collect();
    Ok(Run { times, volts, amps })
}
