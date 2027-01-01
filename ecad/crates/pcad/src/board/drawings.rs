//! Tracks, vias, lines, texts and dimensions that belong to no part.

use ecad_say::word;
use super::{Converter, said};
use crate::names::plain;
use crate::shape::{self, ERROR};
use crate::text;
use crate::tree::Node;
use ecad_geom::{Arc, Chain, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, outline};
use ecad_poly::{Corners, PolySet};
use std::collections::HashSet;

impl<'a> Converter<'a> {
    pub fn drawings(&mut self) {
        for name in ["line", "arc", "triplepointarc"] {
            for (n, layer) in self.drawn_on(name) {
                let Some(g) = shape::stroke(n) else { continue };
                self.stroke(n, g, layer);
            }
        }
        // Two lines on each other are one.
        let mut seen = HashSet::new();
        let key = |p: Pt| (p.x, p.y);
        self.board.tracks.retain(|t| {
            let ends = (key(t.start).min(key(t.end)), key(t.start).max(key(t.end)));
            seen.insert((ends, t.mid.map(key), t.width, t.layer, t.net))
        });
        for (p, layer) in self.drawn_on("pcbpoly").into_iter().chain(self.drawn_on("poly")) {
            if p.is("iscoppertie") && layer.is_copper() {
                continue;
            }
            let Some(chain) = shape::area(p) else { continue };
            if self.layers.is_plane(layer) {
                self.gaps.push((outline::area(&[chain]), layer));
                continue;
            }
            let net = if layer.is_copper() { self.net(p.word("netnameref")) } else { 0 };
            self.board.drawings.push(Drawing { net, ..Drawing::filled(Geometry::Polygon(chain), layer) });
        }
        for (o, layer) in self.drawn_on("boardoutlineobj") {
            let width = o.length("width").unwrap_or(50_000).clamp(10_000, 200_000);
            let polygons = o.all("enhancedpolygon").flat_map(shape::sides);
            let older = o.all("pcbpoly").filter_map(shape::area).map(Geometry::Polygon);
            self.board.drawings.extend(polygons.chain(older).map(|g| Drawing::line(g, width, layer)));
        }
        // Letters on the layer of the edge are no edge.
        let beside = |l: Layer| if l == Layer::EDGE { Layer::DWGS } else { l };
        for (t, layer) in self.drawn_on("text").into_iter().map(|(t, l)| (t, beside(l))) {
            let words = plain(t.text(0));
            if !words.trim().is_empty() {
                let made = text::text(&words, t, t.place(), &self.style(t), layer);
                self.board.texts.push(made);
            }
        }
        for (a, layer) in self.drawn_on("attr").into_iter().map(|(a, l)| (a, beside(l))) {
            // Those of the board itself, which show their words if they are to be seen.
            if a.is("isvisible") && !a.text(1).trim().is_empty() {
                let made = text::text(&plain(a.text(1)), a, a.place(), &self.style(a), layer);
                self.board.texts.push(made);
            }
        }
        for v in self.drawn_all("via") {
            self.via(v);
        }
    }

    fn stroke(&mut self, n: &Node, g: Geometry, layer: Layer) {
        let width = shape::width(n);
        if self.layers.is_plane(layer) {
            let mut area: PolySet = outline::stroke(&g, width);
            area.inflate(0, Corners::RoundAll, ERROR as Nm);
            self.gaps.push((area, layer));
            return;
        }
        let net = self.net(n.word("netnameref"));
        if layer == Layer::EDGE {
            self.board.drawings.push(Drawing::line(g, width.clamp(10_000, 200_000), layer));
            return;
        }
        // A file without nets has its tracks without them.
        if !layer.is_copper() || (net == 0 && self.board.nets.len() > 1) {

            self.board.drawings.push(Drawing::line(g, width, layer));
            return;
        }
        let locked = n.is("isfixed");
        let mut add = |start: Pt, mid: Option<Pt>, end: Pt| {
            self.board.tracks.push(Track { start, mid, end, width, layer, net, locked, mask_opening: None, group: None });
        };
        match g {
            Geometry::Line(a, b) => add(a, None, b),
            Geometry::Arc(Arc { start, mid, end }) => add(start, Some(mid), end),
            Geometry::Circle { center: c, radius: r } => {
                let (left, right) = (pt(c.x - r, c.y), pt(c.x + r, c.y));
                add(left, Some(pt(c.x, c.y - r)), right);
                add(right, Some(pt(c.x, c.y + r)), left);
            }
            _ => {}
        }
    }

