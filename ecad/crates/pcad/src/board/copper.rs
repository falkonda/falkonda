//! Poured copper, planes, areas that forbid something, and places where nets are joined on purpose.

use ecad_say::word;
use super::layers::Kind;
use super::parts::OTHER_KEEPOUTS;
use super::{Converter, said};

use crate::shape::{self, ERROR};
use crate::tree::Node;
use ecad_geom::{Chain, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, NO_COPPER, outline, stale};
use ecad_poly::{Corners, PolySet};
use std::collections::HashMap;

/// Pads that lie on each other join their nets on purpose, as in the middle of a star.
pub fn join_stars(f: &mut Footprint) {
    let least = |p: &Pad| f64::from(p.copper.front().size.x.min(p.copper.front().size.y));
    for (i, a) in f.pads.iter().enumerate() {
        for b in &f.pads[i + 1..] {
            let is_near = a.position.distance(b.position) < least(a).min(least(b)) / 2.0;
            if a.net != b.net && a.net != 0 && b.net != 0 && is_near && a.number != b.number {
                let pair = format!("{}, {}", a.number, b.number);
                if !f.net_ties.contains(&pair) {
                    f.net_ties.push(pair);
                }
            }
        }
    }
}

fn ring_of(n: &Node) -> Option<Vec<Pt>> {
    n.get("pcbpoly").or(n.get("pouroutline")).or(n.get("poly")).or(n.get("planeoutline")).and_then(shape::ring)
}

/// The lines around the board as closed ways, if they are closed.
pub fn edges(board: &Board) -> Vec<Vec<Chain>> {
    let mut area = PolySet::new();
    let mut lines: Vec<Geometry> = board.drawings.iter().filter(|d| d.layers.contains(Layer::EDGE)).map(|d| d.geometry.clone()).collect();
    let mut rings: Vec<Vec<Pt>> = Vec::new();
    lines.retain(|g| match g {
        Geometry::Line(..) | Geometry::Arc(_) => true,
        g => {
            rings.extend(outline::filled(g).polygons.into_iter().map(|p| p.outline));
            false
        }
    });
    let ends = |g: &Geometry| -> Vec<Pt> {
        match g {
            Geometry::Line(a, b) => vec![*a, *b],
            Geometry::Arc(a) => a.points(ERROR),
            _ => Vec::new(),
        }
    };
    let near = |a: Pt, b: Pt| a.distance(b) < 10_000.0;
    let mut parts: Vec<Vec<Pt>> = lines.iter().map(ends).filter(|p| p.len() > 1).collect();
    while let Some(mut way) = parts.pop() {
        while !near(way[0], way[way.len() - 1]) {
            let end = way[way.len() - 1];
            let Some(i) = parts.iter().position(|p| near(p[0], end) || near(p[p.len() - 1], end)) else { break };
            let mut next = parts.swap_remove(i);
            if !near(next[0], end) {
                next.reverse();
            }
            way.extend(next.into_iter().skip(1));
        }
        if near(way[0], way[way.len() - 1]) && way.len() > 3 {
            way.pop();
            rings.push(way);
        }
    }
    // Those in others are holes.
    rings.sort_by_key(|r| std::cmp::Reverse(Chain::from_points(r.clone()).signed_area().abs() as i64));
    for r in rings {
        let one = outline::area(&[Chain::from_points(r)]);
        if overlap(&area, &one) {
            area.subtract(&one);
        } else {
            area.append(one);
        }
    }
    area.polygons.iter().map(outline::chains).collect()
}

fn overlap(a: &PolySet, b: &PolySet) -> bool {
    !a.is_empty() && !b.is_empty() && ecad_import::touch(a, b)
}

