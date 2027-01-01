//! Adds up what takes the time of each line.

use crate::numbers::{Level, Numbers, Takes, numbers};
use crate::speed::{Controller, Own, Speed, speed};
use crate::supply::{Feed, feed, supply};
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_channel::{Eyes, Models, Sight, Traffic, usual};
use ecad_intent::{Duty, Lane, Memory, MemoryKind, MemoryPin};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Of half a clock, for commands: what Micron takes for a controller that says nothing, 200 ps on each side at
/// DDR3-1600, and for the error of its clock, 30 ps.
const COMMANDS: f64 = 230.0 / 1250.0;
const PICO: f64 = 1e-12;

#[derive(Clone, Default, Debug)]
pub struct Options {
    /// Of data lines, in millions of bits per second, for those who know better.
    pub speed: Option<f64>,
    /// Of the supply of the lines, in volts.
    pub volts: Option<f64>,
    /// Looks only at what is read with these strobes and clocks.
    pub only: Option<HashSet<NetId>>,
}

/// What takes some of the time of a line, or gives some to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Share {
    /// From the edge of a bit to its middle, where it is read.
    Half,
    /// The moment to read is moved to where it suits the whole byte.
    Moved,
    /// What the chip that reads asks for.
    Reader,
    /// How inexact the chip that sends is.
    Sender,
    /// The line comes earlier or later than its strobe or clock.
    Length,
    /// The edge takes its time, and echoes of earlier bits shift it.
    Echoes,
    /// Lines beside it, and beside its strobe.
    Neighbours,
    /// The voltage that it is compared with is not exact.
    Reference,
    /// The supply gives way when many lines switch at once.
    Supply,
}

/// One line, one way.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// Where it is received. A strobe or a clock has two nets.
    pub nets: Vec<NetId>,
    /// The strobe or clock that it is read with.
    pub with: NetId,
    /// The parts that send and receive.
    pub from: u32,
    pub to: u32,
    pub duty: Duty,
    pub lane: Option<Lane>,
    pub channel: Option<char>,
    pub is_read: bool,
    /// What is left over before and after the moment that it is read at, in picoseconds.
    pub left: [f64; 2],
    /// What the worse side is made of. All of them together are what is left.
    pub shares: Vec<(Share, f64)>,
    /// How much later it comes than the strobe or clock that it is read with.
    pub late: f64,
    /// It never gets to the volts that the reader asks for, whenever it is read.
    pub is_shut: bool,
    /// The neighbour that disturbs it the most, and its volts.
    pub loudest: Option<(NetId, f64)>,
    /// How much of its way could not be worked out, in millimetres.
    pub unknown: f64,
    /// The memory looks at it only if it is told to, as at the parity of the commands.
    pub is_extra: bool,
}

impl Line {
    /// On the worse side.
    pub fn spare(&self) -> f64 {
        self.left[0].min(self.left[1])
    }

    pub fn is_good(&self) -> bool {
        self.spare() >= 0.0
    }

    /// Whether it has too little before it is read, so that it comes too late.
    pub fn is_late(&self) -> bool {
        self.left[0] < self.left[1]
    }

    pub fn share(&self, share: Share) -> f64 {
        self.shares.iter().filter(|s| s.0 == share).map(|s| s.1).sum()
    }
}

/// A memory with the chip that uses it.
#[derive(Clone, Debug)]
pub struct Bus {
    pub memory: u32,
    pub controller: Option<u32>,
    pub kind: MemoryKind,
    /// The supply of the lines, and whether the board says it.
    pub volts: f64,
    pub speed: Speed,
    /// `None` if no numbers are known for the kind or the speed, so there is no verdict.
    pub numbers: Option<Numbers>,
    /// What is known of the controller.
    pub known: Option<&'static Controller>,
    /// The board says how long the ways inside of the controller's case are. Those of the memory are in its numbers.
    pub has_case: bool,
    /// How the supply of the lines holds at the controller and at the memory.
    pub feeds: [Option<Feed>; 2],
    /// The worst first.
    pub lines: Vec<Line>,
    /// By how much the strobe of each byte comes later to the memory than the clock, in picoseconds.
    pub strobes: Vec<(Lane, f64)>,
    /// Lines without copper all the way.
    pub open: Vec<NetId>,
    /// The same for a strobe or a clock, with how many lines are read with it. Nothing can be told of those.
    pub blind: Vec<(NetId, usize)>,
}

