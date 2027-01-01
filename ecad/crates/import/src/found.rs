//! Nets of boards that say none: what is joined by copper is one net.

use crate::board::*;
use crate::copper::touch;
use crate::present::{allowed, nearer};
use ecad_geom::{Geometry, Nm, Rect};
use ecad_poly::PolySet;
use std::collections::{BTreeMap, HashMap};

/// Something with copper that belongs to no net yet.
#[derive(Clone, Copy)]
enum Thing {
    Pad(usize, usize),
    Track(usize),
    Via(usize),
    Drawing(usize),
    Zone(usize),
}

/// The copper of something on one layer.
struct Copper {
    thing: Thing,
    net: Net,
    layer: Layer,
    bounds: Rect,
    area: PolySet,
}

fn root(of: &mut [usize], mut i: usize) -> usize {
    while of[i] != i {
        of[i] = of[of[i]];
        i = of[i];
    }
    i
}

impl Board {
    /// All copper of the nets that are wanted.
    fn areas(&self, wanted: impl Fn(Net) -> bool) -> Vec<Copper> {
        let layers: Vec<Layer> = self.copper_layers().collect();
        let depth = |l: Layer| layers.iter().position(|c| *c == l);
        let mut all = Vec::new();
        let mut add = |thing: Thing, net: Net, layer: Layer, area: PolySet| {
            if !area.is_empty() {
                all.push(Copper { thing, net, layer, bounds: area.bounds(), area });
            }
        };
        for (i, f) in self.footprints.iter().enumerate() {
            for (k, p) in f.pads.iter().enumerate().filter(|p| wanted(p.1.net) && p.1.kind != PadKind::Mechanical) {
                for l in layers.iter().filter(|l| p.layers.contains(**l)) {
                    let mut area = p.area_on(*l);
                    area.map(|p| f.global(p));
                    add(Thing::Pad(i, k), p.net, *l, area);
                }
            }
        }
        for (i, t) in self.tracks.iter().enumerate().filter(|t| wanted(t.1.net)) {
            let way = match t.mid {
                Some(mid) => Geometry::Arc(ecad_geom::Arc { start: t.start, mid, end: t.end }),
                None => Geometry::Line(t.start, t.end),
            };
            add(Thing::Track(i), t.net, t.layer, crate::outline::stroke(&way, t.width));
        }
        for (i, v) in self.vias.iter().enumerate().filter(|v| wanted(v.1.net)) {
            let (Some(top), Some(bottom)) = (depth(v.top), depth(v.bottom)) else { continue };
            let area = crate::outline::filled(&Geometry::Circle { center: v.position, radius: v.size / 2 });
            layers[top.min(bottom)..=top.max(bottom)].iter().for_each(|l| add(Thing::Via(i), v.net, *l, area.clone()));
        }
        for (i, d) in self.drawings.iter().enumerate().filter(|d| wanted(d.1.net)) {
            d.layers.iter().filter(|l| l.is_copper()).for_each(|l| add(Thing::Drawing(i), d.net, l, d.area()));
        }
        for (i, z) in self.zones.iter().enumerate().filter(|z| wanted(z.1.net) && z.1.keepout.is_none()) {
            z.fills.iter().for_each(|(l, ring)| add(Thing::Zone(i), z.net, *l, ring.clone().into()));
        }
        all
    }

    /// Makes one net out of two. The first one keeps its name.
    pub fn join_nets(&mut self, keep: Net, gone: Net) {
        let pads = self.footprints.iter_mut().flat_map(|f| f.pads.iter_mut().map(|p| &mut p.net));
        let tracks = self.tracks.iter_mut().map(|t| &mut t.net).chain(self.vias.iter_mut().map(|v| &mut v.net));
        let areas = self.zones.iter_mut().map(|z| &mut z.net).chain(self.drawings.iter_mut().map(|d| &mut d.net));
        pads.chain(tracks).chain(areas).filter(|n| **n == gone).for_each(|n| *n = keep);
    }

