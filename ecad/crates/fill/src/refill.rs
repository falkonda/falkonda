// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
//! Fills zones again where a zone next to them lost copper, so that they take over its place.

use crate::islands::{Contacts, remove};
use crate::known::{self, Edge};
use crate::plot::Plot;
use crate::site::Site;
use crate::solid::{Draft, drop_crumbs, drop_thin_parts};
use crate::spokes::TIP;
use crate::{EXTRA_CLEARANCE, Fills, Key};
use ecad_board::{Layer, Pour};
use ecad_connect::Joins;
use ecad_geom::Nm;
use ecad_memory::Digest;
use ecad_poly::{Corners, PolySet};
use ecad_rules::Kind;
use ecad_shape::{Area, Shape, item::poured};
use rayon::prelude::*;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Zones that still change after this many rounds stay as they are.
const ROUNDS: usize = 8;

/// The pieces that touch no pad but stay.
pub(crate) type Kept = HashMap<Key, Vec<usize>>;

/// All that the copper of a zone that is filled again is made of, and nothing else.
struct Again<'a> {
    draft: &'a Draft,
    /// The copper of zones of other nets that are filled before, and how far to keep away from it.
    others: Vec<(&'a PolySet, Nm)>,
    /// The copper of zones of the same net that are filled before.
    own: PolySet,
    min_thickness: Nm,
    has_pattern: bool,
    max_error: Nm,
}

impl<'a> Site<'a> {
    /// Removes lost pieces, and lets other zones grow into the room they leave.
    /// Only zones that `is_new` change.
    pub fn settle_islands(
        &self,
        fills: &mut Fills,
        drafts: &HashMap<Key, Draft>,
        joins: &Joins,
        is_new: &dyn Fn(usize) -> bool,
    ) -> Kept {
        let own = self.board.zones.len();
        let mut kept = Kept::new();
        let mut contacts = Contacts::new(self);
        let mut all: Vec<Key> = fills.keys().copied().filter(|k| k.0 < own).collect();
        all.sort_unstable();
        contacts.update(&all, fills, joins);
        let lost = contacts.lost(fills);

        // A zone that is connected nowhere stays. So do layers of others, but not in the first round.
        let is_all_lost = |key: &Key, fills: &Fills| {
            lost.get(key).map_or(0, Vec::len) == fills.get(key).map_or(0, |f| f.polygons.len())
        };
        let mut unconnected: HashSet<Key> = HashSet::new();
        let mut changed: BTreeSet<Key> = BTreeSet::new();
        for zone in (0..own).filter(|&z| is_new(z)) {
            let layers: Vec<Key> = all.iter().copied().filter(|k| k.0 == zone).collect();
            let plot = &self.plots[zone];
            if plot.is_teardrop() || matches!(plot.zone.pour, Pour::Thieving(_)) {
                continue;
            }
            let alone: Vec<Key> = layers.iter().copied().filter(|k| is_all_lost(k, fills)).collect();
            unconnected.extend(&alone);
            if alone.len() == layers.len() {
                continue;
            }
            for key in layers {
                let Some(copper) = fills.get_mut(&key) else { continue };
                let count = copper.polygons.len();
                kept.insert(key, remove(plot, copper, lost.get(&key).map_or(&[], |l| l)));
                if copper.polygons.len() != count {
                    changed.insert(key);
                }
            }
        }
        // Zones first leave out the outlines of zones that rank higher in their net. Here they learn
        // which part of those was filled.
        for &(low, layer) in all.iter().filter(|k| self.copper.contains(k.1) && is_new(k.0)) {
            let plot = &self.plots[low];
            let ranks_higher = |(i, p): (usize, &Plot<'a>)| {
                p.is_same_net(plot)
                    && !p.is_area()
                    && !p.is_teardrop()
                    && p.zone.priority > plot.zone.priority
                    && fills.contains_key(&(i, layer))
            };
            if !plot.is_teardrop() && self.plots_near(plot.bounds, layer).any(ranks_higher) {
                changed.insert((low, layer));
            }
        }

        // The copper of each zone before pieces were taken away. It is the same again as long as no zone
        // that it keeps clear of changes, and that takes much longer to find out by filling it.
        let mut whole: HashMap<Key, PolySet> = HashMap::new();
        for _ in 0..ROUNDS {
            let mut again = self.affected(&changed);
            again.retain(|k| is_new(k.0));
            if again.is_empty() {
                break;
            }
            whole.retain(|&(zone, layer), _| {
                !changed.iter().any(|c| c.1 == layer && self.cuts_into(c.0, zone))
            });
            let new: Vec<(Key, PolySet)> = again
                .par_iter()
                .with_max_len(1)
                .filter(|k| !whole.contains_key(k))
                .filter_map(|k| Some((*k, self.pour_again(k.0, k.1, drafts.get(k)?, fills))))
                .collect();
            whole.extend(new);
            let grown: Vec<(Key, PolySet)> = again.iter().filter_map(|k| Some((*k, whole.get(k)?.clone()))).collect();
            let before: HashMap<Key, PolySet> =
                grown.into_iter().filter_map(|(k, new)| Some((k, fills.insert(k, new)?))).collect();
            contacts.update(&again, fills, joins);
            let lost = contacts.lost(fills);
            for key in &again {
                let (Some(lost), Some(copper)) = (lost.get(key), fills.get_mut(key)) else { continue };
                if !(unconnected.contains(key) && lost.len() == copper.polygons.len()) {
                    kept.insert(*key, remove(&self.plots[key.0], copper, lost));
                }
            }
            changed = before.into_iter().filter(|(k, old)| fills.get(k) != Some(old)).map(|b| b.0).collect();
            if changed.is_empty() {
                break;
            }
        }
        kept
    }

