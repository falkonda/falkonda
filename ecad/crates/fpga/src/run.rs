//! Runs a design. At a clock edge only flip-flops whose input has changed since the last one are looked at, and
//! behind them only what they change.

use crate::design::*;
use crate::simplify::simplify;
use crate::words::*;
use std::collections::VecDeque;
use std::sync::Arc;

/// Times count in femtoseconds: that is enough for five hours.
pub type Time = u64;

pub const SECOND: f64 = 1e15;

/// A clock that runs by itself.
#[derive(Clone, Debug)]
struct Source {
    net: Net,
    /// Half of its period.
    half: f64,
    begin: f64,
    /// How many edges there were; the next one rises if it is even.
    count: u64,
    /// Never, if nothing would happen.
    next: Time,
    place: Option<Place>,
    /// The flip-flops that it clocks when it rises, if nobody cares for its falling edges and its level.
    only_rises: Option<u32>,
}

/// Of a clock in the design: whether it runs.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Off,
    On,
    Bypass,
}

#[derive(Clone, Default)]
struct State {
    words: Vec<u64>,
    /// A bit for everybody who has to look again.
    marks: Vec<u64>,
    /// A bit for each word of marks of steps that isn't empty.
    steps: Vec<u64>,
    step_marks: usize,
    memories: Vec<Vec<u64>>,
    /// The level of each clock net when its flip-flops last looked.
    levels: Vec<bool>,
    /// What the flip-flops and memories get once all have looked.
    sampled: Vec<(u32, u64)>,
    wrote: Vec<(u32, u64, u64, u64)>,
    /// Flip-flops with an edge.
    fired: Vec<u32>,
    worked: u64,
    is_restless: bool,
    log: Log,
}

/// What stood in memories before it was written over, for going back.
#[derive(Clone, Default)]
struct Log {
    /// Only once somebody wants to go back.
    is_on: bool,
    /// The count of the first one that is still there.
    first: u64,
    all: VecDeque<(u32, u32, u64)>,
}

/// How a machine was at a moment, for [`Machine::go_back`].
#[derive(Clone)]
pub struct Kept {
    words: Vec<u64>,
    marks: Vec<u64>,
    levels: Vec<bool>,
    sources: Vec<Source>,
    modes: Vec<Mode>,
    locks: Vec<(Time, Net)>,
    now: Time,
    is_restless: bool,
    /// How much was written to memories until then.
    wrote: u64,
}

#[derive(Clone)]
pub struct Machine {
    plan: Arc<Plan>,
    state: State,
    sources: Vec<Source>,
    modes: Vec<Mode>,
    /// When loops have locked.
    locks: Vec<(Time, Net)>,
    now: Time,
    /// How long a loop takes to lock, in seconds.
    pub lock: f64,
}

#[inline(always)]
fn gather(words: &[u64], pieces: &[Piece], from: &Gather) -> u64 {
    let take = |piece: &Piece| words[piece.word as usize].rotate_left(u32::from(piece.turn)) & piece.mask;
    let mut out = from.ones | take(&from.one);
    if from.count > 0 {
        for piece in &pieces[from.first as usize..(from.first + from.count) as usize] {
            out |= take(piece);
        }
    }
    out
}

#[inline(always)]
fn bit(words: &[u64], place: Place) -> bool {
    words[place.word as usize] >> place.bit & 1 != 0
}

/// 64 bits of a memory from this one on; the address goes round at its end.
fn look(bits: &[u64], address: u64) -> u64 {
    let (word, by) = ((address / 64) as usize & (bits.len() - 1), address % 64);
    let low = bits[word] >> by;
    if by == 0 { low } else { low | bits[(word + 1) & (bits.len() - 1)] << (64 - by) }
}

