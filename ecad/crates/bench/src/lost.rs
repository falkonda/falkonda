//! The voltage that is lost along the copper, place by place, in a form that can be kept without the
//! board, asked and drawn.

use crate::copper::{Copper, Losses, Mostly, Reached, Way};
use crate::{Bench, State};
use ecad_board::{Layer, NetId};
use ecad_copper::memory::Digest;
use ecad_copper::{Flow, Net, PolySet, Sheet};
use ecad_geom::{MM, Nm, Pt, Rect};
use ecad_heat::{Body, Dots, Field, Picture, Shown};
use ecad_roles::NetKind;
use rayon::prelude::*;
use std::sync::Arc;

/// From nothing lost to the most, each a little lighter than the one before. They have nothing of the
/// colours of warmth, so that nobody takes one for the other.
const COLORS: [u32; 7] = [0x1B2F52, 0x1C4F78, 0x1A7390, 0x27978F, 0x67B97F, 0xBBD872, 0xFBF7C4];
/// Copper that no current can reach.
const APART: [f64; 3] = [0.42, 0.42, 0.44];
/// So many finer dots lie along the side of each dot, which makes the edge smooth.
const FINER: usize = 3;
/// Dots of pictures are at least so large, in nanometres.
const FINEST: f64 = 0.004 * MM as f64;
/// How far from a square its edge may be, in the smallest squares.
const NEAR: i64 = 2;

/// A square of copper. Its place and side are counted in the smallest squares.
#[derive(Clone, Copy, Debug)]
struct Cell {
    x: u32,
    y: u32,
    side: u32,
    /// Volts lost in its middle. Not a number where no current can come.
    lost: f32,
    /// How much more it is one smallest square further to the right, and further down.
    slope: [f32; 2],
}

/// The copper of a net on one layer.
#[derive(Clone, Debug)]
pub struct Along {
    pub layer: Layer,
    copper: PolySet,
    corner: (f64, f64),
    step: f64,
    /// By their side, then by row and column.
    cells: Vec<Cell>,
}

/// What a net loses on its way, everywhere.
#[derive(Clone, Debug)]
pub struct Lost {
    pub net: NetId,
    /// The voltage where the current comes from. Nothing for a ground.
    pub volts: f64,
    pub from: u32,
    pub amps: f64,
    pub watts: f64,
    /// Those that lose the most first.
    pub to: Vec<Reached>,
    pub mostly: Mostly,
    /// Parts that no copper reaches.
    pub apart: Vec<u32>,
    /// From the front to the back.
    pub layers: Vec<Arc<Along>>,
    /// The most that is lost anywhere.
    pub most: f64,
}

/// The colour for a place on the scale from 0 (nothing lost) to 1 (the most).
pub fn color(part: f64) -> [f64; 3] {
    let at = part.clamp(0.0, 1.0) * (COLORS.len() - 1) as f64;
    let i = (at as usize).min(COLORS.len() - 2);
    let channel = |c: u32, k: usize| f64::from((c >> (16 - 8 * k)) & 255) / 255.0;
    std::array::from_fn(|k| {
        let (a, b) = (channel(COLORS[i], k), channel(COLORS[i + 1], k));
        a + (b - a) * (at - i as f64)
    })
}

/// Round numbers for a scale from nothing to `most`, at most seven.
pub fn marks(most: f64) -> Vec<f64> {
    if !(most > 0.0 && most.is_finite()) {
        return vec![0.0];
    }
    let ten = 10_f64.powf((most / 6.0).log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].map(|n| n * ten).into_iter().find(|s| most / s <= 6.0);
    let step = step.unwrap_or(most);
    (0..=6).map(|i| f64::from(i) * step).take_while(|v| *v <= most * (1.0 + 1e-9)).collect()
}

