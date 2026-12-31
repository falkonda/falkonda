//! A rough plan of all ways on a large board, made within seconds before the exact ones are searched.
//!
//! An exact search sees only what is right beside a way. On a board with thousands of them, each finds some place between its
//! neighbours and pushes them on to the next layer, so layers and the lanes out of large chips are never shared out well. Here the
//! board is cut into cells as wide as the balls of the largest chip are apart, and what counts is only how much room there is between
//! two of them on each layer, and how much of it is taken. Such ways take a fraction of a millisecond, so they can go around each other many
//! times until everything has room. The exact searches then find it cheaper to stay in the cells that their net has got.

use crate::cells::FREE;
use crate::grid::Maps;
use crate::search::Costs;
use crate::task::Task;
use ecad_geom::Vec2;
use rayon::prelude::*;
use std::collections::{BinaryHeap, HashMap, HashSet};

const MM: f64 = 1e6;

/// How the points of the grid are put into cells.
#[derive(Clone, Debug)]
pub struct Cells {
    pub columns: usize,
    pub rows: usize,
    /// Of each column and row of the grid.
    of_x: Vec<u16>,
    of_y: Vec<u16>,
    /// The last column and row of the grid in the first cell, and how many each cell has.
    first: [usize; 2],
    each: usize,
}

impl Cells {
    fn new(task: &Task, maps: &Maps) -> Cells {
        /// How large they are where no chip says it.
        const USUAL: f64 = MM;
        let grid = &maps.grid;
        let site = task.pattern();
        let each = (site.map_or(USUAL, |s| s.pitch) / grid.step).round() as usize;
        let first = site.map_or([each; 2], |s| {
            let i = grid.nearest(s.at);
            [i % grid.columns, i / grid.columns].map(|v| (v - 1) % each + 1)
        });
        let of = |count: usize, first: usize| (0..count).map(|v| ((v + each - first) / each) as u16).collect::<Vec<u16>>();
        let (of_x, of_y) = (of(grid.columns, first[0]), of(grid.rows, first[1]));
        Cells { columns: of_x[of_x.len() - 1] as usize + 1, rows: of_y[of_y.len() - 1] as usize + 1, of_x, of_y, first, each }
    }

    #[inline]
    pub fn at(&self, x: usize, y: usize) -> usize {
        self.of_y[y] as usize * self.columns + self.of_x[x] as usize
    }

    fn count(&self) -> usize {
        self.columns * self.rows
    }
}

/// The cells that a net should stay in, for all layers, and those for its vias after them.
pub struct Corridor<'a> {
    cells: &'a Cells,
    /// The cells themselves, and those with the ones right beside them.
    bits: [Vec<u64>; 2],
    layers: usize,
    /// Of supplies, only the places for vias are known.
    pub is_strict: bool,
}

impl Corridor<'_> {
    /// How much worse it is right beside them, for tracks and for vias, and for vias of supplies elsewhere.
    const BESIDE: [f32; 2] = [1.5, 3.0];
    const OUTSIDE: f32 = 3.0;

    #[inline]
    pub fn factor(&self, layer: usize, x: usize, y: usize) -> f32 {
        // Vias stand in the corners of cells.
        let is_via = layer == self.layers;
        if !self.is_strict && !is_via {
            return 1.0;
        }
        let half = if is_via { self.cells.each / 2 } else { 0 };
        let i = layer * self.cells.count() + self.cells.at(x.saturating_sub(half), y.saturating_sub(half));
        let is_in = |bits: &Vec<u64>| bits[i / 64] >> (i % 64) & 1 == 1;
        if is_in(&self.bits[0]) { 1.0 } else if !self.is_strict { Corridor::OUTSIDE } else if is_in(&self.bits[1]) { Corridor::BESIDE[usize::from(is_via)] } else { f32::INFINITY }
    }
}

pub struct Overview {
    cells: Cells,
    layers: usize,
    /// For each net that has some, the cells of [`Corridor`].
    ways: HashMap<u32, [Vec<u32>; 2]>,
}

impl Overview {
    pub fn corridor(&self, net: u32) -> Option<Corridor<'_>> {
        let way = self.ways.get(&net)?;
        let bits = way.each_ref().map(|way| {
            let mut bits = vec![0; (self.cells.count() * (self.layers + 1)).div_ceil(64)];
            way.iter().for_each(|&i| bits[i as usize / 64] |= 1 << (i % 64));
            bits
        });
        Some(Corridor { cells: &self.cells, bits, layers: self.layers, is_strict: !way[1].is_empty() })
    }
}

/// What a net needs of the room on each layer, in millimetres.
struct Needs {
    net: u32,
    /// Beside others, first where there are no chips with many balls, then below each of these.
    track: Vec<Vec<f32>>,
    via: Vec<f32>,
    costs: Costs,
    barred: u32,
    no_vias: bool,
    /// Where it has to get, as nodes with what the way to them costs. One of each is enough.
    ends: Vec<Vec<(u32, f32)>>,
    /// Cells with own pads, whose copper is not in its way.
    own: HashSet<u32>,
}

/// Which room it is, on each layer.
#[derive(Clone, Copy)]
enum Room {
    /// Between a cell and the one on its right, and the one below.
    Right,
    Below,
    /// Within the cell, for those that go to the side, and those that go down.
    Aside,
    Down,
}

