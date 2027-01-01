//! What joins digital parts and voltages. The digital parts themselves are in [`crate::logic`].

use super::{Device, Setup, into};
use crate::matrix::{Complex, Entry};
use crate::state::{Sim, SmallSignal};
use ecad_spice::{Band, Drive, Element, Level, Part, Sense};

/// How far past a threshold a step may end, as a part of what the band is wide, and in volts.
const PAST: f64 = 0.005;
/// Crossings are not looked for more closely than this, in seconds.
const CLOSE: f64 = 1e-12;

/// Reads a voltage.
#[derive(Clone)]
pub struct Reader {
    /// The voltage, and the low and the high supply.
    nodes: [usize; 3],
    sense: Sense,
    net: usize,
    driver: usize,
    /// The band it is in.
    band: usize,
    /// The voltage at the last final moment.
    last: f64,
}

impl Reader {
    pub fn new(setup: &mut Setup, element: &Element, sense: &Sense) -> Reader {
        let nodes = [element.nodes[0], element.nodes[1], element.nodes[2]];
        let net = setup.net(element.nodes[3]);
        let driver = setup.world.add_driver(net);
        Reader { nodes, sense: sense.clone(), net, driver, band: 0, last: 0.0 }
    }

    /// The voltage as the bands count it.
    fn value(&self, sim: &Sim) -> f64 {
        let [a, low, high] = self.nodes;
        let volts = sim.voltage(a, low);
        if !self.sense.is_part {
            return volts;
        }
        let supply = sim.voltage(high, low);
        // Without a supply everything is low.
        if supply > 0.1 { volts / supply } else { 0.0 }
    }

    /// The band for a voltage, coming from the present one.
    fn find(&self, value: f64) -> usize {
        let bands = &self.sense.bands;
        let holds = |band: &Band| (band.from..=band.to).contains(&value);
        let order = (0..bands.len()).map(|step| (self.band + step) % bands.len());
        order.into_iter().find(|&at| holds(&bands[at])).unwrap_or(self.band)
    }

    fn say(&mut self, sim: &mut Sim) {
        if let Some(level) = self.sense.bands.get(self.band).and_then(|band| band.level) {
            sim.world.say(self.net, self.driver, level);
        }
    }
}

impl Device for Reader {
    fn load(&mut self, sim: &mut Sim) {
        if sim.is_dc() && !self.sense.bands.is_empty() {
            let value = self.value(sim);
            self.band = self.find(value);
            // At rest nothing comes from anywhere.
            if self.sense.bands[self.band].level.is_none() {
                let bands = &self.sense.bands;
                let is_sure = |b: &Band| b.level.is_some() && value >= b.from && value <= b.to;
                self.band = bands.iter().position(is_sure).unwrap_or(self.band);
            }
            self.say(sim);
        }
    }

    fn load_small(&self, _: &Sim, _: &mut SmallSignal) {}

    fn accept(&mut self, sim: &mut Sim) {
        if self.sense.bands.is_empty() {
            return;
        }
        self.last = self.value(sim);
        self.band = self.find(self.last);
        self.say(sim);
    }

    /// Ends the step where the level changes.
    fn limit_step(&self, sim: &Sim, step: &mut f64) {
        let tried = sim.deltas[0];
        if self.sense.bands.is_empty() || tried <= CLOSE {
            return;
        }
        let value = self.value(sim);
        let next = self.find(value);
        let (band, was) = (&self.sense.bands[next], &self.sense.bands[self.band]);
        if next == self.band || band.level.is_none() || band.level == was.level {
            return;
        }
        let change = value - self.last;
        // It is there as soon as it is in the new band and out of the old one.
        let edge = if change > 0.0 { band.from.max(was.to) } else { band.to.min(was.from) };
        let width = (band.to - band.from).abs().min((was.to - was.from).abs()).min(1.0);
        let past = PAST * width.max(0.1);
        if (value - edge).abs() <= past || change == 0.0 {
            return;
        }
        let part = (edge - self.last + 0.5 * past * change.signum()) / change;
        if (0.0..0.9).contains(&part) {
            *step = step.min((part * tried).max(CLOSE));
        }
    }

    fn current(&self, _: &Sim, _: usize) -> f64 {
        0.0
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, _: &[Complex], _: usize) -> Complex {
        Complex::default()
    }
}

