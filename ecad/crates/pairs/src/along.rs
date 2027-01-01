//! How far one line of a pair is behind the other, all along their way.
//!
//! Both lines are followed from chip to chip, through holes and small parts. Wherever they run side by side the
//! times of their signals are compared. In between, at pads, bends and holes, one of them has more way to go, and
//! that is where it falls behind.

use ecad_say::{Said, say};
use ecad_advice::Advisor;
use ecad_advice::wiring::Wiring;
use ecad_board::{Board, Layer, NetId};
use ecad_channel::Traffic;
use ecad_geom::Pt;
use ecad_returns::{Of, Step, Way};
use ecad_roles::PadRef;
use ecad_route::{Purpose, SavedShape};
use ecad_signal::Place;
use std::collections::{HashMap, HashSet};

/// A place where both lines run side by side.
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    /// How far each line has come, in millimetres, at the beginning and at the end of the place.
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Where each of them begins and ends on the board.
    pub points: [[Pt; 2]; 2],
    pub place: Place,
    /// Widths and the gap between them.
    pub sizes: [i32; 3],
    /// How much later the second line is, in picoseconds. Less than nothing if the first one is.
    pub lag: f64,
}

/// What makes one line longer than the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// The ways from the pads to where the lines run side by side.
    Pads,
    /// The way inside of a chip, as its footprint tells it.
    Package,
    Bend,
    /// A change of the layer.
    Holes,
    /// Small parts on the way, such as capacitors.
    Parts,
    /// Teeth that somebody laid to make a line longer.
    Teeth,
}

impl Cause {
    /// As it is said after "Falls behind".
    pub fn words(self) -> Said {
        match self {
            Cause::Pads => say!("at the pads"),
            Cause::Package => say!("inside the chip"),
            Cause::Bend => say!("in a bend"),
            Cause::Holes => say!("at a change of the layer"),
            Cause::Parts => say!("at parts on the way"),
            Cause::Teeth => say!("at teeth that make it longer"),
        }
    }
}

/// A place where the lag changes.
#[derive(Clone, PartialEq, Debug)]
pub struct Jump {
    pub cause: Cause,
    pub at: Pt,
    pub layer: Layer,
    /// Between these two marks, that is before the second one. `marks.len()` is after the last.
    pub before: usize,
    /// How far the first line has come there, in millimetres.
    pub way: f64,
    /// How much later the second line gets there, in picoseconds.
    pub lag: f64,
}

/// One pair on its way between two chips.
#[derive(Clone, PartialEq, Debug)]
pub struct Along {
    /// The one that was asked for.
    pub net: NetId,
    /// The nets of each line, the positive one first.
    pub nets: [Vec<NetId>; 2],
    /// Where each line begins and ends.
    pub ends: [[PadRef; 2]; 2],
    /// In millimetres.
    pub length: [f64; 2],
    pub marks: Vec<Mark>,
    pub jumps: Vec<Jump>,
    /// How much later the second line is when it arrives in the chip, in picoseconds.
    pub end: f64,
    pub needs: Need,
    /// In picoseconds per millimetre, on the way as a whole.
    pub delay: f64,
}

/// What the signal bears.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Need {
    /// How long a bit is, in picoseconds, if its speed is known.
    pub bit: Option<f64>,
    /// How much one line may be behind, in picoseconds.
    pub lag: f64,
    /// How long an edge takes, in picoseconds. Being behind for less of the way than that is hardly seen.
    pub edge: f64,
}

/// One line may be behind by this part of a bit.
const PART: f64 = 0.05;
/// An edge takes no more than this part of a bit, from 10 to 90 %.
const EDGE: f64 = 0.35;
/// Without anything known, a pair may be this far apart, in picoseconds, and has edges like this.
const USUAL: [f64; 2] = [5.0, 100.0];
/// Less than this is no lag, but how exactly tracks can be drawn, in picoseconds.
pub const EXACT: f64 = 0.03;

