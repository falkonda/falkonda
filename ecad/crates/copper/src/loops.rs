//! What coil the copper of a supply is, from every part on it to every other, with the way back
//! through ground.
//!
//! Fast currents flow back through the plane right below the copper that they come through. The
//! magnetic field between the two makes each square of copper a small coil, the larger the further
//! away the plane is. So currents spread over the squares by the same rules as steady ones do, only
//! with coils in place of resistances, and the same solver finds out how.

use crate::memory::{Digest, Key};
use crate::mesh::Mesh;
use crate::net::{Meshed, Fine, Joints, Layered, Picture, Plan};
use crate::pieces::{Node, Pieces};
use crate::plates::{self, Plate};
use ecad_board::{Layer, NetId};
use ecad_geom::{MM, Nm, Pt, pt};
use ecad_roles::PadRef;
use ecad_rules::Item;
use ecad_signal::current::{Bar, Barrel, loop_over_plane};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// The side of the smallest squares. Coils don't have to be known as well as resistances.
const SIDE: Nm = 250_000;
/// Copper that is this wide, in millimetres, can be the way back for what is above it.
const PLANE: f64 = 3.0;
/// The most that matters of how wide some copper is, in millimetres.
const WIDEST: f64 = 12.0;
/// The coil of a square of any size between two wide planes that are one millimetre apart, in nanohenries.
const SHEET: f64 = 1.2566;
/// From this width on, in millimetres, it is taken as endless. Widths come out below `WIDEST` in corners.
const WIDE: f64 = 0.7 * WIDEST;
/// The least coil of the way into a part, in henries.
const LEAST: f64 = 1e-11;
/// Where no ground is above or below, it is about so far away, in millimetres.
const FAR: f64 = 3.0;
/// The way back to vias further away than this, in millimetres, is no better than what is near.
const REACH: f64 = 4.0;
/// How wide the copper between a pad and its via to ground usually is, in millimetres.
const STUB: f64 = 0.5;

/// All ground of a board, as the way back for fast currents.
pub struct Grounds {
    /// Stands for all of it.
    pub key: Key,
    /// Of each copper layer: the squares, and whether they are part of a plane.
    layers: Vec<Option<Arc<(Mesh, Vec<bool>)>>>,
    /// How much insulation is between each layer and each other one, in millimetres.
    apart: Vec<Vec<f64>>,
    names: Vec<Layer>,
    /// Vias, and pads with holes: the place, the first and last layer, and the size of the hole.
    holes: Vec<(Pt, usize, usize, f64)>,
}

/// The coils between the places of one net.
#[derive(Clone, PartialEq, Debug)]
pub struct Loops {
    /// How many places there are.
    pub count: usize,
    /// How a voltage at place `i` makes the current into place `j` grow: `count` rows, in amperes for
    /// each volt and second. Every row adds up to nothing.
    pub growth: Vec<f64>,
    /// The resistance of this copper compared with how much coil it is, in ohms per henry.
    pub ratio: f64,
    /// The last places are not those of parts, but of areas as capacitors. Those are not in `growth`.
    pub plates: Vec<Plate>,
}

/// In millimetres.
fn apart(a: Pt, b: Pt) -> f64 {
    (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.y) - f64::from(b.y)) / f64::from(MM)
}

impl Grounds {
    /// The next plane above and below a place on a layer.
    fn next(&self, layer: usize, at: Pt) -> [Option<usize>; 2] {
        let is_plane = |&l: &usize| {
            let Some((mesh, planes)) = self.layers[l].as_deref() else { return false };
            mesh.at(at).is_some_and(|n| planes[n as usize])
        };
        [(0..layer).rev().find(is_plane), (layer + 1..self.names.len()).find(is_plane)]
    }

    /// How far they are, in millimetres.
    fn heights(&self, layer: usize, at: Pt) -> [Option<f64>; 2] {
        let far = |l: usize| self.apart[layer][l].max(0.02);
        self.next(layer, at).map(|l| l.map(far))
    }

    /// What a square millimetre of copper on a layer holds against the planes above and below it, in
    /// farads, and what is lost of it.
    pub(crate) fn holds(&self, stack: &ecad_signal::Stack, layer: Layer, at: Pt) -> (f64, f64) {
        let Some(from) = self.names.iter().position(|&l| l == layer) else { return (0.0, 0.0) };
        let own = self.next(from, at).into_iter().flatten();
        let own = own.filter_map(|to| plates::between(stack, layer, self.names[to]));
        let (farads, lost) =
            own.fold((0.0, 0.0), |sum, p| (sum.0 + p.farads, sum.1 + p.farads * p.loss));
        (farads, if farads > 0.0 { lost / farads } else { 0.0 })
    }

