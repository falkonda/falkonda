// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
//! Fills one zone on one layer, in the same steps as KiCad's `fillCopperZone`.

use crate::known::{self, Edge};
use crate::nearby::{Necks, connect};
use crate::plot::{Extent, Plot};
use crate::site::Site;
use crate::spokes::{TIP, meet};
use crate::Slots;
use ecad_board::{Layer, Pour};
use ecad_connect::Joins;
use ecad_geom::{Nm, Rect};
use ecad_memory::{Digest, Key};
use ecad_poly::{Corners, PolySet, Ring};
use ecad_rules::{Item, Kind};
use ecad_shape::Area;

/// Zones shrink by this much less than half their smallest width, so that parts which are just
/// wide enough stay.
pub(crate) const SLACK: Nm = 1000;

/// What is needed to fill a zone again after zones next to it lost copper.
#[derive(Clone, Debug, Default)]
pub(crate) struct Draft {
    /// The copper before other zones take their share.
    pub whole: PolySet,
    /// The area of zones of the same net around it.
    pub apron: PolySet,
    /// Spokes that end in the copper of other zones, and the part of them that may be filled.
    pub missed: PolySet,
    pub missed_copper: PolySet,
    /// A hatched zone without its holes.
    pub solid: PolySet,
}

impl Draft {
    fn sets(&self) -> [&PolySet; 5] {
        let Draft { whole, apron, missed, missed_copper, solid } = self;
        [whole, apron, missed, missed_copper, solid]
    }

    pub fn points(&self) -> usize {
        self.sets().into_iter().map(known::points).sum()
    }

    pub fn add_to(&self, key: &mut Digest) {
        self.sets().into_iter().for_each(|s| known::add_set(key, s));
    }
}

/// All that the copper of a zone without a pattern is made of, and nothing else.
#[derive(Debug)]
struct Task<'a> {
    /// What the zone may fill, without the gaps around its pads.
    fill: PolySet,
    limit: PolySet,
    wide: PolySet,
    cuts: PolySet,
    spokes: Vec<Ring>,
    /// The copper of zones of other nets that are filled before, and how far to keep away from it.
    around: Vec<(&'a PolySet, Nm)>,
    /// The holes of pads with spokes.
    holes: PolySet,
    /// The outlines of zones of the same net that rank higher.
    taken: PolySet,
    min_thickness: Nm,
    min_width: Nm,
    max_error: Nm,
}

/// Makes a pattern out of the copper of a zone, which has shrunk, and gives the rings around its pads. It gets the widest area
/// and the cuts of a [`Task`], too.
type Pattern<'p> = dyn Fn(&mut PolySet, &PolySet, &PolySet) -> PolySet + 'p;

impl<'a> Site<'a> {
    pub fn pour(&self, plot: &Plot<'a>, layer: Layer, joins: &Joins, fills: &Slots) -> (PolySet, Draft) {
        let zone = plot.zone;
        let Extent { limit, wide } = self.extent(plot, layer);
        let mut fill = wide.clone();
        let reliefs = self.cut_reliefs(plot, layer, joins, &mut fill);
        let mut rings = PolySet::new();
        if let Pour::Hatch(_) = &zone.pour {
            rings = self.relief_rings(plot, layer, &reliefs.spoked, &wide, &mut fill);
        }
        let cuts = self.clearances(plot, layer, joins, &reliefs.apart, fills);
        let spokes = self.spokes(plot, layer, &reliefs.spoked);
        let mut holes = PolySet::new();
        for &item in reliefs.spoked.iter().filter(|i| matches!(i, Item::Pad(..))) {
            holes.append(self.hole_area(item, 0));
        }
        let ruled = self.check.eval(Kind::ConnectionWidth, plot.item, None, Some(layer));
        let task = Task {
            limit,
            wide,
            fill,
            cuts,
            spokes,
            around: self.zones_around(plot, layer, fills),
            holes,
            taken: self.higher_zones(plot, layer),
            min_thickness: zone.min_thickness,
            min_width: zone.min_thickness.max(ruled.map_or(0, |l| l.min())),
            max_error: self.max_error,
        };
        match &zone.pour {
            Pour::Solid => known::poured(task.key(), || task.pour(None)),
            Pour::Hatch(hatch) => task.pour(Some(&|fill, wide, cuts| {
                let mut rings = rings.clone();
                if let Some(by) = shrink(zone.min_thickness).filter(|_| !rings.is_empty()) {
                    rings.inflate(-by, Corners::ChamferAll, self.max_error);
                }
                let mut around = rings.clone();
                around.union(cuts);
                reliefs.solid.iter().for_each(|v| self.add_via(v, layer, wide, &mut around));
                self.hatch(plot, hatch, layer, fill, &around);
                rings
            })),
            Pour::Thieving(look) => task.pour(Some(&|fill, _, _| {
                self.thieve(plot, look, layer, fill);
                PolySet::new()
            })),
        }
    }

    /// The outlines of zones of the same net that rank higher. They decide what happens in there.
    fn higher_zones(&self, plot: &Plot<'a>, layer: Layer) -> PolySet {
        let mut taken = PolySet::new();
        let higher = self.plots_near(plot.bounds, layer).map(|(_, p)| p);
        let higher = higher.filter(|p| {
            p.is_same_net(plot) && p.zone.priority > plot.zone.priority && !p.is_teardrop()
        });
        higher.for_each(|p| taken.append(p.outline.clone()));
        taken
    }
}

