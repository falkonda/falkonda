//! Tracks that end square. A track of KiCad always ends round, so it stops half its width earlier, and a plate
//! of copper of the same net goes on from there to where it ended.

use ecad_board::{Board, Edit, EditError, Track};
use ecad_edit::values::quoted;
use ecad_geom::{Fill, Geometry, Nm, Pt, Vec2, format_mm};
use ecad_sexpr::NodeId;
use std::collections::HashSet;

/// How far corners may lie beside their place, as the file counts in whole nanometres.
const NEAR: Nm = 5;

/// The end of a track that nothing goes on from.
#[derive(Clone, Copy, Debug)]
struct End {
    track: usize,
    /// Of `start` and `end`.
    at_start: bool,
    at: Pt,
    /// From here into the track.
    way: Vec2,
}

fn near(a: Pt, b: Pt) -> bool {
    (a.x - b.x).abs() <= NEAR && (a.y - b.y).abs() <= NEAR
}

/// The ends of these tracks where no other track or via goes on. A pad that is wider than the track covers its
/// end anyway.
fn free(board: &Board, tracks: &HashSet<NodeId>) -> Vec<End> {
    let is_on = |t: &Track, p: Pt| match t.mid {
        Some(_) => near(t.start, p) || near(t.end, p),
        None => {
            let (a, b, p) = (t.start.vec(), t.end.vec(), p.vec());
            let long = (b - a).length().max(1.0);
            let along = ((p - a).dot(b - a) / long).clamp(0.0, long);
            (a + (b - a).scaled(along / long) - p).length() <= f64::from(NEAR)
        }
    };
    let is_covered = |t: &Track, p: Pt| {
        let pads = board.footprints.iter().flat_map(|f| &f.pads);
        let mut own = pads.filter(|pad| pad.net == t.net && pad.layers.contains(t.layer));
        own.any(|pad| {
            let size = pad.stack.on(t.layer).size;
            near(pad.position, p) && size.x.min(size.y) >= t.width
        })
    };
    let mut out = Vec::new();
    for (i, t) in board.tracks.iter().enumerate() {
        if t.mid.is_some() || t.start == t.end || !tracks.contains(&t.node) {
            continue;
        }
        for (at_start, at, other) in [(true, t.start, t.end), (false, t.end, t.start)] {
            let goes_on = |(k, o): (usize, &Track)| k != i && o.layer == t.layer && is_on(o, at);
            if board.tracks.iter().enumerate().any(goes_on)
                || board.vias.iter().any(|v| near(v.position, at))
                || is_covered(t, at)
            {
                continue;
            }
            let way = other.vec() - at.vec();
            out.push(End { track: i, at_start, at, way: way.scaled(1.0 / way.length()) });
        }
    }
    out
}

/// The plates at the ends of tracks, as they were made here: which track and where it would end without.
fn plates(board: &Board, tracks: &HashSet<NodeId>) -> Vec<(NodeId, End)> {
    let mut out = Vec::new();
    for e in free(board, tracks) {
        let t = &board.tracks[e.track];
        let half = f64::from(t.width) / 2.0;
        let end = (e.at.vec() - e.way.scaled(half)).round();
        let side = Vec2::new(-e.way.y, e.way.x).scaled(half);
        let corners = [(end.vec() + side).round(), (end.vec() - side).round()];
        let is_plate = |s: &&ecad_board::Shape| {
            let Geometry::Polygon(c) = &s.geometry else { return false };
            let points = c.flat(1.0);
            let has = |c: Pt| points.iter().any(|p| near(*p, c));
            s.net == t.net && s.layers.contains(t.layer) && points.len() == 4 && corners.into_iter().all(has)
        };
        if let Some(s) = board.shapes.iter().find(is_plate) {
            out.push((s.node, End { at: end, ..e }));
        }
    }
    out
}

fn set_end(e: &mut Edit, t: &Track, at_start: bool, to: Pt) -> Result<(), EditError> {
    let name = if at_start { "start" } else { "end" };
    e.change(t.node, |doc| ecad_edit::values::set_value(doc, t.node, name, &format!("{} {}", format_mm(to.x), format_mm(to.y))))
        .map(drop)
}

/// How many of these tracks' ends are square, and how many could be.
pub fn square_ends(board: &Board, tracks: &HashSet<NodeId>) -> (usize, usize) {
    let done = plates(board, tracks).len();
    (done, free(board, tracks).len())
}

/// What makes the ends of tracks square, or round again.
pub struct EndChange {
    is_square: bool,
    /// With the plate that is there, for those that get round.
    ends: Vec<(Track, String, End, Option<NodeId>)>,
}

impl EndChange {
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn apply(&self, edit: &mut Edit) -> Result<(), EditError> {
        for (t, net, e, plate) in &self.ends {
            if !self.is_square {
                set_end(edit, t, e.at_start, e.at)?;
                edit.delete(plate.as_slice())?;
                continue;
            }
            let half = f64::from(t.width) / 2.0;
            let long = (t.end.vec() - t.start.vec()).length();
            let side = Vec2::new(-e.way.y, e.way.x).scaled(half);
            let inner = e.at.vec() + e.way.scaled(f64::from(t.width).min(long));
            let at = e.at.vec();
            let corners = [at + side, at - side, inner - side, inner + side].map(Vec2::round);
            let points: Vec<String> =
                corners.iter().map(|p| format!("(xy {} {})", format_mm(p.x), format_mm(p.y))).collect();
            let plate = edit.add(&format!(
                "(gr_poly (pts {}) (stroke (width 0) (type solid)) (fill yes) (layer {}))",
                points.join(" "),
                quoted(&edit.layer_name(t.layer)),
            ))?;
            edit.set_net(plate, net)?;
            set_end(edit, t, e.at_start, (at + e.way.scaled(half)).round())?;
        }
        Ok(())
    }
}

