//! What each receiver on a board sees: the eye of every fast signal, with what its own echoes and the
//! tracks beside it take from it.
//!
//! Signals are worked out one by one, each with all its tracks, holes, pads and small parts. What
//! one does to another is added to that, by what the two are to each other in every short stretch
//! where they are side by side. Neighbours take next to nothing from each other, so this is as good
//! as working out all of them at once, and thousands of times quicker.
//!
//! Not in it: jitter and noise of the chips, tracks on the next signal layer, and holes beside holes.

use crate::channel::{Channel, Without};
use crate::models::Models;
use crate::pins::{Die, Ends, Named, step_of, worked};
use crate::traffic::Traffic;
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_geom::{MM, Nm, Pt, Rect};
use ecad_ibis::Side;
use ecad_intent::{Duty, Lane};
use ecad_roles::Kind;
use ecad_schematic::PinKind;
use ecad_shape::Tree;
use ecad_signal::Place;
use ecad_wave::beside::{Between, between, silence};
use ecad_wave::{Beside, Branch, Clocking, Complex, Eye, GROUND, Line, Network, Node, Port, STEPS, Wave, worst};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

/// How far a neighbour can be, in heights over the plane, and at most, in millimetres.
const HEIGHTS: f64 = 5.0;
const REACH: f64 = 2.0;
/// Tracks at a larger angle than this do not count as side by side: the sine of 30 degrees.
const ASKEW: f64 = 0.5;
/// How often echoes go to and fro before they are gone.
const ECHOES: f64 = 12.0;
/// Of a wave in a board, in seconds for each millimetre.
const SLOWEST: f64 = 7.5e-12;
/// The way from the ball of a chip to its silicon, where the footprint does not tell, in ohms.
const PACKAGE: f64 = 50.0;
/// What a part against static discharge holds: for slow lines, and for those of 1 Gbit/s and more.
const PROTECTION: [f64; 2] = [2e-12, 0.5e-12];
/// What comes through as less than this part of what was sent has no way at all.
const NOTHING: f64 = 1e-3;
/// More chips on one signal are not tried each with each.
const WAYS: usize = 12;
/// Edges that files tell are sorted into kinds that are apart by this factor, as each kind has to be worked out.
const KINDS: f64 = 1.25;

/// What a receiver sees of a signal.
#[derive(Clone, Debug)]
pub struct Sight {
    /// One net, or the two of a pair with the positive one first, where the signal is received.
    pub nets: Vec<NetId>,
    /// The parts that send and receive, by their place among the parts of the board.
    pub from: u32,
    pub to: u32,
    pub traffic: Traffic,
    pub eye: Eye,
    /// What the quickest change of ones and zeros loses against slow ones, in decibels.
    pub loss: f64,
    /// What each neighbour does at the worst time, in volts, the loudest first.
    pub noises: Vec<(NetId, f64)>,
    /// How much of the way could not be worked out, in millimetres.
    pub unknown: f64,
    /// The models of the chip that sends and of the one that receives. `None` for usual values.
    pub models: [Option<Named>; 2],
    /// Where the volts at the receiver are known: the most of a zero and the least of a one, for the places in the bit
    /// that the eye has.
    pub levels: Option<Vec<[f64; 2]>>,
    /// What the maker of the receiver says it takes for a zero and for a one.
    pub wants: Option<[f64; 2]>,
    signal: usize,
}

impl Sight {
    /// How high the eye is for as long as the receiver needs it, in volts.
    pub fn height(&self) -> f64 {
        self.eye.height_for(self.traffic.limit.map_or(0.0, |l| l.part))
    }

    /// Volts that zeros and ones have to spare against what the maker of the receiver asks for, if both are known.
    pub fn spare(&self) -> Option<[f64; 2]> {
        let ([low, high], levels) = (self.wants?, self.levels.as_ref()?);
        let part = self.traffic.limit.map_or(0.0, |l| l.part);
        let count = ((part * STEPS as f64).ceil() as usize).clamp(1, STEPS);
        let worst = |w: &[[f64; 2]]| {
            w.iter().fold([f64::INFINITY; 2], |s, l| [s[0].min(low - l[0]), s[1].min(l[1] - high)])
        };
        let least = |s: &[f64; 2]| s[0].min(s[1]);
        levels.windows(count).map(worst).max_by(|a, b| least(a).total_cmp(&least(b)))
    }

    /// Whether the receiver sees enough. `None` where no limit is known.
    pub fn is_open(&self) -> Option<bool> {
        if let Some(spare) = self.spare() {
            return Some(spare.iter().all(|s| *s >= 0.0));
        }
        self.traffic.limit.map(|l| self.height() >= l.volts)
    }
}

/// Which signals keep time with each other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Beat {
    /// By memory and lane.
    Lane(usize, Lane),
    Commands(usize, Option<char>),
}

/// A signal with all that can send and receive it.
pub(crate) struct Signal {
    pub channel: Channel,
    pub traffic: Traffic,
    beat: Option<Beat>,
    is_memory: bool,
    pub ways: Vec<Way>,
}

/// From one part to another one.
pub(crate) struct Way {
    pub from: u32,
    pub to: u32,
    /// At the silicon, the positive line first.
    pub ports: Vec<Port>,
    pub nets: Vec<NetId>,
    /// The traffic of the signal, with what the files of the makers say about both chips.
    pub traffic: Traffic,
    pub ends: Ends,
    /// Whether a memory listens. `None` for all that has nothing to do with memories.
    is_write: Option<bool>,
}

