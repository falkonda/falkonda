//! Leads the balls of large chips out before anything else is routed: each gets a short track to a via of its own between
//! four balls, all on the same side of their balls, so that straight lanes stay free between the vias.
//!
//! The search for ways finds this pattern only by accident, as each via for itself looks just as good beside it.

use crate::solid::point_to_side;
use crate::{Copper, NewTrack, NewVia};
use crate::balls::Site;
use crate::task::{Pin, Task};
use crate::world::{Piece, World};
use ecad_board::{Board, Layer, NetId};


use ecad_geom::{Pt, Vec2};

use std::collections::{HashMap, HashSet, VecDeque};

/// A ball that needs a way down.
struct Ball {
    pin: u32,
    net: u32,
    /// Those that need it most come first.
    turn: (usize, i64),
    /// The places around it that it could take, and how bad each is.
    ways: Vec<(usize, i64)>,
    /// Whether a ball of its net beside it gets out by itself.
    is_joined: bool,
}

/// A way that was found to be free.
struct Way {
    track: Piece,
    via: Piece,
}

/// How many tracks go between two neighbours that leave so much room.
fn lanes(room: f64, width: f64, gap: f64) -> usize {
    (((room - gap) / (width + gap)) + 1e-6).floor().max(0.0) as usize
}

struct Fan<'a> {
    task: &'a Task,
    world: World<'a>,
}

impl Fan<'_> {
    /// The short track and the via for a ball at one of the places around it, if both fit.
    fn way(&self, pin: &Pin, site: &Site) -> Option<Way> {
        let net = &self.task.nets[pin.net as usize];
        let class = self.task.classes.get(net.class)?;
        let via = class.small_via.unwrap_or(class.via);
        let all = if self.task.layers.len() < 32 { (1u32 << self.task.layers.len()) - 1 } else { u32::MAX };
        let via = Piece { net: pin.net, layers: all, a: site.at, b: site.at, half: via.width / 2.0, drill: via.drill };
        if !self.world.fits(&via) {
            return None;
        }
        self.track(pin, site.at, site.balls).map(|track| Way { track, via })
    }

    /// The widest track that fits from a ball to somewhere.
    fn track(&self, pin: &Pin, to: Vec2, layers: u32) -> Option<Piece> {
        let net = &self.task.nets[pin.net as usize];
        let layer = (layers & pin.layers()).trailing_zeros() as usize;
        let neck = net.neck.get(layer).copied().unwrap_or(net.width[layer]);
        let wide = net.width[layer].min(pin.width);
        let tracks = [wide, (wide + neck) / 2.0, neck].map(|w| Piece { net: pin.net, layers: 1 << layer, a: pin.center, b: to, half: w / 2.0, drill: 0.0 });
        tracks.into_iter().find(|t| self.world.fits(t))
    }
}

