//! Coils on a board: what there is room for, putting one there, and finding them again.

use crate::{Coil, Form, KEPT, Piece, Place, Stack, Transformer, draw};
use ecad_board::{Board, Edit, EditError, Footprint};
use ecad_geom::{Geometry, Nm, Pt};
use ecad_poly::{Corners, Ring, ring_area, simplify_ring};
use ecad_rules::{Settings, Size};
use ecad_sexpr::{Doc, NodeId};
use ecad_shape::closed::board_outline;
use ecad_signal::Stack as Made;

fn mm(v: Nm) -> f64 {
    f64::from(v) * 1e-6
}

fn nm(v: f64) -> Nm {
    (v * 1e6).round() as Nm
}

impl Stack {
    pub fn of(made: &Made) -> Stack {
        let mut low = 0.0;
        let mut heights = Vec::new();
        for (i, c) in made.copper.iter().enumerate() {
            if i > 0 {
                low -= 0.5 * (made.copper[i - 1].thickness + c.thickness) + made.between[i - 1].height();
            }
            heights.push(low);
        }
        heights.iter_mut().for_each(|h| *h -= low);
        let sheets = || made.between.iter().flat_map(|b| &b.sheets);
        let deep: f64 = sheets().map(|s| s.height).sum();
        // One after the other, as plates of a capacitor see them.
        let permittivity = if deep > 0.0 { deep / sheets().map(|s| s.height / s.permittivity.max(1.0)).sum::<f64>() } else { 4.3 };
        Stack { heights, thickness: made.copper.iter().map(|c| c.thickness).collect(), permittivity }
    }
}

impl Place {
    /// By the layers of a board, the rules of its usual net class, and its edge.
    pub fn of(board: &Board) -> Place {
        let settings = Settings::of(board);
        let (s, class) = (&settings.setup, &settings.net_classes.default);
        let size = |which: Size, least: Nm| class.get(which).unwrap_or(0).max(least);
        let drill = s.hole_size.max(200_000);
        let hole = [mm((drill + 2 * s.annular_width).max(s.via_diameter)), mm(drill)];
        let usual = Place::default();
        // What the rules allow at least, but nothing finer than every factory makes.
        let track = mm(s.track_width).max(usual.track);
        let gap = mm(size(Size::Clearance, s.clearance)).max(usual.gap);
        Place { stack: Stack::of(&Made::of(board)), track, gap, hole, away: mm(s.edge_clearance.max(300_000)), edge: edge(board, s.edge_clearance.max(300_000)).map(|e| e.0) }
    }
}

/// The outline of the largest piece of a board, this far inside, around its middle and with y upwards; and that middle on the board.
pub fn edge(board: &Board, away: Nm) -> Option<(Vec<[f64; 2]>, Pt)> {
    let outline = board_outline(board, 5_000);
    let mut area = outline.area;
    if !outline.is_good {
        return None;
    }
    area.inflate(-away, Corners::RoundAll, 5_000);
    let ring: &Ring = area.polygons.iter().map(|p| &p.outline).max_by(|a, b| ring_area(a).abs().total_cmp(&ring_area(b).abs()))?;
    let ring = simplify_ring(ring, 50_000);
    let span = |of: fn(&Pt) -> Nm| (ring.iter().map(of).min().unwrap_or(0), ring.iter().map(of).max().unwrap_or(0));
    let (x, y) = (span(|p| p.x), span(|p| p.y));
    let middle = Pt { x: x.0 / 2 + x.1 / 2, y: y.0 / 2 + y.1 / 2 };
    let mut points: Vec<[f64; 2]> = ring.iter().map(|p| [mm(p.x - middle.x), -mm(p.y - middle.y)]).collect();
    if crate::draw::area(&points) < 0.0 {
        points.reverse();
    }
    (points.len() >= 3).then_some((points, middle))
}

