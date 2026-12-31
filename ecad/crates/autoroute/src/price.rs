//! What each square costs to tracks and vias, worked out once for all searches that look ahead.

use crate::grid::{Maps, Rough, SQUARE};
use crate::search::Costs;
use rayon::prelude::*;

/// How tracks of some nets see the squares of a layer: the sheets of their full and their least width, and how much
/// worse a thin track is. Nets of many classes are alike on most layers.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Kind {
    layer: usize,
    wide: u16,
    neck: u16,
    narrow: f32,
}

/// The maps of the vias that a class may have, and which of them join the same layers.
#[derive(Clone, PartialEq, Debug)]
struct ViaKinds {
    maps: Vec<u16>,
    groups: Vec<Group>,
}

/// Vias that join the same layers: these, and which ones, a bit for each.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Group {
    pub layers: u32,
    pub kinds: u32,
}

/// What a step across a square costs, and one down, compared with an empty one.
pub type Steps = [f32; 2];

#[derive(Default)]
pub struct Prices {
    /// For each net, which of the ways to see all layers it has, and these, as the kind on each layer.
    way_of: Vec<u16>,
    ways: Vec<Vec<u16>>,
    kinds: Vec<Kind>,
    /// For each kind, all squares of its layer.
    steps: Vec<Vec<Steps>>,
    /// For each class, its kind of vias, and for each kind the maps of the usual and the small one, and those
    /// of vias that do not go through the board.
    via_kind_of: Vec<u16>,
    via_kinds: Vec<ViaKinds>,
    /// The whole costs of vias, for each kind and square those of each group.
    vias: Vec<Vec<f32>>,
    /// One more than the least history in each square, layer by layer, and for vias.
    history: Vec<f32>,
    via_history: Vec<f32>,
    /// What each net in the way costs, and a via.
    conflict: f32,
    via: f32,
    /// How much worse each kind of via is.
    of_kind: Vec<f32>,
}

impl Prices {
    pub fn bytes(&self) -> [usize; 2] {
        let steps = self.steps.iter().map(|s| s.len() * size_of::<Steps>()).sum();
        [steps, (self.vias.iter().map(Vec::len).sum::<usize>() + self.history.len() + self.via_history.len()) * 4]
    }

    pub fn new(maps: &Maps) -> Prices {
        fn number<T: PartialEq>(list: &mut Vec<T>, item: T) -> u16 {
            let known = list.iter().position(|k| *k == item);
            known.unwrap_or_else(|| {
                list.push(item);
                list.len() - 1
            }) as u16
        }
        let mut out = Prices::default();
        let mut of_maps: Vec<((u16, u16), f32)> = Vec::new();
        out.way_of = maps.of_net.iter().zip(&maps.narrow).map(|(&maps, &narrow)| number(&mut of_maps, (maps, narrow))).collect();
        for ((wide, neck), narrow) in of_maps {
            let [wide, neck] = [wide, neck].map(|m| maps.tracks.get(m as usize).map_or(&[][..], |t| &t.on));
            let kind = |(layer, (&wide, &neck))| number(&mut out.kinds, Kind { layer, wide, neck, narrow });
            out.ways.push(wide.iter().zip(neck).enumerate().map(kind).collect());
        }
        let kinds_of = |of_class: &Vec<u16>| {
            let mut groups: Vec<Group> = Vec::new();
            for (k, &map) in of_class.iter().enumerate() {
                let layers = maps.vias[map as usize].layers;
                match groups.iter_mut().find(|g| g.layers == layers) {
                    Some(g) => g.kinds |= 1 << k,
                    None => groups.push(Group { layers, kinds: 1 << k }),
                }
            }
            ViaKinds { maps: of_class.clone(), groups }
        };
        out.via_kind_of = maps.via_of.iter().map(|maps| number(&mut out.via_kinds, kinds_of(maps))).collect();
        out
    }

    /// For each layer, what steps cost a net in all its squares.
    pub fn steps_of(&self, net: u32) -> Vec<&[Steps]> {
        self.ways[self.way_of[net as usize] as usize].iter().map(|&k| &self.steps[k as usize][..]).collect()
    }

    /// For each square, what a via of each group costs.
    pub fn vias_of(&self, class: usize) -> &[f32] {
        &self.vias[self.via_kind_of[class] as usize]
    }

    /// The vias of a class by the layers that they join.
    pub fn groups_of(&self, class: usize) -> &[Group] {
        &self.via_kinds[self.via_kind_of[class] as usize].groups
    }

    /// The usual price of a via.
    pub fn usual_via(&self) -> f32 {
        self.via
    }