impl Need {
    /// `speed` is in bits per second, for those who know better.
    pub fn of(advisor: &Advisor, net: NetId, speed: Option<f64>) -> Need {
        let bus = advisor.intent.net(net).bus;
        let needs = bus.needs();
        let known = |v: f64, usual: f64| if v > 0.0 { v } else { usual };
        let bit = speed.or_else(|| Traffic::of(bus, None).map(|t| t.speed)).map(|s| 1e12 / s);
        let lag = known(needs.skew, USUAL[0]).min(bit.map_or(f64::INFINITY, |b| PART * b));
        let edge = known(needs.edge, USUAL[1]);
        // A faster signal than usual has faster edges too.
        let edge = if speed.is_some() { edge.min(bit.map_or(edge, |b| EDGE * b)) } else { edge };
        Need { bit, lag, edge }
    }
}

/// A line with the time that its signal has at the end of each step, and the way until then.
struct Timed {
    way: Way,
    of: Vec<Of>,
    /// Before the first step, and after each one: millimetres and picoseconds.
    at: Vec<[f64; 2]>,
    inside: [f64; 2],
}

fn mm(v: f64) -> f64 {
    v * 1e-6
}

/// How long a signal takes through a stack from layer to layer, for each millimetre in picoseconds.
fn delay_down(advisor: &Advisor) -> f64 {
    let sheets = advisor.lines.stack.between.iter().flat_map(|b| &b.sheets);
    let (sum, height) = sheets.fold((0.0, 0.0), |(a, h), s| (a + s.permittivity * s.height, h + s.height));
    let permittivity = if height > 0.0 { sum / height } else { 4.2 };
    3.335_64 * permittivity.sqrt()
}

/// In picoseconds per millimetre.
fn delay_of(advisor: &Advisor, wiring: &Wiring, stretch: usize, track: usize) -> f64 {
    let s = &wiring.stretches[stretch];
    let known = match s.sizes[..] {
        [width, gap, _] => advisor.lines.pair(&s.place, width, gap).map(|p| p.delay),
        _ => advisor.lines.single(&s.place, s.sizes.get(2 * track).copied().unwrap_or(s.sizes[0])).map(|l| l.delay),
    };
    known.unwrap_or(6.7)
}

impl Timed {
    fn new(advisor: &Advisor, wiring: &Wiring, (way, of): (Way, Vec<Of>)) -> Timed {
        let down = delay_down(advisor);
        let pad = |p: PadRef| wiring.joints.iter().find(|j| j.pad.part == p.part && j.pad.pad == p.pad).map_or(0.0, |j| j.inside);
        let inside = way.ends.map(pad);
        // Inside of chips lines are between two materials of about 4.
        let mut now = [0.0, inside[0] * 6.7];
        let mut at = vec![now];
        for (step, of) in way.steps.iter().zip(&of) {
            let (length, delay) = match (step, of) {
                (Step::Track { from, to, .. }, &Of::Stretch { stretch, track, .. }) => {
                    (mm(from.distance(*to)), delay_of(advisor, wiring, stretch, track))
                }
                (Step::Hole { from, to, .. }, _) => (advisor.lines.stack.distance(*from, *to).unwrap_or(0.0), down),
                (Step::Part { from, to, .. }, _) => (mm(from.distance(*to)), 6.7),
                (Step::Track { from, to, .. }, _) => (mm(from.distance(*to)), 6.7),
            };
            now = [now[0] + length, now[1] + length * delay];
            at.push(now);
        }
        Timed { way, of, at, inside }
    }

    fn end(&self) -> [f64; 2] {
        let last = self.at[self.at.len() - 1];
        [last[0], last[1] + self.inside[1] * 6.7]
    }
}