impl Along {
    fn new(copper: PolySet, net: &Net, sheet: &Sheet, flow: &Flow, way: &Way, sign: f64) -> Along {
        let squares = &sheet.mesh.squares;
        let volts = |n: u32| flow.volts(sheet.nodes[n as usize]);
        // How it falls from the middle of each square to those of its neighbours.
        let mut sums = vec![[[0.0_f64; 2]; 2]; squares.len()];
        for &(a, b, _) in sheet.mesh.links.iter().filter(|l| l.2 > 0.0) {
            let middle = |n: u32| {
                let s = squares[n as usize];
                [s.x, s.y].map(|v| f64::from(v) + f64::from(s.side) / 2.0)
            };
            let (one, other) = (middle(a), middle(b));
            let ahead = [other[0] - one[0], other[1] - one[1]];
            let way = usize::from(ahead[0].abs() < ahead[1].abs());
            let more = volts(b) - volts(a);
            for n in [a, b] {
                let sum = &mut sums[n as usize][way];
                sum[0] += more * ahead[way];
                sum[1] += ahead[way] * ahead[way];
            }
        }
        let cells = squares.iter().zip(sums).zip(net.reaches(sheet, way.source.0)).zip(0..);
        let mut cells: Vec<Cell> = cells
            .map(|(((s, sums), is_joined), n)| Cell {
                x: s.x,
                y: s.y,
                side: s.side,
                lost: if is_joined { (sign * (volts(n) - way.source.1)) as f32 } else { f32::NAN },
                slope: sums.map(|[all, length]| (sign * all / length.max(1e-12)) as f32),
            })
            .collect();
        cells.sort_unstable_by_key(|c| (c.side, c.y, c.x));
        let (corner, step) = sheet.mesh.grid();
        Along { layer: sheet.layer, copper, corner, step, cells }
    }

    /// What is lost at a place, not a number where no current can come. None beside the copper.
    fn at(&self, p: Pt) -> Option<f64> {
        let x = (f64::from(p.x) - self.corner.0) / self.step;
        let y = (f64::from(p.y) - self.corner.1) / self.step;
        let own = |dx: i64, dy: i64| {
            let place = (x.floor() as i64 + dx, y.floor() as i64 + dy);
            let (cx, cy) = (u32::try_from(place.0).ok()?, u32::try_from(place.1).ok()?);
            let mut side = 1_u32;
            let last = self.cells.last()?.side;
            while side <= last {
                // Squares lie where multiples of their side are.
                let key = (side, cy / side * side, cx / side * side);
                if let Ok(i) = self.cells.binary_search_by_key(&key, |c| (c.side, c.y, c.x)) {
                    let c = &self.cells[i];
                    let half = f64::from(side) / 2.0;
                    let from = |at: f64, first: u32| (at - f64::from(first) - half).clamp(-half, half);
                    let [across, down] = c.slope.map(f64::from);
                    return Some(f64::from(c.lost) + across * from(x, c.x) + down * from(y, c.y));
                }
                side *= 2;
            }
            None
        };
        // The edge of the copper isn't that of the squares.
        own(0, 0).or_else(|| {
            (1..=NEAR).find_map(|n| {
                [(n, 0), (-n, 0), (0, n), (0, -n), (n, n), (-n, n), (n, -n), (-n, -n)]
                    .into_iter()
                    .find_map(|(dx, dy)| own(dx, dy))
            })
        })
    }

    fn is_copper(&self, p: Pt) -> bool {
        self.copper.contains(p)
    }

    fn most(&self) -> f64 {
        self.cells.iter().map(|c| f64::from(c.lost)).filter(|v| v.is_finite()).fold(0.0, f64::max)
    }
}

impl Lost {
    /// The box around its copper on some layers.
    pub fn area(&self) -> Rect {
        let boxes = self.layers.iter().map(|l| l.copper.bounds());
        boxes.fold(Rect::EMPTY, |a, b| a.union(b))
    }

    /// The part where a layer's copper is.
    pub fn along(&self, layer: Layer) -> Option<&Along> {
        self.layers.iter().map(|l| &**l).find(|l| l.layer == layer)
    }

