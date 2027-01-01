//! The drawing for the board house.

use ecad_say::word;
use crate::changes::{How, SheetChange};
use crate::facts::{self, About, mm, of};
use crate::pen::Pen;
use crate::sheet::{Area, GAP, HAIR, LETTER, P2, PAPERS, Piece, Scale, Sheet, Sort, THICK, THIN, paper_of, room};
use crate::size::{self, Measured, Says};
use crate::table::{Notes, Table};
use ecad_board::{Board, Geometry, Layer, PadKind};
use ecad_geom::{Pt, Rect, Vec2};
use ecad_scene::{Scene, Stand};
use ecad_space::Height;
use std::sync::{Arc, OnceLock};

/// The narrowest column for the notes.
pub const COLUMN: f64 = 100.0;
/// Round the board, for its sizes.
const AROUND: f64 = 16.0;
/// More holes than this without copper, and only the first are in the table.
const MOST: usize = 30;

/// The outline of a board, which stays as long as the board does.
pub struct Outline {
    pub edge: Vec<Vec<Pt>>,
    pub bounds: Rect,
    /// Places of the outline that a size can hold on to.
    pub corners: Vec<Pt>,
    /// Its round pieces, with their radius.
    pub rounds: Vec<(Pt, f64)>,
}

impl Outline {
    pub fn new(board: &Board) -> Outline {
        let edge = edge(board);
        let bounds = bounds(board, &edge);
        Outline { corners: crate::anchor::corners(board, bounds), rounds: crate::anchor::rounds(board), edge, bounds }
    }
}

/// What all sheets need to know of a board.
pub struct Facts<'a> {
    pub board: &'a Board,
    pub about: About,
    outline: Arc<Outline>,
    scene: OnceLock<Scene>,
    heights: OnceLock<Vec<Height>>,
}

impl std::ops::Deref for Facts<'_> {
    type Target = Outline;

    fn deref(&self) -> &Outline {
        &self.outline
    }
}

impl<'a> Facts<'a> {
    pub fn new(board: &'a Board, name: &str, date: &str) -> Facts<'a> {
        Facts::with(board, Arc::new(Outline::new(board)), name, date)
    }

    /// With an outline that is known already, so that this costs next to nothing.
    pub fn with(board: &'a Board, outline: Arc<Outline>, name: &str, date: &str) -> Facts<'a> {
        Facts { board, about: About::new(board, name, date), outline, scene: OnceLock::new(), heights: OnceLock::new() }
    }

    pub fn outline(&self) -> &Arc<Outline> {
        &self.outline
    }

    /// All of its copper and print.
    pub fn scene(&self) -> &Scene {
        self.scene.get_or_init(|| ecad_scene::build(self.board))
    }

    /// How tall each part is.
    pub fn heights(&self) -> &[Height] {
        self.heights.get_or_init(|| ecad_space::heights(self.board))
    }
}

/// The line along a drawing.
pub fn lines(g: &Geometry) -> Vec<Pt> {
    let (mut points, is_closed) = ecad_scene::path(g);
    if is_closed {
        points.extend(points.first().copied());
    }
    points
}

/// The lines on `Edge.Cuts`, also those inside of footprints.
fn edge(board: &Board) -> Vec<Vec<Pt>> {
    let shapes = board.shapes.iter().chain(board.footprints.iter().flat_map(|f| &f.shapes));
    shapes.filter(|s| s.layers.contains(Layer::EDGE)).map(|s| lines(&s.geometry)).collect()
}

/// From the board to the paper.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub scale: f64,
    /// Middle of the board, in nanometres.
    pub from: Vec2,
    /// Where that lies on the paper.
    pub to: P2,
    /// Seen from the back.
    pub is_back: bool,
}

impl View {
    pub fn new(bounds: Rect, scale: Scale, to: P2, is_back: bool) -> View {
        let from = (bounds.min.vec() + bounds.max.vec()).scaled(0.5);
        View { scale: scale.factor(), from, to, is_back }
    }

    pub fn at(&self, p: Vec2) -> P2 {
        let d = (p - self.from).scaled(self.scale / 1e6);
        [self.to[0] + if self.is_back { -d.x } else { d.x }, self.to[1] + d.y]
    }