    /// The zones that a change of others may matter to, those included.
    fn affected(&self, changed: &BTreeSet<Key>) -> Vec<Key> {
        let mut out = BTreeSet::new();
        for &(changed, layer) in changed {
            let source = &self.plots[changed];
            let near = source.bounds.grown(self.worst_clearance);
            for (i, plot) in self.plots.iter().enumerate().take(self.board.zones.len()) {
                if plot.is_area() || plot.is_teardrop() || plot.is_broken || !plot.layers.contains(layer) {
                    continue;
                }
                let is_affected = if i == changed || source.is_same_net(plot) {
                    plot.bounds.touches(&near)
                } else {
                    source.goes_before(plot) && self.may_interact(plot, source)
                };
                if is_affected {
                    out.insert((i, layer));
                }
            }
        }
        out.into_iter().collect()
    }

    /// Whether the copper of the first zone takes away from that of the second when it is filled again.
    fn cuts_into(&self, other: usize, zone: usize) -> bool {
        let (plot, around) = (&self.plots[zone], &self.plots[other]);
        if other == zone || around.is_area() || around.is_teardrop() || !around.goes_before(plot) {
            return false;
        }
        if around.is_same_net(plot) {
            let near = plot.bounds.grown(self.worst_clearance + EXTRA_CLEARANCE);
            return around.zone.priority != plot.zone.priority && around.bounds.touches(&near);
        }
        self.may_interact(plot, around)
    }

    /// Fills a zone from its draft and the copper that the zones around it have now.
    fn pour_again(&self, zone: usize, layer: Layer, draft: &Draft, fills: &Fills) -> PolySet {
        let plot = &self.plots[zone];
        let mut task = Again {
            draft,
            others: Vec::new(),
            own: PolySet::new(),
            min_thickness: plot.zone.min_thickness,
            has_pattern: matches!(plot.zone.pour, Pour::Hatch(_)),
            max_error: self.max_error,
        };
        for (i, other) in self.neighbours(plot, layer).filter(|n| self.cuts_into(n.0, zone)) {
            let Some(copper) = fills.get(&(i, layer)).filter(|c| !c.is_empty()) else { continue };
            if other.is_same_net(plot) {
                let is_open = matches!(other.zone.pour, Pour::Hatch(_));
                task.own.append(if is_open { other.outline.clone() } else { copper.clone() });
                continue;
            }
            let gap = self.gap(Kind::PhysicalClearance, plot, other.item, layer);
            let gap = gap.max(self.gap(Kind::Clearance, plot, other.item, layer));
            if gap >= 0 {
                task.others.push((copper, gap + EXTRA_CLEARANCE + self.max_error));
            }
        }
        known::poured_again(task.key(), || task.pour())
    }

