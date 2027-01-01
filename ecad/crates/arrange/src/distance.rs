//! What has to stand away from what, how far, why, and what it costs if there is no room.
//!
//! Each distance is handed over by what knows it: the noise on the supply cable (`ecad_bench::conducted`) says how far
//! the filter has to be from the converter, the warmth of the board which part would measure or age wrong, and a person
//! may say "far from U1" in the field [`FIELD`]. The search keeps to them (see [`crate::through`]), [`distances`] lists
//! them for a finished board. Where a number has no source but our own opinion, [`Why::source`] says so.

use crate::edge::{antenna, direction};
use crate::heat::{Spread, minds};
use crate::problem::{Part, Place, Problem, Pull, Shape, mirrored, shifted, turned};
use crate::state::middle;
use crate::wish::Broken;
use ecad_bench::conducted::{Front, Rule, Switcher};
use ecad_bench::{Bench, Settings, Work, years};
use ecad_board::{Board, Footprint, NetId};
use ecad_geom::{MM, Pt, Rect};
use ecad_intent::Intent;
use ecad_roles::{BondKind, Kind, Roles};
use ecad_say::{Said, Word, code, plain, say, word};
use ecad_sexpr::NodeId;
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// The field of a symbol or footprint that names parts it has to be away from, such as "U1 20 mm, L2".
pub const FIELD: &str = code("Far from");
/// So far, in millimetres, if the field says no number and nothing else knows one. Our own opinion.
pub const USUAL: f64 = 10.0;

/// From an antenna to coils of others, in millimetres. Espressif wants that much free on all sides of the antenna.
const ANTENNA: f64 = 15.0;
/// From a magnetic sensor to the coil of a converter, by Bosch Sensortec for the BMM150.
const MAGNET: f64 = 10.0;
/// From clocks and weak signals to the coils of others.
pub(crate) const WEAK: f64 = 5.5;
/// The noise on the supply cable is to stay so many decibels below the limit, as the calculation is not exact.
const ROOM: f64 = 6.0;
/// So many degrees more make a sensor wrong, and so many cost a capacitor half of its life.
const WRONG: f64 = 2.0;
const WARM: f64 = 10.0;
/// So many degrees at the edge of a part are a mistake of the simulation.
const UNBELIEVABLE: f64 = 200.0;
/// Nobody asks for more than this because of warmth, in millimetres, as boards end before.
const FARTHEST: f64 = 60.0;

/// Magnetic sensors, by how their names begin.
const MAGNETIC: [&str; 24] = [
    "QMC58", "QMC63", "HMC58", "HMC59", "LIS3MDL", "LIS2MDL", "IIS2MDC", "BMM150", "BMM350", "MMC56", "MMC59", "MMC34", "MAG3110", "AK8963",
    "AK0991", "IST83", "MPU-9250", "MPU9250", "ICM-20948", "BNO055", "LSM9DS", "LSM303", "RM3100", "MLX90393",
];

/// Why two parts stand apart.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    /// The field of a converter would go past the filter of its supply cable.
    Filter,
    /// A coil beside an antenna disturbs what it hears.
    Antenna,
    /// The current in a coil, in amperes, turns the needle of a compass.
    Magnet { amps: f64 },
    /// A coil beside a clock or a weak signal.
    Weak,
    /// The heat of the other part, in watts, makes a sensor wrong.
    Sensor { watts: f64 },
    /// Or it dries a capacitor out. How many hours it lasts without that, if anything tells it.
    Ages { watts: f64, hours: Option<f64> },
    /// A person said so.
    Said,
}