/// Works out tables side by side: each input halves what is left.
#[inline(always)]
fn wide(tables: &Tables, count: u8, v: [u64; 4]) -> u64 {
    let pick = |k: usize, v: u64| tables[k][0] ^ tables[k][1] & v;
    let two = |low: u64, high: u64, v: u64| low ^ (low ^ high) & v;
    match count {
        0 => tables[0][0],
        1 => pick(0, v[0]),
        2 => two(pick(0, v[1]), pick(1, v[1]), v[0]),
        3 => {
            let (a, b) = (two(pick(0, v[2]), pick(2, v[2]), v[1]), two(pick(1, v[2]), pick(3, v[2]), v[1]));
            two(a, b, v[0])
        }
        _ => {
            let half = |k: usize| {
                let (a, b) = (two(pick(k, v[3]), pick(k + 4, v[3]), v[2]), two(pick(k + 2, v[3]), pick(k + 6, v[3]), v[2]));
                two(a, b, v[1])
            };
            two(half(0), half(1), v[0])
        }
    }
}

impl State {
    #[inline(always)]
    fn mark(&mut self, k: u32) {
        let word = (k / 64) as usize;
        self.marks[word] |= 1 << (k % 64);
        if word < self.step_marks {
            self.steps[word / 64] |= 1 << (word % 64);
        }
    }

    /// Puts a word in, and marks those who read one of the bits that are new.
    #[inline(always)]
    fn put(&mut self, plan: &Plan, word: u32, new: u64) {
        let changed = std::mem::replace(&mut self.words[word as usize], new) ^ new;
        if changed != 0 {
            let own = &plan.readers_of[word as usize];
            for (mask, mark) in &plan.readers[own.start as usize..own.end as usize] {
                if mask & changed != 0 {
                    self.mark(*mark);
                }
            }
        }
    }

    fn put_bit(&mut self, plan: &Plan, place: Place, level: bool) {
        let old = self.words[place.word as usize];
        self.put(plan, place.word, old & !(1 << place.bit) | u64::from(level) << place.bit);
    }

    /// Two words for results that are longer than one.
    fn put_long(&mut self, plan: &Plan, word: u32, new: u128, count: u8) {
        let new = if count < 128 { new & ((1 << count) - 1) } else { new };
        self.put(plan, word, new as u64);
        if count > 64 {
            self.put(plan, word + 1, (new >> 64) as u64);
        }
    }

    fn step(&mut self, plan: &Plan, k: usize) {
        let (words, to) = (&self.words, plan.to[k]);
        let take = |g: &Gather| gather(words, &plan.pieces, g);
        let new = match &plan.ops[k] {
            Op::Wide { from, inputs, tables } => wide(&plan.tables[*tables as usize], *inputs, [take(&from[0]), take(&from[1]), take(&from[2]), take(&from[3])]),
            Op::Singles { first, count } => {
                let mut out = 0;
                for single in &plan.singles[*first as usize..(first + count) as usize] {
                    let v = |k: usize| (words[single.words[k] as usize] >> (single.bits[k] & 63) & 1) << k;
                    out |= u64::from(single.table >> (v(0) | v(1) | v(2) | v(3)) & 1) << (single.to & 63);
                }
                out
            }
            Op::Carries { a, b, carry, mask } => {
                let (a, b) = (take(a), take(b));
                (a ^ b ^ a.wrapping_add(b).wrapping_add(take(carry))) >> 1 & mask
            }
            Op::Sum { a, b, carry, count } => {
                let sum = u128::from(take(a)) + u128::from(take(b)) + u128::from(take(carry));
                return self.put_long(plan, to, sum, *count);
            }
            Op::Product { a, b, up, count } => {
                let number = |from: &Gather, up: Option<u8>| match up {
                    Some(up) => i128::from((take(from) << up) as i64 >> up),
                    None => i128::from(take(from)),
                };
                let product = number(a, up[0]).wrapping_mul(number(b, up[1]));
                return self.put_long(plan, to, product as u128, *count);
            }
            Op::Latch { from, open, mask } => {
                let open = take(open);
                (words[to as usize] & !open | take(from) & open) & mask
            }
            Op::Read { port } => {
                let port = &plan.ports[*port as usize];
                if take(&port.enable) == port.all { look(&self.memories[port.memory as usize], take(&port.address)) & port.lines } else { 0 }
            }
            Op::Clear { bank } => {
                let bank = &plan.banks[*bank as usize];
                if !bank.reset.is_some_and(|r| bit(words, r)) {
                    return;
                }
                bank.sets
            }
        };
        self.put(plan, to, new);
    }