/// Two tracks of different signals side by side.
#[derive(Clone, Debug)]
struct Near {
    /// Of the disturbed one: the stretch in its circuit and the track of it.
    stretch: usize,
    track: usize,
    /// The other signal, and the same of it.
    other: usize,
    other_stretch: usize,
    other_track: usize,
    beside: Beside,
    /// The cut across all their tracks, and which two of them these are.
    cut: Cut,
    tracks: [usize; 2],
}

/// The place, and the widths of the tracks with the gaps between them.
type Cut = (Place, Vec<Nm>);

/// By stretch in the circuit and track.
type Waves = HashMap<(usize, usize), Wave>;

/// A line with both of its chips.
pub struct Circuit {
    pub network: Network,
    /// The silicon that sends and that which listens. The network holds their farads already.
    pub at: [Node; 2],
    /// Amperes that flow into points of the network from supplies.
    pub feeds: Vec<(Node, f64)>,
    pub sender: ecad_ibis::Buffer,
    pub hearer: ecad_ibis::Buffer,
}

/// All fast signals of a board, ready to be looked at.
pub struct Eyes<'a> {
    advisor: &'a Advisor,
    models: Option<&'a Models>,
    signals: Vec<Signal>,
    beside: Vec<Vec<Near>>,
    /// Lines of all tracks of two signals side by side.
    lines: HashMap<Cut, Line>,
    /// What two of their tracks are to each other, for each kind of bit.
    between: Mutex<HashMap<(Cut, [usize; 2], (u64, u64)), Arc<Between>>>,
    /// How long echoes last, for each kind of bit.
    lasting: HashMap<(u64, u64), f64>,
}

