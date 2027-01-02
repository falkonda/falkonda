// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
//! Finds items by place, layer and net.

use crate::hash::FastMap;
use crate::item::{Layers, Net};
use crate::stack::Stack;
use crate::world::ItemId;
use ecad_geom::Rect;
use ecad_shape::Tree;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug)]
struct Entry {
    bounds: Rect,
    layers: Layers,
    net: Net,
    id: ItemId,
}

/// Items sorted into trees, one for each layer and one for those on several layers.
#[derive(Debug, Default)]
struct Sorted {
    trees: Vec<(Tree, Vec<(ItemId, Layers)>)>,
}

/// Items of branches that nobody changes any more.
#[derive(Debug, Default)]
struct Block {
    entries: Vec<Entry>,
    /// Both are made when they are first asked for, if there are many items.
    tree: OnceLock<Tree>,
    nets: OnceLock<FastMap<Net, Vec<u32>>>,
}

/// The latest items are looked at one after another. Those of the board before them are in trees,
/// and those of a branch in blocks, which it shares with the branches that were made from it.
#[derive(Clone, Debug, Default)]
pub struct Index {
    entries: Vec<Entry>,
    /// This can still have items that were removed.
    sorted: Option<Arc<Sorted>>,
    /// All sorted items of each net.
    nets: FastMap<Net, Vec<ItemId>>,
    /// From the first to the latest, for branches only.
    blocks: Vec<Arc<Block>>,
    /// What was removed from the blocks.
    gone: Stack<ItemId, ()>,
}

/// So many new items are not sorted in yet.
const FEW: usize = 256;
/// Blocks with fewer are looked at one after another.
const MANY: usize = 32;
/// Each block has at least so many times as much as the one after it, so there are never many.
const RATIO: usize = 4;

impl Block {
    /// Calls `f` with each item that touches a box, until it returns false. Gives false if it did.
    fn visit(&self, near: &Rect, mut f: impl FnMut(&Entry) -> bool) -> bool {
        if self.entries.len() < MANY {
            return self.entries.iter().filter(|e| e.bounds.touches(near)).all(f);
        }
        let make = || Tree::new(&self.entries.iter().map(|e| e.bounds).collect::<Vec<_>>());
        let mut go_on = true;
        self.tree.get_or_init(make).visit(near, |n| {
            go_on = f(&self.entries[n]);
            go_on
        });
        go_on
    }

    fn in_net(&self, net: Net) -> impl Iterator<Item = ItemId> + '_ {
        let make = || {
            let mut nets: FastMap<Net, Vec<u32>> = FastMap::default();
            self.entries.iter().enumerate().for_each(|(i, e)| nets.entry(e.net).or_default().push(i as u32));
            nets
        };
        let is_few = self.entries.len() < MANY;
        let few: &[Entry] = if is_few { &self.entries } else { &[] };
        let many = (!is_few).then(|| self.nets.get_or_init(make).get(&net)).flatten().into_iter().flatten();
        let few = few.iter().filter(move |e| e.net == net).map(|e| e.id);
        few.chain(many.map(|&i| self.entries[i as usize].id))
    }
}

impl Index {
    pub fn add(&mut self, id: ItemId, bounds: Rect, layers: Layers, net: Net) {
        self.entries.push(Entry { bounds, layers, net, id });
    }

    pub fn remove(&mut self, id: ItemId) {
        if let Some(i) = self.entries.iter().rposition(|e| e.id == id) {
            self.entries.swap_remove(i);
        } else if !self.blocks.is_empty() {
            self.gone.insert(id, ());
        }
    }