/// A winding that can be put on a board.
pub enum Wound<'a> {
    Coil(&'a Coil),
    Transformer(&'a Transformer),
}

impl Wound<'_> {
    pub fn name(&self) -> String {
        match self {
            Wound::Coil(c) => c.name(),
            Wound::Transformer(t) => t.name(),
        }
    }

    pub fn footprint(&self, about: &str) -> Option<String> {
        match self {
            Wound::Coil(c) => c.footprint(&c.name(), about),
            Wound::Transformer(t) => t.footprint(&t.name(), about),
        }
    }
}

/// Puts it there, with these nets on its pads 1, 2 and so on. An empty name leaves a pad free.
pub fn put(edit: &mut Edit, what: &Wound, about: &str, reference: &str, at: Pt, nets: &[String]) -> Result<NodeId, EditError> {
    let root = edit.board().doc.root();
    let none = |why| EditError::Unsupported(root, why);
    let text = what.footprint(about).ok_or_else(|| none("there is no room for these turns"))?;
    let doc = Doc::parse(&*text).map_err(|_| none("the coil could not be read back"))?;
    let node = edit.add_footprint(&doc, &what.name())?;
    edit.set_field(node, "Reference", reference)?;
    edit.translate(&[node], at)?;
    // What was just added is in the text, and in the lists only once the change is done.
    let doc = &edit.board().doc;
    let pads: Vec<(NodeId, String)> = doc.find_all(node, "pad").filter_map(|p| Some((p, doc.text(doc.arg(p, 0)?).into_owned()))).collect();
    for (pad, number) in pads {
        if let Some(net) = number.parse::<usize>().ok().and_then(|n| nets.get(n.wrapping_sub(1))).filter(|n| !n.is_empty()) {
            edit.set_net(pad, net)?;
        }
    }
    Ok(node)
}

/// A name that no part has yet, such as `L3`.
pub fn free_name(board: &Board, letter: &str) -> String {
    (1..).map(|i| format!("{letter}{i}")).find(|name| board.footprints.iter().all(|f| f.reference() != name)).unwrap_or_default()
}

/// The coil that a footprint was drawn as, if its copper is still what was drawn.
pub fn kept(f: &Footprint, stack: &Stack) -> Option<Coil> {
    let coil = Coil::of_words(f.field(KEPT)?, stack)?;
    let drawing = draw(&coil)?;
    let mut drawn: Vec<(f64, f64)> = drawing
        .pieces
        .iter()
        .map(|p| match p {
            Piece::Line { ends: [a, b], width, .. } => (far(*a, *b), *width),
            Piece::Arc { points: [a, _, b], width, .. } => (far(*a, *b), *width),
        })
        .collect();
    let mut there: Vec<(f64, f64)> = f
        .shapes
        .iter()
        .filter(|s| s.layers.iter().any(ecad_board::Layer::is_copper))
        .filter_map(|s| {
            let (a, b) = match &s.geometry {
                Geometry::Line(a, b) => (*a, *b),
                Geometry::Arc(arc) => (arc.start, arc.end),
                _ => return None,
            };
            Some((far([mm(a.x), mm(a.y)], [mm(b.x), mm(b.y)]), mm(s.width)))
        })
        .collect();
    let order = |a: &(f64, f64), b: &(f64, f64)| a.0.total_cmp(&b.0);
    drawn.sort_by(order);
    there.sort_by(order);
    let same = drawn.len() == there.len() && drawn.iter().zip(&there).all(|(a, b)| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 1e-3);
    (same && f.pads.len() == drawing.holes.len()).then_some(coil)
}

fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Along the edge, a coil lies where the board lies; any other one has no place of its own.
pub fn own_place(board: &Board, coil: &Coil) -> Option<Pt> {
    let Form::Sides(points) = &coil.form else { return None };
    let away = Settings::of(board).setup.edge_clearance.max(300_000);
    edge(board, away).filter(|(e, _)| e.len() == points.len() && e.iter().zip(points).all(|(a, b)| far(*a, *b) < 1e-3)).map(|e| e.1)
}

/// The middle of the board, where a new coil is put if nobody says where.
pub fn middle(board: &Board) -> Pt {
    edge(board, 0).map_or(Pt { x: nm(100.0), y: nm(100.0) }, |e| e.1)
}
