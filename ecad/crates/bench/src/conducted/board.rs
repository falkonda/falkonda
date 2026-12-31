//! The board as it is seen from its plug.

use super::sender::{Flow, Sender};
use super::{Conducted, Entry, FROM_STEADY, Ports, limits::TO};
use crate::element::{Does, Element, End};
use crate::input::Input;
use crate::known;
use crate::noise::{INSIDE, SWITCHES};
use crate::web::{Link, Web};
use crate::{Bench, State};
use ecad_board::NetId;
use ecad_copper::{Grounds, Picture};
use ecad_geom::MM;
use ecad_roles::NetKind;
use rayon::prelude::*;
use std::collections::HashSet;
use std::f64::consts::PI;

const PER_DECADE: f64 = 40.0;
/// What air does to an electric field, in farads per metre.
const AIR: f64 = 8.854e-12;
/// A supply is taken to fall so far when nobody says how far, and an empty cell to this many volts.
const FALLS: f64 = 0.9;
const EMPTY: f64 = 3.0;
/// What a converter turns into heat, where only its output is known.
const GIVES: f64 = 0.88;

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
                out.left_out.push((part, "brings the mains. What goes back into them depends on the transformer and on the filter in front of it, which aren't calculated yet".to_owned()));
                continue;
            }
            out.entries.extend(self.entry(&picture, &grounds, most, input, part, &mut out.left_out));
        }
        out
    }

    /// The nets that a supply reaches without a regulator in between.
    fn reached(&self, most: &State, from: NetId) -> HashSet<NetId> {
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
    fn sides(&self, e: &Element) -> Option<(End, End)> {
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
        left_out: &mut Vec<(u32, String)>,
    ) -> Option<Entry> {
        let view = self.view();
        let nets = self.reached(most, input.net);
        let own = |end: End| end.net(&view).filter(|n| nets.contains(n));
        let is_low = |end: End| end.net(&view).is_none_or(|n| view.roles.kind(n) == NetKind::Ground);
        let mut web = Web::default();
        let plug = web.place(part, input.net);
        let mut senders: Vec<(Sender, usize)> = Vec::new();
        let mut silent: Vec<usize> = Vec::new();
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
                    match self.flows(i, e, most) {
                        Some(mut sender) => {
                            sender.stray = self.stray(e, grounds.has_plane());
                            senders.push((sender, place));
                        }
                        None => {
                            silent.push(place);
                            let why = "switches, but its coil isn't seen on the board, so its noise isn't counted";
                            left_out.push((e.part, why.to_owned()));
                        }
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
        let (senders, mut places): (Vec<Sender>, Vec<usize>) = senders.into_iter().unzip();
        places.insert(0, plug);
        places.extend(silent);
        let lowest = match (input.span, input.cells) {
            (Some((low, _)), _) => low,
            (None, cells @ 1..) => (EMPTY * f64::from(cells)).min(input.volts),
            _ => FALLS * input.volts,
        };
        let amps = most.amps[input.element].iter().fold(0.0f64, |m, a| m.max(a.abs()));
        Some(Entry {
            net: input.net,
            part,
            volts: input.volts,
            lowest,
            amps,
            watts,
            senders,
            fastest,
            ports: Ports::of(&web, &places),
        })
    }

    /// The current that a converter draws, and what its coil sees.
    fn flows(&self, i: usize, e: &Element, most: &State) -> Option<Sender> {
        let (_, henries) = self.coil_of(e)?;
        let told = self.view().switches(e.part);
        let hertz = told.unwrap_or(SWITCHES);
        let [takes, makes] = [0, 3].map(|k| self.volts_of(most, e.ends[k]).abs());
        if takes < 0.5 || makes < 0.3 {
            return None;
        }
        let amps = most.amps[i][1].abs();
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

    /// From what jumps at a converter to the table below the device, in farads.
    fn stray(&self, e: &Element, has_plane: bool) -> f64 {
        let view = self.view();
        let (Some(net), Some((coil, _))) = (self.switched(e), self.coil_of(e)) else { return 0.0 };
        let mm = |n: f64| n / f64::from(MM);
        let zones = self.board.zones.iter().filter(|z| z.net == net && z.keepout.is_none());
        let filled: f64 = zones.flat_map(|z| &z.fills).map(|f| mm(mm(f.outline.signed_area().abs()))).sum();
        let tracks = self.board.tracks.iter().filter(|t| t.net == net);
        let tracks: f64 = tracks.map(|t| mm(t.start.distance(t.end)) * mm(f64::from(t.width))).sum();
        // The coil is as high as half its length, and its turns are at half of the voltage in the mean.
        let f = view.footprint(coil);
        let places: Vec<_> = f.pads.iter().map(|p| p.position).collect();
        let far = |a: &ecad_geom::Pt| places.iter().map(|b| mm(a.distance(*b))).fold(0.0, f64::max);
        let long = places.iter().map(far).fold(1.0, f64::max);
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

impl Ports {
    /// The first of the places is the plug.
    pub(super) fn of(web: &Web, places: &[usize]) -> Ports {
        let count = ((TO / FROM_STEADY).log10() * PER_DECADE).ceil() as usize;
        let hertz: Vec<f64> = (0..=count).map(|i| FROM_STEADY * 10_f64.powf(i as f64 / PER_DECADE)).collect();
        let ohms = hertz.par_iter().map(|&h| web.solve(h, false, places, places).concat()).collect();
        Ports { hertz, count: places.len(), ohms }
    }
}
