//! What an automatic placement has to know about converters before there are any tracks: how far the copper in front of
//! a filter has to stay away from each, and which coils are switched with how much current.

use super::{NEAR, Rule, needed};
use crate::element::{Does, Element};
use crate::input::Input;
use crate::{Bench, State};
use ecad_board::NetId;
use std::collections::HashSet;

/// A converter behind a filter, and the copper in front of that filter that its field must not reach.
#[derive(Clone, PartialEq, Debug)]
pub struct Front {
    pub converter: u32,
    /// The net that it takes its power from.
    pub net: NetId,
    /// The parts with copper in front of the filter, each with the net there. The plug is one of them.
    pub before: Vec<(u32, NetId)>,
    /// So many millimetres have to lie between the two.
    pub mm: f64,
}

impl Front {
    /// By how many decibels its noise is too loud with so many millimetres in between, by the field alone.
    pub fn over(&self, mm: f64) -> f64 {
        (60.0 * (self.mm / mm.max(NEAR)).log10()).max(0.0)
    }
}

/// A converter with its coil.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Switcher {
    pub part: u32,
    pub coil: u32,
    /// What goes through the coil in the mean, in amperes.
    pub amps: f64,
}

impl Bench<'_> {
    /// All converters behind filters. Only the schematic counts here, so this works on a board without tracks. `most` is
    /// [`crate::Work::Most`], and the noise has to stay `room` decibels below the limit.
    pub fn fronts(&self, most: &State, rule: Rule, room: f64) -> Vec<Front> {
        let view = self.view();
        let most = &most.rounded();
        let mut out: Vec<Front> = Vec::new();
        for input in self.inputs.iter().filter(|i| !i.is_mains) {
            let Some(part) = input.part else { continue };
            let nets = self.reached(most, input.net);
            let Some(on_plug) = self.on_plug(input, part, &nets) else { continue };
            let front = self.in_front(most, on_plug, &nets);
            for (i, e) in self.elements.iter().enumerate() {
                if e.part as usize >= self.board.footprints.len() {
                    continue;
                }
                let Does::Switching { .. } = e.does else { continue };
                let net = e.ends[0].net(&view).filter(|n| nets.contains(n) && !front.contains(n));
                let Some((net, sender)) = net.zip(self.flows(i, e, most)) else { continue };
                let mm = needed(std::slice::from_ref(&sender), rule, room);
                if mm > NEAR && !out.iter().any(|f| f.converter == e.part) {
                    out.push(Front { converter: e.part, net, before: self.copper_on(&front, e.part), mm });
                }
            }
        }
        out
    }

    /// The converters whose coil was found.
    pub fn switchers(&self, most: &State) -> Vec<Switcher> {
        let one = |(i, e): (usize, &Element)| {
            let (coil, _) = self.coil_of(e).filter(|_| (e.part as usize) < self.board.footprints.len())?;
            Some(Switcher { part: e.part, coil, amps: most.amps[i].iter().fold(0.0, |m, a| a.abs().max(m)) })
        };
        self.elements.iter().enumerate().filter_map(one).collect()
    }

    /// The net at a plug. Behind a filter the supply is known by the net that the converters hang on, not by that.
    pub(super) fn on_plug(&self, input: &Input, part: u32, nets: &HashSet<NetId>) -> Option<NetId> {
        let mut touched = self.view().footprint(part).pads.iter().map(|p| p.net);
        if touched.clone().any(|n| n == input.net) { Some(input.net) } else { touched.find(|n| nets.contains(n)) }
    }

    /// The nets between a plug and the first coil or bead behind it.
    pub(super) fn in_front(&self, most: &State, on_plug: NetId, nets: &HashSet<NetId>) -> HashSet<NetId> {
        let view = self.view();
        let mut own = HashSet::from([on_plug]);
        loop {
            let before = own.len();
            for (i, e) in self.elements.iter().enumerate() {
                // Some stand for what hangs on a plug and are no part of the board.
                let is_bead = (e.part as usize) < self.board.footprints.len() && view.part_kind(e.part) == ecad_roles::Kind::Ferrite;
                let filters = is_bead || matches!(e.does, Does::Coil { .. });
                let Some((a, b)) = self.sides(e).filter(|_| !filters) else { continue };
                if !self.way_through(e, most.amps[i][0].abs()).1 {
                    continue;
                }
                if let (Some(a), Some(b)) = (a.net(&view), b.net(&view))
                    && nets.contains(&a)
                    && nets.contains(&b)
                    && (own.contains(&a) || own.contains(&b))
                {
                    own.extend([a, b]);
                }
            }
            if own.len() == before {
                return own;
            }
        }
    }

    /// The parts with copper on some nets, but for one.
    pub(super) fn copper_on(&self, nets: &HashSet<NetId>, but: u32) -> Vec<(u32, NetId)> {
        let pads = |(i, f): (usize, &ecad_board::Footprint)| {
            let mut own: Vec<NetId> = f.pads.iter().map(|p| p.net).filter(|n| nets.contains(n)).collect();
            own.sort_unstable();
            own.dedup();
            own.into_iter().map(move |n| (i as u32, n)).collect::<Vec<_>>()
        };
        let all = self.board.footprints.iter().enumerate().filter(|(i, _)| *i as u32 != but);
        all.flat_map(pads).collect()
    }
}
