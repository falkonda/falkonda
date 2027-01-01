//! Lines, texts, symbols and dimensions that belong to no part.

use ecad_say::word;
use super::{Converter, said};
use crate::path::{self, ERROR, Frame, Kind, Shape, nm};
use crate::text;
use crate::tree::Node;
use ecad_geom::{Angle, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, map_geometry, outline};
use ecad_poly::PolySet;
use std::collections::HashMap;

/// Attributes of a board that its calculations of signals are made from.
const SIGNALS: [&str; 18] = [
    "Z_tol", "char_Z", "voh", "vol", "cpin", "tthl", "ttlh", "cvia", "dist_cap", "stub_fraction", "diel_thickness", "diel_constant",
    "cond_thickness", "lay_embed", "mat_conduct", "ref_voltage", "volt_amplitude", "diel_loss",
];

/// The lines that fill an area, by the ids of their kinds: distance, width and angle of each set.
pub type Hatches<'a> = HashMap<&'a str, Vec<(Nm, Nm, Angle)>>;

impl<'a> Converter<'a> {
    pub fn hatches(&self) -> Hatches<'a> {
        let codes = self.root.at(&["ASSIGNMENTS", "CODEDEFS"]);
        let one = |h: &Node| {
            let angle = path::angle(h, self.version);
            (nm(h.int(0)), nm(h.int(1)), angle)
        };
        codes.into_iter().flat_map(|c| c.all("HATCHCODE")).map(|c| (c.text(0), c.all("HATCH").map(one).collect())).collect()
    }

    /// What is drawn, on one layer.
    pub fn draw(&self, shape: &Shape, width: Nm, layers: LayerSet) -> Vec<Drawing> {
        let first = layers.iter().next().unwrap_or(Layer::CMTS);
        let mut out: Vec<Drawing> = Vec::new();
        if shape.kind == Kind::Solid {
            let drawn = match shape.path.circle() {
                Some(c) if shape.holes.is_empty() => vec![Drawing::filled(c, first)],
                _ if shape.holes.is_empty() && shape.path.has_area() => vec![Drawing::filled(Geometry::Polygon(shape.path.chain()), first)],
                _ => {
                    let mut area = shape.area();
                    area.fracture();
                    area.polygons.iter().flat_map(|p| outline::solid(p, first)).collect()
                }
            };
            // The pen goes along the edge and makes it wider.
            out.extend(drawn.into_iter().map(|d| Drawing { width, ..d }));
        } else {
            let width = width.max(1_000);
            out.extend(shape.paths().flat_map(|p| p.lines()).map(|g| Drawing::line(g, width, first)));
        }
        if shape.kind == Kind::Hatched {
            let sets = self.hatches().remove(shape.hatch.as_str()).unwrap_or_default();
            for (step, width, angle) in sets {
                out.extend(lines_in(&shape.area(), step, angle).into_iter().map(|g| Drawing::line(g, width.max(1_000), first)));
            }
        }
        out.iter_mut().for_each(|d| d.layers = layers);
        out
    }

    pub fn drawings(&mut self) {
        for f in self.every("FIGURE") {
            let Some(shape) = Shape::of(f, Frame::default()) else {
                self.report.item(Level::Lost, word!("Drawings of a kind that is not known"), f.text(0));
                continue;
            };
            let group = self.group(f);
            let layer = self.drawn_on(f.text(2));
            let width = self.width(f.text(1));
            let drawn = self.draw(&shape, width, layer);
            self.board.drawings.extend(drawn.into_iter().map(|d| Drawing { group, ..d }));
        }
        for t in self.every("TEXT") {
            let group = self.group(t);
            if let Some(text) = self.text(t, 1, Frame::default(), None) {
                self.board.texts.push(Text { group, ..text });
            }
        }
        for b in self.every("BOARD") {
            // Attributes of the board are not drawn, but nobody else knows them.
            for a in b.all("ATTR") {
                let name = self.attributes.get(a.text(0)).copied().unwrap_or_default();
                if SIGNALS.contains(&name) {
                    self.report.item(Level::Lost, word!("Values of the board for calculations of signals. The layers of the board say most of that here"), name);
                } else if !a.text(1).trim().is_empty() && a.text(1) != crate::attributes::ABSENT && !name.starts_with('(') {
                    self.board.title.comments.push(format!("{name}: {}", text::plain(a.text(1))));
                }
            }
        }
        let comments = &mut self.board.title.comments;
        if comments.len() > 9 {
            let text = word!("Attributes of the board, of which KiCad has room for nine");
            comments.drain(9..).for_each(|c| self.report.item(Level::Lost, text, c));
        }
        let symbols: Vec<&Node> = self.root.at(&["LIBRARY"]).into_iter().flat_map(|l| l.all("SYMDEF")).collect();
        for d in self.every("DOCSYMBOL") {
            match symbols.iter().find(|s| s.text(0) == d.text(1)) {
                Some(s) => self.symbol(d, s),
                None => self.report.item(Level::Lost, word!("Symbols that the file does not have"), d.text(1)),
            }
        }
    }

    /// Where something is drawn. Copper is one of the layers with copper then.
    pub fn drawn_on(&self, id: &str) -> LayerSet {
        LayerSet::of(&[self.layers.of(id)])
    }

    /// A text whose words are at `i`, followed by its look and its layer.
    pub fn text(&self, t: &Node, i: usize, frame: Frame, instead: Option<Layer>) -> Option<Text> {
        let layer = instead.unwrap_or_else(|| self.layers.of(t.text(i + 2)));
        let letters = self.letters.get(t.text(i + 1)).cloned().unwrap_or_default();
        let text = text::text(t.text(i), t, &letters, frame, self.version, layer);
        (!text.text.trim().is_empty()).then_some(text)
    }

    /// A drawing from the library, such as a frame or a logo.
    fn symbol(&mut self, d: &Node, s: &Node) {
        let place = self.layers.of(d.text(2));
        let at = Frame::default().of(d);
        let angle = path::angle(d, self.version);
        let back = d.has("MIRROR");
        let scale = d.get("SCALE").filter(|s| s.int(0) > 0 && s.int(1) > 0).map_or(1.0, |s| s.int(0) as f64 / s.int(1) as f64);
        let frame = Frame::at(s.get("PT"));
        let group = self.group(d);
        let put = |p: Pt| {
            let p = pt(if back { -p.x } else { p.x }, p.y);
            let by = |v: Nm| (f64::from(v) * scale).round() as Nm;
            pt(by(p.x), by(p.y)).rotated(angle) + at
        };
        // What has no layer of its own goes to that of the symbol.
        let on = |id: &str| if matches!(id, "LAY0" | "LAY1" | "LAY2" | "LAY3") { place } else { self.layers.of(id) };
        let mut drawn = Vec::new();
        for f in s.all("FIGURE") {
            let Some(shape) = Shape::of(f, frame) else { continue };
            let width = self.width(f.text(1));
            for d in self.draw(&shape, width, LayerSet::of(&[on(f.text(2))])) {
                drawn.push(Drawing { geometry: map_geometry(&d.geometry, &put), group, ..d });
            }
        }
        let mut texts = Vec::new();
        for t in s.all("TEXT") {
            if let Some(mut text) = self.text(t, 1, frame, Some(on(t.text(3)))) {
                text.position = put(text.position);
                text.size = pt((f64::from(text.size.x) * scale) as Nm, (f64::from(text.size.y) * scale) as Nm);
                text.thickness = text.thickness.map(|t| ((f64::from(t) * scale) as Nm).max(1_000));
                let own = if back { Angle(180.0 - text.angle.0) } else { text.angle };
                text.angle = (own + angle).normalized();
                text.mirror ^= back;
                texts.push(Text { group, ..text });
            }
        }
        self.board.drawings.extend(drawn);
        self.board.texts.extend(texts);
    }

    pub fn dimensions(&mut self) {
        for d in self.every("DIMENSIONS").flat_map(|d| &d.nodes) {
            let made = match d.name.as_str() {
                "LINEARDIM" => self.linear(d),
                _ => None,
            };
            match made {
                Some(made) => self.board.dimensions.push(made),
                None => self.drawn_dimension(d),
            }
        }
    }

    fn linear(&self, d: &Node) -> Option<Dimension> {
        let mut layer = self.layers.of(d.text(0));
        if layer.is_copper() {
            layer = Layer::DWGS;
        }
        let points = |name: &str| -> Option<[Pt; 2]> {
            let mut all = d.get(name)?.all("PT").map(|p| Frame::default().point(p));
            Some([all.next()?, all.next()?])
        };
        let ([a, b], [p, q]) = (points("EXTLINE")?, points("LINEARLINE")?);
        let kind = match d.text(1) {
            "DIMENSION_ORTHOGONAL" if (p.y - q.y).abs() <= (p.x - q.x).abs() => DimensionKind::Orthogonal { height: p.y - a.y, vertical: false },
            "DIMENSION_ORTHOGONAL" => DimensionKind::Orthogonal { height: p.x - a.x, vertical: true },
            "DIMENSION_DIRECT" => {
                let v = |p: Pt| (f64::from(p.x) - f64::from(a.x), f64::from(p.y) - f64::from(a.y));
                let ((dx, dy), (lx, ly)) = (v(b), v(p));
                DimensionKind::Aligned { height: ((dx * ly - dy * lx) / dx.hypot(dy).max(1.0)).round() as Nm }
            }
            _ => return None,
        };
        let text = self.text(d.get("TEXT")?, 1, Frame::default(), Some(layer))?;
        let is_inch = !matches!(d.get("UNITS").map_or("MM", |u| u.text(0)), "MM" | "CM" | "METRE" | "MICROMETRE");
        let line = d.get("LINEARLINE").map_or(0, |l| self.width(l.text(0)));
        // The words have the number in them, which ours measures by itself.
        let words = d.get("TEXT").map_or("", |t| t.text(1));
        let has_unit = words.contains("<@UNITS");
        Some(Dimension {
            kind,
            start: a,
            end: b,
            layer,
            text,
            text_place: TextPlace::Manual,
            text_aligned: false,
            format: DimensionFormat {
                prefix: String::new(),
                suffix: String::new(),
                units: if is_inch { Units::Inch } else { Units::Mm },
                units_style: if has_unit { UnitsStyle::Bare } else { UnitsStyle::None },
                precision: d.int(2).clamp(0, 5) as usize,
                instead: None,
                trim_zeroes: false,
            },
            line_width: line.max(50_000),
            arrow_length: d.get("DIMARROW").map_or(1_000_000, |a| nm(a.int(0))).clamp(200_000, 10_000_000),
            inward: false,
            extension_offset: 0,
            extension_height: 500_000,
            locked: false,
            group: None,
        })
    }

    /// One that KiCad has no kind for: its lines and its words.
    fn drawn_dimension(&mut self, d: &Node) {
        let layer = self.drawn_on(d.text(0));
        let lines = d.nodes.iter().filter(|n| n.name.ends_with("LINE") && n.name != "EXTLINE");
        for l in lines {
            let width = self.width(l.text(0)).max(50_000);
            let points: Vec<Pt> = l.all("PT").map(|p| Frame::default().point(p)).collect();
            for w in points.windows(2).filter(|w| w[0] != w[1]) {
                let line = Drawing::line(Geometry::Line(w[0], w[1]), width, Layer::DWGS);
                self.board.drawings.push(Drawing { layers: layer, ..line });
            }
        }
        let text = d.get("TEXT").and_then(|t| self.text(t, 1, Frame::default(), None));
        let text_said = text.as_ref().map_or(String::new(), |t| format!("{} at {}", t.text, said(t.position)));
        self.board.texts.extend(text);
        let text = word!("Dimensions of radii, diameters and angles are lines and words now, which do not measure any more");
        self.report.item(Level::Changed, text, text_said);
    }
}

/// Lines across an area, as far as they are in it.
pub fn lines_in(area: &PolySet, step: Nm, angle: Angle) -> Vec<Geometry> {
    let mut area = area.clone();
    if area.is_empty() || step < 10_000 {
        return Vec::new();
    }
    // Turned so that the lines run from left to right.
    let turned = |p: Pt, a: Angle| p.rotated(a);
    area.map(|p| turned(p, -angle));
    let bounds = area.bounds();
    if (bounds.max.y - bounds.min.y) / step > 20_000 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut y = bounds.min.y.div_euclid(step) * step + step / 2;
    while y < bounds.max.y {
        let mut cuts: Vec<Nm> = area.rings().flat_map(|r| ecad_poly::ring_crossings(r, y).collect::<Vec<_>>()).collect();
        cuts.sort_unstable();
        for c in cuts.chunks_exact(2).filter(|c| c[1] - c[0] > ERROR as Nm) {
            out.push(Geometry::Line(turned(pt(c[0], y), angle), turned(pt(c[1], y), angle)));
        }
        y += step;
    }
    out
}