impl Bus {
    pub fn is_good(&self) -> bool {
        self.numbers.is_some() && self.bad().next().is_none() && self.open.is_empty() && self.blind.is_empty()
    }

    /// Lines without enough time, without those that the memory does not look at by itself.
    pub fn bad(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(|l| !l.is_good() && !l.is_extra)
    }

    /// The byte whose strobe is the furthest from the clock, in picoseconds, if the memory can't take that by itself:
    /// the controller then has to shift it, which is called write levelling.
    pub fn to_level(&self) -> Option<(Lane, f64)> {
        let most = 2.0 * self.bit() * self.numbers.as_ref()?.strobe?;
        let worst = self.strobes.iter().copied().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
        (worst.1.abs() > most).then_some(worst)
    }

    /// How long a bit of data lasts, in picoseconds.
    pub fn bit(&self) -> f64 {
        1e6 / self.speed.rate
    }
}

/// What is known about a memory before its lines are looked at.
struct Plan<'a> {
    memory: &'a Memory,
    controller: Option<u32>,
    volts: f64,
    speed: Speed,
    known: Option<&'static Controller>,
    feeds: [Option<Feed>; 2],
}

fn plans<'a>(advisor: &'a Advisor, board: &Board, options: &Options) -> Vec<Plan<'a>> {
    let all = advisor.intent.memories.iter().filter(|m| m.pins.iter().any(|p| p.duty == Duty::Strobe));
    let each = all.map(|memory| {
        let controller = controller(advisor, memory);
        let value = |p: u32| board.footprints[p as usize].value();
        let name = controller.map(value);
        let known = name.and_then(Controller::named);
        let speed = speed(memory.kind, value(memory.part), name, options.speed);
        Plan { memory, controller, volts: options.volts.unwrap_or_else(|| volts(advisor, board, memory)), speed, known, feeds: [None; 2] }
    });
    each.collect()
}

/// The part that is on most data lines of a memory, and no memory itself.
fn controller(advisor: &Advisor, memory: &Memory) -> Option<u32> {
    let is_memory = |p: u32| advisor.intent.memories.iter().any(|m| m.part == p);
    let mut count: BTreeMap<u32, usize> = BTreeMap::new();
    for p in memory.pins.iter().filter(|p| p.duty == Duty::Data) {
        let nets = advisor.intent.line(p.net).iter();
        let mut parts: Vec<u32> = nets.flat_map(|n| &advisor.roles.nets[n.0 as usize].pads).map(|p| p.part).collect();
        parts.sort_unstable();
        parts.dedup();
        parts.retain(|&p| !is_memory(p) && !ecad_channel::is_small(advisor.roles.parts[p as usize].kind));
        parts.into_iter().for_each(|p| *count.entry(p).or_default() += 1);
    }
    count.into_iter().max_by_key(|&(_, n)| n).map(|(p, _)| p)
}

/// The supply of a memory's lines: what the names of its supplies say, else its part number, else what is usual.
fn volts(advisor: &Advisor, board: &Board, memory: &Memory) -> f64 {
    let range = match memory.kind {
        MemoryKind::Ddr3 => 1.2..=1.6,
        MemoryKind::Ddr4 => 1.1..=1.3,
        _ => 1.0..=1.2,
    };
    let pads = &advisor.roles.parts[memory.part as usize].pads;
    let told = pads.iter().filter_map(|p| advisor.intent.net(p.net).volts).find(|v| range.contains(v));
    let name = board.footprints[memory.part as usize].value().to_uppercase();
    let is_low = name.contains("DDR3L") || name.starts_with("MT41K") || name.starts_with("D25");
    told.unwrap_or(match memory.kind {
        MemoryKind::Ddr3 if is_low => 1.35,
        MemoryKind::Ddr3 => 1.5,
        MemoryKind::Ddr4 => 1.2,
        _ => 1.1,
    })
}

