//! Lays out a supply as the maker of its chip wants it. What it is made of is seen from the board: a chip that is known here, and
//! the nets of its pins say what each part beside it is for. So it works for a page that somebody drew or changed, too.
//!
//! The current that is switched on and off runs through the switches of the chip and one small capacitor. The loop of these
//! is laid first and as small as it can be, then the coil, then the rest around them. Copper areas join what carries
//! much current, and the router does the rest.

use ecad_say::word;
use super::chips::{CHIPS, Net, Way};
use ecad_autoroute::wishes::Wishes;
use ecad_autoroute::{Copper, NewVia, route_as_wished};
use ecad_board::{Board, EditError, Footprint, Layer, NetId};
use ecad_compute::{Choice, Compute, Watch};
use ecad_geom::{Angle, MM, Nm, Pt, Rect, format_mm, pt};
use ecad_poly::{PolySet, ring_contains};
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_shape::item::ring_of;
use ecad_sexpr::NodeId;
use rayon::prelude::*;
use std::collections::HashMap;

/// The name of its copper areas. They belong to the supply and not to the board, which still gets its ground.
pub const AREA: &str = "power supply";

/// Between the rooms of two parts, which have a quarter of a millimetre around their copper already.
const APART: f64 = 0.1;
/// Wires of this price and more are in the loop that is switched.
const HOT: f64 = 8.0;
/// A wire with something in its way costs as much as this many millimetres more.
const IN_THE_WAY: f64 = 2.5;
/// Steps of the first and the second search.
const COARSE: f64 = 0.5;
const FINE: f64 = 0.1;
/// Finest first, both ways: so many layouts are drawn and the best is taken.
const DRAWN: usize = 8;
const CURVES: Nm = 5_000;

/// A box: left, top, right, bottom, in millimetres.
type Area = [f64; 4];

fn apart(a: &Area, b: &Area) -> f64 {
    let (dx, dy) = ((a[0] - b[2]).max(b[0] - a[2]), (a[1] - b[3]).max(b[1] - a[3]));
    if dx > 0.0 && dy > 0.0 { dx.hypot(dy) } else { dx.max(dy) }
}

/// A net, the price of a millimetre, and the two pads.
type Wire = (Net, f64, Area, Area);

fn middle(r: &Area) -> (f64, f64) {
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}

/// Whether two lines cross.
fn crosses((a, b): ((f64, f64), (f64, f64)), (c, d): ((f64, f64), (f64, f64))) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Whether the straight way between two pads runs over a third one.
fn cuts(a: &Area, b: &Area, pad: &Area) -> bool {
    let (a, b) = (middle(a), middle(b));
    let (lt, rt, rb, lb) = ((pad[0], pad[1]), (pad[2], pad[1]), (pad[2], pad[3]), (pad[0], pad[3]));
    crosses((a, b), (lt, rb)) || crosses((a, b), (rt, lb))
}

/// How far a current has to go between two pads: from edge to edge, and a little from middle to middle.
fn way(a: &Area, b: &Area) -> f64 {
    let (m, n) = (middle(a), middle(b));
    apart(a, b).max(0.0) + 0.15 * (m.0 - n.0).hypot(m.1 - n.1)
}

fn moved(a: &Area, (x, y): (f64, f64)) -> Area {
    [a[0] + x, a[1] + y, a[2] + x, a[3] + y]
}

/// A quarter turn against the clock, as boards count it.
fn turned(a: &Area) -> Area {
    [a[1], -a[2], a[3], -a[0]]
}

/// What a part is for, in the order in which they get their places.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Role {
    Chip,
    /// The capacitor in the loop that is switched.
    Fast,
    Diode,
    Coil,
    Boost,
    Own,
    Input,
    Output,
    Lower,
    Upper,
    Other,
}

struct Part {
    node: NodeId,
    role: Role,
    /// For each quarter turn: the room that it takes, and its pads, around its middle.
    turns: [(Area, Vec<(Net, Area)>); 4],
}

/// Where a part is, and how many quarter turns it got.
type Spot = ((f64, f64), usize);

struct Circuit {
    way: Way,
    parts: Vec<Part>,
    nets: HashMap<NetId, Net>,
}

fn mm(r: Rect) -> Area {
    [r.min.x, r.min.y, r.max.x, r.max.y].map(|v| v as f64 / MM as f64)
}

