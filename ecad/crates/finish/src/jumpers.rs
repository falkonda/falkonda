//! Resistors of 0 ohm as bridges, for boards with one layer of copper. Where a connection is still open once everything
//! is laid, this looks for the shortest way that may also hop: from one pad to the other of such a resistor, over the
//! tracks that lie between them. It lays the tracks and puts the resistors there. They belong to the board alone, the
//! schematic doesn't have them, and they stand in the list of parts.

use crate::doubts::CURVES;
use ecad_autoroute::{Open, Why};
use ecad_board::{Board, EditError, Footprint, Layer, NetId, Pad, Track};
use ecad_compute::{Compute, Watch};
use ecad_connect::{Contacts, Groups};
use ecad_geom::{MM, Nm, Pt, Rect, Vec2, format_mm, pt};
use ecad_poly::{Corners, Fit, PolySet, ring_crossings};
use ecad_rules::{Item, Kind, Rules, Size};
use ecad_shape::closed::{board_area, courtyard};
use ecad_shape::item::{Outlines, hole, ring_of};
use ecad_sexpr::NodeId;
use ecad_shape::Places;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::ops::Range;

/// The name of the footprint of such a part begins with this.
const NAME: &str = "Jumper_";

/// Sizes as in KiCad's library, in micrometres: the name, from the middle to that of a pad, the size of a pad, half
/// of the room that the part needs, and how much of a way it is worth to do without, in millimetres.
struct Bridge {
    name: &'static str,
    reach: i32,
    pad: [i32; 2],
    room: [i32; 2],
    price: f64,
}

/// The smallest one leads over a single track and is for thin ones only. The longest one is for where no other gets across.
const BRIDGES: [Bridge; 3] = [
    Bridge { name: "0603_1608Metric", reach: 825, pad: [800, 950], room: [1480, 730], price: 12.0 },
    Bridge { name: "1206_3216Metric", reach: 1462, pad: [1125, 1750], room: [2280, 1120], price: 10.0 },
    Bridge { name: "2512_6332Metric", reach: 2962, pad: [1225, 3350], room: [3820, 1920], price: 30.0 },
];

/// Usual resistors of 0 ohm carry 1 A in the smallest size, and 2 A in the others. Wider tracks get no small one.
const THIN: Nm = 400_000;

/// The finest grid that ways are searched on, and how many places it has at most.
const STEP: f64 = 50_000.0;
const MOST: f64 = 4_000_000.0;
/// So many hops for one connection at most.
const HOPS: usize = 6;

/// All such parts of a board, by their names.
pub fn jumpers(board: &Board) -> Vec<&str> {
    board.footprints.iter().filter(|f| is_jumper(f)).map(|f| f.reference()).collect()
}

fn is_jumper(f: &Footprint) -> bool {
    f.lib_id.rsplit(':').next().is_some_and(|n| n.starts_with(NAME))
}

/// Closes what is `open` with tracks on the front and with bridges. Tracks that shut something in are taken away and laid
/// again another way, if they are not in `fixed`. Says what is still open.
pub fn bridge(board: &mut Board, open: &[Open], fixed: &HashSet<NodeId>, compute: &Compute, watch: &Watch) -> Result<Vec<Open>, EditError> {
    /// What it is worth to leave the tracks of a net where they are, in millimetres of a way. Which one works best is luck,
    /// so all are tried at once.
    const MOVED: [f64; 4] = [60.0, 120.0, 200.0, 90.0];
    let one = |(i, moved): (usize, &f64)| {
        let mut order = open.to_vec();
        order.rotate_left(i % open.len().max(1));
        if i % 2 == 1 {
            order.reverse();
        }
        try_bridges(board, order, fixed, *moved, watch)
    };
    let all: Result<Vec<_>, EditError> = compute.pool.install(|| MOVED.par_iter().enumerate().map(one).collect());
    if let Some(best) = all?.into_iter().min_by_key(|(left, b)| (left.len(), jumpers(b).len(), b.tracks.len())) {
        *board = best.1;
        return Ok(best.0);
    }
    Ok(open.to_vec())
}

/// Areas of copper that are off while tracks are laid, as those would lean on them.
#[derive(Default)]
pub struct Lifted {
    had_heat: bool,
    /// Those that come back as they were.
    kept: Option<Board>,
}

impl Lifted {
    /// Takes them off: those that take heat away, as they are made anew. On a single layer also all others, if tracks
    /// are laid `again` or are missing, as tracks may cut these into pieces then and no via leads around.
    pub fn off(board: &mut Board, again: bool) -> Result<Lifted, EditError> {
        let heat = ecad_autoroute::heat_areas(board);
        let mut others: Vec<NodeId> = Vec::new();
        if ecad_board::is_on_metal(&board.doc) && (again || crate::doubts::count_open(board) > 0) {
            let is_other = |z: &&ecad_board::Zone| z.keepout.is_none() && !heat.contains(&z.node) && z.name != ecad_autoroute::SUPPLY_AREA;
            others.extend(board.zones.iter().filter(is_other).map(|z| z.node));
        }
        let kept = if others.is_empty() { None } else { Board::parse(board.excerpt(&others)).ok() };
        if kept.is_none() {
            others.clear();
        }
        others.extend(&heat);
        if !others.is_empty() {
            board.edit("Route", |e| e.delete(&others))?;
        }
        Ok(Lifted { had_heat: !heat.is_empty(), kept })
    }

