//! Areas that forbid tracks or vias although the finished board has some in them. Engineers let a warning stand where a part at
//! the edge has to be connected, or paste areas that lie on other layers here. Nobody could change such a track or make it again.

use ecad_geom::{Chain, Pt};
use ecad_import::board::{Board, Keepout, Layer, LayerSet, Zone};
use ecad_poly::PolySet;
use std::collections::HashMap;

/// Tracks are looked at in this many nanometres of their length.
const EVERY: f64 = 100_000.0;
/// An area ends a bit earlier or later than a track in it, so it is only open if this much of tracks lies in it.
const LEAST: f64 = 200_000.0;
const ROUND: f64 = 2_000.0;
/// The size of the squares in which points are looked for.
const SQUARE: i32 = 1_000_000;

/// What lies on the board: places of tracks with their layer and length, and of vias.
#[derive(Default)]
struct Laid {
    tracks: HashMap<(i32, i32), Vec<(Pt, Layer, f64)>>,
    vias: HashMap<(i32, i32), Vec<Pt>>,
}

fn square(p: Pt) -> (i32, i32) {
    (p.x.div_euclid(SQUARE), p.y.div_euclid(SQUARE))
}

impl Laid {
    /// How much of tracks is in an area on some of its layers, and how many vias.
    fn inside(&self, outline: &[Chain], layers: LayerSet) -> (f64, usize) {
        let mut rings = outline.iter().map(|c| c.flat(ROUND));
        let Some(first) = rings.next().filter(|r| r.len() > 2) else { return (0.0, 0) };
        let (low, high) = first.iter().fold((first[0], first[0]), |(a, b), p| (Pt { x: a.x.min(p.x), y: a.y.min(p.y) }, Pt { x: b.x.max(p.x), y: b.y.max(p.y) }));
        let mut area = PolySet::new();
        area.push(first);
        area.polygons[0].holes = rings.collect();
        let (low, high) = (square(low), square(high));
        let (mut long, mut vias) = (0.0, 0);
        for at in (low.0..=high.0).flat_map(|x| (low.1..=high.1).map(move |y| (x, y))) {
            let tracks = self.tracks.get(&at).into_iter().flatten();
            long += tracks.filter(|t| layers.contains(t.1) && area.contains(t.0)).map(|t| t.2).sum::<f64>();
            vias += self.vias.get(&at).into_iter().flatten().filter(|p| area.contains(**p)).count();
        }
        (long, vias)
    }
}

/// Lets such areas allow what is in them, and gives how many there are.
pub fn open(board: &mut Board) -> usize {
    let mut laid = Laid::default();
    for t in &board.tracks {
        let points = match t.mid {
            Some(mid) => ecad_geom::Arc { start: t.start, mid, end: t.end }.points(ROUND),
            None => vec![t.end],
        };
        let mut from = t.start;
        for to in points {
            let long = f64::from(to.x - from.x).hypot(f64::from(to.y - from.y));
            let count = (long / EVERY).ceil().max(1.0);
            for i in 0..count as usize {
                let part = (i as f64 + 0.5) / count;
                let along = |a: i32, b: i32| a + (f64::from(b - a) * part) as i32;
                let p = Pt { x: along(from.x, to.x), y: along(from.y, to.y) };
                laid.tracks.entry(square(p)).or_default().push((p, t.layer, long / count));
            }
            from = to;
        }
    }
    board.vias.iter().for_each(|v| laid.vias.entry(square(v.position)).or_default().push(v.position));
    let mut opened = 0;
    let mut open = |z: &mut Zone, outline: &[Chain]| {
        let Some(Keepout { tracks, vias, .. }) = &mut z.keepout else { return };
        if !*tracks && !*vias {
            return;
        }
        let (long, count) = laid.inside(outline, z.layers);
        let crossed = (*tracks && long >= LEAST, *vias && count > 0);
        *tracks &= !crossed.0;
        *vias &= !crossed.1;
        opened += usize::from(crossed.0 || crossed.1);
    };
    for z in &mut board.zones {
        let outline = z.outline.clone();
        open(z, &outline);
    }
    for f in &mut board.footprints {
        let mut zones = std::mem::take(&mut f.zones);
        for z in &mut zones {
            let outline: Vec<Chain> = z.outline.iter().map(|c| ecad_import::map_chain(c, &|p| f.global(p))).collect();
            open(z, &outline);
        }
        f.zones = zones;
    }
    opened
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_import::board::{Footprint, Track};

    fn mm(x: i32, y: i32) -> Pt {
        Pt { x: x * 1_000_000, y: y * 1_000_000 }
    }

    /// From -1 to 1 mm around the origin, for copper on the front only.
    fn area() -> Zone {
        let outline = Chain::from_points(vec![mm(-1, -1), mm(1, -1), mm(1, 1), mm(-1, 1)]);
        let keepout = Keepout { tracks: true, vias: true, pads: false, copper: true, footprints: false };
        Zone { keepout: Some(keepout), ..Zone::new(vec![outline], LayerSet::of(&[Layer::F_CU])) }
    }

    fn forbids(z: &Zone) -> (bool, bool, bool) {
        z.keepout.map_or((false, false, false), |k| (k.tracks, k.vias, k.copper))
    }

    #[test]
    fn only_areas_with_tracks_open() {
        let track = |start, end, layer| Track { start, mid: None, end, width: 100_000, layer, net: 1, locked: false, mask_opening: None, group: None };
        let part = Footprint { position: mm(10, 0), zones: vec![area()], ..Footprint::default() };
        let mut board = Board { zones: vec![area()], footprints: vec![part], ..Board::default() };
        board.tracks = vec![track(mm(-5, 0), mm(5, 0), Layer::B_CU), track(mm(1, 1), mm(1, 5), Layer::F_CU)];
        assert_eq!(open(&mut board), 0);
        board.tracks.push(track(mm(5, 0), mm(10, 0), Layer::F_CU));
        assert_eq!(open(&mut board), 1);
        assert_eq!(forbids(&board.zones[0]), (true, true, true));
        assert_eq!(forbids(&board.footprints[0].zones[0]), (false, true, true));
    }
}
