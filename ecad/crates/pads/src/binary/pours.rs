//! Poured copper.

use ecad_say::say;
use super::drawings::shape;
use super::file::{Record, list};
use super::{Reader, length};
use crate::design::*;
use ecad_geom::Vec2;

/// What an area is, in the last byte of its record.
const BORDER: u8 = 0x32;
const POURED: u8 = 0x33;
const HOLE: u8 = 0x34;
const SPOKES: [u8; 2] = [0x35, 0x36];

/// The form of a piece.
const CIRCLE: u8 = 0x33;
const LINE: u8 = 0x34;
/// Set in the flags of every area.
const ALWAYS: u8 = 0x80;

impl Reader<'_> {
    pub fn pours(&mut self) {
        let count = self.file.count(list::POURS);
        for i in 0..count {
            let Some(r) = self.file.get(list::POURS, i) else { continue };
            let kind = match r.byte(87) {
                BORDER => PourKind::Border,
                POURED => PourKind::Poured,
                HOLE => PourKind::Hole,
                k if SPOKES.contains(&k) => PourKind::Spokes,
                other => {
                    self.skip(say!("areas of the kind {other}"));
                    continue;
                }
            };
            let origin = match kind {
                PourKind::Border => self.place(r.int(6), r.int(7)),
                _ => self.place(0, 0),
            };
            let net = self.file.of(list::NETS, r, 3).filter(|_| kind == PourKind::Border);
            let parent = self.parent(r, kind, count);
            // Only the names of borders are there once.
            let name = |i: usize| match self.file.get(list::POURS, i) {
                Some(r) if r.byte(87) == BORDER => r.text(70, 17),
                _ => format!("area {i}"),
            };
            let pour = Pour {
                name: name(i),
                kind,
                pieces: self.pour_pieces(r, origin),
                owner: Some(name(parent.unwrap_or(i))),
                net: net.map(super::net_name),
                grid: length(r.int(15).max(0)),
                priority: i32::from(r.byte(69)),
                flags: u32::from(r.byte(68) & !ALWAYS),
            };
            self.design.pours.push(pour);
        }
    }

    /// What an area lies in. The last one of a row says it.
    fn parent(&self, r: Record, kind: PourKind, count: usize) -> Option<usize> {
        let link = match kind {
            PourKind::Border => return None,
            PourKind::Poured => 4,
            PourKind::Hole => 3,
            PourKind::Spokes => 5,
        };
        let mut next = r.int(link);
        for _ in 0..count {
            let Ok(i) = usize::try_from(next) else { break };
            next = self.file.get(list::POURS, i)?.int(link);
        }
        usize::try_from(-1 - i64::from(next)).ok()
    }

    fn pour_pieces(&self, r: Record, origin: Vec2) -> Vec<Piece> {
        let mut corner = r.index(1).unwrap_or(usize::MAX);
        let mut arc = r.index(2).unwrap_or(usize::MAX);
        let mut out = Vec::new();
        for p in self.file.some(list::POUR_PIECES, r.index(0), r.index(16)) {
            let (corners, arcs) = (p.index(0).unwrap_or_default(), p.index(1).unwrap_or_default());
            let (form, layer) = (p.byte(12), i32::from(p.byte(13)));
            let mut points: Vec<Corner> = self
                .file
                .some(list::POUR_CORNERS, Some(corner), Some(corners))
                .map(|c| Corner { at: origin + super::offset(c, 0), arc: None })
                .collect();
            for a in self.file.some(list::POUR_ARCS, Some(arc), Some(arcs)) {
                if let Some(c) = a.index(2).and_then(|i| points.get_mut(i)) {
                    let sweep = super::sweep(a.int(3));
                    c.arc = Some(Arc { center: origin + super::offset(a, 0), sweep });
                }
            }
            corner = corner.saturating_add(corners);
            arc = arc.saturating_add(arcs);
            out.push(Piece {
                kind: PieceKind::Copper,
                shape: shape(points, form == CIRCLE, form != LINE),
                width: length(p.int(2)),
                style: 0,
                layer,
                limits: Limits::default(),
                pin: None,
                tag: 0,
            });
        }
        out
    }
}