/// Makes a voltage.
#[derive(Clone)]
pub struct Driver {
    nodes: [usize; 3],
    /// The entries of the first node with each of the three, and of the other two with it.
    entries: [[Entry; 2]; 3],
    diagonals: [Entry; 3],
    drive: Drive,
    net: usize,
    level: Level,
    /// Conductances to the low and the high supply, and a voltage above the low one: before the last
    /// change and after it.
    from: [f64; 3],
    to: [f64; 3],
    start: f64,
    length: f64,
}

impl Driver {
    pub fn new(setup: &mut Setup, element: &Element, drive: &Drive) -> Driver {
        let nodes = [element.nodes[0], element.nodes[1], element.nodes[2]];
        let net = setup.net(element.nodes[3]);
        let mut at = |row, column| setup.entries.at(row, column);
        let entries = nodes.map(|node| [at(nodes[0], node), at(node, nodes[0])]);
        let diagonals = nodes.map(|node| at(node, node));
        let mut driver = Driver {
            nodes,
            entries,
            diagonals,
            drive: drive.clone(),
            net,
            level: Level::Unknown,
            from: [0.0; 3],
            to: [0.0; 3],
            start: 0.0,
            length: 0.0,
        };
        driver.to = driver.aim(Level::Unknown).0;
        driver.from = driver.to;
        driver
    }

    /// The conductances and the voltage for a level, and how long it takes to get there.
    fn aim(&self, level: Level) -> ([f64; 3], f64) {
        match &self.drive {
            Drive::Divider(states) => {
                let find = |level| states.iter().find(|(other, ..)| *other == level);
                let state = find(level).or_else(|| find(Level::Unknown)).or(states.first());
                state.map_or(([0.0; 3], 0.0), |(_, time, [low, high])| {
                    ([1.0 / low, 1.0 / high, 0.0], *time)
                })
            }
            Drive::Source { volts, times, ohms } => match level {
                Level::Low => ([1.0 / ohms[0], 0.0, volts[0]], times[1]),
                Level::High => ([1.0 / ohms[1], 0.0, volts[1]], times[0]),
                Level::Unknown => ([1.0 / ohms[0], 0.0, volts[2]], times[0].min(times[1])),
                Level::Open => ([0.0, 0.0, volts[2]], 0.0),
            },
        }
    }

    fn values(&self, time: f64) -> [f64; 3] {
        let part = if self.length > 0.0 { (time - self.start) / self.length } else { 1.0 };
        let part = part.clamp(0.0, 1.0);
        if part >= 1.0 {
            return self.to;
        }
        if matches!(self.drive, Drive::Source { .. }) {
            let blend = |at: usize| self.from[at] + part * (self.to[at] - self.from[at]);
            return [blend(0), blend(1), blend(2)];
        }
        // Resistances go by equal factors in equal times.
        let blend = |at: usize| {
            let (from, to) = (self.from[at].max(1e-15), self.to[at].max(1e-15));
            from * (to / from).powf(part)
        };
        [blend(0), blend(1), 0.0]
    }

    fn present(&self, sim: &Sim) -> [f64; 3] {
        // A change at this very moment counts from here on.
        if sim.is_dc() { self.to } else { self.values(sim.time) }
    }
}

impl Device for Driver {
    fn load(&mut self, sim: &mut Sim) {
        if sim.is_dc() {
            self.level = sim.world.level(self.net);
            self.to = self.aim(self.level).0;
            self.from = self.to;
            self.length = 0.0;
        }
        let [low, high, volts] = self.present(sim);
        for (side, conductance) in [(1, low), (2, high)] {
            let matrix = &mut sim.matrix;
            matrix[self.diagonals[0]] += conductance;
            matrix[self.diagonals[side]] += conductance;
            matrix[self.entries[side][0]] -= conductance;
            matrix[self.entries[side][1]] -= conductance;
        }
        let current = low * volts * sim.source_factor;
        sim.right[self.nodes[0]] += current;
        sim.right[self.nodes[1]] -= current;
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        let [low, high, _] = self.present(sim);
        for (side, conductance) in [(1, low), (2, high)] {
            small.add(self.diagonals[0], conductance, 0.0);
            small.add(self.diagonals[side], conductance, 0.0);
            small.add(self.entries[side][0], -conductance, 0.0);
            small.add(self.entries[side][1], -conductance, 0.0);
        }
    }

    fn current(&self, sim: &Sim, terminal: usize) -> f64 {
        let [low, high, volts] = self.present(sim);
        let to_low = low * (sim.voltage(self.nodes[0], self.nodes[1]) - volts);
        let to_high = high * sim.voltage(self.nodes[0], self.nodes[2]);
        match terminal {
            0 => to_low + to_high,
            1 => -to_low,
            2 => -to_high,
            _ => 0.0,
        }
    }