impl<'a> Eyes<'a> {
    /// `speed` gives other bits per second than the usual ones, where the person knows better.
    pub fn new(advisor: &'a Advisor, board: &Board, speed: impl Fn(NetId) -> Option<f64> + Sync) -> Eyes<'a> {
        Eyes::with(advisor, board, speed, None)
    }

    /// The same with the files of chip makers where there are some.
    pub fn with(
        advisor: &'a Advisor,
        board: &Board,
        speed: impl Fn(NetId) -> Option<f64> + Sync,
        models: Option<&'a Models>,
    ) -> Eyes<'a> {
        let traffic = |net: NetId, duty: Option<Duty>| {
            let bus = advisor.intent.line(net).iter().map(|&n| advisor.intent.net(n).bus);
            let traffic = bus.filter_map(|b| Traffic::of(b, duty)).next()?;
            Some(speed(net).map_or(traffic, |s| traffic.at(s)))
        };
        let signals = Signal::all(advisor, board, &traffic, models);
        let mut lasting: HashMap<(u64, u64), f64> = HashMap::new();
        for s in &signals {
            let one = lasting.entry(kind_of(&s.traffic)).or_default();
            *one = one.max(lasts(s));
        }
        let mut beside = beside(advisor, &signals);
        let mut cuts: Vec<Cut> = beside.iter().flatten().map(|n| n.cut.clone()).collect();
        cuts.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.layer.cmp(&b.0.layer)));
        cuts.dedup();
        let line = |c: &Cut| Some((c.clone(), Line::of(&advisor.lines, &c.0, &c.1, advisor.lines.surface())?));
        let lines: HashMap<Cut, Line> = cuts.par_iter().filter_map(line).collect();
        beside.iter_mut().for_each(|b| b.retain(|n| lines.contains_key(&n.cut)));
        Eyes { advisor, models, signals, beside, lines, between: Mutex::default(), lasting }
    }

    /// Only the signals of these nets, and as if they had no neighbours: much quicker, for comparing.
    pub fn alone(
        advisor: &'a Advisor,
        board: &Board,
        speed: impl Fn(NetId) -> Option<f64> + Sync,
        nets: &HashSet<NetId>,
    ) -> Eyes<'a> {
        let traffic = |net: NetId, duty: Option<Duty>| {
            let line = advisor.intent.line(net);
            let partner = line.iter().filter_map(|&n| advisor.intent.net(n).partner);
            if !line.iter().copied().chain(partner).any(|n| nets.contains(&n)) {
                return None;
            }
            let traffic = line.iter().filter_map(|&n| Traffic::of(advisor.intent.net(n).bus, duty)).next()?;
            Some(speed(net).map_or(traffic, |s| traffic.at(s)))
        };
        let signals = Signal::all(advisor, board, &traffic, None);
        let mut lasting: HashMap<(u64, u64), f64> = HashMap::new();
        for s in &signals {
            let one = lasting.entry(kind_of(&s.traffic)).or_default();
            *one = one.max(lasts(s));
        }
        let beside = vec![Vec::new(); signals.len()];
        Eyes { advisor, models: None, signals, beside, lines: HashMap::new(), between: Mutex::default(), lasting }
    }

    fn clocking(&self, traffic: &Traffic) -> Clocking {
        Clocking::new(traffic.bit(), traffic.edge, self.lasting[&kind_of(traffic)])
    }

    /// The nets that there is something to see of.
    pub fn nets(&self) -> impl Iterator<Item = &[NetId]> {
        self.signals.iter().map(|s| &*s.channel.nets)
    }

    /// The eye at each receiver of the signals that `is_wanted` says yes to.
    pub fn sights(&self, is_wanted: impl Fn(&[NetId]) -> bool) -> Vec<Sight> {
        let wanted: Vec<usize> =
            (0..self.signals.len()).filter(|&i| is_wanted(&self.signals[i].channel.nets)).collect();
        // Which tracks have to be known, of the disturbed ones and of those that disturb them.
        let mut needed: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.signals.len()];
        for b in wanted.iter().flat_map(|&i| &self.beside[i]) {
            needed[b.other].push((b.other_stretch, b.other_track));
        }
        needed.iter_mut().for_each(|n| {
            n.sort_unstable();
            n.dedup();
        });
        let mut is_quiet = vec![false; self.signals.len()];
        wanted.iter().for_each(|&i| is_quiet[i] = true);
        let all: Vec<usize> = (0..self.signals.len()).filter(|&i| is_quiet[i] || !needed[i].is_empty()).collect();
        let solved = all.par_iter().map(|&i| (i, self.ways(i, &needed[i], is_quiet[i])));
        let solved: HashMap<usize, Vec<Solution>> = solved.collect();
        let each = wanted.par_iter().flat_map(|&i| {
            let others = self.others_heard(i, &solved[&i]);
            let sight = |(w, others)| self.sight(i, w, &solved, others);
            others.into_par_iter().enumerate().filter_map(sight).collect::<Vec<_>>()
        });
        each.collect()
    }

    /// How each way of a signal hears what comes in along it, for each kind of bit around it that is not its own.
    fn others_heard(&self, signal: usize, solved: &[Solution]) -> Vec<HashMap<(u64, u64), Waves>> {
        let s = &self.signals[signal];
        let mut out = vec![HashMap::new(); s.ways.len()];
        let mut done = HashSet::from([kind_of(&s.traffic)]);
        let needed = self.listens(signal);
        // Ways that lead nowhere are not asked.
        let asked: Vec<usize> = (0..s.ways.len()).filter(|&w| solved[w].through.is_some()).collect();
        let ears: Vec<_> = asked.iter().map(|&w| s.ear(&s.ways[w])).collect();
        let loaded: Vec<_> = asked.iter().map(|&w| s.channel.network.with(&s.ways[w].ports)).collect();
        let loaded: Vec<_> = loaded.iter().collect();
        for b in &self.beside[signal] {
            let traffic = &self.signals[b.other].traffic;
            if !done.insert(kind_of(traffic)) {
                continue;
            }
            let one = |i: usize, at: &mut ecad_wave::Solved| {
                let volts = at.fed(&ears[i]);
                along(at, &volts, &needed)
            };
            let all = ecad_wave::Loaded::each_of(&loaded, &self.clocking(traffic).hertz(), one);
            for (&way, all) in asked.iter().zip(all) {
                let all = all.map(|all| by_track(&needed, &all)).unwrap_or_default();
                out[way].insert(kind_of(traffic), all);
            }
        }
        out
    }

    /// The tracks of a signal that have others beside them.
    fn listens(&self, signal: usize) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = self.beside[signal].iter().map(|b| (b.stretch, b.track)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Each way of a signal at the frequencies of its own bits. `needed` are the tracks that disturb others, and
    /// without `is_quiet` nobody asks what it hears itself.
    fn ways(&self, signal: usize, needed: &[(usize, usize)], is_quiet: bool) -> Vec<Solution> {
        let s = &self.signals[signal];
        let own = kind_of(&s.traffic);
        let is_heard = is_quiet && self.beside[signal].iter().any(|b| kind_of(&self.signals[b.other].traffic) == own);
        let listens = if is_heard { self.listens(signal) } else { Vec::new() };
        let ends: Vec<_> = s.ways.iter().map(|w| (s.feed(w), s.ear(w))).collect();
        let loaded: Vec<_> = s.ways.iter().map(|w| s.channel.network.with(&w.ports)).collect();
        // All from one solution: that is most of the work.
        let one = |way: usize, at: &mut ecad_wave::Solved| {
            let (feed, ear) = &ends[way];
            let volts = at.fed(feed);
            let sent = along(at, &volts, needed);
            let heard = if listens.is_empty() { Wave::new() } else {
                let volts = at.fed(ear);
                along(at, &volts, &listens)
            };
            (arriving(&volts, ear), (sent, heard))
        };
        let hertz = self.clocking(&s.traffic).hertz();
        let all = ecad_wave::Loaded::each_of(&loaded.iter().collect::<Vec<_>>(), &hertz, one);
        let solution = |all: Result<Vec<(Complex, (Wave, Wave))>, _>| {
            let Ok(all) = all else { return Solution::default() };
            let (through, all): (Vec<_>, Vec<_>) = all.into_iter().unzip();
            let (sent, heard): (Vec<_>, Vec<_>) = all.into_iter().unzip();
            Solution { sent: by_track(needed, &sent), through: Some(through), hears: by_track(&listens, &heard) }
        };
        all.into_iter().map(solution).collect()
    }

    /// `others` is what [`Eyes::others_heard`] gives for this way.
    fn sight(
        &self,
        signal: usize,
        way: usize,
        solved: &HashMap<usize, Vec<Solution>>,
        others: HashMap<(u64, u64), Waves>,
    ) -> Option<Sight> {
        let s = &self.signals[signal];
        let w = &s.ways[way];
        let clocking = self.clocking(&s.traffic);
        let own = &solved[&signal][way];
        let (through, loss) = s.arrives(own.through.clone()?, &clocking)?;

        let mut by_other: BTreeMap<usize, Vec<&Near>> = BTreeMap::new();
        for b in &self.beside[signal] {
            by_other.entry(b.other).or_default().push(b);
        }
        let (mut together, mut more, mut noises) = (Vec::new(), 0.0, Vec::new());
        for (other, places) in by_other {
            let o = &self.signals[other];
            let theirs = self.clocking(&o.traffic);
            let hears = if kind_of(&o.traffic) == kind_of(&s.traffic) { &own.hears } else { &others[&kind_of(&o.traffic)] };
            let is_same = s.beat.is_some() && s.beat == o.beat;
            // A clock has two bits for each one of a command.
            let is_in_time = is_same && kind_of(&s.traffic) == kind_of(&o.traffic);
            let mut loudest: Option<(f64, Vec<f64>)> = None;
            for (i, one) in o.ways.iter().enumerate() {
                // Memories are written to or read from, never both at once.
                let is_against = one.is_write != w.is_write && s.shares_lines(w, o, one);
                let is_elsewhere = is_same && one.from != w.from;
                if is_against || is_elsewhere {
                    continue;
                }
                let Some(waves) = solved.get(&other).map(|all| &all[i].sent) else { continue };
                let pulse = theirs.pulse(&self.noise(&places, hears, waves, &o.traffic));
                let size = worst(&pulse);
                if loudest.as_ref().is_none_or(|l| l.0 < size) {
                    loudest = Some((size, pulse));
                }
            }
            let Some((size, pulse)) = loudest else { continue };
            noises.push((o.ways[0].nets[0], size));
            if is_in_time {
                together.push(pulse);
            } else {
                more += size;
            }
        }
        noises.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (eye, levels) = s.eye(w, &clocking, &through, &together, more);
        let (nets, unknown) = (w.nets.clone(), s.channel.unknown);
        // Memories and pairs go by their standards.
        let is_logic = !s.is_memory && w.nets.len() == 1;
        let wants = w.ends.wants().filter(|_| is_logic && levels.is_some());
        let traffic = Traffic { limit: s.traffic.limit, ..w.traffic };
        Some(Sight { nets, from: w.from, to: w.to, traffic, eye, loss, noises, unknown, models: w.ends.named(), levels, wants, signal })
    }

    /// What comes out at the receiver from another signal with such bits.
    fn noise(&self, places: &[&Near], hears: &Waves, sent: &Waves, traffic: &Traffic) -> Vec<Complex> {
        let hertz = self.clocking(traffic).hertz();
        let mut out = silence(&hertz);
        for n in places {
            let own = hears.get(&(n.stretch, n.track));
            if let (Some(heard), Some(sent)) = (own, sent.get(&(n.other_stretch, n.other_track))) {
                n.beside.add(&self.between(n, traffic, &hertz), sent, heard, &mut out);
            }
        }
        out.iter_mut().zip(&hertz).for_each(|(o, &f)| *o = *o * traffic.shape(f));
        out
    }

    fn between(&self, near: &Near, traffic: &Traffic, hertz: &[f64]) -> Arc<Between> {
        let key = (near.cut.clone(), near.tracks, kind_of(traffic));
        let known = || self.between.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = known().get(&key) {
            return known.clone();
        }
        let new = Arc::new(between(&self.lines[&near.cut], near.tracks[0], near.tracks[1], hertz));
        known().entry(key).or_insert(new).clone()
    }

    /// The parts that send or receive on the signal of a sight, besides those two.
    pub(crate) fn others(&self, sight: &Sight) -> Vec<u32> {
        let s = &self.signals[sight.signal];
        let mut out: Vec<u32> = s.ways.iter().flat_map(|w| [w.from, w.to]).collect();
        out.retain(|&p| p != sight.from && p != sight.to);
        out.sort_unstable();
        out.dedup();
        out
    }

    pub(crate) fn channel(&self, sight: &Sight) -> &Channel {
        &self.signals[sight.signal].channel
    }

    /// The eye of a sight if something were not there, with the noise that it has now.
    pub(crate) fn again(&self, board: &Board, sight: &Sight, without: &Without) -> Option<Eye> {
        let old = &self.signals[sight.signal];
        let channel = Channel::with(self.advisor, board, &old.channel.nets, self.advisor.lines.surface(), without);
        let new = Signal::from(self.advisor, channel, old.traffic, old.beat, old.is_memory, self.models)?;
        let way = new.ways.iter().find(|w| (w.from, w.to) == (sight.from, sight.to))?;
        let clocking = self.clocking(&new.traffic);
        let (through, _) = new.arrives(new.through(way, &clocking.hertz())?, &clocking)?;
        Some(new.eye(way, &clocking, &through, &[], sight.eye.noise).0)
    }

    /// The way of a single line whose chips both have files of their makers, for checks against other programs.
    pub fn circuit(&self, sight: &Sight) -> Option<Circuit> {
        let s = &self.signals[sight.signal];
        let w = s.ways.iter().find(|w| (w.from, w.to, &w.nets) == (sight.from, sight.to, &sight.nets))?;
        let (sender, hearer) = (w.ends.sends.first()?.buffer.clone(), w.ends.hears.first()?.buffer.clone());
        let feeds = w.ends.feeds(&s.channel, sender.supply);
        (w.nets.len() == 1).then(|| Circuit { network: s.channel.network.clone(), at: [w.ports[0].at, w.ports[1].at], feeds, sender, hearer })
    }

    pub fn advisor(&self) -> &Advisor {
        self.advisor
    }
}