impl<'a> Converter<'a> {
    pub fn copper(&mut self) {
        let mut unpoured = Vec::new();
        for (p, layer) in self.drawn_on("copperpour95") {
            let Some(mut zone) = self.pour(p, layer) else {
                let text = word!("Copper areas that are not closed");
                self.report.item(Level::Lost, text, format!("{} on {}", p.word("netnameref"), layer.name()));
                continue;
            };
            if !layer.is_copper() {
                // On the solder mask it is an opening.
                let ring = std::mem::take(&mut zone.outline);
                let areas: Vec<Chain> = zone.fills.iter().map(|f| Chain::from_points(f.1.clone())).collect();
                let areas = if areas.is_empty() { ring } else { areas };
                self.board.drawings.extend(areas.into_iter().map(|c| Drawing::filled(Geometry::Polygon(c), layer)));
                continue;
            }
            if zone.fills.is_empty() && !zone.empty {
                unpoured.push(format!("{} on {}", self.board.nets[zone.net], layer.name()));
            }
            self.board.zones.push(zone);
        }
        self.board.rank_zones();
        self.board.merge_zones();
        for name in unpoured {
            let text = word!("Copper areas that were not poured in the original. They are poured here");
            self.report.item(Level::Changed, text, name);
        }
        self.planes();
        for zone in stale::clear(&mut self.board) {
            let text = word!("Copper areas that run over other nets in the original, as something was moved after they were poured. They are poured anew here");
            self.report.item(Level::Changed, text, zone);
        }
        let all = self.layers.all_copper();
        let mut keepouts: Vec<(&Node, LayerSet)> = Vec::new();
        for name in ["polykeepout", "linekeepout"] {
            keepouts.extend(self.drawn_all(name).into_iter().map(|k| (k, all)));
            for (k, layer) in self.drawn_on(name) {
                if layer.is_copper() {
                    keepouts.push((k, LayerSet::of(&[layer])));
                } else {
                    *self.unknown.entry(OTHER_KEEPOUTS.to_owned()).or_default() += 1;
                }
            }
        }
        for (k, layers) in keepouts {
            if k.name == "polykeepout" {
                let zone = self.keepout(k, layers);
                self.board.zones.extend(zone);
                continue;
            }
            // As wide as the thinnest line, which is enough for no track to get across.
            let points: Vec<Pt> = k.all("pt").map(Node::point).collect();
            let [a, b, ..] = points[..] else { continue };
            for p in &outline::stroke(&Geometry::Line(a, b), 100_000).polygons {
                let what = Keepout { tracks: true, vias: true, ..NO_COPPER };
                self.board.zones.push(Zone { keepout: Some(what), ..Zone::new(outline::chains(p), layers) });
            }
        }
        for (k, layer) in self.drawn_on("polycutout") {
            let Some(ring) = ring_of(k) else { continue };
            let chain = Chain::from_points(ring);
            if layer.is_copper() {
                self.board.zones.push(Zone { keepout: Some(NO_COPPER), ..Zone::new(vec![chain], LayerSet::of(&[layer])) });
            } else {
                self.board.drawings.push(Drawing::line(Geometry::Polygon(chain), 50_000, layer));
            }
        }
    }

    /// An area for no track and no via.
    pub fn keepout(&self, k: &Node, layers: LayerSet) -> Option<Zone> {
        let chain = Chain::from_points(ring_of(k)?);
        let what = Keepout { tracks: true, vias: true, ..NO_COPPER };
        Some(Zone { keepout: Some(what), ..Zone::new(vec![chain], layers) })
    }