impl Why {
    /// The reason in a few words, as the end of a sentence.
    pub fn reason(&self) -> &'static str {
        match self {
            Why::Filter => word!("its field would go past the filter of the supply cable"),
            Why::Antenna => word!("its coil disturbs what the antenna hears"),
            Why::Magnet { .. } => word!("the current in the coil turns the compass"),
            Why::Weak => word!("its field gets into the weak signal"),
            Why::Sensor { .. } => word!("the sensor would measure its warmth"),
            Why::Ages { .. } => word!("its warmth dries the capacitor out"),
            Why::Said => word!("you said so"),
        }
    }

    /// Where the number of millimetres is from.
    pub fn source(&self) -> &'static str {
        match self {
            Why::Filter => word!("worked out by `ecad conducted`, with a rule of thumb of our own for the field"),
            Why::Antenna => word!("Espressif, Hardware Design Guidelines: 15 mm free around an antenna"),
            Why::Magnet { .. } => word!("Bosch Sensortec about the BMM150: 1 cm from the coil of a converter"),
            Why::Weak => word!("our own opinion, which most boards of professionals keep to"),
            Why::Sensor { .. } => word!("how warmth spreads in a board; 2 °C as the limit is our own opinion"),
            Why::Ages { .. } => word!("how warmth spreads in a board; each 10 °C halve the life (Nippon Chemi-Con)"),
            Why::Said => word!("the field Far from"),
        }
    }
}

/// From where to where a distance is measured.
#[derive(Clone, Debug)]
pub(crate) enum End {
    /// All that the part takes.
    Body,
    /// The box around its pads.
    Copper,
    /// Its middle.
    Middle,
    /// The middle of some of its pads.
    Pads(Vec<u32>),
    /// A box in each of its poses.
    Area(Box<[Rect; 8]>),
}

/// Two parts that have to stand apart.
#[derive(Clone, Debug)]
pub struct Distance {
    /// The one that is disturbed, and the one that disturbs.
    pub parts: [u32; 2],
    pub mm: f64,
    pub why: Why,
    pub(crate) ends: [End; 2],
    /// From the edge of the coil to its middle, in millimetres. Its field falls from there.
    deep: f64,
}

/// What a missing decibel of the filter costs in the search, in millimetres of track, and a coil that touches what it
/// disturbs, and what a person said, once and for each millimetre.
const DECIBEL: f64 = 2.0;
const LOUD: f64 = 48.0;
const TRACKS: f64 = 1.0;
const SAID: (f64, f64) = (30.0, 10.0);

fn mm(v: i64) -> f64 {
    v as f64 / f64::from(MM)
}

/// Between the edges of two boxes, in millimetres.
pub fn gap(a: &Rect, b: &Rect) -> f64 {
    let along = |a: (i32, i32), b: (i32, i32)| (i64::from(b.0) - i64::from(a.1)).max(i64::from(a.0) - i64::from(b.1)).max(0);
    let (x, y) = (along((a.min.x, a.max.x), (b.min.x, b.max.x)), along((a.min.y, a.max.y), (b.min.y, b.max.y)));
    mm(x).hypot(mm(y))
}

impl Distance {
    /// How far the two are apart with the parts at these places, in millimetres.
    pub(crate) fn away(&self, problem: &Problem, at: [Place; 2]) -> f64 {
        let shape = |k: usize| problem.shape(self.parts[k] as usize, at[k]);
        if let (End::Pads(a), End::Pads(b)) = (&self.ends[0], &self.ends[1]) {
            let (p, q) = (shape(0), shape(1));
            let by = at[0].at - at[1].at;
            let to = |i: &u32| {
                let own = p.pins[*i as usize].at + by;
                b.iter().map(|&j| own.distance(q.pins[j as usize].at)).fold(f64::INFINITY, f64::min)
            };
            return a.iter().map(to).fold(f64::INFINITY, f64::min) / f64::from(MM);
        }
        let of = |k: usize| {
            let own: &Shape = shape(k);
            let own = match &self.ends[k] {
                End::Body => own.extent,
                End::Copper | End::Pads(_) => own.copper,
                End::Middle => Rect::of([middle(&own.extent)]),
                End::Area(all) => all[usize::from(at[k].pose & 7)],
            };
            shifted(&own, at[k].at)
        };
        gap(&of(0), &of(1))
    }

