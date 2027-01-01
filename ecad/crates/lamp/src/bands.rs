//! Shares a board out among the nets of its lights the way people draw it: each ring or row of lights is a band, and the
//! cut between two nets goes straight across it, through the middle of a light. Where something else is in the way, or
//! in the middle of a round lamp, nothing is shared out here.

use crate::body::{Body, gap, is_net, mm};
use crate::grid::Frame;
use crate::scene::frame_of;
use ecad_board::Board;
use ecad_geom::{MM, Vec2};
use ecad_pattern::Group;
use ecad_poly::{PolySet, Ring};
use std::f64::consts::TAU;

/// Which way across the bands and along them is.
#[derive(Clone, Copy, Debug)]
enum Way {
    Round(Vec2),
    Rows,
    Columns,
}

impl Way {
    /// How far across the bands a point is, and how far along them.
    fn of(self, p: Vec2) -> [f64; 2] {
        match self {
            Way::Round(m) => Frame::Round(m).of(p),
            Way::Rows => [p.y, p.x],
            Way::Columns => [p.x, p.y],
        }
    }

    fn at(self, [u, v]: [f64; 2]) -> Vec2 {
        match self {
            Way::Round(m) => Frame::Round(m).at([u, v]),
            Way::Rows => Vec2::new(v, u),
            Way::Columns => Vec2::new(u, v),
        }
    }
}

struct Band {
    from: f64,
    to: f64,
    /// Where lights cut it, in order.
    cuts: Vec<f64>,
    /// How far across its lights reach.
    lights: [f64; 2],
}

pub struct Bands {
    way: Way,
    bands: Vec<Band>,
    /// Larger than any board.
    far: f64,
    bounds: [Vec2; 2],
}

/// What [`Bands::share`] found.
pub struct Shared {
    /// Areas and the net that gets each.
    pub areas: Vec<(u32, Ring)>,
    /// What is still to be shared out.
    pub left: PolySet,
    /// Where the drivers are: the middle of a round lamp, or what is beside the lights.
    pub core: PolySet,
}

/// Where a net pays more for its way: between the lights, which are to have the copper there.
pub struct Crowd {
    way: Way,
    across: [f64; 2],
    along: [f64; 2],
}

impl Crowd {
    /// `lights` are their places and the ways through them, in degrees.
    pub fn of(frame: Frame, lights: &[(Vec2, f64)]) -> Crowd {
        let way = way_of(frame, lights);
        let all: Vec<[f64; 2]> = lights.iter().map(|l| way.of(l.0)).collect();
        let span = |k: usize| all.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[l, h], p| [l.min(p[k]), h.max(p[k])]);
        // A little more than the lights themselves take.
        let grown = |[l, h]: [f64; 2], by: f64| [l - by, h + by];
        let along = if matches!(way, Way::Round(_)) { [f64::NEG_INFINITY, f64::INFINITY] } else { grown(span(1), 1.0) };
        Crowd { way, across: grown(span(0), 3.0), along }
    }

    /// How many times as much a way costs at a point.
    pub fn price(&self, p: Vec2) -> f32 {
        let [u, v] = self.way.of(p);
        let is_in = |x: f64, [l, h]: [f64; 2]| x > l && x < h;
        if is_in(u, self.across) && is_in(v, self.along) { 2.0 } else { 1.0 }
    }
}

fn way_of(frame: Frame, lights: &[(Vec2, f64)]) -> Way {
    match frame {
        Frame::Round(m) => Way::Round(m),
        Frame::Flat => {
            let level = lights.iter().filter(|p| p.1.to_radians().cos().abs() > 0.7).count();
            if 2 * level >= lights.len() { Way::Rows } else { Way::Columns }
        }
    }
}

/// Lights that are no further apart across the band than this are in the same one.
const SAME: f64 = 0.6;