    /// Works out the steps that are marked, and those behind them, until nothing changes.
    fn settle(&mut self, plan: &Plan) {
        let mut left = plan.ops.len() as u64 * 100 + 1000;
        let mut top = 0;
        while top < self.steps.len() {
            if self.steps[top] == 0 {
                top += 1;
                continue;
            }
            let word = top * 64 + self.steps[top].trailing_zeros() as usize;
            while self.marks[word] != 0 {
                let k = self.marks[word].trailing_zeros();
                self.marks[word] &= self.marks[word] - 1;
                self.step(plan, word * 64 + k as usize);
                self.worked += 1;
                left -= 1;
                if left == 0 {
                    // Tables that feed themselves and never agree.
                    self.is_restless = true;
                    self.marks[..self.step_marks].fill(0);
                    self.steps.fill(0);
                    return;
                }
            }
            self.steps[word / 64] &= !(1 << (word % 64));
            // Only a circle leads back.
            top = self.steps[..=top].iter().position(|s| *s != 0).unwrap_or(top);
        }
    }

    /// Lets the flip-flops and memories of an edge look at their inputs.
    fn sample(&mut self, plan: &Plan, domain: u32) {
        let domain = &plan.domains[domain as usize];
        let (banks, ports) = (domain.banks.len(), domain.ports.len());
        for first in (0..banks + ports).step_by(64) {
            let mut marked = std::mem::take(&mut self.marks[domain.mark as usize / 64 + first / 64]);
            while marked != 0 {
                let k = first + marked.trailing_zeros() as usize;
                marked &= marked - 1;
                let words = &self.words;
                let take = |g: &Gather| gather(words, &plan.pieces, g);
                if k < banks {
                    let bank = &plan.banks[domain.banks.start as usize + k];
                    let is_on = bank.enable.is_none_or(|p| bit(words, p));
                    if !is_on && bank.how == Reset::Enabled {
                        continue;
                    }
                    let new = if bank.reset.is_some_and(|p| bit(words, p)) {
                        bank.sets
                    } else if is_on {
                        take(&bank.from)
                    } else {
                        continue;
                    };
                    if new != words[bank.to as usize] {
                        self.sampled.push((bank.to, new));
                    }
                    continue;
                }
                let port = &plan.ports[domain.ports.start as usize + k - banks];
                if take(&port.enable) != port.all {
                    continue;
                }
                let address = take(&port.address);
                if port.writes {
                    let mask = take(&port.mask) & port.lines;
                    if mask != 0 {
                        self.wrote.push((port.memory, address, take(&port.data), mask));
                    }
                } else {
                    let is_clear = port.clear.is_some_and(|p| bit(words, p));
                    let new = if is_clear { 0 } else { look(&self.memories[port.memory as usize], address) & port.lines };
                    if new != words[port.to as usize] {
                        self.sampled.push((port.to, new));
                    }
                }
            }
        }
    }

    /// Gives flip-flops and memories what they have seen.
    fn commit(&mut self, plan: &Plan) {
        let mut wrote = std::mem::take(&mut self.wrote);
        for (memory, address, data, mask) in wrote.drain(..) {
            let bits = &mut self.memories[memory as usize];
            let (last, by) = (bits.len() - 1, address % 64);
            let word = (address / 64) as usize & last;
            let mut is_new = false;
            let log = &mut self.log;
            let mut put = |word: usize, data: u64, mask: u64| {
                let new = bits[word] & !mask | data & mask;
                let old = std::mem::replace(&mut bits[word], new);
                if old != new {
                    is_new = true;
                    if log.is_on {
                        log.all.push_back((memory, word as u32, old));
                    }
                }
            };
            put(word, data << by, mask << by);
            if by > 0 && mask >> (64 - by) != 0 {
                put((word + 1) & last, data >> (64 - by), mask >> (64 - by));
            }
            if is_new {
                plan.memory_readers[memory as usize].iter().for_each(|k| self.mark(*k));
            }
        }
        self.wrote = wrote;
        let mut sampled = std::mem::take(&mut self.sampled);
        sampled.drain(..).for_each(|(word, new)| self.put(plan, word, new));
        self.sampled = sampled;
    }