    /// What it costs in the search with so many millimetres between them. Weak signals and warmth have costs of their own.
    pub(crate) fn cost(&self, away: f64) -> f64 {
        // The copper of a filter also has tracks, and they lead nearer than its pads.
        let mm = self.mm + if self.why == Why::Filter { TRACKS } else { 0.0 };
        if away >= mm {
            return 0.0;
        }
        match self.why {
            Why::Filter => DECIBEL * 60.0 * (mm / away.max(1.0)).log10(),
            Why::Antenna | Why::Magnet { .. } => LOUD * (1.0 - away / self.mm),
            Why::Said => SAID.0 + SAID.1 * (self.mm - away),
            Why::Weak | Why::Sensor { .. } | Why::Ages { .. } => 0.0,
        }
    }

    /// Whether the search has to look at it here. Weak signals and warmth have costs of their own.
    pub(crate) fn is_searched(&self) -> bool {
        matches!(self.why, Why::Filter | Why::Antenna | Why::Magnet { .. } | Why::Said)
    }

    /// How much stronger the field is than at the distance that it should have. It falls with the third power.
    fn decibels(&self, away: f64) -> f64 {
        (60.0 * ((self.mm + self.deep) / (away + self.deep).max(1.0)).log10()).max(0.0)
    }

    /// How much is given up, from 0 to 1.
    pub(crate) fn missing(&self, away: f64) -> f64 {
        match self.why {
            _ if away >= self.mm => 0.0,
            Why::Filter => (self.decibels(away) / 20.0).min(1.0),
            Why::Said => 1.0,
            _ => 1.0 - away / self.mm,
        }
    }

    /// How many times as large or as long everything else may be for a layout that keeps to it: much where a device
    /// would fail, or where somebody asked for it.
    fn price(&self, away: f64) -> f64 {
        match self.why {
            _ if away >= self.mm => 0.0,
            Why::Filter => {
                let over = self.decibels(away);
                0.02 * over + 0.2 * (over - ROOM).max(0.0)
            }
            Why::Said => 1.0,
            _ => 0.3 * (1.0 - away / self.mm),
        }
    }
}

/// A distance on a board.
#[derive(Clone, Debug)]
pub struct Kept {
    /// The names of the one that is disturbed and of the one that disturbs, and their nodes.
    pub names: [String; 2],
    pub nodes: [NodeId; 2],
    /// What it should be and what it is, in millimetres.
    pub needs: f64,
    pub is: f64,
    pub why: Why,
    /// What it costs that they are nearer, and nothing if they aren't.
    pub loses: Option<Said>,
    pub(crate) missing: f64,
    pub(crate) price: f64,
}

impl Kept {
    pub fn is_kept(&self) -> bool {
        self.loses.is_none()
    }

    /// The whole of it in one sentence.
    pub fn says(&self) -> Said {
        let [a, b] = &self.names;
        let (is, needs) = (short(self.is), short(self.needs));
        match &self.loses {
            None => say!("{a} is {is} mm from {b}, and needs {needs}: {}", Word(self.why.reason())),
            Some(loses) => say!("{a} is {is} mm from {b} instead of {needs}: {loses}"),
        }
    }
}

/// So many millimetres in words. Large ones need no digits behind the point.
fn short(mm: f64) -> String {
    if mm < 9.95 { format!("{mm:.1}") } else { format!("{mm:.0}") }
}

/// What the checks know about a board before anything is placed.
pub(crate) struct Known {
    /// The heat of each part when all chips take their most, in watts.
    pub watts: Vec<f64>,
    fronts: Vec<Front>,
    switchers: Vec<Switcher>,
    /// Hours that capacitors last which dry out.
    ages: HashMap<u32, Option<f64>>,
}

impl Known {
    pub fn nothing(parts: usize) -> Known {
        Known { watts: vec![0.0; parts], fronts: Vec::new(), switchers: Vec::new(), ages: HashMap::new() }
    }

