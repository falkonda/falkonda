//! All the copper of one net: a mesh for each layer, joined by vias and by the pads of parts.

use crate::memory::{Digest, Key, Memory};
use crate::mesh::{Joined, Mesh, NONE, outline};
use crate::pieces::{Node, Pieces};
use ecad_board::{Board, Layer, NetId};
use ecad_geom::{MM, Nm, Pt, Rect, pt};
use ecad_poly::{Fit, PolySet, Segment, edges};
use ecad_roles::PadRef;
use ecad_rules::Item;
use ecad_shape::item::{Outlines, pad_copper};
use ecad_shape::{Shape, Tree};
use ecad_signal::current::{Bar, Barrel, PLATING};
use ecad_signal::{Known, Stack};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// How far a curve may be off.
const ERROR: Nm = 5000;
/// The usual side of the smallest squares, and the smallest ever used.
const STEP: Nm = 100_000;
const FINEST: Nm = 40_000;
/// The least number of squares across a track.
const ACROSS: f64 = 2.5;
/// Each step along an edge takes about so many squares.
const PER_EDGE: f64 = 4.0;
/// A net gets larger squares rather than more than this.
const MOST: f64 = 600_000.0;
/// The most of the smallest squares that fit into the box around the copper of a layer.
const MOST_IN_BOX: f64 = 25e6;

/// Meshes and what flows in them are worked out for copper that is so warm, in °C. What is warmer loses so
/// much more for each degree, everywhere alike.
const CELSIUS: f64 = 20.0;
const PER_DEGREE: f64 = 0.00393;

/// Currents are rounded to a part of all in their net: one over two to the power of this. So a change that
/// means nothing to a net doesn't make all of it be worked out anew. Nobody knows currents any better.
const ROUNDED: i32 = 16;
/// Squares get larger by steps of one over this many of a doubling, so that they mostly stay when a net gets
/// a bit more copper.
const STEPS: f64 = 4.0;

/// Inner copper of boards that say nothing about it. Many makers use half of the outer thickness if
/// nothing else is ordered.
const INNER: f64 = 0.0175;

/// What the solder of a pad leads, in siemens.
const SOLDER: f64 = 1e4;

/// What all nets of a board have in common.
pub struct Picture<'a> {
    pub board: &'a Board,
    pub stack: Stack,
    outlines: Outlines<'a>,
    /// Everything with copper of each net, by its number.
    items: Vec<Vec<Item<'a>>>,
    pub memory: Arc<Memory>,
}

/// The copper of some nets on one layer.
#[derive(Debug)]
pub(crate) struct Poured {
    pub copper: PolySet,
    /// Stands for all of it.
    pub key: Key,
    /// How wide the narrowest track is.
    narrowest: Nm,
    /// The length of all its edges, in millimetres.
    edges: f64,
}

/// The copper of a net on one layer.
#[derive(Debug)]
pub struct Sheet {
    pub layer: Layer,
    pub mesh: Arc<Mesh>,
    /// The resistance of a square of any size, at 20 °C.
    ohms: f64,
    /// The node of each square. Squares under the same contact share one.
    pub nodes: Vec<u32>,
}

/// A via between two layers that follow each other.
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub at: Pt,
    pub barrel: Barrel,
    pub from: Layer,
    pub to: Layer,
    ohms: f64,
    pub(crate) nodes: (u32, u32),
}

/// Everything about the copper of a net that doesn't depend on what else is on the board.
struct Web {
    key: Key,
    sheets: Vec<Sheet>,
    holes: Vec<Hole>,
    /// The nodes of the pads, in the order of the parts.
    pads: Vec<u32>,
    /// Which nodes hang together.
    part: Vec<u32>,
    pieces: Pieces,
}

/// The copper of a net, ready for any currents.
pub struct Net {
    pub net: NetId,
    pub pads: HashMap<PadRef, u32>,
    pub celsius: f64,
    web: Arc<Web>,
    memory: Arc<Memory>,
}

/// What some currents do in the copper of a net.
#[derive(Clone, Debug)]
pub struct Flow {
    /// Stands for these currents in this copper.
    pub key: Key,
    /// Of each node, compared with the pad that everything comes from, at 20 °C.
    cold: Arc<Vec<f64>>,
    /// How much more is lost, as the copper is warmer.
    more: f64,
    /// Pads that should get a current, but have no copper to the pad where it comes from.
    pub apart: Vec<PadRef>,
}

