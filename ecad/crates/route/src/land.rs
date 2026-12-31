//! Room for something new on one layer: a spot that a needle can touch, and a short track to it.

use crate::item::{Item, Kinds, Layers, Net};
use crate::router::Router;
use crate::world::{ROOT, Search};
use ecad_board::{Layer, NetId};
use ecad_geom::{Nm, Pt};
use ecad_poly::Segment;
use ecad_shape::Shape;

impl Router<'_> {
    /// Whether a round spot has its distance from everything on other nets, and keeps off the pads of its own,
    /// whose solder it would draw away.
    pub fn has_room_for_spot(&self, net: NetId, layer: Layer, at: Pt, wide: Nm) -> bool {
        let Some(item) = self.landing(net, layer, at, wide) else { return false };
        let nothing = |_: &crate::item::Thing, _: &crate::item::Thing| Some(0);
        let pads = Search {
            other_nets_only: false,
            override_exempt: true,
            clearance: Some(&nothing),
            ..Search { limit: Some(1), ..Search::any(Kinds::SOLID) }
        };
        self.is_free(&item) && self.world.hits(ROOT, &(&item).into(), &pads).is_empty()
    }

    /// The same for a straight track, which may end on what is on its net.
    pub fn has_room_for_line(&self, net: NetId, layer: Layer, line: [Pt; 2], wide: Nm) -> bool {
        self.straight(net, layer, line, wide).is_some_and(|i| self.is_free(&i))
    }

    /// Diameter and hole of the usual via of a net, if there is room for one.
    pub fn has_room_for_via(&self, net: NetId, at: Pt) -> Option<(Nm, Nm)> {
        let (via, size) = self.usual_via(net, at);
        self.is_free(&via).then_some(size)
    }

    fn usual_via(&self, net: NetId, at: Pt) -> (Item, (Nm, Nm)) {
        let net = Net::new(net.0);
        let s = self.sizes_for(Pt::default(), None, net, 0);
        (Item::via(at, s.via_layers, s.via_diameter, s.via_drill, net, s.via_kind), (s.via_diameter, s.via_drill))
    }

    /// Lets a spot count as if it was on the board already, with a track to it and a via in it.
    pub fn take_room(&mut self, net: NetId, layer: Layer, at: Pt, wide: Nm, track: Option<([Pt; 2], Nm, Layer)>, via: bool) {
        let track = track.and_then(|(line, wide, layer)| self.straight(net, layer, line, wide));
        let via = via.then(|| self.usual_via(net, at).0);
        for item in self.landing(net, layer, at, wide).into_iter().chain(track).chain(via) {
            self.world.add(ROOT, item);
        }
    }

    fn is_free(&self, item: &Item) -> bool {
        let any = Search { limit: Some(1), ..Search::any(Kinds::ANY) };
        self.world.hits(ROOT, &item.into(), &any).is_empty()
    }

    fn landing(&self, net: NetId, layer: Layer, at: Pt, wide: Nm) -> Option<Item> {
        let layer = Layers::one(self.layers.number(layer)?);
        Some(Item::solid(at, Shape::Circle { center: at, radius: wide / 2 }, Net::new(net.0), layer))
    }

    fn straight(&self, net: NetId, layer: Layer, [a, b]: [Pt; 2], wide: Nm) -> Option<Item> {
        Some(Item::segment(Segment { a, b }, wide, Net::new(net.0), self.layers.number(layer)?))
    }
}
