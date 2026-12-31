//! How quiet the supplies are. Chips take their current in steps, and regulators with a coil switch
//! on and off all the time. How much of it comes through at a chip depends on the capacitors, on
//! where they are, and on the copper in between.
//!
//! Every supply becomes a small circuit: its capacitors with what they lose under voltage, their
//! resistance and the coil that their bodies are, the copper between all parts as coils over the
//! planes of ground ([`ecad_copper::Loops`]), its beads, filter coils and cables, and its regulator,
//! which only follows slow changes. Areas of copper over ground are capacitors, too, and ring at high
//! frequencies. That is solved for each of many frequencies.
//!
//! Capacitance inside of chips isn't known. It takes over at high frequencies, so what boards can do
//! ends at [`ABOVE`].

use crate::capacitor::{Make, POLYMER, make, polymer, size_of, sold, told};
use crate::cure::{CLOSE, Cure, Missed, Try, Wants, cure, missed, spare};
use crate::element::{Does, Element, End};
use crate::known;
use crate::view::View;
use crate::web::{Brings, Cause, Link, Web};
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_copper::memory::Digest;
use ecad_copper::{Grounds, Loops, Picture};
use ecad_geom::MM;
use ecad_roles::{Kind, NetKind, PadRef};
use ecad_signal::current::{Barrel, loop_over_plane};
use ecad_sim::Complex;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::f64::consts::TAU;
use std::sync::Arc;

/// From where to where is looked, in hertz, and how closely.
const FROM: f64 = 1e4;
const TO: f64 = 1e9;
/// What regulators do faster than this isn't looked at.
const FASTEST: f64 = 1e8;
const PER_DECADE: f64 = 24.0;
/// Above this, chips live from what is inside of them and of their packages.
pub const ABOVE: f64 = 3e7;
/// The part of its most that a chip takes in one step.
const STEP: f64 = 0.5;
/// How often regulators switch if it isn't known.
pub(crate) const SWITCHES: f64 = 5e5;
/// How fast they switch from on to off, in seconds.
pub(crate) const EDGE: f64 = 1e-8;
/// How far the first plate of a ceramic capacitor is above the board, in millimetres.
const LIFTED: f64 = 0.15;
/// Ripple is told without the spikes of each switching, which are much faster than this, in hertz.
const SEEN: f64 = 1e7;
/// What modules have inside: the capacitors that are left under voltage, and their coil.
pub(crate) const INSIDE: (f64, f64) = (5e-6, 1.5e-9);
/// So many cells all copper areas of a supply are split into, at most.
const CELLS: usize = 160;
/// So many capacitors and chips are looked at for what could be better.
const LOOKED_AT: usize = 16;
/// Capacitors that are offered as new ones, by their size.
const NEW: [(&str, std::ops::RangeInclusive<f64>); 4] = [
    ("0402", 0.9e-7..=1.1e-6),
    ("0603", 2e-6..=1.1e-5),
    ("0805", 2e-5..=2.3e-5),
    ("1206", 4.6e-5..=4.8e-5),
];
/// From this part of the limit on, it is told what makes an impedance.
const TELLS: f64 = 0.5;
/// Points in one turn of what a regulator does.
const TURN: usize = 512;

/// What a chip has of one of its supplies.
#[derive(Clone, PartialEq, Debug)]
pub struct Quiet {
    pub part: u32,
    pub net: NetId,
    /// How much its current changes at once, in amperes.
    pub step: f64,
    /// Whether nobody told that.
    pub is_guess: bool,
    /// The impedance of the supply at its pins, in ohms, for each of [`Noise::hertz`]. It is that for
    /// a current that goes up and down some times in a row, as sharp peaks take many turns to build up.
    pub ohms: Vec<f32>,
    /// The same for a current that goes up and down for ever, as instruments measure it.
    pub measured: Vec<Complex>,
    /// Where it is highest, from the first frequency that counts up to [`ABOVE`].
    pub worst: (f64, f64),
    /// The most that it should be, in ohms, from `first` hertz on.
    pub wanted: f64,
    pub first: f64,
    /// What makes it so high there, the most first. All shares together are 1. Empty where it is far
    /// below what is wanted.
    pub causes: Vec<(Cause, f64)>,
    /// Another chip on the same supply whose steps shake this one the most, and by how many volts.
    pub neighbour: Option<(u32, f64)>,
}

impl Quiet {
    /// The most that steps of the chip make of noise, in volts.
    pub fn volts(&self) -> f64 {
        self.step * self.worst.1
    }

    /// Whether the impedance is higher than it should be.
    pub fn is_over(&self) -> bool {
        self.worst.1 > CLOSE * self.wanted
    }

    /// Where it is too high, from and to a frequency of `hertz`.
    pub fn over(&self, hertz: &[f64]) -> Vec<[f64; 2]> {
        let mut out: Vec<[f64; 2]> = Vec::new();
        let mut was_over = false;
        let counts = |f: f64| f >= 0.999 * self.first && f <= 1.001 * ABOVE;
        for (&f, &ohms) in hertz.iter().zip(&self.ohms).filter(|h| counts(*h.0)) {
            let is_over = f64::from(ohms) > CLOSE * self.wanted;
            match out.last_mut().filter(|_| was_over && is_over) {
                Some(last) => last[1] = f,
                None if is_over => out.push([f, f]),
                None => {}
            }
            was_over = is_over;
        }
        out
    }
}