impl Flow {
    /// How much more is lost than at 20 °C.
    pub fn more(&self) -> f64 {
        self.more
    }

    /// The voltage of a node, compared with the pad that everything comes from.
    pub fn volts(&self, node: u32) -> f64 {
        self.cold[node as usize] * self.more
    }

    /// The same currents in copper that is 20 °C warm.
    pub fn cold(&self) -> Flow {
        Flow { more: 1.0, ..self.clone() }
    }
}

/// A mesh with the contacts on it.
#[derive(Debug)]
pub(crate) struct Meshed {
    mesh: Arc<Mesh>,
    joined: Joined,
}

/// The copper of a net on one layer, before it is said what it does to currents.
pub(crate) struct Layered {
    pub layer: Layer,
    pub meshed: Arc<Meshed>,
    /// The node of each square, and after those of each contact.
    pub nodes: Vec<u32>,
}

impl Layered {
    pub fn mesh(&self) -> &Mesh {
        &self.meshed.mesh
    }

    pub fn links(&self) -> &[(u32, u32, f64)] {
        &self.meshed.joined.links
    }
}

/// All that makes up the copper of a net, before there are any squares.
pub(crate) struct Plan {
    /// Stands for all of it. Parts and pads count by what they are, not by their numbers.
    pub key: Key,
    layers: Vec<Arc<Poured>>,
    contacts: Vec<Contact>,
    pub pads: Vec<(PadRef, u32)>,
    joints: Vec<Node>,
    holes: Vec<Hole>,
}

/// The copper of a net, before it is said what it does to currents.
pub(crate) struct Joints {
    pub count: u32,
    /// Of each node the place, and a name that it keeps for as long as nothing about it changes.
    pub nodes: Vec<Node>,
    pub layers: Vec<Layered>,
    /// Without their resistance.
    pub holes: Vec<Hole>,
    /// The nodes of the pads, in the order of the plan.
    pub pads: Vec<u32>,
}

/// How fine the squares are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Fine {
    /// As fine as tracks need it.
    Tracks,
    /// The smallest ones have this side.
    Side(Nm),
}

/// Groups that grow together.
struct Groups(Vec<u32>);

impl Groups {
    pub fn new(count: usize) -> Groups {
        Groups((0..count as u32).collect())
    }

