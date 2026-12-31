//! Parts of a board as footprints.

use super::{Converter, quarters};
use crate::binary::board::Part;
use crate::binary::details::PadDetail;
use crate::design::{Bore, Kind, Lettering, Model, Pad, PadForm, Pattern, Place, Shape, given, nm, point, real};
use crate::pattern;
use ecad_geom::{Angle, pt};
use ecad_import::board::*;
use ecad_import::{Level, letters, map_chain, map_geometry};

/// Parts that are made in the program and are none.
const PAD: i64 = 14;
const HOLE: i64 = 15;
const VIA: i64 = 16;
const FIDUCIAL: i64 = 20;

/// Radians with four digits behind the point.
pub fn radians(v: i64) -> Angle {
    let degrees = real(v).to_degrees();
    // The last digit is some thousandths of a degree.
    let near = (degrees * 2.0).round() / 2.0;
    Angle(if (degrees - near).abs() < 0.004 { near } else { (degrees * 1000.0).round() / 1000.0 }).normalized()
}

impl Converter<'_> {
    pub fn parts(&mut self) {
        let is_unread = self.file.version >= 47 && self.details.turns.is_empty() && !self.file.parts.is_empty();
        if is_unread {
            let text = "This version of DipTrace writes the angles of parts and the round corners of pads in a way that is not known. Parts that are not turned by 90 degrees stand wrong";
            self.report.add(Level::Lost, text);
        }
        for (i, p) in self.file.parts.iter().enumerate() {
            if p.row.int(2) == VIA && self.free_via(p) {
                continue;
            }
            let f = self.part(i, p);
            self.board.footprints.push(f);
        }
    }

    fn free_via(&mut self, p: &Part) -> bool {
        let mut pads = p.pads.iter().filter(|p| p.row.int(7) > 0);
        let (Some(pad), None) = (pads.next(), pads.next()) else { return false };
        let r = &pad.row;
        if r.int(7) != r.int(8) || r.int(9) <= 0 || r.int(13) != 0 || (r.int(3), r.int(4)) != (0, 0) {
            return false;
        }
        let net = self.net(r.int(2));
        self.via(point(p.place.int(4), p.place.int(5)), nm(r.int(7)), nm(r.int(9)), (-1, -1), net);
        true
    }

    fn part(&mut self, i: usize, p: &Part) -> Footprint {
        let back = p.row.flag(18);
        let turn = self.details.turns.get(i);
        let quarter = quarters(p.row.int(5));
        let pads = self.details.pads.get(i).map(|p| &p[..]).unwrap_or_default();
        let is_odd = p.row.int(5).rem_euclid(2) == 1;
        let (w, h) = (p.place.int(15), p.place.int(16));
        let size = turn.map(|t| (t.int(0), t.int(1))).unwrap_or(if is_odd { (h, w) } else { (w, h) });
        let pattern = pattern_of(p, size, pads);
        let mut f = pattern::footprint(&pattern, back, self.inner, self.pens, &mut self.report);
        for (pad, theirs) in f.pads.iter_mut().zip(pattern.pads.iter().filter(|p| p.is_there())) {
            pad.net = theirs.net.map_or(0, |n| self.net(n as i64));
        }
        let angle = turn.map_or(quarter, |t| radians(t.int(2)));
        let kind = p.row.int(2);
        let is_part = !matches!(kind, PAD | HOLE | VIA | FIDUCIAL);
        f.key = format!("part {i}");
        f.position = point(p.place.int(4), p.place.int(5));
        f.angle = angle.normalized();
        for t in &mut f.texts {
            t.angle = (t.angle + f.angle).normalized();
        }
        if back {
            // Theirs are turned over from left to right, ours from top to bottom.
            turn_half(&mut f);
        }
        if kind == FIDUCIAL {
            let is_paste = |l: &Layer| *l == Layer::F_PASTE || *l == Layer::B_PASTE;
            f.pads.iter_mut().for_each(|p| p.layers = p.layers.iter().filter(|l| !is_paste(l)).collect());
        }
        f.not_in_bom = !is_part;
        f.not_in_positions = !is_part;
        f.board_only = !is_part;
        let hidden = |name: &str, text: &str| Field { name: name.to_owned(), text: Text::hidden(letters::plain(text.trim()), back) };
        f.fields = vec![hidden("Reference", p.place.text(24))];
        let (name, value) = (p.place.text(23).trim(), p.place.text(25).trim());
        f.fields.push(hidden("Value", if value.is_empty() { name } else { value }));
        if is_part && !name.is_empty() && !value.is_empty() && name != value {
            f.fields.push(hidden("Name", name));
        }
        for (name, text) in &pattern.fields {
            if !text.trim().is_empty() && !f.fields.iter().any(|f| f.name.eq_ignore_ascii_case(name)) {
                f.fields.push(hidden(name, text));
            }
        }
        if is_part {
            self.marks(&mut f, p, size, angle);
        }
        f
    }
}