/// What goes over each line of a board with memories at the speeds that they really have.
pub fn traffic<'a>(advisor: &'a Advisor, board: &Board, options: &Options) -> impl Fn(NetId, Option<Duty>) -> Option<Traffic> + Sync + use<'a> {
    let mut own: HashMap<NetId, (f64, f64)> = HashMap::new();
    for plan in plans(advisor, board, options) {
        for p in &plan.memory.pins {
            for &net in advisor.intent.line(p.net) {
                own.insert(net, (plan.speed.rate * 1e6, plan.volts));
            }
        }
    }
    move |net, duty| {
        let t = usual(advisor, net, duty)?;
        let Some(&(speed, volts)) = own.get(&net) else { return Some(t) };
        // What is usual stands for the quickest ones. A slower one has the same drivers with the same edges.
        let data = usual(advisor, net, Some(Duty::Data)).map_or(t.speed, |d| d.speed);
        let supply = match advisor.intent.net(net).bus {
            ecad_intent::Bus::Memory(MemoryKind::Ddr3) => 1.5,
            ecad_intent::Bus::Memory(MemoryKind::Ddr4) => 1.2,
            _ => 1.1,
        };
        Some(Traffic { speed: speed * t.speed / data, volts: t.volts * volts / supply, ..t })
    }
}

/// How far apart lines that are read together should be at most when tracks are laid, in picoseconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Aim {
    /// A byte with its strobe.
    pub data: f64,
    /// The commands with their clock.
    pub commands: f64,
}

/// A quarter of what both chips leave over. The rest is for echoes, neighbours, supply and the ways inside of the chips,
/// which nobody knows before the tracks are there.
const PART: f64 = 0.25;

/// What to go by for each memory, by its part, before there are tracks. Nothing for those without public numbers.
pub fn aims(advisor: &Advisor, board: &Board) -> HashMap<u32, Aim> {
    let all = plans(advisor, board, &Options::default());
    let of = |plan: Plan| {
        let n = numbers(plan.memory.kind, plan.speed.rate, plan.volts)?;
        let chips = plan.chips(&n);
        let least = |c: &Chips| (PART * c.left().into_iter().fold(f64::INFINITY, f64::min)).floor();
        let aim = Aim { data: least(&chips.writes).min(least(&chips.reads)).clamp(2.0, 20.0), commands: least(&chips.takes).clamp(3.0, 40.0) };
        Some((plan.memory.part, aim))
    };
    all.into_iter().filter_map(of).collect()
}

/// What is left over for each line of each memory on a board.
pub fn check(advisor: &Advisor, board: &Board, options: &Options, models: Option<&Models>) -> Vec<Bus> {
    let mut plans = plans(advisor, board, options);
    if plans.is_empty() {
        return Vec::new();
    }
    for plan in &mut plans {
        let Some(net) = supply(advisor, plan.memory) else { continue };
        let lines = plan.memory.pins.iter().filter(|p| matches!(p.duty, Duty::Data | Duty::Strobe)).count();
        let of = |part: u32, lines: usize, is_memory: bool| feed(advisor, board, part, net, lines, plan.volts, is_memory);
        // The controller drives the data of all memories at once.
        let all = advisor.intent.memories.iter().filter(|m| supply(advisor, m) == Some(net));
        let all = all.flat_map(|m| &m.pins).filter(|p| matches!(p.duty, Duty::Data | Duty::Strobe)).count();
        plan.feeds = [plan.controller.and_then(|c| of(c, all, false)), of(plan.memory.part, lines, true)];
    }
    let eyes = Eyes::told(advisor, board, traffic(advisor, board, options), models);
    let line_of = |n: NetId| advisor.intent.net(n).line;
    let mut wanted: HashSet<u32> = HashSet::new();
    let is_strobe = |p: &&MemoryPin| matches!(p.duty, Duty::Strobe | Duty::Clock);
    for memory in plans.iter().map(|p| p.memory) {
        let groups = memory.lanes().into_iter().map(|l| memory.of_lane(l).collect::<Vec<_>>());
        let commands = memory.channels().into_iter().map(|c| memory.commands(c).collect::<Vec<_>>());
        for group in groups.chain(commands) {
            let is_asked = |only: &HashSet<NetId>| group.iter().copied().filter(is_strobe).any(|p| only.contains(&p.net));
            if options.only.as_ref().is_none_or(is_asked) {
                group.iter().filter(|p| p.duty != Duty::Slow).for_each(|p| _ = wanted.insert(line_of(p.net)));
            }
        }
    }
    let sights = eyes.sights(|nets| nets.iter().any(|&n| wanted.contains(&line_of(n))));
    let mut seen: HashMap<(u32, u32, u32), &Sight> = HashMap::new();
    for s in &sights {
        for &n in &s.nets {
            seen.insert((line_of(n), s.from, s.to), s);
        }
    }
    let find = |net: NetId, from: u32, to: u32| seen.get(&(line_of(net), from, to)).copied();
    let pin = |p: &MemoryPin, part: u32| advisor.roles.parts[part as usize].pads[p.pad as usize].function.to_uppercase();
    // A memory never sends its masks.
    let is_mask = |p: &MemoryPin, part: u32| pin(p, part).split('/').any(|n| n.contains("DM") || n.contains("DQM"));
    let what = |p: &MemoryPin, part: u32| Pin { is_mask: is_mask(p, part), is_extra: pin(p, part).split('/').any(|n| n.starts_with("PAR")) };
    let is_asked = |with: NetId| options.only.as_ref().is_none_or(|only| only.contains(&with));
    let has_case = |plan: &Plan| plan.memory.pins.iter().any(|p| plan.controller.is_some_and(|c| advisor.knows_case(p.net, c)));
    plans.iter().map(|plan| Bus { has_case: has_case(plan), ..plan.bus(&find, &|p| what(p, plan.memory.part), &is_asked) }).collect()
}