    /// Takes out nets that nothing has.
    pub fn drop_unused_nets(&mut self) {
        fn all(b: &mut Board) -> Vec<&mut Net> {
            let pads = b.footprints.iter_mut().flat_map(|f| f.pads.iter_mut().map(|p| &mut p.net));
            let tracks = b.tracks.iter_mut().map(|t| &mut t.net).chain(b.vias.iter_mut().map(|v| &mut v.net));
            let areas = b.zones.iter_mut().map(|z| &mut z.net).chain(b.drawings.iter_mut().map(|d| &mut d.net));
            pads.chain(tracks).chain(areas).collect()
        }
        let used: std::collections::BTreeSet<Net> = all(self).into_iter().map(|n| *n).chain([0]).collect();
        let new: HashMap<Net, Net> = used.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        all(self).into_iter().for_each(|n| *n = new[n]);
        self.nets = used.into_iter().filter_map(|n| self.nets.get(n).cloned()).collect();
    }

    /// A rule for the smallest distance between the copper of two nets, if it is less than `below`.
    pub fn closest_nets(&self, below: Nm) -> Option<Nm> {
        let mut all = self.areas(|_| true);
        all.sort_by_key(|a| a.bounds.min.x);
        let mut least = f64::from(below);
        for (i, a) in all.iter().enumerate() {
            let near = all[i + 1..].iter().take_while(|b| f64::from(b.bounds.min.x) - f64::from(a.bounds.max.x) < f64::from(below));
            for b in near.filter(|b| a.layer == b.layer && (a.net != b.net || a.net == 0)) {
                least = nearer((&a.bounds, &a.area), (&b.bounds, &b.area), least).filter(|d| *d > 0.0).unwrap_or(least);
            }
        }
        (least < f64::from(below)).then(|| allowed(least))
    }

    /// Whether copper is closer than `below` to a hole without copper in it.
    pub fn has_copper_at_holes(&self, below: Nm) -> bool {
        let all = self.areas(|_| true);
        let mut pads = self.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p))).filter(|(_, p)| p.kind == PadKind::Mechanical);
        pads.any(|(f, p)| {
            let Some(h) = p.hole else { return false };
            let (at, radius) = (f.global(p.position), h.size.x.min(h.size.y) / 2);
            let area = crate::outline::filled(&Geometry::Circle { center: at, radius });
            let bounds = area.bounds();
            all.iter().any(|c| c.area.contains(at) || nearer((&bounds, &area), (&c.bounds, &c.area), f64::from(below) - 5_000.0).is_some())
        })
    }

    /// The same for all copper and the edge of the board.
    pub fn closest_copper_to_edge(&self, below: Nm) -> Option<Nm> {
        let edge = self.edge();
        let mut least = f64::from(below);
        for c in self.areas(|_| true) {
            let near = |s: &&ecad_poly::Segment| {
                let (own, b) = (Rect::of([s.a, s.b]), &c.bounds);
                own.max.x >= b.min.x - below && own.min.x <= b.max.x + below && own.max.y >= b.min.y - below && own.min.y <= b.max.y + below
            };
            least = edge.iter().filter(near).map(|s| (c.area.distance_sq(s) as f64).sqrt()).fold(least, f64::min);
        }
        (least < f64::from(below)).then(|| allowed(least))
    }

    /// Finds the nets by what the copper joins, for things that have none. The nets get the names
    /// that KiCad gives to nets without one. Gives back how many there are.
    pub fn find_nets(&mut self) -> usize {
        if self.nets.is_empty() {
            self.nets.push(String::new());
        }
        let all: Vec<(Thing, Layer, Rect, PolySet)> = self.areas(|net| net == 0).into_iter().map(|c| (c.thing, c.layer, c.bounds, c.area)).collect();
        // The same thing on several layers is joined with itself.
        let mut of: Vec<usize> = (0..all.len()).collect();
        let mut first: HashMap<(u8, usize, usize), usize> = HashMap::new();
        for (i, a) in all.iter().enumerate() {
            let key = match a.0 {
                Thing::Pad(f, p) => (0, f, p),
                Thing::Track(i) => (1, i, 0),
                Thing::Via(i) => (2, i, 0),
                Thing::Drawing(i) => (3, i, 0),
                Thing::Zone(i) => (4, i, 0),
            };
            of[i] = *first.entry(key).or_insert(i);
        }
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by_key(|i| all[*i].2.min.x);
        for (n, i) in order.iter().enumerate() {
            let a = &all[*i];
            for k in order[n + 1..].iter().take_while(|k| all[**k].2.min.x <= a.2.max.x) {
                let b = &all[*k];
                let (p, q) = (root(&mut of, *i), root(&mut of, *k));
                if p != q && a.1 == b.1 && a.2.touches(&b.2) && touch(&a.3, &b.3) {
                    of[p.max(q)] = p.min(q);
                }
            }
        }
        let mut groups: BTreeMap<usize, Vec<Thing>> = BTreeMap::new();
        for i in 0..all.len() {
            let r = root(&mut of, i);
            groups.entry(r).or_default().push(all[i].0);
        }
        let (mut count, mut gone) = (0, Vec::new());
        for things in groups.into_values() {
            let mut pads: Vec<(usize, usize)> = things.iter().filter_map(|t| if let Thing::Pad(f, p) = t { Some((*f, *p)) } else { None }).collect();
            pads.dedup();
            let is_alone = things.iter().all(|t| matches!(t, Thing::Pad(..))) && pads.len() < 2;
            // Letters and logos that touch nothing need no net.
            let is_drawn = things.iter().all(|t| matches!(t, Thing::Drawing(_)));
            if is_alone || is_drawn {
                continue;
            }
            count += 1;
            let named = pads.iter().filter(|(f, p)| !self.footprints[*f].reference().is_empty() && !self.footprints[*f].pads[*p].number.is_empty());
            let named = named.min_by_key(|(f, p)| {
                let (r, n) = (self.footprints[*f].reference(), &self.footprints[*f].pads[*p].number);
                (r.len(), r.to_owned(), n.len(), n.clone())
            });
            let mut name = match named {
                Some((f, p)) => format!("Net-({}-Pad{})", self.footprints[*f].reference(), self.footprints[*f].pads[*p].number),
                None => format!("Net-{count}"),
            };
            if self.nets.contains(&name) {
                name = format!("{name} {count}");
            }
            let net = self.net(&name);
            for t in things {
                // Lines of copper with a net are tracks.
                if let Thing::Drawing(i) = t
                    && let Some(track) = track_of(&self.drawings[i], net)
                {
                    self.tracks.push(track);
                    gone.push(i);
                    continue;
                }
                match t {
                    Thing::Pad(f, p) => self.footprints[f].pads[p].net = net,
                    Thing::Track(i) => self.tracks[i].net = net,
                    Thing::Via(i) => self.vias[i].net = net,
                    Thing::Drawing(i) => self.drawings[i].net = net,
                    Thing::Zone(i) => self.zones[i].net = net,
                }
            }
        }
        gone.sort_unstable();
        gone.dedup();
        for i in gone.into_iter().rev() {
            self.drawings.remove(i);
        }
        count
    }
}