/// Gives as many balls as possible a place of their own, or one beside them that another ball of their net has. The sum of what is
/// bad is as small as it gets. `count` is the number of places.
fn share(balls: &[Ball], count: usize) -> Vec<Option<usize>> {
    /// How bad it is to have none of its own.
    const SHARED: i64 = 25;
    #[derive(Clone, Copy)]
    enum End {
        Free(usize),
        Shared(usize, usize),
        Joined(usize),
    }
    let mut owner: Vec<Option<usize>> = vec![None; count];
    // Those that two balls have stay where they are.
    let mut is_shared = vec![false; count];
    let mut has: Vec<Option<usize>> = vec![None; balls.len()];
    let cost = |ball: usize, place: usize| balls[ball].ways.iter().find(|w| w.0 == place).map_or(0, |w| w.1);
    for first in 0..balls.len() {
        // The cheapest chain of balls that each move to another place, until one is free or can be shared.
        let mut best: HashMap<usize, (i64, usize)> = HashMap::new();
        let mut open = VecDeque::from([(first, 0i64)]);
        let mut end: Option<(i64, End)> = None;
        let chain = |best: &HashMap<usize, (i64, usize)>, has: &[Option<usize>], ball: usize| {
            let mut places = Vec::new();
            let mut ball = ball;
            while let Some(place) = has[ball].filter(|p| !places.contains(p)) {
                places.push(place);
                ball = best[&place].1;
            }
            places
        };
        while let Some((ball, so_far)) = open.pop_front() {
            if has[ball].is_some_and(|p| best.get(&p).is_none_or(|b| b.0 - cost(ball, p) < so_far)) {
                continue;
            }
            if balls[ball].is_joined && end.is_none_or(|e| so_far + SHARED < e.0) {
                end = Some((so_far + SHARED, End::Joined(ball)));
            }
            for &(place, bad) in &balls[ball].ways {
                let sum = so_far + bad;
                if Some(place) == has[ball] {
                    continue;
                }
                if let Some(other) = owner[place] && balls[other].net == balls[ball].net {
                    let sum = sum + SHARED;
                    if end.is_none_or(|e| sum < e.0) && !chain(&best, &has, ball).contains(&place) {
                        end = Some((sum, End::Shared(place, ball)));
                    }
                }
                if is_shared[place] || best.get(&place).is_some_and(|b| b.0 <= sum) {
                    continue;
                }
                best.insert(place, (sum, ball));
                match owner[place] {
                    Some(next) => open.push_back((next, sum - cost(next, place))),
                    None if end.is_none_or(|e| sum < e.0) => end = Some((sum, End::Free(place))),
                    None => {}
                }
            }
        }
        let mut at = match end.map(|e| e.1) {
            None => continue,
            Some(End::Free(place)) => Some(place),
            Some(End::Joined(ball)) => has[ball].take(),
            Some(End::Shared(place, ball)) => {
                is_shared[place] = true;
                has[ball].replace(place)
            }
        };
        while let Some(place) = at {
            let ball = best[&place].1;
            owner[place] = Some(ball);
            at = has[ball].replace(place);
        }
    }
    has
}

/// Says of the vias in a task that lead balls out where their tracks are.
pub fn mark(task: &mut Task, led: &Copper) {
    let mut home: HashMap<Pt, u32> = HashMap::new();
    for t in &led.tracks {
        let layer = task.layers.iter().position(|l| *l == t.layer).map_or(0, |l| 1 << l);
        [t.a, t.b].iter().for_each(|&p| *home.entry(p).or_default() |= layer);
    }
    let vias: HashSet<(u32, Pt)> = led.vias.iter().map(|v| (v.net.0, v.at)).collect();
    for i in 0..task.pins.len() {
        let (net, at) = (task.on_board(task.pins[i].net), task.pins[i].center.round());
        if !task.pins[i].is_pad && task.pins[i].layers().count_ones() > 1 && vias.contains(&(net, at)) {
            task.pins[i].home = home.get(&at).copied().unwrap_or(0);
        }
    }
}

/// Takes away the vias of `first` from all copper that is new on a board if no second layer uses them, and the tracks that lead to
/// them only. Gives how many there were.
pub fn drop_idle(board: &Board, copper: &mut Copper, first: &[NewVia]) -> usize {
    let first: HashSet<(NetId, Pt)> = first.iter().map(|v| (v.net, v.at)).collect();
    let has_plane: HashSet<NetId> = board.zones.iter().map(|z| z.net).collect();
    let mut tracks: HashMap<NetId, Vec<&NewTrack>> = HashMap::new();
    copper.tracks.iter().for_each(|t| tracks.entry(t.net).or_default().push(t));
    let touching = |v: &NewVia| -> Vec<Layer> { tracks.get(&v.net).into_iter().flatten().filter(|t| point_to_side(v.at.vec(), t.a.vec(), t.b.vec()) < (v.width + t.width) as f64 / 2.0).map(|t| t.layer).collect() };
    let is_idle = |v: &NewVia| first.contains(&(v.net, v.at)) && !has_plane.contains(&v.net) && touching(v).into_iter().collect::<HashSet<_>>().len() < 2;
    let idle: HashMap<Pt, usize> = copper.vias.iter().filter(|v| is_idle(v)).map(|v| (v.at, touching(v).len())).collect();
    copper.vias.retain(|v| !idle.contains_key(&v.at));
    copper.tracks.retain(|t| ![t.a, t.b].iter().any(|p| idle.get(p) == Some(&1)));
    idle.len()
}

