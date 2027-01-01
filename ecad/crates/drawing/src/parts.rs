//! The drawing that shows where each part goes on one side.

use ecad_say::word;
use crate::changes::SheetChange;
use crate::pen::{Pen, around};
use crate::plate::{self, Facts, View, lines};
use crate::sheet::{GAP, HAIR, LETTER, P2, PAPERS, Scale, Sheet, Sort, THICK, THIN, paper_of, room};
use crate::table::{LINE, wrapped};
use ecad_board::{Board, Footprint, Layer, PadKind};
use ecad_geom::{Pt, Rect, Vec2};
use ecad_scene::Stand;

/// The smallest letters that can be read on paper, and the largest for names, in millimetres.
const SMALLEST: f64 = 0.9;
const LARGEST: f64 = 2.5;
/// More than so many of the names should be readable, or a larger paper is taken.
const READABLE: f64 = 0.95;

fn is_part(f: &Footprint, side: Layer) -> bool {
    let is_put_on = !["MountingHole", "Fiducial"].iter().any(|n| f.lib_id.contains(n))
        && f.pads.iter().any(|p| p.kind != PadKind::Mechanical);
    f.side == side && is_put_on && !f.reference().is_empty() && !f.has_attribute("exclude_from_pos_files")
}

pub fn has_parts(board: &Board, side: Layer) -> bool {
    board.footprints.iter().any(|f| is_part(f, side))
}

struct Part<'a> {
    /// Among those of the board.
    index: usize,
    footprint: &'a Footprint,
    /// Its body as lines, in the file's coordinates.
    lines: Vec<Vec<Pt>>,
    body: Rect,
}

/// The body of a part, as seen from above it.
pub struct Body {
    /// In the file's coordinates.
    pub lines: Vec<Vec<Pt>>,
    pub bounds: Rect,
    /// Whether it is drawn as such, on the Fab layer. Else it is the courtyard, or a box round the pads.
    pub is_drawn: bool,
}

pub fn body(f: &Footprint, side: Layer) -> Body {
    let front = side == Layer::F_CU;
    let (fab, yard) = if front { (Layer::F_FAB, Layer::F_COURTYARD) } else { (Layer::B_FAB, Layer::B_COURTYARD) };
    let on = |layer: Layer| -> Vec<Vec<Pt>> {
        f.shapes.iter().filter(|s| s.layers.contains(layer)).map(|s| lines(&s.geometry)).collect()
    };
    let box_of = |lines: &[Vec<Pt>]| Rect::of(lines.iter().flatten().copied());
    let pads = Rect::of(f.pads.iter().map(|p| p.position));
    // Some have only a mark there, or a line, and no body.
    let is_body = |r: Rect| {
        let ([w, h], [pw, ph]) = (plate::size(r), plate::size(pads));
        !r.is_empty() && w.min(h) > 0.1 && w * h >= 0.2 * pw * ph
    };
    let mut drawn = on(fab);
    let is_drawn = is_body(box_of(&drawn));
    if !is_drawn {
        drawn = on(yard);
    }
    let mut body = box_of(&drawn);
    if !is_body(body) {
        body = f.pads.iter().fold(pads, |r, p| {
            let size = p.stack.on(side).size;
            r.union(Rect::of([p.position]).grown(size.x.max(size.y) / 2))
        });
        let (a, b) = (body.min, body.max);
        drawn = vec![vec![a, Pt { x: b.x, y: a.y }, b, Pt { x: a.x, y: b.y }, a]];
    }
    Body { lines: drawn, bounds: body, is_drawn }
}

fn part(index: usize, f: &Footprint, side: Layer) -> Part<'_> {
    let Body { lines, bounds, .. } = body(f, side);
    Part { index, footprint: f, lines, body: bounds }
}

/// How large the name can be inside of a body of this size on paper, and whether it stands upright.
fn letters(name: &str, [w, h]: P2) -> (f64, bool) {
    let per = Pen::width(name, 1.0);
    let fits = |along: f64, across: f64| (along * 0.9 / per).min(across * 0.75);
    let (level, upright) = (fits(w, h), fits(h, w));
    let is_upright = upright > level * 1.3 && level < LARGEST;
    ((if is_upright { upright } else { level }).min(LARGEST), is_upright)
}