    /// What is lost at a place on the first of some layers that has copper there. `Some(None)` where
    /// no current can come.
    pub fn at(&self, p: Pt, layers: &[Layer]) -> Option<Option<f64>> {
        let own = layers.iter().filter_map(|&l| self.along(l)).find(|l| l.is_copper(p))?;
        own.at(p).map(|v| Some(v).filter(|v| v.is_finite()).map(|v| v.max(0.0)))
    }

    /// The copper in colours, on a clear ground, as seen from the front. The first of the layers lies
    /// above all others. `dots` is the most along the longer side.
    pub fn paint(&self, layers: &[Layer], area: Rect, dots: usize) -> (Rect, Picture) {
        let Rect { min, max } = area;
        let size = [(min.x, max.x), (min.y, max.y)].map(|(a, b)| (f64::from(b) - f64::from(a)).max(1.0));
        let fine = (size[0].max(size[1]) / dots.max(1) as f64).max(FINEST) / FINER as f64;
        let fine = fine.ceil();
        let count = |length: f64| (length / fine / FINER as f64) as usize + 1;
        let (across, down) = (count(size[0]), count(size[1]));
        let field =
            Field { from: min, dot: fine as Nm, across: across * FINER, down: down * FINER };
        let side = fine * FINER as f64;
        let mut out = vec![[0.0_f64; 4]; across * down];
        for own in layers.iter().rev().filter_map(|&l| self.along(l)) {
            let mut on = Dots::new(field);
            own.copper.polygons.iter().for_each(|p| on.cover(p));
            out.par_chunks_mut(across).enumerate().for_each(|(y, row)| {
                for (x, dot) in row.iter_mut().enumerate() {
                    let fine = (0..FINER * FINER).filter(|i| {
                        let (dx, dy) = (i % FINER, i / FINER);
                        on.on[(y * FINER + dy) * field.across + x * FINER + dx]
                    });
                    let cover = fine.count() as f64 / (FINER * FINER) as f64;
                    if cover == 0.0 {
                        continue;
                    }
                    let middle = |from: Nm, n: usize| (f64::from(from) + (n as f64 + 0.5) * side) as Nm;
                    let lost = own.at(Pt { x: middle(min.x, x), y: middle(min.y, y) });
                    let color = match lost {
                        Some(v) if v.is_finite() => color(v / self.most.max(1e-12)),
                        _ => APART,
                    };
                    // What lies below shows only beside it.
                    let below = dot[3] * (1.0 - cover);
                    let all = cover + below;
                    for k in 0..3 {
                        dot[k] = (color[k] * cover + dot[k] * below) / all;
                    }
                    dot[3] = all;
                }
            });
        }
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let far = |from: Nm, n: usize| (f64::from(from) + n as f64 * side) as Nm;
        let area = Rect { min, max: Pt { x: far(min.x, across), y: far(min.y, down) } };
        let dots = out.iter().flat_map(|d| d.map(byte)).collect();
        (area, Picture { width: across, height: down, dots })
    }
}

