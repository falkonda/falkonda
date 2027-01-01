//! Small circuits at a plug that save what is behind it. They are tried in the same simulation as the mishaps.

use crate::element::{Curve, Does, Element, End};
use crate::input::NOBODY;
use crate::three;
use ecad_board::NetId;

/// The part of a node that is only there with such a circuit.
pub(crate) const NEW: u32 = u32::MAX - 1;

/// A transistor for the plus line: its name, the voltages that it bears between drain and source and at its gate, what it
/// carries, what it resists, its footprint, and about what it costs in cents.
struct Fet {
    name: &'static str,
    volts: f64,
    gate: f64,
    amps: f64,
    ohms: f64,
    footprint: &'static str,
    cents: f64,
}

const FETS: [Fet; 4] = [
    Fet { name: "AO3401A", volts: 30.0, gate: 12.0, amps: 3.0, ohms: 0.06, footprint: "Package_TO_SOT_SMD:SOT-23", cents: 5.0 },
    Fet { name: "AO3407A", volts: 30.0, gate: 20.0, amps: 3.0, ohms: 0.07, footprint: "Package_TO_SOT_SMD:SOT-23", cents: 6.0 },
    Fet { name: "SI2309CDS", volts: 60.0, gate: 20.0, amps: 1.0, ohms: 0.45, footprint: "Package_TO_SOT_SMD:SOT-23", cents: 15.0 },
    Fet { name: "AOD409", volts: 60.0, gate: 20.0, amps: 8.0, ohms: 0.055, footprint: "Package_TO_SOT_SMD:TO-252-2", cents: 30.0 },
];
/// A gate has to have so much to spare.
const GATE: f64 = 0.9;
/// Zener diodes that are sold, in volts, with five in a hundred up and down.
const ZENERS: [f64; 22] =
    [3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1, 10.0, 11.0, 12.0, 13.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0];
/// What the transistor behind the zener diode needs on top.
const BASE: f64 = 0.65;
/// Voltages that diodes for surges are made for.
const SURGE: [f64; 14] = [5.0, 6.0, 6.5, 7.5, 9.0, 10.0, 12.0, 13.0, 15.0, 18.0, 24.0, 28.0, 33.0, 48.0];
/// Fuses that come back by themselves: what they hold, and the voltage up to which they do so, in a size of 1812.
const FUSES: [(f64, f64); 6] = [(0.2, 60.0), (0.5, 60.0), (0.75, 33.0), (1.1, 33.0), (1.5, 24.0), (2.0, 16.0)];
/// Resistors for a line.
pub(crate) const LINES: [f64; 5] = [330.0, 1e3, 2.2e3, 4.7e3, 10e3];

/// What a circuit does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// A Schottky diode in the plus line.
    Diode,
    /// Transistors in the plus line, which close when it comes the wrong way round, or higher than so many volts.
    Switch { back: bool, over: Option<f64> },
    /// A fuse that comes back, and a diode behind it that makes it trip.
    Fuse { holds: f64, diode: f64 },
    /// Only the fuse, for a supply that the board gives to others.
    Limit { holds: f64 },
    /// A resistor in a line of a signal.
    Line { ohms: f64 },
}

/// Where a part of it goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// In the line.
    In,
    /// From the line behind it to ground.
    Across,
    /// The transistor that holds back what comes the wrong way round, nearest to the plug.
    Back,
    /// The one that closes when it gets too high.
    Over,
    /// From the gates to ground.
    Gate,
    /// Holds the gates: a zener diode.
    GateZener,
    /// Closes the transistor, with the resistor at its base, its zener diode, and the resistor before that.
    Off,
    OffZener,
    OffBase,
    OffLine,
}

/// A part to buy.
#[derive(Clone, PartialEq, Debug)]
pub struct Bought {
    pub spot: Spot,
    pub symbol: &'static str,
    pub value: String,
    pub footprint: &'static str,
    /// About what one costs in small numbers, in cents.
    pub cents: f64,
}

/// A circuit at a plug.
#[derive(Clone, PartialEq, Debug)]
pub struct Fix {
    pub kind: Kind,
    /// The nets at the plug that go through one of it each.
    pub nets: Vec<NetId>,
    /// Of each of them.
    pub bought: Vec<Bought>,
}

/// What a plug has to do on a good day and on a bad one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Needs {
    /// The highest voltage that is right.
    pub volts: f64,
    /// The highest one that may come.
    pub most: f64,
    pub amps: f64,
}

fn resistor(spot: Spot, ohms: f64) -> Bought {
    let value = if ohms >= 1e3 { format!("{}k", three(ohms / 1e3)) } else { three(ohms) };
    Bought { spot, symbol: "Device:R", value, footprint: "Resistor_SMD:R_0603_1608Metric", cents: 0.5 }
}

impl Fix {
    fn cost(&self) -> f64 {
        self.nets.len() as f64 * self.bought.iter().map(|b| b.cents).sum::<f64>()
    }