    /// Finds the edges of clock nets that have changed.
    fn find_edges(&mut self, plan: &Plan) {
        let (first, count) = (plan.special as usize / 64, plan.clocks.len());
        for begin in (0..count).step_by(64) {
            let own = if count - begin >= 64 { u64::MAX } else { (1 << (count - begin)) - 1 };
            let mut marked = self.marks[first + begin / 64] & own;
            if marked == 0 {
                continue;
            }
            self.marks[first + begin / 64] &= !own;
            while marked != 0 {
                let k = begin + marked.trailing_zeros() as usize;
                marked &= marked - 1;
                let clock = &plan.clocks[k];
                let level = bit(&self.words, clock.place);
                if std::mem::replace(&mut self.levels[k], level) != level {
                    self.fired.extend(if level { clock.rises } else { clock.falls });
                }
            }
        }
    }

    /// Works through the edges that were found, and those that come of them.
    fn work_edges(&mut self, plan: &Plan) {
        let mut left = 10_000;
        while !self.fired.is_empty() {
            while !self.fired.is_empty() {
                let mut fired = std::mem::take(&mut self.fired);
                fired.drain(..).for_each(|domain| self.sample(plan, domain));
                self.fired = fired;
                // The clock can be data as well, and through gates the clock of others.
                if self.steps.iter().any(|s| *s != 0) {
                    self.settle(plan);
                    self.find_edges(plan);
                }
            }
            self.commit(plan);
            self.settle(plan);
            self.find_edges(plan);
            left -= 1;
            if left == 0 {
                self.is_restless = true;
                self.fired.clear();
            }
        }
    }

    fn react(&mut self, plan: &Plan) {
        self.settle(plan);
        self.find_edges(plan);
        self.work_edges(plan);
    }

    fn take_mark(&mut self, k: u32) -> bool {
        let (word, mask) = ((k / 64) as usize, 1 << (k % 64));
        let is_set = self.marks[word] & mask != 0;
        self.marks[word] &= !mask;
        is_set
    }

    /// Whether flip-flops or memories wait for an edge.
    fn is_waiting(&self, plan: &Plan) -> bool {
        self.marks[self.step_marks..plan.special as usize / 64].iter().any(|m| *m != 0)
    }
}

impl Source {
    fn at(&self, count: u64) -> Time {
        (self.begin + self.half * count as f64 + 0.5) as Time
    }

    /// Goes on behind a time, as if the edges until then had been.
    fn skip(&mut self, until: Time) {
        if self.next <= until {
            self.count = ((until as f64 - self.begin) / self.half).floor().max(0.0) as u64;
            if self.only_rises.is_some() {
                self.count &= !1;
            }
            while self.at(self.count) <= until {
                self.count += if self.only_rises.is_some() { 2 } else { 1 };
            }
            self.next = self.at(self.count);
        }
    }
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Machine at {} fs", self.now)
    }
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Kept at {} fs", self.now)
    }
}

impl Machine {
    /// `keep` are nets that can be asked for although they lead to no pin.
    pub fn new(design: Design, keep: &[Net]) -> Machine {
        Machine::with(Arc::new(Plan::new(simplify(design, keep))))
    }

