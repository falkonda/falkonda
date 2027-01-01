//! One pin of a chip, at work.
//!
//! A file has the currents of the two halves that pull up and down, each fully on, and how the pin moves into two
//! known loads. From these follows how much of each half is on at every moment of an edge (Muranyi's two equations),
//! and with that what the pin does into any other load.

use ecad_say::word;
use crate::curve::Curve;
use crate::file::{Corner, File, Model, Slope, Three, Wave};

/// Edges are cut into so many steps.
const STEPS: usize = 4000;
/// How far voltages are looked for beyond all that the chip is fed with.
const BEYOND: f64 = 3.0;
/// How strongly a half stays what it was where the loads say nothing about it, as part of the largest current.
const CALM: f64 = 1e-2;
/// A half that is on by more than this, or by less than nothing, is a kick through the silicon, up to some point.
const MOST: f64 = 4.0;
/// What a steep line takes to begin and to end, as a part of its time.
const ROUND: f64 = 0.1;
/// In how many steps the volts come back to the table when they have left it.
const MENDS: f64 = 3.0;
/// An edge begins when a half has changed by so much.
const BEGUN: f64 = 0.005;
/// Up to here tables of currents and of edges count as saying the same.
/// The power that says how near to its start or its end an edge has to be to count as at rest.
const AT_REST: i32 = 64;
const APART: f64 = 0.02;
/// Low is the lower half alone, high the upper one.
const RESTS: [[f64; 2]; 2] = [[0.0, 1.0], [1.0, 0.0]];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Side {
    Sends,
    Hears,
    /// Sends, but only what it holds at rest is asked for, which is quick to know.
    Still,
}

/// Why a model can't be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flaw {
    /// It sends nothing.
    Listens,
    /// Its currents are not in the file, as with models in another language.
    NoCurrents,
    /// Nothing says how quick it is.
    NoSpeed,
}

impl std::fmt::Display for Flaw {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Flaw::Listens => word!("this model only listens"),
            Flaw::NoCurrents => word!("this model has no currents in the file"),
            Flaw::NoSpeed => word!("this model does not say how quick it is"),
        })
    }
}

impl std::error::Error for Flaw {}

/// Amperes into the pin, by the volts at it.
#[derive(Clone, PartialEq, Debug)]
struct Pull {
    curve: Curve,
    /// Tables of the upper half count from the supply down.
    from: Option<f64>,
}

impl Pull {
    fn at(&self, volts: f64) -> (f64, f64) {
        let (amps, siemens) = match self.from {
            Some(from) => {
                let (i, s) = self.curve.at(from - volts);
                (i, -s)
            }
            None => self.curve.at(volts),
        };
        // No chip pushes more, the more it is pushed. Only the last piece of a table can say so, beyond its end.
        (amps, siemens)
    }
}

/// How much of the upper and the lower half is on, in equal steps of time.
#[derive(Clone, PartialEq, Debug, Default)]
struct Edge {
    every: f64,
    /// Seconds that are left out at its start.
    skips: f64,
    on: Vec<[f64; 2]>,
    /// How much of its way each step has behind it, at the load that has the least and at the one that has the most.
    gone: Vec<[f64; 2]>,
}

impl Edge {
    /// Bends it a little so that it leads from one rest to the other. Only where the volts are at their start or their end
    /// already: there it hardly moves them, and on the way it would.
    fn lead(&mut self, start: [f64; 2], end: [f64; 2]) {
        let (first, last) = (self.on[0], self.on[STEPS]);
        for (o, gone) in self.on.iter_mut().zip(std::mem::take(&mut self.gone)) {
            let (early, late) = ((1.0 - gone[1].clamp(0.0, 1.0)).powi(AT_REST), gone[0].clamp(0.0, 1.0).powi(AT_REST));
            (0..2).for_each(|k| o[k] += (start[k] - first[k]) * early + (end[k] - last[k]) * late);
        }
        self.on[STEPS] = end;
    }

