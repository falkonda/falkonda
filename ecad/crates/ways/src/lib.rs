//! The ways of a current through all copper of a net: tracks, holes, pads and filled areas.

use ecad_board::{Board, Layer, NetId};
use ecad_geom::{MM, Nm, Pt, Rect, pt};
use ecad_roles::PadRef;
use std::collections::HashMap;

/// A place in the copper of a net.
struct Place {
    at: Pt,
    /// Places of the first and last copper layer it is on.
    first: usize,
    last: usize,
    /// It is copper up to here from its middle.
    reach: f64,
    /// The areas it is joined to.
    areas: Vec<u32>,
    is_hole: bool,
}

/// How far a curve may be off, in nanometres.
const CURVE: f64 = 5000.0;

struct Piece {
    layer: usize,
    a: Pt,
    b: Pt,
    width: Nm,
}

fn mm(a: Pt, b: Pt) -> f64 {
    a.distance(b) / f64::from(MM)
}

/// A filled piece of a zone, with its sides in stripes, so that few are looked at for a point.
struct Area {
    layer: usize,
    bounds: Rect,
    stripes: Vec<Vec<[Pt; 2]>>,
}

impl Area {
    fn new(layer: usize, ring: Vec<Pt>) -> Option<Area> {
        if ring.len() < 3 {
            return None;
        }
        let bounds = Rect::of(ring.iter().copied());
        let mut area = Area { layer, bounds, stripes: vec![Vec::new(); (ring.len() / 4).clamp(1, 1000)] };
        for i in 0..ring.len() {
            let side = [ring[i], ring[(i + 1) % ring.len()]];
            let (a, b) = (area.stripe(side[0].y), area.stripe(side[1].y));
            area.stripes[a.min(b)..=a.max(b)].iter_mut().for_each(|s| s.push(side));
        }
        Some(area)
    }

    fn stripe(&self, y: Nm) -> usize {
        let part = f64::from(y - self.bounds.min.y) / f64::from((self.bounds.max.y - self.bounds.min.y).max(1));
        ((part * self.stripes.len() as f64) as usize).min(self.stripes.len() - 1)
    }

    fn contains(&self, p: Pt) -> bool {
        let is_right = |[a, b]: &&[Pt; 2]| {
            let at = |y: Nm| f64::from(a.x) + f64::from(b.x - a.x) * f64::from(y - a.y) / f64::from(b.y - a.y);
            (a.y > p.y) != (b.y > p.y) && at(p.y) > f64::from(p.x)
        };
        self.bounds.contains(p) && self.stripes[self.stripe(p.y)].iter().filter(is_right).count() % 2 == 1
    }
}

/// All copper of one net.
pub struct Ways {
    places: Vec<Place>,
    joins: Vec<Vec<(u32, f64)>>,
    pads: HashMap<PadRef, u32>,
    in_area: HashMap<u32, Vec<u32>>,
}

/// Where a point is along a track, from 0 to 1, and how far away from it in nanometres.
fn beside(p: Pt, [a, b]: [Pt; 2]) -> (f64, f64) {
    let (a, d, p) = (a.vec(), (b - a).vec(), p.vec());
    let part = (((p.x - a.x) * d.x + (p.y - a.y) * d.y) / (d.x * d.x + d.y * d.y).max(1.0)).clamp(0.0, 1.0);
    let off = a + d.scaled(part) - p;
    (part, off.x.hypot(off.y))
}

