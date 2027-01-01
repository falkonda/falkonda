//! SVG files: every path with its fill, its line and what it is cut to.

use crate::color::{Seen, darkness};
use crate::{As, Frame, How, Shapes, Unread};
use ecad_poly::{PolySet, Ring};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use usvg::tiny_skia_path::{PathSegment, Point, Transform};
use usvg::{Color, FillRule, Group, Node, Paint, roxmltree};

/// What a layer of the drawing is for, if its name is that of a layer of boards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Own {
    Print,
    Copper,
    Open,
    Edge,
}

/// Something that is drawn, in points of the file.
struct Piece {
    rings: Vec<Vec<[f64; 2]>>,
    even_odd: bool,
    color: [f32; 3],
    /// It is drawn only inside of all of these.
    cut: Vec<Arc<Vec<Area>>>,
    layer: Option<Own>,
}

type Area = (Vec<Vec<[f64; 2]>>, bool);

pub struct Drawing {
    pub size: [f64; 2],
    pieces: Vec<Piece>,
    pub left_out: Vec<String>,
}

pub fn is_svg(file: &[u8]) -> bool {
    if file.starts_with(&[0x1F, 0x8B]) {
        return true;
    }
    let start = String::from_utf8_lossy(&file[..file.len().min(4096)]);
    let start = start.trim_start_matches('\u{feff}').trim_start();
    start.starts_with('<') && start.contains("<svg") || start.starts_with("<?xml") && String::from_utf8_lossy(file).contains("<svg")
}

fn fonts() -> &'static usvg::FontdbResolver {
    static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(usvg::FontdbResolver::system)
}

fn own(name: &str) -> Option<Own> {
    let plain: String = name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    Some(match plain.trim_start_matches(['f', 'b']) {
        "silks" | "silk" | "silkscreen" => Own::Print,
        "cu" | "copper" => Own::Copper,
        "mask" | "soldermask" => Own::Open,
        "edgecuts" | "edge" | "outline" => Own::Edge,
        _ if plain == "edgecuts" || plain == "boardoutline" => Own::Edge,
        _ => return None,
    })
}

/// The names that Inkscape shows for its layers, by the ids of their groups.
fn layers(text: &str) -> HashMap<String, Own> {
    let Ok(doc) = roxmltree::Document::parse_with_options(text, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }) else {
        return HashMap::new();
    };
    let of = |n: roxmltree::Node| {
        let id = n.attribute("id")?;
        let label = n.attributes().find(|a| a.name() == "label").map(|a| a.value());
        Some((id.to_owned(), label.and_then(own).or_else(|| own(id))?))
    };
    doc.descendants().filter(|n| n.has_tag_name("g") || n.tag_name().name() == "g").filter_map(of).collect()
}

impl Drawing {
    pub fn read(file: &[u8]) -> Result<Drawing, Unread> {
        // A drawing from anywhere has no business with other files of this computer.
        let mut found = usvg::Resolvers { font: fonts(), ..usvg::Resolvers::default() };
        found.image_href.resolve_string = Box::new(|_, _, _| None);
        let tree = usvg::Tree::from_data(file, &usvg::Options::default(), &found).map_err(|e| Unread::Damaged(e.to_string()))?;
        let known = std::str::from_utf8(file).map(layers).unwrap_or_default();
        let mut out = Drawing { size: [f64::from(tree.size().width()), f64::from(tree.size().height())], pieces: Vec::new(), left_out: Vec::new() };
        out.group(tree.root(), &known, &[], None);
        if out.pieces.is_empty() {
            return Err(Unread::Empty);
        }
        out.left_out.sort();
        out.left_out.dedup();
        out.close_up();
        Ok(out)
    }