    /// Whether any were taken off.
    pub fn is_any(&self) -> bool {
        self.had_heat || self.kept.is_some()
    }
}

/// What tracks need once a router that knows nothing of it has laid them: bridges where one layer on metal is not enough,
/// and copper that takes the heat of lights away, if there was some before or the board is new. What was
/// `lifted` comes back. Of `open` stays what is still open. `is_first` if the board had no copper before. Says whether anything has changed, and what there is to know about bridges.
pub fn after_routes(
    board: &mut Board, open: &mut Vec<Open>, fixed: &HashSet<NodeId>, is_first: bool, lifted: &Lifted, compute: &Compute,
    watch: &Watch,
) -> Result<(bool, Option<String>), EditError> {
    let is_metal = ecad_board::is_on_metal(&board.doc);
    let mut is_changed = lifted.is_any();
    let mut said = None;
    if is_metal && !open.is_empty() && !watch.is_stopped() {
        watch.begin("putting bridges where one layer is not enough");
        *open = bridge(board, open, fixed, compute, watch)?;
        said = told_of_jumpers(board, !open.is_empty());
        is_changed = true;
    }
    if let Some(kept) = &lifted.kept {
        board.edit("Route", |e| e.paste(kept).map(|_| ()))?;
    }
    if is_metal || is_first || lifted.had_heat {
        let roles = ecad_roles::Roles::of(board);
        if is_metal && is_first {
            is_changed |= crate::ground::add_ground(board, &roles)?;
        }
        is_changed |= crate::spread::add_heat_areas(board, &roles)? > 0;
    }
    Ok((is_changed, said))
}

/// What is still open, and the board then.
fn try_bridges(board: &Board, open: Vec<Open>, fixed: &HashSet<NodeId>, moved: f64, watch: &Watch) -> Result<(Vec<Open>, Board), EditError> {
    /// So many ways are looked for in all, for each connection that is open at the beginning, and at most.
    const TRIES: usize = 200;
    const MOST_TRIES: usize = 1000;
    /// Looking takes longer on a large grid, so there are fewer.
    const MOST_PLACES: usize = 20_000_000;
    let tries = MOST_TRIES.min(TRIES * open.len());
    let mut best = (open.clone(), board.clone());
    let mut left = VecDeque::from(open);
    let mut board = board.clone();
    let mut hops = 0;
    let mut work = 0;
    // Places that several want get dearer each time, so that one of them goes elsewhere in the end.
    let mut fought: Vec<u32> = Vec::new();
    let mut stuck: HashMap<NetId, u32> = HashMap::new();
    for _ in 0..tries {
        if work > MOST_PLACES {
            break;
        }
        let Some(o) = left.pop_front().filter(|_| !watch.is_stopped()) else { break };
        let rules = Rules::load(&board, &Places::new(&board));
        let is_last = match way(&board, &rules, &o, fixed, moved, &mut fought) {
            Next::Joined => true,
            Next::Nothing => {
                // Perhaps there is room once others have moved.
                left.push_back(o);
                *stuck.entry(o.net).or_default() += 1;
                work += fought.len();
                if left.iter().all(|l| stuck.get(&l.net).is_some_and(|&n| n > 4)) {
                    break;
                }
                continue;
            }
            Next::Found(found, is_last) => {
                stuck.clear();
                left.extend(take_away(&mut board, &found.away)?);
                found.add_to(&mut board, o.net)?;
                is_last
            }
        };
        work += fought.len();
        hops = if is_last { 0 } else { hops + 1 };
        if !is_last && hops < HOPS {
            left.push_front(o);
        } else if !is_last {
            hops = 0;
            left.push_back(o);
        }
        if is_last && left.len() < best.0.len() {
            best = (left.iter().copied().collect(), board.clone());
        }
    }
    let mut best = if left.is_empty() { (Vec::new(), board) } else { best };
    drop_loose(&mut best.1, fixed)?;
    Ok(best)
}

/// The pad of a bridge that a point lies in, and the other one.
fn over(board: &Board, p: Pt) -> Option<(NodeId, Pt)> {
    let own = board.footprints.iter().filter(|f| is_jumper(f));
    own.filter_map(|f| {
        let [a, b] = [f.pads.first()?.position, f.pads.get(1)?.position];
        let near = |q: Pt| q.distance_sq(p) < i128::from(MM / 2).pow(2);
        if near(a) { Some((f.node, b)) } else { near(b).then_some((f.node, a)) }
    }).next()
}

