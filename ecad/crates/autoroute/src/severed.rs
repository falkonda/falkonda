//! Finds whose tracks cut a plane in two when they moved.
//!
//! Between two pieces that were one before, there is a way over points that had copper then and have none now. Whoever is on
//! the shortest one has to go back. To try halves of all nets instead takes minutes on large boards.

use crate::grid::{BLOCKED, FREE, Span};
use crate::joined::{ByNode, Joined};
use crate::own::Own;
use crate::plane::{Islands, Sheet};
use crate::route::Router;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Where the first step of a way comes from.
const START: u32 = u32::MAX;

/// Points where a net has copper of planes, and where it had some before others moved.
struct Copper<'a> {
    router: &'a Router<'a>,
    net: u32,
    sheets: &'a [Sheet],
    own: Own,
    /// For each sheet of the maps, how many more nets were in the way before than now.
    more: HashMap<usize, Vec<i16>>,
}

impl<'a> Copper<'a> {
    fn new(router: &'a Router<'a>, net: u32, before: &BTreeMap<u32, &[Span]>) -> Copper<'a> {
        let (maps, sheets) = (&router.maps, router.sheets_of(net));
        let own = Own::of_planes(maps, sheets.iter().map(|s| (s.map, s.layer)), &router.routes[net as usize].spans);
        let mut more: HashMap<usize, Vec<i16>> = sheets.iter().map(|s| (maps.number_of(s.map, s.layer), vec![0; maps.grid.sheet])).collect();
        let mut add = |spans: &[Span], by: i16| {
            for s in spans {
                if let Some(more) = more.get_mut(&(s.map as usize)) {
                    let row = s.row as usize * maps.grid.columns;
                    more[row + s.from as usize..row + s.to as usize].iter_mut().for_each(|c| *c += by);
                }
            }
        };
        for (&n, old) in before.iter().filter(|b| *b.0 != net) {
            add(old, 1);
            add(&router.routes[n as usize].spans, -1);
        }
        Copper { router, net, sheets, own, more }
    }

    /// Whether a point had copper.
    fn had_copper(&self, node: u32) -> bool {
        self.before(node).any(|(_, covers)| covers)
    }

    /// The sheets of the maps on which no other net was in the way at a point, and whether the plane reaches there. Spokes also go
    /// where it does not.
    fn before(&self, node: u32) -> impl Iterator<Item = (usize, bool)> {
        let maps = &self.router.maps;
        let (layer, i) = (node as usize / maps.grid.sheet, node as usize % maps.grid.sheet);
        let (x, y) = (i % maps.grid.columns, i / maps.grid.columns);
        let had = move |s: &&Sheet| {
            let number = maps.number_of(s.map, layer);
            let cell = maps.numbered(number)[i];
            let owner = cell & BLOCKED;
            let others = self.own.others(cell, self.own.of_tracks(number) + i) as i64;
            (owner == FREE || owner == self.net) && others + self.more[&number][i] as i64 == 0
        };
        self.sheets.iter().filter(move |s| s.layer == layer).filter(had).map(move |s| (maps.number_of(s.map, layer), s.covers(x, y)))
    }
}

/// Looks for the shortest way from one part of a net to another one that has pins.
struct Search<'a, 'b> {
    copper: &'b Copper<'a>,
    islands: &'b Islands,
    /// The part of each piece, and those of all pins.
    part_of: &'b [usize],
    with_pins: &'b BTreeSet<usize>,
    source: usize,
    /// The parts that it got to, and from which point.
    entered: BTreeMap<usize, u32>,
    /// Where each point without copper was reached from.
    from: ByNode<u32>,
    next: Vec<u32>,
}

impl Search<'_, '_> {
    /// Goes on to a point. Says whether that is another part with pins.
    fn arrive(&mut self, node: u32, from: u32) -> bool {
        let copper = self.copper;
        let grid = &copper.router.maps.grid;
        if let Some(piece) = self.islands.at_cell(grid, node as usize) {
            let part = self.part_of[piece as usize];
            if part != self.source && self.with_pins.contains(&part) {
                return true;
            }
            self.enter(part, from);
        } else if !self.from.contains_key(&node) && self.copper.had_copper(node) {
            self.from.insert(node, from);
            self.next.push(node);
        }
        false
    }