    /// Nothing is known about a board that cannot be simulated.
    pub fn of(board: &Board, roles: &Roles, intent: &Intent) -> Known {
        let bench = Bench::new(board, roles, intent, &Settings::default());
        let Ok(state) = bench.run(Work::Most) else {
            return Known::nothing(roles.parts.len());
        };
        let own = |part: u32| Some((part, bench.ages_at(part, bench.celsius(&state, part))?.1));
        Known {
            fronts: bench.fronts(&state, Rule::Home, ROOM),
            switchers: bench.switchers(&state),
            ages: (0..roles.parts.len() as u32).filter_map(own).collect(),
            watts: state.watts,
        }
    }
}

/// All distances of a board. `pulls` tells what belongs together.
pub(crate) fn all(board: &Board, roles: &Roles, parts: &[Part], pulls: &[Pull], known: &Known) -> Vec<Distance> {
    let mut out = Vec::new();
    let is_there = |i: u32| parts[i as usize].ride.is_none() && !parts[i as usize].shapes[0].extent.is_empty();
    filters(board, parts, known, &mut out);
    let half = |i: u32| {
        let (w, h) = parts[i as usize].shapes[0].copper.size();
        mm(w + h) / 4.0
    };
    // Each coil that is switched, with the chip that it belongs to.
    let mut coils: Vec<[u32; 2]> = pulls.iter().filter(|p| p.kind == BondKind::Switching).map(|p| p.parts).collect();
    coils.sort_unstable();
    coils.dedup_by_key(|c| c[0]);
    coils.retain(|c| roles.parts[c[0] as usize].kind == Kind::Inductor);
    let belongs = |a: u32, b: u32| pulls.iter().any(|p| p.parts == [a, b] || p.parts == [b, a]);
    for (i, f) in (0u32..).zip(&board.footprints).filter(|(i, _)| is_there(*i)) {
        let kind = roles.parts[i as usize].kind;
        let area = antenna(f, kind);
        let is_magnetic = kind == Kind::Chip && begins(f, &MAGNETIC);
        for &[coil, chip] in coils.iter().filter(|c| c[1] != i && c[0] != i && !belongs(i, c[0]) && is_there(c[0])) {
            let deep = half(coil);
            if let Some(area) = area {
                let ends = [End::Area(Box::new(poses(area, &parts[i as usize]))), End::Copper];
                out.push(Distance { parts: [i, coil], mm: ANTENNA, why: Why::Antenna, ends, deep });
            }
            if is_magnetic {
                let amps = known.switchers.iter().find(|s| s.coil == coil || s.part == chip).map_or(0.0, |s| s.amps);
                out.push(Distance { parts: [i, coil], mm: MAGNET, why: Why::Magnet { amps }, ends: [End::Copper, End::Copper], deep });
            }
        }
    }
    for t in crate::through::quiet(parts, pulls).into_iter().filter(|t| t.parts.iter().all(|&p| is_there(p))) {
        out.push(Distance { parts: t.parts, mm: WEAK, why: Why::Weak, ends: [End::Copper, End::Copper], deep: half(t.parts[1]) });
    }
    warmth(board, roles, parts, known, &belongs, &mut out);
    let names: HashMap<&str, u32> = (0u32..).zip(&board.footprints).map(|(i, f)| (f.reference(), i)).collect();
    for (i, f) in (0u32..).zip(&board.footprints).filter(|(i, _)| is_there(*i)) {
        for (name, said) in far_from(f).and_then(Result::ok).unwrap_or_default() {
            let Some(&other) = names.get(name.as_str()).filter(|&&o| o != i && is_there(o)) else { continue };
            let is_pair = |d: &&Distance| d.parts == [i, other] || d.parts == [other, i];
            let known = out.iter().filter(is_pair).map(|d| d.mm).fold(USUAL, f64::max);
            out.push(Distance { parts: [i, other], mm: said.unwrap_or(known), why: Why::Said, ends: [End::Body, End::Body], deep: 0.0 });
        }
    }
    out
}

