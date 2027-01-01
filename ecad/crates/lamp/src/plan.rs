//! Places for the parts that are no lights. What drives a string stands at the same place in each of them, so one is looked
//! for and the others are copies, turned or moved along with their string. Ways are tried out for the best places, and
//! those with the shortest ones win.

use crate::body::{Body, Pose, hits, is_on, mm, turned};
use crate::grid::Frame;
use crate::maze::Shape;
use crate::scene::{Item, Rule, frame_of, task};
use ecad_board::{Board, NetId, is_on_metal};
use ecad_geom::{MM, Vec2};
use ecad_poly::PolySet;
use ecad_roles::{NetKind, Roles};
use rayon::prelude::*;
use std::collections::{BTreeSet, HashMap};

/// What is known before the others get their places.
pub struct Companions<'a> {
    pub board: &'a Board,
    pub roles: &'a Roles,
    /// The lights, string after string, and where each goes: its origin in millimetres and its angle.
    pub lights: &'a [usize],
    pub poses: &'a [Pose],
    pub strings: &'a [usize],
    /// The way through a light that is not turned, in degrees.
    pub own: f64,
    pub area: &'a PolySet,
    /// Parts that get their places here, all besides the lights that can be moved.
    pub free: &'a [usize],
    /// Parts that stay where they are.
    pub fixed: &'a [usize],
    /// So many holes for screws will go to the corners.
    pub holes: usize,
    /// Plugs that go to an edge, and the quarter of a part that is not turned in which their wires go off, if they do,
    /// counterclockwise from the right.
    pub plugs: &'a [(usize, Option<u8>)],
}

/// With more parts than this it is a board with lights and not a lamp.
const MOST_PARTS: usize = 40;
/// Room between two parts, in millimetres, besides what they ask for themselves.
const ROOM: f64 = 0.15;
/// Places for the driver of a string that are tried out with ways, and in which steps they are looked for.
const TRIED: usize = 14;
const STEP: f64 = 0.4;
const COARSE: f64 = 0.2;
/// So many steps the copies may move on from where they belong.
const AWAY: u32 = 20;
const WAYS: [[f64; 2]; 4] = [[0.0, 1.0], [0.0, -1.0], [1.0, 0.0], [-1.0, 0.0]];
/// So many places at the edge are tried for a plug, each with the best drivers, and so much room a screw needs in a corner.
const PLUGS: usize = 10;
const DRIVERS: usize = 3;
const SCREW: f64 = 9.0;
/// So far from both edges is the middle of a screw in a corner.
const HEAD: f64 = 4.0;

/// How a string has to be moved to lie on another one: turned around a point, then shifted.
#[derive(Clone, Copy, Debug)]
struct Motion {
    by: f64,
    from: Vec2,
    to: Vec2,
}

impl Motion {
    fn of(&self, (at, angle): Pose) -> Pose {
        (self.to + turned(at - self.from, self.by), (angle + self.by).rem_euclid(360.0))
    }
}

/// The motions that bring one string to each of them, if all are alike.
fn motions(ask: &Companions, lead: usize) -> Option<Vec<Motion>> {
    let long = ask.strings[0];
    if ask.strings.iter().any(|s| *s != long) {
        return None;
    }
    let first = &ask.poses[lead * long..(lead + 1) * long];
    ask.poses.chunks(long).map(|own| {
        let m = Motion { by: own[0].1 - first[0].1, from: first[0].0, to: own[0].0 };
        let is_same = |(a, b): (&Pose, &Pose)| {
            let (at, angle) = m.of(*a);
            let off = (angle - b.1).rem_euclid(360.0);
            (at - b.0).length() < 0.05 && off.min(360.0 - off) < 0.1
        };
        first.iter().zip(own).all(is_same).then_some(m)
    }).collect()
}