    /// Goes on all around the pieces of a part.
    fn enter(&mut self, part: usize, from: u32) {
        if self.entered.contains_key(&part) {
            return;
        }
        self.entered.insert(part, from);
        let (copper, islands) = (self.copper, self.islands);
        let grid = &copper.router.maps.grid;
        let wanted: Vec<bool> = self.part_of.iter().map(|p| *p == part).collect();
        for (layer, y, first, end) in islands.runs(&wanted, [0, grid.rows]) {
            let row = layer * grid.sheet + y * grid.columns;
            let ends = [first.checked_sub(1), Some(end).filter(|&x| x < grid.columns)];
            let beside = ends.into_iter().flatten().map(|x| row + x);
            let above = (first..end).filter(|_| y > 0).map(|x| row + x - grid.columns);
            let below = (first..end).filter(|_| y + 1 < grid.rows).map(|x| row + x + grid.columns);
            for node in beside.chain(above).chain(below) {
                let node_id = node as u32;
                if self.islands.at_cell(grid, node).is_none() && !self.from.contains_key(&node_id) && self.copper.had_copper(node_id) {
                    self.from.insert(node_id, from);
                    self.next.push(node_id);
                }
            }
        }
    }

    /// The points without copper on the way, if there is one. `starts` are where each part could reach a plane.
    fn run(mut self, starts: &[(usize, Vec<u32>)]) -> Option<Vec<u32>> {
        let copper = self.copper;
        let grid = &copper.router.maps.grid;
        let was_free = |n: &u32| copper.before(*n).next().is_some();
        let mut end = None;
        let source = self.source;
        'spokes: for (_, way) in starts.iter().filter(|s| s.0 == source) {
            // All of a spoke has to be free again, not only its end.
            let Some((&last, spoke)) = way.split_last().filter(|_| way.iter().all(was_free)) else { continue };
            let mut from = START;
            for &n in spoke {
                self.from.entry(n).or_insert(from);
                from = n;
            }
            if self.arrive(last, from) && from != START {
                end = Some(from);
                break 'spokes;
            }
        }
        self.enter(self.source, START);
        while end.is_none() {
            let now = std::mem::take(&mut self.next);
            if now.is_empty() {
                break;
            }
            'level: for node in now {
                let (layer, i) = (node as usize / grid.sheet, node as usize % grid.sheet);
                let (x, y) = (i % grid.columns, i / grid.columns);
                let start = layer * grid.sheet;
                let beside = [(x > 0).then(|| i - 1), (x + 1 < grid.columns).then_some(i + 1), (y > 0).then(|| i - grid.columns), (y + 1 < grid.rows).then_some(i + grid.columns)];
                for i in beside.into_iter().flatten() {
                    if self.arrive((start + i) as u32, node) {
                        end = Some(node);
                        break 'level;
                    }
                }
            }
        }
        let mut way = Vec::new();
        if end.is_none() {
            // Another part may have lost what joined it to where this one gets.
            let come_from = |n: u32| match self.islands.at_cell(grid, n as usize) {
                Some(piece) => self.entered.get(&self.part_of[piece as usize]).copied(),
                None => self.from.get(&n).copied(),
            };
            let others = starts.iter().filter(|(part, _)| *part != self.source && self.with_pins.contains(part));
            let mut others = others.filter(|(_, way)| way.iter().all(was_free));
            let (last, from) = others.find_map(|(_, way)| Some((way, come_from(*way.last()?)?)))?;
            way.extend(last);
            end = Some(from);
        }
        let mut at = end.unwrap_or(START);
        while let Some(&before) = self.from.get(&at) {
            way.push(at);
            at = before;
        }
        Some(way)
    }
}