/// The parts of one side, ready to be drawn.
pub struct Side<'a> {
    side: Layer,
    parts: Vec<Part<'a>>,
    /// Around the board and what stands out over its edge.
    pub bounds: Rect,
}

impl<'a> Side<'a> {
    pub fn new(facts: &Facts<'a>, side: Layer) -> Side<'a> {
        let parts: Vec<Part> = facts.board.footprints.iter().enumerate().filter(|(_, f)| is_part(f, side)).map(|(i, f)| part(i, f, side)).collect();
        let bounds = parts.iter().fold(facts.bounds, |r, p| r.union(p.body));
        Side { side, parts, bounds }
    }

    /// Where the body of each part is, with its place among the footprints.
    pub fn bodies(&self) -> impl Iterator<Item = (usize, Rect)> {
        self.parts.iter().map(|p| (p.index, p.body))
    }

    /// How many of the names can be read on paper, from 0 to 1.
    fn readable(&self, scale: Scale) -> f64 {
        let is_readable = |p: &&Part| {
            let size = plate::size(p.body).map(|v| v * scale.factor());
            letters(p.footprint.reference(), size).0 >= SMALLEST
        };
        self.parts.iter().filter(is_readable).count() as f64 / self.parts.len().max(1) as f64
    }

    /// Draws them with the edge of the board. Gives what has to be said about them.
    pub fn draw(&self, s: &mut Sheet, facts: &Facts, v: &View) -> Vec<String> {
        for line in &facts.edge {
            s.canvas.line(&v.all(line), THICK);
        }
        let side = self.side;
        let (mut small, mut left_out) = (Vec::new(), Vec::new());
        for p in &self.parts {
            let f = p.footprint;
            let (a, b) = (v.at(p.body.min.vec()), v.at(p.body.max.vec()));
            let size = [(b[0] - a[0]).abs(), (b[1] - a[1]).abs()];
            let at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let (height, is_upright) = letters(f.reference(), size);
            // Under a name on many pads there are none, or nobody could read it.
            let long = Pen::width(f.reference(), height) / 2.0 + 0.5;
            let half = [long, height / 2.0 + 0.5];
            let half = if is_upright { [half[1], half[0]] } else { half };
            let is_under = |pad: Vec2| {
                let p = v.at(pad);
                f.pads.len() > 8 && (p[0] - at[0]).abs() < half[0] && (p[1] - at[1]).abs() < half[1]
            };
            for pad in f.pads.iter().filter(|p| p.kind != PadKind::Mechanical && !is_under(p.position.vec())) {
                let size = pad.stack.on(side).size.vec().scaled(0.5);
                let corner = |x: f64, y: f64| {
                    v.at(pad.position.vec() + Vec2::new(x * size.x, y * size.y).rotated(pad.angle))
                };
                s.canvas.ring(&[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)], HAIR * 0.6);
            }
            for line in &p.lines {
                s.canvas.line(&v.all(line), THIN * 0.7);
            }
            if let Some(ends) = bar(facts.board, f, side) {
                s.canvas.line(&ends.map(|p| v.at(p)), THICK);
            }
            if f.pads.len() > 2
                && let Some(first) = f.pads.iter().find(|p| matches!(p.number.as_str(), "1" | "A1"))
            {
                // A dot between the first pad and the middle, just inside of the body.
                let pad = v.at(first.position.vec());
                let r = (size[0].min(size[1]) * 0.05).clamp(0.2, 0.7);
                let inside = |p: f64, m: f64, half: f64| m + (p - m).clamp(-(half - 2.5 * r).max(0.0), (half - 2.5 * r).max(0.0));
                s.canvas.area(&around([inside(pad[0], at[0], size[0] / 2.0), inside(pad[1], at[1], size[1] / 2.0)], r, 16));
            }
            if f.has_attribute("dnp") {
                s.canvas.line(&[a, b], HAIR);
                s.canvas.line(&[[a[0], b[1]], [b[0], a[1]]], HAIR);
                left_out.push(f.reference());
            }
            if height < SMALLEST {
                small.push(f.reference());
            }
            let stand = Stand { angle: if is_upright { 90.0 } else { 0.0 }, ..Stand::middle(height.max(0.3)) };
            s.canvas.text(f.reference(), at, stand);
        }
        let mut says = vec![format!("{} parts. A dot marks the first pin, a bar the first pad of parts with two that must not be turned round.", self.parts.len() - left_out.len())];
        if !left_out.is_empty() {
            says.push(format!("Crossed out, not fitted: {}", some(&left_out)));
        }
        if !small.is_empty() {
            says.push(format!("Too small to read on paper: {}", some(&small)));
        }
        says
    }
}