/// What a switching regulator leaves on a supply.
#[derive(Clone, PartialEq, Debug)]
pub struct Ripple {
    pub part: u32,
    /// Whether it takes its power from this supply, rather than bringing it.
    pub is_input: bool,
    pub hertz: f64,
    pub is_guess: bool,
    /// How much its current goes up and down.
    pub amps: f64,
    /// How much the voltage goes up and down at its largest capacitor.
    pub volts: f64,
    /// The voltage there over one turn, around its middle.
    pub wave: Vec<f32>,
    /// The chip that sees the most of it.
    pub at: Option<(u32, f64)>,
}

/// A capacitor between a supply and ground, as it is on this board.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Held {
    pub part: u32,
    pub net: NetId,
    /// By its value, and what is left of it under voltage.
    pub told: f64,
    pub farads: f64,
    pub ohms: f64,
    /// Of its body and the way to it, in henries.
    pub henries: f64,
    /// The current that regulators send through it all the time, in amperes as an instrument for heat
    /// would show it. Only told for those that age by it.
    pub ripple: f64,
}

impl Held {
    /// Where it holds its supply best. Above that it is a coil.
    pub fn hertz(&self) -> f64 {
        1.0 / (TAU * (self.henries * self.farads).sqrt())
    }
}

/// One supply, with all that hangs on it through beads and coils.
#[derive(Clone, PartialEq, Debug)]
pub struct Hum {
    pub net: NetId,
    pub volts: f64,
    /// Those with the most noise of their own first.
    pub chips: Vec<Quiet>,
    pub ripples: Vec<Ripple>,
    pub capacitors: Vec<Held>,
    /// What to do so that no chip has more impedance than it should. None if all is well, or if
    /// capacitors don't help.
    pub cure: Option<Cure>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Noise {
    pub hertz: Vec<f64>,
    pub supplies: Vec<Hum>,
    /// Whether the board has a plane of ground. Without one the way back is only a guess.
    pub has_plane: bool,
}

/// A supply as it was solved.
struct Solved {
    web: Web,
    /// The frequencies that count.
    below: Vec<f64>,
    wants: Vec<Wants>,
}

/// A current that a regulator sends into a place.
struct Pulse {
    place: usize,
    ripple: Ripple,
    /// The current over one turn.
    shape: Vec<f64>,
}

/// A current that rises for `duty` of a turn and falls for the rest, around zero.
fn triangle(amps: f64, duty: f64) -> Vec<f64> {
    let at = |i: usize| {
        let t = i as f64 / TURN as f64;
        let part = if t < duty { t / duty } else { (1.0 - t) / (1.0 - duty) };
        amps * (part - 0.5)
    };
    (0..TURN).map(at).collect()
}

/// A current that flows for `duty` of a turn, and rises by `more` while it does.
pub(crate) fn pulse(amps: f64, more: f64, duty: f64) -> Vec<f64> {
    let at = |i: usize| {
        let t = i as f64 / TURN as f64;
        if t < duty { amps + more * (t / duty - 0.5) } else { 0.0 }
    };
    (0..TURN).map(at).collect()
}

/// One of the waves that a shape is made of: the one that turns `k` times while the shape does once.
pub(crate) fn part_of(shape: &[f64], k: usize, hertz: f64) -> Complex {
    let mut own = Complex::default();
    for (i, amps) in shape.iter().enumerate() {
        let (sin, cos) = (TAU * ((k * i) % TURN) as f64 / TURN as f64).sin_cos();
        own += Complex::new(amps * cos, -amps * sin);
    }
    // Steps take their time.
    let edge = TAU / 2.0 * k as f64 * hertz * EDGE;
    let soft = if edge > 1e-6 { edge.sin() / edge } else { 1.0 };
    own * (2.0 * soft / TURN as f64).into()
}

/// The number of waves of a shape that count.
fn last_of(hertz: f64) -> usize {
    ((FASTEST / hertz) as usize).min(TURN / 4)
}

/// The current through `link` that warms it, squared, from a current with a shape somewhere on its supply. `ohms`
/// makes that a voltage at the link, at each frequency of a grid.
fn squared(shape: &[f64], hertz: f64, grid: &[f64], ohms: &[Complex], link: Link) -> f64 {
    let one = |k: usize| {
        let own = k as f64 * hertz;
        let volts = part_of(shape, k, hertz) * between(grid, ohms, own);
        (volts * link.gives(Complex::new(0.0, TAU * own))).magnitude().powi(2) / 2.0
    };
    (1..=last_of(hertz)).map(one).sum()
}

/// A voltage over one turn, from a current with a shape through `ohms` at each frequency
/// of a grid.
fn wave(shape: &[f64], hertz: f64, grid: &[f64], ohms: &[Complex]) -> Vec<f64> {
    let mut volts = vec![0.0; TURN];
    for k in 1..=last_of(hertz) {
        let turns = |i: usize| TAU * ((k * i) % TURN) as f64 / TURN as f64;
        let own = part_of(shape, k, hertz) * between(grid, ohms, k as f64 * hertz);
        let slower = Complex::new(1.0, k as f64 * hertz / SEEN);
        let made = own / (slower * slower);
        for (i, v) in volts.iter_mut().enumerate() {
            let (sin, cos) = turns(i).sin_cos();
            *v += made.re * cos - made.im * sin;
        }
    }
    volts
}

/// How far it goes up and down.
fn swing(volts: &[f64]) -> f64 {
    let most = volts.iter().copied().fold(f64::MIN, f64::max);
    most - volts.iter().copied().fold(f64::MAX, f64::min)
}

/// A value between those of a grid.
pub(crate) fn between(grid: &[f64], values: &[Complex], hertz: f64) -> Complex {
    let next = grid.partition_point(|&g| g < hertz).clamp(1, grid.len() - 1);
    let part = (hertz / grid[next - 1]).ln() / (grid[next] / grid[next - 1]).ln();
    let part = part.clamp(0.0, 1.0);
    values[next - 1] * (1.0 - part).into() + values[next] * part.into()
}

impl Bench<'_> {
    /// How quiet all supplies are. `most` is [`crate::Work::Most`].
    pub fn noise(&self, most: &State) -> Noise {
        self.noise_and(most, |_, _| ()).0
    }