/// How long echoes go to and fro on a signal, in seconds.
pub(crate) fn lasts(signal: &Signal) -> f64 {
    let length: f64 = signal.channel.wiring.stretches.iter().map(|s| s.length).sum();
    length * SLOWEST * ECHOES
}

fn kind_of(t: &Traffic) -> (u64, u64) {
    (t.speed.to_bits(), t.edge.to_bits())
}

/// What each net does at the memories.
struct Duties(HashMap<NetId, (usize, Duty, Option<Lane>, Option<char>)>);

impl Duties {
    fn of(advisor: &Advisor) -> Duties {
        let mut out = HashMap::new();
        for (i, memory) in advisor.intent.memories.iter().enumerate() {
            for p in &memory.pins {
                for &net in advisor.intent.line(p.net) {
                    out.entry(net).or_insert((i, p.duty, p.lane, p.channel));
                }
            }
        }
        Duties(out)
    }
}

impl Signal {
    /// Each signal that `traffic` knows something about.
    pub(crate) fn all(
        advisor: &Advisor,
        board: &Board,
        traffic: &(impl Fn(NetId, Option<Duty>) -> Option<Traffic> + Sync),
        models: Option<&Models>,
    ) -> Vec<Signal> {
        Signal::all_with(advisor, board, traffic, models, None)
    }