    /// The zones that kept their copper and should make room now for that of the new ones.
    pub fn crowded(&self, fills: &Fills, is_new: &(dyn Fn(usize) -> bool + Sync)) -> Vec<usize> {
        let own = self.board.zones.len();
        let is_other = |entry: &(&Key, &PolySet)| {
            let (&(zone, layer), copper) = *entry;
            zone < own && is_new(zone) && self.copper.contains(layer) && *copper != poured(&self.board.zones[zone], layer)
        };
        let changed: Vec<(&Key, &PolySet)> = fills.iter().filter(is_other).collect();
        let near = |entry: &(&Key, &PolySet)| {
            let (&(zone, layer), copper) = *entry;
            let plot = &self.plots[zone];
            let is_in_the_way = |&(i, other): &(usize, &Plot<'a>)| {
                if i >= own || is_new(i) || other.is_same_net(plot) || !self.cuts_into(zone, i) {
                    return false;
                }
                let Some(theirs) = fills.get(&(i, layer)).filter(|c| !c.is_empty()) else { return false };
                let gap = self.gap(Kind::PhysicalClearance, other, plot.item, layer);
                let gap = gap.max(self.gap(Kind::Clearance, other, plot.item, layer));
                let mut room = PolySet::clone(copper);
                if gap > 0 {
                    room.inflate(gap, Corners::RoundOutside, self.max_error);
                }
                room.intersect(theirs);
                gap >= 0 && !room.is_empty()
            };
            self.neighbours(plot, layer).filter(is_in_the_way).map(|(i, _)| i).collect::<Vec<_>>()
        };
        let found: BTreeSet<usize> = changed.par_iter().flat_map_iter(near).collect();
        found.into_iter().collect()
    }

    /// Removes pieces that lie outside of the board.
    pub fn drop_outside(&self, fills: &mut Fills, kept: &mut Kept, is_new: &dyn Fn(usize) -> bool) {
        let own = self.board.zones.len();
        let may_leave = |k: &Key| k.0 < own && is_new(k.0) && self.copper.contains(k.1) && self.may_leave_board(&self.plots[k.0]);
        let mut all: Vec<_> = fills.iter_mut().filter(|(k, _)| may_leave(k)).collect();
        let gone = |(key, copper): &mut (&Key, &mut PolySet)| {
            let plot = &self.plots[key.0];
            let is_out: Vec<bool> = copper.polygons.iter().map(|p| self.is_outside(plot, p)).collect();
            let mut out = is_out.iter();
            copper.polygons.retain(|_| !out.next().is_some_and(|&o| o));
            (**key, is_out)
        };
        let gone: Vec<(Key, Vec<bool>)> = all.par_iter_mut().map(gone).collect();
        for (key, is_out) in gone {
            let Some(kept) = kept.get_mut(&key) else { continue };
            kept.retain(|&i| !is_out[i]);
            kept.iter_mut().for_each(|i| *i -= is_out[..*i].iter().filter(|&&o| o).count());
        }
    }
}


impl Again<'_> {
    fn key(&self) -> ecad_memory::Key {
        let Again { draft, others, own, min_thickness, has_pattern, max_error } = self;
        let mut key = Digest::new("poured again");
        key.word(*min_thickness as u64).word(u64::from(*has_pattern)).word(*max_error as u64);
        draft.add_to(&mut key);
        known::add_set(&mut key, own);
        key.word(others.len() as u64);
        for (copper, by) in others {
            key.word(*by as u64);
            known::add_set(&mut key, copper);
        }
        key.done()
    }

    fn pour(&self) -> PolySet {
        let Again { draft, own, min_thickness, max_error, .. } = self;
        let (min_thickness, max_error) = (*min_thickness, *max_error);
        let mut others = PolySet::new();
        self.others.iter().for_each(|(c, by)| others.append(known::grown(c, *by, max_error, Edge::Whole)));
        let mut is_cut = !self.others.is_empty();
        let mut fill = draft.whole.clone();
        // Spokes that ended in other zones may reach the copper now.
        let mut landed = PolySet::new();
        if !draft.missed.is_empty() {
            let (whole, around) = (Area::from(fill.clone()), Area::from(others.clone()));
            for p in &draft.missed.polygons {
                let tip = Shape::Circle { center: p.outline[TIP], radius: 0 };
                if whole.contains(p.outline[TIP]) && !around.touches(&tip, min_thickness / 2) {
                    landed.push(p.outline.clone());
                }
            }
        }
        if !landed.is_empty() {
            landed.intersect(&draft.missed_copper);
            fill.union(&landed);
            is_cut = true;
        }
        if !others.is_empty() {
            fill.subtract(&others);
        }
        if is_cut {
            let mut apron = draft.apron.clone();
            if !apron.is_empty() && !others.is_empty() {
                apron.subtract(&others);
            }
            drop_thin_parts(&mut fill, &apron, min_thickness, max_error);
        }
        if !own.is_empty() {
            fill.subtract(own);
        }
        if self.has_pattern {
            // The pattern was made before these cuts, so its border is missing along them.
            let mut cuts = others;
            cuts.append(own.clone());
            if !draft.solid.is_empty() && !cuts.is_empty() {
                let mut border = cuts.clone();
                border.inflate(min_thickness, Corners::RoundAll, max_error);
                border.subtract(&cuts);
                border.intersect(&draft.solid);
                fill.union(&border);
            }
        }
        drop_crumbs(&mut fill, max_error);
        fill.fracture();
        fill
    }
}