    fn at(&self, seconds: f64) -> [f64; 2] {
        let last = self.on.len() - 1;
        let place = ((seconds + self.skips) / self.every).clamp(0.0, last as f64);
        let i = (place as usize).min(last.saturating_sub(1));
        let (a, b) = (self.on[i], self.on[(i + 1).min(last)]);
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * (place - i as f64))
    }
}

/// What a pin was measured with.
struct Load {
    ohms: f64,
    to: f64,
    farads: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Buffer {
    /// What the silicon holds.
    pub farads: f64,
    /// What the chip is fed with.
    pub supply: f64,
    /// What an input takes for a zero and a one, in volts, if the file says so.
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// How long the file waits before an edge begins, which is left out here.
    pub waits: f64,
    /// How far the tables of currents and those of edges are apart at rest, as a part of the whole step.
    pub contradicts: f64,
    /// How much of each half is on when the pin has been low or high for long.
    rests: [[f64; 2]; 2],
    always: Vec<Pull>,
    up: Option<Pull>,
    down: Option<Pull>,
    /// Up and down.
    edges: Option<[Edge; 2]>,
    ends: [f64; 2],
}

impl Buffer {
    /// A pin of a file at work. A slow chip is one that also holds more.
    pub fn new(file: &File, model: &Model, corner: Corner, side: Side) -> Result<Buffer, Flaw> {
        let at = |v: Option<Three>| v.map(|v| v.at(corner));
        let supply = at(model.supply).or(at(model.pullup_from)).unwrap_or(0.0);
        let opposite = |v: &Three| match corner {
            Corner::Typical => v.typ,
            Corner::Slow => v.max.unwrap_or(v.typ),
            Corner::Fast => v.min.unwrap_or(v.typ),
        };
        let mut b = Buffer {
            farads: opposite(&model.farads).max(0.0),
            supply,
            low: at(model.low),
            high: at(model.high),
            waits: 0.0,
            contradicts: 0.0,
            rests: RESTS,
            always: Vec::new(),
            up: None,
            down: None,
            edges: None,
            ends: [0.0; 2],
        };
        b.add_always(model, corner, supply);
        for (name, mode) in &model.adds {
            let mode = mode.to_ascii_lowercase();
            let counts = mode == "all" || (mode == "driving") == (side != Side::Hears);
            if let Some(sub) = file.submodels.iter().find(|s| s.name.eq_ignore_ascii_case(name)).filter(|_| counts) {
                b.add_always(sub, corner, supply);
            }
        }
        let refs = [at(model.pulldown_from).unwrap_or(0.0), at(model.pullup_from).unwrap_or(supply)];
        let all = [at(model.power_clamp_from), at(model.ground_clamp_from), Some(refs[0]), Some(refs[1])];
        let all = all.into_iter().flatten();
        b.ends = all.fold([0.0f64, 0.0f64], |e, v| [e[0].min(v), e[1].max(v)]);
        b.ends = [b.ends[0] - BEYOND, b.ends[1] + BEYOND];
        if side == Side::Hears {
            return Ok(b);
        }
        if !model.kind.sends() {
            return Err(Flaw::Listens);
        }
        let pull = |table: &crate::file::Table, from| {
            let curve = table.at(corner);
            (!curve.is_empty()).then_some(Pull { curve, from })
        };
        b.up = pull(&model.pullup, Some(refs[1]));
        // Both halves of ECL count from the upper supply.
        b.down = pull(&model.pulldown, if model.is_ecl { Some(refs[1]) } else { (refs[0] != 0.0).then_some(refs[0]) });
        if !model.is_ecl && refs[0] != 0.0 {
            // Counted from the lower supply up, so the other way round.
            b.down = b.down.map(|p| Pull { curve: mirrored(&p.curve), ..p });
        }
        if b.up.is_none() && b.down.is_none() {
            return Err(Flaw::NoCurrents);
        }
        if side == Side::Still {
            return Ok(b);
        }
        // Edges that were only measured on a usual chip have the volts of one. What its halves do holds for the others too,
        // slower or quicker by as much as their steepness says.
        let mut waves = model.rising.iter().chain(&model.falling).peekable();
        if corner != Corner::Typical && waves.peek().is_some() && !waves.any(|w| w.table.has(corner)) {
            let usual = Buffer::new(file, model, Corner::Typical, side)?;
            let time = |s: &Option<[Option<Slope>; 3]>, c: Corner| s.and_then(|s| s[c as usize]).map(|s| s[1]);
            let longer = |s| {
                let k = time(s, corner).zip(time(s, Corner::Typical)).map(|(a, b)| a / b);
                k.filter(|k| (0.1..10.0).contains(k)).unwrap_or(1.0)
            };
            let ratios = [longer(&model.rises), longer(&model.falls)];
            b.edges = usual.edges.map(|edges| {
                let mut ratios = ratios.into_iter();
                edges.map(|mut e| {
                    let k = ratios.next().unwrap_or(1.0);
                    (e.every, e.skips) = (e.every * k, e.skips * k);
                    e
                })
            });
            (b.waits, b.rests, b.contradicts) = (usual.waits, usual.rests, usual.contradicts);
            return Ok(b);
        }
        let mut edges = Vec::new();
        let mut apart = 0.0f64;
        for rises in [true, false] {
            let (waves, slopes) = if rises { (&model.rising, &model.rises) } else { (&model.falling, &model.falls) };
            let other = if rises { &model.falls } else { &model.rises };
            apart = apart.max(b.apart(waves, corner, rises));
            let edge = b.by_waves(waves, corner, rises).or_else(|| {
                let place = corner as usize;
                let slope = |s: &Option<[Option<Slope>; 3]>| s.and_then(|s| s[place].or(s[0]));
                let slope = slope(slopes).or_else(|| slope(other))?;
                b.by_slope(slope, model.ramp_ohms, rises)
            });
            edges.push(edge.ok_or(Flaw::NoSpeed)?);
        }
        let [mut rise, mut fall]: [Edge; 2] = edges.try_into().map_err(|_| Flaw::NoSpeed)?;
        // Tables of currents and of edges never fit each other quite. Mostly a pin at rest is where its currents say. Where
        // the edges end somewhere else, as with those that push harder at first, they are what was measured in use.
        b.contradicts = apart;
        if apart > APART && !model.rising.is_empty() && !model.falling.is_empty() {
            let mean = |a: [f64; 2], b: [f64; 2]| std::array::from_fn(|i| (a[i] + b[i]) / 2.0);
            b.rests = [mean(rise.on[0], fall.on[STEPS]), mean(rise.on[STEPS], fall.on[0])];
        }
        for (e, rises) in [(&mut rise, true), (&mut fall, false)] {
            e.lead(b.rest(!rises), b.rest(rises));
        }
        // Both wait until the quicker one begins. What the chip needs to make up its mind is not of the board.
        let begins = |e: &Edge| {
            let first = e.on[0];
            let has = |on: &&[f64; 2]| (on[0] - first[0]).abs().max((on[1] - first[1]).abs()) > BEGUN;
            let at = e.on.iter().position(|on| has(&on)).unwrap_or(0);
            at.saturating_sub(1) as f64 * e.every
        };
        b.waits = begins(&rise).min(begins(&fall));
        // Each value counts from its step to the next one, so in the middle between them.
        for e in [&mut rise, &mut fall] {
            e.skips = b.waits - e.every / 2.0;
        }
        b.edges = Some([rise, fall]);
        Ok(b)
    }