/// The name of a field. Those of the libraries of DipTrace can be without one.
pub fn field_name(name: &str, i: usize) -> String {
    match name.trim() {
        "" => format!("Field {}", i + 1),
        name => name.to_owned(),
    }
}

/// What a part looks like before it is turned. `size` is the size of the pattern.
fn pattern_of(p: &Part, size: (i64, i64), details: &[PadDetail]) -> Pattern {
    let scaled = |v: i64, size: i64| (v as f64 * size as f64 / 10_000.0).round() as i64;
    let at = |x: i64, y: i64| point(scaled(x, size.0), scaled(y, size.1));
    // The first and the last one are none.
    let count = p.pads.len().saturating_sub(1);
    let pads = p.pads.iter().enumerate().take(count).skip(1).map(|(i, q)| {
        let r = &q.row;
        let more = details.get(i).map(|d| &d.row);
        let own_turn = quarters(i64::from(r.flag(0)));
        Pad {
            number: r.text(5).to_owned(),
            name: r.text(6).to_owned(),
            net: usize::try_from(r.int(2)).ok(),
            at: point(r.int(3), r.int(4)),
            size: point(r.int(7), r.int(8)),
            hole: point(r.int(9), if r.int(11) == 1 { r.int(10) } else { r.int(9) }),
            form: form(r.int(13)),
            corner: more.map_or(0.0, |m| real(m.int(0)) / 100.0),
            angle: more.map_or(own_turn, |m| radians(m.int(1)) + own_turn),
            offset: more.map_or(pt(0, 0), |m| point(m.int(2), m.int(3))),
            corners: q.corners.iter().map(|c| point(c.int(0), c.int(1))).collect(),
            is_smd: r.flag(12),
            mask: given(q.end.int(5)).filter(|v| *v != 0).map(nm),
            paste: given(q.end.int(6)).filter(|v| *v != 0).map(nm),
            ..Pad::default()
        }
    });
    let shapes = p.shapes.iter().filter_map(|(r, points)| {
        let own: Vec<_> = points.iter().map(|q| at(q.int(0), q.int(1))).collect();
        let fixed = [at(r.int(1), r.int(2)), at(r.int(3), r.int(4)), at(r.int(5), r.int(6))];
        pattern_shape(r.int(0), own, fixed, r)
    });
    Pattern {
        name: p.place.text(14).trim().to_owned(),
        pads: pads.collect(),
        shapes: shapes.collect(),
        bores: p.holes.iter().map(bore).collect(),
        dimensions: p.dimensions.len(),
        model: model(&p.model),
        fields: p.fields.iter().enumerate().map(|(i, f)| (field_name(f.text(0), i), f.text(1).to_owned())).collect(),
        ..Pattern::default()
    }
}

/// A hole. The larger circle only counts where it is switched on: there it keeps copper away and
/// opens the solder mask.
pub fn bore(h: &crate::binary::bytes::Row) -> Bore {
    let size = nm(h.int(4));
    let outer = if h.flag(0) { nm(h.int(3)) } else { size };
    Bore { at: point(h.int(1), h.int(2)), outer, size }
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

pub fn model(r: &crate::binary::bytes::Row) -> Option<Model> {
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
pub fn pattern_shape(kind: i64, own: Vec<ecad_geom::Pt>, fixed: [ecad_geom::Pt; 3], r: &crate::binary::bytes::Row) -> Option<Shape> {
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
        width: given(r.int(16)).filter(|w| *w > 0).map(nm),
        text: Lettering {
            text: r.text(9).to_owned(),
            font: r.text(10).to_owned(),
            is_vector: r.flag(11),
            size: r.int(12) as f64,
            scale: real(r.int(13)),
            angle: Angle::ZERO,
            inverted: false,
            mirror: None,
        },
    })
}

/// The same part with its own frame turned by half.
fn turn_half(f: &mut Footprint) {
    let half = Angle(180.0);
    let turn = |p: ecad_geom::Pt| pt(-p.x, -p.y);
    f.angle = (f.angle + half).normalized();
    for d in &mut f.drawings {
        d.geometry = map_geometry(&d.geometry, &turn);
    }
    for p in &mut f.pads {
        p.position = turn(p.position);
        p.angle = (p.angle + half).normalized();
    }
    for t in f.fields.iter_mut().map(|f| &mut f.text).chain(&mut f.texts) {
        t.position = turn(t.position);
    }
    for z in &mut f.zones {
        z.outline.iter_mut().for_each(|c| *c = map_chain(c, &turn));
    }
}
