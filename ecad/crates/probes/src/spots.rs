//! Places where a needle could stand: those that are there, and new ones.

use crate::choose::Chosen;
use crate::{ERROR, MM, Machine, New, On, Probe, Why, Wish};
use ecad_arrange::labels;
use ecad_board::{Board, Footprint, Layer, NetId, Pad, PadKind, PadShape, Track, Via, Zone};
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_poly::{Segment, edges};
use ecad_route::Router;
use ecad_shape::item::{Outlines, pad_center, poured};
use ecad_shape::{Area, Shape, Tree};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Needles need no hole, but a wide one takes the point of a needle in.
const HOLE: Nm = 500_000;
/// Taller parts stand in the way of the frame.
const TALL: f64 = 2.54;
/// How often a track is looked at, and how a way out of it grows.
const STEP: f64 = 0.5 * MM;
/// An area keeps about this far from other copper, and needs some more to go round it.
const MARGIN: Nm = 400_000;
/// Cutting print away counts as much as this many millimetres of track.
const PRINT: f64 = 2.0;

/// A part in the way of the needles.
struct Body {
    part: usize,
    around: Rect,
    /// What is drawn of its body alone, without its pads.
    inner: Rect,
    side: Layer,
    /// So far off has the middle of a needle to be.
    off: Nm,
    mm: f64,
}

/// The copper of a net.
#[derive(Default)]
struct Own<'a> {
    tracks: Vec<&'a Track>,
    vias: Vec<&'a Via>,
    pads: Vec<&'a Pad>,
}

pub(crate) struct Field<'a> {
    board: &'a Board,
    wish: &'a Wish,
    bodies: Vec<Body>,
    edge: Vec<Segment>,
    outline: ecad_poly::PolySet,
    /// The copper of poured areas on each layer.
    poured: Vec<(Layer, NetId, Area)>,
    /// What is printed on each side.
    print: Vec<(Layer, Vec<Shape>, Tree)>,
    /// Where the bodies on each side keep needles away.
    kept: Vec<(Layer, Vec<usize>, Tree)>,
    /// The tracks, vias and pads of each net.
    nets: HashMap<NetId, Own<'a>>,
}

/// A place, and how much there is against it. Less is better.
#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub probe: Probe,
    pub cost: f64,
}

/// Whether a footprint is nothing but a spot for a needle.
pub(crate) fn is_for_needles(board: &Board, f: &Footprint) -> bool {
    let is_said = |p: &Pad| {
        let doc = &board.doc;
        doc.find(p.node, "property").and_then(|n| doc.arg(n, 0)).is_some_and(|n| doc.raw(n) == "pad_prop_testpoint")
    };
    let letters = f.reference().trim_end_matches(|c: char| c.is_ascii_digit());
    f.lib_id.contains("TestPoint") || letters == "TP" || f.pads.iter().any(is_said)
}

fn distance(r: &Rect, p: Pt) -> f64 {
    let out = |v: Nm, a: Nm, b: Nm| f64::from((a - v).max(v - b).max(0));
    out(p.x, r.min.x, r.max.x).hypot(out(p.y, r.min.y, r.max.y))
}