    /// No chip but a resistor to a voltage, as fixtures and the ends of lines have.
    pub fn resistor(ohms: f64, volts: f64) -> Buffer {
        let curve = Curve::new(vec![[volts, 0.0], [volts + 1.0, 1.0 / ohms]]);
        Buffer {
            farads: 0.0,
            supply: volts,
            low: None,
            high: None,
            waits: 0.0,
            contradicts: 0.0,
            rests: RESTS,
            always: vec![Pull { curve, from: None }],
            up: None,
            down: None,
            edges: None,
            ends: [volts.min(0.0) - BEYOND, volts.max(0.0) + BEYOND],
        }
    }

    fn add_always(&mut self, model: &Model, corner: Corner, supply: f64) {
        let at = |v: Option<Three>| v.map(|v| v.at(corner));
        let (above, below) = (at(model.power_clamp_from).unwrap_or(supply), at(model.ground_clamp_from).unwrap_or(0.0));
        let power = model.power_clamp.at(corner);
        if !power.is_empty() {
            self.always.push(Pull { curve: power, from: Some(above) });
        }
        let ground = model.ground_clamp.at(corner);
        if !ground.is_empty() {
            let points = ground.points().iter().map(|p| [p[0] + below, p[1]]).collect();
            self.always.push(Pull { curve: Curve::new(points), from: None });
        }
        for (ohms, volts) in [(at(model.ground_ohms), below), (at(model.power_ohms), above)] {
            if let Some(ohms) = ohms.filter(|o| *o > 0.0) {
                let curve = Curve::new(vec![[volts, 0.0], [volts + 1.0, 1.0 / ohms]]);
                self.always.push(Pull { curve, from: None });
            }
        }
    }