fn pads(f: &Footprint) -> impl Iterator<Item = (NetId, Rect)> + '_ {
    f.pads.iter().map(|p| {
        let copper = ecad_shape::item::pad_copper(p, p.stack.on(f.side), CURVES);
        (p.net, copper.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds())))
    })
}

/// The supply on this board, if all but a few of its parts belong to one.
fn circuit(board: &Board) -> Option<Circuit> {
    let known = |f: &Footprint| CHIPS.iter().find(|c| c.name == f.value());
    let mut chips = board.footprints.iter().filter_map(|f| Some((f, known(f)?)));
    let (body, chip) = chips.next()?;
    if chips.next().is_some() {
        return None;
    }
    let mut nets = HashMap::new();
    // Its feedback can be the output itself, and it may be switched on by its input.
    let order: [Net; 12] = [Net::Ground, Net::In, Net::Out, Net::Switch, Net::Switch2, Net::Boost, Net::Own, Net::Rate, Net::Slow, Net::Compare, Net::Feedback, Net::Enable];
    for net in order {
        for pin in chip.pins.iter().filter(|p| p.net == net) {
            for pad in body.pads.iter().filter(|p| pin.numbers.contains(&p.number.as_str()) && p.net != NetId::NONE) {
                nets.entry(pad.net).or_insert(if net == Net::Feedback && chip.fixed.is_some() { Net::Out } else { net });
            }
        }
    }
    let ends = |f: &Footprint| -> Option<[NetId; 2]> {
        let mut all: Vec<NetId> = f.pads.iter().map(|p| p.net).collect();
        all.sort_unstable_by_key(|n| n.0);
        all.dedup();
        all.try_into().ok()
    };
    // The coil leads to the output of those that switch down.
    if !nets.values().any(|n| *n == Net::Out) {
        let far = |f: &Footprint| {
            let [a, b] = ends(f)?;
            let of = |n| nets.get(&n).copied();
            match (of(a), of(b)) {
                (Some(Net::Switch), None) => Some(b),
                (None, Some(Net::Switch)) => Some(a),
                _ => None,
            }
        };
        let out = board.footprints.iter().find_map(far)?;
        nets.insert(out, Net::Out);
    }
    // Between the two parts that set the loop.
    let inner = |f: &Footprint| {
        let [a, b] = ends(f)?;
        let is = |n: NetId, m: NetId| nets.get(&n) == Some(&Net::Compare) && !nets.contains_key(&m);
        if is(a, b) { Some(b) } else { is(b, a).then_some(a) }
    };
    if let Some(inner) = board.footprints.iter().find_map(inner) {
        nets.insert(inner, Net::Middle);
    }
    let hot = if chip.way == Way::Up { Net::Out } else { Net::In };
    let mut parts = Vec::new();
    let mut fast: Option<(i64, usize)> = None;
    for f in &board.footprints {
        let role = if std::ptr::eq(f, body) {
            Role::Chip
        } else {
            let Some([a, b]) = ends(f) else { continue };
            let (Some(&a), Some(&b)) = (nets.get(&a), nets.get(&b)) else { continue };
            let is = |x: Net, y: Net| (a, b) == (x, y) || (a, b) == (y, x);
            if is(hot, Net::Ground) {
                let (w, h) = ecad_repeat::extent(f).size();
                if fast.is_none_or(|(size, _)| (w * h) < size) {
                    fast = Some((w * h, parts.len()));
                }
            }
            match () {
                () if is(Net::In, Net::Ground) => Role::Input,
                () if is(Net::Out, Net::Ground) => Role::Output,
                () if is(Net::Switch, Net::Ground) => Role::Diode,
                () if is(Net::Switch, Net::Out) || is(Net::Switch, Net::In) || is(Net::Switch, Net::Switch2) => Role::Coil,
                () if is(Net::Switch, Net::Boost) => Role::Boost,
                () if is(Net::Own, Net::Ground) => Role::Own,
                () if is(Net::Feedback, Net::Ground) => Role::Lower,
                () if is(Net::Feedback, Net::Out) => Role::Upper,
                () => Role::Other,
            }
        };
        let at = f.transform.translate;
        let around = |r: Rect| moved(&mm(r), (-at.x as f64 / MM as f64, -at.y as f64 / MM as f64));
        let of = |n: NetId| nets.get(&n).copied().unwrap_or(Net::Open);
        let first = (around(ecad_repeat::extent(f)), pads(f).map(|(n, r)| (of(n), around(r))).collect::<Vec<_>>());
        let turn = |(room, pads): &(Area, Vec<(Net, Area)>)| (turned(room), pads.iter().map(|(n, r)| (*n, turned(r))).collect::<Vec<_>>());
        let second = turn(&first);
        let third = turn(&second);
        let fourth = turn(&third);
        parts.push(Part { node: f.node, role, turns: [first, second, third, fourth] });
    }
    if let Some((_, i)) = fast {
        parts[i].role = Role::Fast;
    }
    parts.sort_by_key(|p| p.role);
    // With more beside it, it is not the supply that is to be laid out.
    let is_whole = 3 * parts.len() >= 2 * board.footprints.len() && parts.len() > 1;
    is_whole.then_some(Circuit { way: chip.way, parts, nets })
}

