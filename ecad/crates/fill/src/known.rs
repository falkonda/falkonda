//! What was worked out before and does not have to be again: after a change most zones are made of the same as before.
//!
//! Everything is found by all that it is made of, so the copper is the same as without this, to the last point.

use crate::solid::Draft;
use ecad_geom::{Nm, Pt};
use ecad_memory::{Digest, Key, Recent};
use ecad_poly::{Corners, PolySet};

/// How many points are kept of each of these, of 8 bytes each. Large boards with many layers have about a million.
const POINTS: usize = 4_000_000;

static POURED: Recent<(PolySet, Draft)> = Recent::weighing(POINTS, |(fill, draft)| points(fill) + draft.points());
static AGAIN: Recent<PolySet> = Recent::weighing(POINTS, points);
static GROWN: Recent<PolySet> = Recent::weighing(POINTS, points);

/// How much room a set takes, in points.
pub(crate) fn points(set: &PolySet) -> usize {
    // Each polygon and each ring has a length and a place, too.
    set.polygons.iter().map(|p| 6 + p.outline.len() + p.holes.iter().map(|h| 3 + h.len()).sum::<usize>()).sum::<usize>() + 3
}

pub(crate) fn add_ring(key: &mut Digest, ring: &[Pt]) {
    key.word(ring.len() as u64);
    ring.iter().for_each(|p| {
        key.word(u64::from(p.x as u32) << 32 | u64::from(p.y as u32));
    });
}

pub(crate) fn add_set(key: &mut Digest, set: &PolySet) {
    key.word(set.polygons.len() as u64);
    for polygon in &set.polygons {
        key.word(polygon.holes.len() as u64);
        add_ring(key, &polygon.outline);
        polygon.holes.iter().for_each(|h| add_ring(key, h));
    }
}

/// The copper of a zone that is filled for the first time.
pub(crate) fn poured(key: Key, make: impl FnOnce() -> (PolySet, Draft)) -> (PolySet, Draft) {
    POURED.or(key, make).as_ref().clone()
}

/// The copper of a zone that is filled again.
pub(crate) fn poured_again(key: Key, make: impl FnOnce() -> PolySet) -> PolySet {
    AGAIN.or(key, make).as_ref().clone()
}

/// How a zone that is filled before another one keeps it away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Edge {
    /// With slits to its holes.
    Slit,
    Whole,
}

/// The copper of a zone and the room that others leave around it.
pub(crate) fn grown(copper: &PolySet, by: Nm, max_error: Nm, edge: Edge) -> PolySet {
    let mut key = Digest::new("grown");
    key.word(by as u64).word(max_error as u64).word(edge as u64);
    add_set(&mut key, copper);
    let grow = || {
        let mut copper = copper.clone();
        match edge {
            Edge::Slit => copper.inflate_fractured(by, Corners::RoundOutside, max_error),
            Edge::Whole => copper.inflate(by, Corners::RoundOutside, max_error),
        }
        copper
    };
    GROWN.or(key.done(), grow).as_ref().clone()
}