/// A line or an arc on one copper layer as a track.
fn track_of(d: &Drawing, net: Net) -> Option<Track> {
    let layer = d.layers.iter().next().filter(|l| l.is_copper() && d.layers.iter().count() == 1)?;
    let (start, mid, end) = match &d.geometry {
        Geometry::Line(a, b) => (*a, None, *b),
        Geometry::Arc(a) => (a.start, Some(a.mid), a.end),
        _ => return None,
    };
    let is_plain = d.fill == ecad_geom::Fill::None && d.width > 0;
    is_plain.then_some(Track { start, mid, end, width: d.width, layer, net, locked: d.locked, mask_opening: None, group: d.group })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::pt;

    #[test]
    fn copper_that_touches_is_a_net() {
        let size = pt(1_000_000, 1_000_000);
        let pad = |n: &str, x| Pad::smd(n, pt(x, 0), size, LayerSet::of(&[Layer::F_CU]));
        let mut f = Footprint { pads: vec![pad("1", 0), pad("2", 5_000_000), pad("3", 10_000_000)], ..Footprint::default() };
        f.fields.push(Field { name: "Reference".into(), text: Text::hidden("U1", false) });
        let layer = |layer| LayerDef { layer, name: None, kind: LayerKind::Signal };
        let track = Track { start: pt(0, 0), mid: None, end: pt(5_000_000, 0), width: 200_000, layer: Layer::F_CU, net: 0, locked: false, mask_opening: None, group: None };
        let across = Track { layer: Layer::B_CU, start: pt(0, 9_000), ..track.clone() };
        let mut b = Board { layers: [Layer::F_CU, Layer::B_CU].map(layer).to_vec(), footprints: vec![f], tracks: vec![track, across], ..Board::default() };
        assert_eq!(b.find_nets(), 2);
        assert_eq!(b.nets, ["", "Net-(U1-Pad1)", "Net-2"]);
        assert_eq!(b.footprints[0].pads.iter().map(|p| p.net).collect::<Vec<_>>(), [1, 1, 0]);
        assert_eq!((b.tracks[0].net, b.tracks[1].net), (1, 2));
    }
}
