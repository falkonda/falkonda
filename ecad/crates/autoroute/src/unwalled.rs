//! Takes vias that were [led out](crate::fanout) away again where they shut others in.

use crate::Copper;
use crate::balls::Site;
use crate::task::Task;
use crate::world::{Handle, Piece, World};
use ecad_geom::{Pt, Vec2};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// So far from the last row of balls a line is out, in nanometres.
const OUT: f64 = 3_000_000.0;
/// Places from one ball to the next. The middle between four balls is one of them.
const STEPS: f64 = 8.0;

/// A chip with many balls and what lies around it.
struct Chip<'a> {
    task: &'a Task,
    middle: Vec2,
    /// From one ball to the next, and the other way.
    along: Vec2,
    aside: Vec2,
    pitch: f64,
    /// From the middle to the last places between balls.
    far: [f64; 2],
}

impl<'a> Chip<'a> {
    fn new(task: &'a Task, sites: &[&Site]) -> Option<Chip<'a>> {
        let (first, pitch) = (sites.first()?.at, sites[0].pitch);
        let along = sites.iter().map(|s| s.at - first).find(|d| (0.95..1.05).contains(&(d.length() / pitch)))?;
        let along = along.scaled(1.0 / along.length());
        let aside = Vec2::new(-along.y, along.x);
        let places = |way: Vec2| sites.iter().map(|s| (s.at - first).dot(way)).fold((f64::INFINITY, f64::NEG_INFINITY), |r, v| (r.0.min(v), r.1.max(v)));
        let (x, y) = (places(along), places(aside));
        // One of the places has to be there, so that all others are.
        let whole = |r: (f64, f64)| ((r.0 + r.1) / 2.0 / pitch).round() * pitch;
        let middle = first + along.scaled(whole(x)) + aside.scaled(whole(y));
        Some(Chip { task, middle, along, aside, pitch, far: [(x.1 - x.0) / 2.0 + pitch, (y.1 - y.0) / 2.0 + pitch] })
    }

    fn place(&self, (i, k): (i32, i32)) -> Vec2 {
        let step = self.pitch / STEPS;
        self.middle + self.along.scaled(f64::from(i) * step) + self.aside.scaled(f64::from(k) * step)
    }

    fn at(&self, p: Vec2) -> (i32, i32) {
        let [i, k] = [self.along, self.aside].map(|way| ((p - self.middle).dot(way) * STEPS / self.pitch).round() as i32);
        (i, k)
    }

    /// How far outside of the last row a place is, less than nothing below the chip.
    fn outside(&self, p: Vec2) -> f64 {
        ((p - self.middle).dot(self.along).abs() - self.far[0]).max((p - self.middle).dot(self.aside).abs() - self.far[1])
    }

    /// Whether a line can get away from a ball, by any layer, if nothing else is there but what does not move.
    fn lets_out(&self, world: &World<'_>, ball: u32) -> bool {
        let task = self.task;
        let pin = &task.pins[ball as usize];
        let net = &task.nets[pin.net as usize];
        let Some(class) = task.classes.get(net.class) else { return true };
        let via = class.small_via.unwrap_or(class.via);
        let layers = task.layers.len();
        // Another part that it is joined to counts as well.
        let ends: Vec<_> = net.pins.iter().map(|&p| &task.pins[p as usize]).filter(|p| self.outside(p.center) > 0.0 || p.is_pad && p.layers() & pin.layers() == 0).collect();
        let is_end = |layer: usize, at: Vec2| ends.iter().any(|p| p.layers() >> layer & 1 == 1 && (p.center - at).length() < p.width / 2.0 + self.pitch / STEPS);
        let mut seen: HashSet<(usize, (i32, i32))> = HashSet::new();
        let mut room_for_via: HashMap<(i32, i32), bool> = HashMap::new();
        let mut open = BinaryHeap::new();
        // What is further outside comes first.
        let mut go = |layer: usize, at: (i32, i32), open: &mut BinaryHeap<_>| {
            if seen.insert((layer, at)) {
                open.push((Reverse((-self.outside(self.place(at))) as i64), layer, at));
            }
        };
        (0..layers).filter(|l| pin.layers() >> l & 1 == 1).for_each(|l| go(l, self.at(pin.center), &mut open));
        while let Some((_, layer, at)) = open.pop() {
            let from = self.place(at);
            if self.outside(from) > OUT || is_end(layer, from) {
                return true;
            }
            for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))).filter(|&w| w != (0, 0)) {
                let next = (at.0 + x, at.1 + y);
                let to = self.place(next);
                let half = net.neck.get(layer).copied().unwrap_or(net.width[layer]) / 2.0;
                if task.area.contains(to) && world.fits(&Piece { net: pin.net, layers: 1 << layer, a: from, b: to, half, drill: 0.0 }) {
                    go(layer, next, &mut open);
                }
            }
            let all = if layers < 32 { (1u32 << layers) - 1 } else { u32::MAX };
            let fits = || !net.no_vias && world.fits(&Piece { net: pin.net, layers: all, a: from, b: from, half: via.width / 2.0, drill: via.drill });
            if *room_for_via.entry(at).or_insert_with(fits) {
                (0..layers).filter(|l| net.barred >> l & 1 == 0).for_each(|l| go(l, at, &mut open));
            }
        }
        false
    }
}

