//! Leads the balls of large chips out before anything else is routed: each gets a short track to a via of its own between
//! four balls, all on the same side of their balls, so that straight lanes stay free between the vias.
//!
//! The search for ways finds this pattern only by accident, as each via for itself looks just as good beside it.

use crate::Copper;
use crate::balls::Site;
use crate::task::{Pin, Task};
use crate::world::{Piece, World};
use ecad_geom::Vec2;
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

/// Short tracks and vias for the balls of all chips that have [places](Site) for them.
pub fn lead_out(task: &Task) -> Copper {
    let mut copper = Copper::default();
    let chips = task.sites.last().map_or(0, |s| s.chip + 1);
    let mut fan = Fan { task, world: World::new(task) };
    fan.world.may_touch_own = true;
    let rows: Option<usize> = std::env::var("FAN").ok().and_then(|f| f.parse().ok());
    for chip in 0..chips {
        let sites: Vec<&Site> = task.sites.iter().filter(|s| s.chip == chip).collect();
        let (pitch, layers) = (sites[0].pitch, sites[0].balls);
        let key = |v: Vec2| ((v.x / pitch).floor() as i64, (v.y / pitch).floor() as i64);
        let mut near: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        sites.iter().enumerate().for_each(|(i, s)| near.entry(key(s.at)).or_default().push(i));
        let around = |v: Vec2| {
            let (x, y) = key(v);
            let cells = (-1..=1).flat_map(move |i| (-1..=1).map(move |k| (x + i, y + k)));
            let all = cells.filter_map(|c| near.get(&c)).flatten().copied();
            all.filter(|&s| (0.65..0.76).contains(&((sites[s].at - v).length() / pitch))).collect::<Vec<_>>()
        };
        let pins: Vec<(u32, Vec<usize>)> = (0..task.pins.len() as u32).filter_map(|i| {
            let pin = &task.pins[i as usize];
            let is_ball = pin.is_pad && pin.layers().count_ones() == 1 && pin.layers() & layers != 0;
            is_ball.then(|| (i, around(pin.center))).filter(|p| !p.1.is_empty())
        }).collect();
        let at = |p: u32| task.pins[p as usize].center;
        let sum = pins.iter().fold(Vec2::default(), |sum, p| sum + at(p.0));
        let middle = sum.scaled(1.0 / pins.len().max(1) as f64);
        // Along the rows of balls.
        let Some(u) = sites.iter().map(|s| s.at - sites[0].at).find(|d| (0.95..1.05).contains(&(d.length() / pitch))) else { continue };
        let u = u.scaled(1.0 / u.length());
        let turned = |v: Vec2| Vec2::new(v.x * u.x + v.y * u.y, v.y * u.x - v.x * u.y);
        let far = pins.iter().map(|p| turned(at(p.0) - middle)).fold(Vec2::default(), |m, v| Vec2::new(m.x.max(v.x.abs()), m.y.max(v.y.abs())));
        let row_of = |at: Vec2| {
            let from = turned(at - middle);
            (((far.x - from.x.abs()).min(far.y - from.y.abs())) / pitch).round() as usize
        };
        let is_beside_rim = |pin: &Pin| {
            let others = task.nets[pin.net as usize].pins.iter().map(|&p| &task.pins[p as usize]);
            others.filter(|p| p.is_pad && p.layers() == pin.layers()).any(|p| (0.95..1.05).contains(&((p.center - pin.center).length() / pitch)) && row_of(p.center) == 0)
        };
        // Those at the rim get out without a via.
        let mut led: Vec<(u32, Vec2)> = pins.iter().map(|p| &task.pins[p.0 as usize]).filter(|p| row_of(p.center) == 0).map(|p| (p.net, p.center)).collect();
        let pair_of: HashMap<u32, u32> = task.pairs.iter().flat_map(|p| [(p.nets[0], p.nets[1]), (p.nets[1], p.nets[0])]).collect();
        let mut balls = Vec::new();
        for (i, around) in &pins {
            let pin = &task.pins[*i as usize];
            let net = &task.nets[pin.net as usize];
            if pin.net == 0 || net.pins.iter().all(|&p| task.pins[p as usize].group == pin.group) {
                continue;
            }
            let from = turned(pin.center - middle);
            let row = row_of(pin.center);
            let layer = layers.trailing_zeros() as usize;
            let gap = task.gap_at([net.class; 2], layers, pin.center).track;
            let passing = lanes(pitch - pin.width, net.neck[layer], gap);
            let on_top = rows.unwrap_or(1 + passing);
            // Lines of a pair stay together: both leave on top, or both go down.
            let mate = pair_of.get(&pin.net).and_then(|&other| {
                let near = pins.iter().map(|p| &task.pins[p.0 as usize]).filter(|p| p.net == other);
                near.map(|p| ((p.center - pin.center).length(), row_of(p.center))).filter(|m| m.0 < 2.5 * pitch).min_by(|a, b| a.0.total_cmp(&b.0)).map(|m| m.1)
            });
            let is_on_top = match mate {
                Some(other) if std::env::var_os("BOTH").is_some() => row.max(other) == 0,
                _ => row == 0 || row < on_top && net.planes.is_empty(),
            };
            if is_on_top {
                continue;
            }
            let others = || net.pins.iter().map(|&p| &task.pins[p as usize]).filter(|p| p.layers().count_ones() > 1);
            if others().any(|p| p.group == pin.group) {
                continue;
            }
            // A via that is there already.
            let is_there = |p: &&Pin| (p.center - pin.center).length() < 0.8 * pitch;
            let there = others().find(is_there);
            if let Some(track) = there.and_then(|p| fan.track(pin, p.center, layers)) {
                fan.world.add(track);
                copper.add(&track, task);
                continue;
            }
            let is_signal = net.planes.is_empty() && row <= passing;
            let ways = around.iter().filter(|&&s| fan.way(pin, sites[s]).is_some() || is_signal && fan.track(pin, sites[s].at, layers).is_some()).map(|&s| {
                let to = turned(sites[s].at - pin.center);
                // Outwards, those in the middle all to the same side.
                let is_out = |from: f64, to: f64| (from >= 0.0) == (to >= 0.0);
                // Where no via fits, a signal near the rim can pass.
                let passes = 15 * i64::from(fan.way(pin, sites[s]).is_none());
                (s, passes + 10 * i64::from(!is_out(from.x, to.x)) + 10 * i64::from(!is_out(from.y, to.y)))
            });
            let ways: Vec<_> = ways.collect();
            let is_free = !net.planes.is_empty();
            balls.push(Ball { pin: *i, net: pin.net, turn: (if row < on_top { 2 } else if is_free { 1 } else { 0 }, -(row as i64)), ways, is_joined: is_beside_rim(pin) });
        }
        balls.sort_by_key(|b| (b.turn, b.pin));
        let alone = balls.iter().filter(|b| b.ways.is_empty()).count();
        let has = share(&balls, sites.len());
        let mut count = 0;
        let mut taken: HashSet<Option<usize>> = HashSet::new();
        for (ball, place) in balls.iter().zip(&has) {
            let pin = &task.pins[ball.pin as usize];
            let Some(way) = place.and_then(|p| fan.way(pin, sites[p])) else { continue };
            let is_new = taken.insert(*place);
            for piece in [Some(way.track), Some(way.via).filter(|_| is_new)].into_iter().flatten() {
                fan.world.add(piece);
                copper.add(&piece, task);
            }
            count += usize::from(is_new);
        }
        eprintln!("chip {chip}: {} balls, {} need a via, {count} have one, {alone} never could", pins.len(), balls.len());
        // Those without one go over to a via or a ball beside them that has one.
        for (ball, place) in balls.iter().zip(&has).filter(|b| b.1.is_some()) {
            let pin = &task.pins[ball.pin as usize];
            if taken.contains(place) {
                led.extend([(pin.net, pin.center), (pin.net, sites[place.unwrap()].at)]);
            }
        }
        let mut left: Vec<&Ball> = balls.iter().zip(&has).filter(|b| b.1.is_none()).map(|b| b.0).collect();
        loop {
            let before = left.len();
            left.retain(|ball| {
                let pin = &task.pins[ball.pin as usize];
                let mut ends: Vec<Vec2> = led.iter().filter(|l| l.0 == pin.net && (l.1 - pin.center).length() < 1.5 * pitch).map(|l| l.1).collect();
                ends.sort_by(|a, b| (*a - pin.center).length().total_cmp(&(*b - pin.center).length()));
                let Some(track) = ends.iter().find_map(|&end| fan.track(pin, end, layers)) else { return true };
                fan.world.add(track);
                copper.add(&track, task);
                led.push((pin.net, pin.center));
                false
            });
            if left.len() == before {
                break;
            }
        }
        for ball in left {
            let at = task.pins[ball.pin as usize].center;
            eprintln!("  without: net {} at {:.2} {:.2}, turn {:?}, {} ways", task.pins[ball.pin as usize].net, at.x / 1e6, at.y / 1e6, ball.turn, ball.ways.len());
            let pin = &task.pins[ball.pin as usize];
            for s in around(at) {
                let net = &task.nets[pin.net as usize];
                let via = task.classes[net.class].small_via.unwrap_or(task.classes[net.class].via);
                let via = Piece { net: pin.net, layers: (1u32 << task.layers.len()) - 1, a: sites[s].at, b: sites[s].at, half: via.width / 2.0, drill: via.drill };
                eprintln!("      {:+.2} {:+.2}: {}", (sites[s].at.x - at.x) / 1e6, (sites[s].at.y - at.y) / 1e6, fan.world.say_beside(&via, None));
            }

        }
    }
    if let Ok(f) = std::env::var("FANOUT") {
        let vias = copper.vias.iter().map(|v| format!("v {} {} {} {}\n", v.net.0, v.at.x, v.at.y, v.width));
        let tracks = copper.tracks.iter().map(|t| format!("t {} {} {} {} {} {}\n", t.net.0, t.a.x, t.a.y, t.b.x, t.b.y, t.width));
        let pins = task.pins.iter().map(|p| format!("p {} {} {} {} {}\n", p.net, p.center.x, p.center.y, p.width, p.layers()));
        std::fs::write(f, vias.chain(tracks).chain(pins).collect::<String>()).unwrap();
    }
    copper
}