/// Takes tracks away together with those that would hang on nothing then, up to the next pad or fork, also over bridges.
/// Says what is open now.
fn take_away(board: &mut Board, tracks: &[NodeId]) -> Result<Vec<Open>, EditError> {
    let mut gone: HashSet<NodeId> = HashSet::new();
    let mut open = Vec::new();
    for &node in tracks {
        if gone.contains(&node) {
            continue;
        }
        let track = board.tracks.iter().find(|t| t.node == node).map(|t| (t.net, [t.start, t.end]));
        let bridge = || board.footprints.iter().find(|f| f.node == node && f.pads.len() == 2).map(|f| (f.pads[0].net, [f.pads[0].position, f.pads[1].position]));
        let Some((net, mut ends)) = track.or_else(bridge) else { continue };
        gone.insert(node);
        for end in &mut ends {
            loop {
                let on: Vec<_> = board.tracks.iter().filter(|t| t.net == net && !gone.contains(&t.node) && (t.start == *end || t.end == *end)).collect();
                if let Some((bridge, other)) = over(board, *end).filter(|b| !gone.contains(&b.0)) {
                    if on.is_empty() {
                        gone.insert(bridge);
                        *end = other;
                        continue;
                    }
                    break;
                }
                let is_in_pad = board.footprints.iter().flat_map(|f| &f.pads).any(|p| p.net == net && is_in(p, *end));
                let [one] = on[..] else { break };
                if is_in_pad {
                    break;
                }
                gone.insert(one.node);
                *end = if one.start == *end { one.end } else { one.start };
            }
        }
        open.push(Open { net, from: ends[0], to: ends[1], why: Why::NoRoom });
    }
    let gone: Vec<NodeId> = gone.into_iter().collect();
    board.edit("Move tracks aside", |e| e.delete(&gone))?;
    Ok(open)
}

/// Whether a point lies in the box of a pad.
fn is_in(p: &Pad, at: Pt) -> bool {
    let off = at - p.position;
    let off = ecad_poly::angle::turned(Vec2::new(off.x.into(), off.y.into()), -p.angle.0);
    let size = p.stack.on(Layer::F_CU).size;
    off.x.abs() <= f64::from(size.x) / 2.0 && off.y.abs() <= f64::from(size.y) / 2.0
}

/// The point of a line that is nearest to another one.
fn nearest(a: Pt, b: Pt, to: Pt) -> Pt {
    let of = |p: Pt| [f64::from(p.x - a.x), f64::from(p.y - a.y)];
    let ([x, y], [u, v]) = (of(b), of(to));
    let part = ((x * u + y * v) / (x * x + y * y).max(1.0)).clamp(0.0, 1.0);
    a + pt((x * part) as Nm, (y * part) as Nm)
}

/// Takes bridges away that lead nowhere, and what is left of the ways to them.
fn drop_loose(board: &mut Board, fixed: &HashSet<NodeId>) -> Result<(), EditError> {
    loop {
        let has_track = |p: &Pad| board.tracks.iter().any(|t| t.net == p.net && is_in(p, nearest(t.start, t.end, p.position)));
        let bridges = board.footprints.iter().filter(|f| is_jumper(f) && !fixed.contains(&f.node) && !f.pads.iter().all(has_track)).map(|f| f.node);
        let ends_there = |t: &Track, end: Pt| {
            let on_track = |o: &Track| o.node != t.node && o.net == t.net && o.layer == t.layer && nearest(o.start, o.end, end).distance(end) < f64::from(o.width + t.width) / 2.0;
            board.tracks.iter().any(on_track) || board.footprints.iter().flat_map(|f| &f.pads).any(|p| p.net == t.net && is_in(p, end))
        };
        let own = board.tracks.iter().filter(|t| t.mid.is_none() && !t.locked && !fixed.contains(&t.node));
        let stubs = own.filter(|t| !ends_there(t, t.start) || !ends_there(t, t.end)).map(|t| t.node);
        let loose: Vec<NodeId> = bridges.chain(stubs).collect();
        if loose.is_empty() {
            return Ok(());
        }
        board.edit("Remove bridges", |e| e.delete(&loose))?;
    }
}

/// Places of a grid that are taken.
#[derive(Clone)]
struct Map {
    from: Pt,
    step: f64,
    across: usize,
    down: usize,
    is_set: Vec<bool>,
}

impl Map {
    fn new(bounds: Rect, step: f64) -> Map {
        let (w, h) = bounds.size();
        let count = |v: i64| (v as f64 / step) as usize + 2;
        let (across, down) = (count(w.into()), count(h.into()));
        Map { from: bounds.min, step, across, down, is_set: vec![false; across * down] }
    }

    fn empty(&self) -> Map {
        Map { is_set: vec![false; self.is_set.len()], ..*self }
    }

    fn at(&self, i: usize) -> Pt {
        let place = |n: usize| (n as f64 * self.step).round() as Nm;
        self.from + pt(place(i % self.across), place(i / self.across))
    }

    /// Fills some areas. They may overlap.
    fn paint(&mut self, area: &PolySet) {
        let mut own = std::mem::take(&mut self.is_set);
        self.runs(area, |places| own[places].fill(true));
        self.is_set = own;
    }

    /// The places in some areas, row by row.
    fn runs(&self, area: &PolySet, mut each: impl FnMut(Range<usize>)) {
        for p in &area.polygons {
            let bounds = Rect::of(p.outline.iter().copied());
            let row = |y: Nm| (f64::from(y - self.from.y) / self.step).clamp(0.0, self.down as f64 - 1.0);
            for y in row(bounds.min.y).floor() as usize..=row(bounds.max.y).ceil() as usize {
                let height = self.at(y * self.across).y;
                let mut ends: Vec<i32> = p.rings().flat_map(|r| ring_crossings(r, height)).collect();
                ends.sort_unstable();
                for pair in ends.chunks_exact(2) {
                    let column = |x: Nm| f64::from(x - self.from.x) / self.step;
                    let (a, b) = (column(pair[0]).ceil().max(0.0), column(pair[1]).floor().min(self.across as f64 - 1.0));
                    if a <= b {
                        each(y * self.across + a as usize..y * self.across + b as usize + 1);
                    }
                }
            }
        }
    }