    /// About what all its parts cost, in cents.
    pub fn cents(&self) -> f64 {
        self.cost()
    }

    /// What it costs, and what it takes: a diode eats 0.4 V, which is a tenth of a battery and nothing at 24 V. In cents.
    pub(crate) fn worth(&self, volts: f64) -> f64 {
        self.cost() + if self.kind == Kind::Diode { 40.0 / volts.max(1.0) } else { 0.0 }
    }

    fn diode(nets: &[NetId], n: Needs) -> Option<Fix> {
        let (value, cents) = match n.most {
            v if v <= 36.0 => ("SS34", 4.0),
            v if v <= 54.0 => ("SS36", 5.0),
            _ => return None,
        };
        // It takes about 0.4 V, and gets hot.
        (n.amps <= 2.0).then(|| Fix {
            kind: Kind::Diode,
            nets: nets.to_vec(),
            bought: vec![Bought { spot: Spot::In, symbol: "Device:D_Schottky", value: value.to_owned(), footprint: "Diode_SMD:D_SMA", cents }],
        })
    }

    fn switch(nets: &[NetId], n: Needs, back: bool, over: bool) -> Option<Fix> {
        // Behind one that closes in time no more than the right voltage comes to the gate.
        let at_gate = if over { 1.3 * n.volts } else { n.most.max(n.volts) };
        let fits = |f: &&Fet| f.volts >= 1.1 * n.most && f.amps >= n.amps && n.amps * n.amps * f.ohms < 0.4 && f.gate * GATE >= 4.0;
        let fet = FETS.iter().filter(fits).find(|f| f.gate * GATE >= at_gate).or_else(|| FETS.iter().find(fits))?;
        let trips = match over {
            true => Some(ZENERS.iter().copied().find(|z| 0.95 * z + BASE >= 1.05 * n.volts)?),
            false => None,
        };
        let symbol = if fet.footprint.ends_with("SOT-23") { "Transistor_FET:Q_PMOS_GSD" } else { "Transistor_FET:Q_PMOS_GDS" };
        let one = |spot| Bought { spot, symbol, value: fet.name.to_owned(), footprint: fet.footprint, cents: fet.cents };
        let zener = |spot, volts: f64| {
            let value = format!("BZT52C{}", if volts < 10.0 { format!("{volts:.1}").replace('.', "V") } else { three(volts) });
            Bought { spot, symbol: "Device:D_Zener", value, footprint: "Diode_SMD:D_SOD-123", cents: 2.0 }
        };
        let mut bought = Vec::new();
        bought.extend(back.then(|| one(Spot::Back)));
        bought.extend(over.then(|| one(Spot::Over)));
        bought.push(resistor(Spot::Gate, 47e3));
        bought.extend((fet.gate * GATE < at_gate).then(|| zener(Spot::GateZener, 10.0)));
        if let Some(volts) = trips {
            let off = Bought { spot: Spot::Off, symbol: "Transistor_BJT:Q_PNP_BEC", value: "MMBT3906".to_owned(), footprint: "Package_TO_SOT_SMD:SOT-23", cents: 1.5 };
            let off = if n.most > 36.0 { Bought { value: "MMBT5401".to_owned(), cents: 2.5, ..off } } else { off };
            bought.extend([off, zener(Spot::OffZener, volts), resistor(Spot::OffBase, 10e3), resistor(Spot::OffLine, 4.7e3)]);
        }
        Some(Fix { kind: Kind::Switch { back, over: trips.map(|z| z + BASE) }, nets: nets.to_vec(), bought })
    }

    fn fuse(nets: &[NetId], n: Needs) -> Option<Fix> {
        let fuse = FUSES.iter().find(|f| f.0 >= 1.3 * n.amps && f.1 >= n.most)?;
        let diode = SURGE.iter().copied().find(|v| *v >= 0.98 * n.volts)?;
        Some(Fix {
            kind: Kind::Fuse { holds: fuse.0, diode },
            nets: nets.to_vec(),
            bought: vec![
                ptc(*fuse),
                Bought { spot: Spot::Across, symbol: "Device:D_Zener", value: format!("SMBJ{diode:.1}A").replace(".0A", if diode < 10.0 { ".0A" } else { "A" }), footprint: "Diode_SMD:D_SMB", cents: 6.0 },
            ],
        })
    }

    /// For a supply that the board gives to something else.
    pub(crate) fn limit(net: NetId, volts: f64, amps: f64) -> Option<Fix> {
        let fuse = FUSES.iter().find(|f| f.0 >= 1.3 * amps && f.1 >= volts)?;
        Some(Fix { kind: Kind::Limit { holds: fuse.0 }, nets: vec![net], bought: vec![ptc(*fuse)] })
    }

    /// For lines of slow signals.
    pub(crate) fn line(nets: &[NetId], ohms: f64) -> Fix {
        Fix { kind: Kind::Line { ohms }, nets: nets.to_vec(), bought: vec![resistor(Spot::In, ohms)] }
    }