impl Bands {
    /// The bands of a pattern on a board. `None` if its lights stand in no rings and no rows.
    pub fn of(board: &Board, group: &Group, area: &PolySet) -> Option<Bands> {
        let own = group.own?;
        let poses: Vec<_> = group.parts.iter().map(|&i| Body::pose(board, i)).map(|(at, a)| (at, a + own)).collect();
        let way = way_of(frame_of(area, &poses)?, &poses);
        let cuts = group.parts.iter().map(|&i| {
            let body = Body::of(board, i);
            let pose = Body::pose(board, i);
            let yard = body.yard(pose, 0.0).map(|p| way.of(p)[0]);
            let low = yard.into_iter().fold(f64::INFINITY, f64::min);
            let high = yard.into_iter().fold(f64::NEG_INFINITY, f64::max);
            gap(&body, pose).map(|g| (way.of(g.middle()), low, high))
        });
        let mut cuts: Vec<([f64; 2], f64, f64)> = cuts.collect::<Option<_>>()?;
        cuts.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let mut rows: Vec<Vec<([f64; 2], f64, f64)>> = Vec::new();
        for c in cuts {
            match rows.last_mut().filter(|r| c.0[0] - r[0].0[0] < SAME) {
                Some(row) => row.push(c),
                None => rows.push(vec![c]),
            }
        }
        // A light alone in the middle has no ring.
        if rows.iter().any(|r| r.len() < 2) {
            return None;
        }
        let b = area.bounds();
        let bounds = [mm(b.min), mm(b.max)];
        // Of the whole page, as the board can lie anywhere on it.
        let far = bounds[0].length() + bounds[1].length();
        let middle = |r: &[([f64; 2], f64, f64)]| r.iter().map(|c| c.0[0]).sum::<f64>() / r.len() as f64;
        let first = match way {
            Way::Round(_) => {
                // The disc inside of the inner ring belongs to all other parts.
                let low = rows[0].iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
                let others = (0..board.footprints.len()).filter(|i| !group.parts.contains(i));
                let reach = others.flat_map(|i| Body::of(board, i).pads(Body::pose(board, i)).map(|p| p.1.middle()).collect::<Vec<_>>());
                let reach = reach.map(|p| way.of(p)[0] + 0.8).filter(|r| *r < low).fold(0.0, f64::max);
                ((low + reach) / 2.0).max(low - 1.5)
            }
            _ => -far,
        };
        let mut from = first;
        let mut bands = Vec::new();
        for (k, r) in rows.iter().enumerate() {
            let to = rows.get(k + 1).map_or(far, |n| (middle(r) + middle(n)) / 2.0);
            let mut cuts: Vec<f64> = r.iter().map(|c| c.0[1]).collect();
            cuts.sort_by(f64::total_cmp);
            let lights = [r.iter().map(|c| c.1).fold(f64::INFINITY, f64::min), r.iter().map(|c| c.2).fold(f64::NEG_INFINITY, f64::max)];
            bands.push(Band { from, to, cuts, lights });
            from = to;
        }
        Some(Bands { way, bands, far, bounds })
    }

    /// Whether these are rings, not rows.
    pub fn is_round(&self) -> bool {
        matches!(self.way, Way::Round(_))
    }

    /// Gives each place of the bands to the net whose `sites` are there.
    pub fn share(&self, sites: &[(Vec2, u32)]) -> Shared {
        let mut out = Shared { areas: Vec::new(), left: PolySet::new(), core: PolySet::new() };
        let is_round = matches!(self.way, Way::Round(_));
        let sites: Vec<([f64; 2], u32)> = sites.iter().filter(|s| is_net(s.1)).map(|(p, n)| (self.way.of(*p), *n)).collect();
        // Where two nets meet, the cut goes on in the next band without a step.
        let mut met: Vec<(u32, u32, f64)> = Vec::new();
        for band in &self.with_rims(&sites) {
            let n = band.cuts.len();
            let mut slots: Vec<(f64, f64)> = band.cuts.windows(2).map(|w| (w[0], w[1])).collect();
            if n == 0 {
                slots.push(if is_round { (0.0, TAU) } else { (-self.far, 2.0 * self.far) });
            } else if is_round {
                slots.push((band.cuts[n - 1], band.cuts[0] + TAU));
            } else {
                slots.insert(0, (-self.far, band.cuts[0]));
                slots.push((band.cuts[n - 1], 2.0 * self.far));
            }
            for (from, to) in slots {
                // How far along each net reaches here.
                let mut nets: Vec<(u32, f64, f64)> = Vec::new();
                for &([u, v], net) in &sites {
                    let v = if is_round && v < from { v + TAU } else { v };
                    if u < band.from || u >= band.to || v <= from || v >= to {
                        continue;
                    }
                    match nets.iter_mut().find(|n| n.0 == net) {
                        Some(n) => (n.1, n.2) = (n.1.min(v), n.2.max(v)),
                        None => nets.push((net, v, v)),
                    }
                }
                nets.sort_by(|a, b| a.1.total_cmp(&b.1));
                if nets.is_empty() {
                    out.left.push(self.slot(band, from, to));
                    continue;
                }
                // Those that pass each other share their part of the slot some other way.
                let mut groups: Vec<(Vec<u32>, f64, f64)> = Vec::new();
                for (net, a, b) in nets {
                    match groups.last_mut().filter(|g| g.2 >= a) {
                        Some(g) => {
                            g.0.push(net);
                            g.2 = g.2.max(b);
                        }
                        None => groups.push((vec![net], a, b)),
                    }
                }
                let mut start = from;
                for (k, (nets, _, last)) in groups.iter().enumerate() {
                    let end = groups.get(k + 1).map_or(to, |next| {
                        let (a, b) = (nets[nets.len() - 1], next.0[0]);
                        let room = 0.25 * (next.1 - last);
                        let fits = |v: f64| (v > last + room && v < next.1 - room).then_some(v);
                        let old = met.iter().filter(|m| (m.0, m.1) == (a, b)).find_map(|m| fits(m.2).or(fits(m.2 + TAU)).or(fits(m.2 - TAU)));
                        let cut = old.unwrap_or((last + next.1) / 2.0);
                        met.push((a, b, cut));
                        cut
                    });
                    let piece = self.slot(band, start, end);
                    match nets[..] {
                        [net] => out.areas.push((net, piece)),
                        _ => out.left.push(piece),
                    }
                    start = end;
                }
            }
        }
        if let (Way::Round(_), Some(first)) = (self.way, self.bands.first()) {
            let core = Band { from: 0.0, to: first.from, cuts: Vec::new(), lights: [0.0; 2] };
            out.core.push(self.slot(&core, 0.0, TAU));
        }
        out.left.simplify();
        if !is_round {
            // Here the drivers stand beside the lights, and what is left is all theirs.
            out.core = std::mem::take(&mut out.left);
        }
        out
    }