    fn turned_around(mut self) -> Map {
        self.is_set.iter_mut().for_each(|s| *s = !*s);
        self
    }

    /// How many are taken left of and above each place.
    fn sums(&self) -> Vec<u32> {
        let wide = self.across + 1;
        let mut out = vec![0; wide * (self.down + 1)];
        for y in 0..self.down {
            let mut row = 0;
            for x in 0..self.across {
                row += u32::from(self.is_set[y * self.across + x]);
                out[(y + 1) * wide + x + 1] = out[y * wide + x + 1] + row;
            }
        }
        out
    }
}

/// Whether a box around a place is free, `half` given in places of the grid.
fn is_free(sums: &[u32], map: &Map, x: i64, y: i64, half: [i64; 2]) -> bool {
    let (x0, y0, x1, y1) = (x - half[0], y - half[1], x + half[0] + 1, y + half[1] + 1);
    if x0 < 0 || y0 < 0 || x1 > map.across as i64 || y1 > map.down as i64 {
        return false;
    }
    let sum = |x: i64, y: i64| sums[y as usize * (map.across + 1) + x as usize];
    sum(x1, y1) + sum(x0, y0) == sum(x0, y1) + sum(x1, y0)
}

/// What is to be added.
#[derive(Default)]
struct Found {
    width: Nm,
    tracks: Vec<[Pt; 2]>,
    /// Which one, its middle, and its angle.
    part: Option<(usize, Pt, i32)>,
    /// Tracks that have to go for it.
    away: Vec<NodeId>,
}

enum Next {
    /// It is connected already.
    Joined,
    /// There is no way.
    Nothing,
    /// The way up to and with its first bridge, and whether that is all of it.
    Found(Found, bool),
}

/// The way for a connection. Tracks that are not `fixed` may be crossed for a price, which grows where this was `fought`
/// about before.
fn way(board: &Board, rules: &Rules, open: &Open, fixed: &HashSet<NodeId>, moved: f64, fought: &mut Vec<u32>) -> Next {
    let outlines = Outlines::new(board, rules);
    let contacts = Contacts::new(&outlines);
    let mut groups = Groups::new(contacts.items.len());
    for (i, links) in contacts.links.iter().enumerate() {
        links.iter().for_each(|&j| groups.join(i, j as usize));
    }
    // The pads of a bridge are joined inside it.
    let mut sides: HashMap<NodeId, usize> = HashMap::new();
    for (i, c) in contacts.items.iter().enumerate() {
        if let Item::Pad(f, _) = c.item
            && is_jumper(f)
            && let Some(other) = sides.insert(f.node, i)
        {
            groups.join(i, other);
        }
    }
    // The pieces that both ends belong to.
    let mut near = |p: Pt| {
        let own = (0..contacts.items.len()).filter(|&i| contacts.items[i].net == open.net);
        let away = |i: &usize| {
            let shape = outlines.shape(contacts.items[*i].item, Layer::F_CU);
            let b = shape.bounds();
            let off = |v: Nm, low: Nm, high: Nm| i64::from((low - v).max(v - high).max(0));
            if shape.contains(p) { -1 } else { off(p.x, b.min.x, b.max.x).pow(2) + off(p.y, b.min.y, b.max.y).pow(2) }
        };
        own.min_by_key(away).map(|i| groups.of(i))
    };
    let (Some(from), Some(to)) = (near(open.from), near(open.to)) else { return Next::Nothing };
    if from == to {
        return Next::Joined;
    }
    let piece = |groups: &mut Groups, of: usize| -> Vec<Item> {
        let all = contacts.items.iter().enumerate().filter(|(_, c)| c.net == open.net && c.has_layer(Layer::F_CU));
        all.filter(|(i, _)| groups.of(*i) == of).map(|(_, c)| c.item).collect()
    };
    let ends = [piece(&mut groups, from), piece(&mut groups, to)];
    let usual = rules.net_class(open.net).get(Size::TrackWidth).unwrap_or(200_000);
    let least = rules.minimums(Kind::TrackWidth).into_iter().max().unwrap_or(usual).min(usual);
    let site = Site { board, rules, outlines: &outlines, contacts: &contacts, fixed, moved };
    let found = [usual, least].iter().find_map(|&w| search(&site, open.net, &ends, w, fought));
    found.map_or(Next::Nothing, |(found, is_last)| Next::Found(found, is_last))
}

struct Site<'a> {
    board: &'a Board,
    rules: &'a Rules,
    outlines: &'a Outlines<'a>,
    contacts: &'a Contacts<'a>,
    fixed: &'a HashSet<NodeId>,
    /// Moving tracks of a net aside is worth so much of a way, in millimetres.
    moved: f64,
}

