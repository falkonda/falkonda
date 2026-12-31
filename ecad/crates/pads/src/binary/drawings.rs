//! Lines, areas and texts.

use super::file::{Record, list};
use super::{Reader, angle, length, offset};
use crate::design::*;
use ecad_geom::Vec2;

/// The word of a drawing with its first text.
const TEXTS_OF: usize = 18;

/// Whom a word points to: which list, and the place in it.
pub fn target(word: i32) -> (usize, usize) {
    let word = word as u32;
    ((word >> 24) as usize, (word & 0x00ff_ffff) as usize)
}

impl Reader<'_> {
    pub fn drawings(&mut self) {
        let all = self.file.all(list::DRAWINGS);
        let count = all.len();
        let mut free = vec![true; self.file.count(list::TEXTS)];
        for r in all {
            for i in self.chain(r.int(TEXTS_OF)) {
                free[i] = false;
            }
        }
        for i in 0..count {
            let Some(r) = self.file.get(list::DRAWINGS, i) else { continue };
            let kind = match r.int(24) & 0xffff {
                0 => ItemKind::Lines,
                1 => ItemKind::Board,
                3 => ItemKind::Copper,
                8 => ItemKind::CopperHole,
                10 => ItemKind::Keepout,
                // Those of footprints are read with them, and circles around groups of parts are
                // only for the screen.
                2 | 11 => continue,
                other => {
                    self.skip(&format!("drawings of the kind {other}"));
                    continue;
                }
            };
            let origin = self.place(r.int(11), r.int(12));
            let item = Item {
                name: r.text(0, 40),
                kind,
                pieces: self.pieces(r, origin),
                texts: self.texts_of(r, origin),
                net: None,
                reuse: None,
            };
            self.design.items.push(item);
        }
        for (i, free) in free.into_iter().enumerate() {
            let Some(r) = self.file.get(list::TEXTS, i).filter(|_| free) else { continue };
            // Labels of parts and of footprints say what they show.
            if r.byte(62) & 0x0f == 0 {
                let text = self.text(r, self.place(0, 0));
                self.design.texts.push(text);
            }
        }
    }

    /// The pieces of a drawing.
    pub fn pieces(&mut self, r: Record, origin: Vec2) -> Vec<Piece> {
        let mut corner = r.index(20).unwrap_or(usize::MAX);
        let arcs = r.index(21).unwrap_or_default();
        let mut out: Vec<Piece> = Vec::new();
        for p in self.file.some(list::PIECES, r.index(19), r.index(23)) {
            let count = p.index(1).unwrap_or_default();
            let (code, layer) = (p.byte(8), i32::from(p.byte(9) as i8));
            let (kind, circle, closed) = match code {
                0 => (PieceKind::Line, false, false),
                1 => (PieceKind::Line, false, true),
                2 => (PieceKind::Line, true, true),
                3 => (PieceKind::Copper, false, false),
                4 => (PieceKind::Copper, false, true),
                5 => (PieceKind::CopperHole, false, true),
                6 => (PieceKind::CopperHole, true, true),
                7 => (PieceKind::Copper, true, true),
                8 => (PieceKind::BoardHole, false, true),
                9 => (PieceKind::BoardHole, true, true),
                10 => (PieceKind::Keepout, false, true),
                11 => (PieceKind::Keepout, true, true),
                12 | 13 => (PieceKind::Arrow, false, false),
                14 | 15 => (PieceKind::ArrowHead, false, false),
                16 | 17 => (PieceKind::Extension, false, false),
                18 => (PieceKind::Base, false, false),
                // Nothing is in it.
                _ if count == 0 => continue,
                _ => {
                    *self.design.skipped.entry(format!("lines of the kind {code}")).or_default() += 1;
                    corner = corner.saturating_add(count);
                    continue;
                }
            };
            let corners: Vec<Corner> =
                self.file.some(list::CORNERS, Some(corner), Some(count)).map(|c| self.corner(c, arcs, origin)).collect();
            corner = corner.saturating_add(count);
            let shape = shape(corners, circle, closed);
            let width = length(p.int(0));
            let mut limits = Limits::default();
            if kind == PieceKind::Keepout {
                let has = |bit: i32| p.int(3) & bit != 0;
                limits = Limits {
                    parts: has(1),
                    height: None,
                    tracks: has(2),
                    copper: has(2) || has(4),
                    vias: has(8),
                    tests: has(16),
                };
            }
            let pin = p.index(3).filter(|_| kind != PieceKind::Keepout);
            out.push(Piece { kind, shape, width, style: p.int(4), layer, limits, pin, tag: 0 });
        }
        out
    }

    fn corner(&self, c: Record, arcs: usize, origin: Vec2) -> Corner {
        // Each drawing counts its own arcs.
        let arc = c.index(2).and_then(|i| self.file.get(list::ARCS, arcs.saturating_add(i)));
        let arc = arc.map(|a| {
            let middle = |i: usize| f64::midpoint(length(a.int(i)), length(a.int(i + 2)));
            Arc {
                center: origin + Vec2::new(middle(0), middle(1)),
                sweep: super::sweep(a.int(4)),
            }
        });
        Corner { at: origin + offset(c, 0), arc: arc.filter(|a| a.sweep != 0.0) }
    }

    /// The texts that hang on one another from this one on.
    fn chain(&self, first: i32) -> Vec<usize> {
        let mut out = Vec::new();
        let mut next = usize::try_from(first).ok();
        while let Some((i, r)) = next.and_then(|i| Some((i, self.file.get(list::TEXTS, i)?))) {
            if out.len() >= self.file.count(list::TEXTS) {
                break;
            }
            out.push(i);
            let (list, at) = target(r.int(12));
            next = Some(at).filter(|_| list == list::TEXTS);
        }
        out
    }

    /// The texts of a drawing.
    pub fn texts_of(&self, drawing: Record, origin: Vec2) -> Vec<Text> {
        let all = self.chain(drawing.int(TEXTS_OF)).into_iter();
        all.filter_map(|i| self.file.get(list::TEXTS, i)).map(|t| self.text(t, origin)).collect()
    }

    /// Without the text for a label, which says only how it looks.
    pub fn text(&self, r: Record, origin: Vec2) -> Text {
        let along = |n: u8| match n {
            0 => Along::Start,
            1 => Along::Middle,
            _ => Along::End,
        };
        let just = r.byte(63);
        let long = usize::from(u16::from_le_bytes([r.byte(58), r.byte(59)]));
        let from = r.index(11).filter(|_| long > 0);
        Text {
            at: origin + offset(r, 2),
            angle: angle(r.int(4)),
            layer: i32::from(i16::from_le_bytes([r.byte(60), r.byte(61)])),
            height: length(r.int(0)),
            width: length(r.int(1)),
            mirrored: r.int(5) & 1 != 0,
            across: along(just & 15),
            up: along(just >> 4),
            font: None,
            bold: false,
            italic: false,
            text: from
                .map_or_else(String::new, |f| self.file.text(list::LETTERS, f, long))
                .trim_end()
                .to_owned(),
        }
    }

    /// The labels of a part or a footprint. Each one says which is the next.
    pub fn labels(&self, first: i32) -> Vec<Label> {
        let mut out = Vec::new();
        for r in self.chain(first).into_iter().filter_map(|i| self.file.get(list::TEXTS, i)) {
            let mut look = self.text(r, Vec2::default());
            let about = r.byte(62);
            let show = match about >> 4 {
                0 => Show::Nothing,
                2 => Show::Value,
                other => {
                    look.text = format!("SHOW{other} ");
                    Show::Value
                }
            };
            look.text = match about & 7 {
                2 => "Ref.Des.".to_owned(),
                3 => "Part Type".to_owned(),
                other => format!("{other} {}", look.text),
            };
            out.push(Label { look, show, upright: about & 8 != 0 });
        }
        out
    }
}

pub fn shape(corners: Vec<Corner>, circle: bool, closed: bool) -> Shape {
    match corners.as_slice() {
        [a, b, ..] if circle => {
            let center =
                Vec2 { x: f64::midpoint(a.at.x, b.at.x), y: f64::midpoint(a.at.y, b.at.y) };
            Shape::Circle { center, radius: (b.at - a.at).length() / 2.0 }
        }
        _ => Shape::Path { corners, closed },
    }
}