    /// How far the nearest plane is from a place on a layer, in millimetres.
    pub fn height(&self, layer: Layer, at: Pt) -> f64 {
        let Some(layer) = self.names.iter().position(|&l| l == layer) else { return FAR };
        self.heights(layer, at).into_iter().flatten().reduce(f64::min).unwrap_or(FAR)
    }

    /// Whether some copper of ground is wide enough to be a way back for what is above it.
    pub fn has_plane(&self) -> bool {
        self.layers.iter().flatten().any(|l| l.1.iter().any(|p| *p))
    }

    /// The coil of a square of copper that is so wide, in nanohenries.
    fn square(&self, layer: usize, at: Pt, width: f64) -> f64 {
        // Of what is wider than anybody looks, no field gets out at the sides.
        let one = |h: f64| match width < WIDE {
            true => loop_over_plane(width, h) * width,
            false => SHEET * h,
        };
        match self.heights(layer, at) {
            [Some(a), Some(b)] => 1.0 / (1.0 / one(a) + 1.0 / one(b)),
            [Some(h), None] | [None, Some(h)] => one(h),
            [None, None] => one(FAR),
        }
    }

    /// The coil of a hole of a supply, with its way back through the next hole of ground, in
    /// nanohenries.
    fn hole(&self, at: Pt, barrel: Barrel) -> f64 {
        let next = self.holes.iter().map(|h| apart(h.0, at)).fold(REACH, f64::min);
        barrel.loop_inductance(next) / 2.0
    }

    /// The coil from a pad to the planes of ground, in nanohenries.
    fn pad(&self, at: Pt, layer: Layer) -> f64 {
        let Some(from) = self.names.iter().position(|&l| l == layer) else { return 1.0 };
        // The copper around a pad counts, not a hole in the plane that happens to be below its middle.
        const AROUND: [(Nm, Nm); 9] = [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
        let around = AROUND.iter().map(|d| pt(at.x + d.0 * MM / 2, at.y + d.1 * MM / 2));
        let height = around.flat_map(|at| self.heights(from, at)).flatten().reduce(f64::min);
        let Some(height) = height else {
            return loop_over_plane(STUB, FAR) * REACH;
        };
        let mut near: Vec<(f64, f64)> = self
            .holes
            .iter()
            .filter(|h| (h.1..=h.2).contains(&from))
            .map(|h| (apart(h.0, at), h.3))
            .filter(|h| h.0 < REACH)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let one = |&(far, hole): &(f64, f64)| {
            let barrel = Barrel { hole, plating: 0.0, length: height };
            // Holes that go by the way there are no longer apart than the pads of a small part.
            loop_over_plane(STUB, height) * far + barrel.loop_inductance(far.max(1.0)) / 2.0
        };
        // Currents share the ways, but those beside each other hinder one another.
        let shared: f64 = near.iter().take(3).map(|h| 1.0 / one(h)).sum();
        if shared > 0.0 { 1.0 / shared } else { loop_over_plane(STUB, height) * REACH }
    }
}

impl Picture<'_> {
    /// All ground of the board. `nets` are those that count as such.
    pub fn grounds(&self, nets: &[NetId]) -> Grounds {
        let items: Vec<Item> = nets.iter().flat_map(|n| self.items(*n)).copied().collect();
        let names: Vec<Layer> = self.stack.copper.iter().map(|c| c.layer).collect();
        let (keys, layers): (Vec<Key>, Vec<_>) = names
            .par_iter()
            .map(|&layer| {
                let own = self.copper(&items, layer);
                let key = Digest::new("ground").key(own.key).done();
                let layer = (!own.copper.is_empty()).then(|| {
                    self.memory.or(key, || {
                        let mesh = Mesh::new(&own.copper, SIDE, &[]);
                        let widths = mesh.widths(WIDEST);
                        let planes: Vec<bool> = widths.iter().map(|&w| f64::from(w) >= PLANE).collect();
                        (mesh, planes)
                    })
                });
                (key, layer)
            })
            .unzip();
        let far = |a: Layer, b: Layer| self.stack.distance(a, b).unwrap_or(0.0);
        let apart = names.iter().map(|&a| names.iter().map(|&b| far(a, b)).collect()).collect();
        let place = |l: Layer| names.iter().position(|&n| n == l);
        let mm = |n: Nm| f64::from(n) / f64::from(MM);
        let mut holes = Vec::new();
        for item in &items {
            match item {
                Item::Via(v) => {
                    let on: Vec<usize> = v.layers().iter().filter_map(|l| place(l)).collect();
                    if let (Some(&a), Some(&b)) = (on.iter().min(), on.iter().max()) {
                        holes.push((v.position, a, b, mm(v.drill).max(0.1)));
                    }
                }
                Item::Pad(_, p) if p.drill.is_some() => {
                    let last = names.len().saturating_sub(1);
                    holes.push((p.position, 0, last, 0.8));
                }
                _ => {}
            }
        }
        let mut key = Digest::new("grounds");
        key.all(&keys).shown(&self.stack).shown(&holes);
        Grounds { key: key.done(), layers, apart, names, holes }
    }