impl Task<'_> {
    fn key(&self) -> Key {
        let Task { fill, limit, wide, cuts, spokes, around, holes, taken, min_thickness, min_width, max_error } = self;
        let mut key = Digest::new("poured");
        [*min_thickness, *min_width, *max_error].iter().for_each(|n| {
            key.word(*n as u64);
        });
        [fill, limit, wide, cuts, holes, taken].iter().for_each(|s| known::add_set(&mut key, s));
        key.word(spokes.len() as u64);
        spokes.iter().for_each(|s| known::add_ring(&mut key, s));
        key.word(around.len() as u64);
        for (copper, by) in around {
            key.word(*by as u64);
            known::add_set(&mut key, copper);
        }
        key.done()
    }

    fn pour(&self, pattern: Option<&Pattern>) -> (PolySet, Draft) {
        let Task { limit, wide, spokes, max_error, .. } = self;
        let max_error = *max_error;
        let shrink = shrink(self.min_thickness);
        let (mut fill, mut cuts) = (self.fill.clone(), self.cuts.clone());
        let mut zones = PolySet::new();
        self.around.iter().for_each(|(c, by)| zones.append(known::grown(c, *by, max_error, Edge::Slit)));
        zones.simplify();
        let mut missed = PolySet::new();
        let mut is_cut = false;
        if !spokes.is_empty() {
            let mut test = fill.clone();
            test.subtract(&cuts);
            let cut = test.clone();
            let before = fill.polygons.len();
            if !zones.is_empty() {
                test.subtract(&zones);
            }
            if let Some(by) = shrink {
                test.inflate(-by, Corners::ChamferAll, max_error);
                test.inflate(by, Corners::ChamferAll, max_error);
            }
            let test = Area::from(test);
            let meets = meet(spokes);
            let blocked = if pattern.is_none() { zones.bounds() } else { Rect::EMPTY };
            for (i, spoke) in spokes.iter().enumerate() {
                if test.contains(spoke[TIP]) || meets(i) {
                    fill.push(spoke.clone());
                } else if !zones.is_empty() && blocked.contains(spoke[TIP]) {
                    missed.push(spoke.clone());
                }
            }
            if fill.polygons.len() == before {
                (fill, is_cut) = (cut, true);
            }
        }
        if !is_cut {
            fill.subtract(&cuts);
        }
        if let Some(by) = shrink {
            fill.inflate(-by, Corners::ChamferAll, max_error);
        }
        drop_blobs(&mut fill, self.min_thickness);
        let mut solid = PolySet::new();
        let mut rings = PolySet::new();
        match pattern {
            Some(make) => {
                solid = fill.clone();
                if let Some(by) = shrink {
                    solid.inflate_joined(by, Corners::RoundAll, max_error);
                }
                solid.intersect(limit);
                solid.subtract(&cuts);
                rings = make(&mut fill, wide, &cuts);
            }
            None => {
                fill.fracture();
                let necks = Necks { holes: &mut cuts, min_width: self.min_width, max_error };
                connect(&mut fill, self.min_thickness, Some(necks));
            }
        }
        if let Some(by) = shrink {
            fill.inflate_joined(by, Corners::RoundAll, max_error);
        }
        fill.union(&rings);

        // Growing back must not add copper where none may be.
        cuts.append(self.holes.clone());
        let mut missed_copper = missed.clone();
        let mut apron = wide.clone();
        rayon::join(
            || {
                fill.intersect(limit);
                fill.subtract(&cuts);
            },
            || {
                if !missed.is_empty() {
                    missed_copper.intersect(limit);
                    missed_copper.subtract(&cuts);
                }
                apron.subtract(limit);
                apron.subtract(&cuts);
            },
        );
        let draft = Draft { whole: fill.clone(), apron: apron.clone(), missed, missed_copper, solid };
        if !zones.is_empty() {
            fill.subtract(&zones);
            apron.subtract(&zones);
            drop_thin_parts(&mut fill, &apron, self.min_thickness, max_error);
        }
        if !self.taken.is_empty() {
            fill.subtract(&self.taken);
        }
        drop_crumbs(&mut fill, max_error);
        fill.fracture();
        (fill, draft)
    }
}

/// How much a zone shrinks to lose the parts that are too thin. `None` if it does not.
pub(crate) fn shrink(min_thickness: Nm) -> Option<Nm> {
    let by = min_thickness / 2 - SLACK;
    (by > SLACK).then_some(by)
}

/// Takes away parts that became too thin where other zones cut into the copper.
pub(crate) fn drop_thin_parts(fill: &mut PolySet, apron: &PolySet, min_thickness: Nm, max_error: Nm) {
    let Some(by) = shrink(min_thickness) else { return };
    let before = fill.clone();
    if !apron.is_empty() {
        // Overlaps the copper, so that no slit is left between them.
        let mut apron = apron.clone();
        apron.inflate(SLACK, Corners::RoundAll, max_error);
        fill.union(&apron);
    }
    fill.inflate(-by, Corners::ChamferAll, max_error);
    fill.fracture();
    connect(fill, min_thickness, None);
    drop_blobs(fill, min_thickness);
    fill.inflate_joined(by, Corners::RoundAll, max_error);
    fill.intersect(&before);
}

/// Drops pieces that are no longer than they must be wide.
fn drop_blobs(fill: &mut PolySet, min_thickness: Nm) {
    fill.polygons.retain(|p| {
        let r = Rect::of(p.outline.iter().copied());
        let size = r.max - r.min;
        size.x.max(size.y) >= min_thickness
    });
}

/// Drops pieces that only come from rounding.
pub(crate) fn drop_crumbs(fill: &mut PolySet, max_error: Nm) {
    let least = max_error as f64 * max_error as f64;
    fill.polygons.retain(|p| ecad_poly::ring_area(&p.outline).abs() >= least);
}