/// The parts that belong to one string alone, in the same order for each string. `None` if they are not alike.
fn clusters(ask: &Companions, bodies: &[Body]) -> Option<Vec<Vec<usize>>> {
    let nets_of = |i: usize| bodies[i].pins.iter().map(|p| p.net).filter(|n| *n != NetId::NONE.0);
    let mut own: Vec<BTreeSet<u32>> = Vec::new();
    let mut first = 0;
    for &long in ask.strings {
        own.push(ask.lights[first..first + long].iter().flat_map(|&i| nets_of(i)).collect());
        first += long;
    }
    let is_shared = |n: u32| {
        matches!(ask.roles.kind(NetId(n)), NetKind::Ground | NetKind::Supply) || own.iter().filter(|o| o.contains(&n)).count() > 1
    };
    let mut out = Vec::new();
    // Nets of the first string by number of discovery, to compare the others with.
    let mut shape: Option<Vec<(String, String, Vec<i64>)>> = None;
    for nets in &own {
        let mut known: Vec<u32> = nets.iter().copied().filter(|n| !is_shared(*n)).collect();
        let lights = known.len();
        let mut parts: Vec<usize> = Vec::new();
        let mut signature = Vec::new();
        loop {
            // In the order of what they are, so that it is the same for each string.
            let joins = |i: &&usize| !parts.contains(i) && nets_of(**i).any(|n| known.contains(&n));
            let key = |i: &&usize| {
                let f = &ask.board.footprints[**i];
                (f.lib_id.clone(), f.value().to_owned(), f.reference().to_owned())
            };
            let Some(&next) = ask.free.iter().filter(joins).min_by_key(key) else { break };
            for n in nets_of(next) {
                if !is_shared(n) && !known.contains(&n) {
                    known.push(n);
                }
            }
            let name = |n: u32| match known.iter().position(|k| *k == n) {
                Some(k) if k < lights => -1,
                Some(k) => (k - lights) as i64 + 1000,
                None => -2 - i64::from(n),
            };
            let f = &ask.board.footprints[next];
            signature.push((f.lib_id.clone(), f.value().to_owned(), bodies[next].pins.iter().map(|p| name(p.net)).collect()));
            parts.push(next);
        }
        if out.iter().flatten().any(|i| parts.contains(i)) || shape.as_ref().is_some_and(|s| *s != signature) {
            return None;
        }
        shape.get_or_insert(signature);
        out.push(parts);
    }
    Some(out)
}

/// Pads that are there already, by net.
type Known = HashMap<u32, Vec<Vec2>>;

struct Plan<'a> {
    ask: &'a Companions<'a>,
    bodies: Vec<Body>,
    frame: Frame,
    /// The string for which places are looked for, and how the others lie to it.
    lead: usize,
    motions: Vec<Motion>,
    clusters: Vec<Vec<usize>>,
    /// What is on the board already, as room that nothing else gets.
    taken: Vec<[Vec2; 4]>,
    /// Where the heads of screws will press, as no copper goes there.
    heads: Vec<Shape>,
    /// The same area without a rim at its edge.
    inner: PolySet,
    rule: Rule,
    /// So far from the middle of a round lamp nothing is in the way of its inner ring.
    core: f64,
    /// The rectangle around all lights.
    field: [Vec2; 4],
}