/// What the name of a pin says beside its duty.
struct Pin {
    is_mask: bool,
    is_extra: bool,
}

/// How inexact a sender is before and after the middle of the bit, and what the reader asks for.
struct Chips {
    sender: [f64; 2],
    reader: Takes,
    /// For how much of a bit the reader looks later than the middle of what it is read with.
    reference: f64,
    /// By how many volts less is sent when the supply gives way.
    dip: f64,
    half: f64,
}

/// Both chips, for each way that lines go.
struct Ways {
    writes: Chips,
    reads: Chips,
    takes: Chips,
}

/// A line before the moment to read it is known.
struct Found {
    /// By side. The time that is left and what it is made of.
    sides: [(f64, Vec<(Share, f64)>); 2],
    late: f64,
    is_shut: bool,
}

impl Plan<'_> {
    fn chips(&self, n: &Numbers) -> Ways {
        let bit = 1e6 / self.speed.rate;
        let clock = 2.0 * bit;
        let own = self.known.and_then(|k| k.own);
        // A controller that says nothing is taken to be as exact as the memory itself.
        let data = own.map_or(n.sends, |o| (o.data)(bit));
        let commands = own.map_or([COMMANDS * clock; 2], |o| (o.commands)(clock));
        // The sender has less to send, and the middle that the reader ends its lines at moves by half.
        let [there, here] = self.feeds.map(|f| f.map_or(0.0, |f| f.dip));
        let (out, back) = (there + here / 2.0, here + there / 2.0);
        let chips = |sender, reader: &Takes, dip, half| Chips { sender, reader: reader.clone(), reference: n.reference, dip, half };
        Ways {
            writes: chips(data, &n.data, out, bit / 2.0),
            reads: chips(n.sends, own.map(|o| heard(o, bit)).as_ref().unwrap_or(&n.data), back, bit / 2.0),
            takes: chips(commands, &n.commands, out, bit),
        }
    }

    fn bus<'s>(&self, find: &impl Fn(NetId, u32, u32) -> Option<&'s Sight>, pin: &dyn Fn(&MemoryPin) -> Pin, is_asked: &dyn Fn(NetId) -> bool) -> Bus {
        let memory = self.memory;
        let numbers = numbers(memory.kind, self.speed.rate, self.volts);
        let mut bus = Bus {
            memory: memory.part,
            controller: self.controller,
            kind: memory.kind,
            volts: self.volts,
            speed: self.speed.clone(),
            numbers: None,
            known: self.known,
            has_case: false,
            feeds: self.feeds,
            lines: Vec::new(),
            strobes: Vec::new(),
            open: Vec::new(),
            blind: Vec::new(),
        };
        let (Some(controller), Some(n)) = (self.controller, numbers) else { return bus };
        let is_trained = n.is_trained || self.known.is_some_and(|k| k.is_trained);
        let chips = self.chips(&n);

        for lane in memory.lanes() {
            let way = |duty: Duty| {
                let mut pins: Box<dyn Iterator<Item = &MemoryPin>> = match duty {
                    Duty::Clock => Box::new(memory.commands(lane.channel)),
                    _ => Box::new(memory.of_lane(lane)),
                };
                find(pins.find(|p| p.duty == duty && p.is_positive != Some(false))?.net, controller, memory.part).filter(|s| s.missing.is_none())
            };
            if let (Some(s), Some(c)) = (way(Duty::Strobe), way(Duty::Clock)) {
                bus.strobes.push((lane, (s.eye.edge - c.eye.edge) / PICO));
            }
            let strobe = memory.of_lane(lane).find(|p| p.duty == Duty::Strobe && p.is_positive != Some(false));
            for is_read in [false, true] {
                let (from, to, both) = if is_read { (memory.part, controller, &chips.reads) } else { (controller, memory.part, &chips.writes) };
                let Some(net) = strobe.map(|s| s.net).filter(|&n| is_asked(n)) else { continue };
                let data = || memory.of_lane(lane).filter(|p| p.duty == Duty::Data && !(is_read && pin(p).is_mask));
                let strobe = match whole(find(net, from, to), net) {
                    Ok(s) => s,
                    Err(open) => {
                        bus.blind.push((open, data().count()));
                        bus.open.extend(data().map(|p| p.net).filter(|&n| find(n, from, to).is_none()));
                        continue;
                    }
                };
                let mut all = Vec::new();
                for p in data() {
                    match find(p.net, from, to) {
                        Some(s) => all.push((s, both.line(s, strobe, true))),
                        None => bus.open.push(p.net),
                    }
                }
                let moved = if is_trained { best_moment(&all.iter().map(|l| l.1.left()).collect::<Vec<_>>()) } else { 0.0 };
                bus.lines.extend(all.into_iter().map(|(s, f)| f.told(s, net, Duty::Data, Some(lane), lane.channel, is_read, moved)));
            }
        }
        for channel in memory.channels() {
            let mut pins = memory.commands(channel);
            let Some(c) = pins.find(|p| p.duty == Duty::Clock && p.is_positive != Some(false)) else { continue };
            let net = c.net;
            if !is_asked(net) {
                continue;
            }
            let commands = || memory.commands(channel).filter(|p| p.duty == Duty::Command);
            let c = match whole(find(net, controller, memory.part), net) {
                Ok(c) => c,
                Err(open) => {
                    bus.blind.push((open, commands().count()));
                    bus.open.extend(commands().map(|p| p.net).filter(|&n| find(n, controller, memory.part).is_none()));
                    continue;
                }
            };
            for p in commands() {
                match find(p.net, controller, memory.part) {
                    Some(s) => {
                        let found = chips.takes.line(s, c, false);
                        let line = found.told(s, net, Duty::Command, None, channel, false, 0.0);
                        bus.lines.push(Line { is_extra: pin(p).is_extra, ..line });
                    }
                    None => bus.open.push(p.net),
                }
            }
        }
        bus.open.sort_unstable();
        bus.open.dedup();
        // Once for both ways, with the more of the two.
        bus.blind.sort_unstable_by(|a, b| (a.0, b.1).cmp(&(b.0, a.1)));
        bus.blind.dedup_by_key(|b| b.0);
        bus.lines.sort_by(|a, b| a.spare().total_cmp(&b.spare()));
        bus.numbers = Some(n);
        bus
    }
}

