//! A board with its parts as a PDF in which it can be turned: click into the picture, and Acrobat Reader shows it in
//! 3D. All other programs show the still picture on the same page.
//!
//! The parts hang in a list by their names, and copper, pads and print of each side can be hidden there.

mod bits;
mod file;
mod picture;
mod plate;
mod view;

pub use file::{Model, Node, Paint, Skin, What};
pub use file::write as u3d;
pub use picture::draw;
pub use view::View;

use ecad_say::{Said, say};
use ecad_board::Board;
use ecad_paper::Turning;
use ecad_solid::Solid;
use ecad_space::vector::{NOWHERE, with};
use ecad_space::{Folded, Part, Place, Shelf, Source, Space};
use std::collections::HashMap;

/// Behind the board, as on paper.
const GROUND: [f32; 3] = [1.0, 1.0, 1.0];
/// Dots of the still picture for each millimetre of paper.
const DOTS: f64 = 5.0;

/// What goes into the file.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    pub parts: bool,
    /// Also parts that are marked as not fitted.
    pub left_out: bool,
    /// How far a board that bends is folded: 0 for flat, 1 for as its bends say.
    pub fold: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options { parts: true, left_out: false, fold: 1.0 }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Written {
    pub pdf: Vec<u8>,
    /// Parts that are in it.
    pub parts: usize,
    pub triangles: usize,
    /// Parts for which there is no model, and no body could be made.
    pub missing: Vec<String>,
    /// Parts with a body whose height is an estimate.
    pub guessed: Vec<String>,
    /// False if the edge of the board is not closed, and a box stands in for it.
    pub has_outline: bool,
}

impl Written {
    /// For people, a line each.
    pub fn says(&self) -> Vec<Said> {
        let mut out = Vec::new();
        if !self.has_outline {
            out.push(say!("The board's edge is not closed, so a box stands in for it"));
        }
        if !self.missing.is_empty() {
            out.push(say!("Without a body: {}", some(&self.missing)));
        }
        if !self.guessed.is_empty() {
            out.push(say!("Height is an estimate: {}", some(&self.guessed)));
        }
        out
    }
}

/// The first few names, and how many more there are.
fn some(names: &[String]) -> Said {
    const MOST: usize = 8;
    match names.len().saturating_sub(MOST) {
        0 => Said::names(names, ", "),
        more => say!("{} and {more} more", Said::names(&names[..MOST], ", ")),
    }
}

/// `shelf` has to be done with fetching the models of `space`.
pub fn model(board: &Board, space: &Space, shelf: &Shelf, o: Options, out: &mut Written) -> Model {
    let mut model = Model::default();
    let how = |_: usize| o.fold;
    let folded = Folded::new(board, space);
    out.has_outline = space.body.has_outline;
    match &folded {
        Some(f) => {
            let layers = plate::Layers::of(board, f.plates.iter().map(|p| &p.space));
            let group = model.group("Board", None);
            for (p, stand) in f.plates.iter().zip(f.stand(&how)) {
                let name = match (p.stiffener, p.strip()) {
                    (Some(i), _) => f.flex.stiffeners[i].name().english().to_owned(),
                    (None, Some(i)) => f.flex.bends[f.fold.strips[i].bend].name().english().to_owned(),
                    (None, None) if p.is_rigid => "Rigid part".to_owned(),
                    (None, None) => "Flexible part".to_owned(),
                };
                plate::add(&mut model, Some(group), &name, &p.space, &layers, stand.place);
            }
        }
        None => {
            let layers = plate::Layers::of(board, std::iter::once(space));
            plate::add(&mut model, None, "Board", space, &layers, Place::default());
        }
    }
    if !o.parts {
        return model;
    }
    let moved = folded.as_ref().map(|f| f.parts(&space.parts, &how));
    let all: &[Part] = moved.as_deref().unwrap_or(&space.parts);
    let group = model.group("Parts", None);
    let mut known: HashMap<Source, usize> = HashMap::new();
    let mut last = None;
    for p in all.iter().filter(|p| o.left_out || !p.is_left_out) {
        let footprint = &board.footprints[p.footprint as usize];
        let own = |what: &str| Some(what.trim()).filter(|w| !w.is_empty()).map(str::to_owned);
        let reference = own(footprint.reference()).unwrap_or_else(|| "part".to_owned());
        let solid = p.source.as_ref().and_then(|s| Some((s, shelf.get(s).flatten()?)));
        let Some((source, solid)) = solid.filter(|(_, s)| s.triangle_count() > 0) else {
            out.missing.push(reference);
            continue;
        };
        let shape = *known.entry(source.clone()).or_insert_with(|| {
            model.shapes.push(skins(solid));
            model.shapes.len() - 1
        });
        let value = footprint.field("Value").and_then(own);
        let label = value.map_or(reference.clone(), |v| format!("{reference} {v}"));
        model.add(&label, Some(group), p.place, What::Shape(shape), true);
        if last != Some(p.footprint) {
            out.parts += 1;
        }
        last = Some(p.footprint);
        if p.is_guess {
            out.guessed.push(reference);
        }
    }
    for list in [&mut out.missing, &mut out.guessed] {
        list.sort_by_key(|n| (n.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned(), n.len(), n.clone()));
        list.dedup();
    }
    model
}