fn search(site: &Site, net: NetId, ends: &[Vec<Item>; 2], width: Nm, fought: &mut Vec<u32>) -> Option<(Found, bool)> {
    /// How much of the price for moving a track each place costs more after each fight about it, and how far around.
    const DEARER: f64 = 0.02;
    const NEAR: f64 = 200_000.0;
    let &Site { board, rules, outlines, contacts, fixed, moved } = site;
    const F: Layer = Layer::F_CU;
    let places = Places::new(board);
    let checker = rules.on(board, &places);
    let area = board_area(board, CURVES).area;
    let bounds = area.bounds();
    let (w, h) = bounds.size();
    let step = STEP.max((w as f64 * h as f64 / MOST).sqrt());
    let own = *ends[0].iter().find(|i| matches!(i, Item::Pad(..))).or(ends[0].first())?;
    let ask = |kind, other: Item<'_>| -> Nm { checker.eval(kind, own, Some(other), Some(F)).and_then(|l| l.range.min).unwrap_or(0) };

    // Where the middle of a track may not be, where pads may not be, and where no other part may stand.
    let slack = (step / 2.0) as Nm;
    let mut stops = Map::new(bounds, step);
    let mut pads = stops.clone();
    let mut parts = stops.clone();
    let edge = checker.eval(Kind::EdgeClearance, own, Some(Item::Board), Some(F)).and_then(|l| l.range.min);
    let edge = edge.or_else(|| rules.worst(Kind::EdgeClearance)).unwrap_or(0).max(200_000);
    for (map, by) in [(&mut stops, edge + width / 2 + 10_000), (&mut pads, edge + slack), (&mut parts, 0)] {
        let mut inside = area.clone();
        inside.inflate(-by, Corners::RoundAll, CURVES);
        let mut free = Map::new(bounds, step);
        free.paint(&inside);
        map.is_set = free.turned_around().is_set;
    }
    let can_move = |i: Item| match i {
        Item::Track(t) => !t.locked && !fixed.contains(&t.node),
        Item::Pad(f, _) => is_jumper(f) && !f.locked && !fixed.contains(&f.node),
        _ => false,
    };
    let mut keep_off = |shape: &dyn Fn(Nm) -> PolySet, gap: Nm| {
        stops.paint(&shape(gap + width / 2 + 10_000));
        pads.paint(&shape(gap + slack));
    };
    for c in contacts.items.iter().filter(|c| c.net != net || c.net == NetId::NONE) {
        if c.has_layer(F) && !can_move(c.item) {
            keep_off(&|grow| outlines.polygons(c.item, F, grow, Fit::Outside), ask(Kind::Clearance, c.item));
        }
    }
    for f in &board.footprints {
        for p in f.pads.iter().filter(|p| p.drill.is_some()) {
            let item = Item::Pad(f, p);
            let Some((line, wide)) = hole(item) else { continue };
            let gap = ask(Kind::HoleClearance, item).max(ask(Kind::Clearance, item));
            let round = |grow| ecad_poly::oval(line.a, line.b, wide + 2 * grow, CURVES, Fit::Outside);
            keep_off(&round, gap);
            parts.paint(&round(0));
        }
        let room = courtyard(f, Layer::F_COURTYARD);
        if room.is_good && !room.area.is_empty() {
            parts.paint(&room.area);
        } else {
            f.pads.iter().filter(|p| p.layers.contains(F)).for_each(|p| parts.paint(&outlines.polygons(Item::Pad(f, p), F, slack, Fit::Outside)));
        }
    }
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones)).filter(|z| z.layers.contains(F));
    for (z, k) in zones.filter_map(|z| Some((z, z.keepout.as_ref()?))) {
        let mut own = PolySet::new();
        z.outline.iter().take(1).for_each(|c| own.push(ring_of(c)));
        if k.tracks {
            stops.paint(&own);
        }
        if k.pads || k.copper {
            pads.paint(&own);
        }
        if k.footprints {
            parts.paint(&own);
        }
    }

    // What tracks cost that would have to move, for each place that a track or a pad would take from them.
    let mut soft = vec![0u32; stops.is_set.len()];
    let mut soft_pads = stops.empty();
    let mut others = Vec::new();
    for c in contacts.items.iter().filter(|c| c.net != net && c.has_layer(F) && can_move(c.item)) {
        let gap = ask(Kind::Clearance, c.item);
        // The way leads over about so many of its places.
        let wide = f64::from(2 * gap + 2 * width) / step;
        let price = (10.0 * moved * f64::from(MM) / step / wide) as u32;
        let near = outlines.polygons(c.item, F, gap + width / 2 + 10_000, Fit::Outside);
        stops.runs(&near, |places| soft[places].iter_mut().for_each(|s| *s = price.max(*s)));
        soft_pads.paint(&outlines.polygons(c.item, F, gap + slack, Fit::Outside));
        match c.item {
            Item::Track(t) => others.push((t.node, c.item, gap)),
            Item::Pad(f, _) => others.push((f.node, c.item, gap)),
            _ => {}
        }
    }

    let paint = |items: &[Item]| {
        let mut map = Map::new(bounds, step);
        items.iter().for_each(|i| map.paint(&outlines.polygons(*i, F, 0, Fit::Outside)));
        map.is_set.iter_mut().zip(&stops.is_set).for_each(|(s, stop)| *s &= !stop);
        map
    };
    let [start, goal] = [paint(&ends[0]), paint(&ends[1])];
    let (pad_sums, part_sums, soft_sums) = (pads.sums(), parts.sums(), soft_pads.sums());
    let under_pads = (10.0 * moved * f64::from(MM) / step) as u32;
    let hops = hops(step, width);

    fought.resize(soft.len(), 0);

    // The shortest way, hops included. `came` holds the place before, and the hop from there, if it was one.
    let across = stops.across as i64;
    let target = goal.is_set.iter().enumerate().filter(|(_, s)| **s).map(|(i, _)| [i as i64 % across, i as i64 / across]);
    let target = target.fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, [x, y]| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]);
    if target[0] > target[2] {
        return None;
    }
    let left = |x: i64, y: i64| -> u32 {
        let (dx, dy) = ((target[0] - x).max(x - target[2]).max(0), (target[1] - y).max(y - target[3]).max(0));
        (10 * dx.max(dy) + 4 * dx.min(dy)) as u32
    };
    let mut cost = vec![u32::MAX; stops.is_set.len()];
    let mut came = vec![(u32::MAX, u8::MAX); stops.is_set.len()];
    let mut heap = BinaryHeap::new();
    for i in (0..start.is_set.len()).filter(|&i| start.is_set[i]) {
        cost[i] = 0;
        heap.push(Reverse((left(i as i64 % across, i as i64 / across), i as u32)));
    }
    let mut end = None;
    while let Some(Reverse((guess, i))) = heap.pop() {
        let (x, y) = (i64::from(i) % across, i64::from(i) / across);
        let now = cost[i as usize];
        if guess > now + left(x, y) {
            continue;
        }
        if goal.is_set[i as usize] {
            end = Some(i as usize);
            break;
        }
        let mut go = |x: i64, y: i64, more: u32, hop: u8| {
            if x < 0 || y < 0 || x >= across || y >= stops.down as i64 {
                return;
            }
            let to = (y * across + x) as usize;
            let more = more + soft[to] + fought[to];
            if stops.is_set[to] || cost[to] <= now + more {
                return;
            }
            cost[to] = now + more;
            came[to] = (i, hop);
            heap.push(Reverse((cost[to] + left(x, y), to as u32)));
        };
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            go(x + dx, y + dy, 10, u8::MAX);
        }
        for (dx, dy) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
            go(x + dx, y + dy, 14, u8::MAX);
        }
        for (n, hop) in hops.iter().enumerate() {
            let (tx, ty) = (x + hop.by[0], y + hop.by[1]);
            let (mx, my) = (x + hop.by[0] / 2, y + hop.by[1] / 2);
            if hop.pad.fits(&pad_sums, &pads, x, y) && hop.pad.fits(&pad_sums, &pads, tx, ty) && hop.room.fits(&part_sums, &parts, mx, my) {
                let on = [[x, y], [tx, ty]].iter().filter(|p| !hop.pad.fits(&soft_sums, &soft_pads, p[0], p[1])).count();
                go(tx, ty, hop.price + on as u32 * under_pads, n as u8);
            }
        }
    }

    let mut chain = vec![(end?, u8::MAX)];
    while let (before, hop) = came[chain.last()?.0] && before != u32::MAX {
        chain.last_mut()?.1 = hop;
        chain.push((before as usize, u8::MAX));
    }
    chain.reverse();
    // Now each has the hop that led to it.
    let first = chain.iter().position(|c| c.1 != u8::MAX);
    let run: Vec<usize> = chain[..first.unwrap_or(chain.len())].iter().map(|c| c.0).collect();
    let mut found = Found { width, tracks: pulled(&run, &stops, &soft), ..Found::default() };
    let mut pads_at: Vec<Pt> = Vec::new();
    if let Some(n) = first {
        let hop = &hops[chain[n].1 as usize];
        let (a, b) = (stops.at(chain[n - 1].0), stops.at(chain[n].0));
        found.part = Some((hop.which, pt((a.x + b.x) / 2, (a.y + b.y) / 2), hop.angle));
        let at = |i: usize, p: &[i64; 2]| stops.at(((i as i64 / across + p[1]) * across + i as i64 % across + p[0]) as usize);
        pads_at = [n - 1, n].iter().flat_map(|&k| hop.pad.points.iter().map(move |p| (k, p))).map(|(k, p)| at(chain[k].0, p)).collect();
    }
    let is_hit = |item: Item, gap: Nm| {
        let near = outlines.polygons(item, F, gap + width / 2, Fit::Outside);
        let bounds = near.bounds();
        let lines = found.tracks.iter().any(|[a, b]| places_on(*a, *b, step).any(|p| bounds.contains(p) && near.contains(p)));
        let near = outlines.polygons(item, F, gap, Fit::Outside);
        lines || pads_at.iter().any(|&p| near.contains(p))
    };
    found.away = others.iter().filter(|(_, item, gap)| is_hit(*item, *gap)).map(|o| o.0).collect();
    // What was fought about: where the way leads over what others have, and around there.
    let dearer = (DEARER * f64::from(under_pads)).max(10.0) as u32;
    let around = (NEAR / step) as i64;
    for &(i, hop) in &chain {
        let half = if hop == u8::MAX { [around, around] } else { hops[hop as usize].pad.half };
        if soft[i] == 0 && hop == u8::MAX {
            continue;
        }
        let (x, y) = (i as i64 % across, i as i64 / across);
        for y in (y - half[1]).max(0)..=(y + half[1]).min(stops.down as i64 - 1) {
            for x in (x - half[0]).max(0)..=(x + half[0]).min(across - 1) {
                let place = &mut fought[(y * across + x) as usize];
                if soft_pads.is_set[(y * across + x) as usize] {
                    *place = (*place + dearer).min(under_pads);
                }
            }
        }
    }
    // What comes behind the bridge is looked for again, with the bridge there.
    Some((found, first.is_none()))
}