    fn via(&mut self, v: &Node) {
        let position = v.place();
        let net = self.net(v.word("netnameref"));
        let Some(style) = self.vias.get(v.word("viastyleref")) else {
            self.report.item(Level::Lost, word!("Vias of a style that the file does not have"), said(position));
            return;
        };
        let here: Vec<(Layer, Nm)> = style.stack(&self.layers).iter().map(|(l, c)| (*l, c.map_or(0, |c| c.size.x.min(c.size.y)))).collect();
        let deep = |n: i64| self.layers.copper.iter().position(|c| c.number == n);
        let (first, last) = match (deep(style.span.0), deep(style.span.1)) {
            (Some(a), Some(b)) if a != b => (a.min(b), a.max(b)),
            _ => (0, here.len() - 1),
        };
        let here = &here[first..=last];
        let largest = here.iter().map(|h| h.1).max().unwrap_or(0);
        let usual = if here[0].1 > 0 { here[0].1 } else { largest };
        let hole = style.hole.max(1_000);
        let is_open = |n: i64| style.is_open(n);

        self.board.vias.push(Via {
            position,
            hole,
            size: usual.max(hole + 2_000),
            sizes: here.iter().filter(|h| h.1 > 0 && h.1 != usual).copied().collect(),
            top: here[0].0,
            bottom: here[here.len() - 1].0,
            micro: false,
            net,
            joined: Default::default(),
            locked: v.is("isfixed"),
            tented: (Some(!is_open(4)), Some(!is_open(5))),
            filled: false,
            capped: false,
            unconnected: if here.iter().any(|h| h.1 == 0) { Unconnected::KeepEnds } else { Unconnected::Keep },
            group: None,
        });
    }

    pub fn dimensions(&mut self) {
        for (d, layer) in self.drawn_on("dimension") {
            let layer = if layer == Layer::EDGE { Layer::DWGS } else { layer };
            match self.measured(d, layer) {
                Some(made) => self.board.dimensions.push(made),
                None => self.drawn_dimension(d, layer),
            }
        }
    }

    /// One between two points that lies across or along.
    fn measured(&self, d: &Node, layer: Layer) -> Option<Dimension> {
        if !d.word("dimstyle").eq_ignore_ascii_case("dim_point_to_point") {
            return None;
        }
        let vertical = match d.word("dimorient").to_ascii_lowercase().as_str() {
            "dim_vertical" => true,
            "dim_horizontal" => false,
            _ => return None,
        };
        let points: Vec<Pt> = d.get("dimpoints")?.all("pt").map(Node::point).collect();
        let [start, end, middle, ..] = points[..] else { return None };
        let lines = d.at(&["dimdimlinegraphics", "dimgraphics"])?;
        let line = lines.all("dimgraphic").find_map(|g| g.get("line"))?;
        let on = line.place();
        let height = if vertical { on.x - start.x } else { on.y - start.y };
        let words = d.at(&["dimtextgraphics", "dimgraphics", "dimgraphic", "text"])?;
        let is_inch = !d.word("dimunits").ends_with("_mm");
        let is_mil = d.word("dimunits").ends_with("mil") || d.word("dimunits").ends_with("mils");
        Some(Dimension {
            kind: DimensionKind::Orthogonal { height, vertical },
            start,
            end,
            layer,
            text: text::text(&plain(words.text(0)), words, middle, &self.style(words), layer),
            text_place: TextPlace::Manual,
            text_aligned: false,
            format: DimensionFormat {
                prefix: String::new(),
                suffix: String::new(),
                units: if is_mil { Units::Mils } else if is_inch { Units::Inch } else { Units::Mm },
                units_style: if d.is("dimdisplayunits") { UnitsStyle::Bare } else { UnitsStyle::None },
                precision: d.get("dimprecision").map_or(2, |p| p.int(0)).clamp(0, 5) as usize,
                instead: None,
                trim_zeroes: false,
            },
            line_width: shape::width(line).max(50_000),
            arrow_length: d.length("arrowheadheight").unwrap_or(1_000_000).clamp(200_000, 10_000_000),
            inward: false,
            extension_offset: 0,
            extension_height: 500_000,
            locked: false,
            group: None,
        })
    }

    /// One that KiCad has no kind for: its lines and its words.
    fn drawn_dimension(&mut self, d: &Node, layer: Layer) {
        let mut words = String::new();
        for g in d.nodes.iter().flat_map(|n| n.all("dimgraphics")).flat_map(|g| g.all("dimgraphic")).flat_map(|g| &g.nodes) {
            match g.name.as_str() {
                "text" => {
                    words = format!("{} at {}", g.text(0), said(g.place()));
                    let made = text::text(&plain(g.text(0)), g, g.place(), &self.style(g), layer);
                    self.board.texts.push(made);
                }
                "poly" | "pcbpoly" => {
                    let area = shape::ring(g).map(Chain::from_points);
                    self.board.drawings.extend(area.map(|c| Drawing::filled(Geometry::Polygon(c), layer)));
                }
                _ => self.board.drawings.extend(shape::stroke(g).map(|s| Drawing::line(s, shape::width(g), layer))),
            }
        }
        let text = word!("Dimensions of radii, diameters and angles are lines and words now, which do not measure any more");
        self.report.item(Level::Changed, text, words);
    }
}
