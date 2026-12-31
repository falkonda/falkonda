//! What rows of patterns mean that are the same in boards, schematics and libraries.

use crate::binary::bytes::Row;
use crate::binary::library::Alone;
use crate::binary::schematic;
use crate::design::{Bore, Kind, Lettering, Model, Pad, PadForm, Pattern, Place, Shape, given, nm, point, real};
use ecad_geom::{Angle, Pt, pt};

/// Radians with four digits behind the point.
pub fn radians(v: i64) -> Angle {
    let degrees = real(v).to_degrees();
    // The last digit is some thousandths of a degree.
    let near = (degrees * 2.0).round() / 2.0;
    Angle(if (degrees - near).abs() < 0.004 { near } else { (degrees * 1000.0).round() / 1000.0 }).normalized()
}

/// The name of a field. Those of the libraries of DipTrace can be without one.
pub fn field_name(name: &str, i: usize) -> String {
    match name.trim() {
        "" => format!("Field {}", i + 1),
        name => name.to_owned(),
    }
}

/// Holes. Those that were taken away stay in the file and are switched off. The larger circle
/// keeps copper away and opens the solder mask.
pub fn bores(rows: &[Row]) -> Vec<Bore> {
    let there = rows.iter().filter(|h| h.flag(0) && h.int(4) > 0);
    there.map(|h| Bore { at: point(h.int(1), h.int(2)), outer: nm(h.int(3)).max(nm(h.int(4))), size: nm(h.int(4)) }).collect()
}

pub fn form(n: i64) -> PadForm {
    match n {
        1 => PadForm::Obround,
        2 => PadForm::Rect,
        3 => PadForm::Polygon,
        4 => PadForm::D,
        _ => PadForm::Ellipse,
    }
}

pub fn model(r: &Row) -> Option<Model> {
    let three = |from: usize| [0, 1, 2].map(|i| r.int(from + i));
    let file = r.text(0).trim();
    (!file.is_empty()).then(|| Model {
        file: file.to_owned(),
        offset: three(1).map(|v| f64::from(nm(v)) / 1e6),
        turn: three(4).map(real),
        scale: three(7).map(real),
    })
}

/// A shape of a pattern on a board or of an older library. Shapes with a set number of points
/// have them in the row, newer ones in a list as well.
pub fn pattern_shape(kind: i64, own: Vec<Pt>, fixed: [Pt; 3], r: &Row) -> Option<Shape> {
    let (kind, count) = match kind {
        1 => (Kind::Line, 2),
        2 => (Kind::Rect, 2),
        3 => (Kind::Round, 2),
        4 => (Kind::FilledRect, 2),
        5 => (Kind::FilledRound, 2),
        6 => (Kind::Arc, 3),
        7 => (Kind::Text, 2),
        8 => (Kind::Polyline, 0),
        9 => (Kind::Polygon, 0),
        _ => return None,
    };
    let is_text = kind == Kind::Text;
    let points = if own.len() >= count.max(1) || (is_text && !own.is_empty()) || count == 0 { own } else { fixed[..count].to_vec() };
    Some(Shape {
        kind,
        place: Place::in_pattern(r.int(8)),
        points,
        width: given(r.int(17)).filter(|w| *w > 0).map(nm),
        text: Lettering {
            text: r.text(9).to_owned(),
            font: r.text(10).to_owned(),
            is_vector: r.flag(11),
            size: r.int(12) as f64,
            scale: real(r.int(13)),
            angle: quarters(r.int(15)),
            ..Lettering::default()
        },
    })
}


/// Quarter turns counter-clockwise.
pub fn quarters(n: i64) -> Angle {
    Angle(90.0 * n.rem_euclid(4) as f64)
}

/// Places in shapes of boards and older libraries are ten thousandths of the size of the pattern.
pub fn scaled(size: (i64, i64)) -> impl Fn(i64, i64) -> Pt {
    let to = |v: i64, size: i64| (v as f64 * size as f64 / 10_000.0).round() as i64;
    move |x, y| point(to(x, size.0), to(y, size.1))
}

