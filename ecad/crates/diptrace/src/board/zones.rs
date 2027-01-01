//! Copper areas with the copper as DipTrace has poured it.

use ecad_say::word;
use super::{Converter, said};
use crate::binary::board::Pour;
use crate::design::{nm, point};
use ecad_geom::{Angle, Chain, Geometry, Nm, Pt};
use ecad_import::board::*;
use ecad_import::{Level, outline, stale};
use ecad_poly::{Corners, PolySet, edges, ring_area, ring_contains};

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
        for zone in stale::clear(&mut self.board) {
            let text = word!("Copper areas that run over other nets in the original, as something was moved after they were poured. They are poured anew here");
            self.report.item(Level::Changed, text, zone);
        }
    }

    fn pour(&mut self, p: &Pour) -> Option<Zone> {
        let edge: Vec<Pt> = p.outline.iter().map(|q| point(q.int(0), q.int(1))).collect();
        let place = format!("at {}", said(edge.first()));
        let Some(layer) = self.layer(p.row.int(7)) else {
            let text = word!("Copper areas on a layer that is not there");
            self.report.item(Level::Lost, text, place);
            return None;
        };
        if edge.len() < 3 {
            self.report.item(Level::Lost, word!("Copper areas without an outline"), place);
            return None;
        }
        let pen = nm(p.row.int(3)).max(1_000);
        let copper = poured(p, pen);
        let hatch = match p.width.int(0) {
            0 => None,
            n => {
                let gap = (nm(p.width.int(2)) - pen).max(pen / 2);
                if n < 3 {
                    let text = word!("Copper areas of lines in one direction. Poured again they have crossed ones");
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
            let step = (rings[i].len() / 15).max(1);
            let some: Vec<Pt> = rings[i].iter().copied().step_by(step).collect();
            let is_around = |r: &Vec<Pt>| 2 * some.iter().filter(|p| ring_contains(r, **p)).count() > some.len();
            let others = || rings.iter().enumerate().filter(|(j, r)| *j != i && r.len() > 2).map(|(_, r)| r);
            let around = others().filter(|r| is_around(r)).count();
            // A hole that touches another one or reaches over the edge of the copper is still none. It
            // runs the other way round than copper, but some holes run like copper.
            let is_hole = ring_area(&rings[i]) > 0.0 && around % 2 == 0;
            let touches = |r: &Vec<Pt>| rings[i].iter().any(|p| edges(r).any(|e| e.hits(*p, pen / 2)));
            around + usize::from(is_hole && (around == 0 || others().any(touches)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binary::bytes::{Row, Value};

    #[test]
    fn a_hole_may_reach_over_the_edge() {
        let ring = |points: &[(i64, i64)]| {
            let row = |p: &(i64, i64)| Row(vec![Value::Real(p.0 * 30_000), Value::Real(p.1 * 30_000)]);
            (points.iter().map(row).collect::<Vec<Row>>(), 0)
        };
        let copper = ring(&[(0, 0), (0, 20), (20, 20), (20, 0)]);
        // Its first corner is outside of the copper.
        let hole = ring(&[(-2, 5), (4, 5), (4, 10), (-2, 10)]);
        let pour = Pour { regions: vec![copper, hole], width: Row(vec![Value::Int(0)]), ..Pour::default() };
        let all = poured(&pour, 200_000);
        let has = |x: i32, y: i32| all.contains(ecad_geom::pt(x * 1_000_000, y * 1_000_000));
        assert!(has(10, 10) && has(1, 15) && !has(2, 7) && !has(-1, 7));
    }
}