    /// At the moment when the chip wakes up.
    pub fn with(plan: Arc<Plan>) -> Machine {
        let design = &plan.simple.design;
        let mut words = vec![0; plan.words];
        words[1] = u64::MAX;
        for flip in design.flips.iter().filter(|f| f.starts) {
            if let Ok(place) = plan.place(flip.to) {
                words[place.word as usize] |= 1 << place.bit;
            }
        }
        let step_marks = plan.ops.len().div_ceil(64);
        let mut state = State {
            words,
            marks: vec![0; (plan.marks as usize).div_ceil(64)],
            steps: vec![0; step_marks.div_ceil(64)],
            step_marks,
            memories: design.memories.iter().map(|m| m.bits.clone()).collect(),
            levels: vec![false; plan.clocks.len()],
            ..State::default()
        };
        let at_edges = plan.domains.iter().flat_map(|d| d.mark..d.mark + (d.banks.len() + d.ports.len()) as u32);
        (0..plan.ops.len() as u32).chain(at_edges).chain([plan.special_pins()]).for_each(|k| state.mark(k));
        state.settle(&plan);
        for (k, clock) in plan.clocks.iter().enumerate() {
            state.levels[k] = bit(&state.words, clock.place);
        }
        let modes = vec![Mode::Off; design.clocks.len()];
        let mut machine = Machine { plan, state, sources: Vec::new(), modes, locks: Vec::new(), now: 0, lock: 50e-6 };
        machine.steer();
        machine
    }