pub fn shapes(all: &[(Row, Vec<Row>)], size: (i64, i64)) -> Vec<Shape> {
    let at = scaled(size);
    let shapes = all.iter().filter_map(|(r, points)| {
        let own: Vec<_> = points.iter().map(|q| at(q.int(0), q.int(1))).collect();
        let fixed = [at(r.int(1), r.int(2)), at(r.int(3), r.int(4)), at(r.int(5), r.int(6))];
        pattern_shape(r.int(0), own, fixed, r)
    });
    shapes.collect()
}

fn fields(rows: &[Row]) -> Vec<(String, String)> {
    rows.iter().enumerate().map(|(i, f)| (field_name(f.text(0), i), f.text(1).to_owned())).collect()
}

/// A pad of a pattern that is on no board.
fn pad(p: &crate::binary::board::Pad) -> Pad {
    let r = &p.row;
    Pad {
        number: r.text(4).to_owned(),
        name: r.text(5).to_owned(),
        at: point(r.int(2), r.int(3)),
        size: point(r.int(6), r.int(7)),
        hole: point(r.int(8), if r.int(10) == 1 { r.int(9) } else { r.int(8) }),
        form: form(r.int(12)),
        angle: quarters(i64::from(r.flag(0))),
        corners: corners(&p.corners),
        is_smd: r.flag(11),
        mask: given(p.end.int(6)).filter(|v| *v != 0).map(nm),
        paste: given(p.end.int(7)).filter(|v| *v != 0).map(nm),
        other_side: p.end.flag(1),
        covered: [p.end.flag(2), p.end.flag(3)],
        no_paste: p.end.flag(if p.end.flag(1) { 5 } else { 4 }),
        ..Pad::default()
    }
}

pub fn corners(rows: &[Row]) -> Vec<Pt> {
    rows.iter().map(|c| point(c.int(0), c.int(1))).collect()
}

/// Pads that were taken away stay in the list without a number of their own.
fn is_there(p: &crate::binary::board::Pad) -> bool {
    p.row.int(1) > 0
}

/// The pattern of a part in a schematic or in a library of parts.
pub fn pattern(p: &schematic::Pattern) -> Pattern {
    let size = (p.row.int(13), p.row.int(14));
    Pattern {
        name: p.name.text(0).trim().to_owned(),
        pads: p.pads.iter().filter(|p| is_there(p)).map(pad).collect(),
        shapes: shapes(&p.shapes, size),
        bores: bores(&p.holes),
        dimensions: p.dimensions.len(),
        model: model(&p.model),
        fields: fields(&p.fields),
        ..Pattern::default()
    }
}

/// What the openings of a pad are like where they do not go by the settings of the board.
mod opening {
    pub const COVERED: i64 = 2;
    /// Of the mask: like the paste. Of the paste: in pieces.
    pub const PIECES: i64 = 3;
}

/// A round pad to find the board by. What would be its hole is the room around it.
const FIDUCIAL: i64 = 20;