    fn pour(&mut self, p: &'a Node, layer: Layer) -> Option<Zone> {
        let ring = ring_of(p)?;
        let net = p.get("netnameref").or_else(|| p.get("pcbpoly")?.get("netnameref")).map_or(0, |n| self.net(n.text(0)));
        let pen = shape::width(p);
        let mut copper = PolySet::new();
        let islands: Vec<&Node> = p.all("island").collect();
        for i in &islands {
            let Some(outline) = i.get("islandoutline").and_then(shape::area) else { continue };
            let holes = i.all("cutout").filter_map(|c| c.get("cutoutoutline").and_then(shape::area));
            let mut one = outline::area(&std::iter::once(outline).chain(holes).collect::<Vec<_>>());
            // The outline is where the pen goes.
            one.inflate(pen / 2, Corners::RoundAll, ERROR as Nm);
            for t in i.all("thermal") {
                let points: Vec<Pt> = t.all("pt").map(Node::point).collect();
                let wide = t.length("thermalwidth").or_else(|| p.length("thermalwidth")).unwrap_or(pen).max(1_000);
                if let [a, b, ..] = points[..] && a != b {
                    one.append(outline::stroke(&Geometry::Line(a, b), wide));
                }
            }
            copper.append(one);
        }
        copper.simplify();
        copper.fracture();
        let backoff = p.length("pourbackoff").filter(|b| *b > 0);
        let by_rules = p.is("usedesignrules");
        let clearance = if by_rules { self.near } else { backoff.unwrap_or(self.near) };
        let kind = p.word("thermaltype").to_ascii_lowercase();
        let vias = p.word("viathermaltype").to_ascii_lowercase();
        if !vias.is_empty() && vias != "notherm" {
            let text = word!("Copper areas that reach vias with spokes. Vias are always joined all around in KiCad");
            self.report.item(Level::Changed, text, self.board.nets[net].clone());
        }
        let removal = p.get("islandremoval");
        let words: Vec<String> = removal.into_iter().flat_map(|r| &r.atoms).map(|a| a.text.to_ascii_lowercase()).collect();
        let is_hatched = !matches!(p.word("pourtype").to_ascii_lowercase().as_str(), "solidpour" | "solid" | "nopour" | "none" | "");
        let step = p.length("pourspacing").unwrap_or(0);
        let hatch = Hatch {
            line_width: pen,
            gap: (step - pen).max(pen),
            angle: if p.word("pourtype").contains("45") { ecad_geom::Angle(45.0) } else { ecad_geom::Angle::ZERO },
            smoothing: 0,
            smoothing_ratio: 0.1,
            min_hole_ratio: 0.1,
        };
        Some(Zone {
            net,
            clearance,
            min_thickness: pen,
            connect: if kind == "notherm" { Connect::Solid } else { Connect::Thermal },
            thermal_gap: clearance.max(1_000),
            spoke_width: p.length("thermalwidth").unwrap_or(pen).max(pen),
            empty: !islands.is_empty() && copper.is_empty(),
            fills: if is_hatched { Vec::new() } else { copper.polygons.into_iter().map(|p| (layer, p.outline)).collect() },
            hatch: is_hatched.then_some(hatch),
            islands: if words.iter().any(|w| w == "unconnected") { Islands::Remove } else { Islands::Keep },
            ..Zone::new(vec![Chain::from_points(ring)], LayerSet::of(&[layer]))
        })
    }

    /// Layers that are all copper, with the areas on them that are for another net.
    fn planes(&mut self) {
        let edges = edges(&self.board);
        let copper = self.layers.copper.clone();
        let swell = self.header.and_then(|h| h.length("planeswell")).filter(|s| *s > 0).unwrap_or(self.near);
        let zone = |net: Net, chains: Vec<Chain>, layer: Layer, priority: u32| Zone {
            net,
            priority,
            clearance: swell,
            min_thickness: 100_000,
            thermal_gap: swell.max(200_000),
            ..Zone::new(chains, LayerSet::of(&[layer]))
        };
        for (p, layer) in self.drawn_on("planeobj") {
            let Some(ring) = ring_of(p) else { continue };
            let net = p.get("netnameref").or_else(|| p.nodes.iter().find_map(|n| n.get("netnameref"))).map_or(0, |n| self.net(n.text(0)));
            let gap = p.length("width").unwrap_or(0);
            self.board.zones.push(Zone { name: "Split plane".to_owned(), ..zone(net, vec![Chain::from_points(ring)], layer, 1) });
            self.board.zones.last_mut().into_iter().for_each(|z| z.clearance = z.clearance.max(gap));
        }
        for c in copper.iter().filter(|c| c.kind == Kind::Plane) {
            let net = self.net(&c.net);
            if edges.is_empty() {
                let text = word!("Planes of a board without a closed edge, which say nothing of where they are");
                self.report.item(Level::Lost, text, c.layer.name());
            }
            for e in &edges {
                self.board.zones.push(zone(net, e.clone(), c.layer, 0));
            }
        }
        // What is drawn on a plane is where it has no copper.
        let drawn: Vec<(Vec<Chain>, Layer)> = self.gaps.drain(..).flat_map(|(area, layer)| {
            let all: Vec<_> = area.polygons.iter().map(|p| (outline::chains(p), layer)).collect();
            all
        }).collect();
        for (chains, layer) in drawn {
            let name = word!("Gap in the plane").to_owned();
            self.board.zones.push(Zone { keepout: Some(NO_COPPER), name, ..Zone::new(chains, LayerSet::of(&[layer])) });
        }
    }