/// A strobe or clock if both of its lines arrive, else the one that does not.
fn whole(sight: Option<&Sight>, net: NetId) -> Result<&Sight, NetId> {
    let sight = sight.ok_or(net)?;
    sight.missing.map_or(Ok(sight), Err)
}

/// What a controller needs to see, as levels around the moment that it reads at.
fn heard(own: Own, bit: f64) -> Takes {
    let [before, after] = (own.hears)(bit).map(|ps| vec![Level { volts: 0.0, ps }]);
    Takes { before: vec![before], after }
}

/// By how much later the whole byte is best read, in picoseconds: where the most lines are read well, and of those with
/// the most to spare.
fn best_moment(all: &[[f64; 2]]) -> f64 {
    let mut best = (0, f64::NEG_INFINITY, 0.0);
    for a in all {
        for b in all {
            let moved = (b[1] - a[0]) / 2.0;
            let spares = || all.iter().map(|l| (l[0] + moved).min(l[1] - moved));
            let count = spares().filter(|s| *s >= 0.0).count();
            let least = spares().filter(|s| count == 0 || *s >= 0.0).fold(f64::INFINITY, f64::min);
            if (count, least) > (best.0, best.1) {
                best = (count, least, moved);
            }
        }
    }
    best.2
}

impl Chips {
    /// What both chips leave before and after, if nothing else took any.
    fn left(&self) -> [f64; 2] {
        let most = |levels: &[Level]| levels.iter().map(|l| l.ps).fold(0.0, f64::max);
        let before = self.reader.before.iter().map(|b| most(b)).fold(f64::INFINITY, f64::min);
        [self.half - self.sender[0] - before, self.half - self.sender[1] - most(&self.reader.after)]
    }

