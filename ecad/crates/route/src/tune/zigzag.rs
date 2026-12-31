//! Leads a pair over the board in a slight zigzag, so that both of its lines cross the glass threads of the board
//! instead of running along on them.

use super::field::Wanted;
use super::room::{Base, Side};
use super::{Laid, Pattern, STAGES, Shaped, Tuner};
use crate::chain::Chain;
use crate::world::{ROOT, World};
use ecad_board::{Layer, NetId};
use ecad_geom::{Nm, Vec2};
use std::collections::HashMap;

/// How a pair goes from side to side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zigzag {
    /// Between the way and the straight line, in degrees.
    pub angle: f64,
    /// From the one side to the other.
    pub wide: Nm,
    /// Less than this is no use.
    pub least: Nm,
}

/// One stretch that was led like that.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zigzagged {
    /// Of the straight line that was there before.
    pub length: f64,
    /// How far it goes from side to side in the mean.
    pub wide: f64,
}

impl Tuner {
    /// Leads all straight stretches of the pair in a zigzag where there is room, and gives what became of them.
    pub(crate) fn weave(&mut self, world: &mut World, zigzag: &Zigzag) -> Vec<Zigzagged> {
        self.take_back(world);
        self.laid.clear();
        self.stage = STAGES[0];
        let mut done = Vec::new();
        for f in 0..self.fields.len() {
            // Learns what is closer than it seemed, and tries again with less.
            let mut learned = HashMap::new();
            for _ in 0..6 {
                let Some((laid, told)) = self.led(world, f, zigzag, &learned) else { break };
                let close = self.too_close(world, &laid, false);
                let Some(close) = close else { break };
                if close.is_empty() {
                    self.laid.push(laid);
                    done.push(told);
                    break;
                }
                let mut is_news = false;
                for hit in close {
                    let known = learned.entry(hit.item).or_insert(-1);
                    is_news |= hit.clearance > *known;
                    *known = hit.clearance.max(*known);
                }
                if !is_news {
                    break;
                }
            }
        }
        if !self.laid.is_empty() {
            self.put(world, ROOT);
        }
        done
    }