    /// Brings all up to date with the maps and the costs.
    pub fn update(&mut self, maps: &mut Maps, costs: &Costs) {
        let changed = maps.refresh();
        let maps = &*maps;
        let grid = &maps.grid;
        let sheet = grid.squares();
        let all = sheet * grid.layers;
        let of_kind: Vec<f32> = (0..self.via_kinds.iter().map(|k| k.maps.len()).max().unwrap_or(0)).map(|k| costs.of_kind(k)).collect();
        if changed.all || (self.conflict, self.via) != (costs.conflict, costs.via) || self.of_kind != of_kind {
            (self.conflict, self.via, self.of_kind) = (costs.conflict, costs.via, of_kind);
            self.history = (0..all).into_par_iter().map(|i| 1.0 + maps.least_history(i / sheet, i % sheet)).collect();
            self.via_history = (0..sheet).into_par_iter().map(|i| 1.0 + maps.least_history(grid.layers, i)).collect();
            self.steps = self.kinds.iter().map(|k| (0..sheet).into_par_iter().map(|i| self.step(maps, k, i)).collect()).collect();
            self.vias = self.via_kinds.iter().map(|k| {
                let mut vias = vec![0.0; sheet * k.groups.len()];
                vias.par_chunks_mut(k.groups.len().max(1)).enumerate().for_each(|(i, out)| self.via(maps, k, i, out));
                vias
            }).collect();
            return;
        }
        let mut learned: Vec<usize> = changed.history.iter().map(|&i| maps.square_of_history(i as usize)).collect();
        learned.sort_unstable();
        learned.dedup();
        let (learned, by_vias) = learned.split_at(learned.partition_point(|&i| i < all));
        for &i in learned {
            self.history[i] = 1.0 + maps.least_history(i / sheet, i % sheet);
        }
        for &i in by_vias {
            self.via_history[i - all] = 1.0 + maps.least_history(grid.layers, i - all);
        }
        let mut of_map: Vec<Vec<usize>> = vec![Vec::new(); maps.sheets.len() + maps.vias.len()];
        changed.squares.iter().for_each(|&i| of_map[i as usize / sheet].push(i as usize % sheet));
        let mut on_layer: Vec<Vec<usize>> = vec![Vec::new(); grid.layers];
        learned.iter().for_each(|&i| on_layer[i / sheet].push(i % sheet));
        let (mut steps, mut vias) = (std::mem::take(&mut self.steps), std::mem::take(&mut self.vias));
        let this = &*self;
        steps.par_iter_mut().zip(&this.kinds).for_each(|(steps, k)| {
            let maps_of = [Some(k.wide), Some(k.neck).filter(|&n| n != k.wide)];
            let own = maps_of.into_iter().flatten().filter_map(|m| of_map.get(m as usize)).flatten();
            own.chain(&on_layer[k.layer]).for_each(|&i| steps[i] = this.step(maps, k, i));
        });
        vias.par_iter_mut().zip(&this.via_kinds).for_each(|(vias, k)| {
            let mut own: Vec<usize> = k.maps.iter().map(|&m| maps.sheets.len() + m as usize).collect();
            own.sort_unstable();
            own.dedup();
            let count = k.groups.len();
            own.iter().flat_map(|&m| &of_map[m]).copied().chain(by_vias.iter().map(|i| i - all)).for_each(|i| this.via(maps, k, i, &mut vias[i * count..(i + 1) * count]));
        });
        (self.steps, self.vias) = (steps, vias);
    }

    fn step(&self, maps: &Maps, k: &Kind, i: usize) -> Steps {
        let rough = |sheet: u16| maps.sheets.get(sheet as usize).and_then(|s| s.rough.get(i)).copied().unwrap_or(Rough::SHUT);
        self.step_with(rough(k.wide), rough(k.neck), k.narrow, k.layer * maps.grid.squares() + i)
    }

    /// The price for a net that sees something else in the way in a square of tracks.
    pub fn step_with(&self, wide: Rough, neck: Rough, narrow: f32, i: usize) -> Steps {
        /// Of nets in part of a square, if nets must not cross each other.
        const PARTLY: f32 = 20.0;
        let must_not = self.conflict == f32::INFINITY;
        let each = if must_not { PARTLY } else { self.conflict } / SQUARE as f32;
        let cost = |r: Rough, times: f32| {
            if r == Rough::SHUT || r.least > 0 && must_not {
                return [f32::INFINITY; 2];
            }
            [times * (1.0 + each * r.across as f32), times * (1.0 + each * r.down as f32)]
        };
        let (wide, neck) = (cost(wide, 1.0), cost(neck, narrow));
        [wide[0].min(neck[0]) * self.history[i], wide[1].min(neck[1]) * self.history[i]]
    }

    fn via(&self, maps: &Maps, kinds: &ViaKinds, i: usize, out: &mut [f32]) {
        for (g, out) in kinds.groups.iter().zip(out) {
            *out = self.via_with(*g, |k| maps.vias[kinds.maps[k] as usize].rough[i], i);
        }
    }

    /// What a via of a group costs a net that sees something else in the way in a square.
    pub fn via_with(&self, group: Group, rough: impl Fn(usize) -> Rough, i: usize) -> f32 {
        let mut f = f32::INFINITY;
        for (k, times) in self.of_kind.iter().enumerate().filter(|k| group.kinds >> k.0 & 1 == 1 && *k.1 < f32::INFINITY) {
            let r = rough(k);
            if r != Rough::SHUT && (r.least == 0 || self.conflict < f32::INFINITY) {
                f = f.min(times * (1.0 + if r.least == 0 { 0.0 } else { self.conflict * r.least as f32 }));
            }
        }
        if f == f32::INFINITY {
            return f;
        }
        (self.via + (f - 1.0) * self.via.max(4.0)) * self.via_history[i]
    }
}