/// A pattern of a library.
pub fn alone(a: &Alone) -> Pattern {
    let p = &a.pattern;
    let mut out = pattern(p);
    let size = (p.row.int(4), p.row.int(5));
    out.shapes = shapes(&p.shapes, size);
    out.shapes.extend(a.shapes.iter().filter_map(|(r, points, end, texts)| free_shape(r, points, end, texts)));
    let there = p.pads.iter().enumerate().filter(|(_, p)| is_there(p));
    for ((i, theirs), ours) in there.zip(&mut out.pads) {
        let modes: [i64; 4] = std::array::from_fn(|i| theirs.end.int(2 + i));
        let own = usize::from(ours.other_side);
        // Older libraries only know yes and no.
        ours.covered = [0, 1].map(|i| ours.covered[i] || modes[i] == opening::COVERED);
        ours.no_paste |= modes[2 + own] == opening::COVERED;
        if theirs.row.int(12) == FIDUCIAL {
            ours.room = Some((ours.hole.x - ours.size.x) / 2).filter(|r| *r > 0);
            ours.hole = Pt::default();
            ours.no_paste = true;
        }
        let Some(more) = a.more.get(i) else { continue };
        ours.corner = real(more.form.int(0)) / 100.0;
        ours.angle = ours.angle + radians(more.form.int(1));
        ours.offset = point(more.form.int(2), more.form.int(3));
        if modes[2 + own] == opening::PIECES {
            ours.paste_parts = more.paste[own].iter().map(|r| [point(r.int(0), r.int(1)), point(r.int(2), r.int(3))]).collect();
            ours.no_paste = !ours.paste_parts.is_empty();
        }
        ours.mask_by_paste = modes[own] == opening::PIECES;
        out.shapes.extend(more.terminals.iter().filter_map(|(r, points)| terminal(ours, r, points)));
    }
    out.prefix = a.about.text(0).trim().to_owned();
    out.value = a.about.text(1).trim().to_owned();
    out.description = a.notes.text(4).trim().to_owned();
    for (name, text) in [("Manufacturer", a.notes.text(9)), ("Datasheet", a.link.text(0))] {
        if !text.trim().is_empty() && !out.fields.iter().any(|f| f.0.eq_ignore_ascii_case(name)) {
            out.fields.push((name.to_owned(), text.trim().to_owned()));
        }
    }
    out
}

/// A shape of newer libraries, which no longer goes by the size of the pattern.
fn free_shape(r: &Row, points: &[Row], end: &Row, texts: &[Row]) -> Option<Shape> {
    let own = corners(points);
    let mut out = pattern_shape(r.int(0), own, [Pt::default(); 3], &Row::default())?;
    if out.kind != Kind::Text && points.len() < 2 {
        return None;
    }
    out.place = Place::in_pattern(r.int(2));
    out.width = given(r.int(9)).filter(|w| *w > 0).map(nm);
    out.text = Lettering {
        text: texts.iter().map(|t| t.text(0)).collect::<Vec<_>>().join("\n"),
        font: r.text(3).to_owned(),
        is_vector: r.flag(4),
        size: r.int(5) as f64,
        scale: real(r.int(6)),
        angle: radians(end.int(0)),
        side: [end.int(1).signum(), end.int(2).signum()],
        ..Lettering::default()
    };
    Some(out)
}

/// The metal of the part on one of its pads, as a line around it.
pub fn terminal(p: &Pad, r: &Row, points: &[Row]) -> Option<Shape> {
    let form = form(r.int(0));
    let half = pt(nm(r.int(4)) / 2, nm(r.int(5)) / 2);
    let own = radians(r.int(3));
    let at = |q: Pt| p.at + (point(r.int(1), r.int(2)) + q.rotated(own)).rotated(p.angle);
    let is_straight = (own + p.angle).0 % 90.0 == 0.0 || (half.x == half.y && form != PadForm::Rect);
    let (kind, points) = match form {
        PadForm::Polygon => (Kind::Polyline, corners(points).into_iter().map(at).collect()),
        _ if half.x <= 0 || half.y <= 0 => return None,
        PadForm::Rect if is_straight => (Kind::Rect, vec![at(-half), at(half)]),
        PadForm::Obround | PadForm::Ellipse if is_straight => {
            let middle = at(Pt::default());
            let half = if half.x == half.y { half } else { half.rotated(own).rotated(p.angle) };
            (Kind::Round, vec![middle - half, middle + half])
        }
        PadForm::Rect => (Kind::Polyline, crate::pattern::corners(-half, half).map(at).to_vec()),
        _ => (Kind::Polyline, crate::pattern::copper_ring(form, half + half).into_iter().map(at).collect::<Vec<_>>()),
    };
    let mut points: Vec<Pt> = points;
    if kind == Kind::Polyline {
        points.push(*points.first()?);
    }
    let place = if p.other_side { Place::BackTerminals } else { Place::Terminals };
    let width = Some(LEAD);
    (kind != Kind::Polyline || points.len() > 3).then(|| Shape { kind, place, points, width, text: Lettering::default() })
}

/// The line around the metal of a part.
const LEAD: ecad_geom::Nm = 50_000;