    /// Which place of the board is here on the paper.
    pub fn back(&self, p: P2) -> Pt {
        let d = [p[0] - self.to[0], p[1] - self.to[1]];
        let d = Vec2::new(if self.is_back { -d[0] } else { d[0] }, d[1]);
        (self.from + d.scaled(1e6 / self.scale)).round()
    }

    pub fn all(&self, points: &[Pt]) -> Vec<P2> {
        points.iter().map(|p| self.at(p.vec())).collect()
    }
}

/// Where the board lies in the file. A box around everything if it has no edge yet.
fn bounds(board: &Board, edge: &[Vec<Pt>]) -> Rect {
    let all = Rect::of(edge.iter().flatten().copied());
    if !all.is_empty() {
        return all;
    }
    let pads = board.footprints.iter().flat_map(|f| &f.pads).map(|p| p.position);
    let ends = board.tracks.iter().flat_map(|t| [t.start, t.end]);
    let all = Rect::of(pads.chain(ends).chain(board.vias.iter().map(|v| v.position)));
    if all.is_empty() { Rect::of([Pt { x: 0, y: 0 }, Pt { x: 10_000_000, y: 10_000_000 }]) } else { all }
}

pub fn size(r: Rect) -> P2 {
    let (w, h) = r.size();
    [w as f64 / 1e6, h as f64 / 1e6]
}

/// Holes for screws and pins, with their names on the drawing, from the lower left corner.
pub struct Screw {
    pub name: String,
    pub at: Pt,
    pub diameter: i32,
}

pub fn screws(board: &Board) -> Vec<Screw> {
    let mut out = Vec::new();
    for f in &board.footprints {
        let is_mount = f.lib_id.contains("MountingHole");
        for p in &f.pads {
            let Some(d) = p.drill.filter(|d| !d.slot) else { continue };
            if p.kind == PadKind::Mechanical || (is_mount && d.size.x >= 1_500_000) {
                out.push(Screw { name: String::new(), at: p.position, diameter: d.size.x });
            }
        }
    }
    out.sort_by_key(|s| (std::cmp::Reverse(s.diameter), s.at.y, s.at.x));
    out.dedup_by_key(|s| (s.at, s.diameter));
    // A letter for each size, and a number.
    let (mut letter, mut number, mut last) = (0u8, 0, None);
    for s in &mut out {
        if last.is_some_and(|d| d != s.diameter) {
            letter = (letter + 1).min(25);
            number = 0;
        }
        (last, number) = (Some(s.diameter), number + 1);
        s.name = format!("{}{number}", char::from(b'A' + letter));
    }
    out
}

/// Where the holes for screws and pins are. `None` without any.
pub fn screw_table(facts: &Facts) -> Option<Table> {
    let (screws, bounds) = (screws(facts.board), facts.bounds);
    if screws.is_empty() {
        return None;
    }
    let row = |s: &Screw| {
        let (x, y) = (of(s.at.x) - of(bounds.min.x), of(bounds.max.y) - of(s.at.y));
        vec![s.name.clone(), mm(x), mm(y), mm(of(s.diameter))]
    };
    let more = screws.len().saturating_sub(MOST);
    let title = word!("Mounting holes and pins, from the lower left corner").to_owned();
    let title = if more > 0 { format!("{title}; {more} more are not listed") } else { title };
    let rows = screws.iter().take(MOST).map(row).collect();
    Some(Table { title, head: ["Name", "X", "Y", "Diameter"].map(String::from).to_vec(), rows })
}

pub fn draw(facts: &Facts, count: [usize; 2], change: &SheetChange) -> Sheet {
    let real = size(facts.bounds);
    let (layers, is_chosen) = facts::layers(facts.board);
    let mut tables = vec![("layers".to_owned(), layers)];
    tables.extend(facts::holes(facts.board).into_iter().enumerate().map(|(i, t)| (format!("holes {}", i + 1), t)));
    tables.extend(screw_table(facts).map(|t| ("screws".to_owned(), t)));
    let notes = Notes(facts::notes(facts.board, (!facts.edge.is_empty()).then_some(real), is_chosen));
    laid(word!("Board, seen from the front"), facts, &tables, &notes, count, change, |s, v| outline(s, facts, v))
}

/// The edge of the board with all of its holes, and the names of those for screws.
pub fn outline(s: &mut Sheet, facts: &Facts, v: &View) {
    for line in &facts.edge {
        s.canvas.line(&v.all(line), THICK);
    }
    holes(s, facts.board, v);
    for hole in &screws(facts.board) {
        let at = v.at(hole.at.vec());
        let r = of(hole.diameter) * v.scale / 2.0;
        s.canvas.text(&hole.name, [at[0] + r + 1.2, at[1] - r - 0.6], Stand::left(LETTER));
    }
}

/// How large the board is, and where its lower left corner is.
fn sizes(s: &mut Sheet, facts: &Facts, v: &View) {
    let ends = [
        ("width", word!("Width of the board"), How::Level, [[0.0, 1.0], [1.0, 1.0]]),
        ("height", word!("Height of the board"), How::Upright, [[0.0, 0.0], [0.0, 1.0]]),
    ];
    for (id, name, how, ends) in ends {
        let own = s.change.own(id);
        if own.hidden {
            s.hidden.push((id.to_owned(), name.to_owned()));
            continue;
        }
        // The outermost lines count, also where a round board has no corner.
        let (a, b) = (facts.bounds.min.vec(), facts.bounds.max.vec() - facts.bounds.min.vec());
        let ends = ends.map(|[x, y]| (a + Vec2::new(b.x * x, b.y * y)).round());
        let at = own.at.unwrap_or([AROUND * 0.6, 0.0]);
        let says = Says { words: own.words.as_deref(), tolerance: own.tolerance };
        let piece = Piece { id: id.to_owned(), name: name.to_owned(), sort: Sort::Size, is_added: false, area: Area::default(), at, way: None, view: None };
        s.put(piece, |s| size::draw(s, v, how, &Measured::Between(ends), at, &says));
    }
    let zero = v.at(Vec2::new(f64::from(facts.bounds.min.x), f64::from(facts.bounds.max.y)));
    s.canvas.circle(zero, 1.2, THIN);
    s.canvas.text("0", [zero[0] - 3.4, zero[1] + 3.2], Stand::left(LETTER));
}

/// A sheet with its tables and notes on the right and the board on the left, which `inside` draws.
pub fn laid(
    title: &str,
    facts: &Facts,
    tables: &[(String, Table)],
    notes: &Notes,
    number: [usize; 2],
    change: &SheetChange,
    inside: impl FnOnce(&mut Sheet, &View),
) -> Sheet {
    let real = size(facts.bounds);
    // The smallest paper on which the board is not smaller than in life, and all else has room.
    let width = tables.iter().map(|t| t.1.size()[0]).fold(COLUMN, f64::max);
    let own = change.paper.as_deref().and_then(paper_of);
    let papers: Vec<_> = own.map_or_else(|| PAPERS.to_vec(), |p| vec![p]);
    let fit = |paper: P2, columns: usize| {
        let mut left = room(paper);
        // The first is the one on the right.
        let mut strips: Vec<Area> = (0..columns).map(|_| left.cut_right(width)).collect();
        strips.reverse();
        let [w, h] = left.size();
        let places = places(tables, notes, &strips, width)?;
        (w > 60.0 && h > 40.0).then_some((left, places))
    };
    let view = |left: Area| [left.size()[0] - 2.0 * AROUND, left.size()[1] - 2.0 * AROUND];
    let all = || papers.iter().flat_map(|p| [1, 2, 3].map(|n| (*p, n)));
    // A small board is easier to read when it is drawn larger, but that is no reason for a huge sheet.
    let on = |large: f64, count: usize| {
        all().filter(|(p, _)| papers[..count.min(papers.len())].contains(p)).find_map(|(p, n)| {
            let (left, places) = fit(p.1, n)?;
            let scale = Scale::fitting(real, view(left), 5.0);
            let is_large = scale.factor() >= 5.0 || real[0].max(real[1]) * scale.factor() >= large;
            (scale.factor() >= 1.0 && is_large).then_some((p, left, places, scale))
        })
    };
    let last = papers[papers.len() - 1];
    let good = on(110.0, 3).or_else(|| on(0.0, PAPERS.len()));
    let (paper, left, places, scale) = good
        .or_else(|| {
            // It is larger than any paper.
            let (left, places) = [3, 2, 1].iter().rev().find_map(|n| fit(last.1, *n))?;
            Some((last, left, places, Scale::fitting(real, view(left), 5.0)))
        })
        .unwrap_or_else(|| {
            // They lie over what is below them, and a person moves them, as the paper is too small for all of it.
            let mut left = room(last.1);
            let strip = left.cut_right(width.min(left.size()[0] * 0.6));
            let endless = Area { max: [strip.max[0], f64::INFINITY], ..strip };
            let places = places(tables, notes, &[endless], width).unwrap_or_default();
            (last, left, places, Scale::fitting(real, view(left), 5.0))
        });

    let scale = change.own("view").scale.unwrap_or(scale);
    let mut s = Sheet::new(paper, title, &facts.about, scale, number, change);
    let middle = left.middle();
    let at = [middle[0] + AROUND / 4.0, middle[1] - AROUND / 4.0];
    let v = View::new(facts.bounds, scale, change.own("view").at.unwrap_or(at), false);
    s.piece("view", word!("The board"), Sort::View, at, Some(v), |s, _| inside(s, &v));
    if !facts.edge.is_empty() && !change.own("view").hidden {
        sizes(&mut s, facts, &v);
    }
    for (i, at) in places.iter().enumerate() {
        match tables.get(i) {
            Some((id, t)) => {
                let t = Table { title: change.own(id).words.unwrap_or_else(|| t.title.clone()), ..t.clone() };
                s.piece(id, &t.title, Sort::Table, *at, None, |s, at| t.draw(s, at));
            }
            None => s.piece("notes", word!("Notes"), Sort::Note, *at, None, |s, at| notes.draw(s, at, width)),
        }
    }
    s
}

/// Upper left corners of the tables and then of the notes, from the top of each strip.
fn places(tables: &[(String, Table)], notes: &Notes, strips: &[Area], width: f64) -> Option<Vec<P2>> {
    let mut out = Vec::new();
    let mut strips = strips.iter();
    let mut now = *strips.next()?;
    let heights = tables.iter().map(|t| t.1.size()[1]).chain([notes.height(width)]);
    for height in heights {
        while now.size()[1] < height {
            now = *strips.next()?;
        }
        out.push(now.min);
        now.min[1] += height + GAP / 2.0;
    }
    Some(out)
}

/// Every hole in its size, with a cross on those from two millimetres on.
fn holes(s: &mut Sheet, board: &Board, v: &View) {
    for run in ecad_fab::drill_runs(board) {
        for tool in &run.tools {
            let r = of(tool.diameter) * v.scale / 2.0;
            for (a, b) in &tool.holes {
                let (p, q) = (v.at(a.vec()), v.at(b.vec()));
                if a == b {
                    s.canvas.circle(p, r, if r < 0.6 { HAIR } else { THIN });
                } else {
                    slot(&mut s.canvas, p, q, r);
                }
                if tool.diameter >= 2_000_000 {
                    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                    let l = r + 1.5;
                    s.canvas.line(&[[m[0] - l, m[1]], [m[0] + l, m[1]]], HAIR);
                    s.canvas.line(&[[m[0], m[1] - l], [m[0], m[1] + l]], HAIR);
                }
            }
        }
    }
}

fn slot(c: &mut Pen, a: P2, b: P2, r: f64) {
    let start = (b[1] - a[1]).atan2(b[0] - a[0]) + std::f64::consts::FRAC_PI_2;
    let half = |m: P2, from: f64| {
        (0..=12).map(move |i| {
            let (sin, cos) = (from + std::f64::consts::PI * f64::from(i) / 12.0).sin_cos();
            [m[0] + r * cos, m[1] + r * sin]
        })
    };
    let ring: Vec<P2> = half(a, start).chain(half(b, start + std::f64::consts::PI)).collect();
    c.ring(&ring, THIN);
}