/// Places for all free parts, or `None` if this is no simple lamp.
pub fn companions(ask: &Companions) -> Option<Vec<(usize, Pose)>> {
    if ask.free.is_empty() || ask.free.len() > MOST_PARTS || ask.strings.is_empty() {
        return None;
    }
    let bodies: Vec<Body> = (0..ask.board.footprints.len()).map(|i| Body::of(ask.board, i)).collect();
    let ways: Vec<Pose> = ask.poses.iter().map(|(at, angle)| (*at, angle + ask.own)).collect();
    let frame = frame_of(ask.area, &ways)?;
    let clusters = clusters(ask, &bodies)?;
    // Of rows one in the middle, as those at the ends have screws beside them.
    let lead = if frame == Frame::Flat { ask.strings.len() / 2 } else { 0 };
    // Strings that do not lie alike each get their own places.
    let motions = motions(ask, lead).unwrap_or_default();
    let rule = Rule::of(ask.board);
    let mut inner = ask.area.clone();
    inner.inflate(-(rule.edge * f64::from(MM)) as i32, ecad_poly::Corners::RoundAll, 10_000);
    let taken = ask.lights.iter().zip(ask.poses).map(|(&i, p)| bodies[i].yard(*p, ROOM));
    let taken = taken.chain(ask.fixed.iter().map(|&i| bodies[i].yard(Body::pose(ask.board, i), ROOM)));
    let b = ask.area.bounds();
    let corners = if ask.holes > 0 && frame == Frame::Flat { 4 } else { 0 };
    let screws = [(b.min.x, b.min.y), (b.max.x, b.min.y), (b.max.x, b.max.y), (b.min.x, b.max.y)].into_iter().take(corners).map(|(x, y)| {
        let at = mm(ecad_geom::pt(x, y));
        [[-SCREW, -SCREW], [SCREW, -SCREW], [SCREW, SCREW], [-SCREW, SCREW]].map(|[x, y]| at + Vec2::new(x, y))
    });
    let taken = taken.chain(screws).collect();
    let (near, half) = (HEAD, HEAD - rule.clearance - 0.5);
    let heads = [(b.min.x, b.min.y, 1.0, 1.0), (b.max.x, b.min.y, -1.0, 1.0), (b.max.x, b.max.y, -1.0, -1.0), (b.min.x, b.max.y, 1.0, -1.0)];
    let heads = heads.into_iter().take(corners).map(|(x, y, h, v)| mm(ecad_geom::pt(x, y)) + Vec2::new(h, v).scaled(near));
    let heads = heads.map(|at| Shape::Line { a: at, b: at, half }).collect();
    let core = match frame {
        Frame::Round(middle) => {
            let sides = ask.lights.iter().zip(ask.poses).flat_map(|(&i, p)| {
                let y = bodies[i].yard(*p, 0.0);
                (0..4).flat_map(move |k| [y[k], (y[k] + y[(k + 1) % 4]).scaled(0.5)])
            });
            sides.map(|p| (p - middle).length()).fold(f64::INFINITY, f64::min)
        }
        Frame::Flat => f64::INFINITY,
    };
    let all: Vec<Vec2> = ask.lights.iter().zip(ask.poses).flat_map(|(&i, p)| bodies[i].yard(*p, 0.0)).collect();
    let low = all.iter().fold(all[0], |a, p| Vec2::new(a.x.min(p.x), a.y.min(p.y)));
    let high = all.iter().fold(all[0], |a, p| Vec2::new(a.x.max(p.x), a.y.max(p.y)));
    let field = [low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)];
    let plan = Plan { ask, bodies, frame, lead, motions, clusters, taken, heads, inner, rule, core, field };
    plan.search()
}