fn skins(solid: &Solid) -> Vec<Skin> {
    let pieces = solid.pieces.iter().filter(|p| !p.triangles.is_empty());
    let mut out: Vec<Skin> = Vec::new();
    for p in pieces {
        let m = p.material;
        let paint = Paint { color: m.color, opacity: m.opacity, shine: 1.0 - m.roughness };
        // One colour is one skin, or the file would get long lists.
        let at = out.iter().position(|s| s.paint == paint).unwrap_or_else(|| {
            out.push(Skin { paint, points: Vec::new(), normals: Vec::new(), triangles: Vec::new() });
            out.len() - 1
        });
        let first = out[at].points.len() as u32;
        out[at].points.extend(&p.points);
        out[at].normals.extend(&p.normals);
        out[at].triangles.extend(p.triangles.iter().map(|t| t.map(|i| first + i)));
    }
    out
}

/// Every point where it is, and the box around all.
fn points(model: &Model) -> (Vec<[f32; 3]>, [[f32; 3]; 2]) {
    let all: Vec<_> = model.shown().flat_map(|(_, place, skins)| skins.iter().flat_map(move |s| s.points.iter().map(move |p| place.point(*p)))).collect();
    let room = all.iter().fold(NOWHERE, |r, p| with(r, *p));
    if all.is_empty() { (all, [[-1.0; 3], [1.0; 3]]) } else { (all, room) }
}

/// Writes the PDF. `date` is as `2026-12-28`.
pub fn write(board: &Board, space: &Space, shelf: &Shelf, name: &str, date: &str, o: Options) -> Written {
    let mut out = Written::default();
    let model = model(board, space, shelf, o, &mut out);
    out.triangles = model.triangle_count();
    let (sheet, area) = ecad_drawing::for_model(board, name, date);
    let size = [area[1][0] - area[0][0], area[1][1] - area[0][1]];
    let (points, room) = points(&model);
    let views = View::usual(&points, room, size.map(|v| v as f32));
    let [width, height] = size.map(|v| (v * DOTS) as usize);
    let turning = Turning {
        u3d: file::write(&model),
        area,
        views: views.iter().map(seen).collect(),
        ground: GROUND,
        still: draw(&model, &views[0], width, height, GROUND),
        title: format!("{name} in 3D"),
    };
    out.pdf = ecad_paper::pdf_to_turn(&sheet.page(), &turning);
    out
}

fn seen(v: &View) -> ecad_paper::Seen {
    ecad_paper::Seen { name: v.name.clone(), axes: v.axes(), eye: v.eye(), distance: v.distance, angle: v.angle }
}
