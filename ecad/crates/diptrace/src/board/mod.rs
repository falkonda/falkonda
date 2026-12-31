//! Makes one of our boards out of a board file.

mod marks;
mod parts;
mod rules;
mod zones;

use crate::binary::board::{Board as File, Shape as Item};
use crate::binary::bytes::Row;
use crate::binary::details::Details;
use crate::design::{Kind, Lettering, Place, Shape, given, nm, point, real};
use crate::pattern::{Pens, arc, keepout};
use ecad_geom::{Angle, Geometry, Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, Report, Rules};
use std::collections::{HashMap, HashSet};

pub struct Converted {
    pub board: Board,
    pub rules: Rules,
    pub report: Report,
}

pub struct Converter<'a> {
    file: &'a File,
    details: &'a Details,
    board: Board,
    report: Report,
    /// Our copper layers in their order.
    copper: Vec<Layer>,
    inner: LayerSet,
    /// Our nets by theirs.
    nets: Vec<Net>,
    pens: Pens,
}

/// Quarter turns counter-clockwise.
pub fn quarters(n: i64) -> Angle {
    Angle(90.0 * n.rem_euclid(4) as f64)
}

pub fn convert(file: &File, details: &Details) -> Converted {
    let mut c = Converter::new(file, details);
    c.parts();
    c.outline();
    c.traces();
    c.pours();
    c.shapes();
    c.dimensions();
    let rules = c.rules();
    Converted { board: c.board, rules, report: c.report }
}