    /// Adds up both sides of a line that is read with a strobe or a clock. `is_strobe`: one that begins anew each time.
    fn line(&self, s: &Sight, with: &Sight, is_strobe: bool) -> Found {
        let ps = |seconds: f64| seconds / PICO;
        let (own, edge) = (&s.eye, &with.eye);
        // A strobe that goes up and down all the time has its edges elsewhere than its first one.
        let first = if is_strobe { edge.edge } else { edge.beat };
        let middle = ps(edge.beat);
        let apart = [middle - ps(edge.beat.min(first)), ps(edge.beat.max(first)) - middle];
        // Neighbours shift the edge of the strobe too.
        let shift = |side: usize| match (edge.times(0.0, true), edge.times(0.0, false)) {
            (Some(calm), Some(loud)) => ps(loud[side] - calm[side]).abs(),
            _ => self.half,
        };
        let arrives = ps(own.edge);
        let mut is_shut = false;
        let mut side = |k: usize, levels: &[Level]| -> (f64, Vec<(Share, f64)>) {
            let sign = [1.0, -1.0][k];
            let jitter = shift(k);
            let each = levels.iter().map(|l| {
                // How long before the edge that reads it, or after it, a level is kept.
                let time = |volts: f64, is_calm: bool| own.times(2.0 * volts, is_calm).map(|t| ps(t[k]));
                let calm = time(l.volts, true);
                let exact = time(l.volts + self.reference, true);
                let less = time(l.volts + self.reference + self.dip, true);
                let loud = time(l.volts + self.reference + self.dip, false);
                let bound = arrives + k as f64 * 2.0 * self.half;
                // What never gets there is lost for the whole time.
                let lost = bound + sign * 2.0 * self.half;
                is_shut |= loud.is_none();
                let [calm, exact, less, loud] = [calm, exact, less, loud].map(|t| t.unwrap_or(lost));
                let shares = vec![
                    (Share::Half, self.half),
                    (Share::Reader, -l.ps),
                    (Share::Sender, -self.sender[k]),
                    (Share::Length, sign * (middle - arrives)),
                    (Share::Echoes, -sign * (calm - bound) - apart[k]),
                    (Share::Reference, -sign * (exact - calm)),
                    (Share::Supply, -sign * (less - exact)),
                    (Share::Neighbours, -sign * (loud - less) - jitter),
                ];
                (shares.iter().map(|s| s.1).sum::<f64>(), shares)
            });
            each.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f64::INFINITY, Vec::new()))
        };
        let before = self.reader.before.iter().map(|c| side(0, c)).max_by(|a, b| a.0.total_cmp(&b.0));
        let sides = [before.unwrap_or((f64::INFINITY, Vec::new())), side(1, &self.reader.after)];
        Found { sides, late: arrives - middle, is_shut }
    }
}

impl Found {
    fn left(&self) -> [f64; 2] {
        [self.sides[0].0, self.sides[1].0]
    }

    fn told(self, s: &Sight, with: NetId, duty: Duty, lane: Option<Lane>, channel: Option<char>, is_read: bool, moved: f64) -> Line {
        let left = self.left();
        let left = [left[0] + moved, left[1] - moved];
        let worse = usize::from(left[1] < left[0]);
        let [before, after] = self.sides;
        let mut shares = if worse == 0 { before.1 } else { after.1 };
        if moved != 0.0 {
            shares.insert(1, (Share::Moved, [moved, -moved][worse]));
        }
        Line {
            nets: s.nets.clone(),
            with,
            from: s.from,
            to: s.to,
            duty,
            lane,
            channel,
            is_read,
            left,
            shares,
            late: self.late,
            is_shut: self.is_shut,
            loudest: s.noises.first().copied(),
            unknown: s.unknown,
            is_extra: false,
        }
    }
}
