//! Poured copper.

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
                    self.skip(&format!("areas of the kind {other}"));
                    continue;
                }
            };
            let origin = match kind {
                PourKind::Border => self.place(r.int(6), r.int(7)),
                _ => self.place(0, 0),
            };
            let net = self.file.of(list::NETS, r, 3).filter(|_| kind == PourKind::Border);
            let parent = self.parent(r, kind, count);
            let name = |r: Record| r.text(70, 17);
            let pour = Pour {
                name: name(r),
                kind,
                pieces: self.pour_pieces(r, origin),
                owner: parent.map_or_else(|| Some(name(r)), |p| Some(name(p))),
                net: net.map(|n| n.text(32, 48)),
                grid: 0.0,
                priority: 0,
                flags: u32::from(u16::from_le_bytes([r.byte(68), r.byte(69)])),
            };
            self.design.pours.push(pour);
        }
    }

    /// What an area lies in. The last one of a row says it.
    fn parent(&self, r: Record, kind: PourKind, count: usize) -> Option<Record<'_>> {
        let link = match kind {
            PourKind::Border => return None,
            PourKind::Poured => 4,
            PourKind::Hole | PourKind::Spokes => 5,
        };
        let mut next = r.int(link);
        for _ in 0..count {
            let Ok(i) = usize::try_from(next) else { break };
            next = self.file.get(list::POURS, i)?.int(link);
        }
        self.file.get(list::POURS, usize::try_from(-1 - i64::from(next)).ok()?)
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
            for (before, a) in self.file.some(list::POUR_ARCS, Some(arc), Some(arcs)).enumerate() {
                // Its place among corners and arcs together.
                let at = a.index(2).unwrap_or_default().checked_sub(before + 1);
                if let Some(c) = at.and_then(|i| points.get_mut(i)) {
                    let sweep = f64::from(a.int(3) >> 16) / 10.0;
                    c.arc = Some(Arc { center: origin + super::offset(a, 0), sweep });
                }
            }
            corner = corner.saturating_add(corners);
            arc = arc.saturating_add(arcs);
            let circle = form == 0x33;
            out.push(Piece {
                kind: PieceKind::Copper,
                shape: shape(points, circle, true),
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