impl<'a> Converter<'a> {
    fn new(file: &'a File, details: &'a Details) -> Converter<'a> {
        let count = file.layers.len().clamp(2, 32);
        let copper: Vec<Layer> = (0..count)
            .filter_map(|i| match i {
                0 => Some(Layer::F_CU),
                _ if i + 1 == count => Some(Layer::B_CU),
                _ => Layer::inner(i as u32),
            })
            .collect();
        let mut board = Board {
            nets: vec![String::new()],
            precision: 100,
            thickness: 1_600_000,
            tented: (true, true),
            // The program asks for it when it makes Gerber files, and this is what it proposes.
            mask_margin: 100_000,
            paste_margin: -100_000,
            origin: Some(Pt::default()),
            ..Board::default()
        };
        for (i, layer) in copper.iter().enumerate() {
            let name = file.layers.get(i).map_or("", |l| l.text(3)).trim();
            let is_plane = file.layers.get(i).is_some_and(|l| l.int(5) == 1);
            let usual = [layer.name(), "Top".to_owned(), "Bottom".to_owned()];
            board.layers.push(LayerDef {
                layer: *layer,
                name: Some(name.to_owned()).filter(|n| !n.is_empty() && !usual.contains(n)),
                kind: if is_plane { LayerKind::Power } else { LayerKind::Signal },
            });
        }
        let nets = file.nets.iter().map(|n| {
            let name = n.row.text(9).trim();
            let name = if name.is_empty() { format!("Net {}", board.nets.len()) } else { name.to_owned() };
            // Two nets of one name stay two nets.
            let mut own = name.clone();
            let mut i = 2;
            while board.nets.contains(&own) {
                own = format!("{name}_{i}");
                i += 1;
            }
            board.nets.push(own);
            board.nets.len() - 1
        });
        let nets = nets.collect();
        let pattern = given(details.widths.int(0)).map(nm).filter(|w| (1_000..5_000_000).contains(w));
        let inner = copper.iter().copied().filter(|l| *l != Layer::F_CU && *l != Layer::B_CU).collect();
        let pens = Pens { pattern: pattern.unwrap_or(250_000), ..Pens::default() };
        let mut c = Converter { file, details, board, report: Report::default(), copper, inner, nets, pens };
        c.stackup();
        c
    }

    fn layer(&self, n: i64) -> Option<Layer> {
        usize::try_from(n).ok().and_then(|n| self.copper.get(n)).copied()
    }

    fn net(&self, n: i64) -> Net {
        usize::try_from(n).ok().and_then(|n| self.nets.get(n)).copied().unwrap_or(0)
    }

    fn stackup(&mut self) {
        let mut thickness = 0;
        let mut last_copper = false;
        let count = self.details.stack.len();
        for (i, s) in self.details.stack.iter().enumerate() {
            let kind = match self.layer(s.int(0)) {
                Some(l) => StackKind::Copper(l),
                None if i == 0 => StackKind::Outer(Layer::F_MASK),
                None if i + 1 == count => StackKind::Outer(Layer::B_MASK),
                None if s.text(1).to_lowercase().contains("prepreg") => StackKind::Prepreg,
                None => StackKind::Core,
            };
            let own = nm(s.int(4)).max(0);
            last_copper = matches!(kind, StackKind::Copper(_));
            thickness += own;
            self.board.stackup.push(StackLayer {
                kind,
                thickness: own,
                material: if last_copper { String::new() } else { s.text(1).trim().to_owned() },
                epsilon: Some(real(s.int(5))).filter(|e| *e >= 1.0),
                loss: None,
                color: String::new(),
            });
        }
        let _ = last_copper;
        if thickness > 0 {
            self.board.thickness = thickness;
        }
    }

    fn outline(&mut self) {
        let all: Vec<(Pt, bool)> =
            self.file.outline.iter().map(|p| (point(p.int(0), p.int(1)), p.flag(2))).collect();
        let count = all.len();
        let mut i = 0;
        while i < count {
            let (from, next) = (all[i].0, all[(i + 1) % count]);
            let geometry = if next.1 && count > 2 {
                i += 1;
                arc(from, next.0, all[(i + 1) % count].0)
            } else {
                (from != next.0).then_some(Geometry::Line(from, next.0))
            };
            i += 1;
            self.board.drawings.extend(geometry.map(|g| Drawing::line(g, 50_000, Layer::EDGE)));
        }
    }

    fn traces(&mut self) {
        for (net, n) in self.file.nets.iter().enumerate() {
            let net = self.nets[net];
            // Points keep a via after their track has gone back to one layer. Those are not drilled.
            let mut layers: HashMap<(i64, i64), HashSet<i64>> = HashMap::new();
            for w in n.traces.iter().flat_map(|(_, points)| points.windows(2)) {
                for p in w {
                    layers.entry((p.int(0), p.int(1))).or_default().insert(w[1].int(2));
                }
            }
            let is_drilled = |p: &Row| layers.get(&(p.int(0), p.int(1))).is_some_and(|l| l.len() > 1);
            for (_, points) in &n.traces {
                self.trace(points, net, &is_drilled);
            }
        }
    }

    fn trace(&mut self, points: &[Row], net: Net, is_drilled: &dyn Fn(&Row) -> bool) {
        let at = |p: &Row| point(p.int(0), p.int(1));
        for p in points.iter().filter(|p| p.flag(6) && is_drilled(p)) {
            self.via(at(p), nm(p.int(5)), nm(p.int(10)), (p.int(11), p.int(12)), net);
        }
        let mut i = 1;
        while i < points.len() {
            let p = &points[i];
            let (start, mut mid, mut end) = (at(&points[i - 1]), None, at(p));
            if p.flag(8) && i + 1 < points.len() {
                mid = Some(end);
                i += 1;
                end = at(&points[i]);
            }
            i += 1;
            if start == end && mid.is_none() {
                continue;
            }
            if p.int(7) != 0 {
                let text = "Wire bridges. They are not tracks, so their ends are open here";
                self.report.item(Level::Lost, text, self.board.nets[net].clone());
                continue;
            }
            let Some(layer) = self.layer(p.int(2)) else {
                let text = "Tracks on a layer that is not there";
                self.report.item(Level::Lost, text, self.board.nets[net].clone());
                continue;
            };
            let mid = mid.filter(|m| matches!(arc(start, *m, end), Some(Geometry::Arc(_))));
            let width = nm(p.int(4)).max(1_000);
            self.board.tracks.push(Track { start, mid, end, width, layer, net, locked: false, mask_opening: None, group: None });
        }
    }

    pub fn via(&mut self, position: Pt, size: Nm, hole: Nm, layers: (i64, i64), net: Net) {
        // One that more than one track ends at is there more than once.
        let same = |v: &Via| v.position == position && v.net == net && v.size == size;
        let (top, bottom) = match (self.layer(layers.0.min(layers.1)), self.layer(layers.0.max(layers.1))) {
            (Some(a), Some(b)) if a != b => (a, b),
            _ => (Layer::F_CU, Layer::B_CU),
        };
        if self.board.vias.iter().any(|v| same(v) && (v.top, v.bottom) == (top, bottom)) {
            return;
        }
        self.board.vias.push(Via {
            position,
            hole: hole.max(1_000),
            size: size.max(1_000),
            sizes: Vec::new(),
            top,
            bottom,
            micro: false,
            net,
            locked: false,
            tented: (None, None),
            filled: false,
            capped: false,
            unconnected: Unconnected::Keep,
            group: None,
        });
    }

    fn shapes(&mut self) {
        for s in &self.file.shapes {
            let shape = free_shape(s);
            let Some(shape) = shape else {
                self.report.item(Level::Lost, "Drawings of a kind that is not known", s.row.int(6).to_string());
                continue;
            };
            self.shape(s, &shape);
        }
    }

    fn shape(&mut self, s: &Item, shape: &Shape) {
        let net = self.net(s.text.int(3));
        if shape.kind == Kind::Picture {
            let text = "Pictures on the board";
            self.report.item(Level::Lost, text, format!("at {}", said(shape.points.first())));
            return;
        }
        let layer = match shape.place {
            Place::TraceKeepout | Place::PartKeepout => {
                match shape.area() {
                    Some(area) => {
                        let copper = self.copper.iter().copied().collect();
                        self.board.zones.push(keepout(shape.place, area, copper));
                    }
                    None => {
                        let text = "Lines around nothing that say where no track may be";
                        self.report.item(Level::Lost, text, format!("at {}", said(shape.points.first())));
                    }
                }
                return;
            }
            Place::Copper | Place::BackCopper => self.layer(s.row.int(8)).unwrap_or(Layer::F_CU),
            place => place.layer().unwrap_or(Layer::CMTS),
        };
        if shape.kind == Kind::Text {
            if let [a, b, ..] = shape.points[..]
                && !shape.text.is_empty()
            {
                let middle = pt((a.x + b.x) / 2, (a.y + b.y) / 2);
                let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
                let is_upright = matches!(shape.text.angle.0 as i64, 90 | 270);
                let width = if is_upright { h } else { w };
                self.board.texts.push(shape.text.text(middle, Some(width), layer));
            }
            return;
        }
        let usual = if layer.is_copper() { 200_000 } else { self.pens.pattern };
        for mut d in shape.drawings(layer, usual) {
            d.net = if layer.is_copper() { net } else { 0 };
            self.board.drawings.push(d);
        }
    }

    fn dimensions(&mut self) {
        for d in &self.details.dimensions {
            self.dimension(d);
        }
    }

    fn dimension(&mut self, d: &Row) {
        let (a, b, line) = (point(d.int(13), d.int(14)), point(d.int(15), d.int(16)), point(d.int(17), d.int(18)));
        let place = Place::of(d.int(12));
        let layer = place.layer().unwrap_or(Layer::DWGS);
        let (kind, start, end) = match d.int(3) {
            0 => (DimensionKind::Orthogonal { height: line.y - a.y, vertical: false }, a, b),
            1 => (DimensionKind::Orthogonal { height: line.x - a.x, vertical: true }, a, b),
            2 => {
                let (dx, dy) = (f64::from(b.x) - f64::from(a.x), f64::from(b.y) - f64::from(a.y));
                let (lx, ly) = (f64::from(line.x) - f64::from(a.x), f64::from(line.y) - f64::from(a.y));
                let height = (dx * ly - dy * lx) / dx.hypot(dy).max(1.0);
                (DimensionKind::Aligned { height: height.round() as Nm }, a, b)
            }
            _ => {
                let text = "Dimensions of a radius and pointers with a note";
                self.report.item(Level::Lost, text, format!("{} at {}", d.text(26), said(Some(&a))));
                return;
            }
        };
        let letters = Lettering { size: d.int(23) as f64, ..Lettering::default() };
        let text = letters.text(pt((a.x + b.x) / 2, (a.y + b.y) / 2), None, layer);
        let pen = text.size.y / 8;
        self.board.dimensions.push(Dimension {
            kind,
            start,
            end,
            layer,
            text: Text { thickness: Some(pen), ..text },
            text_place: TextPlace::Outside,
            text_aligned: true,
            format: DimensionFormat {
                prefix: String::new(),
                suffix: String::new(),
                units: Units::Mm,
                units_style: UnitsStyle::None,
                precision: 2,
                instead: None,
                trim_zeroes: false,
            },
            line_width: pen.max(100_000),
            arrow_length: nm(d.int(19)).clamp(200_000, 10_000_000),
            inward: false,
            extension_offset: 0,
            extension_height: 500_000,
            locked: false,
            group: None,
        });
    }
}

