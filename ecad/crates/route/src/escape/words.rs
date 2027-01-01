//! Says in plain words what came out, and why it is so.

use super::{Escaped, Fate, Idea, What, Why};
use crate::changes::KNOWS_FILLED;
use crate::places::Place;
use ecad_board::{Board, Layer, Pad};
use ecad_geom::{Nm, format_mm};
use ecad_say::{Said, say};
use std::collections::BTreeMap;

fn pad_of(board: &Board, place: Place) -> Option<&Pad> {
    let Place::Pad(f, i) = place else { return None };
    board.footprints.get(f as usize)?.pads.get(i as usize)
}

fn mm(v: Nm) -> Said {
    Said::measure(format!("{} mm", format_mm(v)))
}

/// Pads that stay open for the same reason.
#[derive(Clone, PartialEq, Debug)]
pub struct Trouble {
    pub why: Said,
    /// The whole sentence, with how many there are.
    pub says: Said,
    /// With their numbers and nets, for people.
    pub pads: Vec<(Place, String)>,
}

impl Escaped {
    /// How many pads have a way now, of how many that needed one.
    pub fn count(&self) -> [usize; 2] {
        let needs = |f: &&Fate| !matches!(f, Fate::Alone | Fate::Before);
        let all = self.pads.iter().map(|p| &p.1).filter(needs).count();
        [all - self.open().count(), all]
    }

    /// The outcome in one line.
    pub fn headline(&self) -> Said {
        let [done, all] = self.count();
        let pads = match (done, all) {
            (_, 0) => return say!("nothing to lead out: these pads have a track already, or lead nowhere"),
            (1, 1) => say!("the pad is led out"),
            (2, 2) => say!("both pads are led out"),
            _ if done == all => say!("all {all} pads are led out"),
            _ => say!("{done} of {all} pads are led out"),
        };
        match self.vias {
            0 => pads,
            n => say!("{pads}, with {n} via|{pads}, with {n} vias"),
        }
    }

    /// How many tracks lead out on each layer, in the order of the layers that were allowed.
    pub fn by_layer(&self) -> Vec<(Layer, usize)> {
        let count = |l: Layer| self.pads.iter().filter(|(_, f)| matches!(f, Fate::Out(o, _) if *o == l)).count();
        self.layers.iter().map(|&l| (l, count(l))).filter(|c| c.1 > 0).collect()
    }

    /// Where the pads went, and why tracks and vias have these sizes.
    pub fn says(&self, board: &Board) -> Vec<Said> {
        let each = |counts: &[(Layer, usize)]| Said::join(counts.iter().map(|(l, n)| say!("{n} on {}", l.name())), ", ");
        let mut out = Vec::new();
        if self.count()[0] > 0 {
            let layers = self.by_layer();
            let total: usize = layers.iter().map(|l| l.1).sum();
            match &layers[..] {
                [] => {}
                [(l, _)] => out.push(say!(
                    "{total} track leads past the last pads on {}|{total} tracks lead past the last pads on {}",
                    l.name()
                )),
                all => out.push(say!(
                    "{total} track leads past the last pads: {}|{total} tracks lead past the last pads: {}",
                    each(all)
                )),
            }
            let mut down: BTreeMap<Layer, usize> = BTreeMap::new();
            for (_, fate) in &self.pads {
                if let Fate::Down(l) = fate {
                    *down.entry(*l).or_default() += 1;
                }
            }
            let down: Vec<_> = down.into_iter().collect();
            let total: usize = down.iter().map(|d| d.1).sum();
            match &down[..] {
                [] => {}
                [(l, _)] => out.push(say!(
                    "{total} pad goes to copper that its net fills on {}|{total} pads go to copper that their net fills on {}",
                    l.name()
                )),
                all => out.push(say!(
                    "{total} pad goes to copper that its net fills: {}|{total} pads go to copper that their net fills: {}",
                    each(all)
                )),
            }
            if self.went_farther {
                out.push(say!("it ends {:.1} mm past the last pads, as vias find room there for more pads", f64::from(self.reach) / 1e6));
            }
            let [near, inner] = self.widths;
            let usual = self.usual.0;
            let sizes = match near == inner {
                true => say!("tracks {} wide", mm(near)),
                false => say!("tracks {} wide at the pads and {} on the other layers", mm(near), mm(inner)),
            };
            out.push(if self.is_wished[0] {
                say!("{sizes}, as you chose")
            } else if near == usual && inner == usual {
                say!("{sizes}, as the project asks for these nets")
            } else if near.max(inner) <= usual {
                say!("{sizes}, as {} has no room between the pads", mm(usual))
            } else {
                say!("{sizes}, as the project asks for some of these nets")
            });
        }
        if self.vias > 0 {
            let sizes = say!("vias of {} with a hole of {}", mm(self.via.0), mm(self.via.1));
            out.push(if self.is_wished[1] {
                say!("{sizes}, as you chose")
            } else if self.via == self.usual.1 {
                say!("{sizes}, as the project asks for these nets")
            } else if self.via.0 < self.usual.1.0 {
                say!("{sizes}, as {} leaves no room between the pads for them and for tracks", mm(self.usual.1.0))
            } else {
                say!("{sizes}, as the project asks for some of these nets")
            });
            let filled = self.changes.added.iter().filter(|a| a.is_filled).count();
            if filled > 0 {
                let line = say!(
                    "{filled} via stands in a pad: the factory has to fill and cap them, which costs more|\
                     {filled} vias stand in a pad: the factory has to fill and cap them, which costs more"
                );
                out.push(if board.version < KNOWS_FILLED {
                    line.then(say!("This board file is too old to say so by itself, so tell the factory"), ". ")
                } else {
                    line
                });
            }
        }
        let (width, via) = self.least;
        if self.widths.iter().any(|&w| w < width) {
            out.push(say!("the rules ask for tracks of {} at least", mm(width)));
        }
        if self.vias > 0 && (self.via.0 < via.0 || self.via.1 < via.1) {
            out.push(say!("the rules ask for vias of {} with a hole of {} at least", mm(via.0), mm(via.1)));
        }
        let count = |fate: Fate| self.pads.iter().filter(|p| p.1 == fate).count();
        let (before, alone) = (count(Fate::Before), count(Fate::Alone));
        if before > 0 {
            out.push(say!("{before} pad has a track, a via or a hole already|{before} pads have a track, a via or a hole already"));
        }
        if alone > 0 {
            out.push(say!("{alone} pad is connected to nothing else|{alone} pads are connected to nothing else"));
        }
        out
    }