    /// Cuts off what is empty around it, so that the width is that of what is seen.
    fn close_up(&mut self) {
        let points = self.pieces.iter().flat_map(|p| &p.rings).flatten();
        let start = ([f64::MAX; 2], [f64::MIN; 2]);
        let (min, max) = points.fold(start, |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
        // What lies beside the page is not seen.
        let min: [f64; 2] = std::array::from_fn(|i| min[i].max(0.0));
        let max: [f64; 2] = std::array::from_fn(|i| max[i].min(self.size[i]));
        if max[0] - min[0] < 1e-6 || max[1] - min[1] < 1e-6 {
            return;
        }
        let shift = |rings: &mut Vec<Vec<[f64; 2]>>| rings.iter_mut().flatten().for_each(|p| *p = [p[0] - min[0], p[1] - min[1]]);
        for p in &mut self.pieces {
            shift(&mut p.rings);
            for c in &mut p.cut {
                let mut moved = (**c).clone();
                moved.iter_mut().for_each(|a| shift(&mut a.0));
                *c = Arc::new(moved);
            }
        }
        self.size = [max[0] - min[0], max[1] - min[1]];
    }

    fn group(&mut self, g: &Group, known: &HashMap<String, Own>, cut: &[Arc<Vec<Area>>], layer: Option<Own>) {
        if g.opacity().get() < 0.02 {
            return;
        }
        let layer = known.get(g.id()).copied().or(layer);
        let mut cut = cut.to_vec();
        let mut clip = g.clip_path();
        while let Some(c) = clip {
            let mut areas = Vec::new();
            clip_areas(c.root(), &g.abs_transform().pre_concat(c.transform()), &mut areas);
            cut.push(Arc::new(areas));
            clip = c.clip_path();
        }
        if g.mask().is_some() {
            self.left_out.push("a mask with shades".to_owned());
        }
        if !g.filters().is_empty() {
            self.left_out.push("an effect, such as a shadow".to_owned());
        }
        for node in g.children() {
            match node {
                Node::Group(g) => self.group(g, known, &cut, layer),
                Node::Path(p) if p.is_visible() => self.path(p, &cut, known.get(p.id()).copied().or(layer)),
                Node::Text(t) => self.group(t.flattened(), known, &cut, layer),
                Node::Image(_) => self.left_out.push("a picture inside of the drawing".to_owned()),
                Node::Path(_) => {}
            }
        }
    }

    fn path(&mut self, p: &usvg::Path, cut: &[Arc<Vec<Area>>], layer: Option<Own>) {
        let mut add = |rings: Vec<Vec<[f64; 2]>>, even_odd: bool, color: [f32; 3]| {
            if !rings.is_empty() {
                self.pieces.push(Piece { rings, even_odd, color, cut: cut.to_vec(), layer });
            }
        };
        let turn = p.abs_transform();
        let mut fill = || {
            if let Some(f) = p.fill().filter(|f| f.opacity().get() > 0.02)
                && let Some(color) = paint(f.paint())
            {
                add(rings(p.data(), &turn), f.rule() == FillRule::EvenOdd, faded(color, f.opacity().get()));
            }
        };
        fill();
        if let Some(s) = p.stroke().filter(|s| s.opacity().get() > 0.02)
            && let Some(color) = paint(s.paint())
        {
            let mut line = Some(p.data().clone());
            let own = s.to_tiny_skia();
            if let Some(dash) = &own.dash {
                line = p.data().dash(dash, 4.0);
            }
            let size = (turn.sx * turn.sy - turn.kx * turn.ky).abs().sqrt().max(1e-3);
            if let Some(line) = line.and_then(|l| l.stroke(&own, size * 4.0)) {
                add(rings(&line, &turn), false, faded(color, s.opacity().get()));
            }
        }
    }

    pub fn shapes(&self, how: &How) -> Shapes {
        let frame = Frame::new(self.size, how.width);
        let set = |rings: &[Vec<[f64; 2]>], even_odd: bool| {
            let rings: Vec<Ring> = rings.iter().map(|r| r.iter().map(|p| frame.at(p[0], p[1])).collect()).collect();
            PolySet::filled(&rings, even_odd)
        };
        // Drawn on black paper or on white: if nothing is dark, all of it is meant.
        let edge = 1.0 - how.dark.unwrap_or(0.5).clamp(0.02, 0.98);
        let is_dark = |p: &Piece| (darkness(p.color) > edge) != how.inverted;
        let free = || self.pieces.iter().filter(|p| p.layer.is_none());
        let all_count = !free().any(is_dark);
        let mut looks: [PolySet; 5] = Default::default();
        let mut out = Shapes::default();
        let page = set(&[vec![[0.0, 0.0], [self.size[0], 0.0], self.size, [0.0, self.size[1]]]], false);
        for p in &self.pieces {
            let mut area = set(&p.rings, p.even_odd);
            area.intersect(&page);
            for c in &p.cut {
                let mut inside = PolySet::new();
                for (rings, even_odd) in c.iter() {
                    inside.append(set(rings, *even_odd));
                }
                inside.simplify();
                area.intersect(&inside);
            }
            match p.layer {
                Some(Own::Print) => out.print.append(area),
                Some(Own::Copper) => out.copper.append(area),
                Some(Own::Open) => out.open.append(area),
                Some(Own::Edge) => out.edge.append(area),
                // What is drawn later covers what lies below.
                None if how.what == As::Colors => {
                    let own = how.palette.closest(p.color);
                    for (look, below) in Seen::ALL.iter().zip(&mut looks) {
                        if *look == own { below.union(&area) } else { below.subtract(&area) }
                    }
                }
                None if all_count || is_dark(p) => looks[0].union(&area),
                None => looks[0].subtract(&area),
            }
        }
        let [print, bare, covered, _, board] = looks;
        let add = |to: &mut PolySet, sets: &[&PolySet]| sets.iter().for_each(|s| to.append((*s).clone()));
        match how.what {
            As::Print => add(&mut out.print, &[&print]),
            As::Copper => add(&mut out.copper, &[&print]),
            As::Bare => {
                add(&mut out.copper, &[&print]);
                add(&mut out.open, &[&print]);
            }
            As::Open => add(&mut out.open, &[&print]),
            As::Colors => {
                add(&mut out.print, &[&print]);
                add(&mut out.copper, &[&bare, &covered]);
                add(&mut out.open, &[&bare, &board]);
            }
        }
        out
    }
}

fn clip_areas(g: &Group, turn: &Transform, out: &mut Vec<Area>) {
    for node in g.children() {
        match node {
            Node::Group(g) => clip_areas(g, turn, out),
            Node::Path(p) => {
                let rule = p.fill().map_or(FillRule::NonZero, usvg::Fill::rule);
                out.push((rings(p.data(), &turn.pre_concat(p.abs_transform())), rule == FillRule::EvenOdd));
            }
            Node::Text(t) => clip_areas(t.flattened(), turn, out),
            Node::Image(_) => {}
        }
    }
}

/// The colour, or the mean of a gradient. Patterns have none.
fn paint(p: &Paint) -> Option<[f32; 3]> {
    let three = |c: Color| [c.red, c.green, c.blue].map(|v| f32::from(v) / 255.0);
    let mean = |stops: &[usvg::Stop]| {
        let n = stops.len().max(1) as f32;
        let sum = stops.iter().map(|s| three(s.color())).fold([0.0; 3], |a, b| std::array::from_fn(|i| a[i] + b[i]));
        sum.map(|v| v / n)
    };
    match p {
        Paint::Color(c) => Some(three(*c)),
        Paint::LinearGradient(g) => Some(mean(g.stops())),
        Paint::RadialGradient(g) => Some(mean(g.stops())),
        Paint::Pattern(_) => None,
    }
}

/// As it looks on white paper.
fn faded(color: [f32; 3], opacity: f32) -> [f32; 3] {
    color.map(|c| c * opacity + 1.0 - opacity)
}

/// Curves become straight pieces, fine enough for a drawing that fills a board.
fn rings(p: &usvg::tiny_skia_path::Path, turn: &Transform) -> Vec<Vec<[f64; 2]>> {
    let mut path = p.clone();
    if let Some(moved) = path.clone().transform(*turn) {
        path = moved;
    }
    let size = path.bounds().width().max(path.bounds().height()).max(1e-3);
    let near = f64::from(size) / 4000.0;
    let two = |p: Point| [f64::from(p.x), f64::from(p.y)];
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut own: Vec<[f64; 2]> = Vec::new();
    let mut end = |own: &mut Vec<[f64; 2]>| {
        let ring = std::mem::take(own);
        if ring.len() > 2 {
            out.push(ring);
        }
    };
    for s in path.segments() {
        let last = own.last().copied().unwrap_or_default();
        match s {
            PathSegment::MoveTo(p) => {
                end(&mut own);
                own.push(two(p));
            }
            PathSegment::LineTo(p) => own.push(two(p)),
            PathSegment::QuadTo(a, p) => {
                let (a, p) = (two(a), two(p));
                curve(&mut own, near, [last, mix(last, a, 2.0 / 3.0), mix(p, a, 2.0 / 3.0), p]);
            }
            PathSegment::CubicTo(a, b, p) => curve(&mut own, near, [last, two(a), two(b), two(p)]),
            PathSegment::Close => {
                let first = own.first().copied();
                end(&mut own);
                own.extend(first);
            }
        }
    }
    end(&mut own);
    out
}

fn mix(a: [f64; 2], b: [f64; 2], part: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
}

fn curve(out: &mut Vec<[f64; 2]>, near: f64, [a, b, c, d]: [[f64; 2]; 4]) {
    // How far the inner points are from where they would lie on a line says how many pieces it takes.
    let off = |i: usize| (a[i] - 2.0 * b[i] + c[i]).abs().max((b[i] - 2.0 * c[i] + d[i]).abs());
    let count = ((0.75 * off(0).hypot(off(1)) / near).sqrt().ceil()).clamp(1.0, 200.0) as usize;
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let (ab, bc, cd) = (mix(a, b, t), mix(b, c, t), mix(c, d, t));
        out.push(mix(mix(ab, bc, t), mix(bc, cd, t), t));
    }
}