    /// Its tables of currents: those that always count, the upper half and the lower half. Each with the volts that
    /// it counts from downwards, if it does.
    #[allow(clippy::type_complexity)]
    pub(crate) fn pulls(&self) -> (Vec<(&Curve, Option<f64>)>, Option<(&Curve, Option<f64>)>, Option<(&Curve, Option<f64>)>) {
        fn one(p: &Pull) -> (&Curve, Option<f64>) {
            (&p.curve, p.from)
        }
        (self.always.iter().map(one).collect(), self.up.as_ref().map(one), self.down.as_ref().map(one))
    }

    pub fn sends(&self) -> bool {
        self.edges.is_some()
    }

    /// The least and the most volts that make sense at this pin.
    pub fn range(&self) -> [f64; 2] {
        self.ends
    }

    /// How much of each half is on when the pin has been high or low for long.
    pub fn rest(&self, is_high: bool) -> [f64; 2] {
        self.rests[usize::from(is_high)]
    }

    /// How much of each half is on, if the pin was at rest and got told to change at these times. An edge that comes
    /// before the last one has ended goes on from there.
    pub fn on(&self, starts_high: bool, changes: &[(f64, bool)], seconds: f64) -> [f64; 2] {
        let mut on = self.rest(starts_high);
        let Some([rise, fall]) = &self.edges else { return on };
        for &(at, up) in changes.iter().take_while(|c| c.0 <= seconds) {
            let (edge, from) = if up { (rise, self.rest(false)) } else { (fall, self.rest(true)) };
            let now = edge.at(seconds - at);
            (0..2).for_each(|i| on[i] += now[i] - from[i]);
        }
        on
    }

    /// How long its longer edge takes from the first to the last change.
    pub fn lasts(&self) -> f64 {
        let all = self.edges.iter().flatten().map(|e| e.every * (e.on.len() - 1) as f64 - e.skips);
        all.fold(0.0, f64::max)
    }

    /// The amperes into the pin at some volts and how they grow with these, without what the silicon holds.
    pub fn amps(&self, volts: f64, on: [f64; 2]) -> (f64, f64) {
        let mut out = (0.0, 0.0);
        let mut add = |pull: &Pull, by: f64| {
            let (i, s) = pull.at(volts);
            out = (out.0 + by * i, out.1 + by * s);
        };
        self.always.iter().for_each(|p| add(p, 1.0));
        self.up.iter().for_each(|p| add(p, on[0]));
        self.down.iter().for_each(|p| add(p, on[1]));
        out
    }

    /// The volts at the pin if a resistor pulls it to others.
    pub fn volts(&self, on: [f64; 2], ohms: f64, to: f64) -> f64 {
        let [mut low, mut high] = [self.ends[0].min(to), self.ends[1].max(to)];
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            if self.amps(middle, on).0 + (middle - to) / ohms > 0.0 { high = middle } else { low = middle }
        }
        (low + high) / 2.0
    }