struct Planner<'a> {
    cells: Cells,
    layers: usize,
    /// How large a cell is.
    size: f32,
    /// The chip with many balls that a cell is below, counted from 1.
    chip: Vec<u8>,
    /// The layers that tracks may use at all.
    used: Vec<usize>,
    /// How much there is, how much is taken, and how much it was fought for. See [`Planner::room`].
    all: Vec<f32>,
    taken: Vec<f32>,
    /// What vias take of it. Where nothing goes by, they are in nobody's way.
    holes: Vec<f32>,
    history: Vec<f32>,
    /// What it costs if there is not enough.
    conflict: f32,
    task: &'a Task,
    /// How many ways go through each cell of each layer from one side to another, see [`chord`], and which of these there are at all.
    chords: Vec<[u8; 28]>,
    kinds: Vec<u32>,
    /// How much the ways in a cell crossed each other so far.
    crossed: Vec<f32>,
    /// For each kind, those that cross it.
    crosses: [u32; 28],
}

/// Room for a search: what each node costs, from where, and in which search.
struct Scratch {
    nodes: Vec<(f32, u32, u32)>,
    search: u32,
    heap: BinaryHeap<(std::cmp::Reverse<u32>, u32)>,
}

/// What was found for a net.
#[derive(Clone, Default)]
struct Found {
    ways: Vec<Vec<u32>>,
    /// The corners where its vias stand.
    vias: Vec<usize>,
    /// What it takes, and if that is by a via.
    rooms: Vec<(usize, f32, bool)>,
    /// How it goes through cells.
    chords: Vec<(usize, u8)>,
}

/// To the sides of a cell, one after the other around it.
const STEPS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// The number of the way through a cell from one side to another one.
#[inline]
fn chord(a: usize, b: usize) -> usize {
    let (a, b) = (a.min(b), a.max(b));
    b * (b - 1) / 2 + a
}

/// For each way through a cell those that have to cross it: they end on both sides of it.
fn crossing() -> [u32; 28] {
    let mut out = [0; 28];
    for (a, b) in (1..8).flat_map(|b| (0..b).map(move |a| (a, b))) {
        for (c, d) in (1..8).flat_map(|d| (0..d).map(move |c| (c, d))) {
            let is_between = |v: usize| a < v && v < b;
            if [c, d].iter().all(|v| ![a, b].contains(v)) && is_between(c) != is_between(d) {
                out[chord(a, b)] |= 1 << chord(c, d);
            }
        }
    }
    out
}

const START: u32 = u32::MAX;

impl<'a> Planner<'a> {
    fn new(task: &'a Task, maps: &Maps) -> Planner<'a> {
        let cells = Cells::new(task, maps);
        let (n, layers, grid) = (cells.count(), task.layers.len(), &maps.grid);
        let mut chip = vec![0; n];
        for s in &task.sites {
            // The four cells around it.
            let i = grid.nearest(s.at);
            let (x, y) = (i % grid.columns, i / grid.columns);
            for (x, y) in [(x - 1, y - 1), (x - 1, y), (x, y - 1), (x, y)] {
                chip[cells.at(x, y)] = s.chip as u8 + 1;
            }
        }
        let is_free = |n: &&crate::task::Net| n.pins.len() > 1;
        let barred = task.nets.iter().filter(is_free).fold(u32::MAX, |all, n| all & n.barred);
        let used: Vec<usize> = (0..layers).filter(|l| barred >> l & 1 == 0).collect();
        let mut out = Planner {
            size: (cells.each as f64 * grid.step / MM) as f32,
            chip,
            used,
            all: vec![0.0; (4 * layers + 1) * n],
            taken: vec![0.0; (4 * layers + 1) * n],
            holes: vec![0.0; (4 * layers + 1) * n],
            history: vec![0.0; (4 * layers + 1) * n],
            conflict: 0.5,
            chords: vec![[0; 28]; n * layers],
            kinds: vec![0; n * layers],
            crossed: vec![0.0; n * layers],
            crosses: crossing(),
            cells,
            layers,
            task,
        };
        out.measure(maps);
        out
    }

    #[inline]
    fn room(&self, which: Room, layer: usize, cell: usize) -> usize {
        (4 * layer + which as usize) * self.cells.count() + cell
    }

    #[inline]
    fn vias(&self, cell: usize) -> usize {
        4 * self.layers * self.cells.count() + cell
    }

    /// Finds out how much room there is between all that does not move.
    fn measure(&mut self, maps: &Maps) {
        let (task, grid, each) = (self.task, &maps.grid, self.cells.each);
        // What most tracks need says it for all.
        let mut pins: HashMap<u16, usize> = HashMap::new();
        for (n, of) in task.nets.iter().zip(&maps.of_net).filter(|(n, _)| n.pins.len() > 1 && n.planes.is_empty()) {
            *pins.entry(of.1).or_default() += n.pins.len();
        }
        let Some((&map, _)) = pins.iter().max_by_key(|(map, count)| (**count, u16::MAX - **map)) else { return };
        let class = maps.tracks[map as usize].class;
        let step = (grid.step / MM) as f32;
        let is_open = |points: &crate::cells::Points<'_>, x: usize, y: usize| x < grid.columns && y < grid.rows && points.owner(y * grid.columns + x) == FREE;
        // Along a line of points from a corner of a cell to the next one.
        let along = |points: &crate::cells::Points<'_>, need: f32, x: usize, y: usize, is_down: bool| {
            let at = |k: usize| if is_down { is_open(points, x, y + k) } else { is_open(points, x + k, y) };
            let mut room = 0.0;
            let mut before = at(0);
            for k in 1..=each {
                let now = at(k);
                room += match (before, now) {
                    (true, true) => step,
                    (true, false) | (false, true) => need / 2.0,
                    _ => 0.0,
                };
                before = now;
            }
            room.min(each as f32 * step)
        };
        let n = self.cells.count();
        let (columns, first) = (self.cells.columns, self.cells.first);
        for &layer in &self.used {
            let points = maps.on(map as usize, layer);
            let need = ((2.0 * maps.tracks[map as usize].half[layer] + task.usual_gap(class, class, 1 << layer).track) / MM) as f32;
            let rooms: Vec<[f32; 4]> = (0..n).into_par_iter().map(|c| {
                // The corner at the bottom right of the cell, and the one at its top left. Cells at the rim are not whole.
                let (right, below) = (first[0] + c % columns * each, first[1] + c / columns * each);
                if right < each || below < each {
                    return [0.0; 4];
                }
                let (left, top) = (right - each, below - each);
                let within = |is_down: bool| {
                    let lines = [each / 4, each / 2, each - each / 4];
                    lines.into_iter().map(|k| if is_down { along(&points, need, left + k, top, true) } else { along(&points, need, left, top + k, false) }).fold(f32::INFINITY, f32::min)
                };
                [along(&points, need, right, top, true), along(&points, need, left, below, false), within(true), within(false)]
            }).collect();
            for (c, rooms) in rooms.into_iter().enumerate() {
                for (k, room) in rooms.into_iter().enumerate() {
                    self.all[(4 * layer + k) * n + c] = room;
                }
            }
        }
        // Vias stand between the balls, one for each, or two or so in a cell elsewhere.
        let points = maps.of_via(maps.via_of[class][0] as usize);
        let small = maps.of_via(maps.via_of[class][1] as usize);
        let vias: Vec<f32> = (0..n).into_par_iter().map(|c| {
            let (right, below) = (first[0] + c % columns * each, first[1] + c / columns * each);
            if right < each || below < each {
                return 0.0;
            }
            let places = (0..=each).flat_map(|y| (0..=each).map(move |x| (right - each + x, below - each + y)));
            let count = places.filter(|&(x, y)| is_open(&points, x, y) || is_open(&small, x, y)).count();
            match count {
                0 => 0.0,
                _ if self.chip[c] > 0 => 1.0,
                _ => (3.0 * count as f32 / ((each + 1) * (each + 1)) as f32).max(1.0),
            }
        }).collect();
        let at = self.vias(0);
        self.all[at..].copy_from_slice(&vias);
    }