/// The nets of both lines of the pair that this net is in, with those that small parts join to them.
pub fn nets_of(advisor: &Advisor, net: NetId) -> Option<[Vec<NetId>; 2]> {
    let one = advisor.intent.net(net);
    let positive = if one.is_positive { net } else { one.partner? };
    // Behind a capacitor the two may have changed their names, so each line is followed by itself.
    let both = [positive, advisor.intent.net(positive).partner?];
    let of = |i: usize, other: &[NetId]| {
        let mut line = advisor.intent.line(both[i]).to_vec();
        // What ends the pair joins its lines, but belongs to none of them.
        line.retain(|n| *n != both[1 - i] && !other.contains(n));
        line.push(both[i]);
        line.sort_by_key(|n| n.0);
        line.dedup();
        line
    };
    Some([of(0, advisor.intent.line(both[1])), of(1, advisor.intent.line(both[0]))])
}

/// Each signal of the board that goes over a pair with tracks, by one of its nets.
pub fn pairs(advisor: &Advisor, board: &Board) -> Vec<NetId> {
    let has_tracks: HashSet<NetId> = board.tracks.iter().map(|t| t.net).collect();
    let mut done: HashSet<NetId> = HashSet::new();
    let mut out = Vec::new();
    for (p, n) in advisor.intent.pairs() {
        if has_tracks.contains(&p) && has_tracks.contains(&n) && !done.contains(&p) {
            done.extend(nets_of(advisor, p).into_iter().flatten().flatten());
            out.push(p);
        }
    }
    out
}

/// So short pieces side by side between two bends are a part of the bend, in widths of the pair.
const SHORT: f64 = 1.5;

impl Along {
    /// Follows a pair. `None` if it is no pair, or not connected yet, or its lines don't lead to the same parts.
    pub fn of(advisor: &Advisor, board: &Board, net: NetId, speed: Option<f64>) -> Option<Along> {
        let nets = nets_of(advisor, net)?;
        let all: Vec<NetId> = nets.iter().flatten().copied().collect();
        let wiring = advisor.wiring(board, &all);
        let trace = |i: usize, between: Option<[u32; 2]>, beside| Way::trace(advisor, board, &wiring, nets[i].clone(), between, beside);
        let parts = |w: &(Way, Vec<Of>)| w.0.ends.map(|e| e.part);
        // Where another part hangs on one of the lines only, both go to what the other one leads to.
        let to_same = |i: usize, other: &(Way, Vec<Of>)| {
            let of = parts(other);
            trace(i, (of[0] != of[1]).then_some(of), Some(other.0.ends))
        };
        let first = trace(0, None, None)?;
        let (mut first, second) = match to_same(1, &first) {
            Some(second) => (first, second),
            None => {
                let second = trace(1, None, None)?;
                (to_same(0, &second)?, second)
            }
        };
        let ends = parts(&first);
        if second.0.ends.map(|e| e.part) != ends {
            if second.0.ends.map(|e| e.part) != [ends[1], ends[0]] {
                return None;
            }
            first = turned(first);
        }
        let [p, n] = [first, second].map(|w| Timed::new(advisor, &wiring, w));
        let on_n: HashMap<usize, (usize, bool)> = n
            .of
            .iter()
            .enumerate()
            .filter_map(|(i, of)| match *of {
                Of::Stretch { stretch, ahead, .. } => Some((stretch, (i, ahead))),
                _ => None,
            })
            .collect();
        let mut marks: Vec<Mark> = Vec::new();
        // The steps of both lines at each mark.
        let mut steps: Vec<[usize; 2]> = Vec::new();
        for (i, of) in p.of.iter().enumerate() {
            let &Of::Stretch { stretch, ahead, .. } = of else { continue };
            let Some(&(j, other)) = on_n.get(&stretch) else { continue };
            let s = &wiring.stretches[stretch];
            let &[a, gap, b] = &s.sizes[..] else { continue };
            // One of them can't come back beside the other one, and none goes back in the list.
            if ahead != other || steps.last().is_some_and(|l| j <= l[1]) {
                continue;
            }
            let ends = |t: &Timed, i: usize| match t.way.steps[i] {
                Step::Track { from, to, .. } => [from, to],
                _ => unreachable!("a stretch is a track"),
            };
            marks.push(Mark {
                from: [p.at[i][0], n.at[j][0]],
                to: [p.at[i + 1][0], n.at[j + 1][0]],
                points: [ends(&p, i), ends(&n, j)],
                place: s.place,
                sizes: [a, gap, b],
                lag: (n.at[j][1] + n.at[j + 1][1] - p.at[i][1] - p.at[i + 1][1]) / 2.0,
            });
            steps.push([i, j]);
        }
        let (at_p, at_n) = (p.end(), n.end());
        let teeth = teeth_of(board, &all);
        let mut jumps = jumps(&[&p, &n], &marks, &steps, &teeth, at_n[1] - at_p[1]);
        if n.inside[0] != p.inside[0] {
            // What the chip does and what the board does at its pads are told apart.
            let lag = (n.inside[0] - p.inside[0]) * 6.7;
            if let Some(first) = jumps.first_mut().filter(|j| j.before == 0) {
                first.lag -= lag;
            }
            let at = start_of(&p);
            jumps.insert(0, Jump { cause: Cause::Package, at: at.0, layer: at.1, before: 0, way: 0.0, lag });
        }
        jumps.retain(|j| j.lag.abs() > EXACT);
        let delay = at_p[1] / at_p[0].max(0.001);
        let needs = Need::of(advisor, net, speed);
        let ends = [p.way.ends, n.way.ends];
        Some(Along { net, nets, ends, length: [at_p[0], at_n[0]], marks, jumps, end: at_n[1] - at_p[1], needs, delay })
    }