    /// The coils between places on a net. Each place is given by its pads on the net, which share
    /// the current, and the pads where it goes back to ground. Places that no copper reaches have
    /// nothing in their rows.
    pub fn loops(
        &self,
        grounds: &Grounds,
        net: NetId,
        places: &[(Vec<PadRef>, Vec<PadRef>)],
    ) -> Option<Arc<Loops>> {
        self.loops_and_plates(grounds, net, places, 0)
    }

    /// The same with the areas of the net as capacitors, which come after all other places. They are
    /// split into `most` cells at most.
    pub fn loops_and_plates(
        &self,
        grounds: &Grounds,
        net: NetId,
        places: &[(Vec<PadRef>, Vec<PadRef>)],
        most: usize,
    ) -> Option<Arc<Loops>> {
        let plan = self.plan(net)?;
        let number: HashMap<PadRef, usize> = plan.pads.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
        // The pads of each place, by their numbers in the plan, and the coil of its way back.
        let places: Vec<(Vec<usize>, f64)> = places
            .iter()
            .map(|(own, low)| (own.iter().filter_map(|r| number.get(r).copied()).collect(), self.back(grounds, low)))
            .collect();
        let mut key = Digest::new("loops");
        key.key(plan.key).key(grounds.key).word(most as u64);
        places.iter().for_each(|(own, back)| _ = key.all(own).number(*back));
        let tracks = self.items(net).iter().filter_map(|i| if let Item::Track(t) = i { Some(t) } else { None });
        tracks.for_each(|t| _ = key.all(&(t.start, t.end, t.width, t.layer)));
        let key = key.done();
        self.memory.get(key).or_else(|| {
            let (new, made_of) = self.solve_loops(grounds, net, &plan, &places, most)?;
            let new = Arc::new(new);
            self.memory.keep_with(key, &new, made_of);
            Some(new)
        })
    }

    /// What the areas of a net hold over ground, in farads.
    pub fn farads(&self, grounds: &Grounds, net: NetId) -> f64 {
        let Some(plan) = self.plan(net) else { return 0.0 };
        let layers = self.joints(&plan, Fine::Side(SIDE)).layers;
        plates::plates(&self.stack, grounds, &layers, 1).iter().map(|p| p.0.farads).sum()
    }