    /// How much is missing if a track needs more of it, and a via.
    #[inline]
    fn missing(&self, i: usize, more: f32, hole: f32) -> f32 {
        let tracks = self.taken[i] + more;
        if tracks <= 0.001 {
            return 0.0;
        }
        self.beyond(i, tracks, self.holes[i] + hole).min(tracks)
    }

    #[inline]
    fn beyond(&self, i: usize, tracks: f32, holes: f32) -> f32 {
        let one = tracks + holes - self.all[i];
        let n = self.cells.count();
        let (kind, cell) = (i / n, i % n);
        if self.chip[cell] > 0 {
            return one.max(0.0);
        }
        // In the open, tracks move aside a bit into the room of the next cells.
        let aside = if kind % 2 == 0 { self.cells.columns } else { 1 };
        if cell < aside || cell + aside >= n || self.chip[cell - aside] > 0 || self.chip[cell + aside] > 0 {
            return (one - 0.25 * self.size).max(0.0);
        }
        let three = one + self.taken[i - aside] + self.holes[i - aside] - self.all[i - aside] + self.taken[i + aside] + self.holes[i + aside] - self.all[i + aside];
        three.max(one - 0.5 * self.size).max(0.0)
    }

    /// How much is missing in a room as it is now.
    fn lacks(&self, room: usize) -> f32 {
        if room >= self.vias(0) { (self.taken[room] - self.all[room].max(1.0)).max(0.0) } else { self.missing(room, 0.0, 0.0) }
    }

    /// What it costs a track or a via to take a part of a room, in millimetres of track.
    #[inline]
    fn price(&self, i: usize, more: f32, hole: f32) -> f32 {
        /// What tracks need on average.
        const TRACK: f32 = 0.5;
        let worse = if hole > 0.0 { self.missing(i, 0.0, hole) - self.missing(i, 0.0, 0.0) } else { self.missing(i, more, 0.0) };
        (self.conflict * worse + self.history[i] * (more + hole)) / TRACK * self.size
    }

    /// The rooms that a step takes, with how much of each. Those in cells with own pads cost nothing.
    #[inline]
    fn step(&self, needs: &Needs, layer: usize, from: usize, (dx, dy): (i32, i32), mut take: impl FnMut(usize, f32)) {
        let columns = self.cells.columns;
        let to = (from as i64 + dy as i64 * columns as i64 + dx as i64) as usize;
        let need = needs.track[self.chip[from].max(self.chip[to]) as usize][layer];
        match (dx, dy) {
            (_, 0) => {
                take(self.room(Room::Right, layer, from.min(to)), need);
                take(self.room(Room::Aside, layer, from), need / 2.0);
                take(self.room(Room::Aside, layer, to), need / 2.0);
            }
            (0, _) => {
                take(self.room(Room::Below, layer, from.min(to)), need);
                take(self.room(Room::Down, layer, from), need / 2.0);
                take(self.room(Room::Down, layer, to), need / 2.0);
            }
            _ => {
                // It goes through the corner between four cells.
                let half = need * std::f32::consts::FRAC_1_SQRT_2;
                let (x, y) = ((from % columns).min(to % columns), (from / columns).min(to / columns));
                let corner = y * columns + x;
                take(self.room(Room::Right, layer, corner), half);
                take(self.room(Room::Right, layer, corner + columns), half);
                take(self.room(Room::Below, layer, corner), half);
                take(self.room(Room::Below, layer, corner + 1), half);
            }
        }
    }

