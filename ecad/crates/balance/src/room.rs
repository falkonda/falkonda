//! Where dots must not go: around fast lines, antennas and coils, in the gaps between isolated circuits, and around
//! the marks for the camera of a machine.

use crate::raster::Bits;
use crate::{ERROR, Pictures};
use ecad_advice::Advisor;
use ecad_antenna::{Found, coils, find};
use ecad_board::{Board, Footprint, NetId, PadKind};
use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_intent::Bus;
use ecad_poly::{Fit, PolySet};
use ecad_roles::Kind;
use ecad_rules::{Item, Rules};
use ecad_shape::Places;
use ecad_shape::item::{Outlines, hole};
use ecad_shape::polygon::Curves;
use std::collections::BTreeMap;

/// Fast lines keep three times their own width free, and at least this.
const FAST: Nm = 500_000;
/// Around antennas and coils.
const RADIO: Nm = 10_000_000;
/// Around marks for a camera, which looks for a lonely spot.
const MARK: Nm = 2_000_000;

fn boxed(r: Rect) -> PolySet {
    vec![r.min, pt(r.max.x, r.min.y), r.max, pt(r.min.x, r.max.y)].into()
}

fn pads(f: &Footprint) -> Rect {
    Rect::of(f.pads.iter().map(|p| p.position))
}

/// What has to stay free on each layer.
pub(crate) fn away(board: &Board, pictures: &Pictures) -> Vec<Bits> {
    let places = Places::new(board);
    let rules = Rules::load(board, &places);
    let advisor = Advisor::new(board, &rules);
    let isolated = isolated(board, &advisor);
    let is_fast = |n: NetId| {
        let i = advisor.intent.net(n);
        i.ohms.is_some() || i.partner.is_some() || matches!(i.bus, Bus::Radio | Bus::Crystal)
    };

    // On all layers.
    let mut everywhere = Bits::new(pictures.field);
    let mut radio: Vec<NetId> = Vec::new();
    for f in find(&advisor, board) {
        let (net, part) = match f {
            Found::Copper(a) => (a.net, a.part),
            Found::Part { net, part } => (net, Some(part)),
            Found::Plug { .. } => continue,
        };
        match part {
            Some(p) => everywhere.draw(&boxed(pads(&board.footprints[p as usize]).grown(RADIO))),
            None => radio.push(net),
        }
    }
    radio.extend(coils(&advisor, board).into_iter().flat_map(|c| c.nets));
    for net in radio {
        let ends = board.tracks.iter().filter(|t| t.net == net).flat_map(|t| [t.start, t.end]);
        let r = Rect::of(ends);
        if !r.is_empty() {
            everywhere.draw(&boxed(r.grown(RADIO)));
        }
    }
    for (f, role) in board.footprints.iter().zip(&advisor.roles.parts) {
        if role.kind == Kind::Fiducial {
            everywhere.draw(&boxed(pads(f).grown(MARK)));
        }
    }
    let outlines = Outlines::without_rules(board, ERROR);
    for z in board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones)) {
        if z.keepout.as_ref().is_some_and(|k| k.copper) {
            // Areas on some layers only are few, and dots there help little.
            let rings: Vec<Vec<Pt>> = z.outline.iter().take(1).map(|c| c.points().to_vec()).collect();
            rings.into_iter().for_each(|r| everywhere.draw(&r.into()));
        }
    }
    // Holes without copper have no layer of their own.
    for (f, p) in board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p))) {
        if p.kind == PadKind::Mechanical {
            if let Some((line, wide)) = hole(Item::Pad(f, p)) {
                everywhere.draw(&Curves { max_error: ERROR, fit: Fit::Outside }.track(line.a, line.b, wide + 2 * FAST));
            }
        }
    }

    let count = pictures.layers.len();
    let mut out = vec![everywhere; count];
    for (i, &layer) in pictures.layers.iter().enumerate() {
        for item in outlines.on(layer) {
            let (net, wide) = match item {
                Item::Track(t) => (t.net, t.width),
                Item::Via(v) => (v.net, 0),
                Item::Pad(_, p) => (p.net, 0),
                _ => continue,
            };
            if net == NetId::NONE {
                continue;
            }
            if let Some(&gap) = isolated.get(&net) {
                let room = outlines.polygons(item, layer, gap, Fit::Outside);
                out[i].draw(&room);
            }
            if is_fast(net) {
                // The field of a line reaches the layers above and below, too.
                let room = outlines.polygons(item, layer, FAST.max(3 * wide), Fit::Outside);
                (i.saturating_sub(1)..(i + 2).min(count)).for_each(|o| out[o].draw(&room));
            }
        }
    }
    out
}

/// Nets of circuits that are isolated from the largest one, with the way that a spark would need along the board.
/// A row of dots must not make that way shorter.
fn isolated(board: &Board, advisor: &Advisor) -> BTreeMap<NetId, Nm> {
    let circuits = ecad_isolation::circuits(board, &advisor.roles);
    let first = |c: &ecad_isolation::Circuit| c.nets.first().copied();
    let mut out = BTreeMap::new();
    let largest = circuits.all.iter().filter(|c| first(c).is_some_and(|n| !circuits.is_mains(n)));
    let largest = largest.max_by_key(|c| c.nets.len()).and_then(first);
    for c in &circuits.all {
        for &net in c.nets.iter().filter(|_| first(c) != largest) {
            let others = circuits.all.iter().filter_map(first);
            if let Some(gap) = others.filter_map(|o| circuits.need(net, o)).map(|n| n.creepage).max() {
                out.insert(net, gap);
            }
        }
    }
    out
}