/// Short tracks and vias for the balls of all chips that have [places](Site) for them.
pub fn lead_out(task: &Task) -> Copper {
    let mut copper = Copper::default();
    if task.sites.is_empty() {
        return copper;
    }
    let mut fan = Fan { task, world: World::new(task) };
    fan.world.may_touch_own = true;
    for chip in 0..task.sites.last().map_or(0, |s| s.chip + 1) {
        let sites: Vec<&Site> = task.sites.iter().filter(|s| s.chip == chip).collect();
        if let Some(chip) = Chip::new(task, sites) {
            fan.lead(&chip, &mut copper);
        }
    }
    copper
}

/// The balls of a chip and the places between them.
struct Chip<'a> {
    task: &'a Task,
    sites: Vec<&'a Site>,
    pitch: f64,
    /// Those of the balls.
    layers: u32,
    /// Each with the places around it.
    balls: Vec<(u32, Vec<usize>)>,
    middle: Vec2,
    /// Along the rows of balls.
    along: Vec2,
    /// From the middle to the rim.
    far: Vec2,
}

impl<'a> Chip<'a> {
    fn new(task: &'a Task, sites: Vec<&'a Site>) -> Option<Chip<'a>> {
        let (pitch, layers) = (sites.first()?.pitch, sites[0].balls);
        let along = sites.iter().map(|s| s.at - sites[0].at).find(|d| (0.95..1.05).contains(&(d.length() / pitch)))?;
        let key = |v: Vec2| ((v.x / pitch).floor() as i64, (v.y / pitch).floor() as i64);
        let mut near: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        sites.iter().enumerate().for_each(|(i, s)| near.entry(key(s.at)).or_default().push(i));
        let around = |v: Vec2| {
            let (x, y) = key(v);
            let cells = (-1..=1).flat_map(move |i| (-1..=1).map(move |k| (x + i, y + k)));
            let all = cells.filter_map(|c| near.get(&c)).flatten().copied();
            all.filter(|&s| (0.65..0.76).contains(&((sites[s].at - v).length() / pitch))).collect::<Vec<_>>()
        };
        let is_ball = |p: &Pin| p.is_pad && p.layers().count_ones() == 1 && p.layers() & layers != 0;
        let all = (0..).zip(&task.pins).filter(|p| is_ball(p.1)).map(|(i, p)| (i, around(p.center)));
        let balls: Vec<(u32, Vec<usize>)> = all.filter(|b| !b.1.is_empty()).collect();
        let at = || balls.iter().map(|b| task.pins[b.0 as usize].center);
        let middle = at().fold(Vec2::default(), |sum, p| sum + p).scaled(1.0 / balls.len().max(1) as f64);
        let mut chip = Chip { task, pitch, layers, middle, along: along.scaled(1.0 / along.length()), far: Vec2::default(), balls: Vec::new(), sites };
        chip.far = at().map(|p| chip.turned(p - middle)).fold(Vec2::default(), |m, v| Vec2::new(m.x.max(v.x.abs()), m.y.max(v.y.abs())));
        chip.balls = balls;
        Some(chip)
    }

    /// As if the chip stood straight.
    fn turned(&self, v: Vec2) -> Vec2 {
        let u = self.along;
        Vec2::new(v.x * u.x + v.y * u.y, v.y * u.x - v.x * u.y)
    }

    /// Counts the rows from the rim.
    fn row(&self, at: Vec2) -> usize {
        let from = self.turned(at - self.middle);
        (((self.far.x - from.x.abs()).min(self.far.y - from.y.abs())) / self.pitch).round() as usize
    }

    fn is_beside(&self, a: &Pin, b: &Pin) -> bool {
        (0.95..1.05).contains(&((a.center - b.center).length() / self.pitch))
    }

    /// Whether a ball of the same net beside it is at the rim.
    fn is_beside_rim(&self, pin: &Pin) -> bool {
        let others = self.task.nets[pin.net as usize].pins.iter().map(|&p| &self.task.pins[p as usize]);
        others.filter(|p| p.is_pad && p.layers() == pin.layers()).any(|p| self.is_beside(p, pin) && self.row(p.center) == 0)
    }

    /// How bad it is to lead a ball to a place: best goes outwards, and in the middle all to the same side.
    fn price(&self, pin: &Pin, site: usize) -> i64 {
        let (from, to) = (self.turned(pin.center - self.middle), self.turned(self.sites[site].at - pin.center));
        [(from.x, to.x), (from.y, to.y)].into_iter().filter(|(from, to)| (*from >= 0.0) != (*to >= 0.0)).count() as i64 * 10
    }
}