    /// For each supply, the capacitors that could be left out with all chips still getting what they
    /// want. That tells about noise only: data sheets may ask for them all the same.
    pub fn spare(&self, most: &State) -> (Noise, Vec<(NetId, Vec<u32>)>) {
        let (noise, spare) = self.noise_and(most, |hum, solved: &Solved| {
            let kept = self.kept(hum);
            let own: Vec<(u32, usize)> = hum
                .capacitors
                .iter()
                .filter(|c| !kept.contains(&c.part))
                .filter_map(|c| Some((c.part, solved.web.find(c.part, c.net)?)))
                .collect();
            spare(&solved.web, &solved.below, &solved.wants, &own)
        });
        (noise, spare.into_iter().filter(|s| !s.1.is_empty()).collect())
    }

    /// Capacitors without which a chip has a noisier supply than it should.
    pub(crate) fn missed(&self, most: &State) -> Vec<Missed> {
        let (_, all) = self.noise_and(most, |hum, solved: &Solved| {
            let own: Vec<(u32, usize)> =
                hum.capacitors.iter().filter_map(|c| Some((c.part, solved.web.find(c.part, c.net)?))).collect();
            missed(&solved.web, &solved.below, &solved.wants, &own)
        });
        all.into_iter().flat_map(|a| a.1).collect()
    }

    /// Capacitors that nobody should leave out, whatever the calculation says: the one nearest to each
    /// chip and to each regulator, and the largest, by which regulators keep still.
    fn kept(&self, hum: &Hum) -> HashSet<u32> {
        let view = self.view();
        let mut out = HashSet::new();
        let largest = hum.capacitors.iter().max_by(|a, b| a.told.total_cmp(&b.told));
        out.extend(largest.map(|c| c.part));
        let own = self.elements.iter().filter(|e| {
            matches!(e.does, Does::Linear { .. } | Does::Switching { .. } | Does::Load { .. })
        });
        for e in own.filter(|e| (e.part as usize) < self.board.footprints.len()) {
            for net in e.ends.iter().filter_map(|end| end.net(&view)) {
                let pads: Vec<_> = view.pads(e.part).filter(|&r| view.net(r) == net).collect();
                let far = |c: &&Held| {
                    let at = view.footprint(c.part).transform.translate;
                    let one = |r: &PadRef| {
                        let p = view.footprint(r.part).pads[r.pad as usize].position;
                        (f64::from(p.x) - f64::from(at.x)).hypot(f64::from(p.y) - f64::from(at.y))
                    };
                    pads.iter().map(one).fold(f64::MAX, f64::min)
                };
                let near = hum.capacitors.iter().filter(|c| c.net == net);
                out.extend(near.min_by(|a, b| far(a).total_cmp(&far(b))).map(|c| c.part));
            }
        }
        out
    }

    fn noise_and<T: Send>(
        &self,
        most: &State,
        and: impl Fn(&Hum, &Solved) -> T + Sync,
    ) -> (Noise, Vec<(NetId, T)>) {
        let count = ((TO / FROM).log10() * PER_DECADE).round() as usize;
        let hertz: Vec<f64> =
            (0..=count).map(|i| FROM * 10_f64.powf(i as f64 / PER_DECADE)).collect();
        let view = self.view();
        let most = &most.rounded();
        let picture = Picture::with(self.board, self.memory.clone());
        let nets = (0..self.board.nets.len() as u32).map(NetId);
        let ground: Vec<NetId> = nets.filter(|&n| view.roles.kind(n) == NetKind::Ground).collect();
        let grounds = picture.grounds(&ground);
        let supplies: Vec<(NetId, f64)> =
            self.supplies(most).iter().map(|s| (s.net, s.volts)).collect();
        let (supplies, more) = supplies
            .into_par_iter()
            .filter(|s| s.1.abs() > 0.3)
            .filter_map(|(net, volts)| {
                let (hum, solved) = self.hum(&picture, &grounds, most, net, volts, &hertz)?;
                let more = (net, and(&hum, &solved));
                Some((hum, more))
            })
            .unzip();
        (Noise { hertz, supplies, has_plane: grounds.has_plane() }, more)
    }