    /// `calm` puts a resistor of some ohms right at a chip.
    pub(crate) fn all_with(
        advisor: &Advisor,
        board: &Board,
        traffic: &(impl Fn(NetId, Option<Duty>) -> Option<Traffic> + Sync),
        models: Option<&Models>,
        calm: Option<(u32, f64)>,
    ) -> Vec<Signal> {
        let duties = Duties::of(advisor);
        let mut known: BTreeMap<u32, NetId> = BTreeMap::new();
        for i in 0..board.nets.len() as u32 {
            let net = advisor.intent.net(NetId(i));
            let own = net.line;
            let other = net.partner.map_or(own, |p| advisor.intent.net(p).line);
            known.entry(own.min(other)).or_insert(NetId(i));
        }
        let firsts: Vec<NetId> = known.into_values().collect();
        let signal = |&net: &NetId| {
            let duty = duties.0.get(&net).copied();
            let traffic = traffic(net, duty.map(|d| d.1))?;
            let mut channel = Channel::of(advisor, board, net, advisor.lines.surface());
            if let Some((part, ohms)) = calm {
                for end in channel.ends.iter_mut().filter(|e| e.pad.part == part) {
                    let inner = channel.network.point();
                    channel.network.branch(Branch::resistor(ohms), end.node, inner);
                    end.node = inner;
                }
            }
            let beat = duty.and_then(|(memory, duty, lane, channel)| match duty {
                Duty::Data | Duty::Strobe => Some(Beat::Lane(memory, lane?)),
                Duty::Command | Duty::Clock => Some(Beat::Commands(memory, channel)),
                Duty::Slow => None,
            });
            Signal::from(advisor, channel, traffic, beat, duty.is_some(), models)
        };
        firsts.par_iter().filter_map(signal).collect()
    }

    fn from(
        advisor: &Advisor,
        mut channel: Channel,
        mut traffic: Traffic,
        beat: Option<Beat>,
        is_memory: bool,
        models: Option<&Models>,
    ) -> Option<Signal> {
        // The net between the two resistors that end a pair has no partner, but is part of the pair.
        let is_pair = channel.nets.iter().any(|&n| advisor.intent.net(n).partner.is_some());
        let memories: Vec<u32> = advisor.intent.memories.iter().map(|m| m.part).collect();
        let dies = dies(advisor, &mut channel, &traffic, models);
        // Whether the board itself ends the pair with a resistor from line to line.
        let is_ended = is_pair && ends_pair(advisor, &channel);
        let mut parts: Vec<(u32, Vec<Die>)> = Vec::new();
        for (part, dies) in dies {
            // Of a pair, both lines have to get there.
            let side = |positive: bool| {
                let is_side = |n: &ecad_intent::Net| n.partner.is_some() && n.is_positive == positive;
                dies.iter().find(|d| is_side(advisor.intent.net(d.net)))
            };
            let nodes = match is_pair {
                true => [side(true), side(false)].into_iter().flatten().cloned().collect::<Vec<_>>(),
                false => dies.first().cloned().into_iter().collect(),
            };
            if nodes.len() == if is_pair { 2 } else { 1 } {
                parts.push((part, nodes));
            }
        }
        let is_plug = |part: &u32| advisor.roles.parts[*part as usize].kind == Kind::Connector;
        let has_chip = parts.iter().any(|p| !is_plug(&p.0));
        // A chip that only listens, such as one at the clock of its bus, sends nothing. If all do, nobody knows.
        let only_hears = |(part, nodes): &(u32, Vec<Die>)| {
            if nodes.iter().any(|n| n.never_sends) {
                return true;
            }
            let mut pads = advisor.roles.parts[*part as usize].pads.iter();
            pads.all(|p| nodes.iter().all(|n| n.net != p.net) || p.pin == Some(PinKind::Input))
        };
        let has_sender = parts.iter().any(|p| !only_hears(p));
        let mut ways = Vec::new();
        for (from, sends) in parts.iter().filter(|p| !has_sender || !only_hears(p)) {
            for (to, hears) in &parts {
                let (sends_memory, hears_memory) = (memories.contains(from), memories.contains(to));
                // Memories do not talk to each other, and only listen to commands.
                let is_wrong = is_memory && (sends_memory == hears_memory || (beat_is_command(beat) && sends_memory));
                // Two plugs of a line with a chip are there to choose from.
                let is_past = has_chip && is_plug(from) && is_plug(to);
                let is_deaf = hears.iter().any(|h| h.never_hears);
                if from == to || is_past || is_wrong || is_deaf || ways.len() == WAYS {
                    continue;
                }
                let all = |of: fn(&Die) -> Option<std::sync::Arc<crate::pins::Worked>>, dies: &[Die]| {
                    dies.iter().map(of).collect::<Option<Vec<_>>>().unwrap_or_default()
                };
                let mut ends = Ends {
                    sends: all(|d| d.sends.clone(), sends),
                    hears: all(|d| d.hears.clone(), hears),
                    farads: sends.iter().chain(hears).map(|d| d.farads).collect(),
                    across: None,
                };
                if is_pair && !is_ended && ends.hears.first().is_some_and(|h| h.end.is_none()) {
                    ends.across = traffic.end.map(|e| 2.0 * e);
                }
                let own = ends.traffic(traffic, is_pair);
                let load = |n: &Die, ohms: f64| Port::new(n.node, ohms);
                let end = own.end.unwrap_or(1e6);
                let ports = sends.iter().map(|n| load(n, own.ohms)).chain(hears.iter().map(|n| load(n, end)));
                ways.push(Way {
                    from: *from,
                    to: *to,
                    ports: ports.collect(),
                    nets: hears.iter().map(|h| h.net).collect(),
                    traffic: own,
                    ends,
                    is_write: is_memory.then_some(hears_memory),
                });
            }
        }
        // The whole signal keeps one time, that of its quickest edge, in a few kinds.
        let quickest = ways.iter().filter(|w| w.ends.has_model()).map(|w| w.traffic.edge).fold(f64::INFINITY, f64::min);
        if quickest.is_finite() {
            traffic.edge = KINDS.powf((quickest.ln() / KINDS.ln()).floor());
        }
        (!ways.is_empty()).then(|| Signal { channel, traffic, beat, is_memory, ways })
    }

