//! What the digital parts of a circuit say, and what they will say.
//!
//! Time goes from event to event here. A step of the voltages never goes past the next event, so
//! nothing has to be taken back: what comes from a voltage is known when the step is final, and what
//! comes of it begins there.

use ecad_spice::{Clock, Does, Gate, LETTERS, Level, Levels, Takes};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// Of two that drive a node, the one wins whose resistance is so many times less (PSpice's
/// `DIGOVRDRV`), and one with more than these ohms drives nothing (`DIGDRVZ`).
const STRONGER: f64 = 3.0;
const OPEN: f64 = 20e3;
/// How many events may follow each other without a delay.
const MOST: usize = 100_000;

#[derive(Clone, Default)]
pub struct World {
    nets: Vec<Net>,
    gates: Vec<State>,
    queue: BinaryHeap<Reverse<Event>>,
    /// Gates that wait to be calculated, and whether they do.
    waiting: Vec<usize>,
    /// Whether delays count. At rest they don't.
    is_running: bool,
    /// How often the state at rest changed since the search for it began.
    turns: usize,
    /// When gates ran in a circle without a delay.
    pub circles: Option<f64>,
}

#[derive(Clone, Default)]
struct Net {
    level: Level,
    drivers: Vec<Signal>,
    readers: Vec<usize>,
    farads: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Signal {
    level: Level,
    ohms: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Event {
    time: f64,
    gate: usize,
    output: usize,
}

impl Eq for Event {}

impl PartialOrd for Event {
    fn partial_cmp(&self, other: &Event) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Event {
    fn cmp(&self, other: &Event) -> std::cmp::Ordering {
        let rest = (self.gate, self.output).cmp(&(other.gate, other.output));
        self.time.total_cmp(&other.time).then(rest)
    }
}

#[derive(Clone)]
struct State {
    gate: Gate,
    inputs: Vec<usize>,
    outputs: Vec<Output>,
    /// The inputs as they were when it was calculated last.
    before: Vec<Level>,
    /// When each input went high and low.
    changes: Vec<[f64; 2]>,
    /// What the bits of a flip-flop hold.
    holds: Vec<Level>,
    /// What a rule remembers, and its inputs as they were.
    letters: [u32; LETTERS],
    last: Option<Vec<bool>>,
    is_waiting: bool,
    /// The next step that it plays, and how often it began again.
    plays: (usize, f64),
}

#[derive(Clone)]
struct Output {
    /// None where nobody listens.
    net: Option<(usize, usize)>,
    now: Level,
    /// What it will say, and when.
    coming: VecDeque<(f64, Level)>,
    /// Seconds more because of what hangs on it, going low and high.
    more: [f64; 2],
}

/// Where the last value of an output stands: what comes last, or what it says now.
impl Output {
    fn last(&self) -> Level {
        self.coming.back().map_or(self.now, |(_, level)| *level)
    }
}

impl World {
    pub fn is_empty(&self) -> bool {
        self.nets.is_empty()
    }

    pub fn add_net(&mut self) -> usize {
        self.nets.push(Net::default());
        self.nets.len() - 1
    }

    /// Adds somebody who drives a node from outside.
    pub fn add_driver(&mut self, net: usize) -> usize {
        let drivers = &mut self.nets[net].drivers;
        drivers.push(Signal { level: Level::Open, ohms: f64::INFINITY });
        drivers.len() - 1
    }

    pub fn level(&self, net: usize) -> Level {
        self.nets[net].level
    }

    /// Adds a gate. Its outputs may lead nowhere.
    pub fn add_gate(&mut self, gate: &Gate, inputs: &[usize], outputs: &[Option<usize>]) {
        let at = self.gates.len();
        for &net in inputs {
            let net = &mut self.nets[net];
            if net.readers.last() != Some(&at) {
                net.readers.push(at);
            }
            net.farads += gate.load[0];
        }
        let mut outs = Vec::new();
        for &net in outputs {
            let net = net.map(|net| {
                self.nets[net].farads += gate.load[1];
                // Nobody drives it as long as all of its gates let go.
                self.nets[net].level = Level::Open;
                (net, self.add_driver(net))
            });
            let coming = VecDeque::new();
            outs.push(Output { net, now: Level::Open, coming, more: [0.0; 2] });
        }
        let bits = if let Does::Flop { bits, starts, .. } = gate.does {
            vec![starts; bits]
        } else {
            Vec::new()
        };
        self.gates.push(State {
            before: vec![Level::Unknown; inputs.len()],
            changes: vec![[f64::NEG_INFINITY; 2]; inputs.len()],
            holds: bits,
            letters: [0; LETTERS],
            last: None,
            is_waiting: true,
            plays: (0, 0.0),
            gate: gate.clone(),
            inputs: inputs.to_vec(),
            outputs: outs,
        });
        self.waiting.push(at);
    }

    /// Calculates how much what hangs on each output slows it down.
    pub fn weigh(&mut self) {
        for state in &mut self.gates {
            let ohms = state.gate.ohms;
            for output in &mut state.outputs {
                if let Some((net, _)) = output.net {
                    let farads = self.nets[net].farads;
                    output.more = ohms.map(|ohms| std::f64::consts::LN_2 * ohms * farads);
                }
            }
        }
    }

    /// Whether the search for the state at rest begins anew.
    pub fn search_anew(&mut self) {
        self.turns = 0;
        self.is_running = false;
    }

    /// Says what somebody outside drives.
    pub fn say(&mut self, net: usize, driver: usize, level: Level) {
        self.drive(net, driver, Signal { level, ohms: 0.0 }, f64::NEG_INFINITY);
    }

    fn drive(&mut self, net: usize, driver: usize, signal: Signal, time: f64) {
        let at = net;
        let net = &mut self.nets[net];
        if net.drivers[driver] == signal {
            return;
        }
        net.drivers[driver] = signal;
        let level = resolve(&net.drivers);
        if level == net.level {
            return;
        }
        net.level = level;
        for &gate in &self.nets[at].readers {
            let state = &mut self.gates[gate];
            for (input, _) in state.inputs.iter().enumerate().filter(|(_, net)| **net == at) {
                match level {
                    Level::High => state.changes[input][1] = time,
                    Level::Low => state.changes[input][0] = time,
                    _ => {}
                }
            }
            if !state.is_waiting {
                state.is_waiting = true;
                self.waiting.push(gate);
            }
        }
    }

    /// Finds the levels at rest for what the voltages say. Gives whether something changed.
    pub fn settle(&mut self) -> bool {
        const TURNS: usize = 60;
        if self.turns > TURNS {
            // It goes back and forth with the voltages. The start of time will sort it out.
            return false;
        }
        let mut has_changed = false;
        let mut count = 0;
        while let Some(at) = self.waiting.pop() {
            self.gates[at].is_waiting = false;
            count += 1;
            if count > 50 * self.gates.len() + 1000 {
                self.circles = Some(0.0);
                break;
            }
            // At rest no clock has an edge yet, whatever the search tried on the way.
            let state = &mut self.gates[at];
            if let Does::Flop { starts, .. } = state.gate.does {
                state.holds.fill(starts);
                let (net, is_turned) = (state.inputs[2], state.gate.inverted[2]);
                let level = self.nets[net].level;
                state.before[2] = if is_turned { level.inverted() } else { level };
            }
            (state.letters, state.last) = ([0; LETTERS], None);
            let values = self.calculate(at, 0.0);
            for (output, (level, _)) in values.into_iter().enumerate() {
                let state = &mut self.gates[at];
                let out = &mut state.outputs[output];
                out.coming.clear();
                if out.now == level {
                    continue;
                }
                out.now = level;
                has_changed = true;
                let signal = signal(&state.gate, level);
                if let Some((net, driver)) = out.net {
                    self.drive(net, driver, signal, f64::NEG_INFINITY);
                }
            }
        }
        self.turns += usize::from(has_changed);
        has_changed
    }

    /// Goes on to a moment. Gives when the next event comes.
    pub fn run(&mut self, now: f64) -> Option<f64> {
        if !self.is_running {
            self.is_running = true;
            self.queue.clear();
            for at in 0..self.gates.len() {
                self.play(at, now);
            }
        }
        // Rounded sums of delays must not end up behind the end of a step.
        let until = now * (1.0 + 4.0 * f64::EPSILON);
        let mut count = 0;
        loop {
            while let Some(at) = self.waiting.pop() {
                self.gates[at].is_waiting = false;
                self.evaluate(at, now);
                count += 1;
                if count > MOST {
                    self.circles.get_or_insert(now);
                    for at in std::mem::take(&mut self.waiting) {
                        self.gates[at].is_waiting = false;
                    }
                    break;
                }
            }
            let Some(Reverse(first)) = self.queue.peek().copied() else { return None };
            if first.time > until {
                return Some(first.time);
            }
            // All that happens at once is seen at once.
            while let Some(Reverse(event)) = self.queue.peek().copied() {
                if event.time > until {
                    break;
                }
                self.queue.pop();
                self.happen(event, now);
            }
            if count > MOST {
                return self.queue.peek().map(|event| event.0.time);
            }
        }
    }

    fn happen(&mut self, event: Event, now: f64) {
        let state = &mut self.gates[event.gate];
        if matches!(state.gate.does, Does::Plays(_)) && event.output == usize::MAX {
            self.play(event.gate, now);
            return;
        }
        let output = &mut state.outputs[event.output];
        // What was taken back is still in the queue.
        let Some(&(time, level)) = output.coming.front() else { return };
        if time > event.time {
            return;
        }
        output.coming.pop_front();
        output.now = level;
        let signal = signal(&state.gate, level);
        if let Some((net, driver)) = output.net {
            self.drive(net, driver, signal, now);
        }
    }

    /// Plays what is due and waits for the next step.
    fn play(&mut self, at: usize, now: f64) {
        let state = &mut self.gates[at];
        let Does::Plays(plays) = &state.gate.does else { return };
        let mut levels = None;
        let next = loop {
            let (step, shift) = state.plays;
            let Some((time, values)) = plays.steps.get(step) else {
                let Some((from, later)) = plays.again.filter(|(_, later)| *later > 0.0) else {
                    break None;
                };
                state.plays = (from, shift + later);
                continue;
            };
            if time + shift > now * (1.0 + 4.0 * f64::EPSILON) {
                break Some(time + shift);
            }
            levels = Some(values.clone());
            state.plays.0 += 1;
        };
        if let Some(time) = next {
            self.queue.push(Reverse(Event { time, gate: at, output: usize::MAX }));
        }
        for (output, level) in levels.into_iter().flatten().enumerate() {
            let state = &mut self.gates[at];
            state.outputs[output].now = level;
            let signal = signal(&state.gate, level);
            if let Some((net, driver)) = state.outputs[output].net {
                self.drive(net, driver, signal, now);
            }
        }
    }

    /// Calculates a gate and says when its outputs will change.
    fn evaluate(&mut self, at: usize, now: f64) {
        if matches!(self.gates[at].gate.does, Does::Plays(_)) {
            return;
        }
        for (index, (level, delay)) in self.calculate(at, now).into_iter().enumerate() {
            let state = &mut self.gates[at];
            let swallows = state.gate.swallows;
            let output = &mut state.outputs[index];
            if output.last() == level {
                continue;
            }
            if swallows {
                // What did not last as long as the delay never comes out.
                output.coming.clear();
                if output.now == level {
                    continue;
                }
            }
            let delay = delay + output.more[usize::from(level == Level::High)];
            let time = now + delay.max(0.0);
            while output.coming.back().is_some_and(|(other, _)| *other >= time) {
                output.coming.pop_back();
            }
            if output.last() == level {
                continue;
            }
            output.coming.push_back((time, level));
            self.queue.push(Reverse(Event { time, gate: at, output: index }));
        }
    }

    /// The levels of the outputs of a gate, and their delays.
    fn calculate(&mut self, at: usize, now: f64) -> Vec<(Level, f64)> {
        let state = &mut self.gates[at];
        let gate = &state.gate;
        let count = gate.inputs;
        let read = |(input, net): (usize, &usize)| {
            let level = self.nets[*net].level;
            if gate.inverted[input] { level.inverted() } else { level }
        };
        let mut levels: Vec<Level> = state.inputs.iter().enumerate().map(read).collect();
        let out = |output: usize, level: Level| {
            if gate.inverted[count + output] && level != Level::Open {
                level.inverted()
            } else {
                level
            }
        };
        let from = |output: usize| state.outputs[output].now;
        let usual = |(output, level): (usize, Level)| {
            let level = out(output, level);
            (level, gate.delays[0].between(from(output), level))
        };
        match &gate.does {
            Does::Logic { steps, gives, enable } => {
                for step in steps {
                    levels.push(step.level(levels.as_slice()));
                }
                let enable = enable.map_or(Level::High, |at| levels[at]);
                let give = |at: &usize| match enable {
                    Level::High => match levels[*at] {
                        Level::Open => Level::Unknown,
                        level => level,
                    },
                    Level::Low => Level::Open,
                    _ => Level::Unknown,
                };
                gives.iter().map(give).enumerate().map(usual).collect()
            }
            Does::Rule(rule) => {
                // What isn't known is as it was. Outputs that it matters for aren't known then either.
                let last = state.last.take();
                let now = |at: usize| match levels[at] {
                    Level::Low => false,
                    Level::High => true,
                    _ => last.as_ref().is_some_and(|l| l[at]),
                };
                let now: Vec<bool> = (0..count).map(now).collect();
                let mut other = state.letters;
                let given = rule.react(&now, last.as_deref(), &mut state.letters);
                let turned: Vec<bool> = now.iter().zip(&levels).map(|(n, l)| if l.is_known() { *n } else { !n }).collect();
                let or = if turned == now { given.clone() } else { rule.react(&turned, last.as_deref(), &mut other) };
                state.last = Some(now);
                let level = |(a, b): (Option<bool>, Option<bool>)| match a {
                    _ if a != b => Level::Unknown,
                    Some(is_high) => Level::from_bool(is_high),
                    None => Level::Open,
                };
                given.into_iter().zip(or).map(level).enumerate().map(usual).collect()
            }
            Does::Pull(level) => vec![(*level, 0.0); gate.outputs],
            Does::Plays(plays) => {
                let first = plays.steps.first().filter(|step| step.0 <= 0.0);
                let first = first.map_or(vec![Level::Unknown; gate.outputs], |step| step.1.clone());
                first.into_iter().map(|level| (level, 0.0)).collect()
            }
            Does::Flop { takes, clock, bits, .. } => {
                let [set, clear, now, before] = [levels[0], levels[1], levels[2], state.before[2]];
                let forced = set != Level::Low || clear != Level::Low;
                let was_forced = state.before[0] == Level::High || state.before[1] == Level::High;
                let mut slot = 0;
                let mut values = vec![(Level::Unknown, 0.0); 2 * bits];
                for (bit, held) in state.holds.iter_mut().enumerate() {
                    let data = [levels[3 + bit], *levels.get(3 + bits + bit).unwrap_or(&Level::Low)];
                    let next = takes_next(*takes, *held, data);
                    let clocked = match clock_state(*clock, before, now) {
                        Level::High => next,
                        Level::Low => *held,
                        _ if next == *held => next,
                        _ => Level::Unknown,
                    };
                    let mut both = None;
                    *held = match (set, clear) {
                        (Level::Low, Level::Low) => clocked,
                        (Level::High, Level::High) => {
                            both = Some(Level::High);
                            Level::Unknown
                        }
                        (Level::High, Level::Low) => Level::High,
                        (Level::Low, Level::High) => Level::Low,
                        // It may be forced to what it says anyway.
                        (Level::Low, _) if clocked == Level::Low => Level::Low,
                        (_, Level::Low) if clocked == Level::High => Level::High,
                        _ => Level::Unknown,
                    };
                    // Setting and resetting a latch at once.
                    let is_open = matches!(clock, Clock::High | Clock::Always)
                        && clock_state(*clock, before, now) == Level::High;
                    if *takes == Takes::Sr && is_open && data == [Level::High; 2] && !forced {
                        if *clock == Clock::Always {
                            *held = Level::Low;
                        } else {
                            both = Some(Level::High);
                        }
                    }
                    let delays = gate.delays[usize::from(forced || was_forced && !forced)];
                    for (index, level) in [
                        (bit, both.unwrap_or(*held)),
                        (bits + bit, both.unwrap_or(held.inverted())),
                    ] {
                        let level = out(index, level);
                        values[index] = (level, delays.between(from(index), level));
                        slot += 1;
                    }
                }
                debug_assert!(slot == gate.outputs);
                state.before.clone_from(&levels);
                values
            }
            Does::PinDelays(delays) => {
                let mut view = View {
                    levels,
                    changes: &state.changes,
                    now,
                    goes: (Level::Unknown, Level::Unknown),
                };
                for step in &delays.steps {
                    let level = step.level(&view);
                    view.levels.push(level);
                }
                let pins = delays.pins.iter().enumerate().map(|(output, pin)| {
                    let level = match pin.enable.as_ref().map(|enable| enable.level(&view)) {
                        None | Some(Level::High) => view.levels[output],
                        Some(Level::Low) => Level::Open,
                        Some(_) => Level::Unknown,
                    };
                    let level = out(output, level);
                    view.goes = (from(output), level);
                    (level, pin.delay.seconds(&view))
                });
                pins.collect()
            }
        }
    }
}

#[derive(Clone)]
struct View<'a> {
    levels: Vec<Level>,
    changes: &'a [[f64; 2]],
    now: f64,
    goes: (Level, Level),
}

impl Levels for View<'_> {
    fn value(&self, at: usize) -> Level {
        self.levels[at]
    }

    fn changed(&self, at: usize, to: Option<Level>, within: f64) -> bool {
        let Some([low, high]) = self.changes.get(at) else { return false };
        let time = match to {
            Some(Level::High) => *high,
            Some(_) => *low,
            None => low.max(*high),
        };
        self.now - time <= within + 1e-15
    }

    fn goes(&self, from: Option<Level>, to: Option<Level>) -> bool {
        from.is_none_or(|level| level == self.goes.0) && to.is_none_or(|level| level == self.goes.1)
    }
}

/// Whether a clock lets something through: high if so, unknown if perhaps.
fn clock_state(clock: Clock, before: Level, now: Level) -> Level {
    let (from, to) = match clock {
        Clock::Always => return Level::High,
        Clock::High => return if now == Level::Open { Level::Unknown } else { now },
        Clock::Both if before == now => return Level::Low,
        Clock::Both => {
            let is_sure = before.is_known() && now.is_known();
            return if is_sure { Level::High } else { Level::Unknown };
        }
        Clock::Rising => (before, now),
        Clock::Falling => (before.inverted(), now.inverted()),
    };
    match (from, to) {
        (Level::Low, Level::High) => Level::High,
        (_, Level::Low) | (Level::High, _) => Level::Low,
        _ if from == to => Level::Low,
        _ => Level::Unknown,
    }
}

fn takes_next(takes: Takes, held: Level, [a, b]: [Level; 2]) -> Level {
    let known = |level: Level| if level == Level::Open { Level::Unknown } else { level };
    let (a, b) = (known(a), known(b));
    match takes {
        Takes::D => a,
        Takes::T => held.xor(a),
        // It is high if it was low and J says so, or was high and K does not say no.
        Takes::Jk => {
            let up = held.inverted().and(a);
            let stays = held.and(b.inverted());
            match (a, b) {
                (Level::High, Level::Low) => Level::High,
                (Level::Low, Level::High) => Level::Low,
                _ => up.or(stays),
            }
        }
        Takes::Sr => match (a, b) {
            (Level::High, Level::Low) => Level::High,
            (Level::Low, Level::High) => Level::Low,
            (Level::Low, Level::Low) => held,
            _ => Level::Unknown,
        },
    }
}

fn signal(gate: &Gate, level: Level) -> Signal {
    let ohms = match level {
        Level::Low => gate.ohms[0],
        Level::High => gate.ohms[1],
        Level::Unknown => gate.ohms[0].min(gate.ohms[1]),
        Level::Open => f64::INFINITY,
    };
    // What cannot drive a level leaves the node open, as an open collector does.
    if ohms > OPEN { Signal { level: Level::Open, ohms } } else { Signal { level, ohms } }
}

/// What a node says when several drive it.
fn resolve(drivers: &[Signal]) -> Level {
    let active = || drivers.iter().filter(|signal| signal.level != Level::Open);
    let Some(best) = active().min_by(|a, b| a.ohms.total_cmp(&b.ohms)) else { return Level::Open };
    let is_beaten = |other: &&Signal| other.ohms > STRONGER * best.ohms;
    if active().filter(|s| !is_beaten(s)).all(|s| s.level == best.level) {
        best.level
    } else {
        Level::Unknown
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes_with_several_drivers() {
        let signal = |level, ohms| Signal { level, ohms };
        let (low, high, open) = (Level::Low, Level::High, Level::Open);
        for (drivers, level) in [
            (vec![signal(low, 30.0), signal(high, 1e4)], low),
            (vec![signal(low, 100.0), signal(high, 130.0)], Level::Unknown),
            (vec![signal(open, f64::INFINITY), signal(high, 1e4)], high),
            (vec![signal(open, f64::INFINITY)], open),
            (vec![signal(low, 50.0), signal(low, 60.0)], low),
        ] {
            assert_eq!(resolve(&drivers), level, "{drivers:?}");
        }
    }

    #[test]
    fn clocks() {
        use Level::{High, Low, Unknown};
        assert_eq!(clock_state(Clock::Rising, Low, High), High);
        assert_eq!(clock_state(Clock::Rising, Unknown, High), Unknown);
        assert_eq!(clock_state(Clock::Rising, High, Low), Low);
        assert_eq!(clock_state(Clock::Falling, High, Low), High);
        assert_eq!(clock_state(Clock::Both, High, Low), High);
        assert_eq!(takes_next(Takes::Jk, Low, [High, High]), High);
        assert_eq!(takes_next(Takes::Jk, High, [High, High]), Low);
        assert_eq!(takes_next(Takes::Jk, Unknown, [Low, High]), Low);
        assert_eq!(takes_next(Takes::Jk, High, [Low, Unknown]), Unknown);
        assert_eq!(takes_next(Takes::T, High, [High, Low]), Low);
    }
}
