//! Copper areas, the copper that was poured into them, planes and areas that forbid something.

use ecad_say::word;
use super::{Converter, said};
use crate::path::{ERROR, Frame, Kind, Shape, nm};
use crate::tree::Node;
use ecad_geom::{Chain, Nm};
use ecad_import::board::*;
use ecad_import::{Level, NO_COPPER, outline, stale};
use ecad_poly::{Corners, PolySet};
use std::collections::{HashMap, HashSet};

impl<'a> Converter<'a> {
    pub fn copper(&mut self) {
        // What was poured, by the area it was poured into.
        let mut poured: HashMap<&str, Vec<&Node>> = HashMap::new();
        let mut free = Vec::new();
        for c in self.every("COPPER") {
            match c.get("POURED") {
                Some(p) => poured.entry(p.text(0)).or_default().push(c),
                None => free.push(c),
            }
        }
        let mut unpoured = Vec::new();
        for t in self.every("TEMPLATE") {
            let own = poured.remove(t.text(0)).unwrap_or_default();
            let name = t.text(2).to_owned();
            let is_bare = own.is_empty();
            if let Some(zone) = self.pour(t, &own) {
                self.board.zones.push(zone);
                if is_bare {
                    unpoured.push(name);
                }
            }
        }
        free.extend(poured.into_values().flatten());
        self.board.rank_zones();
        self.board.merge_zones();
        for name in unpoured {
            let text = word!("Copper areas that were not poured in the original. They are poured here");
            self.report.item(Level::Changed, text, name);
        }
        for c in free {
            self.piece(c);
        }
        self.planes();
        for zone in stale::clear(&mut self.board) {
            let text = word!("Copper areas that run over other nets in the original, as something was moved after they were poured. They are poured anew here");
            self.report.item(Level::Changed, text, zone);
        }
    }

    /// Copper that somebody drew.
    fn piece(&mut self, c: &'a Node) {
        let Some(shape) = Shape::of(c, Frame::default()) else {
            self.report.item(Level::Lost, word!("Copper of a kind that is not known"), c.text(0));
            return;
        };
        let layer = self.layers.of(c.text(2));
        let width = self.width(c.text(1));
        if self.layers.planes.iter().any(|p| p.0 == layer) {
            // On a plane it is what is not copper.
            self.gap(&shape, width, layer);
            return;
        }
        let net = c.get("NETREF").map_or(0, |n| self.net(n.text(0)));
        let group = self.group(c);
        let drawn = self.draw(&shape, width, LayerSet::of(&[layer]));
        self.board.drawings.extend(drawn.into_iter().map(|d| Drawing { net, group, ..d }));
    }

    fn gap(&mut self, shape: &Shape, width: Nm, layer: Layer) {
        let width = width.max(100_000);
        let mut area = PolySet::new();
        match shape.kind {
            Kind::Solid => {
                area = shape.area();
                area.inflate(width / 2, Corners::RoundAll, ERROR as Nm);
            }
            _ => shape.paths().flat_map(|p| p.lines()).for_each(|g| area.append(outline::stroke(&g, width))),
        }
        area.simplify();
        for p in &area.polygons {
            let zone = Zone::new(outline::chains(p), LayerSet::of(&[layer]));
            self.board.zones.push(Zone { keepout: Some(NO_COPPER), name: word!("Gap in the plane").to_owned(), ..zone });
        }
    }

