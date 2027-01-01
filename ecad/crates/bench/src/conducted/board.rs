//! The board as it is seen from its plug.

use ecad_say::{Said, say};
use super::sender::{Flow, Sender};
use super::{Beside, Conducted, Entry, FROM_STEADY, Ports, limits::TO};
use crate::element::{Does, Element, End};
use crate::input::Input;
use crate::known;
use crate::noise::{INSIDE, SWITCHES};
use crate::web::{Link, Web};
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_copper::{Grounds, Picture};
use ecad_geom::{MM, Pt};
use ecad_roles::NetKind;
use rayon::prelude::*;
use std::collections::{BTreeSet, HashSet};
use std::f64::consts::PI;

const PER_DECADE: f64 = 40.0;
/// What air does to an electric field, in farads per metre.
const AIR: f64 = 8.854e-12;
/// A supply is taken to fall so far when nobody says how far, and an empty cell to this many volts.
const FALLS: f64 = 0.9;
const EMPTY: f64 = 3.0;
/// What a converter turns into heat, where only its output is known.
const GIVES: f64 = 0.88;
/// How long the coil inside of a module is, in millimetres.
const INSIDE_LONG: f64 = 4.0;

impl Bench<'_> {
    /// What converters send back into each cable that feeds the board. `most` is [`crate::Work::Most`].
    pub fn conducted(&self, most: &State) -> Conducted {
        let view = self.view();
        let most = &most.rounded();
        let picture = Picture::with(self.board, self.memory.clone());
        let nets = (0..self.board.nets.len() as u32).map(NetId);
        let ground: Vec<NetId> = nets.filter(|&n| view.roles.kind(n) == NetKind::Ground).collect();
        let grounds = picture.grounds(&ground);
        let mut out = Conducted { has_plane: grounds.has_plane(), ..Conducted::default() };
        let mut done: HashSet<(u32, NetId)> = HashSet::new();
        for input in &self.inputs {
            let Some(part) = input.part else { continue };
            if !done.insert((part, input.net)) {
                continue;
            }
            if input.is_mains {
                out.left_out.push((part, say!("brings the mains. What goes back into them depends on the transformer and on the filter in front of it, which aren't calculated yet")));
                continue;
            }
            out.entries.extend(self.entry(&picture, &grounds, most, input, part, &mut out.left_out));
        }
        // Converters that no plug leads to. Those behind another regulator are no surprise.
        let told: HashSet<u32> = out.entries.iter().flat_map(|e| &e.senders).map(|s| s.part).chain(out.left_out.iter().map(|l| l.0)).collect();
        let is_maker = |e: &&Element| matches!(e.does, Does::Switching { .. } | Does::Linear { .. } | Does::Charger { .. });
        let made: HashSet<NetId> = (self.elements.iter().filter(is_maker))
            .flat_map(|e| e.ends.iter().skip(1).filter_map(|end| end.net(&view)))
            .filter(|n| view.roles.kind(*n) != NetKind::Ground)
            .collect();
        for (i, e) in self.elements.iter().enumerate() {
            let Does::Switching { .. } = e.does else { continue };
            let Some(net) = e.ends[0].net(&view).filter(|_| !told.contains(&e.part) && most.amps[i][0].abs() > 1e-4) else { continue };
            if self.reached(most, net).is_disjoint(&made) {
                let why = say!("switches, but no plug was found that its power comes in through, or a part in between isn't understood, such as \
                    a choke. So its noise isn't counted");
                out.left_out.push((e.part, why));
            }
        }
        out
    }

    /// The nets that a supply reaches without a regulator in between.
    pub(super) fn reached(&self, most: &State, from: NetId) -> HashSet<NetId> {
        let view = self.view();
        let coils: HashSet<NetId> = self.elements.iter().filter_map(|e| self.switched(e)).collect();
        let mut own = HashSet::from([from]);
        loop {
            let before = own.len();
            for (i, e) in self.elements.iter().enumerate() {
                let Some((a, b)) = self.sides(e) else { continue };
                if !self.way_through(e, most.amps[i][0].abs()).1 {
                    continue;
                }
                let is_free = |n: &NetId| view.roles.kind(*n) != NetKind::Ground && !coils.contains(n);
                let ends = [a, b].map(|end| end.net(&view).filter(is_free));
                if let [Some(a), Some(b)] = ends
                    && own.contains(&a) != own.contains(&b)
                {
                    own.extend([a, b]);
                }
            }
            if own.len() == before {
                return own;
            }
        }
    }

    /// The ends of something that lets power through as it is.
    pub(super) fn sides(&self, e: &Element) -> Option<(End, End)> {
        match e.does {
            // What only trickles isn't a way for power.
            Does::Resistor { ohms } if ohms > 200.0 => None,
            Does::Resistor { .. }
            | Does::Coil { .. }
            | Does::Switch { .. }
            | Does::Diode(_)
            | Does::Bipolar { .. }
            | Does::Field { .. } => Some((e.ends[0], *e.ends.last()?)),
            _ => None,
        }
    }

    fn entry(
        &self,
        picture: &Picture,
        grounds: &Grounds,
        most: &State,
        input: &Input,
        part: u32,
        left_out: &mut Vec<(u32, Said)>,
    ) -> Option<Entry> {
        let view = self.view();
        let nets = self.reached(most, input.net);
        let own = |end: End| end.net(&view).filter(|n| nets.contains(n));
        let is_low = |end: End| end.net(&view).is_none_or(|n| view.roles.kind(n) == NetKind::Ground);
        let mut web = Web::default();
        let on_plug = self.on_plug(input, part, &nets)?;
        let plug = web.place(part, on_plug);
        let mut senders: Vec<(Sender, usize)> = Vec::new();
        let mut silent: Vec<(u32, usize)> = Vec::new();
        let (mut watts, mut fastest) = (0.0, 0.0f64);
        for (i, e) in self.elements.iter().enumerate() {
            match e.does {
                Does::Capacitor { farads } => {
                    let (make, ohms, henries) = self.made_as(grounds, e, farads);
                    let link = |volts: f64| Link::Series { ohms, henries, farads: farads * make.left(volts.abs()) };
                    match (own(e.ends[0]), own(e.ends[1])) {
                        (Some(a), Some(b)) if a != b => {
                            let (a, b) = (web.place(e.part, a), web.place(e.part, b));
                            web.links.push((a, Some(b), link(0.0)));
                        }
                        (Some(net), None) if is_low(e.ends[1]) => {
                            let place = web.place(e.part, net);
                            web.links.push((place, None, link(most.volts[net.0 as usize])));
                        }
                        (None, Some(net)) if is_low(e.ends[0]) => {
                            let place = web.place(e.part, net);
                            web.links.push((place, None, link(most.volts[net.0 as usize])));
                        }
                        _ => {}
                    }
                }
                Does::Load { .. } if e.part != crate::input::NOBODY => {
                    let Some(net) = own(e.ends[0]) else { continue };
                    if known::is_module(&view.names(e.part)) || view.ready(e.part).is_some() {
                        let ((farads, henries), place) = (INSIDE, web.place(e.part, net));
                        web.links.push((place, None, Link::Series { ohms: 0.005, henries, farads }));
                    }
                }
                Does::Switching { .. } => {
                    let Some(net) = own(e.ends[0]) else { continue };
                    let [takes, makes] = [0, 3].map(|k| self.volts_of(most, e.ends[k]).abs());
                    let given = makes * most.amps[i][1].abs() / GIVES;
                    let own_watts = given.max(takes * most.amps[i][0].abs());
                    if takes < 0.5 || own_watts < 1e-4 {
                        continue;
                    }
                    let place = web.place(e.part, net);
                    watts += own_watts;
                    let told = view.switches(e.part);
                    fastest = fastest.max(told.unwrap_or(SWITCHES));
                    let Some(mut sender) = self.flows(i, e, most) else {
                        silent.push((e.part, place));
                        left_out.push((e.part, say!("switches, but makes hardly any voltage, so its noise isn't counted")));
                        continue;
                    };
                    sender.stray = self.stray(e, grounds.has_plane());
                    senders.push((sender, place));
                    if self.coil_of(e).is_none() {
                        let why = say!("has its coil inside, or the coil wasn't found, so a usual one was taken");
                        left_out.push((e.part, why));
                    }
                }
                _ => {
                    let Some((a, b)) = self.sides(e) else { continue };
                    let (link, is_way) = self.way_through(e, most.amps[i][0].abs());
                    if let (Some(a), Some(b), true) = (own(a), own(b), is_way)
                        && a != b
                    {
                        let (a, b) = (web.place(e.part, a), web.place(e.part, b));
                        web.links.push((a, Some(b), link));
                    }
                }
            }
        }
        if senders.is_empty() && silent.is_empty() {
            return None;
        }
        for (net, own, loops) in self.coppers(picture, grounds, &web) {
            web.lay(net, own, loops);
        }
        web.prepare();
        let all: Vec<(u32, usize)> = senders.iter().map(|(s, place)| (s.part, *place)).chain(silent).collect();
        let places: Vec<usize> = [plug].into_iter().chain(all.iter().map(|a| a.1)).collect();
        let mut ports = Ports::of(&web, &places);
        let front = self.in_front(most, on_plug, &nets);
        // A converter behind a filter that is on the board already passes its field on in front of the filter.
        let doors = all.iter().map(|&(_, place)| {
            let net = web.places[place].1;
            let ends = web.links.iter().filter_map(|l| Some([l.0, l.1?])).flatten();
            let own = ends.filter(|&end| net != on_plug && web.places[end].1 == net);
            own.collect::<BTreeSet<usize>>().into_iter().collect()
        });
        let doors: Vec<Vec<usize>> = doors.collect();
        if doors.iter().any(|d| !d.is_empty()) {
            let near = all.iter().map(|a| self.near(web.places[a.1], &front)).collect();
            ports.beside = Beside { hands: ports.handed(&web, plug, &doors), near };
        }
        // On a board whose tracks aren't laid yet, nothing leads from the plug to a converter.
        if let Some(i) = (0..all.len()).find(|&i| !ports.is_joined(i)) {
            let plug = view.part(part).reference.clone();
            left_out.push((all[i].0, say!("isn't joined to {plug} by copper yet. Lay the tracks first, then its noise can be worked out")));
            return None;
        }
        let senders: Vec<Sender> = senders.into_iter().map(|s| s.0).collect();
        let lowest = match (input.span, input.cells) {
            (Some((low, _)), _) => low,
            (None, cells @ 1..) => (EMPTY * f64::from(cells)).min(input.volts),
            _ => FALLS * input.volts,
        };
        let amps = most.amps[input.element].iter().fold(0.0f64, |m, a| m.max(a.abs()));
        let mut others = view.footprint(part).pads.iter().map(|p| p.net);
        let is_alone = others.all(|n| n == on_plug || n.0 == 0 || view.roles.kind(n) == NetKind::Ground);
        Some(Entry {
            net: on_plug,
            part,
            volts: input.volts,
            lowest,
            amps,
            watts,
            is_alone,
            senders,
            fastest,
            ports,
        })
    }

    /// The current that a converter draws, and what its coil sees.
    pub(super) fn flows(&self, i: usize, e: &Element, most: &State) -> Option<Sender> {
        let told = self.view().switches(e.part);
        let hertz = told.unwrap_or(SWITCHES);
        let [takes, makes] = [0, 3].map(|k| self.volts_of(most, e.ends[k]).abs());
        if takes < 0.5 || makes < 0.3 {
            return None;
        }
        let amps = most.amps[i][1].abs();
        // Inside of a module the current goes up and down by about a third of it.
        let usual = || takes.min(makes) * (1.0 - takes.min(makes) / takes.max(makes)).max(0.05) / (0.3 * amps.max(0.1) * hertz);
        let henries = self.coil_of(e).map_or_else(usual, |c| c.1);
        let (flow, jumps, duty) = if makes > takes {
            // The coil lies at the input, so the current there only ripples.
            let duty = (1.0 - 0.95 * takes / makes).clamp(0.05, 0.95);
            (Flow::Ramps { more: takes * duty / (henries * hertz), duty }, makes, 1.0 - duty)
        } else {
            let duty = (makes / (0.95 * takes)).min(0.98);
            (Flow::Steps { amps, more: makes * (1.0 - duty) / (henries * hertz), duty }, takes, duty)
        };
        Some(Sender::new(e.part, told, SWITCHES, flow, jumps, duty))
    }

    /// How near to a converter the copper between the plug and a filter on the board comes, in millimetres. Areas are
    /// left out.
    fn near(&self, (part, net): (u32, NetId), front: &HashSet<NetId>) -> f64 {
        let view = self.view();
        let spots = |part: u32, net: NetId| view.footprint(part).pads.iter().filter(move |p| p.net == net).map(|p| p.position);
        let pads: Vec<Pt> = self.copper_on(front, part).into_iter().flat_map(|(p, n)| spots(p, n)).collect();
        let tracks: Vec<_> = self.board.tracks.iter().filter(|t| front.contains(&t.net)).collect();
        let apart = |a: Pt| {
            let pads = pads.iter().map(|b| a.distance(*b)).fold(f64::MAX, f64::min);
            tracks.iter().map(|t| from_line(a, t.start, t.end)).fold(pads, f64::min) / f64::from(MM)
        };
        spots(part, net).map(apart).fold(f64::MAX, f64::min)
    }

    /// From what jumps at a converter to the table below the device, in farads.
    fn stray(&self, e: &Element, has_plane: bool) -> f64 {
        let view = self.view();
        let mm = |n: f64| n / f64::from(MM);
        let net = self.switched(e);
        let zones = self.board.zones.iter().filter(|z| Some(z.net) == net && z.keepout.is_none());
        let filled: f64 = zones.flat_map(|z| &z.fills).map(|f| mm(mm(f.outline.signed_area().abs()))).sum();
        let tracks = self.board.tracks.iter().filter(|t| Some(t.net) == net);
        let tracks: f64 = tracks.map(|t| mm(t.start.distance(t.end)) * mm(f64::from(t.width))).sum();
        // The coil is as high as half its length, and its turns are at half of the voltage in the mean.
        let long = self.coil_of(e).map_or(INSIDE_LONG, |(coil, _)| {
            let places: Vec<_> = view.footprint(coil).pads.iter().map(|p| p.position).collect();
            let far = |a: &ecad_geom::Pt| places.iter().map(|b| mm(a.distance(*b))).fold(0.0, f64::max);
            places.iter().map(far).fold(1.0, f64::max)
        });
        let area = (filled + tracks + 1.5 * long * long / 2.0 + 0.3 * long * long) * 1e-6;
        // Over a plane as large as the board, nearly all of the field ends on the plane. What gets around its brim
        // is what a plate of that size leaves of a charge above its middle.
        let mut bounds: Option<(f64, f64, f64, f64)> = None;
        for f in &self.board.footprints {
            let (x, y) = (mm(f64::from(f.transform.translate.x)), mm(f64::from(f.transform.translate.y)));
            let b = bounds.get_or_insert((x, y, x, y));
            *b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
        let (left, top, right, bottom) = bounds.unwrap_or_default();
        let board = ((right - left + 5.0) * (bottom - top + 5.0)).max(100.0) * 1e-6;
        let alone = 8.0 * AIR * (area / PI).sqrt();
        let over = 2.0 / PI * AIR * area / (board / PI).sqrt() * 2.0;
        if has_plane { over.min(alone) } else { alone }
    }
}