    /// Puts the latest items into a block, so that a copy of this costs next to nothing.
    pub fn share(&mut self) {
        debug_assert!(self.sorted.is_none());
        if !self.entries.is_empty() {
            let mut top = std::mem::take(&mut self.entries);
            while let Some(under) = self.blocks.pop_if(|b| b.entries.len() < RATIO * top.len()) {
                let there = under.entries.iter().filter(|e| !self.gone.has(&e.id));
                let mut all: Vec<Entry> = there.copied().collect();
                all.append(&mut top);
                top = all;
            }
            if self.blocks.is_empty() {
                self.gone = Stack::default();
            }
            self.blocks.push(Arc::new(Block { entries: top, ..Block::default() }));
        }
        self.gone.share();
    }

    /// The items that are not in the trees of the board, in no order.
    pub fn latest(&self) -> impl Iterator<Item = ItemId> + '_ {
        let blocks = self.blocks.iter().flat_map(|b| &b.entries).map(|e| e.id);
        blocks.filter(|id| !self.gone.has(id)).chain(self.entries.iter().map(|e| e.id))
    }

    /// The same by age.
    pub fn added(&self) -> Vec<ItemId> {
        let mut ids: Vec<ItemId> = self.latest().collect();
        ids.sort_unstable();
        ids
    }

    /// The items of a net, perhaps with some that were removed.
    pub fn in_net(&self, net: Net) -> impl Iterator<Item = ItemId> + '_ {
        let sorted = self.nets.get(&net).into_iter().flatten().copied();
        let blocks = self.blocks.iter().flat_map(move |b| b.in_net(net)).filter(|id| !self.gone.has(id));
        self.entries.iter().filter(move |e| e.net == net).map(|e| e.id).chain(blocks).chain(sorted)
    }

    /// Sorts new items into the trees, if there are many. `find` gives the place of those that
    /// still exist.
    pub fn build(&mut self, find: impl Fn(ItemId) -> Option<(Rect, Layers)>) {
        if self.entries.len() < FEW {
            return;
        }
        for e in &self.entries {
            self.nets.entry(e.net).or_default().push(e.id);
        }
        let old = self.sorted.take();
        let old = old.iter().flat_map(|s| &s.trees).flat_map(|t| &t.1).map(|i| i.0);
        let ids: Vec<ItemId> = old.chain(self.entries.drain(..).map(|e| e.id)).collect();
        let mut boxes: Vec<Vec<Rect>> = vec![Vec::new()];
        let mut lists: Vec<Vec<(ItemId, Layers)>> = vec![Vec::new()];
        for id in ids {
            let Some((bounds, layers)) = find(id) else { continue };
            let group = if layers.is_several() { 0 } else { layers.start.max(0) as usize + 1 };
            if boxes.len() <= group {
                boxes.resize_with(group + 1, Vec::new);
                lists.resize_with(group + 1, Vec::new);
            }
            boxes[group].push(bounds);
            lists[group].push((id, layers));
        }
        for ids in self.nets.values_mut() {
            ids.retain(|&id| find(id).is_some());
        }
        let trees = boxes.iter().map(|b| Tree::new(b)).zip(lists).collect();
        self.sorted = Some(Arc::new(Sorted { trees }));
    }

    /// Calls `f` with each item that touches a box on any of the layers, until it returns
    /// false. Gives false if it did.
    pub fn visit(&self, near: &Rect, layers: Layers, mut f: impl FnMut(ItemId) -> bool) -> bool {
        let is_gone = |e: &Entry| !e.layers.touch(layers) || self.gone.has(&e.id);
        if !self.blocks.iter().all(|b| b.visit(near, |e| is_gone(e) || f(e.id))) {
            return false;
        }
        for e in &self.entries {
            if e.bounds.touches(near) && e.layers.touch(layers) && !f(e.id) {
                return false;
            }
        }
        let Some(sorted) = &self.sorted else { return true };
        let mut go_on = true;
        for (i, (tree, ids)) in sorted.trees.iter().enumerate() {
            if i > 0 && !layers.has(i as i16 - 1) {
                continue;
            }
            tree.visit(near, |n| {
                let (id, on) = ids[n];
                go_on = !on.touch(layers) || f(id);
                go_on
            });
            if !go_on {
                break;
            }
        }
        go_on
    }
}