    /// All that could help at the supplies of a plug, the cheapest first.
    pub(crate) fn all(nets: &[NetId], n: Needs) -> Vec<Fix> {
        let mut out: Vec<Fix> = [
            Fix::switch(nets, n, true, false),
            Fix::diode(nets, n),
            Fix::fuse(nets, n),
            Fix::switch(nets, n, false, true),
            Fix::switch(nets, n, true, true),
        ].into_iter().flatten().collect();
        out.sort_by(|a, b| a.cost().total_cmp(&b.cost()));
        out
    }

    /// The circuit between the plug, which is then at the node `k`, and its net. Fuses by their places in it, and that of
    /// the diode that makes one trip.
    pub(crate) fn elements(&self, k: u8, net: NetId) -> (Vec<Element>, Vec<(usize, f64)>, Option<usize>) {
        let (plug, board) = (End::Inside(NEW, 4 * k), End::Net(net));
        let (middle, gate, base) = (End::Inside(NEW, 4 * k + 1), End::Inside(NEW, 4 * k + 2), End::Inside(NEW, 4 * k + 3));
        let one = |does, ends: &[End]| Element { part: NOBODY, does, ends: ends.to_vec() };
        let ohms = |ohms| Does::Resistor { ohms };
        match self.kind {
            Kind::Diode => (vec![one(Does::Diode(Curve::Schottky), &[plug, board])], Vec::new(), None),
            Kind::Line { ohms: value } => (vec![one(ohms(value), &[plug, board])], Vec::new(), None),
            Kind::Limit { holds } => (vec![one(ohms(0.15 / holds), &[plug, board])], vec![(0, holds)], None),
            Kind::Fuse { holds, diode } => {
                let trips = crate::guard::read(&format!("SMBJ{diode:.1}A")).0;
                (vec![one(ohms(0.15 / holds), &[plug, board]), one(Does::Diode(Curve::Zener(trips)), &[End::Ground, board])], vec![(0, holds)], Some(1))
            }
            Kind::Switch { back, over } => {
                let fet = FETS.iter().find(|f| self.bought.iter().any(|b| b.value == f.name)).unwrap_or(&FETS[0]);
                let does = Does::Field { is_n: false, starts: 1.0, ohms: fet.ohms };
                // Both have their sources in the middle, so that one holds what comes back and the other what comes too high.
                let source = match (back, over.is_some()) {
                    (true, true) => middle,
                    (true, false) => board,
                    _ => plug,
                };
                let mut out = vec![one(ohms(47e3), &[gate, End::Ground])];
                if back {
                    out.push(one(does, &[plug, gate, source]));
                }
                if let Some(over) = over {
                    out.push(one(does, &[board, gate, source]));
                    let zener = End::Inside(NEW + 1, k);
                    out.extend([
                        one(Does::Bipolar { is_npn: false }, &[gate, base, source]),
                        one(ohms(10e3), &[source, base]),
                        one(ohms(4.7e3), &[base, zener]),
                        one(Does::Diode(Curve::Zener(over - BASE)), &[End::Ground, zener]),
                    ]);
                }
                if self.bought.iter().any(|b| b.spot == Spot::GateZener) {
                    out.push(one(Does::Diode(Curve::Zener(10.0)), &[gate, source]));
                }
                (out, Vec::new(), None)
            }
        }
    }

    /// What it is, in a few words for a list.
    pub fn says(&self) -> String {
        match self.kind {
            Kind::Diode => format!("a diode {} in the plus line, which takes about 0.4 V", self.bought[0].value),
            Kind::Switch { back: true, over: None } => format!("a transistor {} in the plus line, which closes if it comes the wrong way round", self.bought[0].value),
            Kind::Switch { back, over } => {
                let volts = three(over.unwrap_or_default());
                let what = if back { "if it comes the wrong way round or above" } else { "above" };
                let fets = self.bought.iter().filter(|b| matches!(b.spot, Spot::Back | Spot::Over)).count();
                let count = if fets == 2 { "two transistors" } else { "a transistor" };
                format!("{count} {} in the plus line and five small parts, which cut off {what} about {volts} V", self.bought[0].value)
            }
            Kind::Fuse { holds, .. } => format!("a fuse of {} that comes back (PTC), and a diode {} behind it", crate::amps(holds), self.bought[1].value),
            Kind::Limit { holds } => format!("a fuse of {} that comes back (PTC) in the supply that goes out", crate::amps(holds)),
            Kind::Line { ohms } => format!("{} in {}", if ohms >= 1e3 { format!("{} kΩ", three(ohms / 1e3)) } else { format!("{} Ω", three(ohms)) }, if self.nets.len() == 1 { "the line" } else { "each line" }),
        }
    }
}

fn ptc((holds, volts): (f64, f64)) -> Bought {
    Bought { spot: Spot::In, symbol: "Device:Polyfuse", value: format!("PTC {} {volts:.0}V", crate::amps(holds).replace(' ', "")), footprint: "Fuse:Fuse_1812_4532Metric", cents: 8.0 }
}