fn from_line(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (f64::from(b.x) - f64::from(a.x), f64::from(b.y) - f64::from(a.y));
    let (px, py) = (f64::from(p.x) - f64::from(a.x), f64::from(p.y) - f64::from(a.y));
    let along = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
    (px - along * dx).hypot(py - along * dy)
}

impl Ports {
    /// Whether copper leads from the plug to a converter.
    fn is_joined(&self, converter: usize) -> bool {
        // What the volts at both tell of each other where all capacitors are still open, nearly.
        let [own, across] = [self.at(FROM_STEADY, converter + 1, converter + 1), self.at(FROM_STEADY, 0, converter + 1)];
        across.magnitude() > 0.1 * own.magnitude() && own.magnitude() < 1e6
    }

    /// The first of the places is the plug.
    pub(super) fn of(web: &Web, places: &[usize]) -> Ports {
        let count = ((TO / FROM_STEADY).log10() * PER_DECADE).ceil() as usize;
        let hertz: Vec<f64> = (0..=count).map(|i| FROM_STEADY * 10_f64.powf(i as f64 / PER_DECADE)).collect();
        let ohms = hertz.par_iter().map(|&h| web.solve(h, false, places, places).concat()).collect();
        Ports { hertz, count: places.len(), ohms, beside: Beside::default() }
    }

    /// What of a voltage at the inner end of a filter on the board is left at its plug, for each converter and frequency.
    /// `doors` are these ends.
    fn handed(&self, web: &Web, plug: usize, doors: &[Vec<usize>]) -> Vec<Vec<f64>> {
        let mut asked: Vec<usize> = doors.concat();
        asked.sort_unstable();
        asked.dedup();
        let at: Vec<usize> = asked.iter().copied().chain([plug]).collect();
        let one = |&hertz: &f64| {
            let ohms = web.solve(hertz, false, &asked, &at);
            let left = |door: &usize| {
                let i = asked.binary_search(door).unwrap_or_default();
                ohms[i][asked.len()].magnitude() / ohms[i][i].magnitude().max(1e-15)
            };
            doors.iter().map(|d| d.iter().map(left).reduce(f64::max).map_or(1.0, |m| m.min(1.0))).collect()
        };
        self.hertz.par_iter().map(one).collect()
    }
}