impl Lost {
    /// Both sides of the board with this copper in colours, the back as seen from behind, with a scale
    /// and a ring around the part that loses the most. Copper inside of the board shows from both sides,
    /// under that of the outside.
    pub fn picture(&self, body: &Body, width: usize) -> Picture {
        let board = body.board;
        let area = body.bounds();
        let mut layers: Vec<Layer> = self.layers.iter().map(|l| l.layer).collect();
        let front = self.paint(&layers, area, width);
        layers.reverse();
        let back = self.paint(&layers, area, width);
        let paint = |layer: Layer, p: Pt| {
            let (area, picture) = if layer == Layer::F_CU { &front } else { &back };
            let part = |v: Nm, from: Nm, to: Nm, count: usize| {
                let at = (f64::from(v) - f64::from(from)) / (f64::from(to) - f64::from(from));
                ((at * count as f64).max(0.0) as usize).min(count - 1)
            };
            let x = part(p.x, area.min.x, area.max.x, picture.width);
            let y = part(p.y, area.min.y, area.max.y, picture.height);
            let dot = &picture.dots[4 * (y * picture.width + x)..][..4];
            let of = |k: usize| f64::from(dot[k]) / 255.0;
            // A bit of the board's own always shows, so that what is printed can be read.
            (dot[3] > 0).then(|| ([of(0), of(1), of(2)], 0.97 * of(3)))
        };
        let volts = |v: f64| crate::amps(v).replace('A', "V");
        let ring = self.to.first().map(|r| {
            let f = &board.footprints[r.part as usize];
            let at = f.transform.translate;
            (f.side, at, format!("{} at {}", volts(r.volts.abs()), f.reference()))
        });
        let most = self.most.max(1e-9);
        let (unit, times) = match most {
            m if m >= 1.0 => ("V", 1.0),
            m if m >= 1e-3 => ("mV", 1e3),
            _ => ("µV", 1e6),
        };
        body.picture(
            &Shown {
                scale: (0.0, most),
                unit,
                steps: marks(most).into_iter().map(|v| (v, crate::three(times * v))).collect(),
                color,
                paint: &paint,
                rings: ring.into_iter().collect(),
            },
            width,
        )
    }
}

impl Bench<'_> {
    /// What each net loses, place by place. `state` and `losses` are the last that came out of this copper.
    pub fn lost(&self, copper: &Copper, state: &State, losses: &Losses) -> Vec<Lost> {
        let roles = self.view().roles;
        let is_ground = |net: NetId| roles.kind(net) == NetKind::Ground;
        let one = |way: &Way| {
            let net = copper.nets.get(&way.net)?.as_ref()?;
            let flow = copper.flows.get(&way.net)?;
            // Along a supply the voltage falls, along a ground it grows.
            let sign = if way.to.first()?.volts > 0.0 { 1.0 } else { -1.0 };
            let mut key = Digest::new("lost");
            key.key(flow.key).word(net.pads.get(&way.source.0).map_or(u64::MAX, |n| u64::from(*n)));
            key.number(flow.more()).number(way.source.1).number(sign);
            let layers = self.memory.or(key.done(), || {
                let along = |sheet: &Sheet| {
                    let own = copper.picture.copper_of(way.net, sheet.layer);
                    Arc::new(Along::new(own, net, sheet, flow, way, sign))
                };
                net.sheets().iter().map(along).collect::<Vec<_>>()
            });
            let layers = Vec::clone(&layers);
            Some(Lost {
                net: way.net,
                volts: if is_ground(way.net) { 0.0 } else { state.volts[way.net.0 as usize] },
                from: way.from,
                amps: way.amps,
                watts: way.watts,
                to: way.to.clone(),
                mostly: way.mostly,
                apart: way.apart.clone(),
                most: layers.iter().map(|l| l.most()).fold(0.0, f64::max),
                layers,
            })
        };
        losses.ways.par_iter().filter_map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_have_a_few_round_numbers() {
        let near = |most: f64, numbers: &[f64]| {
            let own = marks(most);
            assert_eq!(own.len(), numbers.len(), "{own:?}");
            own.iter().zip(numbers).for_each(|(a, b)| assert!((a - b).abs() <= 1e-9 * most, "{own:?}"));
        };
        near(0.0427, &[0.0, 0.01, 0.02, 0.03, 0.04]);
        near(1.2, &[0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 1.2]);
        near(0.0, &[0.0]);
    }

    #[test]
    fn colors_get_lighter() {
        let light = |c: [f64; 3]| 0.2126 * c[0].powf(2.2) + 0.7152 * c[1].powf(2.2) + 0.0722 * c[2].powf(2.2);
        assert!((0..=100).map(|i| light(color(f64::from(i) / 100.0))).is_sorted());
    }
}