    /// The volts at the silicon from step to step while it sends into a resistor to some volts and a capacitor to
    /// ground, which is how makers measure it.
    pub fn alone(&self, ohms: f64, to: f64, farads: f64, starts_high: bool, changes: &[(f64, bool)], every: f64, steps: usize) -> Vec<f64> {
        let mut on = self.on(starts_high, changes, f64::NEG_INFINITY);
        let mut volts = self.volts(on, ohms, to);
        let mut out = vec![volts];
        let hold = 2.0 * (self.farads + farads) / every;
        let takes = |v: f64, on| {
            let (i, s) = self.amps(v, on);
            (i + (v - to) / ohms, s + 1.0 / ohms)
        };
        for i in 1..steps {
            let before = takes(volts, on).0;
            on = self.on(starts_high, changes, i as f64 * every);
            // The trapezoidal rule, and Newton's way to its answer.
            let mut new = volts;
            for _ in 0..50 {
                let (i, s) = takes(new, on);
                let step = (hold * (new - volts) + i + before) / (hold + s);
                new -= step;
                if step.abs() < 1e-9 {
                    break;
                }
            }
            volts = new;
            out.push(volts);
        }
        out
    }

    /// A pin of which only the usual values are known: its ohms, the volts it is fed with, how long its edges take from
    /// 10 % to 90 %, and what it holds.
    pub fn usual(ohms: f64, volts: f64, edge: f64, farads: f64) -> Buffer {
        let line = |sign: f64| Curve::new(vec![[0.0, 0.0], [1.0, sign / ohms]]);
        // An edge like a bell curve summed up, over six times its spread to both sides together.
        let spread = edge / 2.563;
        let every = 6.0 * spread / STEPS as f64;
        let part = |i: usize| {
            let x = (i as f64 / STEPS as f64 - 0.5) * 6.0;
            let tail = |x: f64| 1.0 / (1.0 + (-1.5976 * x - 0.070_56 * x.powi(3)).exp());
            let (first, last) = (tail(-3.0), tail(3.0));
            (tail(x) - first) / (last - first)
        };
        let rise = (0..=STEPS).map(|i| [part(i), 1.0 - part(i)]).collect();
        let fall = (0..=STEPS).map(|i| [1.0 - part(i), part(i)]).collect();
        Buffer {
            farads,
            supply: volts,
            up: Some(Pull { curve: line(-1.0), from: Some(volts) }),
            down: Some(Pull { curve: line(1.0), from: None }),
            edges: Some([rise, fall].map(|on| Edge { every, skips: 0.0, on, gone: Vec::new() })),
            always: Vec::new(),
            ends: [-BEYOND, volts + BEYOND],
            ..Buffer::resistor(1.0, 0.0)
        }
    }

    /// The ohms behind which a source without limits would send the same edge into a line of 50 ohms.
    pub fn ohms(&self, is_high: bool) -> f64 {
        let on = self.rest(is_high);
        let other = self.volts(self.rest(!is_high), 1e6, self.supply / 2.0);
        let (free, volts) = (self.volts(on, 1e6, self.supply / 2.0), self.volts(on, 50.0, other));
        50.0 * (free - volts).abs() / (volts - other).abs().max(1e-6)
    }

    /// How far the volts where an edge begins and ends are from those that the currents lead to.
    fn apart(&self, waves: &[Wave], corner: Corner, rises: bool) -> f64 {
        let one = |w: &Wave| {
            let table = w.table.at(corner);
            let (Some(first), Some(last)) = (table.first(), table.last()) else { return 0.0 };
            let off = |volts: f64, high: bool| (volts - self.volts(self.rest(high), w.ohms, w.volts.at(corner))).abs();
            off(first[1], !rises).max(off(last[1], rises)) / (last[1] - first[1]).abs().max(0.05)
        };
        waves.iter().filter(|w| w.ohms > 0.0 && w.table.has(corner)).map(one).fold(0.0, f64::max)
    }