    fn hum(
        &self,
        picture: &Picture,
        grounds: &Grounds,
        most: &State,
        net: NetId,
        volts: f64,
        hertz: &[f64],
    ) -> Option<(Hum, Solved)> {
        let view = self.view();
        let rail = self.rails.of(net);
        // Where a regulator switches its coil, nothing is quiet.
        let coils: HashSet<NetId> = self.elements.iter().filter_map(|e| self.switched(e)).collect();
        let own =
            |end: End| end.net(&view).filter(|n| self.rails.of(*n) == rail && !coils.contains(n));
        let is_low =
            |end: End| end.net(&view).is_none_or(|n| view.roles.kind(n) == NetKind::Ground);

        let mut web = Web::default();
        let mut loads: Vec<(usize, f64)> = Vec::new();
        let mut pulses: Vec<Pulse> = Vec::new();
        let mut largest: Option<(f64, usize)> = None;
        let mut capacitors: Vec<(Held, usize)> = Vec::new();
        // Those that ripple wears out, by their number.
        let mut ages: Vec<(usize, Link)> = Vec::new();
        for (i, e) in self.elements.iter().enumerate() {
            match e.does {
                Does::Capacitor { farads } => {
                    let (a, b) = (own(e.ends[0]), own(e.ends[1]));
                    let (make, ohms, henries) = self.made_as(grounds, e, farads);
                    let link = |volts: f64| Link::Series {
                        ohms,
                        henries,
                        farads: farads * make.left(volts.abs()),
                    };
                    match (a, b) {
                        (Some(a), Some(b)) if a != b => {
                            let (a, b) = (web.place(e.part, a), web.place(e.part, b));
                            web.links.push((a, Some(b), link(0.0)));
                        }
                        (Some(net), None) | (None, Some(net)) => {
                            let other = if a.is_some() { e.ends[1] } else { e.ends[0] };
                            if !is_low(other) {
                                continue;
                            }
                            let place = web.place(e.part, net);
                            web.links.push((place, None, link(volts)));
                            let left = farads * make.left(volts.abs());
                            let held =
                                Held { part: e.part, net, told: farads, farads: left, ohms, henries, ripple: 0.0 };
                            if matches!(make, Make::Aluminium | Make::Polymer) {
                                ages.push((capacitors.len(), link(volts)));
                            }
                            capacitors.push((held, place));
                            if largest.is_none_or(|l| farads > l.0) {
                                largest = Some((farads, place));
                            }
                        }
                        _ => {}
                    }
                }
                Does::Resistor { .. }
                | Does::Coil { .. }
                | Does::Switch { .. }
                | Does::Diode(_)
                | Does::Bipolar { .. }
                | Does::Field { .. } => {
                    let last = e.ends.len() - 1;
                    let amps = most.amps[i][0].abs();
                    let (link, is_way) = self.way_through(e, amps);
                    match (own(e.ends[0]), own(e.ends[last])) {
                        (Some(a), Some(b)) if a != b && is_way => {
                            let (a, b) = (web.place(e.part, a), web.place(e.part, b));
                            web.links.push((a, Some(b), link));
                        }
                        // From another supply, which is taken as quiet.
                        (Some(net), None) | (None, Some(net)) => {
                            let volts = [0, last].map(|k| self.volts_of(most, e.ends[k]).abs());
                            let from = volts[0].max(volts[1]);
                            if is_way && from > self.volts_of(most, End::Net(net)).abs() + 1e-6 {
                                let place = web.place(e.part, net);
                                web.links.push((place, None, link));
                            }
                        }
                        _ => {}
                    }
                }
                Does::Load { most, .. } => {
                    let Some(net) = own(e.ends[0]) else { continue };
                    let place = if e.part == crate::input::NOBODY {
                        continue;
                    } else {
                        web.place(e.part, net)
                    };
                    if let Some(load) = loads.iter_mut().find(|l| l.0 == place) {
                        load.1 += most;
                        continue;
                    }
                    loads.push((place, most));
                    if known::is_module(&view.names(e.part)) || view.ready(e.part).is_some() {
                        let (farads, henries) = INSIDE;
                        web.links.push((
                            place,
                            None,
                            Link::Series { ohms: 0.005, henries, farads },
                        ));
                    }
                }
                Does::Source { ohms, .. } => {
                    let Some(net) = own(e.ends[0]) else { continue };
                    let Some(part) = self.inputs.iter().find(|input| input.element == i) else {
                        continue;
                    };
                    let Some(part) = part.part else { continue };
                    let place = web.place(part, net);
                    let (ohms, henries) = self.cable_of(i, ohms);
                    web.links.push((place, None, Link::Series { ohms, henries, farads: 0.0 }));
                }
                Does::Linear { .. } | Does::Switching { .. } => {
                    if let Some(net) = own(e.ends[3]) {
                        // The current comes out of its coil, if it has one.
                        let coil = self.coil_of(e).map_or(e.part, |c| c.0);
                        let place = web.place(coil, net);
                        let (gain, growth, speed) = self.follows(e, most.amps[i][1]);
                        web.links.push((place, None, Link::Regulator { gain, growth, speed }));
                        pulses.extend(
                            self.ripple(i, e, most, false).map(|(ripple, shape)| Pulse {
                                place,
                                ripple,
                                shape,
                            }),
                        );
                    }
                    if let Some(net) = own(e.ends[0]) {
                        pulses.extend(self.ripple(i, e, most, true).map(|(ripple, shape)| Pulse {
                            place: web.place(e.part, net),
                            ripple,
                            shape,
                        }));
                    }
                }
                _ => {}
            }
        }
        if loads.is_empty() && pulses.is_empty() {
            return None;
        }

        let coppers = self.coppers(picture, grounds, &web);
        for (_, own, loops) in &coppers {
            // The way to each of them, with everything else on the net held still.
            for (i, place) in own.iter().enumerate() {
                let growth = loops.growth[i * loops.count + i];
                for (held, _) in capacitors.iter_mut().filter(|c| c.1 == *place && growth > 0.0) {
                    held.henries += 1.0 / growth;
                }
            }
        }
        coppers.into_iter().for_each(|(net, own, loops)| web.lay(net, own, loops));
        web.prepare();

        // Boards that aren't finished have chips that nothing reaches.
        let brings = web.brings();
        loads.retain(|l| brings[l.0] != Brings::Nothing);
        pulses.retain(|p| brings[p.place] != Brings::Nothing);
        let largest = largest.filter(|l| brings[l.1] != Brings::Nothing);
        if loads.is_empty() && pulses.is_empty() {
            return None;
        }

        // Everywhere it is asked for the voltage at all chips and at the largest capacitor.
        let mut from: Vec<usize> = loads.iter().map(|l| l.0).collect();
        from.extend(pulses.iter().map(|p| p.place));
        let mut at: Vec<usize> = loads.iter().map(|l| l.0).collect();
        at.extend(largest.map(|l| l.1));
        let first_aging = at.len();
        if pulses.is_empty() {
            ages.clear();
        }
        at.extend(ages.iter().map(|a| capacitors[a.0].1));
        let below: Vec<f64> = hertz.iter().copied().filter(|&f| f <= ABOVE).collect();
        let web_key = web.key();
        let key = Digest::new("solved").key(web_key).all(&from).all(&at).all(&(loads.len(), first_aging)).done();
        let both = self.memory.or(key, || {
            let of = |fades: bool, from: &[usize], at: &[usize]| -> Vec<Vec<Vec<Complex>>> {
                hertz.par_iter().map(|&f| web.solve(f, fades, from, at)).collect()
            };
            rayon::join(|| of(false, &from, &at), || of(true, &from[..loads.len()], &at[..first_aging]))
        });
        let (solved, fading) = &*both;
        let mut wants: Vec<Wants> = Vec::new();
        let mut chips: Vec<Quiet> = Vec::new();
        for (i, &(place, most)) in loads.iter().enumerate() {
            let (part, net) = web.places[place];
            let own: Vec<f64> = fading.iter().map(|s| s[i][i].magnitude()).collect();
            // Where it isn't known what fills the capacitors, slow currents tell nothing.
            let is_steady = brings[place] == Brings::Steady;
            let falls = own.windows(2).take_while(|w| w[1] <= w[0]).count();
            let first = if is_steady { 0 } else { falls };
            let counts = below.iter().copied().zip(own.iter().copied()).skip(first);
            let worst = counts.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0.0, 0.0));
            let step = self.step_of(part).unwrap_or(1.0) * STEP * most.abs();
            let ohms = self.allowed * volts.abs() / step.max(1e-9);
            wants.push(Wants { place, part, net, ohms, first });
            // The impedance from one to the other tells how much of its steps gets here.
            let others = loads.iter().enumerate().filter(|(j, _)| *j != i);
            let others = others.map(|(j, &(from, amps))| {
                let part = web.places[from].0;
                let own = fading[..below.len()].iter().skip(first).map(|s| s[j][i].magnitude());
                let step = self.step_of(part).unwrap_or(1.0) * STEP * amps.abs();
                (part, step * own.fold(0.0, f64::max))
            });
            chips.push(Quiet {
                part,
                net,
                step,
                is_guess: self.steps.iter().all(|s| s.0 != part),
                ohms: own.iter().map(|z| *z as f32).collect(),
                measured: solved.iter().map(|s| s[i][i]).collect(),
                worst,
                wanted: ohms,
                first: below.get(first).copied().unwrap_or(ABOVE),
                causes: Vec::new(),
                neighbour: others.max_by(|a, b| a.1.total_cmp(&b.1)),
            });
        }
        // Causes are only asked for where somebody will read them. Many chips have their worst at the
        // same frequency.
        let mut asked: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        for (i, chip) in chips.iter().enumerate() {
            if chip.worst.1 > TELLS * chip.wanted {
                asked.entry(chip.worst.0 as u64).or_default().push(i);
            }
        }
        for own in asked.values() {
            let places: Vec<usize> = own.iter().map(|&i| wants[i].place).collect();
            let hertz = chips[own[0]].worst.0;
            let key = Digest::new("causes").key(web_key).number(hertz).all(&places).done();
            let causes = self.memory.or(key, || web.causes(hertz, &places));
            own.iter().zip(&*causes).for_each(|(&i, causes)| chips[i].causes.clone_from(causes));
        }
        let cure = if chips.iter().any(Quiet::is_over) {
            let tries = self.tries(&web, grounds, volts, &wants, &chips, &capacitors);
            let key = Digest::new("cure").key(web_key).shown(&wants).shown(&tries).done();
            (*self.memory.or(key, || cure(&web, &below, &wants, &tries))).clone()
        } else {
            None
        };
        for (j, &(held, link)) in ages.iter().enumerate() {
            let of = |(k, p): (usize, &Pulse)| {
                let ohms: Vec<Complex> =
                    solved.iter().map(|s| s[loads.len() + k][first_aging + j]).collect();
                squared(&p.shape, p.ripple.hertz, hertz, &ohms, link)
            };
            capacitors[held].0.ripple = pulses.iter().enumerate().map(of).sum::<f64>().sqrt();
        }
        chips.sort_by(|a, b| b.volts().total_cmp(&a.volts()));
        let ripples = pulses.into_iter().enumerate().map(|(k, p)| {
            let of = |j: usize| {
                let ohms: Vec<Complex> = solved.iter().map(|s| s[loads.len() + k][j]).collect();
                wave(&p.shape, p.ripple.hertz, hertz, &ohms)
            };
            let seen = loads.iter().enumerate().map(|(j, l)| (web.places[l.0].0, of(j)));
            let seen = seen.map(|(part, wave)| (part, swing(&wave), wave));
            let seen = seen.max_by(|a, b| a.1.total_cmp(&b.1));
            let at = seen.as_ref().map(|s| (s.0, s.1));
            let wave = match largest {
                Some(_) => of(loads.len()),
                None => seen.map_or(Vec::new(), |s| s.2),
            };
            let volts = if wave.is_empty() { 0.0 } else { swing(&wave) };
            let wave = wave.into_iter().map(|v| v as f32).collect();
            Ripple { volts, wave, at, ..p.ripple }
        });
        let ripples = ripples.collect();
        let capacitors = capacitors.into_iter().map(|c| c.0).collect();
        let hum = Hum { net, volts, chips, ripples, capacitors, cure };
        Some((hum, Solved { web, below, wants }))
    }

    /// How a capacitor is made, its resistance, and the coil that it is, in henries.
    pub(crate) fn made_as(&self, grounds: &Grounds, e: &Element, farads: f64) -> (Make, f64, f64) {
        let view = self.view();
        let make = make(&view, e.part, farads);
        let (ohms, henries) = told(&view, e.part);
        let ohms = ohms.unwrap_or_else(|| make.ohms(farads));
        (make, ohms, henries.unwrap_or_else(|| self.body(grounds, e) * 1e-9))
    }

    /// What a part in a supply is for fast currents, and whether anything gets through it. `amps` flow
    /// through it now.
    pub(crate) fn way_through(&self, e: &Element, amps: f64) -> (Link, bool) {
        let view = self.view();
        let series = |ohms, henries| Link::Series { ohms, henries, farads: 0.0 };
        let link = match e.does {
            Does::Coil { henries, ohms } => series(ohms, henries),
            Does::Resistor { ohms } if view.part_kind(e.part) == Kind::Ferrite => {
                Link::Bead { ohms, most: bead(&view, e.part) }
            }
            Does::Resistor { ohms } | Does::Switch { ohms } | Does::Field { ohms, .. } => series(ohms, 1e-9),
            // Those that hardly conduct aren't a way.
            _ => series(0.05 + 0.04 / amps.max(1e-9), 1e-9),
        };
        (link, matches!(e.does, Does::Resistor { .. } | Does::Coil { .. }) || amps > 1e-6)
    }

    /// The copper of all nets of a supply between its places.
    pub(crate) fn coppers(
        &self,
        picture: &Picture,
        grounds: &Grounds,
        web: &Web,
    ) -> Vec<(NetId, Vec<usize>, Arc<Loops>)> {
        let view = self.view();
        // The copper of each net between its places. The more area one has, the more cells it gets.
        let mut nets: Vec<NetId> = web.places.iter().map(|p| p.1).collect();
        nets.sort_unstable();
        nets.dedup();
        let areas = |net: NetId| {
            let own = self.board.zones.iter().filter(|z| z.net == net && z.keepout.is_none());
            let boxes = own.flat_map(|z| &z.fills).map(|f| f.outline.signed_area().abs());
            boxes.sum::<f64>().max(1.0)
        };
        let whole: f64 = nets.iter().map(|&n| areas(n)).sum();
        let cells = |net: NetId| ((areas(net) / whole * CELLS as f64) as usize).max(4);
        let coppers = nets.into_par_iter().filter_map(|net| {
            let own: Vec<usize> =
                (0..web.places.len()).filter(|&i| web.places[i].1 == net).collect();
            let pads = |&i: &usize| {
                let part = web.places[i].0;
                let on = view.pads(part).filter(|&r| view.net(r) == net).collect();
                let low = view.pads(part).filter(|&r| view.kind(r) == NetKind::Ground).collect();
                (on, low)
            };
            let places: Vec<(Vec<PadRef>, Vec<PadRef>)> = own.iter().map(pads).collect();
            let loops = picture.loops_and_plates(grounds, net, &places, cells(net))?;
            Some((net, own, loops))
        });
        coppers.collect()
    }

    /// How many times the guessed step of a chip the one that was told is.
    fn step_of(&self, part: u32) -> Option<f64> {
        let told = self.steps.iter().find(|s| s.0 == part)?.1;
        let own = self.elements.iter().filter(|e| e.part == part).filter_map(|e| match e.does {
            Does::Load { most, .. } => Some(STEP * most.abs()),
            _ => None,
        });
        Some(told / own.sum::<f64>().max(1e-9))
    }

    /// What could be done about a supply on which chips have too high an impedance.
    fn tries(
        &self,
        web: &Web,
        grounds: &Grounds,
        volts: f64,
        wants: &[Wants],
        chips: &[Quiet],
        capacitors: &[(Held, usize)],
    ) -> Vec<Try> {
        let view = self.view();
        let over: Vec<(&Wants, &Quiet)> =
            wants.iter().zip(chips).filter(|c| c.1.is_over()).collect();
        // Those that have to do with where it is too high.
        let weight = |part: u32| {
            let of = |c: &Quiet| {
                let own = c.causes.iter().filter(|s| s.0.part() == Some(part));
                own.map(|s| s.1.abs()).sum::<f64>()
            };
            over.iter().map(|c| of(c.1)).fold(0.0, f64::max)
        };
        let mut near: Vec<(f64, &(Held, usize))> =
            capacitors.iter().map(|c| (weight(c.0.part), c)).collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out = Vec::new();
        for (_, (held, place)) in near.into_iter().take(LOOKED_AT) {
            let is_ceramic = matches!(make(&view, held.part, held.told), Make::Ceramic { .. })
                || held.told < 1e-6;
            let old = web.links.iter().find(|l| l.0 == *place && l.1.is_none());
            let (Some(size), Some(old)) = (size_of(&view, held.part).filter(|_| is_ceramic), old) else {
                continue;
            };
            let all = sold(size, volts);
            out.extend(all.iter().filter_map(|s| Try::value(*place, held.part, old.2, s, volts)));
        }
        let mut worst: Vec<&(&Wants, &Quiet)> = over.iter().collect();
        let share = |c: &Quiet| c.worst.1 / c.wanted;
        worst.sort_by(|a, b| share(b.1).total_cmp(&share(a.1)));
        for (chip, _) in worst.into_iter().take(LOOKED_AT) {
            let f = view.footprint(chip.part);
            let height = grounds.height(f.side, f.transform.translate);
            for (size, farads) in NEW {
                let own = sold(size, volts).into_iter().filter(|s| farads.contains(&s.farads));
                out.extend(own.map(|s| Try::beside(chip, &s, mounted(size, height), volts)));
            }
            // Their resistance calms what rings.
            let own = polymer(volts).map(|s| Try::beside(chip, &s, mounted(s.size, height), volts));
            out.extend(own);
        }
        out
    }

    /// The coil of a switching regulator, and how much it is.
    pub(crate) fn coil_of(&self, e: &Element) -> Option<(u32, f64)> {
        let view = self.view();
        let Does::Switching { is_up, .. } = e.does else { return None };
        let (a, b) = (e.ends[1].net(&view)?, e.ends[3].net(&view)?);
        let input = e.ends[0].net(&view);
        let is_own = |n: NetId| view.pads(e.part).any(|r| view.net(r) == n);
        self.elements.iter().find_map(|c| {
            let Does::Coil { henries, .. } = c.does else { return None };
            let ends = [c.ends[0].net(&view)?, c.ends[1].net(&view)?];
            let is_between = a != b && ends.contains(&a) && ends.contains(&b);
            // One that steps up has it at its input.
            let is_before = |[one, other]: [NetId; 2]| {
                input.is_some_and(|i| self.rails.of(i) == self.rails.of(one)) && is_own(other)
            };
            let is_it = is_between || is_up && (is_before(ends) || is_before([ends[1], ends[0]]));
            is_it.then_some((c.part, henries))
        })
    }

    /// The net between a regulator and its coil.
    pub(crate) fn switched(&self, e: &Element) -> Option<NetId> {
        let (coil, _) = self.coil_of(e)?;
        let view = self.view();
        let ends = [e.ends[0].net(&view), e.ends[3].net(&view)];
        let nets = view.pads(coil).map(|r| view.net(r));
        let mut own = nets.filter(|n| view.pads(e.part).any(|r| view.net(r) == *n));
        own.find(|n| !ends.contains(&Some(*n)))
    }

    /// How much the current of a switching regulator goes up and down where it comes out or goes in,
    /// and its shape. None if its coil isn't known.
    pub(crate) fn ripple(
        &self,
        i: usize,
        e: &Element,
        most: &State,
        is_input: bool,
    ) -> Option<(Ripple, Vec<f64>)> {
        let (_, henries) = self.coil_of(e)?;
        let view = self.view();
        let told = view.switches(e.part);
        let hertz = told.unwrap_or(SWITCHES);
        let [takes, makes] = [0, 3].map(|k| self.volts_of(most, e.ends[k]).abs());
        if takes < 0.5 || makes < 0.3 {
            return None;
        }
        // Switches and coils lose some of the voltage.
        let amps = most.amps[i][1].abs();
        let is_up = makes > takes;
        let (duty, over) = if is_up {
            let duty = (1.0 - 0.95 * takes / makes).clamp(0.05, 0.95);
            (duty, takes * duty)
        } else {
            let duty = (makes / (0.95 * takes)).min(0.98);
            (duty, makes * (1.0 - duty))
        };
        let more = over / (henries * hertz);
        // The side with the coil sees a triangle, the other one all of the current, on and off.
        let is_smooth = is_up == is_input;
        let shape = match (is_smooth, is_up) {
            (true, _) => triangle(more, duty),
            (false, false) => pulse(amps, more, duty),
            (false, true) => pulse(amps / (1.0 - duty), more, 1.0 - duty),
        };
        let swings = if is_smooth { more } else { shape.iter().copied().fold(0.0, f64::max) };
        let ripple = Ripple {
            part: e.part,
            is_input,
            hertz,
            is_guess: told.is_none(),
            amps: swings,
            volts: 0.0,
            wave: Vec::new(),
            at: None,
        };
        Some((ripple, shape))
    }

    /// The coil that the body of a capacitor is, over the plane below it, in nanohenries.
    pub(crate) fn body(&self, grounds: &Grounds, e: &Element) -> f64 {
        let (End::Pad(a), End::Pad(b)) = (e.ends[0], e.ends[1]) else { return 1.0 };
        let f = self.view().footprint(e.part);
        let (Some(a), Some(b)) = (f.pads.get(a.pad as usize), f.pads.get(b.pad as usize)) else {
            return 1.0;
        };
        let mm = |n: f64| n / f64::from(MM);
        let length = mm((f64::from(a.position.x) - f64::from(b.position.x))
            .hypot(f64::from(a.position.y) - f64::from(b.position.y)));
        let size = a.stack.on(f.side).size;
        // Pads of chips stand across the way from one to the other, or are about square.
        let width = mm(f64::from(size.x.max(size.y))).min(length).max(0.1);
        let height = grounds.height(f.side, f.transform.translate) + LIFTED;
        loop_over_plane(width, height) * length
    }
}