    fn solve_loops(
        &self,
        grounds: &Grounds,
        net: NetId,
        plan: &Plan,
        places: &[(Vec<usize>, f64)],
        cells: usize,
    ) -> Option<(Loops, (Vec<Arc<Meshed>>, Pieces))> {
        let Joints { count, nodes: mut spots, layers, holes, pads } = self.joints(plan, Fine::Side(SIDE));
        let mut links: Vec<(u32, u32, f64)> = Vec::new();
        // The resistances and coils of all squares, for how they compare.
        let mut all = (0.0, 0.0);
        for own in &layers {
            let Layered { layer, nodes, .. } = own;
            let mesh = own.mesh();
            let index = grounds.names.iter().position(|l| l == layer)?;
            let bar = Bar { width: 1.0, thickness: self.stack.thickness(*layer), is_inner: false };
            let ohms = bar.ohms_per_mm(40.0);
            let widths = self.widths(net, *layer, mesh);
            let count = mesh.squares.len() as u32;
            let squares: Vec<f64> = (0..count)
                .into_par_iter()
                .map(|n| grounds.square(index, mesh.center(n), f64::from(widths[n as usize])))
                .collect();
            let coil = |n: u32| squares.get(n as usize).copied();
            for &(a, b, value) in own.links() {
                let henries = match (coil(a), coil(b)) {
                    (Some(a), Some(b)) => (a + b) / 2.0,
                    (Some(one), None) | (None, Some(one)) => one,
                    (None, None) => 0.3,
                } * 1e-9;
                links.push((nodes[a as usize], nodes[b as usize], value / henries));
                all.0 += value * ohms;
                all.1 += value * henries;
            }
        }
        for h in &holes {
            let henries = grounds.hole(h.at, h.barrel).max(0.01) * 1e-9;
            links.push((h.nodes.0, h.nodes.1, 1.0 / henries));
        }
        // Each place is a node of its own, behind the way that its ground takes.
        let mut stay = |nodes: &[u32]| {
            let at = nodes.first().map_or([0, 0], |&n| spots[n as usize].at);
            spots.push(Node { at, name: 0 });
        };
        for ((own, back), place) in places.iter().zip(count..) {
            let nodes: Vec<u32> = own.iter().map(|&p| pads[p]).collect();
            stay(&nodes);
            let henries = (back * 1e-9).max(LEAST) * nodes.len() as f64;
            links.extend(nodes.into_iter().map(|n| (n, place, 1.0 / henries)));
        }
        let plates = match cells {
            0 => Vec::new(),
            most => plates::plates(&self.stack, grounds, &layers, most),
        };
        for ((_, nodes), place) in plates.iter().zip(count + places.len() as u32..) {
            stay(nodes);
            let share = 1.0 / (LEAST * nodes.len() as f64);
            links.extend(nodes.iter().map(|&n| (n, place, share)));
        }
        let size = places.len() + plates.len();
        let stays: Vec<u32> = (count..count + size as u32).collect();
        let mut growth = vec![0.0; size * size];
        let pieces = Pieces::new(&spots, &links, &stays, &self.memory);
        for (a, b, value) in pieces.left() {
            let (a, b) = ((a - count) as usize, (b - count) as usize);
            for (a, b) in [(a, b), (b, a)] {
                growth[a * size + b] = -value;
                growth[a * size + a] += value;
            }
        }
        let plates = plates.into_iter().map(|p| p.0).collect();
        let made_of = (layers.into_iter().map(|l| l.meshed).collect(), pieces);
        Some((Loops { count: size, growth, ratio: all.0 / all.1.max(1e-30), plates }, made_of))
    }

    /// How wide the copper of a net is around each square, in millimetres.
    fn widths(&self, net: NetId, layer: Layer, mesh: &Mesh) -> Vec<f32> {
        let mut widths = mesh.widths(WIDEST);
        // Squares are too large to tell the width of a slanted track well.
        let tracks = self.items(net).iter().filter_map(|i| if let Item::Track(t) = i { Some(t) } else { None });
        for t in tracks.filter(|t| t.layer == layer) {
            let width = (f64::from(t.width) / f64::from(MM)) as f32;
            let (a, b) = (t.start, t.end);
            let count = (apart(a, b) / mesh.step() * 2.0).ceil().max(1.0);
            for i in 0..=count as u32 {
                let part = f64::from(i) / count;
                let at = |a: Nm, b: Nm| (f64::from(a) + (f64::from(b) - f64::from(a)) * part) as Nm;
                let square = mesh.at(pt(at(a.x, b.x), at(a.y, b.y)));
                if let Some(own) = square.map(|n| &mut widths[n as usize])
                    && (width..2.0 * width + mesh.step() as f32).contains(own)
                {
                    *own = width;
                }
            }
        }
        widths
    }

    /// The coil from some pads of a part to the planes of ground, in nanohenries.
    fn back(&self, grounds: &Grounds, pads: &[PadRef]) -> f64 {
        let one = |r: &PadRef| {
            let f = self.board.footprints.get(r.part as usize)?;
            let p = f.pads.get(r.pad as usize)?;
            let item = Item::Pad(f, p);
            let on = |l: &&Layer| item.layers(self.board).contains(**l);
            let mut on = grounds.names.iter().filter(on);
            let (layer, is_through) = (*on.next()?, on.next().is_some());
            // A pin with a hole reaches all planes.
            Some(if is_through && grounds.has_plane() {
                0.1
            } else {
                grounds.pad(p.position, layer)
            })
        };
        let shared: f64 = pads.iter().filter_map(one).map(|l| 1.0 / l.max(0.02)).sum();
        if shared > 0.0 { 1.0 / shared } else { 0.0 }
    }
}