    pub fn of(&mut self, i: u32) -> u32 {
        let mut root = i;
        while self.0[root as usize] != root {
            root = self.0[root as usize];
        }
        let mut at = i;
        while self.0[at as usize] != root {
            at = std::mem::replace(&mut self.0[at as usize], root);
        }
        root
    }

    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

/// Something at the same voltage all over that touches a layer.
struct Contact {
    layer: usize,
    joint: u32,
    shape: Shape,
}

/// Places along the edge of a shape, so that squares are small where currents crowd.
fn rim(shape: &Shape, apart: f64) -> Vec<Pt> {
    let Rect { min, max } = shape.bounds();
    let corners = [min, pt(max.x, min.y), max, pt(min.x, max.y)];
    let mut out = Vec::new();
    for side in edges(&corners) {
        let (dx, dy) = ((f64::from(side.b.x) - f64::from(side.a.x)), (f64::from(side.b.y) - f64::from(side.a.y)));
        let count = (dx.hypot(dy) / apart).ceil().max(1.0) as i32;
        out.extend((0..count).map(|i| {
            let t = f64::from(i) / f64::from(count);
            pt(side.a.x + (dx * t) as Nm, side.a.y + (dy * t) as Nm)
        }));
    }
    out
}

/// Everything about a shape that counts.
fn describe(shape: &Shape, to: &mut Digest) {
    match shape {
        Shape::Circle { center, radius } => _ = to.all(&(1_u8, center, radius)),
        Shape::Track { line, width } => _ = to.all(&(2_u8, line.a, line.b, width)),
        Shape::Arc(arc) => _ = to.word(3).shown(arc),
        Shape::Rect(r) => _ = to.all(&(4_u8, r.min, r.max)),
        Shape::Polygon(ring) => _ = to.all(&(5_u8, ring)),
        Shape::Area(area) => {
            to.word(6);
            describe_all(area.polygons(), to);
        }
        Shape::Group(shapes) => {
            to.word(7).word(shapes.len() as u64);
            shapes.iter().for_each(|s| describe(s, to));
        }
    }
}

/// Puts the places of all corners into a key.
pub fn describe_all(polygons: &PolySet, to: &mut Digest) {
    for p in &polygons.polygons {
        to.word(p.holes.len() as u64);
        for ring in p.rings() {
            to.word(ring.len() as u64);
            ring.iter().for_each(|p| _ = to.word(u64::from(p.x as u32) << 32 | u64::from(p.y as u32)));
        }
    }
}

/// The next of a few fixed sizes that is not smaller, from 1 on.
fn next_size(size: f64) -> f64 {
    ((size.max(1.0).log2() * STEPS).ceil() / STEPS).exp2()
}

impl<'a> Picture<'a> {
    pub fn new(board: &'a Board) -> Picture<'a> {
        Picture::with(board, Arc::default())
    }

    /// Takes what didn't change since the last time from `memory`.
    pub fn with(board: &'a Board, memory: Arc<Memory>) -> Picture<'a> {
        let mut stack = Stack::of(board);
        if stack.known == Known::Assumed {
            let last = stack.copper.len().saturating_sub(1);
            let inner = stack.copper.iter_mut().enumerate().filter(|c| c.0 != 0 && c.0 != last);
            inner.for_each(|c| c.1.thickness = INNER);
        }
        let mut items = vec![Vec::new(); board.nets.len()];
        for item in Item::all(board) {
            if let Some(own) = item.net().and_then(|n| items.get_mut(n.0 as usize)) {
                own.push(item);
            }
        }
        Picture { board, stack, outlines: Outlines::without_rules(board, ERROR), items, memory }
    }

    /// Everything with copper of a net.
    pub(crate) fn items(&self, net: NetId) -> &[Item<'a>] {
        self.items.get(net.0 as usize).map_or(&[], |i| i)
    }

    /// Whether the net has areas on a board where none was ever filled, so that copper is missing.
    pub fn is_unfilled(&self, net: NetId) -> bool {
        let mut zones = self.board.zones.iter().filter(|z| z.net == net && z.keepout.is_none());
        zones.any(|z| z.layers.iter().any(Layer::is_copper))
            && self.board.zones.iter().all(|z| z.fills.is_empty())
    }

    /// The copper of some things on a layer.
    pub(crate) fn copper(&self, items: &[Item<'a>], layer: Layer) -> Arc<Poured> {
        let mut all = PolySet::new();
        let mut narrowest = Nm::MAX;
        for &item in items.iter().filter(|i| i.layers(self.board).contains(layer)) {
            if matches!(item, Item::Pad(..) | Item::Via(_))
                && !self.outlines.has_copper(item, layer)
            {
                continue;
            }
            if let Item::Track(t) = item {
                narrowest = narrowest.min(t.width);
            }
            all.append(self.outlines.polygons(item, layer, 0, Fit::Inside));
        }
        let mut key = Digest::new("copper");
        key.all(&narrowest);
        describe_all(&all, &mut key);
        let key = key.done();
        self.memory.or(key, || {
            all.simplify();
            let edges = outline(&all);
            Poured { copper: all, key, narrowest, edges }
        })
    }

    /// The copper of a net on a layer.
    pub fn copper_of(&self, net: NetId, layer: Layer) -> PolySet {
        self.copper(self.items(net), layer).copper.clone()
    }

    /// How near the copper of some nets comes to that of all others on the same layer, and where. `None`
    /// if they share no layer.
    pub fn gap(&self, nets: &[NetId]) -> Option<(Nm, Layer, Pt)> {
        let all: Vec<Item<'a>> = Item::all(self.board).collect();
        let is_own = |i: &Item| i.net().is_some_and(|n| nets.contains(&n));
        let (own, others): (Vec<Item>, Vec<Item>) = all.into_iter().partition(is_own);
        let of = |layer: Layer| {
            let sides = |items: &[Item<'a>]| -> Vec<Segment> {
                self.copper(items, layer).copper.rings().flat_map(|r| edges(r)).collect()
            };
            let (own, others) = (sides(&own), sides(&others));
            let nearest = |a: &Segment| others.iter().map(|b| a.distance_sq(b)).min();
            let best = own.par_iter().filter_map(|a| Some((nearest(a)?, a.a))).min_by_key(|b| b.0)?;
            Some((((best.0 as f64).sqrt()) as Nm, layer, best.1))
        };
        self.stack.copper.iter().filter_map(|c| of(c.layer)).min_by_key(|g| g.0)
    }

    /// The copper of a net at a temperature. `None` if there is none.
    pub fn net(&self, net: NetId, celsius: f64) -> Option<Net> {
        let plan = self.plan(net)?;
        let mut key = Digest::new("net");
        key.key(plan.key);
        self.stack.copper.iter().for_each(|c| _ = key.number(c.thickness));
        let key = key.done();
        let web = self.memory.get(key).unwrap_or_else(|| {
            let (web, made_of) = self.web(&plan, key);
            let web = Arc::new(web);
            self.memory.keep_with(key, &web, made_of);
            web
        });
        let pads = plan.pads.iter().zip(&web.pads).map(|(p, node)| (p.0, *node)).collect();
        Some(Net { net, pads, celsius, web, memory: self.memory.clone() })
    }

    /// How well the copper of a net leads a steady current between some places, each given by its pads on
    /// the net: links between two places each, in siemens, as if nothing else were there. Places that no
    /// copper joins have none.
    pub fn ways(&self, net: NetId, celsius: f64, places: &[Vec<PadRef>]) -> Option<Vec<(u32, u32, f64)>> {
        let plan = self.plan(net)?;
        let Joints { count, nodes: mut spots, layers, holes, pads } = self.joints(&plan, Fine::Tracks);
        let mut links: Vec<(u32, u32, f64)> = Vec::new();
        for own in &layers {
            let bar = Bar { width: 1.0, thickness: self.stack.thickness(own.layer), is_inner: false };
            let ohms = bar.ohms_per_mm(celsius);
            let node = |n: u32| own.nodes[n as usize];
            links.extend(own.links().iter().map(|&(a, b, value)| (node(a), node(b), value / ohms)));
        }
        links.extend(holes.iter().map(|h| (h.nodes.0, h.nodes.1, 1.0 / h.barrel.ohms(celsius))));
        let number: HashMap<PadRef, u32> = plan.pads.iter().zip(&pads).map(|(p, node)| (p.0, *node)).collect();
        for (own, place) in places.iter().zip(count..) {
            let nodes: Vec<u32> = own.iter().filter_map(|r| number.get(r).copied()).collect();
            let at = nodes.first().map_or([0, 0], |&n| spots[n as usize].at);
            spots.push(Node { at, name: 0 });
            links.extend(nodes.into_iter().map(|n| (n, place, SOLDER)));
        }
        let stays: Vec<u32> = (count..count + places.len() as u32).collect();
        let pieces = Pieces::new(&spots, &links, &stays, &self.memory);
        let all = pieces.left().filter(|l| l.2 > 0.0);
        Some(all.map(|(a, b, value)| (a.min(b) - count, a.max(b) - count, value)).collect())
    }

    fn web(&self, plan: &Plan, key: Key) -> (Web, Vec<Arc<Meshed>>) {
        let Joints { count, nodes: spots, layers, mut holes, pads } = self.joints(plan, Fine::Tracks);
        let mut links: Vec<(u32, u32, f64)> = Vec::new();
        let (mut sheets, mut made_of) = (Vec::new(), Vec::new());
        for own in layers {
            let bar = Bar { width: 1.0, thickness: self.stack.thickness(own.layer), is_inner: false };
            let ohms = bar.ohms_per_mm(CELSIUS);
            let node = |n: u32| own.nodes[n as usize];
            links.extend(own.links().iter().map(|&(a, b, value)| (node(a), node(b), value / ohms)));
            let mesh = own.meshed.mesh.clone();
            let mut nodes = own.nodes;
            nodes.truncate(mesh.squares.len());
            nodes.shrink_to_fit();
            sheets.push(Sheet { layer: own.layer, mesh, ohms, nodes });
            made_of.push(own.meshed);
        }
        for h in &mut holes {
            h.ohms = h.barrel.ohms(CELSIUS);
            links.push((h.nodes.0, h.nodes.1, 1.0 / h.ohms));
        }
        let mut groups = Groups::new(count as usize);
        links.iter().for_each(|l| groups.join(l.0, l.1));
        let part = (0..count).map(|i| groups.of(i)).collect();
        let pieces = Pieces::new(&spots, &links, &[], &self.memory);
        (Web { key, sheets, holes, pads, part, pieces }, made_of)
    }

    /// All that makes up the copper of a net. `None` if there is none.
    pub(crate) fn plan(&self, net: NetId) -> Option<Plan> {
        let board = self.board;
        let items = self.items(net);
        let names: Vec<Layer> = self.stack.copper.iter().map(|c| c.layer).collect();
        let layers: Vec<Arc<Poured>> = names.par_iter().map(|&layer| self.copper(items, layer)).collect();

        let mut key = Digest::new("plan");
        layers.iter().for_each(|l| _ = key.key(l.key));
        let mut contacts: Vec<Contact> = Vec::new();
        let mut add = |key: &mut Digest, layer: usize, joint: usize, shape: Shape| {
            key.all(&(layer, joint));
            describe(&shape, key);
            contacts.push(Contact { layer, joint: joint as u32, shape });
        };
        let mut pads: Vec<(PadRef, u32)> = Vec::new();
        let mut joints: Vec<Node> = Vec::new();
        let mut holes = Vec::new();
        for (part, f) in board.footprints.iter().enumerate() {
            for (pad, p) in f.pads.iter().enumerate().filter(|(_, p)| p.net == net) {
                let item = Item::Pad(f, p);
                let on = names.iter().enumerate();
                let mut on = on.filter(|&(_, &l)| self.outlines.has_copper(item, l)).peekable();
                if on.peek().is_none() {
                    continue;
                }
                for (layer, &l) in on {
                    let shape = Shape::Group(pad_copper(p, p.stack.on(l), ERROR));
                    add(&mut key, layer, joints.len(), shape);
                }
                pads.push((PadRef { part: part as u32, pad: pad as u32 }, joints.len() as u32));
                let name = Digest::new("pad").all(&p.number).done().0;
                joints.push(Node { at: [p.position.x, p.position.y], name });
            }
        }
        key.word(pads.len() as u64);
        for v in board.vias.iter().filter(|v| v.net == net) {
            let hole = (f64::from(v.drill) / f64::from(MM)).max(0.05 + 2.0 * PLATING);
            let shape = Shape::Circle { center: v.position, radius: (v.drill / 2).max(FINEST) };
            let on = v.layers();
            let mut last: Option<Layer> = None;
            for (layer, &l) in names.iter().enumerate().filter(|(_, l)| on.contains(**l)) {
                let joint = joints.len() as u32;
                add(&mut key, layer, joints.len(), shape.clone());
                if let Some(above) = last {
                    let barrel = Barrel {
                        hole: hole - 2.0 * PLATING,
                        plating: PLATING,
                        // The copper of a layer belongs to both barrels that it joins.
                        length: self.stack.distance(above, l).unwrap_or(0.2)
                            + (self.stack.thickness(above) + self.stack.thickness(l)) / 2.0,
                    };
                    key.number(barrel.hole).number(barrel.length);
                    let nodes = (joint - 1, joint);
                    holes.push(Hole { at: v.position, barrel, from: above, to: l, ohms: 0.0, nodes });
                }
                last = Some(l);
                let name = Digest::new("via").word(layer as u64).done().0;
                joints.push(Node { at: [v.position.x, v.position.y], name });
            }
        }
        joints.iter().for_each(|j| _ = key.all(&j.at).word(j.name));
        let is_empty = joints.is_empty() && layers.iter().all(|l| l.copper.is_empty());
        (!is_empty).then(|| Plan { key: key.done(), layers, contacts, pads, joints, holes })
    }

    /// The copper of a net with everything that hangs together in it.
    pub(crate) fn joints(&self, plan: &Plan, fine: Fine) -> Joints {
        let Plan { layers: copper, contacts, .. } = plan;
        // How fine each layer has to be, and what can be paid for.
        let mut steps: Vec<f64> = copper
            .iter()
            .map(|own| {
                let Rect { min, max } = own.copper.bounds();
                let box_size = |a: Nm, b: Nm| (f64::from(b) - f64::from(a)).max(0.0);
                let area = box_size(min.x, max.x) * box_size(min.y, max.y);
                let side = match fine {
                    Fine::Side(side) => f64::from(side),
                    Fine::Tracks => {
                        let side = f64::from(own.narrowest) / ACROSS;
                        side.clamp(f64::from(FINEST), f64::from(STEP))
                    }
                };
                side * next_size((area / MOST_IN_BOX).sqrt() / side)
            })
            .collect();
        let mut edges: Vec<f64> = copper.iter().map(|c| c.edges).collect();
        // Squares are small on both sides of the rim of a contact.
        for c in contacts {
            let Rect { min, max } = c.shape.bounds();
            edges[c.layer] +=
                4.0 * ((f64::from(max.x) - f64::from(min.x)) + (f64::from(max.y) - f64::from(min.y))) / f64::from(MM);
        }
        let count: f64 =
            edges.iter().zip(&steps).map(|(e, step)| PER_EDGE * e * f64::from(MM) / step).sum();
        steps.iter_mut().for_each(|s| *s *= next_size(count / MOST));

        // Contacts that touch each other are one.
        let mut groups = Groups::new(plan.joints.len());
        let mut on_layer: Vec<Vec<usize>> = vec![Vec::new(); copper.len()];
        contacts.iter().enumerate().for_each(|(i, c)| on_layer[c.layer].push(i));
        for own in &on_layer {
            let boxes: Vec<Rect> = own.iter().map(|&i| contacts[i].shape.bounds()).collect();
            let tree = Tree::new(&boxes);
            for (i, bounds) in boxes.iter().enumerate() {
                let one = &contacts[own[i]];
                tree.visit(bounds, |j| {
                    let other = &contacts[own[j]];
                    if j < i && one.shape.touches(&other.shape, 0) {
                        groups.join(one.joint, other.joint);
                    }
                    true
                });
            }
        }

        let bodies: Vec<(usize, Vec<(u32, Shape)>)> = on_layer
            .iter()
            .enumerate()
            .filter(|(layer, _)| !copper[*layer].copper.is_empty())
            .map(|(layer, own)| {
                let mut by_joint: Vec<(u32, Vec<Shape>)> = Vec::new();
                let mut place: HashMap<u32, usize> = HashMap::new();
                for &i in own {
                    let joint = groups.of(contacts[i].joint);
                    let place = *place.entry(joint).or_insert_with(|| {
                        by_joint.push((joint, Vec::new()));
                        by_joint.len() - 1
                    });
                    by_joint[place].1.push(contacts[i].shape.clone());
                }
                (layer, by_joint.into_iter().map(|(j, s)| (j, Shape::Group(s))).collect())
            })
            .collect();
        let meshes: Vec<_> = bodies
            .into_par_iter()
            .map(|(layer, bodies)| {
                let step = steps[layer];
                let (numbers, shapes): (Vec<u32>, Vec<Shape>) = bodies.into_iter().unzip();
                let mut key = Digest::new("mesh");
                key.key(copper[layer].key).number(step);
                shapes.iter().for_each(|s| describe(s, &mut key));
                let meshed = self.memory.or(key.done(), || {
                    let marks: Vec<Pt> = shapes.iter().flat_map(|s| rim(s, 2.0 * step)).collect();
                    let mesh = Mesh::new(&copper[layer].copper, step as Nm, &marks);
                    let joined = mesh.with_contacts(&shapes);
                    Meshed { mesh: Arc::new(mesh), joined }
                });
                (layer, meshed, numbers)
            })
            .collect();

        let mut nodes = plan.joints.clone();
        let mut layers = Vec::new();
        for (layer, meshed, numbers) in meshes {
            let mesh = &meshed.mesh;
            let under = meshed.joined.under.iter().zip(0..);
            let mut own: Vec<u32> = under
                .map(|(&contact, square)| {
                    if contact != NONE {
                        return numbers[contact as usize];
                    }
                    let (at, side) = (mesh.center(square), mesh.squares[square as usize].side);
                    let name = Digest::default().word(layer as u64).word(u64::from(side)).done().0;
                    nodes.push(Node { at: [at.x, at.y], name });
                    nodes.len() as u32 - 1
                })
                .collect();
            own.extend(numbers);
            layers.push(Layered { layer: self.stack.copper[layer].layer, meshed, nodes: own });
        }
        let mut holes = plan.holes.clone();
        for h in &mut holes {
            h.nodes = (groups.of(h.nodes.0), groups.of(h.nodes.1));
        }
        let pads = plan.pads.iter().map(|p| groups.of(p.1)).collect();
        Joints { count: nodes.len() as u32, nodes, layers, holes, pads }
    }
}

impl Net {
    /// The number of voltages that are solved for.
    pub fn size(&self) -> usize {
        self.web.part.len()
    }

    pub fn sheets(&self) -> &[Sheet] {
        &self.web.sheets
    }

    pub fn holes(&self) -> &[Hole] {
        &self.web.holes
    }

    /// How much more is lost than at 20 °C.
    fn more(&self) -> f64 {
        1.0 + PER_DEGREE * (self.celsius - CELSIUS)
    }

    /// Whether copper joins two pads.
    pub fn is_joined(&self, a: PadRef, b: PadRef) -> bool {
        let part = |r: PadRef| self.pads.get(&r).map(|&n| self.web.part[n as usize]);
        part(a).is_some() && part(a) == part(b)
    }

    /// Whether copper joins the squares of a sheet to a pad, square by square.
    pub fn reaches<'s>(&'s self, sheet: &'s Sheet, pad: PadRef) -> impl Iterator<Item = bool> + 's {
        let part = self.pads.get(&pad).map(|&n| self.web.part[n as usize]);
        sheet.nodes.iter().map(move |&n| Some(self.web.part[n as usize]) == part)
    }

    /// Currents that pads take out of the copper. All of it comes in at `from`.
    pub fn flow(&self, takes: &[(PadRef, f64)], from: PadRef) -> Flow {
        let more = self.more();
        let Some(&source) = self.pads.get(&from) else {
            let cold = Arc::new(vec![0.0; self.size()]);
            let key = Digest::new("no flow").key(self.web.key).done();
            return Flow { key, cold, more, apart: takes.iter().map(|t| t.0).collect() };
        };
        let mut apart = Vec::new();
        let all: f64 = takes.iter().map(|t| t.1.abs()).sum();
        let grid = (all.max(1e-30).log2().ceil() - f64::from(ROUNDED)).exp2();
        let mut own: Vec<(u32, f64)> = Vec::new();
        for &(pad, taken) in takes.iter().filter(|t| t.0 != from) {
            match self.pads.get(&pad) {
                Some(&node) if self.is_joined(pad, from) => own.push((node, (taken / grid).round() * grid)),
                _ if taken != 0.0 => apart.push(pad),
                _ => {}
            }
        }
        own.retain(|t| t.1 != 0.0);
        own.sort_unstable_by_key(|t| (t.0, t.1.to_bits()));
        let mut key = Digest::new("flow");
        key.key(self.web.key).word(u64::from(source));
        own.iter().for_each(|t| _ = key.word(u64::from(t.0)).number(t.1));
        let key = key.done();
        let cold = self.memory.or(key, || {
            let mut amps = vec![0.0; self.size()];
            for &(node, taken) in &own {
                amps[node as usize] -= taken;
                amps[source as usize] += taken;
            }
            let mut volts = self.web.pieces.solve(&amps);
            let at_source = volts[source as usize];
            volts.iter_mut().for_each(|v| *v -= at_source);
            volts
        });
        Flow { key, cold, more, apart }
    }

    /// The current down through a via, in amperes.
    pub fn through(&self, hole: &Hole, flow: &Flow) -> f64 {
        let (from, to) = hole.nodes;
        (flow.cold[from as usize] - flow.cold[to as usize]) / hole.ohms
    }

    /// The voltage lost on the way down through a via.
    pub fn over(&self, hole: &Hole, flow: &Flow) -> f64 {
        self.through(hole, flow) * hole.ohms * flow.more
    }

    /// The voltage on a layer. `None` where there is no copper.
    pub fn at(&self, p: Pt, layer: Layer, flow: &Flow) -> Option<f64> {
        let sheet = self.sheets().iter().find(|s| s.layer == layer)?;
        Some(flow.volts(sheet.nodes[sheet.mesh.at(p)? as usize]))
    }

    /// Where the copper turns how many watts into heat, gathered in squares of a fifth of a
    /// millimetre. What a via turns into heat is shared by the two layers.
    pub fn warms(&self, flow: &Flow) -> Vec<(Layer, Pt, f64)> {
        const SIDE: Nm = 200_000;
        let on_sheet = |sheet: &Sheet| {
            let mut found: HashMap<(Nm, Nm), f64> = HashMap::new();
            let volts = |n: u32| flow.cold[sheet.nodes[n as usize] as usize];
            for &(a, b, value) in &sheet.mesh.links {
                let over = volts(a) - volts(b);
                let watts = value / sheet.ohms * over * over * flow.more / 2.0;
                for n in [a, b].into_iter().filter(|_| watts > 0.0) {
                    let at = sheet.mesh.center(n);
                    *found.entry((at.x.div_euclid(SIDE), at.y.div_euclid(SIDE))).or_default() +=
                        watts;
                }
            }
            let middle = |n: Nm| n * SIDE + SIDE / 2;
            let mut found: Vec<_> = found.into_iter().collect();
            found.sort_by_key(|f| f.0);
            let place = |((x, y), watts)| (sheet.layer, pt(middle(x), middle(y)), watts);
            found.into_iter().map(place).collect::<Vec<_>>()
        };
        let mut out: Vec<(Layer, Pt, f64)> = self.sheets().par_iter().flat_map(on_sheet).collect();
        for h in self.holes() {
            let half = self.over(h, flow) * self.through(h, flow) / 2.0;
            out.extend([h.from, h.to].map(|layer| (layer, h.at, half)));
        }
        out
    }

    /// All that the copper turns into heat, in watts.
    pub fn watts(&self, takes: &[(PadRef, f64)], flow: &Flow) -> f64 {
        let at = |r: &PadRef| self.pads.get(r).map_or(0.0, |&n| flow.volts(n));
        takes.iter().filter(|t| !flow.apart.contains(&t.0)).map(|(r, amps)| -at(r) * amps).sum()
    }
}

impl Sheet {
    /// What flows in each square, across and down, in amperes for each millimetre of width.
    pub fn currents(&self, flow: &Flow) -> Vec<[f64; 2]> {
        let step = self.mesh.step();
        let mut sum = vec![[0.0; 2]; self.nodes.len()];
        let mut open = vec![[0.0; 2]; self.nodes.len()];
        let volts = |n: u32| flow.cold[self.nodes[n as usize] as usize];
        for &(a, b, value) in self.mesh.links.iter().filter(|l| l.2 > 0.0) {
            let (one, other) = (self.mesh.squares[a as usize], self.mesh.squares[b as usize]);
            let middle = |at: u32, side: u32| f64::from(2 * at + side) / 2.0;
            let dx = middle(other.x, other.side) - middle(one.x, one.side);
            let dy = middle(other.y, other.side) - middle(one.y, one.side);
            let way = usize::from(dx.abs() < dy.abs());
            let ahead = [dx, dy][way];
            let amps = (volts(a) - volts(b)) * value / self.ohms * ahead.signum();
            for n in [a, b] {
                sum[n as usize][way] += amps;
                open[n as usize][way] += value * ahead.abs() * step;
            }
        }
        for (sum, open) in sum.iter_mut().zip(open) {
            for way in 0..2 {
                sum[way] /= open[way].max(1e-9);
            }
        }
        sum
    }

    /// The current across a line, from its left to its right for someone who walks from `a` to `b`
    /// on a board seen from the front. `currents` are those of [`Sheet::currents`].
    pub fn across(&self, a: Pt, b: Pt, currents: &[[f64; 2]]) -> f64 {
        const PLACES: i32 = 32;
        let (dx, dy) = (f64::from(b.x) - f64::from(a.x), f64::from(b.y) - f64::from(a.y));
        let at = |i: i32| {
            let t = (f64::from(i) + 0.5) / f64::from(PLACES);
            pt((f64::from(a.x) + dx * t) as Nm, (f64::from(a.y) + dy * t) as Nm)
        };
        let part = f64::from(PLACES) * f64::from(MM);
        let found = (0..PLACES).filter_map(|i| self.mesh.at(at(i))).map(|n| currents[n as usize]);
        found.map(|[x, y]| (y * dx - x * dy) / part).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_smallest_gap() {
        let track = |net: u32, y: f64| {
            format!(r#"(segment (start 0 {y}) (end 10 {y}) (width 1) (layer "F.Cu") (net {net}))"#)
        };
        let board = Board::parse(format!(
            r#"(kicad_pcb (version 20240108) (generator "test") (layers (0 "F.Cu" signal) (31 "B.Cu" signal))
            (net 0 "") (net 1 "L") (net 2 "N") (net 3 "GND") {} {} {})"#,
            track(1, 0.0),
            track(2, 3.0),
            track(3, 7.0)
        ))
        .unwrap();
        let net = |name: &str| NetId(board.nets.iter().position(|n| &**n == name).unwrap() as u32);
        let gap = |nets: &[NetId]| Picture::new(&board).gap(nets).unwrap().0;
        assert!((gap(&[net("L")]) - 2 * MM).abs() < 100);
        assert!((gap(&[net("L"), net("N")]) - 3 * MM).abs() < 100);
    }
}