    fn led(
        &self,
        world: &World,
        f: usize,
        zigzag: &Zigzag,
        learned: &HashMap<crate::world::ItemId, Nm>,
    ) -> Option<(Laid, Zigzagged)> {
        let field = &self.fields[f];
        let base = Base::new(&field.base);
        let line = &self.lines[field.parts[0].0];
        let (width, off) = (f64::from(line.width), field.off());
        let slope = zigzag.angle.to_radians().tan();
        let end = 2.0 * (off + width);
        // Two crossings are the least that treats both lines alike.
        if base.length < 2.0 * end + 2.0 * f64::from(zigzag.least) / slope {
            return None;
        }
        let laid: Vec<_> = self.laid.iter().flat_map(|l| &l.chains).flat_map(|c| c.iter()).collect();
        let reach = f64::from(zigzag.wide) / 2.0;
        let step = (reach / 8.0).clamp(20_000.0, 100_000.0);
        let wanted = Wanted {
            lines: &self.lines,
            own: &self.own,
            laid: &laid,
            learned,
            apart: (4.0 * width.max(field.gap(&self.lines).unwrap_or(0.0))) as Nm,
            step,
            height: f64::from(zigzag.wide),
            pushes: false,
        };
        let mut room = wanted.room(world, ROOT, field);
        self.task.keep.iter().for_each(|side| room.close_along(side));
        let count = room.count();
        // How far it may go on each side so that it can still come back in time for what follows.
        let [mut up, mut down] = Side::BOTH.map(|side| (0..count).map(|i| room.over(side, i, i + 1)).collect::<Vec<f64>>());
        let place = |i: usize| (i as f64 + 0.5) * step;
        for limit in [&mut up, &mut down] {
            for i in 0..count {
                let ends = (place(i) - end).min(base.length - end - place(i)).max(0.0) * slope;
                // The piece of the way in this step reaches a little further than its middle.
                limit[i] = (limit[i] - slope * step).max(0.0).min(ends);
            }
            for i in 1..count {
                limit[i] = limit[i].min(limit[i - 1] + slope * step);
            }
            for i in (1..count).rev() {
                limit[i - 1] = limit[i - 1].min(limit[i] + slope * step);
            }
        }
        // From one side to the other as far as wanted, wherever the room lies.
        let wide = f64::from(zigzag.wide);
        let mut way = vec![Vec2::new(end, 0.0)];
        let mut side = if up.iter().sum::<f64>() >= down.iter().sum::<f64>() { 1.0 } else { -1.0 };
        let (mut y, mut x) = (0.0, end);
        let mut turned = 0.0;
        // At first only to half of it, then all the way.
        let mut goal = reach;
        while x < base.length - end - 1.0 {
            let i = ((x / step) as usize).min(count - 1);
            let next = (x + step).min(base.length - end);
            let j = ((next / step) as usize).min(count - 1);
            let ahead = y + side * slope * (next - x);
            let limit = if side > 0.0 { up[j].min(up[i] + slope * step) } else { down[j].min(down[i] + slope * step) };
            let is_far = (ahead - turned) * side > goal;
            if ahead * side > limit || is_far {
                if x - way[way.len() - 1].x > 1.0 {
                    way.push(Vec2::new(x, y));
                }
                side = -side;
                turned = y;
                goal = wide;
                // Held between two sides, it goes on straight.
                let back = y + side * slope * (next - x);
                let limit = if side > 0.0 { up[j] } else { down[j] };
                if back * side > limit {
                    way.push(Vec2::new(next, y.clamp(-down[j], up[j])));
                    y = way[way.len() - 1].y;
                    x = next;
                    continue;
                }
                y = back;
            } else {
                y = ahead;
            }
            x = next;
        }
        way.push(Vec2::new(base.length - end, 0.0));
        let turns: Vec<f64> = way.windows(2).map(|w| (w[1].y - w[0].y).abs()).collect();
        let across: f64 = turns.iter().map(|t| t * t).sum::<f64>() / turns.iter().sum::<f64>().max(1.0);
        if across < f64::from(zigzag.least) {
            return None;
        }
        let mut chains = Vec::new();
        for &off in &field.offs {
            let mut points = vec![Vec2::new(0.0, off)];
            for (i, &p) in way.iter().enumerate() {
                let dir = |a: Vec2, b: Vec2| (b - a).scaled(1.0 / (b - a).length().max(1.0));
                let flat = Vec2::new(1.0, 0.0);
                let before = if i == 0 { flat } else { dir(way[i - 1], p) };
                let after = if i + 1 == way.len() { flat } else { dir(p, way[i + 1]) };
                // Where the two lines beside the way meet.
                let sum = before + after;
                let across = Vec2::new(-sum.y, sum.x);
                points.push(p + across.scaled(off / (1.0 + before.dot(after))));
            }
            points.push(Vec2::new(base.length, off));
            let mut chain = Chain::default();
            points.iter().for_each(|&p| chain.push(base.point(p).round()));
            chains.push(chain);
        }
        let long: f64 = way.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let shaped = Shaped {
            pattern: Pattern::Auto,
            points: chains.iter().map(|c| c.points().to_vec()).collect(),
            net: NetId(line.net.code().unwrap_or(0)),
            layer: self.layers.layer(line.layer()).unwrap_or(Layer::F_CU),
            gain: (long - (base.length - 2.0 * end)).round() as Nm,
            height: across.round() as Nm,
            space: 0,
            gap: field.gap(&self.lines).map(|g| g.round() as Nm),
        };
        Some((Laid { field: f, chains, shaped }, Zigzagged { length: base.length * 1e-6, wide: across * 1e-6 }))
    }
}