impl Plan<'_> {
    fn is_free(&self, body: usize, pose: Pose, own: &[(usize, Pose)]) -> bool {
        let yard = self.bodies[body].yard(pose, 0.0);
        is_on(&self.inner, &yard)
            && !self.taken.iter().any(|t| hits(t, &yard))
            && !own.iter().any(|(i, p)| hits(&self.bodies[*i].yard(*p, ROOM), &yard))
    }

    /// How far the pads of a part are from others of their nets.
    fn pull(&self, body: usize, pose: Pose, known: &Known) -> f64 {
        const FAR: f64 = 25.0;
        self.bodies[body].pads(pose).filter(|p| p.0 != NetId::NONE.0).map(|(net, shape)| {
            let at = shape.middle();
            let near = known.get(&net).map_or(0.0, |k| k.iter().map(|p| (*p - at).length()).fold(FAR, f64::min));
            near * if self.ask.roles.kind(NetId(net)) == NetKind::Signal { 1.0 } else { 0.5 }
        }).sum()
    }

    fn learn(&self, known: &mut Known, body: usize, pose: Pose) {
        for (net, shape) in self.bodies[body].pads(pose) {
            known.entry(net).or_default().push(shape.middle());
        }
    }

    /// Angles that fit the frame at a place.
    fn angles(&self, at: Vec2) -> [f64; 4] {
        let base = match self.frame {
            Frame::Round(middle) if (at - middle).length() > 1.0 => self.frame.of(at)[1].to_degrees(),
            _ => 0.0,
        };
        [0.0, 90.0, 180.0, 270.0].map(|a| (base + a).rem_euclid(360.0))
    }

    /// All places on the board within some way of a point, for the middle of a part.
    fn places(&self, around: Vec2, far: f64) -> Vec<Vec2> {
        let n = (far / STEP).ceil() as i32;
        let mut out = Vec::new();
        for x in -n..=n {
            for y in -n..=n {
                let d = Vec2::new(f64::from(x) * STEP, f64::from(y) * STEP);
                let p = match self.frame {
                    // Steps along circles and spokes, so that what turns with the frame can stand at the same angles.
                    Frame::Round(_) => {
                        let [u, v] = self.frame.of(around);
                        let u = u + d.x;
                        if u < 0.2 {
                            continue;
                        }
                        self.frame.at([u, v + d.y / u.max(2.0)])
                    }
                    Frame::Flat => around + d,
                };
                if d.length() <= far && self.ask.area.contains(p.scaled(f64::from(MM)).round()) {
                    out.push(p);
                }
            }
        }
        out
    }

    /// The best places of a part, the best one first, none like another before it.
    fn best(&self, body: usize, around: &[Vec2], known: &Known, own: &[(usize, Pose)], copies: bool, most: usize) -> Vec<Pose> {
        let all = around.par_iter().flat_map_iter(|&at| self.angles(at).map(|a| self.bodies[body].around(at, a)));
        let mut all: Vec<(f64, Pose)> = all.map(|pose| (self.pull(body, pose, known), pose)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Those between the lights first. Beside the lights their copper has to be cut in some other way.
        let (within, beside): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| self.is_inside(body, p.1));
        let mut found = self.pick(body, within, own, copies, most);
        if most > 1 || found.is_empty() {
            found.extend(self.pick(body, beside, own, copies, most));
        }
        found
    }

    fn is_inside(&self, body: usize, pose: Pose) -> bool {
        match self.frame {
            Frame::Round(middle) => self.bodies[body].yard(pose, 0.0).iter().all(|c| (*c - middle).length() < self.core),
            // Beside the field of the lights, so that nothing has to go between them.
            Frame::Flat => !hits(&self.field, &self.bodies[body].yard(pose, 0.0)),
        }
    }

    fn pick(&self, body: usize, all: Vec<(f64, Pose)>, own: &[(usize, Pose)], copies: bool, most: usize) -> Vec<Pose> {
        let mut out: Vec<Pose> = Vec::new();
        for (_, pose) in all {
            let is_like = |o: &Pose| {
                let off = (o.1 - pose.1).rem_euclid(360.0);
                (o.0 - pose.0).length() < 1.2 && off.min(360.0 - off) < 45.0
            };
            if out.iter().any(is_like) || !self.is_free(body, pose, own) {
                continue;
            }
            if copies {
                // Its copies must not lie on it, nor on anything else.
                let poses: Vec<Pose> = self.motions.iter().map(|m| m.of(pose)).collect();
                let yard = self.bodies[body].yard(pose, ROOM);
                let is_good = |p: &Pose| self.is_free(body, *p, own) && !hits(&yard, &self.bodies[body].yard(*p, 0.0));
                if !poses[1..].iter().all(is_good) {
                    continue;
                }
            }
            out.push(pose);
            if out.len() == most {
                break;
            }
        }
        out
    }

    fn search(&self) -> Option<Vec<(usize, Pose)>> {
        let ask = self.ask;
        let mut known = Known::new();
        for (&i, pose) in ask.lights.iter().zip(ask.poses) {
            self.learn(&mut known, i, *pose);
        }
        ask.fixed.iter().for_each(|&i| self.learn(&mut known, i, Body::pose(ask.board, i)));
        let mut rest: Vec<usize> = ask.free.iter().copied().filter(|i| !self.clusters.iter().any(|c| c.contains(i))).collect();
        rest.sort_by(|a, b| self.bodies[*b].size().total_cmp(&self.bodies[*a].size()));
        // The largest of the others, mostly a plug, stands in the middle of a round lamp, and all strings are as far from it.
        let starts: Vec<Vec<(usize, Pose)>> = match (self.frame, rest.first()) {
            (Frame::Round(middle), Some(&i)) => {
                let all = [0.0, 90.0, 180.0, 270.0].map(|a| (i, self.bodies[i].around(middle, a)));
                let all: Vec<_> = all.into_iter().filter(|(i, p)| self.is_free(*i, *p, &[])).map(|p| vec![p]).collect();
                // The plug is there already on a board that somebody made.
                if all.is_empty() { vec![Vec::new()] } else { all }
            }
            _ => vec![Vec::new()],
        };
        let is_round = matches!(self.frame, Frame::Round(_));
        let mut tries: Vec<Vec<(usize, Pose)>> = Vec::new();
        for start in &starts {
            let mut known = known.clone();
            start.iter().for_each(|(i, p)| self.learn(&mut known, *i, *p));
            tries.extend(self.with_clusters(start, &known));
        }
        if !is_round {
            tries = self.with_plugs(tries);
        }

        let whole = |own: Vec<(usize, Pose)>| self.with_rest(own, &rest);
        let done: Vec<Vec<(usize, Pose)>> = tries.into_par_iter().filter_map(whole).collect();
        let (within, beside): (Vec<_>, Vec<_>) = done.into_iter().partition(|own| own.iter().all(|(i, p)| self.is_inside(*i, *p)));
        let best = |all: Vec<Vec<(usize, Pose)>>| {
            let ranked = all.into_par_iter().map(|own| (self.rank(&own), own));
            ranked.min_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)))
        };
        let first = best(within);
        if first.as_ref().is_some_and(|f| f.0.0 == 0) {
            return first.map(|f| f.1);
        }
        let second = best(beside);
        first.into_iter().chain(second).min_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1))).map(|f| f.1)
    }

    /// The drivers of all rows with plugs at the edge, in several places, as no wire is to lie over a light.
    fn with_plugs(&self, tries: Vec<Vec<(usize, Pose)>>) -> Vec<Vec<(usize, Pose)>> {
        let plugs: Vec<&(usize, Option<u8>)> = self.ask.plugs.iter().filter(|p| self.ask.free.contains(&p.0)).collect();
        let b = self.ask.area.bounds();
        let (min, max) = (mm(b.min), mm(b.max));
        let one = |drivers: Vec<(usize, Pose)>| -> Vec<Vec<(usize, Pose)>> {
            let mut all = vec![Vec::new()];
            for (i, facing) in &plugs {
                all = all.into_iter().flat_map(|own| {
                    let mut known = Known::new();
                    self.ask.lights.iter().zip(self.ask.poses).for_each(|(&i, p)| self.learn(&mut known, i, *p));
                    own.iter().chain(&drivers).for_each(|(i, p)| self.learn(&mut known, *i, *p));
                    let mut found: Vec<(f64, Pose)> = Vec::new();
                    for side in 0..4u8 {
                        let out = [Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)][usize::from(side)];
                        let angles: Vec<u8> = facing.map_or((0..4).collect(), |f| vec![(side + 4 - f) % 4]);
                        for angle in angles.into_iter().map(|a| f64::from(a) * 90.0) {
                            // Its room ends where copper has to end.
                            let yard = self.bodies[*i].yard((Vec2::default(), angle), self.rule.edge + 0.05);
                            let reach = yard.iter().map(|p| p.dot(out)).fold(f64::NEG_INFINITY, f64::max);
                            let edge = [max.x, -min.y, -min.x, max.y][usize::from(side)];
                            let (from, to) = if out.x != 0.0 { (min.y, max.y) } else { (min.x, max.x) };
                            for k in 0..((to - from) as usize) {
                                let along = Vec2::new(out.y.abs(), out.x.abs()).scaled(from + 0.5 + k as f64);
                                let pose = (along + out.scaled(edge - reach), angle);
                                if self.is_free(*i, pose, &own) {
                                    found.push((self.pull(*i, pose, &known), pose));
                                }
                            }
                        }
                    }
                    found.sort_by(|a, b| self.is_inside(*i, b.1).cmp(&self.is_inside(*i, a.1)).then(a.0.total_cmp(&b.0)));
                    let mut best: Vec<Pose> = Vec::new();
                    for (_, pose) in found {
                        if best.len() < PLUGS && best.iter().all(|o| (o.0 - pose.0).length() > 4.0) {
                            best.push(pose);
                        }
                    }
                    best.into_iter().map(|pose| own.iter().copied().chain([(*i, pose)]).collect()).collect::<Vec<_>>()
                }).collect();
            }
            all.into_iter().filter_map(|own| self.with_copies(own, &drivers)).collect()
        };
        tries.into_iter().take(DRIVERS).flat_map(one).collect()
    }

    /// Places for what drives the strings, some good ones.
    fn with_clusters(&self, start: &[(usize, Pose)], known: &Known) -> Vec<Vec<(usize, Pose)>> {
        let Some(first) = self.clusters.get(self.lead).filter(|c| !c.is_empty()) else { return vec![start.to_vec()] };
        // The one with the most pads leads.
        let sorted = |own: &[usize]| {
            let mut order = own.to_vec();
            order.sort_by_key(|i| std::cmp::Reverse(self.bodies[*i].pins.len()));
            order
        };
        let order = sorted(first);
        let near = |i: usize| {
            let mut ends = self.bodies[i].pins.iter().filter(|p| self.ask.roles.kind(NetId(p.net)) == NetKind::Signal);
            let at = ends.find_map(|p| known.get(&p.net)?.first().copied());
            match self.frame {
                // From an outer ring it is far to the middle.
                Frame::Round(middle) if self.motions.is_empty() => self.places(middle, self.core.max(18.0)),
                _ => self.places(at.unwrap_or(self.ask.poses[0].0), 18.0),
            }
        };
        let places = near(order[0]);
        let is_round = matches!(self.frame, Frame::Round(_)) && !self.motions.is_empty();
        let spread = |own: &[(usize, Pose)]| -> Vec<(usize, Pose)> {
            let copies = (0..self.clusters.len()).filter(|k| is_round && *k != self.lead).flat_map(|k| self.copy(own, k, Vec2::default()));
            start.iter().copied().chain(own.iter().copied()).chain(copies).collect()
        };
        let leaders = self.best(order[0], &places, known, start, is_round, TRIED);

        // All of a string around the place of the one that leads.
        let rest = |known: &mut Known, own: &mut Vec<(usize, Pose)>, order: &[usize], lead: Pose| {
            self.learn(known, order[0], lead);
            own.push((order[0], lead));
            for &i in &order[1..] {
                let near = self.places(lead.0, self.bodies[order[0]].longest() + 2.0 * self.bodies[i].longest() + 3.0);
                let pose = *self.best(i, &near, known, &spread(own), is_round, 1).first()?;
                self.learn(known, i, pose);
                own.push((i, pose));
            }
            Some(())
        };
        let one = |lead: Pose| {
            let (mut own, mut known) = (Vec::new(), known.clone());
            rest(&mut known, &mut own, &order, lead)?;
            for k in (0..self.clusters.len()).filter(|k| self.motions.is_empty() && *k != self.lead) {
                let order = sorted(&self.clusters[k]);
                let lead = *self.best(order[0], &near(order[0]), &known, &spread(&own), false, 1).first()?;
                rest(&mut known, &mut own, &order, lead)?;
            }
            Some(spread(&own))
        };
        leaders.into_par_iter().filter_map(one).collect()
    }

    /// What drives the leading string, for another one, and moved on by something.
    fn copy(&self, own: &[(usize, Pose)], k: usize, by: Vec2) -> Vec<(usize, Pose)> {
        own.iter().filter_map(|(i, p)| {
            let (at, angle) = self.motions[k].of(*p);
            Some((self.clusters[k][self.clusters[self.lead].iter().position(|f| f == i)?], (at + by, angle)))
        }).collect()
    }

    /// The drivers of all rows beside what is there already. Each moves on a little if something is in its way, such as the
    /// plug or a screw in the corner. Those nearest to the plug go first, so that they can push on the others.
    fn with_copies(&self, mut all: Vec<(usize, Pose)>, own: &[(usize, Pose)]) -> Option<Vec<(usize, Pose)>> {
        let place = |k: usize| if self.motions.is_empty() { Vec2::default() } else { self.copy(own, k, Vec2::default()).first().map_or(Vec2::default(), |c| c.1.0) };
        let there = self.ask.plugs.iter().find(|p| self.ask.fixed.contains(&p.0)).map(|p| Body::pose(self.ask.board, p.0));
        let plug = all.first().map(|p| p.1).or(there).map(|p| p.0);
        let mut order: Vec<usize> = (0..self.clusters.len()).collect();
        order.sort_by(|a, b| {
            let far = |k: usize| plug.map_or(0.0, |p| (place(k) - p).length());
            far(*a).total_cmp(&far(*b))
        });
        if self.motions.is_empty() {
            let is_good = own.iter().all(|(i, p)| self.is_free(*i, *p, &all));
            all.extend(own);
            return is_good.then_some(all);
        }
        for k in order {
            let ways = (0..=AWAY).flat_map(|n| WAYS.map(|w| Vec2::new(w[0], w[1]).scaled(f64::from(n) * STEP)));
            let found = ways.map(|by| self.copy(own, k, by)).find(|c| c.iter().all(|(i, p)| self.is_free(*i, *p, &all)))?;
            all.extend(found);
        }
        Some(all)
    }

    /// The parts that belong to all strings, one after the other where it is best.
    fn with_rest(&self, mut own: Vec<(usize, Pose)>, rest: &[usize]) -> Option<Vec<(usize, Pose)>> {
        let mut known = Known::new();
        own.iter().for_each(|(i, p)| self.learn(&mut known, *i, *p));
        self.ask.fixed.iter().for_each(|&i| self.learn(&mut known, i, Body::pose(self.ask.board, i)));
        // Around the plug, whatever else there is.
        let there = |i: usize| self.ask.fixed.contains(&i).then(|| (i, Body::pose(self.ask.board, i)));
        let plug = self.ask.plugs.first().and_then(|p| own.iter().find(|o| o.0 == p.0).copied().or(there(p.0)));
        let start = plug.or(own.first().filter(|o| Some(&o.0) == rest.first()).copied()).map(|o| o.1.0);
        for &i in rest {
            if own.iter().any(|o| o.0 == i) {
                continue;
            }
            let around = start.unwrap_or(self.ask.poses[0].0);
            let pose = *self.best(i, &self.places(around, 14.0), &known, &own, false, 1).first()?;
            self.learn(&mut known, i, pose);
            own.push((i, pose));
        }
        Some(own)
    }

    /// How many nets stay open with these places, and how long the ways of the others are.
    fn rank(&self, own: &[(usize, Pose)]) -> (usize, f64) {
        let ask = self.ask;
        let lights = ask.lights.iter().zip(ask.poses).map(|(&i, p)| Item { body: &self.bodies[i], pose: *p, is_light: true });
        let fixed = ask.fixed.iter().map(|&i| Item { body: &self.bodies[i], pose: Body::pose(ask.board, i), is_light: false });
        let others = own.iter().map(|(i, p)| Item { body: &self.bodies[*i], pose: *p, is_light: false });
        let items: Vec<Item> = lights.chain(fixed).chain(others).collect();
        let size = ask.area.area().abs() / f64::from(MM).powi(2);
        let step = COARSE.max((size / 200_000.0).sqrt());
        let mut task = task(&items, ask.area, self.frame, self.rule, ask.roles, is_on_metal(&ask.board.doc), step);
        task.blocks.extend(&self.heads);
        task.solve().rank()
    }
}
