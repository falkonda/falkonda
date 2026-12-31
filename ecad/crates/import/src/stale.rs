//! Poured copper that is older than what it lies around. Programs keep it as it was when something
//! is moved afterwards, so it can run over other nets.

use crate::board::{Board, Layer, LayerSet, Net};
use ecad_geom::{Pt, Rect};
use ecad_poly::ring_contains;

/// Takes the copper out of the zones where it runs over something of another net, so that they are
/// poured anew. Gives back what these zones are, for the report.
pub fn clear(board: &mut Board) -> Vec<String> {
    let mut points: Vec<(Pt, LayerSet, Net)> = Vec::new();
    for f in &board.footprints {
        points.extend(f.pads.iter().map(|p| (f.global(p.position), p.layers, p.net)));
    }
    for t in &board.tracks {
        let own = LayerSet::of(&[t.layer]);
        points.extend([t.start, t.end].map(|p| (p, own, t.net)));
    }
    let copper: Vec<Layer> = board.copper_layers().collect();
    for v in &board.vias {
        let place = |l: Layer| copper.iter().position(|c| *c == l);
        let (Some(top), Some(bottom)) = (place(v.top), place(v.bottom)) else { continue };
        points.push((v.position, LayerSet::of(&copper[top.min(bottom)..=top.max(bottom)]), v.net));
    }
    let mut out = Vec::new();
    for z in board.zones.iter_mut().filter(|z| z.net != 0 && z.keepout.is_none() && !z.teardrop) {
        let is_old = z.fills.iter().any(|(layer, ring)| {
            let around = ring.iter().fold(Rect::EMPTY, |mut r, p| {
                r.add(*p);
                r
            });
            let runs_over = |(at, layers, net): &(Pt, LayerSet, Net)| {
                *net != z.net && layers.contains(*layer) && around.contains(*at) && ring_contains(ring, *at)
            };
            points.iter().any(runs_over)
        });
        if is_old {
            let layers: Vec<String> = copper.iter().filter(|l| z.layers.contains(**l)).map(|l| l.name()).collect();
            out.push(format!("{} on {}", board.nets[z.net], layers.join(", ")));
            z.fills.clear();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Track, Zone};
    use ecad_geom::{Chain, pt};

    #[test]
    fn copper_over_another_net_goes() {
        let ring = vec![pt(0, 0), pt(10, 0), pt(10, 10), pt(0, 10)];
        let layer = Layer::F_CU;
        let zone = Zone { net: 1, fills: vec![(layer, ring.clone())], ..Zone::new(vec![Chain::from_points(ring)], LayerSet::of(&[layer])) };
        let (start, end) = (pt(5, 5), pt(20, 5));
        let track = |net| Track { start, end, mid: None, width: 1, layer, net, locked: false, mask_opening: None, group: None };
        for (net, count) in [(1, 0), (2, 1)] {
            let mut board = Board { nets: ["", "GND", "SIG"].map(str::to_owned).to_vec(), ..Board::default() };
            board.zones.push(zone.clone());
            board.tracks.push(track(net));
            assert_eq!(clear(&mut board).len(), count);
            assert_eq!(board.zones[0].fills.is_empty(), count == 1);
        }
    }
}