/// Points along a line, not farther from each other than half a step.
fn places_on(a: Pt, b: Pt, step: f64) -> impl Iterator<Item = Pt> {
    let count = (a.distance(b) / step * 2.0).ceil().max(1.0) as i32;
    let part = move |from: Nm, to: Nm, n: i32| from + (f64::from(to - from) * f64::from(n) / f64::from(count)).round() as Nm;
    (0..=count).map(move |n| pt(part(a.x, b.x, n), part(a.y, b.y, n)))
}

struct Hop {
    which: usize,
    by: [i64; 2],
    /// How the part lies then.
    angle: i32,
    pad: Print,
    room: Print,
    price: u32,
}

/// A rectangle that may lie at 45 degrees, in places of the grid from its middle.
struct Print {
    /// Of the upright box around it, and of one that lies within it.
    half: [i64; 2],
    inner: [i64; 2],
    /// Its edge, and some places within. Nothing that keeps a distance to it is small enough to lie between them.
    points: Vec<[i64; 2]>,
    is_aslant: bool,
}

impl Print {
    /// Half the size is given in micrometres.
    fn new(half: [i32; 2], angle: i32, step: f64) -> Print {
        const WITHIN: f64 = 6.0;
        let half = half.map(|v| (f64::from(v) * 1000.0 / step).ceil());
        let turned = |x: f64, y: f64| ecad_poly::angle::turned(Vec2::new(x, y), f64::from(angle));
        let line = |half: f64, by: f64| {
            let count = (2.0 * half / by).ceil();
            (0..=count as i32).map(move |i| half * (2.0 * f64::from(i) / count - 1.0))
        };
        let edge = line(half[0], 2.0).flat_map(|x| [[x, -half[1]], [x, half[1]]]);
        let sides = line(half[1], 2.0).flat_map(|y| [[-half[0], y], [half[0], y]]);
        let within = line(half[0], WITHIN).flat_map(|x| line(half[1], WITHIN).map(move |y| [x, y]));
        let all = edge.chain(sides).chain(within).map(|[x, y]| turned(x, y));
        let points: Vec<[i64; 2]> = all.map(|p| [p.x.round() as i64, p.y.round() as i64]).collect();
        let most = |k: usize| points.iter().map(|p| p[k].abs()).max().unwrap_or(0);
        let is_aslant = angle % 90 != 0;
        let least = (half[0].min(half[1]) / std::f64::consts::SQRT_2) as i64;
        Print { half: [most(0), most(1)], inner: [least, least], is_aslant, points }
    }