    /// The largest lag anywhere while the lines run side by side or when they arrive, in picoseconds, and how far
    /// the first line has come there.
    pub fn worst(&self) -> (f64, f64) {
        let all = self.marks.iter().map(|m| (m.lag, m.from[0]));
        let all = all.chain([(self.end, self.length[0])]);
        all.max_by(|a, b| a.0.abs().total_cmp(&b.0.abs())).unwrap_or_default()
    }

    /// The parts of the way where one line is further behind than the signal bears, in millimetres of the first
    /// line. Those that are over before an edge has passed do no harm and are left out.
    pub fn late(&self) -> Vec<[f64; 2]> {
        let reach = self.needs.edge / self.delay.max(1.0);
        let mut out: Vec<[f64; 2]> = Vec::new();
        for m in self.marks.iter().filter(|m| m.lag.abs() > self.needs.lag) {
            match out.last_mut() {
                Some(l) if m.from[0] - l[1] < 1.0 => l[1] = m.to[0],
                _ => out.push([m.from[0], m.to[0]]),
            }
        }
        out.retain(|l| l[1] - l[0] > reach);
        out
    }

    /// Both lines arrive close enough to each other.
    pub fn is_even(&self) -> bool {
        self.end.abs() <= self.needs.lag
    }

    /// Nothing has to be done.
    pub fn is_good(&self) -> bool {
        self.is_even() && self.late().is_empty()
    }

    /// How much of the way the lines run side by side.
    pub fn together(&self) -> f64 {
        self.marks.iter().map(|m| m.to[0] - m.from[0]).sum::<f64>() / self.length[0].max(0.001)
    }

    /// How far behind the second line is, all along the first one: millimetres and picoseconds, to draw it.
    pub fn curve(&self) -> Vec<[f64; 2]> {
        let mut out = vec![[0.0, 0.0]];
        out.extend(self.marks.iter().flat_map(|m| [[m.from[0], m.lag], [m.to[0], m.lag]]));
        out.push([self.length[0], self.end]);
        out
    }
}

fn turned((way, of): (Way, Vec<Of>)) -> (Way, Vec<Of>) {
    let steps = way.steps.into_iter().rev().map(|s| match s {
        Step::Track { layer, width, from, to } => Step::Track { layer, width, from: to, to: from },
        Step::Hole { at, drill, from, to } => Step::Hole { at, drill, from: to, to: from },
        Step::Part { part, from, to, layer } => Step::Part { part, from: to, to: from, layer },
    });
    let of = of.into_iter().rev().map(|o| match o {
        Of::Stretch { stretch, track, ahead } => Of::Stretch { stretch, track, ahead: !ahead },
        Of::Barrel { barrel, taps: [a, b] } => Of::Barrel { barrel, taps: [b, a] },
        Of::Part => Of::Part,
    });
    (Way { nets: way.nets, ends: [way.ends[1], way.ends[0]], steps: steps.collect() }, of.collect())
}

