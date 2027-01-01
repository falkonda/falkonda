//! Parts of a board as footprints.

use ecad_say::word;
use super::Converter;
use crate::binary::board::Part;
use crate::binary::details::PadDetail;
use crate::design::{Pad, Pattern, given, nm, point, real};
use crate::pattern;
use crate::rows::{self, bores, field_name, form, model, quarters, radians};
use ecad_geom::{Angle, pt};
use ecad_import::board::*;
use ecad_import::{Level, letters, map_chain, map_geometry};

/// Parts that are made in the program and are none.
const PAD: i64 = 14;
const HOLE: i64 = 15;
const VIA: i64 = 16;

/// Whether it is one of the schematic too. Holes, pads and vias that stand alone are parts there.
pub fn is_part(p: &Part) -> bool {
    !matches!(p.row.int(2), PAD | HOLE | VIA | FIDUCIAL)
}
const FIDUCIAL: i64 = 20;

impl Converter<'_> {
    pub fn parts(&mut self) {
        let is_unread = self.file.version >= 47 && self.details.turns.is_empty() && !self.file.parts.is_empty();
        if is_unread {
            let text = word!("This version of DipTrace writes the angles of parts and the round corners of pads in a way that is not known. Parts that are not turned by 90 degrees stand wrong");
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
        let is_part = is_part(p);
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

/// What a part looks like before it is turned. `size` is the size of the pattern.
fn pattern_of(p: &Part, size: (i64, i64), details: &[PadDetail]) -> Pattern {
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
            corners: rows::corners(&q.corners),
            is_smd: r.flag(12),
            mask: given(q.end.int(5)).filter(|v| *v != 0).map(nm),
            paste: given(q.end.int(6)).filter(|v| *v != 0).map(nm),
            other_side: q.end.flag(7) && !p.row.flag(18),
            covered: [q.end.flag(1), q.end.flag(2)],
            no_paste: q.end.flag(3),
            ..Pad::default()
        }
    });
    Pattern {
        name: p.place.text(14).trim().to_owned(),
        pads: pads.collect(),
        shapes: rows::shapes(&p.shapes, size),
        bores: bores(&p.holes),
        dimensions: p.dimensions.len(),
        model: model(&p.model),
        fields: p.fields.iter().enumerate().map(|(i, f)| (field_name(f.text(0), i), f.text(1).to_owned())).collect(),
        ..Pattern::default()
    }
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