/// The copper in front of a filter from the converters behind it.
fn filters(board: &Board, parts: &[Part], known: &Known, out: &mut Vec<Distance>) {
    let pads = |part: u32, net: NetId| {
        let own = &parts[part as usize];
        // The pads of a part that moves with another one are among those of that.
        let (lead, first) = own.ride.map_or((part, 0), |r| (r.on, r.first_pad));
        let all = &board.footprints[part as usize].pads;
        let place = |k: u32| parts[lead as usize].pads.iter().position(|&p| p == first + k).map(|p| p as u32);
        let all: Vec<u32> = (0u32..).zip(all).filter(|(_, p)| p.net == net).filter_map(|(k, _)| place(k)).collect();
        (lead, all)
    };
    for f in &known.fronts {
        let (converter, own) = pads(f.converter, f.net);
        for &(part, net) in &f.before {
            let (part, front) = pads(part, net);
            if part != converter && !front.is_empty() && !own.is_empty() {
                let ends = [End::Pads(front), End::Pads(own.clone())];
                out.push(Distance { parts: [part, converter], mm: f.mm, why: Why::Filter, ends, deep: 0.0 });
            }
        }
    }
}

/// Sensors and capacitors from what makes heat, where that matters.
fn warmth(board: &Board, roles: &Roles, parts: &[Part], known: &Known, belongs: &dyn Fn(u32, u32) -> bool, out: &mut Vec<Distance>) {
    let spread = Spread::of(board);
    let half = |i: u32| {
        let (w, h) = parts[i as usize].shapes[0].extent.size();
        mm(w + h) / 4.0
    };
    let is_there = |i: u32| parts[i as usize].ride.is_none() && !parts[i as usize].shapes[0].extent.is_empty();
    for (i, f) in (0u32..).zip(&board.footprints).filter(|(i, _)| is_there(*i)) {
        let kind = roles.parts[i as usize].kind;
        let is_sensor = minds(f, kind).is_some_and(|m| m >= 1.0);
        let hours = known.ages.get(&i);
        let limit = if is_sensor { WRONG } else if hours.is_some() { WARM } else { continue };
        for (hot, &watts) in (0u32..).zip(&known.watts).filter(|(o, w)| *o != i && is_there(*o) && !belongs(i, *o) && **w > 0.0) {
            // Nothing gets so hot. The simulation takes a wrong value for something there, and says so about the part itself.
            if spread.degrees(watts, half(hot)) > UNBELIEVABLE {
                continue;
            }
            // Side by side is the worst that can be.
            if roles.parts[hot as usize].kind == Kind::Connector || spread.degrees(watts, half(hot) + half(i)) < limit {
                continue;
            }
            let (mut near, mut far) = (half(hot) + half(i), FARTHEST);
            while far - near > 0.1 {
                let between = (near + far) / 2.0;
                if spread.degrees(watts, between) > limit { near = between } else { far = between }
            }
            let why = match hours {
                Some(&hours) if !is_sensor => Why::Ages { watts, hours },
                _ => Why::Sensor { watts },
            };
            out.push(Distance { parts: [i, hot], mm: far, why, ends: [End::Middle, End::Middle], deep: 0.0 });
        }
    }
}

fn begins(f: &Footprint, names: &[&str]) -> bool {
    let value = f.value().to_uppercase();
    names.iter().any(|n| value.starts_with(n))
}

/// A box in a footprint's own frame, in all poses of the part.
fn poses(r: Rect, part: &Part) -> [Rect; 8] {
    let corners = [r.min, Pt { x: r.max.x, y: r.min.y }, r.max, Pt { x: r.min.x, y: r.max.y }];
    let first = Rect::of(corners.map(|c| c.rotated(part.base)));
    std::array::from_fn(|pose| turned(if pose & 4 == 0 { first } else { mirrored(first) }, pose & 3))
}