impl Circuit {
    /// What a millimetre costs between this part and what else is on this net.
    fn price(&self, role: Role, net: Net) -> f64 {
        let hot = if self.way == Way::Up { Net::Out } else { Net::In };
        match (role, net) {
            (Role::Fast, _) => 12.0,
            (Role::Diode, _) => HOT,
            (Role::Coil, Net::Switch | Net::Switch2) => 5.0,
            (Role::Coil, _) => 0.7,
            (Role::Boost | Role::Own, _) => 5.0,
            (Role::Input, n) | (Role::Output, n) if n == hot => 3.0,
            // Up and down in one switches its output, too.
            (Role::Output, Net::Out) if self.way == Way::Both => HOT,
            (Role::Input | Role::Output, _) => 2.5,
            (Role::Lower | Role::Upper, Net::Feedback) => 4.0,
            (Role::Other, Net::Rate | Net::Slow | Net::Enable | Net::Compare | Net::Middle) => 3.0,
            _ => 0.7,
        }
    }

    /// Where a pad of this part finds its net: the price of a millimetre, how far it is, and the pad there.
    fn wires<'a>(&'a self, i: usize, (at, turn): Spot, places: &'a [Option<Spot>]) -> impl Iterator<Item = (Net, f64, f64, Area, Area)> + 'a {
        let part = &self.parts[i];
        part.turns[turn].1.iter().filter(|p| p.0 != Net::Open).filter_map(move |(net, pad)| {
            let pad = moved(pad, at);
            let mut nearest: Option<(f64, Area)> = None;
            for (k, other) in self.parts.iter().enumerate() {
                let Some((there, t)) = places[k].filter(|_| k != i) else { continue };
                // The loop that is switched closes at the chip and nowhere else.
                if part.role <= Role::Own && *net != Net::Out && other.role != Role::Chip && !(part.role == Role::Diode && *net == Net::Ground) {
                    continue;
                }
                for (_, r) in other.turns[t].1.iter().filter(|(n, _)| n == net) {
                    let r = moved(r, there);
                    let far = way(&pad, &r);
                    if nearest.is_none_or(|n| far < n.0) {
                        nearest = Some((far, r));
                    }
                }
            }
            let (far, there) = nearest?;
            Some((*net, self.price(part.role, *net), far, pad, there))
        })
    }

    /// What it costs to have this part here, given the others that have a place.
    fn cost(&self, i: usize, spot: Spot, places: &[Option<Spot>]) -> f64 {
        let (at, turn) = spot;
        // Everything close together.
        let mut sum = 0.12 * at.0.hypot(at.1) + self.wires(i, spot, places).map(|w| w.1 * w.2).sum::<f64>();
        // What the chip measures keeps away from what jumps.
        for (_, pad) in self.parts[i].turns[turn].1.iter().filter(|p| matches!(p.0, Net::Feedback | Net::Compare)) {
            let pad = moved(pad, at);
            for (k, other) in self.parts.iter().enumerate().filter(|(_, o)| matches!(o.role, Role::Coil | Role::Boost | Role::Diode)) {
                let Some((there, t)) = places[k] else { continue };
                for (_, r) in other.turns[t].1.iter().filter(|(n, _)| matches!(n, Net::Switch | Net::Switch2 | Net::Boost)) {
                    sum += 1.5 * (2.0 - apart(&pad, &moved(r, there))).max(0.0);
                }
            }
        }
        sum
    }