/// Takes vias away again that shut others in, until every ball gets away from its chip that could without them. A supply without a
/// plane is often too wide to pass between two of them. Only what is around the chips is looked at: maps of the whole board would
/// take longer than all the rest of leading out.
pub fn without_walls(task: &Task, copper: &mut Copper) {
    /// So often it takes more of them away, each time further around.
    const ROUNDS: usize = 4;
    let mut world = World::new(task);
    world.may_touch_own = true;
    for number in 0..task.sites.last().map_or(0, |s| s.chip + 1) {
        let sites: Vec<&Site> = task.sites.iter().filter(|s| s.chip == number).collect();
        let Some(chip) = Chip::new(task, &sites) else { continue };
        // Nets that only join balls of this chip have no need to get out.
        let leaves = |net: u32| task.nets[net as usize].pins.iter().any(|&p| chip.outside(task.pins[p as usize].center) > 0.0);
        let is_ball = |p: u32| {
            let pin = &task.pins[p as usize];
            pin.is_pad && pin.net != 0 && pin.layers() & sites[0].balls != 0 && chip.outside(pin.center) < 0.0
        };
        let mut balls: Vec<u32> = (0..task.pins.len() as u32).filter(|&p| is_ball(p)).filter(|&p| {
            let net = &task.nets[task.pins[p as usize].net as usize];
            net.planes.is_empty() && net.pins.len() > 1 && leaves(task.pins[p as usize].net)
        }).collect();
        let shut_in = |world: &World<'_>, balls: &[u32]| balls.par_iter().copied().filter(|&b| !chip.lets_out(world, b)).collect::<Vec<u32>>();
        let mut never: Option<Vec<u32>> = None;
        for round in 1..ROUNDS {
            let laid: Vec<Handle> = copper.pieces(task).into_iter().map(|p| world.add(p)).collect();
            balls = shut_in(&world, &balls);
            laid.into_iter().for_each(|h| world.remove(h));
            if !balls.is_empty() {
                let never = never.get_or_insert_with(|| shut_in(&world, &balls));
                balls.retain(|b| !never.contains(b));
            }
            if balls.is_empty() {
                break;
            }
            let near = |at: Pt, net: u32| balls.iter().map(|&b| &task.pins[b as usize]).any(|p| task.on_board(p.net) != net && (p.center - at.vec()).length() < (0.3 + round as f64) * chip.pitch);
            let gone: HashSet<Pt> = copper.vias.iter().filter(|v| near(v.at, v.net.0)).map(|v| v.at).collect();
            copper.vias.retain(|v| !gone.contains(&v.at));
            copper.tracks.retain(|t| !gone.contains(&t.a) && !gone.contains(&t.b));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewVia;
    use ecad_board::Board;
    use ecad_rules::{Rules, Settings};
    use ecad_shape::Places;

    #[test]
    fn a_ball_between_the_vias_of_others_gets_out_again() {
        // Ten rows of ten balls, and no track passes between two of them. A is far inside.
        let ball = |i: usize| {
            let (x, y) = (i % 10, i / 10);
            let net = if (x, y) == (4, 4) { "A".into() } else { format!("N{i}") };
            format!(r#"(pad "{i}" smd circle (at {} {}) (size 0.5 0.5) (layers "F.Cu") (net "{net}") (uuid "u{i}"))"#, x as f64 * 0.8, y as f64 * 0.8)
        };
        let chip: String = (0..100).map(ball).collect();
        let board = Board::parse(format!(
            r#"(kicad_pcb (version 20260710) (generator "x")
            (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
            (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts"))
            (footprint "U" (layer "F.Cu") (uuid "u") (at 5 5) {chip})
            (footprint "R" (layer "F.Cu") (uuid "r") (at 18 18) (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A") (uuid "r1"))))"#
        ))
        .unwrap();
        let project = serde_json::json!({"board": {"design_settings": {"rules": {"min_hole_clearance": 0.1, "min_via_diameter": 0.4, "min_through_hole_diameter": 0.2, "min_clearance": 0.1, "min_track_width": 0.1}}}, "net_settings": {"classes": [
            {"name": "Default", "clearance": 0.112, "track_width": 0.12, "via_diameter": 0.4, "via_drill": 0.2}
        ], "meta": {"version": 3}}});
        let places = Places::new(&board);
        let rules = Rules::new(&board, Settings::new(&board, &project), None, &places);
        let task = Task::new(&board, &rules, &places);
        let via = |x: f64, y: f64, net: &str| NewVia {
            at: Vec2::new((5.0 + 0.8 * x) * 1e6, (5.0 + 0.8 * y) * 1e6).round(),
            width: 400_000,
            drill: 200_000,
            net: ecad_board::NetId(board.nets.iter().position(|n| n == net).unwrap() as u32),
            in_pad: None,
            short: None,
        };
        let around = [via(3.5, 3.5, "N33"), via(4.5, 3.5, "N35"), via(3.5, 4.5, "N53"), via(4.5, 4.5, "N55")];
        let far = via(0.5, 0.5, "N0");
        let mut copper = Copper { vias: around.into_iter().chain([far.clone()]).collect(), ..Copper::default() };
        without_walls(&task, &mut copper);

        assert_eq!(copper.vias, [far]);
    }
}