impl Ways {
    pub fn of(board: &Board, net: NetId, pads: &[PadRef]) -> Ways {
        let mut layers: Vec<Layer> = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect();
        layers.sort_by_key(|l| l.copper_depth());
        let place_of = |l: Layer| layers.iter().position(|o| *o == l);
        let fills = board.zones.iter().filter(|z| z.net == net).flat_map(|z| &z.fills);
        let areas: Vec<Area> = fills.filter_map(|f| Area::new(place_of(f.layer)?, ecad_shape::item::ring_of(&f.outline))).collect();
        let areas_at = |p: Pt, layer: usize| {
            let own = areas.iter().enumerate().filter(move |(_, a)| a.layer == layer && a.contains(p));
            own.map(|(i, _)| i as u32).collect::<Vec<_>>()
        };
        let mut places: Vec<Place> = Vec::new();
        let mut of_pads = HashMap::new();
        for &r in pads {
            let pad = &board.footprints[r.part as usize].pads[r.pad as usize];
            let on: Vec<usize> = (0..layers.len()).filter(|&l| pad.layers.contains(layers[l])).collect();
            let (Some(&first), Some(&last)) = (on.first(), on.last()) else { continue };
            let size = pad.stack.on(Layer::F_CU).size;
            // Around a pad there often is a gap with bridges.
            let gap = f64::from(MM) * 0.6;
            let rings = [0.0, f64::from(size.x.min(size.y)) / 2.0 + gap, f64::from(size.x.max(size.y)) / 2.0 + gap];
            let around = rings.into_iter().flat_map(|d| (0..8).map(move |i| {
                let turn = f64::from(i) * std::f64::consts::FRAC_PI_4;
                pt((d * turn.cos()) as Nm, (d * turn.sin()) as Nm)
            }));
            let around: Vec<Pt> = around.map(|by| pad.position + by).collect();
            let mut areas: Vec<_> = on.iter().flat_map(|&l| around.iter().flat_map(move |&p| areas_at(p, l))).collect();
            areas.sort_unstable();
            areas.dedup();
            of_pads.insert(r, places.len() as u32);
            let reach = f64::from(size.x.max(size.y)) / 2.0;
            places.push(Place { at: pad.position, first, last, reach, areas, is_hole: pad.drill.is_some() });
        }
        for v in board.vias.iter().filter(|v| v.net == net) {
            let (Some(a), Some(b)) = (place_of(v.top), place_of(v.bottom)) else { continue };
            let (first, last) = (a.min(b), a.max(b));
            let areas = (first..=last).flat_map(|l| areas_at(v.position, l)).collect();
            places.push(Place { at: v.position, first, last, reach: f64::from(v.drill), areas, is_hole: true });
        }
        let tracks = board.tracks.iter().filter(|t| t.net == net).filter_map(|t| Some((t, place_of(t.layer)?)));
        let cut = |(t, layer): (&ecad_board::Track, usize)| {
            let points = t.arc().map_or_else(|| vec![t.start, t.end], |a| a.points(CURVE));
            points.windows(2).map(|p| Piece { layer, a: p[0], b: p[1], width: t.width }).collect::<Vec<_>>()
        };
        let pieces: Vec<Piece> = tracks.flat_map(cut).collect();
        let fixed = places.len();
        for p in &pieces {
            for at in [p.a, p.b] {
                places.push(Place { at, first: p.layer, last: p.layer, reach: 0.0, areas: areas_at(at, p.layer), is_hole: false });
            }
        }
        let mut joins = vec![Vec::new(); places.len()];
        let mut join = |a: usize, b: usize, length: f64| {
            joins[a].push((b as u32, length));
            joins[b].push((a as u32, length));
        };
        // Each track is a chain of all that it touches.
        for (i, piece) in pieces.iter().enumerate() {
            let own = [fixed + 2 * i, fixed + 2 * i + 1];
            let long = mm(piece.a, piece.b);
            let mut chain = vec![(0.0, own[0]), (1.0, own[1])];
            for (j, p) in places.iter().enumerate().filter(|(j, p)| !own.contains(j) && p.first <= piece.layer && piece.layer <= p.last) {
                let (part, off) = beside(p.at, [piece.a, piece.b]);
                if off <= p.reach.max(f64::from(piece.width) / 2.0) {
                    chain.push((part, j));
                }
            }
            chain.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for two in chain.windows(2) {
                join(two[0].1, two[1].1, (two[1].0 - two[0].0) * long);
            }
        }
        let mut in_area: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, p) in places.iter().enumerate() {
            p.areas.iter().for_each(|&a| in_area.entry(a).or_default().push(i as u32));
        }
        Ways { places, joins, pads: of_pads, in_area }
    }

    /// How far each place is from the nearest of some pads, in millimetres. It goes on until `is_enough` says so of a place
    /// that it reached, the nearest ones first.
    fn from(&self, pads: &[PadRef], mut is_enough: impl FnMut(u32) -> bool) -> Vec<f64> {
        let mut best = vec![f64::INFINITY; self.places.len()];
        let mut open: std::collections::BinaryHeap<(std::cmp::Reverse<u64>, u32)> = Default::default();
        // In nanometres, as whole numbers can be sorted.
        let nm = |d: f64| std::cmp::Reverse((d * 1e6) as u64);
        for i in pads.iter().filter_map(|p| self.pads.get(p)) {
            best[*i as usize] = 0.0;
            open.push((nm(0.0), *i));
        }
        let mut is_done = vec![false; self.places.len()];
        while let Some((_, i)) = open.pop() {
            if std::mem::replace(&mut is_done[i as usize], true) {
                continue;
            }
            if is_enough(i) {
                break;
            }
            let (here, so_far) = (&self.places[i as usize], best[i as usize]);
            let by_area = here.areas.iter().flat_map(|a| &self.in_area[a]).map(|&j| (j, mm(here.at, self.places[j as usize].at)));
            for (j, length) in self.joins[i as usize].iter().copied().chain(by_area) {
                if so_far + length < best[j as usize] {
                    best[j as usize] = so_far + length;
                    open.push((nm(so_far + length), j));
                }
            }
        }
        best
    }

    /// From some pads to the nearest few of others.
    pub fn between(&self, from: &[PadRef], to: &[PadRef]) -> Vec<Option<f64>> {
        const FEW: usize = 8;
        let goals: Vec<u32> = to.iter().filter_map(|p| self.pads.get(p).copied()).collect();
        let mut reached = 0;
        let far = self.from(from, |i| {
            reached += usize::from(goals.contains(&i));
            reached == FEW.min(goals.len())
        });
        to.iter().map(|p| self.pads.get(p).map(|&i| far[i as usize]).filter(|d| d.is_finite())).collect()
    }

    /// From a pad to the next area or hole, or to one of some other pads.
    pub fn down(&self, from: PadRef, or: &[PadRef]) -> Option<f64> {
        let others: Vec<u32> = or.iter().filter_map(|p| self.pads.get(p).copied()).collect();
        let is_end = |i: u32| self.places[i as usize].is_hole || !self.places[i as usize].areas.is_empty() || others.contains(&i);
        let mut end = None;
        let far = self.from(&[from], |i| {
            end = Some(i).filter(|&i| is_end(i));
            end.is_some()
        });
        end.map(|i| far[i as usize])
    }
}