    /// The wires of all parts but one.
    fn laid(&self, but: usize, places: &[Option<Spot>]) -> Vec<Wire> {
        let others = (0..self.parts.len()).filter(|&k| k != but && self.parts[k].role != Role::Chip);
        let of = |k: usize| places[k].map(|s| self.wires(k, s, places).map(|w| (w.0, w.1, w.3, w.4)).collect::<Vec<_>>());
        others.filter_map(of).flatten().collect()
    }

    /// What it costs that this part lies in the way of others, or has them in its way. It would take vias.
    fn crossed(&self, i: usize, spot: Spot, places: &[Option<Spot>], laid: &[Wire]) -> f64 {
        let is_crossed = |(net, _, a, b): &Wire, (n, pad): (Net, Area)| n != *net && cuts(a, b, &pad);
        let own: Vec<(Net, Area)> = self.parts[i].turns[spot.1].1.iter().map(|(n, r)| (*n, moved(r, spot.0))).collect();
        let theirs = || {
            let of = |(p, s): (&'_ Part, &Option<Spot>)| s.map(|(at, t)| p.turns[t].1.iter().map(move |(n, r)| (*n, moved(r, at))).collect::<Vec<_>>());
            self.parts.iter().zip(places).enumerate().filter(move |(k, _)| *k != i).filter_map(move |(_, p)| of(p)).flatten()
        };
        let mine: Vec<Wire> = self.wires(i, spot, places).map(|w| (w.0, w.1, w.3, w.4)).collect();
        let mut sum = 0.0;
        for w in laid {
            sum += w.1 * own.iter().filter(|p| is_crossed(w, **p)).count() as f64;
        }
        for w in &mine {
            sum += w.1 * theirs().filter(|p| is_crossed(w, *p)).count() as f64;
            // Two that cross cost as much as the cheaper one, but nothing may cut the loop that is switched.
            let cut = |v: &&Wire| v.0 != w.0 && crosses((middle(&w.2), middle(&w.3)), (middle(&v.2), middle(&v.3)));
            sum += laid.iter().filter(cut).map(|v| if v.1.max(w.1) >= HOT { v.1.max(w.1) } else { v.1.min(w.1) }).sum::<f64>();
        }
        IN_THE_WAY * sum
    }

    fn is_free(&self, i: usize, (at, turn): Spot, places: &[Option<Spot>]) -> bool {
        let room = moved(&self.parts[i].turns[turn].0, at);
        self.parts.iter().zip(places).enumerate().all(|(k, (other, place))| match place {
            Some((there, t)) if k != i => apart(&room, &moved(&other.turns[*t].0, *there)) >= APART,
            _ => true,
        })
    }

    /// The best place for a part beside the others.
    fn best(&self, i: usize, places: &[Option<Spot>]) -> Option<(f64, Spot)> {
        let reach = |f: fn(f64, f64) -> f64, side: usize, from: f64| {
            let of = |(p, s): (&Part, &Option<Spot>)| s.map(|(at, t)| moved(&p.turns[t].0, at)[side]);
            self.parts.iter().zip(places).filter_map(of).fold(from, f)
        };
        let own = self.parts[i].turns.iter().map(|t| (t.0[2] - t.0[0]).max(t.0[3] - t.0[1])).fold(0.0, f64::max);
        let (left, right) = (reach(f64::min, 0, 0.0) - own, reach(f64::max, 2, 0.0) + own);
        let (top, bottom) = (reach(f64::min, 1, 0.0) - own, reach(f64::max, 3, 0.0) + own);
        let laid = self.laid(i, places);
        let search = |from: (f64, f64), to: (f64, f64), step: f64| {
            let mut found: Vec<(f64, Spot)> = Vec::new();
            for turn in 0..4 {
                let mut best: Option<(f64, Spot)> = None;
                let count = |a: f64, b: f64| ((b - a) / step).round() as i32;
                for ix in 0..=count(from.0, to.0) {
                    for iy in 0..=count(from.1, to.1) {
                        let spot = ((from.0 + f64::from(ix) * step, from.1 + f64::from(iy) * step), turn);
                        // It costs less to see that it is dear than that it is free.
                        let mut cost = self.cost(i, spot, places);
                        if best.is_none_or(|b| cost < b.0) && self.is_free(i, spot, places) {
                            cost += self.crossed(i, spot, places, &laid);
                            if best.is_none_or(|b| cost < b.0) {
                                best = Some((cost, spot));
                            }
                        }
                    }
                }
                found.extend(best);
            }
            found
        };
        let grid = |v: f64| (v / COARSE).round() * COARSE;
        let rough = search((grid(left), grid(top)), (grid(right), grid(bottom)), COARSE);
        let near = |s: (f64, Spot)| {
            let ((x, y), turn) = s.1;
            let fine = search((x - COARSE, y - COARSE), (x + COARSE, y + COARSE), FINE);
            fine.into_iter().filter(|f| f.1.1 == turn).chain([s]).min_by(|a, b| a.0.total_cmp(&b.0))
        };
        rough.into_iter().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn whole(&self, places: &[Option<Spot>]) -> f64 {
        // Each pair is in the way of the other, so this counts once.
        let one = |(i, s): (usize, &Option<Spot>)| Some(self.cost(i, (*s)?, places) + 0.5 * self.crossed(i, (*s)?, places, &self.laid(i, places)));
        places.iter().enumerate().filter_map(one).sum()
    }

    /// Ways to lay it, the best one first.
    fn places(&self, compute: &Compute) -> Vec<(f64, Vec<Spot>)> {
        let is_early = |p: &Part| matches!(p.role, Role::Fast | Role::Diode | Role::Coil | Role::Boost | Role::Own);
        let first: Vec<usize> = (0..self.parts.len()).filter(|&i| is_early(&self.parts[i])).collect();
        let rest: Vec<usize> = (0..self.parts.len()).filter(|&i| self.parts[i].role != Role::Chip && !is_early(&self.parts[i])).collect();
        let lay = |order: &Vec<usize>| {
            let mut places: Vec<Option<Spot>> = self.parts.iter().map(|p| (p.role == Role::Chip).then_some(((0.0, 0.0), 0))).collect();
            for &i in order.iter().chain(&rest) {
                places[i] = self.best(i, &places).map(|b| b.1);
            }
            // Each once more, now that it sees all others.
            for _ in 0..3 {
                let before = places.clone();
                for &i in order.iter().chain(&rest) {
                    places[i] = self.best(i, &places).map(|b| b.1).or(places[i]);
                }
                if places == before {
                    break;
                }
            }
            let cost = self.whole(&places);
            Some((cost, places.into_iter().collect::<Option<Vec<Spot>>>()?))
        };
        let mut found: Vec<(f64, Vec<Spot>)> = compute.pool.install(|| orders(&first).par_iter().filter_map(lay).collect());
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.dedup_by(|a, b| a.1 == b.1);
        found
    }

    /// The areas around the pads that carry much current. A later one goes before an earlier one.
    fn areas(&self, board: &Board) -> Vec<(NetId, PolySet)> {
        let grown = |r: Rect, by: Nm| [pt(r.min.x - by, r.min.y - by), pt(r.max.x + by, r.min.y - by), pt(r.max.x + by, r.max.y + by), pt(r.min.x - by, r.max.y + by)];
        let hull = |wanted: &dyn Fn(NetId) -> bool, by: Nm| {
            let mut all = PolySet::default();
            for (n, r) in board.footprints.iter().flat_map(pads).filter(|p| wanted(p.0)) {
                all.append(grown(r, if n == NetId::NONE { 0 } else { by }).to_vec().into());
            }
            all.hull()
        };
        let one = |net: Net| self.nets.iter().filter(move |n| *n.1 == net).map(|n| *n.0);
        let mut out: Vec<(NetId, PolySet)> = one(Net::Ground).map(|g| (g, hull(&|_| true, MM / 2))).collect();
        for net in [Net::Out, Net::In, Net::Switch, Net::Switch2] {
            out.extend(one(net).map(|n| (n, hull(&|k| k == n, MM / 5))));
        }
        out
    }
}

/// All orders of these, at most those of four.
fn orders(all: &[usize]) -> Vec<Vec<usize>> {
    let (some, last) = all.split_at(all.len().min(4));
    let mut out: Vec<Vec<usize>> = vec![Vec::new()];
    for &x in some {
        out = out.iter().flat_map(|o| (0..=o.len()).rev().map(move |at| { let mut o = o.clone(); o.insert(at, x); o })).collect();
    }
    out.iter_mut().for_each(|o| o.extend(last));
    out
}

/// How many connections are missing.
fn open(board: &Board) -> usize {
    let nets = ecad_connect::anchors(board, CURVES, None);
    nets.values().map(|all| ecad_connect::missing(&all.iter().map(|a| a.place()).collect::<Vec<_>>()).len()).sum()
}

fn filled(board: &Board) -> Result<Board, EditError> {
    let mut out = board.clone();
    let poured = ecad_fill::refill(board.clone());
    out.edit(word!("Fill zones"), |e| poured.store(e))?;
    Ok(out)
}

/// Lays out the supply on a board that holds nothing else. `None` if there is none.
pub fn lay(board: &Board) -> Result<Option<Board>, EditError> {
    let Some(circuit) = circuit(board) else { return Ok(None) };
    let compute = Compute::new(Choice::default());
    let ways: Vec<(f64, Vec<Spot>)> = circuit.places(&compute).into_iter().take(DRAWN).collect();
    let net = |n: NetId| circuit.nets.get(&n);
    let one = |(cost, places): &(f64, Vec<Spot>)| -> Result<(f64, Board), EditError> {
        let board = draw(board, &circuit, places, &compute)?;
        // What the areas do not join runs in tracks, and on the back it cuts the ground.
        let price = |t: &ecad_board::Track| match (t.layer == Layer::F_CU, matches!(net(t.net), Some(Net::In | Net::Out | Net::Switch | Net::Switch2))) {
            (true, false) => 0.3,
            (true, true) => 1.0,
            (false, false) => 1.5,
            (false, true) => 4.0,
        };
        let tracks: f64 = board.tracks.iter().map(|t| t.start.distance(t.end) / 1e6 * price(t)).sum();
        let vias = board.vias.iter().filter(|v| net(v.net) != Some(&Net::Ground)).count();
        Ok((cost + tracks + 3.0 * vias as f64 + 1000.0 * open(&board) as f64, board))
    };
    let mut done = compute.pool.install(|| ways.par_iter().map(one).collect::<Result<Vec<_>, _>>())?;
    done.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(done.into_iter().next().map(|d| d.1))
}

fn draw(board: &Board, circuit: &Circuit, places: &[Spot], compute: &Compute) -> Result<Board, EditError> {
    let mut board = board.clone();
    let middle = pt(100 * MM, 100 * MM);
    let others: Vec<NodeId> = board.footprints.iter().map(|f| f.node).filter(|n| circuit.parts.iter().all(|p| p.node != *n)).collect();
    let from: HashMap<NodeId, Pt> = board.footprints.iter().map(|f| (f.node, f.transform.translate)).collect();
    board.edit(word!("Lay out"), |e| {
        e.delete(&others)?;
        for (part, ((x, y), turn)) in circuit.parts.iter().zip(places) {
            let to = |v: f64| (v * MM as f64).round() as Nm;
            let by = middle + pt(to(*x), to(*y)) - from[&part.node];
            e.rotate(&[part.node], from[&part.node], Angle(90.0 * *turn as f64))?;
            e.translate(&[part.node], by)?;
        }
        Ok(())
    })?;
    let areas = circuit.areas(&board);
    let around = areas.iter().fold(Rect::EMPTY, |r, a| r.union(a.1.bounds()));
    let names = board.nets.clone();
    let edge = board.edit(word!("Lay areas"), |e| {
        for (rank, (net, area)) in areas.iter().enumerate() {
            for p in &area.polygons {
                let points: String = p.outline.iter().map(|p| format!("(xy {} {})", format_mm(p.x), format_mm(p.y))).collect();
                let node = e.add(&format!(
                    "(zone (net 0) (net_name \"\") (layer \"{}\") (name \"{AREA}\") (hatch edge 0.5) (priority {}) \
                     (connect_pads yes (clearance 0.2)) (min_thickness 0.2) \
                     (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.4)) (polygon (pts {points})))",
                    Layer::F_CU.name(),
                    rank + 1
                ))?;
                e.set_net(node, &names[net.0 as usize])?;
            }
        }
        let by = MM;
        let (a, b) = (around.min, around.max);
        e.add(&format!(
            "(gr_rect (start {} {}) (end {} {}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))",
            format_mm(a.x - by), format_mm(a.y - by), format_mm(b.x + by), format_mm(b.y + by)
        ))
    })?;
    let mut board = filled(&board)?;
    let rules = Rules::load(&board, &Places::new(&board));
    let wishes = Wishes { no_ground_vias: true, ..Wishes::default() };
    let routed = route_as_wished(&board, &rules, &wishes, compute, &Watch::default());
    routed.copper.add_to(&mut board)?;
    let mut board = filled(&board)?;
    let vias = ground_vias(&board, circuit);
    vias.add_to(&mut board)?;
    board.edit(word!("Take the edge away"), |e| e.delete(&[edge]))?;
    // Some tracks end in an area now.
    let tracks = board.tracks.iter().map(|t| t.node).collect();
    let mut board = filled(&board)?;
    let ends = ecad_repeat::loose_ends(&board, &tracks);
    board.edit(word!("Leave out loose ends"), |e| e.delete(&ends))?;
    filled(&board)
}

/// Vias beside the ground pads of what carries much current, down to the ground of the board.
fn ground_vias(board: &Board, circuit: &Circuit) -> Copper {
    const WIDTH: Nm = 600_000;
    const DRILL: Nm = 300_000;
    let gap = MM / 4;
    let mut out = Copper::default();
    let is_ground = |n: NetId| circuit.nets.get(&n) == Some(&Net::Ground);
    let all: Vec<(NetId, Rect)> = board.footprints.iter().flat_map(pads).collect();
    let is_free = |at: Pt, vias: &[NewVia]| {
        let near = |r: &Rect| {
            let (dx, dy) = ((r.min.x - at.x).max(at.x - r.max.x).max(0), (r.min.y - at.y).max(at.y - r.max.y).max(0));
            f64::from(dx).hypot(f64::from(dy))
        };
        let far = f64::from(WIDTH / 2 + gap);
        let far_from_line = |a: Pt, b: Pt| {
            let (d, v) = ((b - a).vec(), (at - a).vec());
            let t = if d.dot(d) == 0.0 { 0.0 } else { (d.dot(v) / d.dot(d)).clamp(0.0, 1.0) };
            (v.x - t * d.x).hypot(v.y - t * d.y)
        };
        let held = |n: NetId| board.zones.iter().any(|z| z.net == n && z.fills.iter().any(|f| ring_contains(&ring_of(&f.outline), at)));
        all.iter().all(|(_, r)| near(r) >= f64::from(WIDTH / 2 + MM / 10).max(0.0))
            && all.iter().filter(|(n, _)| !is_ground(*n)).all(|(_, r)| near(r) >= far)
            && board.tracks.iter().all(|t| far_from_line(t.start, t.end) >= far + f64::from(t.width / 2))
            && board.vias.iter().map(|v| v.position).chain(vias.iter().map(|v| v.at)).all(|p| p.distance(at) >= 800_000.0)
            && circuit.nets.iter().any(|(n, k)| *k == Net::Ground && held(*n))
    };
    for part in circuit.parts.iter().filter(|p| matches!(p.role, Role::Chip | Role::Fast | Role::Diode | Role::Input | Role::Output | Role::Lower)) {
        let Some(f) = board.footprints.iter().find(|f| f.node == part.node) else { continue };
        for (net, r) in pads(f).filter(|p| is_ground(p.0)) {
            let wanted = if matches!(part.role, Role::Chip | Role::Fast) { 2 } else { 1 };
            let (reach, step) = (WIDTH / 2 + 2 * MM / 5, MM / 10);
            let mut spots = Vec::new();
            let mut y = r.min.y - reach;
            while y <= r.max.y + reach {
                let mut x = r.min.x - reach;
                while x <= r.max.x + reach {
                    spots.push(pt(x, y));
                    x += step;
                }
                y += step;
            }
            let middle = pt((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
            spots.sort_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)));
            for _ in 0..wanted {
                let Some(&at) = spots.iter().find(|p| is_free(**p, &out.vias)) else { break };
                out.vias.push(NewVia { at, width: WIDTH, drill: DRILL, net, in_pad: None, short: None });
            }
        }
    }
    out
}
