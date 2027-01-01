//! Areas of copper. Everything in them says how far they stay away. We cut the same copper out, so
//! that nothing changes, and keep it as a zone.

use super::flags::{self, Spokes};
use super::parts::{Part, Pin};
use super::tree::Item;
use ecad_geom::{Angle, Geometry, Nm, Rect, pt};
use ecad_import::board::{Connect, Drawing, Islands, Layer, LayerSet, Zone};
use ecad_import::outline;
use ecad_poly::{Corners, Polygon, PolySet, Ring};

const ERROR: Nm = outline::ERROR;

/// What an area keeps away from, on one layer.
struct Free {
    bounds: Rect,
    area: PolySet,
}

/// Collects them for each layer.
#[derive(Default)]
pub struct Around {
    all: Vec<(Layer, Free)>,
    gaps: Vec<Nm>,
}

impl Around {
    /// `area` is the copper of something, which the areas of its layer clear.
    pub fn add(&mut self, layer: Layer, mut area: PolySet, gap: Nm) {
        if gap <= 0 || area.is_empty() {
            return;
        }
        // A little more, as curves are cut into lines.
        area.inflate(gap + ERROR, Corners::RoundAll, ERROR);
        self.gaps.push(gap);
        self.all.push((layer, Free { bounds: area.bounds(), area }));
    }

    pub fn flat(&mut self, parts: &[Part]) {
        for f in parts.iter().flat_map(|p| &p.flats) {
            let (copper, turn, at) = f.copper();
            self.add(if f.flags.is_below { Layer::B_CU } else { Layer::F_CU }, copper.area(at, turn), f.gap);
        }
    }

    /// The least distance that something wants, for pouring it anew.
    fn gap(&self) -> Nm {
        self.gaps.iter().copied().min().unwrap_or(254_000)
    }
}

fn ring(all: &[Item]) -> Ring {
    all.iter().filter(|i| i.name.is_empty()).map(|p| pt(p.length(0), p.length(1))).collect()
}

/// The free ring around a pin, without the spokes that go over it.
fn around(p: &Pin, layer: usize, fingers: f64) -> Option<PolySet> {
    let how = p.flags.spokes_on(layer);
    if how == Some(Spokes::Solid) || p.gap <= 0 {
        return None;
    }
    let is_bare = p.is_bare();
    let mut area = if is_bare { outline::filled(&Geometry::Circle { center: p.at, radius: p.size.max(p.hole) / 2 }) } else { p.copper().area(p.at, Angle::ZERO) };
    area.inflate(p.gap + ERROR, if p.flags.is_square { Corners::ChamferAcute } else { Corners::RoundAll }, ERROR);
    if let Some(how) = how {
        let wide = (f64::from(p.gap) * 2.0 * fingers).round().max(100_000.0) as Nm;
        let far = p.size + p.gap * 2;
        let first = if how == Spokes::Straight { 0.0 } else { 45.0 };
        let mut all = PolySet::new();
        for i in 0..2 {
            let end = pt(far, 0).rotated(Angle(first + 90.0 * f64::from(i)));
            all.append(outline::stroke(&Geometry::Line(p.at - end, p.at + end), wide));
        }
        all.simplify();
        area.subtract(&all);
    }
    Some(area)
}

/// The zones of one layer. `pins` go through all of them.
pub fn read(items: &[&Item], layer: Layer, index: usize, pins: &[&Pin], around_it: &Around, fingers: f64, least: f64) -> Vec<Zone> {
    let mut out = Vec::new();
    for i in items {
        let flags = flags::of(i, 0);
        let corners = ring(&i.items);
        if corners.len() < 3 {
            continue;
        }
        let mut whole = PolySet::from(corners);
        whole.simplify();
        for h in i.all("Hole") {
            let mut hole = PolySet::from(ring(&h.items));
            hole.simplify();
            whole.subtract(&hole);
        }
        let mut copper = whole.clone();
        if flags.is_cleared {
            let bounds = whole.bounds();
            let mut free = PolySet::new();
            for f in around_it.all.iter().filter(|f| f.0 == layer && f.1.bounds.touches(&bounds)) {
                free.append(f.1.area.clone());
            }
            let reach = |p: &Pin| {
                let far = p.size.max(p.hole) + p.gap;
                Rect::of([p.at - pt(far, far), p.at + pt(far, far)])
            };
            for p in pins.iter().filter(|p| reach(p).touches(&bounds)) {
                if let Some(a) = around(p, index, fingers) {
                    free.append(a);
                }
            }
            free.simplify();
            copper.subtract(&free);
        }
        let size = |p: &Polygon| p.area();
        copper.polygons.sort_by(|a, b| size(b).total_cmp(&size(a)));
        let mut first = true;
        copper.polygons.retain(|p| std::mem::take(&mut first) || flags.is_full && size(p) >= least);
        let is_empty = copper.is_empty();
        copper.fracture();
        let mut fills = copper.polygons;
        for part in &whole.polygons {
            let gap = around_it.gap();
            // The copper goes to the part that it is in.
            let own = if whole.polygons.len() == 1 { std::mem::take(&mut fills) } else { let (a, b) = std::mem::take(&mut fills).into_iter().partition(|f| touches(part, f)); fills = b; a };
            out.push(Zone {
                name: String::new(),
                clearance: gap,
                thermal_gap: gap,
                min_thickness: 100_000,
                spoke_width: 254_000,
                connect: Connect::Thermal,
                locked: flags.is_locked,
                empty: is_empty || own.is_empty(),
                fills: own.into_iter().map(|p| (layer, p.outline)).collect(),
                islands: if flags.is_full { Islands::Keep } else { Islands::Remove },
                ..Zone::new(outline::chains(part), LayerSet::of(&[layer]))
            });
        }
    }
    out
}

fn touches(whole: &Polygon, part: &Polygon) -> bool {
    let mut both = PolySet { polygons: vec![whole.clone()] };
    both.intersect(&PolySet { polygons: vec![part.clone()] });
    !both.is_empty()
}


/// Areas on a layer that is no copper.
pub fn drawn(items: &[&Item], layer: Layer) -> Vec<Drawing> {
    let all = items.iter().map(|i| ring(&i.items)).filter(|r| r.len() > 2);
    all.map(|r| Drawing::filled(Geometry::Polygon(ecad_geom::Chain::from_points(r)), layer)).collect()
}