    /// Whether its places are free when its middle is here.
    fn fits(&self, sums: &[u32], map: &Map, x: i64, y: i64) -> bool {
        if is_free(sums, map, x, y, self.half) {
            return true;
        }
        let is_set = |p: &[i64; 2]| {
            let (x, y) = (x + p[0], y + p[1]);
            x < 0 || y < 0 || x >= map.across as i64 || y >= map.down as i64 || map.is_set[(y * map.across as i64 + x) as usize]
        };
        self.is_aslant && is_free(sums, map, x, y, self.inner) && !self.points.iter().any(is_set)
    }
}

fn hops(step: f64, width: Nm) -> Vec<Hop> {
    const WAYS: [([i64; 2], i32); 4] = [([1, 0], 0), ([0, -1], 90), ([1, -1], 45), ([-1, -1], 135)];
    let all = BRIDGES.iter().enumerate().skip(usize::from(width > THIN)).flat_map(|(which, b)| {
        WAYS.into_iter().flat_map(|w| [1, -1].map(|s| (w.0.map(|v| v * s), w.1))).map(move |(way, angle)| {
            let length = f64::from(b.reach) * 2000.0 / step;
            let far = (length / if angle % 90 == 0 { 1.0 } else { std::f64::consts::SQRT_2 }).round() as i64;
            let price = (10.0 * (length + b.price * f64::from(MM) / step)) as u32;
            let pad = Print::new(b.pad.map(|v| v / 2), angle, step);
            Hop { which, by: way.map(|v| v * far), angle, pad, room: Print::new(b.room, angle, step), price }
        })
    });
    all.collect()
}