impl<'a> Field<'a> {
    pub fn new(board: &'a Board, wish: &'a Wish) -> Field<'a> {
        let mut bodies = Vec::new();
        for (part, (f, height)) in board.footprints.iter().zip(ecad_space::heights(board)).enumerate() {
            if height.mm <= 0.0 || is_for_needles(board, f) {
                continue;
            }
            let around = labels::body(f)[usize::from(f.side == Layer::B_CU)];
            if around.is_empty() {
                continue;
            }
            let off = match wish.machine {
                Machine::Bed => wish.to_part,
                // They come in at an angle, so tall parts keep them away further.
                Machine::Flying => wish.to_part + (0.29 * height.mm * MM) as Nm,
            };
            let fab = if f.side == Layer::B_CU { Layer::B_FAB } else { Layer::F_FAB };
            let drawn = f.shapes.iter().filter(|s| s.layers.contains(fab));
            let drawn = drawn.flat_map(|s| ecad_shape::item::drawing(&s.geometry, 0, false, ERROR));
            let inner = drawn.fold(Rect::EMPTY, |a, s| a.union(s.bounds()));
            bodies.push(Body { part, around, inner, side: f.side, off, mm: height.mm });
        }
        let outline = crate::outline(board);
        let edge = outline.rings().flat_map(|r| edges(r)).collect();
        let zones = board.zones.iter().filter(|z| z.keepout.is_none());
        let layers = |z: &Zone| {
            let mut all: Vec<Layer> = z.fills.iter().map(|f| f.layer).collect();
            all.sort_by_key(|l| l.index());
            all.dedup();
            all
        };
        let poured = zones.flat_map(|z| layers(z).into_iter().map(|l| (l, z.net, Area::from(poured(z, l))))).collect();
        let outlines = Outlines::without_rules(board, ERROR);
        let mut print = Vec::new();
        for (side, silk) in [(Layer::F_CU, Layer::F_SILK), (Layer::B_CU, Layer::B_SILK)] {
            if wish.sides.layers().contains(&side) {
                let shapes: Vec<Shape> = outlines.on(silk).map(|i| outlines.shape(i, silk)).collect();
                let bounds: Vec<Rect> = shapes.iter().map(Shape::bounds).collect();
                print.push((side, shapes, Tree::new(&bounds)));
            }
        }
        let kept = [Layer::F_CU, Layer::B_CU].map(|side| {
            let own: Vec<usize> = (0..bodies.len()).filter(|&i| bodies[i].side == side).collect();
            let around: Vec<Rect> = own.iter().map(|&i| bodies[i].around.grown(bodies[i].off)).collect();
            (side, own, Tree::new(&around))
        });
        let mut nets: HashMap<NetId, Own> = HashMap::new();
        board.tracks.iter().for_each(|t| nets.entry(t.net).or_default().tracks.push(t));
        board.vias.iter().for_each(|v| nets.entry(v.net).or_default().vias.push(v));
        board.footprints.iter().flat_map(|f| &f.pads).for_each(|p| nets.entry(p.net).or_default().pads.push(p));
        Field { board, wish, bodies, edge, outline, poured, print, kept: kept.into(), nets }
    }

    /// Parts that the frame has to make room for.
    pub fn tall(&self) -> Vec<(String, f64)> {
        let is_it = |b: &&Body| b.mm > TALL && self.wish.sides.layers().contains(&b.side);
        let name = |b: &Body| (self.board.footprints[b.part].reference().to_owned(), b.mm);
        match self.wish.machine {
            Machine::Bed => self.bodies.iter().filter(is_it).map(name).collect(),
            Machine::Flying => Vec::new(),
        }
    }

    /// Whether the parts and the edge leave room for a needle. Its own part may be close to a pin that sticks out.
    fn is_clear(&self, side: Layer, at: Pt, own: Option<usize>) -> Result<(), Why> {
        let is_in = |b: &&Body| {
            if own == Some(b.part) && !b.inner.is_empty() {
                return b.inner.contains(at);
            }
            distance(&b.around, at) < f64::from(b.off)
        };
        let kept = self.kept.iter().filter(|k| k.0 == side);
        let near = kept.flat_map(|(_, own, tree)| tree.find(&Rect { min: at, max: at }).into_iter().map(|k| &self.bodies[own[k]]));
        if let Some(b) = near.into_iter().find(is_in) {
            return Err(Why::Part(self.board.footprints[b.part].reference().to_owned()));
        }
        if !self.outline.is_empty()
            && (!self.outline.contains(at) || self.edge.iter().any(|s| s.distance_to(at) < self.wish.to_edge))
        {
            return Err(Why::Edge);
        }
        Ok(())
    }

    /// Whether new copper of another net would cut an area in two here: around it the area comes and goes more than
    /// once.
    fn cuts(&self, net: NetId, layer: Layer, [a, b]: [Pt; 2], wide: Nm) -> bool {
        let far = f64::from(wide / 2 + MARGIN);
        let way = (b - a).vec();
        let turn = way.y.atan2(way.x);
        let ring: Vec<Pt> = (0..32)
            .map(|i| {
                let angle = f64::from(i) * std::f64::consts::PI / 16.0 + 0.05;
                let from = if angle.cos() > 0.0 { b } else { a };
                let (sin, cos) = (turn + angle).sin_cos();
                pt(from.x + (cos * far) as Nm, from.y + (sin * far) as Nm)
            })
            .collect();
        let around = Rect::of(ring.iter().copied());
        let near = self.poured.iter().filter(|p| p.0 == layer && p.1 != net && p.2.bounds().touches(&around));
        near.into_iter().any(|(_, _, area)| {
            let is_in: Vec<bool> = ring.iter().map(|p| area.contains(*p)).collect();
            (0..is_in.len()).filter(|&i| is_in[i] != is_in[(i + 1) % is_in.len()]).count() > 2
        })
    }

    /// Whether a spot would cut print away.
    fn is_printed(&self, side: Layer, at: Pt, wide: Nm) -> bool {
        let spot = Shape::Circle { center: at, radius: wide / 2 + 50_000 };
        let around = spot.bounds();
        let on_side = self.print.iter().filter(|p| p.0 == side);
        on_side.into_iter().any(|(_, shapes, tree)| tree.find(&around).into_iter().any(|i| shapes[i].touches(&spot, 0)))
    }

    /// Whether a track of the net runs through this place anyway.
    fn is_on_track(&self, net: NetId, layer: Layer, at: Pt) -> bool {
        let own = self.nets.get(&net).map_or(&[][..], |n| &n.tracks).iter().filter(|t| t.layer == layer && t.mid.is_none());
        own.into_iter().any(|t| Segment { a: t.start, b: t.end }.distance_to(at) <= t.width / 4)
    }

    /// All that is there already for each of the nets, and why there is nothing where there isn't.
    pub fn there(&self, nets: &[NetId]) -> (Vec<Place>, BTreeMap<NetId, Why>) {
        let (board, wish) = (self.board, self.wish);
        let asked: HashSet<NetId> = nets.iter().copied().collect();
        let mut out: Vec<Place> = Vec::new();
        let mut why: BTreeMap<NetId, Why> = BTreeMap::new();
        // The reason that comes closest to being none.
        let mut no = |net: NetId, reason: Why| {
            let known = why.entry(net).or_insert_with(|| reason.clone());
            if reason < *known {
                *known = reason;
            }
        };
        for &side in wish.sides.layers() {
            let is_back = side == Layer::B_CU;
            let mask = if is_back { Layer::B_MASK } else { Layer::F_MASK };
            for (part, f) in board.footprints.iter().enumerate() {
                let is_spot = is_for_needles(board, f);
                for p in f.pads.iter().filter(|p| asked.contains(&p.net) && p.kind != PadKind::Mechanical) {
                    if !p.layers.contains(side) || !p.layers.contains(mask) {
                        continue;
                    }
                    let copper = p.stack.on(side);
                    let wide = copper.size.x.min(copper.size.y);
                    let mut at = pad_center(p, copper);
                    let mut own = None;
                    let is_smd = p.drill.is_none();
                    if is_smd && !is_spot {
                        // A needle that presses on a pin hides that its solder is broken. Those that fly touch the
                        // end of a pad that sticks out.
                        if wish.machine == Machine::Bed || matches!(copper.shape, PadShape::Custom { .. }) {
                            no(p.net, Why::Part(f.reference().to_owned()));
                            continue;
                        }
                        at = outer_end(f, p, at, copper.size, wish.smallest);
                        own = Some(part);
                    }
                    let name = if p.number.is_empty() { f.reference().to_owned() } else { format!("{}.{}", f.reference(), p.number) };
                    if wide < wish.smallest {
                        no(p.net, Why::Small(wide / 1000));
                    } else if let Err(e) = self.is_clear(side, at, own) {
                        no(p.net, e);
                    } else {
                        let on = if is_spot { On::Spot(f.reference().to_owned()) } else { On::Pin(name) };
                        let cost = if is_spot { 0.0 } else if is_smd { 3.0 } else { 1.0 };
                        out.push(Place { probe: Probe { net: p.net, at, side, wide, on, needle: None }, cost });
                    }
                }
            }
            for v in board.vias.iter().filter(|v| asked.contains(&v.net)) {
                let covered = if is_back { v.tented.1.unwrap_or(board.tented.1) } else { v.tented.0.unwrap_or(board.tented.0) };
                if v.top != side && v.bottom != side {
                    continue;
                }
                let wide = v.size_on(side);
                if covered {
                    no(v.net, Why::Covered);
                } else if wide < wish.smallest {
                    no(v.net, Why::Small(wide / 1000));
                } else if v.drill > HOLE {
                    no(v.net, Why::Hole);
                } else if let Err(e) = self.is_clear(side, v.position, None) {
                    no(v.net, e);
                } else {
                    let probe = Probe { net: v.net, at: v.position, side, wide, on: On::Via, needle: None };
                    out.push(Place { probe, cost: 2.0 });
                }
            }
        }
        let has: HashSet<NetId> = out.iter().map(|p| p.probe.net).collect();
        why.retain(|n, _| !has.contains(n));
        for &n in nets.iter().filter(|n| !has.contains(n)) {
            why.entry(n).or_insert(Why::Inside);
        }
        (out, why)
    }

    /// Where a new spot can begin: along tracks, at vias and at pads, on this side.
    fn copper(&self, net: NetId, side: Layer) -> Vec<(Pt, Option<Nm>)> {
        let mut out: Vec<(Pt, Option<Nm>)> = Vec::new();
        let Some(own) = self.nets.get(&net) else { return out };
        for t in own.tracks.iter().filter(|t| t.layer == side) {
            let mid = t.mid.unwrap_or(t.end);
            for (a, b) in [(t.start, mid), (mid, t.end)] {
                let long = (b - a).vec().length();
                let count = (long / STEP).ceil() as i32;
                // The chord of a round track is not on it, but its ends are.
                let count = if t.mid.is_some() { count.min(1) } else { count };
                for i in 0..=count.max(0) {
                    let k = if count > 0 { f64::from(i) / f64::from(count) } else { 0.0 };
                    let on = |a: Nm, b: Nm| (f64::from(a) + (f64::from(b) - f64::from(a)) * k).round() as Nm;
                    out.push((pt(on(a.x, b.x), on(a.y, b.y)), Some(t.width)));
                }
            }
        }
        let vias = own.vias.iter().filter(|v| v.top == side || v.bottom == side);
        out.extend(vias.filter(|v| v.drill <= HOLE).map(|v| (v.position, None)));
        for p in &own.pads {
            if p.layers.contains(side) && p.kind != PadKind::Mechanical {
                out.push((pad_center(p, p.stack.on(side)), None));
            }
        }
        out.sort_by_key(|p| (p.0.x, p.0.y, p.1.is_none()));
        out.dedup_by_key(|p| p.0);
        out
    }

    /// The best new spot for a net: on a track that is there, or at the end of a short new one. If there is none on
    /// this side, a via brings the net over. It is `far` from other needles of the net.
    pub fn new_spot(&self, router: &Router, net: NetId, reach: Nm, far: Nm, chosen: &Chosen) -> Option<Probe> {
        self.search(router, net, reach, far, chosen, false).or_else(|| self.search(router, net, reach, far, chosen, true))
    }

    fn search(&self, router: &Router, net: NetId, reach: Nm, far: Nm, chosen: &Chosen, over: bool) -> Option<Probe> {
        let all: Vec<Layer> = self.board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect();
        let wish = self.wish;
        let mut clear: HashMap<(Layer, Nm, Nm), Option<(New, f64)>> = HashMap::new();
        let copper: Vec<(Layer, Vec<(Pt, Option<Nm>)>)> = all.iter().map(|&l| (l, self.copper(net, l))).collect();
        let mut best: Option<(f64, Probe)> = None;
        // Straight out, and in between.
        let ways: Vec<(f64, f64)> = (0..16).map(|i| (f64::from(i) * std::f64::consts::PI / 8.0).sin_cos()).collect();
        let first = f64::from(wish.new) / 2.0 + 0.1 * MM;
        let rings = std::iter::once(0.0).chain((0..).map(|i| first + f64::from(i) * STEP).take_while(|r| *r <= f64::from(reach)));
        for ring in rings {
            for &side in wish.sides.layers() {
                let from = copper.iter().filter(|(l, _)| (*l != side) == over);
                for (layer, (from, track)) in from.flat_map(|(l, all)| all.iter().map(move |c| (*l, *c))) {
                    let ways = if ring == 0.0 { &ways[..1] } else { &ways[..] };
                    for (dy, dx) in ways {
                        let at = pt(from.x + (dx * ring).round() as Nm, from.y + (dy * ring).round() as Nm);
                        let probe = Probe { net, at, side, wide: wish.new, on: On::New(New::default()), needle: None };
                        if chosen.is_near_own(net, at, far) {
                            continue;
                        }
                        let crowd = chosen.crowd(&probe);
                        let cost = ring / MM + crowd;
                        if !crowd.is_finite() || best.as_ref().is_some_and(|b| b.0 <= cost) {
                            continue;
                        }
                        // The way there is as wide as the track that it leaves.
                        let wide = track.unwrap_or(wish.new / 4).min(wish.new / 2);
                        let line = (ring > 0.0).then_some(([from, at], wide, layer));
                        let new = *clear.entry((side, at.x, at.y)).or_insert_with(|| {
                            let is_it = self.is_clear(side, at, None).is_ok()
                                && router.has_room_for_spot(net, side, at, wish.new)
                                && !self.cuts(net, side, [at, at], wish.new);
                            let via = if is_it && over { Some(router.has_room_for_via(net, at)?) } else { None };
                            let cuts = |v: (Nm, Nm)| all.iter().any(|l| *l != side && self.cuts(net, *l, [at, at], v.0));
                            let printed = if is_it && self.is_printed(side, at, wish.new) { PRINT } else { 0.0 };
                            (is_it && !via.is_some_and(cuts)).then_some((New { track: None, via }, printed))
                        });
                        let Some((new, printed)) = new else { continue };
                        let cost = cost + printed;
                        if best.as_ref().is_some_and(|b| b.0 <= cost) {
                            continue;
                        }
                        let line = line.filter(|(_, _, on)| !self.is_on_track(net, *on, at));
                        if line.is_none_or(|(l, w, on)| router.has_room_for_line(net, on, l, w) && !self.cuts(net, on, l, w)) {
                            best = Some((cost, Probe { on: On::New(New { track: line, ..new }), ..probe }));
                        }
                    }
                }
            }
            // Further out it only gets worse, unless this one is crowded.
            if best.as_ref().is_some_and(|b| b.0 <= (ring + STEP) / MM) {
                break;
            }
        }
        best.map(|b| b.1)
    }
}

/// The end of a pad that looks away from the middle of its part.
fn outer_end(f: &Footprint, p: &Pad, middle: Pt, size: Pt, needs: Nm) -> Pt {
    let (sin, cos) = p.angle.sin_cos();
    let along = if size.x >= size.y { [cos, -sin] } else { [sin, cos] };
    let out = f64::from((size.x.max(size.y) - needs) / 2).max(0.0);
    let away = (middle - f.transform.translate).vec();
    let sign = if away.x * along[0] + away.y * along[1] < 0.0 { -1.0 } else { 1.0 };
    pt(middle.x + (sign * along[0] * out) as Nm, middle.y + (sign * along[1] * out) as Nm)
}
