//! Copper areas with the copper as DipTrace has poured it.

use super::{Converter, said};
use crate::binary::board::Pour;
use crate::design::{nm, point};
use ecad_geom::{Angle, Chain, Geometry, Nm, Pt};
use ecad_import::board::*;
use ecad_import::{Level, outline};
use ecad_poly::{Corners, PolySet, ring_contains};

/// How round corners of the copper may be off.
const ERROR: Nm = 5_000;

impl Converter<'_> {
    pub fn pours(&mut self) {
        let mut levels = Vec::new();
        for p in &self.file.pours {
            let Some(zone) = self.pour(p) else { continue };
            self.board.zones.push(zone);
            levels.push(p.tail.int(8));
        }
        self.board.rank_zones();
        self.board.merge_zones();
    }

    fn pour(&mut self, p: &Pour) -> Option<Zone> {
        let edge: Vec<Pt> = p.outline.iter().map(|q| point(q.int(0), q.int(1))).collect();
        let place = format!("at {}", said(edge.first()));
        let Some(layer) = self.layer(p.row.int(7)) else {
            let text = "Copper areas on a layer that is not there";
            self.report.item(Level::Lost, text, place);
            return None;
        };
        if edge.len() < 3 {
            self.report.item(Level::Lost, "Copper areas without an outline", place);
            return None;
        }
        let pen = nm(p.row.int(3)).max(1_000);
        let copper = poured(p, pen);
        let hatch = match p.width.int(0) {
            0 => None,
            n => {
                let gap = (nm(p.width.int(2)) - pen).max(pen / 2);
                if n < 3 {
                    let text = "Copper areas of lines in one direction. Poured again they have crossed ones";
                    self.report.item(Level::Changed, text, place.clone());
                }
                Some(Hatch {
                    line_width: pen,
                    gap,
                    angle: Angle(if n == 3 { 45.0 } else { 0.0 }),
                    smoothing: 0,
                    smoothing_ratio: 0.1,
                    min_hole_ratio: 0.1,
                })
            }
        };
        let (holes, own) = (p.width.int(1), p.tail.flag(10));
        let smd = if own { p.tail.int(11) } else { holes };
        let connect = match (holes, smd) {
            (0, 0) => Connect::Solid,
            (_, 0) => Connect::HolesThermal,
            _ => Connect::Thermal,
        };
        let spoke = nm(if holes == 0 { p.tail.int(12) } else { p.width.int(3) });
        let clearance = nm(p.row.int(4)).max(0);
        Some(Zone {
            net: self.net(p.row.int(8)),
            clearance,
            // Theirs can't be thinner than the pen that draws it.
            min_thickness: pen,
            connect,
            thermal_gap: clearance.max(1_000),
            spoke_width: spoke.max(pen),
            empty: copper.is_empty(),
            fills: copper.polygons.into_iter().map(|p| (layer, p.outline)).collect(),
            hatch,
            islands: Islands::Remove,
            ..Zone::new(vec![Chain::from_points(edge)], LayerSet::of(&[layer]))
        })
    }
}

/// The copper: the way of the pen around each piece and around the holes in it, and the spokes.
fn poured(p: &Pour, pen: Nm) -> PolySet {
    let rings: Vec<Vec<Pt>> = p.regions.iter().map(|(r, _)| r.iter().map(|q| point(q.int(0), q.int(1))).collect()).collect();
    let mut copper = PolySet::new();
    let line = |r: &crate::binary::bytes::Row, width: Nm| {
        outline::stroke(&Geometry::Line(point(r.int(0), r.int(1)), point(r.int(2), r.int(3))), width)
    };
    if p.width.int(0) == 0 {
        // Rings lie in each other: copper, a hole in it, copper in the hole.
        let depth = |i: usize| {
            let Some(at) = rings[i].first() else { return 0 };
            rings.iter().enumerate().filter(|(j, r)| *j != i && r.len() > 2 && ring_contains(r, *at)).count()
        };
        let depths: Vec<usize> = (0..rings.len()).map(depth).collect();
        let deepest = depths.iter().max().map_or(0, |d| d + 1);
        for level in 0..deepest {
            let mut own = PolySet::new();
            rings.iter().zip(&depths).filter(|(r, d)| **d == level && r.len() > 2).for_each(|(r, _)| own.push(r.clone()));
            own.simplify();
            if level % 2 == 0 {
                copper.append(own);
                copper.simplify();
            } else {
                copper.subtract(&own);
            }
        }
        copper.inflate((pen / 2 - ERROR).max(0), Corners::RoundAll, ERROR);
    } else {
        p.lines.iter().for_each(|l| copper.append(line(l, pen)));
    }
    p.spokes.iter().for_each(|s| copper.append(line(s, nm(s.int(4)).max(1_000))));
    copper.simplify();
    copper.fracture();
    copper
}