    fn small_current(&self, sim: &Sim, _: &SmallSignal, x: &[Complex], terminal: usize) -> Complex {
        let [low, high, _] = self.present(sim);
        let to = |side: usize, conductance: f64| {
            Complex::from(conductance) * (x[self.nodes[0]] - x[self.nodes[side]])
        };
        let (to_low, to_high) = (to(1, low), to(2, high));
        match terminal {
            0 => to_low + to_high,
            _ => into(terminal, to_low),
        }
    }

    /// Begins to change if the level did.
    fn respond(&mut self, sim: &mut Sim) {
        let level = sim.world.level(self.net);
        if level == self.level {
            return;
        }
        self.level = level;
        self.from = self.values(sim.time);
        let (to, length) = self.aim(level);
        (self.to, self.start, self.length) = (to, sim.time, length);
        sim.breaks.now(sim.time);
        sim.breaks.add(sim.time + length, sim.time);
    }
}

/// Digital nodes that no voltage is on. They show the level as a voltage between their supplies, or of
/// 0 and 1 V.
#[derive(Clone)]
pub struct Show {
    nets: Vec<Shown>,
}

#[derive(Clone)]
struct Shown {
    net: usize,
    node: usize,
    diagonal: Entry,
    /// The low and the high supply with their entries.
    supply: Option<[(usize, Entry); 2]>,
}

impl Show {
    pub fn new(setup: &mut Setup) -> Show {
        let mut nets = Vec::new();
        for (net, node, supply) in setup.shown.clone() {
            let diagonal = setup.entries.at(node, node);
            let supply = supply.map(|both| both.map(|to| (to, setup.entries.at(node, to))));
            nets.push(Shown { net, node, diagonal, supply });
        }
        Show { nets }
    }

    fn part(sim: &Sim, net: usize) -> f64 {
        match sim.world.level(net) {
            Level::Low => 0.0,
            Level::High => 1.0,
            _ => 0.5,
        }
    }
}

impl Device for Show {
    fn load(&mut self, sim: &mut Sim) {
        for shown in &self.nets {
            let part = Show::part(sim, shown.net);
            sim.matrix[shown.diagonal] += 1.0;
            match shown.supply {
                Some([(_, low), (_, high)]) => {
                    sim.matrix[low] -= 1.0 - part;
                    sim.matrix[high] -= part;
                }
                None => sim.right[shown.node] += part,
            }
        }
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        for shown in &self.nets {
            let part = Show::part(sim, shown.net);
            small.add(shown.diagonal, 1.0, 0.0);
            if let Some([(_, low), (_, high)]) = shown.supply {
                small.add(low, part - 1.0, 0.0);
                small.add(high, -part, 0.0);
            }
        }
    }

    fn current(&self, _: &Sim, _: usize) -> f64 {
        0.0
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, _: &[Complex], _: usize) -> Complex {
        Complex::default()
    }
}

/// A gate. It works in the world of levels, not here.
#[derive(Clone)]
pub struct Silent;

impl Device for Silent {
    fn load(&mut self, _: &mut Sim) {}
    fn load_small(&self, _: &Sim, _: &mut SmallSignal) {}
    fn current(&self, _: &Sim, _: usize) -> f64 {
        0.0
    }
    fn small_current(&self, _: &Sim, _: &SmallSignal, _: &[Complex], _: usize) -> Complex {
        Complex::default()
    }
}

pub(crate) fn part(setup: &mut Setup, element: &Element, part: &Part) -> Box<dyn Device> {
    match part {
        Part::Sense(sense) => Box::new(Reader::new(setup, element, sense)),
        Part::Drive(drive) => Box::new(Driver::new(setup, element, drive)),
        Part::Gate(gate) => {
            let nets: Vec<usize> = element.nodes[..gate.inputs + gate.outputs]
                .iter()
                .map(|node| setup.net(*node))
                .collect();
            let (inputs, outputs) = nets.split_at(gate.inputs);
            let nodes = &element.nodes[gate.inputs..gate.inputs + gate.outputs];
            let is_open = |node: &usize| setup.circuit.nodes[*node] == "$d_nc";
            let outputs: Vec<Option<usize>> =
                outputs.iter().zip(nodes).map(|(net, node)| (!is_open(node)).then_some(*net)).collect();
            if let [power, ground] = element.nodes[gate.inputs + gate.outputs..] {
                for net in &nets {
                    setup.shown[*net].2.get_or_insert([ground, power]);
                }
            }
            setup.world.add_gate(gate, inputs, &outputs);
            Box::new(Silent)
        }
    }
}