/// The coil of a capacitor that is put right beside a chip, with 1 mm of track and a via at each end,
/// in henries.
fn mounted(size: &str, height: f64) -> f64 {
    let (length, width) = match size {
        "0402" => (1.0, 0.5),
        "0603" => (1.6, 0.8),
        "0805" => (2.0, 1.25),
        POLYMER => (6.0, 2.4),
        _ => (3.2, 1.6),
    };
    let hole = Barrel { hole: 0.3, plating: 0.0, length: height };
    let body = loop_over_plane(width, height + LIFTED) * length;
    (body + 2.0 * loop_over_plane(0.5, height) + hole.loop_inductance(length + 1.0)) * 1e-9
}

/// Ohms of a bead at 100 MHz, by its value or its name.
pub(crate) fn bead(view: &View, part: u32) -> f64 {
    let value = view.footprint(part).value();
    let first = value.split(['@', ' ', '/', ',']).next().unwrap_or(value);
    let told = crate::stand::ohms(first).filter(|o| (5.0..5000.0).contains(o));
    let is_told = value.contains('@') || !first.contains(|c: char| c.is_ascii_alphabetic());
    let named = known::bead(&view.names(part));
    told.filter(|_| is_told).or(named).or(told).unwrap_or(300.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slow parts of a current pass a ripple unchanged, and its shape is kept.
    #[test]
    fn swing_through_a_resistor() {
        let grid: Vec<f64> = (0..=96).map(|i| 1e4 * 10_f64.powf(f64::from(i) / 24.0)).collect();
        let ohms = vec![Complex::from(0.1); grid.len()];
        let volts = swing(&wave(&triangle(2.0, 0.3), 2e4, &grid, &ohms));
        assert!((volts - 0.2).abs() < 0.004, "{volts}");
    }
}