    /// Each pad that stays open with its net, together with those that have the same reason.
    pub fn troubles(&self, board: &Board) -> Vec<Trouble> {
        let mut by_reason: BTreeMap<u8, (Why, Vec<(Place, String)>)> = BTreeMap::new();
        for (place, why) in self.open() {
            let Some(pad) = pad_of(board, place) else { continue };
            let net = board.nets.get(pad.net.0 as usize).map_or("", |n| n.as_str());
            by_reason.entry(why as u8).or_insert((why, Vec::new())).1.push((place, format!("{} ({net})", pad.number)));
        }
        by_reason
            .into_values()
            .map(|(why, pads)| {
                let [why, says] = self.reason(why, pads.len());
                Trouble { why, says, pads }
            })
            .collect()
    }

    /// Why pads stay open, alone and as a whole sentence about so many pads.
    fn reason(&self, why: Why, n: usize) -> [Said; 2] {
        match why {
            Why::NoVia => {
                let (via, room) = (mm(self.via.0), f64::from(self.room / 10_000) / 100.0);
                [
                    say!("the via takes {via}, and between the pads there is room for {room:.2} mm"),
                    say!(
                        "{n} pad stays open, as the via takes {via}, and between the pads there is room for {room:.2} mm|\
                         {n} pads stay open, as the via takes {via}, and between the pads there is room for {room:.2} mm"
                    ),
                ]
            }
            Why::Blocked => [
                say!("what is on the board already is in the way"),
                say!(
                    "{n} pad stays open, as what is on the board already is in the way|\
                     {n} pads stay open, as what is on the board already is in the way"
                ),
            ],
            Why::Full => {
                let layers = Said::names(self.layers.iter().map(|l| l.name()), ", ");
                [
                    say!("all ways between the pads are taken on {layers}"),
                    say!(
                        "{n} pad stays open, as all ways between the pads are taken on {layers}|\
                         {n} pads stay open, as all ways between the pads are taken on {layers}"
                    ),
                ]
            }
        }
    }
}

impl Escaped {
    /// What to do if none of the ideas leads out more.
    pub fn last_word(&self) -> Said {
        if self.open().all(|(_, why)| why == Why::Blocked) {
            say!("other ways were tried too, and none leads out more. Tracks near these pads would have to go first")
        } else {
            say!("other ways were tried too, and none leads out more. More layers or smaller gaps in the rules would help")
        }
    }
}

impl Idea {
    /// What would help, and what it costs.
    pub fn says(&self) -> Said {
        match (self.what, self.open) {
            (What::ViasInPads, 0) => {
                say!("with vias in the pads all pads get out, but the factory has to fill and cap them, which costs more")
            }
            (What::ViasInPads, n) => say!(
                "with vias in the pads only {n} pad stays open, but the factory has to fill and cap them, which costs more|\
                 with vias in the pads only {n} pads stay open, but the factory has to fill and cap them, which costs more"
            ),
            (What::OwnVia, 0) => say!("with vias that fit between these pads all pads get out"),
            (What::OwnVia, n) => say!(
                "with vias that fit between these pads only {n} pad stays open|\
                 with vias that fit between these pads only {n} pads stay open"
            ),
            (What::OwnWidth, 0) => say!("with tracks that fit between these pads all pads get out"),
            (What::OwnWidth, n) => say!(
                "with tracks that fit between these pads only {n} pad stays open|\
                 with tracks that fit between these pads only {n} pads stay open"
            ),
            (What::AllLayers, 0) => say!("with tracks on all layers all pads get out"),
            (What::AllLayers, n) => {
                say!("with tracks on all layers only {n} pad stays open|with tracks on all layers only {n} pads stay open")
            }
        }
    }
}