    /// Whether both are data between the same controller and memories, which all go one way at a time.
    fn shares_lines(&self, way: &Way, other: &Signal, its: &Way) -> bool {
        let (Some(Beat::Lane(_, a)), Some(Beat::Lane(_, b))) = (self.beat, other.beat) else { return false };
        let controller = |w: &Way| if w.is_write == Some(true) { w.from } else { w.to };
        a.channel == b.channel && controller(way) == controller(its)
    }

    /// What the sender puts into its points, in amperes, from a zero to a one.
    fn feed(&self, way: &Way) -> Vec<(Node, f64)> {
        let amps = way.traffic.volts / way.traffic.ohms;
        match way.ports.as_slice() {
            [p, n, ..] if way.nets.len() == 2 => vec![(p.at, amps / 2.0), (n.at, -amps / 2.0)],
            all => vec![(all[0].at, amps)],
        }
    }

    /// One ampere into the receiver, with the same signs as it listens.
    fn ear(&self, way: &Way) -> Vec<(Node, f64)> {
        match way.nets.len() {
            2 => vec![(way.ports[2].at, 1.0), (way.ports[3].at, -1.0)],
            _ => vec![(way.ports[1].at, 1.0)],
        }
    }

    /// The voltage at the receiver at each frequency.
    fn through(&self, way: &Way, hertz: &[f64]) -> Option<Vec<Complex>> {
        let (feed, ear) = (self.feed(way), self.ear(way));
        let loaded = self.channel.network.with(&way.ports);
        let one = |s: &mut ecad_wave::Solved| {
            arriving(&s.fed(&feed), &ear)
        };
        loaded.each(hertz, one).ok()
    }

    /// The same as if capacitors on the way did not keep direct current back, as codes see to it that there is none.
    pub(crate) fn steady(&self, way: &Way, hertz: &[f64]) -> Option<Vec<Complex>> {
        self.through(way, hertz).map(codes)
    }

    /// What [`Signal::through`] gives for one bit, and what the quickest change of ones and zeros loses against slow ones, in
    /// decibels. `None` if there is no way at all, as with a part that is not fitted.
    fn arrives(&self, through: Vec<Complex>, clocking: &Clocking) -> Option<(Vec<Complex>, f64)> {
        let hertz = clocking.hertz();
        let mut through = codes(through);
        let at_half = (self.traffic.speed / 2.0 * clocking.bit * clocking.bits as f64).round() as usize;
        let half = through[at_half.min(through.len() - 1)].magnitude();
        if half.max(through[0].magnitude()) < NOTHING * self.traffic.volts {
            return None;
        }
        let loss = 20.0 * (half / through[0].magnitude().max(1e-9)).log10();
        through.iter_mut().zip(&hertz).for_each(|(t, &f)| *t = *t * self.traffic.shape(f));
        Some((through, loss))
    }

    /// The eye at the end of a way, and the most of a zero and the least of a one there, if its volts are known. Where a
    /// file tells how a chip drives, both edges are followed as they are, else one stands for the other.
    fn eye(
        &self,
        way: &Way,
        clocking: &Clocking,
        through: &[Complex],
        together: &[Vec<f64>],
        more: f64,
    ) -> (Eye, Option<Vec<[f64; 2]>>) {
        // Senders that make some bits smaller do it to the numbers only.
        let is_plain = self.traffic.again >= 1.0;
        if way.ends.has_model() && is_plain {
            let nodes: Vec<Node> = way.ports.iter().map(|p| p.at).collect();
            let edges = way.ends.play(&self.channel, &nodes, &way.traffic, step_of(clocking.bit), lasts(self));
            if let Some(edges) = edges {
                let (eye, levels) = Eye::of_edges(clocking, &edges, together, more);
                return (eye, Some(levels));
            }
        }
        (Eye::of(clocking, &clocking.pulse(through), together, more), None)
    }
}

/// What [`Eyes::ways`] finds out about one way of a signal. Nothing of it, if the network has no solution.
#[derive(Default)]
struct Solution {
    /// The voltages and currents along it while it is sent.
    sent: Waves,
    /// The voltage at the receiver at each frequency.
    through: Option<Vec<Complex>>,
    /// How it hears what comes in along its way.
    hears: Waves,
}