fn place_of(step: &Step) -> (Pt, Layer) {
    match *step {
        Step::Track { from, layer, .. } => (from, layer),
        Step::Hole { at, from, .. } => (at, from),
        Step::Part { from, layer, .. } => (from, layer),
    }
}

fn start_of(t: &Timed) -> (Pt, Layer) {
    t.way.steps.first().map_or((Pt { x: 0, y: 0 }, Layer::F_CU), place_of)
}

/// The ends of all tracks in shapes that make one line of the pair longer.
fn teeth_of(board: &Board, nets: &[NetId]) -> HashSet<(Layer, Pt)> {
    let shapes = SavedShape::all(board).into_iter().filter(|s| s.purpose != Purpose::Pair);
    let tracks = shapes.flat_map(|s| s.tracks).map(|t| &board.tracks[t]).filter(|t| nets.contains(&t.net));
    tracks.flat_map(|t| [(t.layer, t.start), (t.layer, t.end)]).collect()
}

fn jumps(lines: &[&Timed; 2], marks: &[Mark], steps: &[[usize; 2]], teeth: &HashSet<(Layer, Pt)>, end: f64) -> Vec<Jump> {
    let mut out: Vec<Jump> = Vec::new();
    let mut lag = 0.0;
    for before in 0..=marks.len() {
        let now = marks.get(before).map_or(end, |m| m.lag);
        let from = before.checked_sub(1).map_or([0, 0], |b| [steps[b][0] + 1, steps[b][1] + 1]);
        let to = steps.get(before).copied().unwrap_or([lines[0].of.len(), lines[1].of.len()]);
        let between = |i: usize| &lines[i].way.steps[from[i]..to[i]];
        let all = || between(0).iter().chain(between(1));
        let is_tooth = |s: &Step| matches!(s, Step::Track { layer, from, to, .. } if teeth.contains(&(*layer, *from)) && teeth.contains(&(*layer, *to)));
        let cause = if all().any(|s| matches!(s, Step::Part { .. })) {
            Cause::Parts
        } else if all().any(is_tooth) {
            Cause::Teeth
        } else if before == 0 || before == marks.len() {
            Cause::Pads
        } else if all().any(|s| matches!(s, Step::Hole { .. })) {
            Cause::Holes
        } else {
            Cause::Bend
        };
        // Where the longer one of the two goes its extra way.
        let longer = usize::from(now > lag);
        let on = lines[longer];
        let pieces = from[longer]..to[longer];
        let middle = pieces.start + pieces.len() / 2;
        let (at, layer) = match on.way.steps.get(middle.min(on.way.steps.len().saturating_sub(1))) {
            Some(s) => place_of(s),
            None => start_of(on),
        };
        let way = marks.get(before).map_or(lines[0].at[lines[0].at.len() - 1][0], |m| m.from[0]);
        let jump = Jump { cause, at, layer, before, way, lag: now - lag };
        lag = now;
        // The pieces of one bend belong together, and so do teeth in a row.
        let is_near = |last: &Jump| {
            let between: f64 = marks[last.before..before].iter().map(|m| m.to[0] - m.from[0]).sum();
            let wide = marks.get(last.before).map_or(0.0, |m| mm(m.sizes.iter().map(|&s| f64::from(s)).sum()));
            last.cause == cause && between < SHORT * wide * if cause == Cause::Teeth { 6.0 } else { 1.0 }
        };
        match out.last_mut().filter(|l| is_near(l)) {
            Some(last) => {
                if jump.lag.abs() > last.lag.abs() {
                    (last.at, last.layer) = (jump.at, jump.layer);
                }
                last.lag += jump.lag;
                last.before = before;
                last.way = way;
            }
            None => out.push(jump),
        }
    }
    out
}