    /// From tables of how the pin moves into known loads.
    fn by_waves(&self, waves: &[Wave], corner: Corner, rises: bool) -> Option<Edge> {
        let mut loads: Vec<(f64, f64, f64, Curve)> = Vec::new();
        for w in waves.iter().filter(|w| w.ohms > 0.0 && w.table.has(corner)) {
            let curve = w.table.at(corner);
            if curve.points().len() > 1 {
                loads.push((w.ohms, w.volts.at(corner), w.farads, curve));
            }
        }
        // The two that differ the most say the most.
        let mut best = (0, 0);
        for i in 0..loads.len() {
            for j in 0..i {
                let far = |(a, b): (usize, usize)| (loads[a].1 - loads[b].1).abs() + (loads[a].0 / loads[b].0).ln().abs();
                if best.0 == best.1 || far((i, j)) > far(best) {
                    best = (i, j);
                }
            }
        }
        let is_same = |a: &(f64, f64, f64, Curve), b: &(f64, f64, f64, Curve)| {
            (a.0 - b.0).abs() < 0.05 * b.0 && (a.1 - b.1).abs() < 0.05 * self.supply.abs().max(0.1)
        };
        let used: Vec<&(f64, f64, f64, Curve)> = match loads.len() {
            0 => return None,
            1 => vec![&loads[0]],
            // Some makers give one table twice. It says no more than one.
            _ if is_same(&loads[best.0], &loads[best.1]) => vec![&loads[best.0]],
            _ => vec![&loads[best.0], &loads[best.1]],
        };
        let end = used.iter().filter_map(|w| w.3.last()).map(|p| p[0]).fold(0.0, f64::max);
        if end <= 0.0 {
            return None;
        }
        let every = end / STEPS as f64;
        let seen = |i: usize| -> Vec<(f64, f64)> {
            let t = i as f64 * every;
            let half = every / 2.0;
            used.iter().map(|w| (w.3.held(t), (w.3.held(t + half) - w.3.held(t - half)) / every)).collect()
        };
        let loads: Vec<Load> = used.iter().map(|w| Load { ohms: w.0, to: w.1, farads: w.2 }).collect();
        Some(self.halves(every, &loads, seen, rises))
    }

    /// From nothing but how steep it is.
    fn by_slope(&self, [volts, seconds]: Slope, ohms: f64, rises: bool) -> Option<Edge> {
        let ohms = if ohms > 0.0 { ohms } else { 50.0 };
        // It was measured against the side that it leaves, or against the only one that it has no half for.
        let to = match (&self.up, &self.down) {
            (None, _) => self.supply,
            (_, None) => 0.0,
            _ if rises => 0.0,
            _ => self.supply,
        };
        let level = |high: bool| self.volts(self.rest(high), ohms, to);
        let (from, until) = (level(!rises), level(rises));
        let slope = (volts / seconds).abs();
        let time = (until - from).abs() / slope;
        if !(time > 0.0 && time.is_finite()) {
            return None;
        }
        // Round at both ends, as nothing jumps, with the same steepness in the middle.
        let whole = 1.0 + ROUND;
        let every = 1.25 * time / STEPS as f64;
        let seen = |i: usize| -> Vec<(f64, f64)> {
            let part = (i as f64 * every / time).min(whole);
            let near = part.min(whole - part);
            let gone = if near < ROUND { near * near / (2.0 * ROUND) } else { near - ROUND / 2.0 };
            let gone = if part > whole / 2.0 { 1.0 - gone } else { gone };
            vec![(from + (until - from) * gone, (until - from) / time * (near / ROUND).min(1.0))]
        };
        Some(self.halves(every, &[Load { ohms, to, farads: 0.0 }], seen, rises))
    }