pub fn draw(facts: &Facts, side: Layer, page: [usize; 2], change: &SheetChange) -> Sheet {
    let is_back = side == Layer::B_CU;
    let all = Side::new(facts, side);
    let real = plate::size(all.bounds);
    let foot = 14.0;
    let scale_on = |paper: P2| {
        let [w, h] = room(paper).size();
        Scale::fitting(real, [w - GAP, h - foot], 20.0)
    };
    let share = |paper: P2| all.readable(scale_on(paper));
    let good = PAPERS.iter().find(|p| scale_on(p.1).factor() >= 1.0 && share(p.1) >= READABLE);
    let best = || {
        let most = PAPERS.iter().map(|p| share(p.1)).fold(0.0, f64::max);
        PAPERS.iter().find(|p| share(p.1) >= most)
    };
    let own = change.paper.as_deref().and_then(paper_of);
    let paper = own.unwrap_or_else(|| *good.or_else(best).unwrap_or(&PAPERS[4]));
    let scale = change.own("view").scale.unwrap_or_else(|| scale_on(paper.1));
    let title = if is_back { word!("Parts on the back, seen from the back") } else { word!("Parts on the front") };
    let mut s = Sheet::new(paper, title, &facts.about, scale, page, change);
    let place = room(paper.1);
    let at = [place.middle()[0], place.middle()[1] - foot / 2.0];
    let v = View::new(all.bounds, scale, change.own("view").at.unwrap_or(at), is_back);
    let mut says = Vec::new();
    s.piece("view", if is_back { word!("Parts on the back") } else { word!("Parts on the front") }, Sort::View, at, Some(v), |s, _| says = all.draw(s, facts, &v));
    let says: Vec<String> = says.iter().flat_map(|t| wrapped(t, place.size()[0])).collect();
    let from = [place.min[0], place.max[1] - LINE * (says.len().saturating_sub(1)) as f64];
    s.piece("notes", word!("Notes"), Sort::Note, from, None, |s, at| {
        for (i, line) in says.iter().enumerate() {
            s.canvas.text(line, [at[0], at[1] + LINE * i as f64], Stand::left(LETTER));
        }
    });
    s
}

/// A line beside the first pad of a diode or a capacitor with a plus side, away from the other pad.
fn bar(board: &Board, f: &Footprint, side: Layer) -> Option<[Vec2; 2]> {
    let pads: Vec<_> = f.pads.iter().filter(|p| p.kind != PadKind::Mechanical).collect();
    let [a, b] = pads[..] else { return None };
    let mark = crate::mark(board, f).filter(|m| matches!(m.sign.as_str(), "K" | "+"))?;
    let first = f.pads.get(*mark.pads.first()?)?;
    let other = if first.position == a.position { b } else { a };
    let way = first.position.vec() - other.position.vec();
    let length = way.x.hypot(way.y);
    if length == 0.0 {
        return None;
    }
    let way = way.scaled(1.0 / length);
    let across = Vec2::new(-way.y, way.x);
    let half = first.stack.on(side).size.vec().scaled(0.5);
    let reach = |d: Vec2| {
        let d = d.rotated(ecad_geom::Angle(-first.angle.0));
        d.x.abs() * half.x + d.y.abs() * half.y
    };
    let middle = first.position.vec() + way.scaled(reach(way) + 150_000.0);
    let long = across.scaled(reach(across));
    Some([middle - long, middle + long])
}

pub fn some(names: &[&str]) -> String {
    const MOST: usize = 12;
    match names.len().saturating_sub(MOST) {
        0 => names.join(", "),
        more => format!("{} and {more} more", names[..MOST].join(", ")),
    }
}