/// What makes the free ends of these tracks square.
pub fn make_square(board: &Board, tracks: &HashSet<NodeId>) -> EndChange {
    let done: Vec<(usize, bool)> = plates(board, tracks).iter().map(|(_, e)| (e.track, e.at_start)).collect();
    let mut ends = free(board, tracks);
    ends.retain(|e| !done.contains(&(e.track, e.at_start)));
    // A track that is shorter than both of its new ends together gets none.
    ends.retain(|e| {
        let t = &board.tracks[e.track];
        (t.end.vec() - t.start.vec()).length() > f64::from(t.width) + f64::from(NEAR)
    });
    let ends = ends.into_iter().map(|e| (board, e, None)).map(with_track);
    EndChange { is_square: true, ends: ends.collect() }
}

fn with_track((board, e, plate): (&Board, End, Option<NodeId>)) -> (Track, String, End, Option<NodeId>) {
    let t = board.tracks[e.track].clone();
    let net = board.nets[t.net.0 as usize].clone();
    (t, net, e, plate)
}

/// What takes the plates away again, and lets the tracks go as far as before.
pub fn make_round(board: &Board, tracks: &HashSet<NodeId>) -> EndChange {
    let ends = plates(board, tracks).into_iter().map(|(plate, e)| with_track((board, e, Some(plate))));
    EndChange { is_square: false, ends: ends.collect() }
}

/// The outline of what a pen of some width draws along a drawing, one ring for each piece without holes in it.
pub fn around(geometry: &Geometry, fill: Fill, width: Nm, extra: Nm) -> Vec<Vec<Pt>> {
    use ecad_poly::{Fit, PolySet, circle, oval};
    const ERROR: Nm = 5_000;
    let (points, is_closed) = ecad_scene::path(geometry);
    let width = (width + 2 * extra).max(1_000);
    let mut out = PolySet::new();
    if is_closed && fill != Fill::None {
        let mut inside = PolySet::from(points.clone());
        inside.simplify();
        out.append(inside);
    }
    let last = is_closed.then(|| [points[points.len() - 1], points[0]]);
    for [a, b] in points.windows(2).map(|w| [w[0], w[1]]).chain(last) {
        out.append(if a == b { circle(a, width / 2, ERROR, Fit::Outside).into() } else { oval(a, b, width, ERROR, Fit::Outside) });
    }
    out.simplify();
    // A ring has a hole, which an outline of KiCad can't have: it gets a cut as wide as nothing.
    out.fracture();
    out.polygons.into_iter().map(|p| p.outline).collect()
}


#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::pt;

    fn board() -> Board {
        let text = r#"(kicad_pcb (version 20241229) (generator "t") (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
            (net 0 "") (net 1 "RF")
            (segment (start 10 10) (end 20 10) (width 2) (layer "F.Cu") (net 1) (uuid "a"))
            (segment (start 20 10) (end 25 15) (width 2) (layer "F.Cu") (net 1) (uuid "b"))
            (segment (start 40 10) (end 40.5 10) (width 2) (layer "F.Cu") (net 1) (uuid "c")))"#;
        Board::parse(text).unwrap()
    }

    #[test]
    fn a_track_ends_square_and_round_again() {
        let mut b = board();
        let before = b.doc.write(Default::default());
        let all: HashSet<NodeId> = b.tracks.iter().map(|t| t.node).collect();
        assert_eq!(square_ends(&b, &all), (0, 4));
        let square = make_square(&b, &all);
        assert_eq!(square.len(), 2, "the corner stays, the short one too");
        b.edit("Square", |e| square.apply(e)).unwrap();
        assert_eq!(b.tracks[0].start, pt(11_000_000, 10_000_000));
        assert_eq!(b.tracks[0].end, pt(20_000_000, 10_000_000));
        let r = b.shapes.iter().map(|s| {
            let Geometry::Polygon(c) = &s.geometry else { panic!() };
            assert_eq!(s.net, b.tracks[0].net);
            ecad_geom::Rect::of(c.flat(1.0))
        });
        let r = r.min_by_key(|r| r.min.x).unwrap();
        assert_eq!((r.min, r.max), (pt(10_000_000, 9_000_000), pt(12_000_000, 11_000_000)));
        // Twice does nothing more.
        assert!(make_square(&b, &all).is_empty());
        assert_eq!(square_ends(&b, &all).0, 2);
        let round = make_round(&b, &all);
        b.edit("Round", |e| round.apply(e)).unwrap();
        assert_eq!(b.doc.write(Default::default()), before);
    }

    #[test]
    fn the_outline_of_a_line_has_its_width_and_the_room_around() {
        let line = Geometry::Line(pt(0, 0), pt(10_000_000, 0));
        let rings = around(&line, Fill::None, 200_000, 400_000);
        let r = ecad_geom::Rect::of(rings[0].iter().copied());
        assert_eq!(rings.len(), 1);
        assert!((r.max.y - 500_000).abs() < 10_000 && (r.max.x - 10_500_000).abs() < 10_000, "{r:?}");
        // A circle that isn't filled stays open inside.
        let ring = Geometry::Circle { center: pt(0, 0), radius: 5_000_000 };
        let rings = around(&ring, Fill::None, 1_000_000, 0);
        assert!(ecad_poly::ring_area(&rings[0]).abs() < 34e12, "{}", ecad_poly::ring_area(&rings[0]));
        assert!(ecad_poly::ring_area(&around(&ring, Fill::Solid, 1_000_000, 0)[0]).abs() > 90e12);
    }
}