    /// How much of both halves is on, if `seen` gives the volts at the pin and their speed for each load at each step.
    /// A pin of its own runs along, so that what a half can't do in one step is made up for in the next ones.
    fn halves(&self, every: f64, loads: &[Load], seen: impl Fn(usize) -> Vec<(f64, f64)>, rises: bool) -> Edge {
        let start = self.rest(!rises);
        let pull = |p: &Option<Pull>, volts: f64| p.as_ref().map_or((0.0, 0.0), |p| p.at(volts));
        let mut last = start;
        let mut on = Vec::with_capacity(STEPS + 1);
        let mut runs: Vec<f64> = seen(0).into_iter().map(|s| s.0).collect();
        let ways: Vec<[f64; 2]> = seen(0).into_iter().zip(seen(STEPS)).map(|(a, b)| [a.0, b.0 - a.0]).collect();
        let mut gone = Vec::with_capacity(STEPS + 1);
        for i in 0..=STEPS {
            let far = runs.iter().zip(&ways).filter(|(_, w)| w[1].abs() > 0.05).map(|(v, w)| (v - w[0]) / w[1]);
            let all = far.fold([f64::MAX, f64::MIN], |g, p| [g[0].min(p), g[1].max(p)]);
            let time = i as f64 / STEPS as f64;
            gone.push(if all[0] > all[1] { [time; 2] } else { all });
            let mut rows: Vec<([f64; 2], f64)> = Vec::with_capacity(2);
            // By load: the amperes that count always and their growth, and how both halves' amperes grow.
            let mut slopes: Vec<(f64, f64, [f64; 2])> = Vec::with_capacity(2);
            for ((load, volts), (aim, speed)) in loads.iter().zip(&mut runs).zip(seen(i)) {
                let holds = self.farads + load.farads;
                if holds <= 0.0 {
                    *volts = aim;
                }
                let speed = speed + (aim - *volts) / (MENDS * every);
                let always = self.always.iter().map(|p| p.at(*volts)).fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
                let always = (always.0 + (*volts - load.to) / load.ohms, always.1 + 1.0 / load.ohms);
                let (up, down) = (pull(&self.up, *volts), pull(&self.down, *volts));
                rows.push(([up.0, down.0], -(always.0 + holds * speed)));
                slopes.push((always.0, always.1, [up.1, down.1]));
            }
            // Least squares, held a little by what was before.
            let size = rows.iter().flat_map(|r| r.0).fold(0.0f64, |m, v| m.max(v.abs()));
            let hold = (CALM * size).powi(2).max(1e-18);
            let new = match (&self.up, &self.down) {
                (Some(_), Some(_)) if rows.len() > 1 => {
                    let (mut a, mut b, mut d) = (hold, 0.0, hold);
                    let mut to = [hold * last[0], hold * last[1]];
                    for ([u, l], amps) in &rows {
                        a += u * u;
                        b += u * l;
                        d += l * l;
                        to = [to[0] + u * amps, to[1] + l * amps];
                    }
                    let whole = a * d - b * b;
                    [(d * to[0] - b * to[1]) / whole, (a * to[1] - b * to[0]) / whole]
                }
                // One load says only how the two share it.
                (Some(_), Some(_)) => {
                    let ([u, l], amps) = rows[0];
                    let by = u - l;
                    let up = (by * (amps - l) + hold * last[0]) / (by * by + hold);
                    [up, 1.0 - up]
                }
                (up, _) => {
                    let which = usize::from(up.is_none());
                    let (mut a, mut to) = (hold, hold * last[which]);
                    for (pulls, amps) in &rows {
                        a += pulls[which] * pulls[which];
                        to += pulls[which] * amps;
                    }
                    let mut out = [0.0; 2];
                    out[which] = to / a;
                    out[1 - which] = 1.0 - out[which];
                    out
                }
            };
            last = new.map(|v| v.clamp(1.0 - MOST, MOST));
            on.push(last);
            for (k, volts) in runs.iter_mut().enumerate() {
                let holds = self.farads + loads[k].farads;
                let amps = slopes[k].0 + last[0] * rows[k].0[0] + last[1] * rows[k].0[1];
                let slope = (slopes[k].1 + last[0] * slopes[k].2[0] + last[1] * slopes[k].2[1]).max(1e-6);
                if holds > 0.0 {
                    *volts -= amps / slope * (1.0 - (-slope * every / holds).exp());
                }
            }
        }
        Edge { every, skips: 0.0, on, gone }
    }
}

/// `f(-x)`.
fn mirrored(curve: &Curve) -> Curve {
    Curve::new(curve.points().iter().map(|p| [-p[0], p[1]]).collect())
}