    pub fn shared(&self) -> &Arc<Plan> {
        &self.plan
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn design(&self) -> &Design {
        &self.plan.simple.design
    }

    pub fn now(&self) -> Time {
        self.now
    }

    /// Steps that were worked out, for measuring.
    pub fn worked(&self) -> u64 {
        self.state.worked
    }

    /// Whether it once went round in a circle and came to no rest.
    pub fn is_restless(&self) -> bool {
        self.state.is_restless
    }

    pub fn level(&self, net: Net) -> bool {
        self.plan.place(net).map_or_else(|level| level, |place| bit(&self.state.words, place))
    }

    pub fn memory(&self, which: usize) -> &[u64] {
        &self.state.memories[which]
    }

    /// Changes levels that come from outside, all at once.
    pub fn set(&mut self, levels: impl IntoIterator<Item = (Net, bool)>) {
        for (net, level) in levels {
            if let Ok(place) = self.plan.place(net) {
                self.state.put_bit(&self.plan, place, level);
            }
        }
        // Clocks are seen before what they change, as at every edge.
        self.state.find_edges(&self.plan);
        self.state.work_edges(&self.plan);
        self.state.react(&self.plan);
        self.look_after_clocks();
    }

    /// Levels from outside that were there before the design began, so that none of them is an edge.
    pub fn begin(&mut self, levels: impl IntoIterator<Item = (Net, bool)>) {
        for (net, level) in levels {
            if let Ok(place) = self.plan.place(net) {
                self.state.put_bit(&self.plan, place, level);
            }
        }
        self.state.settle(&self.plan);
        for (k, clock) in self.plan.clocks.iter().enumerate() {
            self.state.levels[k] = bit(&self.state.words, clock.place);
        }
        self.look_after_clocks();
    }

    /// Lets a net from outside run by itself from `begin` on, rising first. Without a frequency it stops.
    pub fn clock(&mut self, net: Net, hertz: Option<f64>, begin: Time) {
        self.stop(net);
        if let Some(hertz) = hertz {
            self.start(net, SECOND / hertz / 2.0, begin as f64);
        }
        self.steer();
    }

    fn stop(&mut self, net: Net) {
        let net = self.plan.simple.of(net);
        self.sources.retain(|s| s.net != net);
        if let Ok(place) = self.plan.place(net) {
            self.state.put_bit(&self.plan, place, false);
            self.state.react(&self.plan);
        }
    }

    fn start(&mut self, net: Net, half: f64, begin: f64) {
        let plan = &self.plan;
        let net = plan.simple.of(net);
        let place = plan.place(net).ok();
        let clock = place.and_then(|p| plan.clocks.iter().find(|c| c.place == p));
        let is_read = place.is_some_and(|p| plan.is_read(p)) || clock.is_some_and(|c| c.falls.is_some());
        let only_rises = clock.filter(|_| !is_read).and_then(|c| c.rises);
        let mut source = Source { net, half, begin, count: 0, next: 0, place, only_rises };
        source.next = source.at(0);
        if self.now > 0 {
            source.skip(self.now - 1);
        }
        if !is_read && only_rises.is_none() {
            source.next = Time::MAX;
        }
        self.sources.push(source);
    }

    /// Starts and stops the clocks of the design as it steers them itself.
    fn steer(&mut self) {
        let plan = Arc::clone(&self.plan);
        for (k, clock) in plan.simple.design.clocks.iter().enumerate() {
            match clock {
                Clock::Own { hertz, runs, to } => {
                    let mode = if self.level(*runs) { Mode::On } else { Mode::Off };
                    if std::mem::replace(&mut self.modes[k], mode) != mode {
                        self.stop(*to);
                        if mode == Mode::On {
                            self.start(*to, SECOND / hertz / 2.0, self.now as f64);
                        }
                    }
                }
                Clock::Loop(own) => {
                    let reference = plan.simple.of(own.reference);
                    let reference = self.sources.iter().find(|s| s.net == reference).map(|s| (s.half, s.begin));
                    let mode = match reference {
                        None => Mode::Off,
                        _ if self.level(own.bypass) => Mode::Bypass,
                        _ if self.level(own.runs) => Mode::On,
                        _ => Mode::Off,
                    };
                    if std::mem::replace(&mut self.modes[k], mode) == mode {
                        continue;
                    }
                    own.to.iter().for_each(|t| self.stop(t.0));
                    if let Some(net) = own.locked {
                        self.locks.retain(|l| l.1 != net);
                        self.stop(net);
                    }
                    let Some((half, begin)) = reference else { continue };
                    if mode == Mode::Bypass {
                        own.to.iter().for_each(|t| self.start(t.0, half, begin));
                    } else if mode == Mode::On {
                        // All begin with an edge of the reference.
                        let ready = self.now as f64 + self.lock * SECOND;
                        let begin = begin + ((ready - begin) / half / 2.0).ceil().max(0.0) * half * 2.0;
                        for (net, ratio, late) in &own.to {
                            let half = half / ratio;
                            self.start(*net, half, begin + late * half * 2.0);
                        }
                        self.locks.extend(own.locked.map(|net| (begin.round() as Time, net)));
                    }
                }
            }
        }
    }

    /// How it is now. It can go back to that as often as one wants.
    pub fn keep(&mut self) -> Kept {
        let state = &mut self.state;
        state.log.is_on = true;
        Kept {
            words: state.words.clone(),
            marks: state.marks.clone(),
            levels: state.levels.clone(),
            sources: self.sources.clone(),
            modes: self.modes.clone(),
            locks: self.locks.clone(),
            now: self.now,
            is_restless: state.is_restless,
            wrote: state.log.first + state.log.all.len() as u64,
        }
    }

    /// Goes back to a moment. What was kept after it is worth nothing any more.
    pub fn go_back(&mut self, kept: &Kept) {
        let state = &mut self.state;
        let left = kept.wrote.saturating_sub(state.log.first) as usize;
        while state.log.all.len() > left
            && let Some((memory, word, old)) = state.log.all.pop_back()
        {
            state.memories[memory as usize][word as usize] = old;
        }
        state.words.clone_from(&kept.words);
        state.marks.clone_from(&kept.marks);
        state.levels.clone_from(&kept.levels);
        state.is_restless = kept.is_restless;
        self.sources.clone_from(&kept.sources);
        self.modes.clone_from(&kept.modes);
        self.locks.clone_from(&kept.locks);
        self.now = kept.now;
    }

    /// Nobody goes back to before this moment any more.
    pub fn forget(&mut self, before: &Kept) {
        let log = &mut self.state.log;
        let gone = (before.wrote.saturating_sub(log.first) as usize).min(log.all.len());
        log.all.drain(..gone);
        log.first += gone as u64;
    }

    fn look_after_clocks(&mut self) {
        while self.state.take_mark(self.plan.special_steered()) {
            self.steer();
        }
    }

    /// Whether a pin may have changed since this was last asked.
    pub fn take_pins(&mut self) -> bool {
        self.state.take_mark(self.plan.special_pins())
    }

    /// Which bitstream the design wants to go on with.
    pub fn starts_again(&self) -> Option<usize> {
        let (boot, which) = self.design().starts_again.as_ref()?;
        self.level(*boot).then(|| which.iter().enumerate().map(|(k, n)| usize::from(self.level(*n)) << k).sum())
    }

    /// The same as [`Machine::run`] for the usual case of a single clock that only rises, as long as nothing else
    /// happens. Says whether it did anything.
    fn run_one(&mut self, plan: &Plan, until: Time, stops_at_pins: bool) -> bool {
        let mut all = self.sources.iter_mut().filter(|s| s.next != Time::MAX);
        let (Some(source), None, true) = (all.next(), all.next(), self.locks.is_empty()) else { return false };
        let Some(domain) = source.only_rises.filter(|_| source.next <= until) else { return false };
        let state = &mut self.state;
        let (pins, steered) = (plan.special_pins(), plan.special_steered());
        let (word, mask) = (pins as usize / 64, 1u64 << (pins % 64));
        loop {
            self.now = source.next;
            source.count += 2;
            source.next = source.at(source.count);
            state.sample(plan, domain);
            if state.sampled.is_empty() && state.wrote.is_empty() && !state.is_waiting(plan) {
                source.skip(until);
                return true;
            }
            state.commit(plan);
            state.settle(plan);
            state.find_edges(plan);
            if !state.fired.is_empty() {
                state.work_edges(plan);
            }
            if state.take_mark(steered) {
                // Seen again by the one who asks for it.
                state.mark(steered);
                self.look_after_clocks();
                return true;
            }
            if source.next > until || stops_at_pins && state.marks[word] & mask != 0 {
                return true;
            }
        }
    }

    /// Goes on up to a time, or until a pin changes, if that is wanted. Says whether one did.
    pub fn run(&mut self, until: Time, stops_at_pins: bool) -> bool {
        let plan = Arc::clone(&self.plan);
        while !(stops_at_pins && self.take_pins()) {
            if self.run_one(&plan, until, stops_at_pins) {
                continue;
            }
            let next = self.sources.iter().map(|s| s.next).chain(self.locks.iter().map(|l| l.0)).min().unwrap_or(Time::MAX);
            if next > until {
                self.now = until.max(self.now);
                return false;
            }
            self.now = next;
            let mut is_level = false;
            for source in self.sources.iter_mut().filter(|s| s.next == next) {
                if let Some(domain) = source.only_rises {
                    self.state.fired.push(domain);
                    source.count += 2;
                } else {
                    if let Some(place) = source.place {
                        self.state.put_bit(&plan, place, source.count % 2 == 0);
                    }
                    is_level = true;
                    source.count += 1;
                }
                source.next = source.at(source.count);
            }
            if self.locks.iter().any(|l| l.0 == next) {
                let due: Vec<Net> = self.locks.extract_if(.., |l| l.0 == next).map(|l| l.1).collect();
                let places = due.iter().filter_map(|n| plan.place(*n).ok());
                places.for_each(|p| self.state.put_bit(&plan, p, true));
                is_level = true;
            }
            if is_level {
                self.state.find_edges(&plan);
            }
            self.state.work_edges(&plan);
            if is_level {
                self.state.react(&plan);
            } else if !self.state.is_waiting(&plan) && self.sources.iter().all(|s| s.only_rises.is_some() || s.next == Time::MAX) {
                // Nothing will happen any more before something comes from outside.
                let until = self.locks.iter().map(|l| l.0 - 1).min().unwrap_or(Time::MAX).min(until);
                self.sources.iter_mut().filter(|s| s.next != Time::MAX).for_each(|s| s.skip(until));
            }
            self.look_after_clocks();
        }
        true
    }
}