impl Router<'_> {
    /// The nets that cut parts of a net with planes off since their copper was where `before` says.
    pub fn cut_by(&self, net: u32, before: &BTreeMap<u32, &[Span]>) -> BTreeSet<u32> {
        let Some(islands) = self.islands_now(net) else { return BTreeSet::new() };
        let (grid, route) = (&self.maps.grid, &self.routes[net as usize]);
        let pins = &self.task.nets[net as usize].pins;
        let mut parts = Joined::new(self, pins, Some(&islands));
        parts.moved = Some(&route.moved);
        route.wires.iter().for_each(|w| parts.add(w));
        let [of_pins, of_pieces, of_wires] = [0..pins.len(), pins.len()..pins.len() + islands.sizes.len(), pins.len() + islands.sizes.len()..parts.count()].map(|r| r.map(|i| parts.of(i)).collect::<Vec<usize>>());
        let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
        of_pins.iter().for_each(|&p| *sizes.entry(p).or_default() += 1);
        let Some(main) = sizes.iter().max_by_key(|s| (*s.1, usize::MAX - s.0)).map(|s| *s.0) else { return BTreeSet::new() };
        let with_pins: BTreeSet<usize> = sizes.into_keys().collect();
        let copper = Copper::new(self, net, before);
        let moved = |node: u32| {
            let (start, cell) = (node / grid.sheet as u32 * grid.sheet as u32, node % grid.sheet as u32);
            start + route.moved.get(&cell).copied().unwrap_or(cell)
        };
        // Where pins, tracks and vias could reach a plane.
        let mut starts: Vec<(usize, Vec<u32>)> = Vec::new();
        for (&pin, &part) in pins.iter().zip(&of_pins) {
            starts.extend(self.entries[pin as usize].ports.iter().map(|p| (part, vec![p.node])));
            let spokes = copper.sheets.iter().flat_map(|s| s.spokes_of(pin).map(|nodes| nodes.iter().map(|n| (s.layer * grid.sheet) as u32 + n).collect()));
            starts.extend(spokes.map(|way| (part, way)));
        }
        for (w, &part) in route.wires.iter().zip(&of_wires) {
            starts.extend(w.nodes.iter().map(|&n| (part, vec![moved(n)])));
            for (s, &kind) in w.nodes.windows(2).zip(&w.thin).filter(|(s, _)| s[0] as usize / grid.sheet != s[1] as usize / grid.sheet) {
                let joins = self.task.layers_of(kind);
                starts.extend((0..grid.layers).filter(|l| joins >> l & 1 == 1).map(|l| (part, vec![moved((l * grid.sheet) as u32 + s[0] % grid.sheet as u32)])));
            }
        }
        let mut found = BTreeSet::new();
        for &source in with_pins.iter().filter(|&&p| p != main) {
            let search = Search { copper: &copper, islands: &islands, part_of: &of_pieces, with_pins: &with_pins, source, entered: BTreeMap::new(), from: ByNode::default(), next: Vec::new() };
            let Some(way) = search.run(&starts) else {
                self.say(|| format!("no way back for net {net}, part {source} with {} pins, {} starts", of_pins.iter().filter(|p| **p == source).count(), starts.len()));
                // Its own copper is not where it was.
                found.extend(before.contains_key(&net).then_some(net));
                continue;
            };
            let mut at: BTreeMap<(u16, u16), Vec<u16>> = BTreeMap::new();
            for node in way {
                let i = node as usize % grid.sheet;
                copper.before(node).for_each(|(map, _)| at.entry((map as u16, (i / grid.columns) as u16)).or_default().push((i % grid.columns) as u16));
            }
            let is_on = |s: &Span| at.get(&(s.map, s.row)).is_some_and(|row| row.iter().any(|x| (s.from..s.to).contains(x)));
            found.extend(before.keys().copied().filter(|&n| n != net && self.routes[n as usize].spans.iter().any(is_on)));
            self.say(|| format!("net {net}, part {source}: {} points, by {found:?}", at.values().map(Vec::len).sum::<usize>()));
        }
        found
    }
}