    fn pour(&mut self, t: &'a Node, own: &[&'a Node]) -> Option<Zone> {
        let layer = self.layers.of(t.text(4));
        let name = t.text(2).trim().to_owned();
        let shape = Shape::of(t, Frame::default());
        let chains = shape.as_ref().and_then(Shape::chains);
        let (Some(shape), Some(chains), true) = (shape, chains, layer.is_copper()) else {
            let text = word!("Copper areas that are not closed or on no copper layer");
            self.report.item(Level::Lost, text, name);
            return None;
        };
        let rules = t.get("POURING")?;
        let pen = self.width(rules.text(0)).max(1_000);
        let mut copper = PolySet::new();
        for c in own {
            if let Some(shape) = Shape::of(c, Frame::default()) {
                copper.append(self.drawn_area(&shape, self.width(c.text(1))));
            }
        }
        copper.simplify();
        copper.fracture();
        let (pins, vias) = (!rules.has("NOPINRELIEF"), !rules.has("NOVIARELIEF"));
        if pins != vias {
            let text = word!("Copper areas that join pads and vias in different ways. Vias are always joined all around in KiCad");
            self.report.item(Level::Changed, text, name.as_str());
        }
        let clearance = self.near();
        let hatch = (shape.kind == Kind::Hatched).then(|| self.hatches().remove(shape.hatch.as_str())).flatten();
        let hatch = hatch.and_then(|h| h.first().copied()).map(|(step, width, angle)| Hatch {
            line_width: width.max(pen),
            gap: (step - width).max(pen),
            angle,
            smoothing: 0,
            smoothing_ratio: 0.1,
            min_hole_ratio: 0.1,
        });
        Some(Zone {
            name,
            net: self.net(t.text(3)),
            clearance,
            min_thickness: pen,
            connect: if pins { Connect::Thermal } else { Connect::Solid },
            thermal_gap: if nm(rules.int(2)) > 0 { nm(rules.int(2)) } else { clearance.max(1_000) },
            spoke_width: self.width(rules.text(1)).max(pen),
            empty: !own.is_empty() && copper.is_empty(),
            fills: copper.polygons.into_iter().map(|p| (layer, p.outline)).collect(),
            hatch,
            group: self.group(t),
            islands: if rules.text(7) == "NONE" { Islands::Keep } else { Islands::Remove },
            ..Zone::new(chains, LayerSet::of(&[layer]))
        })
    }

    /// The copper that a pen of this width leaves, with what is inside of it.
    fn drawn_area(&self, shape: &Shape, width: Nm) -> PolySet {
        let mut area = PolySet::new();
        if shape.kind == Kind::Solid {
            area = shape.area();
            area.inflate((width / 2).max(0), Corners::RoundAll, ERROR as Nm);
            return area;
        }
        self.draw(shape, width.max(1_000), LayerSet::of(&[Layer::F_CU])).iter().for_each(|d| area.append(d.area()));
        area
    }

    /// Layers that are all copper. Their net is the one with the name of the layer.
    fn planes(&mut self) {
        let mut edges: Vec<Vec<Chain>> = Vec::new();
        for b in self.every("BOARD") {
            edges.extend(Shape::of(b, Frame::default()).and_then(|s| s.chains()));
        }
        for (layer, name) in self.layers.planes.clone() {
            let wanted = ecad_import::letters::net(&crate::attributes::bars(name.trim()));
            let net = self.board.nets.iter().position(|n| !n.is_empty() && n.eq_ignore_ascii_case(&wanted));
            if net.is_none() {
                let text = word!("Planes that no net has the name of, so nothing is joined to them");
                self.report.item(Level::Changed, text, name.as_str());
            }
            // Those with areas of their own say more than the layer.
            let is_split = self.board.zones.iter().any(|z| z.keepout.is_none() && z.layers.contains(layer));
            for edge in &edges {
                let clearance = self.near().max(1_000);
                self.board.zones.push(Zone {
                    name: name.clone(),
                    net: net.unwrap_or(0),
                    clearance,
                    thermal_gap: clearance.max(200_000),
                    min_thickness: 100_000,
                    islands: if is_split { Islands::Remove } else { Islands::Keep },
                    ..Zone::new(edge.clone(), LayerSet::of(&[layer]))
                });
            }
        }
    }

    pub fn areas(&mut self) {
        let mut zones = Vec::new();
        for a in self.every("AREA") {
            self.area(a, Frame::default(), &mut zones);
        }
        self.board.zones.extend(zones);
    }

    /// An area that forbids something, of the board or of a part.
    pub fn area(&mut self, a: &'a Node, frame: Frame, zones: &mut Vec<Zone>) {
        let words: HashSet<&str> = a.get("USAGE").into_iter().flat_map(|u| &u.atoms).map(|a| a.text.as_str()).collect();
        // The name comes before the layer, and areas of parts have none.
        let last = a.atoms.last().map_or("", |l| &l.text);
        let name = a.atoms.iter().find(|a| a.quoted).map_or("", |a| &a.text).trim().to_owned();
        let shape = Shape::of(a, frame);
        let place = shape.as_ref().map_or(String::new(), |s| format!("{name} at {}", said(s.path.start)));
        let what = Keepout {
            tracks: words.contains("NO_TRACKS"),
            vias: words.contains("NO_VIAS"),
            pads: false,
            // Where no track may be, no copper is poured either.
            copper: words.contains("NO_TRACKS"),
            footprints: words.contains("KEEPOUT"),
        };
        if !(what.tracks || what.vias || what.footprints) {
            let text = word!("Areas that say where parts are placed or tracks are laid by the automatic of CADSTAR");
            self.report.item(Level::Lost, text, place);
            return;
        }
        let mut layers = self.layers.copper(last);
        if layers == LayerSet::EMPTY {
            // One that is only about parts names the layer of these.
            let layer = self.layers.of(last);
            layers = LayerSet::of(&[if layer.is_back() { Layer::B_CU } else { Layer::F_CU }]);
        }
        let Some(chains) = shape.and_then(|s| s.chains()) else {
            self.report.item(Level::Lost, word!("Areas that are not closed"), place);
            return;
        };
        if a.has("AREAHEIGHT") && what.footprints {
            let high = ecad_geom::format_mm(a.get("AREAHEIGHT").map_or(0, |h| nm(h.int(0))));
            let text = word!("Areas where parts may be up to a height. KiCad has none, so no part may be there");
            self.report.item(Level::Changed, text, format!("{place}, {high} mm"));
        }
        // KiCad has no holes in rule areas of parts, but in zones.
        zones.push(Zone { name, keepout: Some(what), ..Zone::new(chains, layers) });
    }

    /// How near poured copper comes to something. Where it has to stay away further, a rule says so.
    fn near(&self) -> Nm {
        ["T_C", "P_C", "V_C"].map(|w| self.spacing(w)).into_iter().filter(|v| *v > 0).min().unwrap_or(0)
    }

    /// The distance between two kinds of things, by the word that CADSTAR has for it.
    pub fn spacing(&self, word: &str) -> Nm {
        let codes = self.root.at(&["ASSIGNMENTS", "CODEDEFS"]);
        codes.and_then(|c| c.all("SPACINGCODE").find(|s| s.text(0) == word)).map_or(0, |s| nm(s.int(1)))
    }
}