/// What a board gives up with its parts at these places. Of several parts in front of one filter only the nearest counts.
pub(crate) fn kept(board: &Board, problem: &Problem, places: &[Place]) -> Vec<Kept> {
    let spread = Spread::of(board);
    let mut out: Vec<([u32; 2], Kept)> = Vec::new();
    for d in &problem.distances {
        let is = d.away(problem, d.parts.map(|p| problem.place_of(p as usize, places)));
        let names = d.parts.map(|p| problem.parts[p as usize].reference.clone());
        let loses = (is + 0.05 < d.mm).then(|| loses(d, is, &names, &spread));
        let found = Kept {
            nodes: d.parts.map(|p| problem.parts[p as usize].node), needs: d.mm, is, why: d.why, loses, missing: d.missing(is), price: d.price(is), names,
        };
        let same = out.iter_mut().find(|(parts, k)| d.why == Why::Filter && k.why == Why::Filter && parts[1] == d.parts[1]);
        match same {
            Some(own) if own.1.is <= is => {}
            Some(own) => *own = (d.parts, found),
            None => out.push((d.parts, found)),
        }
    }
    let mut out: Vec<Kept> = out.into_iter().map(|o| o.1).collect();
    out.sort_by(|a, b| b.missing.total_cmp(&a.missing).then(a.names.cmp(&b.names)));
    out
}

/// What it costs that two parts are nearer than they should be.
fn loses(d: &Distance, is: f64, [own, other]: &[String; 2], spread: &Spread) -> Said {
    let decibels = d.decibels(is);
    match d.why {
        Why::Filter if decibels > ROOM => {
            say!("the field of {other} goes past the filter, and the noise on the supply cable is about {:.0} dB over the limit for homes", decibels - ROOM)
        }
        Why::Filter => say!("the field of {other} goes past the filter. The noise on the supply cable stays below the limit, but only by about {:.0} dB", ROOM - decibels),
        Why::Antenna => say!("the antenna hears about {decibels:.0} dB more of the noise of that coil"),
        // Of a straight wire, 0.2 µT for an ampere at a metre. A coil in metal leaks less.
        Why::Magnet { amps } if amps >= 0.01 => {
            say!("up to {:.0} µT of its {amps:.1} A reach the compass, and the earth has only 25 to 65", 200.0 * amps / (is + d.deep).max(1.0))
        }
        Why::Magnet { .. } => say!("the compass gets about {decibels:.0} dB more of the field of that coil"),
        Why::Weak => say!("about {decibels:.0} dB more of the noise of that coil get into the weak signal"),
        Why::Sensor { watts } => say!("{other} warms it by about {:.0} °C, and that is what it measures", spread.degrees(watts, is)),
        Why::Ages { watts, hours } => {
            let degrees = spread.degrees(watts, is);
            let share = 2_f64.powf(-degrees / 10.0);
            let warm = say!("{other} warms it by about {degrees:.0} °C");
            match hours {
                Some(hours) => say!("{warm}, so it lasts about {} without pause instead of {}", years(hours * share), years(hours)),
                None => say!("{warm}, so {own} lasts only {:.0} % as long", 100.0 * share),
            }
        }
        Why::Said => say!("the field Far from wants more"),
    }
}

/// By how many times more a layout may cost that gives up less, see [`Distance::price`].
pub(crate) fn price(all: &[Kept]) -> f64 {
    all.iter().map(|k| k.price).sum::<f64>().min(6.0)
}

/// All distances of a finished board, those that are not kept first. `roles` are best made with the schematic, see
/// [`Roles::with_hints`].
pub fn distances(board: &Board, roles: Roles) -> Vec<Kept> {
    let options = crate::Options { keep_angles: true, move_connectors: true, ..crate::Options::default() };
    let problem = Problem::new(board, roles, &options);
    let places: Vec<Place> = problem.parts.iter().map(|p| p.start).collect();
    kept(board, &problem, &places)
}