/// A way over the grid as few tracks, each straight or at 45 degrees.
fn pulled(run: &[usize], stops: &Map, soft: &[u32]) -> Vec<[Pt; 2]> {
    let mut is_on_way = vec![false; soft.len()];
    run.iter().for_each(|&i| is_on_way[i] = true);
    let place = |i: usize| [(i % stops.across) as i64, (i / stops.across) as i64];
    let is_clear = |a: [i64; 2], b: [i64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let way = [dx.signum(), dy.signum()];
        (0..=dx.abs().max(dy.abs())).all(|n| {
            let i = (((a[1] + way[1] * n) * stops.across as i64 + a[0] + way[0] * n)) as usize;
            // Tracks move only where the way leads over them already.
            !stops.is_set[i] && (soft[i] == 0 || is_on_way[i])
        })
    };
    // Two pieces at most: first aslant, then straight, or the other way around.
    let bends = |a: [i64; 2], b: [i64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let both = dx.abs().min(dy.abs());
        let slant = [dx.signum() * both, dy.signum() * both];
        [[a[0] + slant[0], a[1] + slant[1]], [b[0] - slant[0], b[1] - slant[1]]]
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at + 1 < run.len() {
        let a = place(run[at]);
        // The farthest of its places that such a pair leads to.
        let mut next = (at + 1, place(run[at + 1]));
        for (n, &i) in run.iter().enumerate().skip(at + 2).rev() {
            let b = place(i);
            if let Some(bend) = bends(a, b).into_iter().find(|&m| is_clear(a, m) && is_clear(m, b)) {
                next = (n, bend);
                break;
            }
        }
        let point = |p: [i64; 2]| stops.at((p[1] * stops.across as i64 + p[0]) as usize);
        let b = place(run[next.0]);
        out.extend([[a, next.1], [next.1, b]].into_iter().filter(|t| t[0] != t[1]).map(|t| t.map(point)));
        at = next.0;
    }
    out
}

impl Found {
    fn add_to(&self, board: &mut Board, net: NetId) -> Result<(), EditError> {
        let name = board.nets[net.0 as usize].clone();
        let taken: HashSet<String> = board.footprints.iter().map(|f| f.reference().to_owned()).collect();
        let free = (1..).map(|n| format!("JP{n}")).find(|n| !taken.contains(n)).unwrap_or_default();
        let mm = |p: Pt| format!("{} {}", format_mm(p.x), format_mm(p.y));
        board.edit("Bridge of 0 ohm", |e| {
            for [a, b] in &self.tracks {
                let text = format!("(segment (start {}) (end {}) (width {}) (layer \"F.Cu\") (net 0))", mm(*a), mm(*b), format_mm(self.width));
                let node = e.add(&text)?;
                e.set_net(node, &name)?;
            }
            if let Some((which, at, angle)) = self.part {
                let node = e.add(&footprint(&BRIDGES[which], &free, at, angle))?;
                let pads: Vec<NodeId> = e.board().doc.find_all(node, "pad").collect();
                pads.into_iter().try_for_each(|p| e.set_net(p, &name))?;
            }
            Ok(())
        })
    }
}

/// Both pads have the same number, and the file says that they are joined inside, so KiCad knows it as well.
fn footprint(b: &Bridge, name: &str, at: Pt, turn: i32) -> String {
    let mm = |v: i32| f64::from(v) / 1000.0;
    let [x, y] = b.room.map(mm);
    let [w, h] = b.pad.map(mm);
    let words = "(effects (font (size 1 1) (thickness 0.15)))";
    let pad = |side: f64| {
        format!(
            "(pad \"1\" smd roundrect (at {} 0 {turn}) (size {w} {h}) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio 0.2))",
            side * mm(b.reach)
        )
    };
    let lines: String = [-1.0, 1.0]
        .map(|s| {
            let (a, y) = (mm(b.reach) - w / 2.0 - 0.2, s * (h / 2.0 + 0.04).min(y - 0.2));
            format!("(fp_line (start {} {y}) (end {a} {y}) (stroke (width 0.12) (type solid)) (layer \"F.SilkS\"))", -a)
        })
        .concat();
    format!(
        "(footprint \"{NAME}{}\" (layer \"F.Cu\") (at {} {} {turn}) (descr \"Resistor of 0 ohm that leads over other tracks\")
        (property \"Reference\" \"{name}\" (at 0 {} {turn}) (layer \"F.SilkS\") {words})
        (property \"Value\" \"0\" (at 0 {} {turn}) (layer \"F.Fab\") {words})
        (attr smd board_only) (duplicate_pad_numbers_are_jumpers yes) {lines}
        (fp_rect (start -{x} -{y}) (end {x} {y}) (stroke (width 0.05) (type solid)) (fill no) (layer \"F.CrtYd\"))
        {}{} (embedded_fonts no)
        (model \"${{KICAD9_3DMODEL_DIR}}/Resistor_SMD.3dshapes/R_{}.step\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))",
        b.name, format_mm(at.x), format_mm(at.y), -y - 0.7, y + 0.7, pad(-1.0), pad(1.0), b.name
    )
}

/// What to say about them, and what else one could do. `is_open` if some connections are still missing.
pub fn told_of_jumpers(board: &Board, is_open: bool) -> Option<String> {
    const TWO: &str = "Two layers would do without: on aluminium few factories make them (PCBWay does, the price is on asking), \
                       as a usual board every factory does for little money, but that takes heat away far worse";
    if !ecad_board::is_on_metal(&board.doc) {
        return None;
    }
    let names = jumpers(board);
    if is_open {
        return Some(format!("One layer is not enough here, also not with bridges of 0 Ω. {TWO}"));
    }
    let text = format!(
        "{} of 0 Ω ({}) {} over other tracks, as one layer is not enough. Usual ones carry 1 A in the size 0603 and 2 A in 1206 and 2512. {TWO}",
        crate::doubts::count(names.len(), "bridge", "bridges"),
        names.join(", "),
        if names.len() == 1 { "leads" } else { "lead" }
    );
    (!names.is_empty()).then_some(text)
}