impl Fan<'_> {
    /// Leads the balls of a chip out, except for those at its rim: they get away on their own layer.
    fn lead(&mut self, chip: &Chip<'_>, copper: &mut Copper) {
        /// How bad it is to have no via, but only a place where its track can pass.
        const PASSES: i64 = 15;
        let task = self.task;
        let mut balls = Vec::new();
        let mut led: Vec<(u32, Vec2)> = Vec::new();
        for (i, around) in &chip.balls {
            let pin = &task.pins[*i as usize];
            let net = &task.nets[pin.net as usize];
            let row = chip.row(pin.center);
            if row == 0 {
                led.push((pin.net, pin.center));
                continue;
            }
            let is_joined = || net.pins.iter().all(|&p| task.pins[p as usize].group == pin.group);
            let mut vias = net.pins.iter().map(|&p| &task.pins[p as usize]).filter(|p| p.layers().count_ones() > 1);
            if pin.net == 0 || is_joined() || vias.clone().any(|p| p.group == pin.group) {
                continue;
            }
            // A via that is there already.
            let there = vias.find(|p| (p.center - pin.center).length() < 0.8 * chip.pitch);
            if let Some(track) = there.and_then(|p| self.track(pin, p.center, chip.layers)) {
                self.put(track, copper);
                continue;
            }
            let gap = task.gap_at([net.class; 2], chip.layers, pin.center).track;
            let can_pass = net.planes.is_empty() && row <= lanes(chip.pitch - pin.width, net.neck[chip.layers.trailing_zeros() as usize], gap);
            let way = |&s: &usize| {
                if self.way(pin, chip.sites[s]).is_some() {
                    Some((s, chip.price(pin, s)))
                } else {
                    (can_pass && self.track(pin, chip.sites[s].at, chip.layers).is_some()).then(|| (s, PASSES + chip.price(pin, s)))
                }
            };
            let ways = around.iter().filter_map(way).collect();
            balls.push(Ball { pin: *i, net: pin.net, turn: (usize::from(!net.planes.is_empty()), -(row as i64)), ways, is_joined: chip.is_beside_rim(pin) });
        }
        balls.sort_by_key(|b| (b.turn, b.pin));
        let has = share(&balls, chip.sites.len());
        let mut taken: HashSet<usize> = HashSet::new();
        for (ball, place) in balls.iter().zip(&has) {
            let pin = &task.pins[ball.pin as usize];
            let Some((place, way)) = place.and_then(|p| Some((p, self.way(pin, chip.sites[p])?))) else { continue };
            self.put(way.track, copper);
            if taken.insert(place) {
                self.put(way.via, copper);
            }
            led.extend([(pin.net, pin.center), (pin.net, chip.sites[place].at)]);
        }
        // Those without one go over to a via or a ball beside them that has one.
        let mut left: Vec<&Ball> = balls.iter().zip(&has).filter(|b| b.1.is_none()).map(|b| b.0).collect();
        loop {
            let before = left.len();
            left.retain(|ball| {
                let pin = &task.pins[ball.pin as usize];
                let away = |l: &(u32, Vec2)| (l.1 - pin.center).length();
                let mut ends: Vec<&(u32, Vec2)> = led.iter().filter(|l| l.0 == pin.net && away(l) < 1.5 * chip.pitch).collect();
                ends.sort_by(|a, b| away(a).total_cmp(&away(b)));
                let Some(track) = ends.iter().find_map(|end| self.track(pin, end.1, chip.layers)) else { return true };
                self.put(track, copper);
                led.push((pin.net, pin.center));
                false
            });
            if left.len() == before {
                break;
            }
        }
    }

    fn put(&mut self, piece: Piece, copper: &mut Copper) {
        self.world.add(piece);
        copper.add(&piece, self.task);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_board::Board;
    use ecad_rules::Rules;
    use ecad_shape::Places;

    /// A chip with ten rows of ten balls on a board with four layers. `net` names the net of a ball, and each net has another pad
    /// far away from the chip.
    fn led(turn: f64, net: impl Fn(i32, i32) -> String) -> (Task, Copper) {
        let board = chip(turn, &net, &net);
        let task = task(&board);
        let copper = lead_out(&task);
        (task, copper)
    }

    fn task(board: &Board) -> Task {
        let places = Places::new(board);
        Task::new(board, &Rules::load(board, &places), &places)
    }

    /// The same with other nets at the `far` pads.
    fn chip(turn: f64, net: impl Fn(i32, i32) -> String, far: impl Fn(i32, i32) -> String) -> Board {
        let at = |i: i32, k: i32| (i as f64 * 0.8 - 3.6, k as f64 * 0.8 - 3.6);
        let mut balls = String::new();
        let mut pads = String::new();
        for (i, k) in (0..100).map(|n| (n % 10, n / 10)) {
            let ((x, y), net, far) = (at(i, k), net(i, k), far(i, k));
            // Too far apart to be a chip with many balls, too.
            let (right, down) = (i as f64 * 1.4, k as f64 * 1.4);
            balls += &format!(r#"(pad "{i}.{k}" smd circle (at {x} {y} {turn}) (size 0.4 0.4) (layers "F.Cu") (net "{net}") (uuid "b{i}.{k}"))"#);
            pads += &format!(r#"(pad "{i}.{k}" smd rect (at {right} {down}) (size 0.3 0.3) (layers "F.Cu") (net "{far}") (uuid "p{i}.{k}"))"#);
        }
        let text = format!(
            r#"(kicad_pcb (version 20260710) (generator "x") (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
            (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "r"))
            (footprint "BGA" (layer "F.Cu") (uuid "U") (at 10 10 {turn}) (property "Reference" "U1" (at 0 0) (layer "F.SilkS")) {balls})
            (footprint "P" (layer "F.Cu") (uuid "J") (at 25 4) (property "Reference" "J1" (at 0 0) (layer "F.SilkS")) {pads}))"#
        );
        let mut board = Board::parse(text).unwrap();
        let settings = serde_json::json!({
            "board": {"design_settings": {"rules": {"min_track_width": 0.1, "min_clearance": 0.1, "min_via_diameter": 0.4, "min_through_hole_diameter": 0.2, "min_hole_clearance": 0.1}
}},
            "net_settings": {"classes": [{"name": "Default", "clearance": 0.1, "track_width": 0.1, "via_diameter": 0.45, "via_drill": 0.2}], "meta": {"version": 3}}
        });
        board.beside.settings = Some(settings.to_string().into());
        board
    }

    /// The via of a ball is no reason to go down, and nobody needs it then.
    #[test]
    fn a_via_that_is_there_already_is_not_free() {
        // Only one ball of the second row is connected, and there is room for its track between two others.
        let far = |i: i32, k: i32| if (i, k) == (0, 5) { "N8.5".into() } else { format!("F{i}.{k}") };
        let board = chip(0.0, |i, k| format!("N{i}.{k}"), far);
        assert_eq!(lead_out(&task(&board)).vias.len(), 1);
        let places = Places::new(&board);
        let found = crate::route(&board, &Rules::load(&board, &places), &ecad_compute::Compute::new(Default::default()), &ecad_compute::Watch::default());
        assert_eq!((found.open.len(), found.copper.vias.len()), (0, 0), "{:?}", found.copper);
        assert!(found.copper.tracks.iter().all(|t| t.layer == Layer::F_CU));
    }

    /// Vias that lead to other layers stay, and so does what joins two balls through one that goes.
    #[test]
    fn only_vias_without_use_go_away() {
        let board = chip(0.0, |i, k| format!("N{i}.{k}"), |i, k| format!("N{i}.{k}"));
        let first = lead_out(&task(&board));
        let used = first.vias[0].clone();
        let mut copper = first.clone();
        copper.tracks.push(NewTrack { a: used.at, b: used.at + Pt { x: 5_000_000, y: 0 }, width: 100_000, layer: Layer::B_CU, net: used.net });
        assert_eq!(drop_idle(&board, &mut copper, &first.vias), 63);
        assert_eq!((copper.vias, copper.tracks.len()), (vec![used.clone()], 2));
        // Others that were not led out are nobody's business here.
        let mut copper = first.clone();
        assert_eq!(drop_idle(&board, &mut copper, &[used]), 1);
        let mut with = board.clone();
        first.add_to(&mut with).unwrap();
        let mut now = task(&with);
        mark(&mut now, &first);
        assert_eq!(now.pins.iter().filter(|p| p.home == 1).count(), 64);
    }


    /// The balls of the chip that a net has, by how far they are from its middle.
    fn ball(task: &Task, net: u32) -> Vec2 {
        let pins = task.pins.iter().filter(|p| task.on_board(p.net) == net);
        pins.map(|p| p.center).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap() - Vec2::new(1e7, 1e7)
    }

    /// Each ball but those at the rim gets a via of its own, outwards, and a chip that is turned gets the same.
    #[test]
    fn balls_are_led_out() {
        for turn in [0.0, 30.0] {
            let (task, copper) = led(turn, |i, k| format!("N{i}.{k}"));
            assert_eq!((copper.vias.len(), copper.tracks.len()), (64, 64), "turned by {turn}");
            for v in &copper.vias {
                let (from, to) = (ball(&task, v.net.0), v.at.vec() - Vec2::new(1e7, 1e7));
                assert!(to.length() > from.length(), "{from:?} to {to:?}");
            }
            let at: HashSet<(i32, i32)> = copper.vias.iter().map(|v| (v.at.x, v.at.y)).collect();
            assert_eq!(at.len(), 64);
        }
    }

    /// What one ball has no place for, one beside it of the same net shares. At the rim they need none.
    #[test]
    fn balls_of_a_net_share_vias() {
        let (_, copper) = led(0.0, |i, k| if (i, k) == (1, 1) || (i, k) == (0, 1) { "A".into() } else { format!("N{i}.{k}") });
        assert!(copper.vias.len() >= 63);
        assert!(copper.tracks.len() >= 63);
    }

    /// Ways to places: as many balls as possible get one, at the lowest price.
    #[test]
    fn places_go_to_who_needs_them() {
        let ball = |net, ways: &[(usize, i64)]| Ball { pin: 0, net, turn: (0, 0), ways: ways.to_vec(), is_joined: false };
        // The first one has to make room for the second one.
        assert_eq!(share(&[ball(1, &[(0, 0), (1, 10)]), ball(2, &[(0, 0)])], 2), [Some(1), Some(0)]);
        // There is no room for the third one.
        assert_eq!(share(&[ball(1, &[(0, 0), (1, 10)]), ball(2, &[(0, 0)]), ball(3, &[(0, 0), (1, 0)])], 2).iter().flatten().count(), 2);
        // Two of a net share a place where a third net needs the other one.
        assert_eq!(share(&[ball(1, &[(0, 0), (1, 0)]), ball(1, &[(0, 0), (1, 0)]), ball(2, &[(1, 0)])], 2), [Some(0), Some(0), Some(1)]);
    }
}