/// The voltage and current of each of those tracks, which are in order.
fn along(at: &ecad_wave::Solved, volts: &[Complex], needed: &[(usize, usize)]) -> Wave {
    let mut last = (usize::MAX, Vec::new());
    let each = needed.iter().map(|&(stretch, track)| {
        if last.0 != stretch {
            last = (stretch, at.along(stretch, volts));
        }
        last.1[track]
    });
    each.collect()
}

/// For each track what it has at each frequency, from what each frequency has for all tracks.
fn by_track(needed: &[(usize, usize)], all: &[Wave]) -> Waves {
    needed.iter().enumerate().map(|(i, &n)| (n, all.iter().map(|a| a[i]).collect())).collect()
}

fn arriving(volts: &[Complex], ear: &[(Node, f64)]) -> Complex {
    ear.iter().map(|&(at, sign)| volts[at] * Complex::from(sign)).fold(Complex::from(0.0), |a, b| a + b)
}

/// As if capacitors on the way did not keep direct current back, as codes see to it that there is none.
fn codes(mut through: Vec<Complex>) -> Vec<Complex> {
    if through[0].magnitude() < 0.5 * through[1].magnitude() {
        through[0] = Complex::from(through[1].magnitude());
    }
    through
}

fn beat_is_command(beat: Option<Beat>) -> bool {
    matches!(beat, Some(Beat::Commands(..)))
}

/// Adds the way inside of each chip, and gives its silicon for each part that can send or receive.
fn dies(
    advisor: &Advisor,
    channel: &mut Channel,
    traffic: &Traffic,
    models: Option<&Models>,
) -> BTreeMap<u32, Vec<Die>> {
    let mut out: BTreeMap<u32, Vec<Die>> = BTreeMap::new();
    let network: &mut Network = &mut channel.network;
    for (end, inside) in channel.ends.iter().zip(&channel.inside) {
        let kind = advisor.roles.parts[end.pad.part as usize].kind;
        match kind {
            // What is on the other side of a plug goes on as a line that fits.
            Kind::Connector => {
                out.entry(end.pad.part).or_default().push(Die {
                    net: end.net,
                    node: end.node,
                    farads: 0.0,
                    sends: None,
                    hears: None,
                    never_sends: false,
                    never_hears: false,
                });
            }
            Kind::Protection | Kind::Diode => {
                let farads = PROTECTION[usize::from(traffic.speed >= 1e9)];
                network.branch(Branch::capacitor(farads), end.node, GROUND);
            }
            // An oscillator sends as chips do.
            Kind::Chip | Kind::Regulator | Kind::Transistor | Kind::Crystal => {
                let [sends, hears] = [Side::Sends, Side::Hears].map(|side| worked(models, advisor, end.pad, side, traffic));
                let any = sends.as_ref().or(hears.as_ref());
                let mut die = end.node;
                if *inside <= 0.0 {
                    die = network.point();
                    match any.and_then(|w| w.taken.way).filter(|w| w.henries > 0.0) {
                        Some(way) => {
                            network.branch(Branch::capacitor(way.farads), end.node, GROUND);
                            network.branch(Branch { ohms: way.ohms, henries: way.henries, ..Branch::default() }, end.node, die);
                        }
                        None => network.ideal(PACKAGE, traffic.pin.1, end.node, die),
                    }
                }
                let farads = any.map_or(traffic.pin.0, |w| w.buffer.farads);
                network.branch(Branch::capacitor(farads), die, GROUND);
                let [can_send, can_hear] = models.and_then(|m| m.can(advisor, end.pad)).unwrap_or([true; 2]);
                out.entry(end.pad.part).or_default().push(Die {
                    net: end.net,
                    node: die,
                    farads,
                    sends,
                    hears,
                    never_sends: !can_send,
                    never_hears: !can_hear,
                });
            }
            _ => {}
        }
    }
    out
}

/// Whether a resistor lies from one line of a pair to the other one.
fn ends_pair(advisor: &Advisor, channel: &Channel) -> bool {
    let is_ours = |n: NetId| channel.nets.contains(&n);
    let mut parts: Vec<u32> = channel.wiring.joints.iter().map(|j| j.pad.part).collect();
    parts.sort_unstable();
    parts.dedup();
    parts.into_iter().map(|p| &advisor.roles.parts[p as usize]).any(|p| {
        let sides: Vec<bool> = p.pads.iter().filter(|q| is_ours(q.net)).map(|q| advisor.intent.net(q.net).is_positive).collect();
        p.kind == Kind::Resistor && sides.contains(&true) && sides.contains(&false) && p.value.is_none_or(|v| v < 300.0)
    })
}

/// A track of a signal on the board.
struct Strip {
    signal: usize,
    /// In the wiring of its channel, and the number of it in the circuit.
    stretch: usize,
    number: usize,
    /// The box around all tracks of the stretch.
    around: Rect,
}