    /// The rooms on all layers that a via takes in the corner at the bottom right of a cell.
    #[inline]
    fn via(&self, needs: &Needs, corner: usize, mut take: impl FnMut(usize, f32)) {
        take(self.vias(corner), 1.0);
        let half = needs.via[self.chip[corner] as usize] / 2.0;
        let columns = self.cells.columns;
        for &l in &self.used {
            take(self.room(Room::Right, l, corner), half);
            take(self.room(Room::Below, l, corner), half);
            if corner + columns < self.cells.count() {
                take(self.room(Room::Right, l, corner + columns), half);
                take(self.room(Room::Below, l, corner + 1), half);
            }
        }
    }

    /// The corners of a cell, each named by the cell that has it at its bottom right.
    #[inline]
    fn corners(&self, cell: usize) -> impl Iterator<Item = usize> + use<> {
        let columns = self.cells.columns;
        let (x, y) = (cell % columns, cell / columns);
        [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().filter(move |&(dx, dy)| x >= dx && y >= dy).map(move |(dx, dy)| cell - dx - dy * columns)
    }

    /// Where a via costs a net least at a cell, and how much, without what each via costs.
    fn best_corner(&self, needs: &Needs, cell: usize) -> Option<(f32, usize)> {
        let is_own = needs.own.contains(&(cell as u32)) || needs.own.contains(&(((self.layers - 1) * self.cells.count() + cell) as u32));
        let mut best: Option<(f32, usize)> = None;
        for corner in self.corners(cell).filter(|&c| self.all[self.vias(c)] > 0.0 || is_own) {
            let mut now = 0.0;
            self.via(needs, corner, |room, more| {
                now += if room >= self.vias(0) {
                    let there = self.all[room].max(if is_own { 1.0 } else { 0.0 });
                    self.conflict * 2.0 * (self.taken[room] + more - there).max(0.0) + self.history[room]
                } else {
                    self.price(room, 0.0, more)
                };
            });
            if best.is_none_or(|b| now < b.0) {
                best = Some((now, corner));
            }
        }
        best
    }

    /// What is taken by tracks and by vias, or given back.
    fn take(&mut self, room: usize, more: f32, is_hole: bool) {
        let of = if is_hole { &mut self.holes } else { &mut self.taken };
        of[room] += more;
    }

    /// How many ways cross one that goes through a cell like this.
    #[inline]
    fn crossings(&self, node: usize, kind: usize) -> u32 {
        let mut left = self.kinds[node] & self.crosses[kind];
        let mut out = 0;
        while left != 0 {
            out += u32::from(self.chords[node][left.trailing_zeros() as usize]);
            left &= left - 1;
        }
        out
    }

    /// The side of a cell where the next one of a way is, on the same layer.
    fn side(&self, from: usize, to: usize) -> usize {
        let columns = self.cells.columns as i32;
        let off = (to as i32 % columns - from as i32 % columns, to as i32 / columns - from as i32 / columns);
        STEPS.iter().position(|&s| s == off).unwrap_or(0)
    }

    /// Takes what a net has, or gives it back.
    fn count_in(&mut self, found: &Found, is_back: bool) {
        for &(room, more, is_hole) in &found.rooms {
            self.take(room, if is_back { -more } else { more }, is_hole);
        }
        for &(node, kind) in &found.chords {
            let count = &mut self.chords[node][kind as usize];
            *count = if is_back { count.saturating_sub(1) } else { count.saturating_add(1) };
            self.kinds[node] = self.kinds[node] & !(1 << kind) | u32::from(*count > 0) << kind;
        }
    }

    /// The cheapest way from one of some nodes to one of others, and which of these it is.
    fn find(&self, scratch: &mut Scratch, needs: &Needs, starts: &[(u32, f32)], ends: &HashMap<u32, (usize, f32)>) -> Option<(Vec<u32>, usize)> {
        let (n, columns, rows) = (self.cells.count(), self.cells.columns, self.cells.rows);
        scratch.search += 1;
        let search = scratch.search;
        let nodes = &mut scratch.nodes;
        let place = |i: usize| (i % n % columns, i % n / columns);
        let (mut from, mut to) = ((usize::MAX, usize::MAX), (0, 0));
        for (x, y) in ends.keys().map(|&i| place(i as usize)) {
            (from, to) = ((from.0.min(x), from.1.min(y)), (to.0.max(x), to.1.max(y)));
        }
        let size = self.size;
        let left = |i: usize| {
            let (x, y) = place(i);
            let dx = from.0.saturating_sub(x).max(x.saturating_sub(to.0)) as f32;
            let dy = from.1.saturating_sub(y).max(y.saturating_sub(to.1)) as f32;
            size * (dx.max(dy) + (std::f32::consts::SQRT_2 - 1.0) * dx.min(dy))
        };
        let heap = &mut scratch.heap;
        heap.clear();
        // Whole numbers have an order.
        let key = |cost: f32| std::cmp::Reverse((cost * 1024.0) as u32);
        for &(i, cost) in starts {
            let node = &mut nodes[i as usize];
            if node.2 != search || cost < node.0 {
                *node = (cost, START, search);
                heap.push((key(cost + left(i as usize)), i));
            }
        }
        let mut best: (f32, u32) = (f32::INFINITY, START);
        let mut vias_seen: HashMap<usize, f32> = HashMap::new();
        while let Some((total, i)) = heap.pop() {
            let (cost, before, _) = nodes[i as usize];
            if total < key(cost + left(i as usize)) {
                continue;
            }
            if total <= key(best.0) {
                break;
            }
            if let Some(end) = ends.get(&i) && cost + end.1 < best.0 {
                best = (cost + end.1, i);
            }
            let (layer, cell) = (i as usize / n, i as usize % n);
            let (x, y) = place(i as usize);
            let prices = needs.costs.layers[layer];
            let came = (before != START && before as usize / n == layer).then(|| self.side(cell, before as usize % n));
            if needs.barred >> layer & 1 == 0 {
                for (side, (dx, dy)) in STEPS.into_iter().enumerate().filter(|s| Some(s.0) != came) {
                    let (tx, ty) = (x as i32 + dx, y as i32 + dy);
                    if tx < 0 || ty < 0 || tx as usize >= columns || ty as usize >= rows {
                        continue;
                    }
                    let there = ty as usize * columns + tx as usize;
                    let is_slanted = dx != 0 && dy != 0;
                    // Between balls there are only straight lanes.
                    if is_slanted && [cell, there, y * columns + tx as usize, ty as usize * columns + x].iter().any(|&c| self.chip[c] > 0) {
                        continue;
                    }
                    let to = layer * n + there;
                    let long = if is_slanted { std::f32::consts::SQRT_2 * prices[2] } else { prices[usize::from(dx == 0)] };
                    let mut now = cost + size * long;
                    if let Some(came) = came {
                        let count = self.crossings(i as usize, chord(came, side));
                        now += size * (self.conflict * count as f32 + if count > 0 { self.crossed[i as usize] } else { 0.0 });
                    }
                    let old = nodes[to];
                    if old.2 == search && old.0 <= now {
                        continue;
                    }
                    if !needs.own.contains(&i) && !needs.own.contains(&(to as u32)) {
                        self.step(needs, layer, cell, (dx, dy), |room, more| now += self.price(room, more, 0.0));
                    }
                    if old.2 != search || now < old.0 {
                        nodes[to] = (now, i, search);
                        heap.push((key(now + left(to)), to as u32));
                    }
                }
            }
            if !needs.no_vias && vias_seen.get(&cell).is_none_or(|&c| cost < c) {
                vias_seen.insert(cell, cost);
                let Some((more, _)) = self.best_corner(needs, cell) else { continue };
                let steps_to_mm = self.size / self.cells.each as f32;
                let now = cost + more + needs.costs.via * steps_to_mm;
                for &l in self.used.iter().filter(|&&l| l != layer && needs.barred >> l & 1 == 0) {
                    let to = l * n + cell;
                    let old = nodes[to];
                    if old.2 != search || now < old.0 {
                        nodes[to] = (now, i, search);
                        heap.push((key(now + left(to)), to as u32));
                    }
                }
            }
        }
        if best.1 == START {
            return None;
        }
        let mut way = vec![best.1];
        while let (_, before, _) = nodes[way[way.len() - 1] as usize] && before != START {
            way.push(before);
        }
        Some((way, ends[&best.1].0))
    }

    /// The ways of a net between all places where it has to get, and the rooms that they take.
    fn route(&self, scratch: &mut Scratch, needs: &Needs) -> Found {
        let n = self.cells.count();
        let mut out = Found::default();
        let mut left: Vec<usize> = (1..needs.ends.len()).collect();
        let mut reached = needs.ends[0].clone();
        while !left.is_empty() {
            let mut ends: HashMap<u32, (usize, f32)> = HashMap::new();
            for &e in &left {
                for &(node, cost) in &needs.ends[e] {
                    let known = ends.entry(node).or_insert((e, cost));
                    if cost < known.1 {
                        *known = (e, cost);
                    }
                }
            }
            let Some((way, end)) = self.find(scratch, needs, &reached, &ends) else { break };
            for w in way.windows(2) {
                let (a, b) = (w[0] as usize, w[1] as usize);
                if a / n != b / n {
                    let Some((_, corner)) = self.best_corner(needs, a % n) else { continue };
                    // How many there are counts like tracks.
                    self.via(needs, corner, |room, more| out.rooms.push((room, more, room < self.vias(0))));
                    out.vias.push(corner);
                } else {
                    // Right at its own pads it has to go, room or not.
                    let is_own = needs.own.contains(&w[0]) || needs.own.contains(&w[1]);
                    self.step(needs, a / n, a % n, STEPS[self.side(a % n, b % n)], |room, more| out.rooms.push((room, more, is_own)));
                }
            }
            for w in way.windows(3).map(|w| [w[0], w[1], w[2]].map(|i| i as usize)).filter(|w| w.iter().all(|i| i / n == w[1] / n)) {
                out.chords.push((w[1], chord(self.side(w[1] % n, w[0] % n), self.side(w[1] % n, w[2] % n)) as u8));
            }
            reached.extend(way.iter().map(|&i| (i, 0.0)));
            // From the pin itself it goes on, too.
            reached.extend(&needs.ends[end]);
            left.retain(|&e| e != end);
            out.ways.push(way);
        }
        out
    }
}

/// Makes the plan for some nets. `costs` says what steps and vias cost each of them.
pub fn plan(task: &Task, maps: &Maps, nets: &[u32], costs: impl Fn(u32) -> Costs, say: impl Fn(String)) -> Overview {
    #[allow(non_snake_case)]
    let ROUNDS: usize = std::env::var("PLANROUNDS").map_or(14, |v| v.parse().unwrap());
    let mut planner = Planner::new(task, maps);
    let n = planner.cells.count();
    let grid = &maps.grid;
    let cell_of = |p: Vec2| {
        let i = grid.nearest(p);
        planner.cells.at(i % grid.columns, i / grid.columns) as u32
    };
    let mut chips: Vec<Vec2> = Vec::new();
    task.sites.iter().for_each(|s| if s.chip == chips.len() { chips.push(s.at) });
    let every = (1u32 << task.layers.len()) - 1;
    let mm = |v: f64| (v / MM) as f32;
    let needs_of = |net: u32| {
        let own = &task.nets[net as usize];
        let (class, c) = (&task.classes[own.class], own.class);
        // Side by side, tracks stand on points of the grid.
        let on_grid = |need: f64| if std::env::var_os("NOROUND").is_some() { need } else { (need / grid.step - 0.02).ceil() * grid.step };
        let open = (0..task.layers.len()).map(|l| mm(on_grid(own.width[l] + task.usual_gap(c, c, 1 << l).track))).collect();
        if std::env::var_os("HUMAN").is_some() && net % 40 == 0 { eprintln!("need {} {}: {:?}", net, class.name, [2usize, 13].map(|l| (own.width[l] / MM, task.usual_gap(c, c, 1 << l).track / MM, on_grid(own.width[l] + task.usual_gap(c, c, 1 << l).track) / MM, own.neck[l] / MM))); }
        let below = chips.iter().map(|&at| (0..task.layers.len()).map(|l| mm(own.neck[l] + task.gap_at([c; 2], 1 << l, at).track)).collect());
        let small = class.small_via.unwrap_or(class.via);
        let via = std::iter::once(mm(class.via.width + task.usual_gap(c, c, every).via)).chain(chips.iter().map(|&at| mm(small.width + task.gap_at([c; 2], every, at).via))).collect();
        let mut groups: Vec<(u32, Vec<(u32, f32)>)> = Vec::new();
        let mut cells = HashSet::new();
        for &p in &own.pins {
            let pin = &task.pins[p as usize];
            let mut nodes = Vec::new();
            if pin.gates.is_empty() {
                let here = cell_of(pin.center);
                for l in (0..task.layers.len()).filter(|&l| pin.layers() >> l & 1 == 1) {
                    nodes.push(((l * n) as u32 + here, 0.0));
                }
                cells.extend(nodes.iter().map(|n| n.0));
            } else {
                nodes.extend(pin.gates.iter().map(|g| ((g.layer * n) as u32 + cell_of(g.at), mm(g.cost()))));
            }
            match groups.iter_mut().find(|g| g.0 == pin.group) {
                Some(g) => g.1.extend(nodes),
                None => groups.push((pin.group, nodes)),
            }
        }
        Needs { net, track: std::iter::once(open).chain(below).collect(), via, costs: costs(net), barred: own.barred, no_vias: own.no_vias, ends: groups.into_iter().map(|g| g.1).collect(), own: cells }
    };
    // Supplies go down to their planes right beside each pad.
    let supplies: Vec<u32> = nets.iter().copied().filter(|&n| !task.nets[n as usize].planes.is_empty()).collect();
    let mut wanted: Vec<Needs> = nets.iter().copied().filter(|&n| task.nets[n as usize].planes.is_empty()).map(needs_of).filter(|n| n.ends.len() > 1).collect();
    // Of each such pad: its net, its cell, the corner where its via stands, and what that takes.
    let mut drops: Vec<(usize, usize, usize, Found)> = Vec::new();
    let supplies: Vec<Needs> = supplies.into_iter().map(needs_of).collect();
    for (k, needs) in supplies.iter().enumerate() {
        let own = &task.nets[needs.net as usize];
        // Copper that is filled in between the pads on their own layer is mostly in pieces there.
        let layers = own.planes.iter().fold(0, |all, &p| all | task.planes[p as usize].layers) & !(1 | 1 << (task.layers.len() - 1));
        if layers == 0 {
            continue;
        }
        for pin in own.pins.iter().map(|&p| &task.pins[p as usize]).filter(|p| p.is_pad && p.layers() & layers == 0) {
            {
                drops.push((k, cell_of(pin.center) as usize, usize::MAX, Found::default()));
            }
        }
    }
    let far = |n: &Needs| {
        let at = |e: &Vec<(u32, f32)>| (e[0].0 as usize % n_of(&planner) % planner.cells.columns, e[0].0 as usize % n_of(&planner) / planner.cells.columns);
        let all: Vec<(usize, usize)> = n.ends.iter().filter(|e| !e.is_empty()).map(at).collect();
        let span = |v: Vec<usize>| v.iter().max().unwrap_or(&0) - v.iter().min().unwrap_or(&0);
        span(all.iter().map(|a| a.0).collect()) + span(all.iter().map(|a| a.1).collect())
    };
    wanted.sort_by_cached_key(|n| (far(n), n.net));
    let drop = |planner: &mut Planner<'_>, drops: &mut Vec<(usize, usize, usize, Found)>, is_first: bool| {
        for (k, cell, at, found) in drops {
            let needs = &supplies[*k];
            if !is_first && *at != usize::MAX && !found.rooms.iter().any(|r| planner.lacks(r.0) > 0.05) {
                continue;
            }
            planner.count_in(found, true);
            *found = Found::default();
            if let Some((_, corner)) = planner.best_corner(needs, *cell) {
                *at = corner;
                planner.via(needs, corner, |room, more| found.rooms.push((room, more, room < planner.vias(0))));
            }
            planner.count_in(found, false);
        }
    };
    drop(&mut planner, &mut drops, true);
    if let Ok(file) = std::env::var("HUMAN") {
        told(&planner, "supplies");
        let before = (planner.taken.clone(), planner.holes.clone());
        let text = std::fs::read_to_string(file).unwrap();
        let all: Vec<Vec<f64>> = text.lines().map(|l| l.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let mut own_vias: HashMap<u32, Vec<(f64, f64)>> = HashMap::new();
        for f in all.iter().filter(|f| f[1] != f[2]) { own_vias.entry(f[0] as u32).or_default().push((f[3], f[4])); }
        let mut pair_of: HashMap<u32, f32> = HashMap::new();
        let by_net: HashMap<u32, &Needs> = wanted.iter().map(|w| (w.net, w)).collect();
        let mut half: HashMap<u32, (&Needs, f32)> = HashMap::new();
        for w in &wanted {
            if let Some(p) = task.nets[w.net as usize].of_pair {
                for n in task.pairs[p].nets { half.insert(n, (w, 0.5)); pair_of.insert(n, 0.5); }
            } else { half.insert(w.net, (w, 1.0)); }
        }
        let _ = by_net;
        let mut vias = 0;
        for f in &all {
            let Some(&(needs, part)) = half.get(&(f[0] as u32)) else { continue };
            let at = |x: f64, y: f64| { let i = grid.nearest(Vec2::new(x * MM, y * MM)); planner.cells.at(i % grid.columns, i / grid.columns) };
            let mut took = Vec::new();
            if f[1] != f[2] {
                vias += 1;
                let i = grid.nearest(Vec2::new(f[3] * MM, f[4] * MM)); let h = planner.cells.each / 2;
                let corner = planner.cells.at((i % grid.columns).saturating_sub(h), (i / grid.columns).saturating_sub(h));
                planner.via(needs, corner, |r, m| took.push((r, m, r < planner.vias(0))));
            } else {
                let long = (f[5] - f[3]).hypot(f[6] - f[4]);
                let count = (long / 0.02).ceil().max(1.0) as usize;
                let mut last = at(f[3], f[4]);
                for k in 1..=count {
                    let t = k as f64 / count as f64;
                    let now = at(f[3] + (f[5] - f[3]) * t, f[4] + (f[6] - f[4]) * t);
                    if now != last {
                        let c = planner.cells.columns as i64;
                        let (dx, dy) = ((now as i64 % c - last as i64 % c) as i32, (now as i64 / c - last as i64 / c) as i32);
                        let here = (f[3] + (f[5] - f[3]) * t, f[4] + (f[6] - f[4]) * t);
                        let by_own = own_vias.get(&(f[0] as u32)).is_some_and(|v| v.iter().any(|v| (v.0 - here.0).hypot(v.1 - here.1) < 0.35));
                        if !by_own && dx.abs() <= 1 && dy.abs() <= 1 { planner.step(needs, f[1] as usize, last, (dx, dy), |r, m| took.push((r, m * part, false))); }
                        last = now;
                    }
                }
            }
            took.into_iter().for_each(|(r, m, h)| planner.take(r, m, h));
        }
        told(&planner, &format!("engineers, {vias} vias"));
        (planner.taken, planner.holes) = before;
    }
    // What supplies take anyway is nobody's fault.
    /// So many are searched at the same time, without knowing of each other, however many cores there are.
    #[allow(non_snake_case)]
    let AT_ONCE: usize = std::env::var("ATONCE").map_or(16, |v| v.parse().unwrap());
    let mut scratch: Vec<Scratch> = (0..AT_ONCE).map(|_| Scratch { nodes: vec![(0.0, 0, 0); n * planner.layers], search: 0, heap: BinaryHeap::new() }).collect();
    let mut search = |planner: &mut Planner<'_>, found: &mut Vec<Found>, which: &[usize]| {
        // Those next to each other in the list often go the same way, so they take turns.
        let turns = which.len().div_ceil(AT_ONCE);
        for turn in 0..turns {
            let some: Vec<usize> = which.iter().copied().skip(turn).step_by(turns).collect();
            some.iter().for_each(|&i| planner.count_in(&found[i], true));
            let new: Vec<Found> = some.par_iter().zip(&mut scratch).map(|(&i, scratch)| planner.route(scratch, &wanted[i])).collect();
            for (&i, new) in some.iter().zip(new) {
                planner.count_in(&new, false);
                found[i] = new;
            }
        }
    };
    let mut found: Vec<Found> = vec![Found::default(); wanted.len()];
    search(&mut planner, &mut found, &(0..wanted.len()).collect::<Vec<_>>());
    let mut best: (f32, Vec<Found>) = (f32::INFINITY, Vec::new());
    let mut corners: Vec<(usize, usize)> = Vec::new();
    for round in 1..=ROUNDS {
        let missing: Vec<f32> = (0..planner.all.len()).into_par_iter().map(|i| planner.lacks(i)).collect();
        let sum: f32 = missing.iter().sum();
        if round == 1 && std::env::var_os("HUMAN").is_some() { told(&planner, "ours"); std::process::exit(0) }
        let crossing = |f: &Found| f.chords.iter().map(|&(node, kind)| planner.crossings(node, kind as usize)).sum::<u32>();
        let again: Vec<usize> = (0..wanted.len()).filter(|&i| found[i].rooms.iter().any(|&(room, ..)| missing[room] > 0.05) || crossing(&found[i]) > 0).collect();
        let crossings = found.iter().map(crossing).sum::<u32>() / 2;
        let vias: usize = found.iter().map(|f| f.vias.len()).sum();
        let open: usize = wanted.iter().zip(&found).map(|(w, f)| w.ends.len() - 1 - f.ways.len()).sum();
        let long: f32 = found.iter().flat_map(|f| &f.ways).map(|w| w.windows(2).filter(|s| s[0] as usize / n == s[1] as usize / n).count() as f32 * planner.size).sum();
        let sum = sum + 0.25 * crossings as f32;
        let without = drops.iter().filter(|d| d.2 == usize::MAX || planner.lacks(planner.vias(d.2)) > 0.0).count();
        say(format!("overview, round {round}: {} of {} nets where there is no room, {sum:.0} mm of it missing, {crossings} crossings, {vias} vias, {long:.0} mm, {open} open, {without} of {} supply pads have no via of their own", again.len(), wanted.len(), drops.len()));
        if std::env::var("TOLD").is_ok_and(|t| t.parse() == Ok(round)) { told(&planner, "ours"); std::process::exit(0) }
        if sum < best.0 {
            best = (sum, found.clone());
            corners = drops.iter().map(|d| (d.0, d.2)).filter(|d| d.1 != usize::MAX).collect();
        }
        if again.is_empty() || round == ROUNDS {
            break;
        }
        for (i, m) in missing.iter().enumerate().filter(|m| *m.1 > 0.0) {
            planner.history[i] += 0.5 * m.min(1.0);
        }
        for (node, kind) in found.iter().flat_map(|f| &f.chords) {
            if planner.crossings(*node, *kind as usize) > 0 {
                planner.crossed[*node] += 0.1;
            }
        }
        planner.conflict = (planner.conflict * 1.3).min(50.0);
        search(&mut planner, &mut found, &again);
        drop(&mut planner, &mut drops, false);
    }
    let mut ways: HashMap<u32, [Vec<u32>; 2]> = wanted.iter().zip(&best.1).map(|(w, found)| (w.net, widened(&planner.cells, planner.layers, w, found))).collect();
    for (k, corner) in corners {
        ways.entry(supplies[k].net).or_default()[0].push((planner.layers * n + corner) as u32);
    }
    Overview { layers: planner.layers, cells: planner.cells, ways }
}