/// The parts that a field names, each with its distance in millimetres if it says one.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Far(pub Vec<(String, Option<f64>)>);

impl FromStr for Far {
    type Err = Said;

    fn from_str(text: &str) -> Result<Far, Said> {
        let mut out: Vec<(String, Option<f64>)> = Vec::new();
        let words = text.replace([',', ';', '(', ')'], " ");
        for word in words.split_whitespace() {
            let lower = word.to_lowercase();
            if ["mm", "and", "from", "far", "by", "the"].contains(&lower.as_str()) {
                continue;
            }
            let number = lower.trim_end_matches("mm").parse::<f64>();
            match (number, out.last_mut()) {
                (Ok(mm), Some((_, own @ None))) if (0.1..=500.0).contains(&mm) => *own = Some(mm),
                (Err(_), _) if word.chars().any(char::is_alphabetic) => out.push((word.to_owned(), None)),
                _ => return Err(say!("\"{text}\" names no parts; write it as U1, or as U1 20 mm")),
            }
        }
        Ok(Far(out))
    }
}

impl fmt::Display for Far {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let one = |(name, mm): &(String, Option<f64>)| mm.map_or(name.clone(), |mm| plain!("{name} {mm} mm"));
        f.write_str(&self.0.iter().map(one).collect::<Vec<_>>().join(", "))
    }
}

/// What the field of a footprint says, if it has one.
pub fn far_from(f: &Footprint) -> Option<Result<Vec<(String, Option<f64>)>, Said>> {
    let text = f.field(FIELD).filter(|t| !t.trim().is_empty())?;
    Some(text.parse::<Far>().map(|f| f.0))
}

/// Parts that are nearer to another one than their field says, and fields that say nothing one can keep to.
pub fn too_near(board: &Board) -> Vec<Broken> {
    let body = |f: &Footprint| crate::labels::body(f).into_iter().fold(Rect::EMPTY, Rect::union);
    let mut out = Vec::new();
    for f in &board.footprints {
        let Some(said) = far_from(f) else { continue };
        let name = f.reference();
        let mut tell = |text: Said| out.push(Broken { node: f.node, text });
        let said = match said {
            Ok(said) => said,
            Err(e) => {
                tell(say!("The field {FIELD} of {name} cannot be read: {e}"));
                continue;
            }
        };
        for (other, mm) in said {
            let Some(o) = board.footprints.iter().find(|o| o.reference() == other && o.node != f.node) else {
                tell(say!("{name} is to stay far from {other}, but there is no such part"));
                continue;
            };
            let (needs, is) = (mm.unwrap_or(USUAL), gap(&body(f), &body(o)));
            if is + 0.01 < needs {
                tell(say!("{name} is only {} mm from {other}, and its field {FIELD} wants {}", short(is), short(needs)));
            }
        }
    }
    out
}

/// The part of a box beyond a line across it, on the side that a quarter turn from the right looks to.
pub(crate) fn part_beyond(body: Rect, quarter: u8, from: i32) -> Rect {
    let mut r = body;
    match direction(quarter) {
        Pt { x: 1, .. } => r.min.x = from.min(r.max.x),
        Pt { x: -1, .. } => r.max.x = (-from).max(r.min.x),
        Pt { y: 1, .. } => r.min.y = from.min(r.max.y),
        _ => r.max.y = (-from).max(r.min.y),
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_people_write() {
        let read = |t: &str| t.parse::<Far>().map(|f| f.to_string());
        assert_eq!(read("U1").unwrap(), "U1");
        assert_eq!(read("far from U1 by 20mm and L2, J3 5 mm").unwrap(), "U1 20 mm, L2, J3 5 mm");
        assert_eq!(read("").unwrap(), "");
        for bad in ["20", "U1 20 30", "U1 -4", "U1 9999"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