    /// The bands, and one more without lights at each outer side where something runs along the edge, such as the supply.
    fn with_rims(&self, sites: &[([f64; 2], u32)]) -> Vec<Band> {
        /// So far a net at the edge reaches from the middle of its track towards the lights, in millimetres.
        const RIM: f64 = 1.2;
        let mut out: Vec<Band> = self.bands.iter().map(|b| Band { cuts: b.cuts.clone(), ..*b }).collect();
        let (first, last) = (0, out.len() - 1);
        for (k, side) in [(first, 0), (last, 1)] {
            if side == 0 && matches!(self.way, Way::Round(_)) {
                continue;
            }
            let band = &out[k];
            let (light, sign) = (band.lights[side], if side == 0 { -1.0 } else { 1.0 });
            let is_beside = |v: f64| matches!(self.way, Way::Round(_)) || v > band.cuts[0] && v < band.cuts[band.cuts.len() - 1];
            let out_there = sites.iter().filter(|(p, _)| is_beside(p[1]) && (p[0] - light) * sign > 0.2).map(|(p, _)| (p[0] - light) * sign);
            let near = out_there.fold(f64::INFINITY, f64::min);
            if near.is_infinite() {
                continue;
            }
            let limit = light + sign * (near - RIM).max(near / 2.0);
            let end = if side == 0 { band.from } else { band.to };
            let rim = Band { from: limit.min(end), to: limit.max(end), cuts: Vec::new(), lights: [0.0; 2] };
            if side == 0 { out[k].from = limit } else { out[k].to = limit }
            out.push(rim);
        }
        out
    }

    /// A piece of a band.
    fn slot(&self, band: &Band, from: f64, to: f64) -> Ring {
        let corners: Vec<[f64; 2]> = match self.way {
            Way::Round(_) => {
                const FINE: f64 = 0.5 / 180.0 * std::f64::consts::PI;
                let n = ((to - from) / FINE).ceil().max(1.0) as usize;
                let at = |k: usize| from + (to - from) * k as f64 / n as f64;
                let outer = (0..=n).map(|k| [band.to, at(k)]);
                if band.from > 0.0 { outer.chain((0..=n).rev().map(|k| [band.from, at(k)])).collect() } else { outer.chain((to - from < TAU - 1e-6).then_some([0.0, 0.0])).collect() }
            }
            _ => {
                // Not further than the board, as the units of a polygon have an end.
                let keep = |u: f64, v: f64| {
                    let p = self.way.at([u, v]);
                    let (l, h) = (self.bounds[0], self.bounds[1]);
                    self.way.of(Vec2::new(p.x.clamp(l.x - 1.0, h.x + 1.0), p.y.clamp(l.y - 1.0, h.y + 1.0)))
                };
                vec![keep(band.from, from), keep(band.to, from), keep(band.to, to), keep(band.from, to)]
            }
        };
        let mut ring: Ring = corners.into_iter().map(|c| self.way.at(c).scaled(f64::from(MM)).round()).collect();
        // All the same way around, or two that touch would cancel each other.
        if ecad_poly::ring_area(&ring) < 0.0 {
            ring.reverse();
        }
        ring
    }
}