    /// Copper that joins two nets on purpose becomes a small part that says so.
    pub fn ties(&mut self) {
        let mut names: HashMap<&str, Vec<Net>> = HashMap::new();
        for n in self.root.all("netlist").flat_map(|l| l.all("net")) {
            if let Some(tie) = n.attribute("TieNet") {
                let net = self.net(n.text(0));
                names.entry(tie).or_default().push(net);
            }
        }
        for (i, (p, layer)) in self.drawn_on("pcbpoly").into_iter().filter(|p| p.0.is("iscoppertie") && p.1.is_copper()).enumerate() {
            let Some(ring) = shape::ring(p) else { continue };
            let tie = p.word("tienetvalue");
            let area = outline::area(&[Chain::from_points(ring.clone())]);
            let position = Geometry::Polygon(Chain::from_points(ring.clone()));
            let middle = ecad_import::geometry_bounds(&position);
            let at = pt(((i64::from(middle.min.x) + i64::from(middle.max.x)) / 2) as Nm, ((i64::from(middle.min.y) + i64::from(middle.max.y)) / 2) as Nm);
            let mut pads = Vec::new();
            for net in names.get(tie).into_iter().flatten() {
                let Some((place, wide)) = self.ends_in(*net, layer, &ring) else { continue };
                let number = (pads.len() + 1).to_string();
                pads.push(Pad {
                    net: *net,
                    copper: Stack::Same(Copper { shape: PadShape::Circle, size: pt(wide, wide), offset: pt(0, 0) }),
                    ..Pad::smd(number, place - at, pt(wide, wide), LayerSet::of(&[layer]))
                });
            }
            if pads.len() < 2 {
                let text = word!("Copper that joins nets on purpose, where no tracks of these nets end. It is only copper now");
                self.report.item(Level::Changed, text, format!("{tie} at {}", said(at)));
                self.board.drawings.push(Drawing::filled(position, layer));
                continue;
            }
            let mut area = area;
            area.map(|p| p - at);
            let all: Vec<String> = pads.iter().map(|p| p.number.clone()).collect();
            let field = |name: &str, text: &str| Field { name: name.to_owned(), text: Text::hidden(text, false) };
            self.board.footprints.push(Footprint {
                key: format!("tie {i}"),
                name: "NetTie".to_owned(),
                position: at,
                fields: vec![field("Reference", &format!("NT{}", i + 1)), field("Value", tie)],
                drawings: area.polygons.iter().flat_map(|p| outline::solid(p, layer)).collect(),
                pads,
                net_ties: vec![all.join(", ")],
                mounting: Mounting::Other,
                board_only: true,
                not_in_bom: true,
                not_in_positions: true,
                ..Footprint::default()
            });
        }
    }

    /// Where something of a net ends in an area, and how wide it is.
    fn ends_in(&self, net: Net, layer: Layer, ring: &[Pt]) -> Option<(Pt, Nm)> {
        let is_in = |p: Pt| ecad_poly::ring_contains(ring, p);
        let tracks = self.board.tracks.iter().filter(|t| t.net == net && t.layer == layer);
        let of_tracks = tracks.flat_map(|t| [(t.start, t.width), (t.end, t.width)]).find(|t| is_in(t.0));
        let vias = || self.board.vias.iter().filter(|v| v.net == net).map(|v| (v.position, v.size)).find(|v| is_in(v.0));
        let pads = || {
            let all = self.board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p)));
            let mut own = all.filter(|(_, p)| p.net == net && p.layers.contains(layer));
            own.find_map(|(f, p)| Some(f.global(p.position)).filter(|p| is_in(*p)).map(|at| (at, p.copper.front().size.x.min(p.copper.front().size.y))))
        };
        of_tracks.or_else(vias).or_else(pads)
    }
}