/// A place in words.
fn said(p: Option<&Pt>) -> String {
    let p = p.copied().unwrap_or_default();
    format!("{}, {} mm", ecad_geom::format_mm(p.x), ecad_geom::format_mm(p.y))
}

fn free_shape(s: &Item) -> Option<Shape> {
    let kind = match s.row.int(6) {
        0 => Kind::Line,
        1 => Kind::Arc,
        2 => Kind::Rect,
        3 => Kind::FilledRect,
        4 => Kind::Round,
        5 => Kind::FilledRound,
        6 => Kind::Text,
        7 | 10 => Kind::Picture,
        8 => Kind::Polyline,
        9 => Kind::Polygon,
        _ => return None,
    };
    Some(Shape {
        kind,
        place: Place::of(s.row.int(4)),
        points: s.points.iter().map(|p| point(p.int(0), p.int(1))).collect(),
        width: given(s.row.int(13)).map(nm),
        text: Lettering {
            text: s.text.text(0).to_owned(),
            font: s.text.text(1).to_owned(),
            is_vector: s.text.flag(4),
            size: s.row.int(7) as f64,
            scale: real(s.text.int(6)),
            angle: quarters(s.row.int(2)),
            mirror: Some(s.row.int(5) != 0),
            inverted: s.text.flag(2),
        },
    })
}