/// Finds all tracks beside each signal, with what is between them.
fn beside(advisor: &Advisor, signals: &[Signal]) -> Vec<Vec<Near>> {
    let layers = advisor.layers();
    let mut strips: Vec<Vec<Strip>> = layers.iter().map(|_| Vec::new()).collect();
    for (i, s) in signals.iter().enumerate() {
        let wiring = &s.channel.wiring;
        for (j, (stretch, number)) in wiring.stretches.iter().zip(&s.channel.stretches).enumerate() {
            let layer = layers.iter().position(|&l| l == stretch.place.layer);
            if let (Some(layer), Some(number)) = (layer, *number) {
                let around = Rect::of(stretch.points.iter().flatten().copied());
                strips[layer].push(Strip { signal: i, stretch: j, number, around });
            }
        }
    }
    let trees: Vec<Tree> =
        strips.iter().map(|s| Tree::new(&s.iter().map(|s| s.around).collect::<Vec<_>>())).collect();
    let all: Vec<(usize, &Strip)> = strips.iter().enumerate().flat_map(|(l, s)| s.iter().map(move |s| (l, s))).collect();
    let found = all.par_iter().flat_map_iter(|&(layer, strip)| {
        let place = signals[strip.signal].channel.wiring.stretches[strip.stretch].place;
        let height = [place.front, place.back]
            .into_iter()
            .flatten()
            .filter_map(|p| advisor.lines.stack.distance(place.layer, p))
            .fold(f64::INFINITY, f64::min);
        let reach = (HEIGHTS * height).min(REACH);
        let near = trees[layer].find(&strip.around.grown((reach * f64::from(MM)) as Nm));
        let others = near.into_iter().map(|n| &strips[layer][n]).filter(|o| o.signal != strip.signal);
        let each = others.flat_map(|o| side_by_side(advisor, signals, layer, strip, o, reach)).map(|b| (strip.signal, b));
        each.collect::<Vec<_>>()
    });
    let mut out = vec![Vec::new(); signals.len()];
    for (signal, b) in found.collect::<Vec<_>>() {
        out[signal].push(b);
    }
    out
}

/// What two stretches are to each other, for each track of the one with each of the other.
fn side_by_side(advisor: &Advisor, signals: &[Signal], layer: usize, a: &Strip, b: &Strip, reach: f64) -> Vec<Near> {
    let of = |s: &Strip| &signals[s.signal].channel.wiring.stretches[s.stretch];
    let (one, two) = (of(a), of(b));
    let [from, to] = one.points[0];
    let length = from.distance(to);
    let [there, back] = two.points[0];
    let other = there.distance(back);
    if length < 1000.0 || other < 1000.0 {
        return Vec::new();
    }
    let (x, y) = ((f64::from(to.x) - f64::from(from.x)) / length, (f64::from(to.y) - f64::from(from.y)) / length);
    let place = |p: Pt| {
        let (dx, dy) = ((f64::from(p.x) - f64::from(from.x)), (f64::from(p.y) - f64::from(from.y)));
        (dx * x + dy * y, dx * y - dy * x)
    };
    let (start, end) = (place(there), place(back));
    let along = (end.0 - start.0) / other;
    if (1.0 - along * along).max(0.0).sqrt() > ASKEW {
        return Vec::new();
    }
    let (low, high) = (start.0.min(end.0).max(0.0), start.0.max(end.0).min(length));
    if high - low < 1000.0 {
        return Vec::new();
    }
    // All tracks where the two are side by side, by how far aside they are in the middle.
    let middle = (low + high) / 2.0;
    let aside = |points: &[Pt; 2]| {
        let (p, q) = (place(points[0]), place(points[1]));
        let part = if (q.0 - p.0).abs() < 1.0 { 0.5 } else { (middle - p.0) / (q.0 - p.0) };
        p.1 + part * (q.1 - p.1)
    };
    let widths = |sizes: &[Nm]| sizes.iter().step_by(2).copied().collect::<Vec<_>>();
    let mut tracks: Vec<(f64, Nm, bool, usize)> = Vec::new();
    for (stretch, is_own) in [(one, true), (two, false)] {
        let each = stretch.points.iter().zip(widths(&stretch.sizes)).enumerate();
        tracks.extend(each.map(|(i, (points, width))| (aside(points), width, is_own, i)));
    }
    tracks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut sizes = vec![tracks[0].1];
    let mut nearest = (f64::INFINITY, 0.0);
    for t in tracks.windows(2) {
        let gap = t[1].0 - t[0].0 - f64::from(t[0].1 + t[1].1) / 2.0;
        if gap < 20_000.0 {
            // They touch or cross, which is no place side by side.
            return Vec::new();
        }
        if t[0].2 != t[1].2 && gap < nearest.0 {
            nearest = (gap, (t[0].0 + t[1].0) / 2.0);
        }
        sizes.extend([ecad_advice::snap(gap as Nm, 1.06), t[1].1]);
    }
    if nearest.0 > reach * f64::from(MM) {
        return Vec::new();
    }
    // Ground between them keeps them apart.
    let (mx, my) = (middle * x + nearest.1 * y, middle * y - nearest.1 * x);
    let here = Pt { x: from.x + mx as Nm, y: from.y + my as Nm };
    if advisor.is_filled(layer, here) {
        return Vec::new();
    }
    let place = Place { beside: None, ..one.place };
    // Seen from the other side it is the same cut, which has to be worked out only once.
    let is_turned = sizes.iter().rev().lt(sizes.iter());
    if is_turned {
        sizes.reverse();
    }
    let turned = |i: usize| if is_turned { tracks.len() - 1 - i } else { i };
    let mut out = Vec::new();
    for (i, own) in tracks.iter().enumerate().filter(|t| t.1.2) {
        for (j, other) in tracks.iter().enumerate().filter(|t| !t.1.2) {
            let beside = Beside { metres: (high - low) * 1e-9, is_along: along > 0.0 };
            out.push(Near {
                stretch: a.number,
                track: own.3,
                other: b.signal,
                other_stretch: b.number,
                other_track: other.3,
                beside,
                cut: (place, sizes.clone()),
                tracks: [turned(i), turned(j)],
            });
        }
    }
    out
}