fn told(p: &Planner<'_>, what: &str) {
    let n = p.cells.count();
    let mut sums: std::collections::BTreeMap<(String, bool), (usize, f32, f32, f32)> = Default::default();
    let mut worst: Vec<(f32, usize)> = Vec::new();
    for i in 0..p.all.len() {
        let kind = i / n;
        let name = if kind == 4 * p.layers { "vias".to_owned() } else { format!("{}", ["right", "below", "aside", "down"][kind % 4]) };
        if kind < 4 * p.layers && !p.used.contains(&(kind / 4)) { continue }
        let e = sums.entry((name, p.chip[i % n] > 0)).or_default();
        let m = p.lacks(i);
        e.0 += usize::from(m > 0.02);
        e.1 += m; e.2 += p.all[i]; e.3 += p.taken[i];
        if m > 0.0 { worst.push((m, i)); }
    }
    let mut kinds: std::collections::BTreeMap<(usize, bool, u32), (usize, f32)> = Default::default();
    for &(m, i) in &worst { let e = kinds.entry((i / n / 4, p.all[i] == 0.0, (m * 5.0).min(5.0) as u32)).or_default(); e.0 += 1; e.1 += m; }
    let mut spots: std::collections::BTreeMap<(usize, usize), f32> = Default::default();
    for &(m, i) in &worst { if p.all[i] > 0.0 && i / n % 4 < 2 { let c = i % n; *spots.entry((c % p.cells.columns / 10, c / p.cells.columns / 10)).or_default() += m; } }
    let mut spots: Vec<_> = spots.into_iter().collect();
    spots.sort_by(|a, b| b.1.total_cmp(&a.1));
    eprintln!("{what}: spots {:?}", spots.iter().take(16).map(|s| (s.0.0 * 10, s.0.1 * 10, s.1 as i32)).collect::<Vec<_>>());
    if std::env::var_os("KINDS").is_some() { for (k, v) in kinds { eprintln!("{what}: missing on layer {} {} {:.1}+: {} places {:.1} mm", k.0, if k.1 { "shut" } else { "open" }, k.2 as f32 / 5.0, v.0, v.1); } }
    for (k, v) in sums { eprintln!("{what}: {} {}: {} places, {:.0} missing, {:.0} there, {:.0} taken", k.0, if k.1 { "below chips" } else { "in the open" }, v.0, v.1, v.2, v.3); }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (m, i) in worst.iter().step_by(worst.len() / 25 + 1) { let (k, c) = (i / n, i % n); eprintln!("   {m:.2} missing: layer {} kind {} at cell {} {}, there {:.2} taken {:.2} holes {:.2}", k / 4, k % 4, c % p.cells.columns, c / p.cells.columns, p.all[*i], p.taken[*i], p.holes[*i]); }
}

fn n_of(p: &Planner<'_>) -> usize {
    p.cells.count()
}

/// The cells of a plan for a net on all layers and the corners for its vias, and all of these with those around them.
fn widened(cells: &Cells, layers: usize, needs: &Needs, found: &Found) -> [Vec<u32>; 2] {
    let (n, columns, rows) = (cells.count(), cells.columns, cells.rows);
    let ways = found.ways.iter().flatten().copied();
    let ends = needs.ends.iter().flatten().map(|e| e.0);
    let own: HashSet<u32> = ways.chain(ends).chain(found.vias.iter().map(|&c| (layers * n + c) as u32)).collect();
    let around = own.iter().flat_map(|&i| {
        let (layer, cell) = (i as usize / n, i as usize % n);
        let (x, y) = (cell % columns, cell / columns);
        (y.saturating_sub(1)..(y + 2).min(rows)).flat_map(move |y| (x.saturating_sub(1)..(x + 2).min(columns)).map(move |x| (layer * n + y * columns + x) as u32))
    });
    let around: HashSet<u32> = around.collect();
    [own, around].map(|set| {
        let mut out: Vec<u32> = set.into_iter().collect();
        out.sort_unstable();
        out
    })
}
