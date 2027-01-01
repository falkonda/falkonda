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
    /// The middle of a round lamp, where its drivers are.
    pub core: PolySet,
}

/// Lights that are no further apart across the band than this are in the same one.
const SAME: f64 = 0.6;

impl Bands {
    /// The bands of a pattern on a board. `None` if its lights stand in no rings and no rows.
    pub fn of(board: &Board, group: &Group, area: &PolySet) -> Option<Bands> {
        let own = group.own?;
        let poses: Vec<_> = group.parts.iter().map(|&i| Body::pose(board, i)).map(|(at, a)| (at, a + own)).collect();
        let way = match frame_of(area, &poses)? {
            Frame::Round(m) => Way::Round(m),
            Frame::Flat => {
                let is_level = |a: f64| a.to_radians().cos().abs() > 0.7;
                if 2 * poses.iter().filter(|p| is_level(p.1)).count() >= poses.len() { Way::Rows } else { Way::Columns }
            }
        };
        let cuts = group.parts.iter().map(|&i| {
            let body = Body::of(board, i);
            let pose = Body::pose(board, i);
            let yard = body.yard(pose, 0.0).map(|p| way.of(p)[0]);
            let low = yard.into_iter().fold(f64::INFINITY, f64::min);
            gap(&body, pose).map(|g| (way.of(g.middle()), low))
        });
        let mut cuts: Vec<([f64; 2], f64)> = cuts.collect::<Option<_>>()?;
        cuts.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let mut rows: Vec<Vec<([f64; 2], f64)>> = Vec::new();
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
        let far = (bounds[1] - bounds[0]).length();
        let middle = |r: &[([f64; 2], f64)]| r.iter().map(|c| c.0[0]).sum::<f64>() / r.len() as f64;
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
            bands.push(Band { from, to, cuts });
            from = to;
        }
        Some(Bands { way, bands, far, bounds })
    }

    /// Gives each place of the bands to the net whose `sites` are there.
    pub fn share(&self, sites: &[(Vec2, u32)]) -> Shared {
        let mut out = Shared { areas: Vec::new(), left: PolySet::new(), core: PolySet::new() };
        let is_round = matches!(self.way, Way::Round(_));
        let sites: Vec<([f64; 2], u32)> = sites.iter().filter(|s| is_net(s.1)).map(|(p, n)| (self.way.of(*p), *n)).collect();
        // Where two nets meet, the cut goes on in the next band without a step.
        let mut met: Vec<(u32, u32, f64)> = Vec::new();
        for band in &self.bands {
            let n = band.cuts.len();
            let mut slots: Vec<(f64, f64)> = band.cuts.windows(2).map(|w| (w[0], w[1])).collect();
            if is_round {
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
            let core = Band { from: 0.0, to: first.from, cuts: Vec::new() };
            out.core.push(self.slot(&core, 0.0, TAU));
        }
        out.left.simplify();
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
