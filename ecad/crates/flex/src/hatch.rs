//! Crossed lines of copper where the board bends, in place of solid areas.
//!
//! That somebody wants it is in the name of the bend or of the flexible part. The areas that do it are made from
//! those that lie there: each one of the same net, one step above it, only for the piece that bends. They follow
//! when anything of that changes, and go when nobody wants them any more.

use crate::change::Step;
use crate::flex::{Area, ERROR, Flex, NOTHING, cut, less, size, strip};
use crate::limits::FROM_BEND;
use crate::names::{hatched_name, is_hatched};
use ecad_board::{Board, Edit, EditError, Hatch, Layer, LayerSet, NetId, Pour, Zone};
use ecad_edit::values::set_value;
use ecad_geom::{Angle, Nm, format_mm};
use ecad_poly::PolySet;
use ecad_sexpr::NodeId;

/// Lines of 0.25 mm with 0.85 mm between leave 40 % of the copper, and no hole is longer than 1.2 mm. The source is in
/// `docs/notes/rigid-flex.md`.
const LINE: Nm = 250_000;
const GAP: Nm = 850_000;
/// Teardrops begin here, and no other area may get so far.
const MOST_PRIORITY: u32 = 29_000;

/// An area of crossed lines that has to be there.
#[derive(Clone, Debug)]
pub(crate) struct Lines {
    /// The area that it takes the place of.
    base: NodeId,
    name: String,
    net: NetId,
    clearance: Nm,
    layers: Vec<Layer>,
    priority: u32,
    shape: PolySet,
    line: Nm,
    gap: Nm,
    angle: Angle,
}

/// Whether this is an area of copper that somebody drew.
fn is_drawn(z: &Zone) -> bool {
    z.keepout.is_none() && z.teardrop.is_none() && !is_hatched(&z.name)
}

/// Whether it is solid, so that crossed lines could take its place.
pub(crate) fn is_solid(z: &Zone) -> bool {
    is_drawn(z) && z.pour == Pour::Solid && z.net.0 != 0
}

pub(crate) fn outline(z: &Zone) -> PolySet {
    let mut rings = z.outline.iter().map(|c| PolySet::from(c.flat(f64::from(ERROR))));
    let Some(mut out) = rings.next() else { return PolySet::new() };
    rings.for_each(|hole| out.subtract(&hole));
    out
}

/// Whether solid copper lies over a shape on layers that go on there.
fn lies_over(board: &Board, area: &Area, shape: &PolySet) -> bool {
    let is_there = |z: &&Zone| is_solid(z) && z.layers.iter().any(|l| area.kept.contains(&l));
    board.zones.iter().filter(is_there).any(|z| size(&cut(&outline(z), shape)) > NOTHING)
}

impl Flex {
    /// Whether an area of copper goes over a bend, by its place in [`Flex::bends`], that crossed lines could replace.
    pub fn has_copper_over(&self, board: &Board, bend: usize) -> bool {
        let Some(b) = self.bends.get(bend) else { return false };
        b.area.is_some_and(|a| lies_over(board, &self.areas[a], &cut(&PolySet::from(b.strip()), &self.areas[a].area)))
    }

    /// The bend or flexible part that an area of crossed lines of this name is for.
    pub fn hatched_for(&self, name: &str) -> Option<NodeId> {
        let bend = self.bends.iter().find(|b| hatched_name(true, b.number) == name).map(|b| b.node);
        bend.or_else(|| self.areas.iter().find(|a| hatched_name(false, a.number) == name)?.node)
    }

    /// The same for a flexible part, by its place in [`Flex::areas`].
    pub fn has_copper_in(&self, board: &Board, area: usize) -> bool {
        self.areas.get(area).is_some_and(|a| a.node.is_some() && lies_over(board, a, &a.area))
    }
}

/// Where lines are wanted: the name for them, the shape, the direction of the bend, and in which flexible part.
fn wanted(flex: &Flex) -> Vec<(String, PolySet, f64, &Area)> {
    let mut out: Vec<(String, PolySet, f64, &Area)> = Vec::new();
    let direction = |b: &crate::Bend| {
        let way = b.line[1].vec() - b.line[0].vec();
        way.y.atan2(way.x).to_degrees()
    };
    for (i, a) in flex.areas.iter().enumerate().filter(|(_, a)| a.is_hatched && a.node.is_some()) {
        let along = flex.bends.iter().find(|b| b.area == Some(i)).map_or(0.0, direction);
        out.push((hatched_name(false, a.number), a.drawn.clone(), along, a));
    }
    for b in flex.bends.iter().filter(|b| b.way.is_hatched) {
        let Some(area) = b.area.map(|a| &flex.areas[a]) else { continue };
        let strip = PolySet::from(strip(b.line, b.width + 2 * FROM_BEND));
        // Two bends near to each other would get the same place twice.
        let shape = out.iter().fold(cut(&strip, &area.drawn), |shape, other| less(&shape, &other.1));
        out.push((hatched_name(true, b.number), shape, direction(b), area));
    }
    out
}

/// What does not go together with what is wanted.
pub(crate) fn due(board: &Board, flex: &Flex, out: &mut Vec<Step>) {
    let there: Vec<&Zone> = board.zones.iter().filter(|z| z.keepout.is_none() && is_hatched(&z.name)).collect();
    let wanted = wanted(flex);
    if there.is_empty() && wanted.is_empty() {
        return;
    }
    let mut lines = Vec::new();
    for (name, shape, along, area) in &wanted {
        let old = there.iter().find_map(|z| if let (true, Pour::Hatch(h)) = (z.name == *name, &z.pour) { Some(h) } else { None });
        for z in board.zones.iter().filter(|z| is_solid(z)) {
            let layers: Vec<Layer> = area.kept.iter().copied().filter(|l| z.layers.contains(*l)).collect();
            if layers.is_empty() {
                continue;
            }
            let mut shape = cut(&outline(z), shape);
            shape.polygons.retain(|p| size(&PolySet::from(p.clone())) > 0.1);
            shape.fracture();
            lines.extend(shape.polygons.into_iter().map(|p| Lines {
                base: z.node,
                name: name.clone(),
                net: z.net,
                clearance: z.clearance,
                layers: layers.clone(),
                priority: z.priority + 1,
                shape: PolySet::from(p),
                // Somebody may have changed them, and that stays.
                line: old.map_or(LINE, |h: &Hatch| h.line_width),
                gap: old.map_or(GAP, |h| h.gap),
                // Neither along the bend nor straight over it. Lines go in both directions, so a quarter turn is the same.
                angle: Angle((45.0 - along).rem_euclid(90.0)),
            }));
        }
    }
    make_room(board, &mut lines, out);
    let is_it = |z: &Zone, l: &Lines| {
        let layers: LayerSet = l.layers.iter().copied().collect();
        (z.net, z.priority, z.clearance, z.layers) == (l.net, l.priority, l.clearance, layers)
            && z.name == l.name
            && matches!(&z.pour, Pour::Hatch(h) if (h.angle.0 - l.angle.0 + 45.0).rem_euclid(90.0) - 45.0 < 0.5 && (h.angle.0 - l.angle.0 + 45.0).rem_euclid(90.0) > 44.5)
            && is_same(&outline(z), &l.shape)
    };
    for z in there {
        match lines.iter().position(|l| is_it(z, l)) {
            Some(i) => drop(lines.swap_remove(i)),
            None => out.push(Step::Remove(z.node)),
        }
    }
    out.extend(lines.into_iter().map(|l| Step::Hatch(Box::new(l))));
}

fn is_same(a: &PolySet, b: &PolySet) -> bool {
    let mut both = a.clone();
    both.xor(b);
    size(&both) < NOTHING.max(size(a) * 1e-5)
}

/// Lifts areas that would come to lie on the same step as the lines. Who is above whom stays.
fn make_room(board: &Board, lines: &mut [Lines], out: &mut Vec<Step>) {
    let drawn: Vec<&Zone> = board.zones.iter().filter(|z| is_drawn(z)).collect();
    let mut steps: Vec<u32> = drawn.iter().map(|z| z.priority).collect();
    steps.sort_unstable();
    steps.dedup();
    let mut last: Option<(u32, u32)> = None;
    let mut lifted = Vec::new();
    for old in steps {
        let mut new = old;
        if let Some((below, to)) = last {
            new = new.max(to + 1);
            let is_in_the_way = |z: &&Zone| {
                let own = |l: &&Lines| l.priority == below + 1 && l.base != z.node && l.layers.iter().any(|on| z.layers.contains(*on));
                z.priority == old && lines.iter().filter(own).any(|l| size(&cut(&l.shape, &outline(z))) > NOTHING)
            };
            if new == to + 1 && drawn.iter().any(is_in_the_way) {
                new += 1;
            }
        }
        lifted.push((old, new.min(MOST_PRIORITY.max(old))));
        last = Some((old, new));
    }
    let to = |old: u32| lifted.iter().find(|l| l.0 == old).map_or(old, |l| l.1);
    lines.iter_mut().for_each(|l| l.priority = to(l.priority - 1) + 1);
    out.extend(drawn.iter().filter(|z| to(z.priority) != z.priority).map(|z| Step::Priority(z.node, to(z.priority))));
}

pub(crate) fn set_priority(e: &mut Edit, node: NodeId, priority: u32) -> Result<(), EditError> {
    e.change(node, |doc| set_value(doc, node, "priority", &priority.to_string()))?
}

impl Lines {
    /// A copy of the area that they take the place of, so that all else about it is the same.
    pub(crate) fn add(&self, e: &mut Edit) -> Result<Option<NodeId>, EditError> {
        let Some(&node) = e.duplicate(&[self.base])?.first() else { return Ok(None) };
        let ring = self.shape.polygons.first().map_or(&[][..], |p| &p.outline);
        let points: Vec<String> = ring.iter().map(|p| format!("(xy {} {})", format_mm(p.x), format_mm(p.y))).collect();
        let least = e.board().zones.iter().find(|z| z.node == self.base).map_or(self.line, |z| z.min_thickness.min(self.line));
        e.change(node, |doc| {
            doc.remove_where(node, |doc, n| matches!(doc.head(n), Some("filled_polygon" | "fill_segments" | "polygon")));
            let new = doc.new_from_text(&format!("(polygon (pts {}))", points.join(" ")))?;
            doc.append(node, new);
            set_value(doc, node, "name", &ecad_edit::values::quoted(&self.name))?;
            set_value(doc, node, "priority", &self.priority.to_string())?;
            set_value(doc, node, "min_thickness", &format_mm(least))?;
            let fill = match doc.find(node, "fill") {
                Some(fill) => fill,
                None => {
                    let fill = doc.new_from_text("(fill yes)")?;
                    doc.append(node, fill);
                    fill
                }
            };
            // The seam has to be where the other area ends, so its corners stay sharp.
            doc.remove_where(fill, |doc, n| {
                let head = doc.head(n).unwrap_or("");
                head.starts_with("hatch") || matches!(head, "mode" | "smoothing" | "radius")
            });
            for (name, value) in [
                ("mode", "hatch".to_owned()),
                ("hatch_thickness", format_mm(self.line)),
                ("hatch_gap", format_mm(self.gap)),
                ("hatch_orientation", ecad_edit::values::format_angle(self.angle)),
                ("hatch_border_algorithm", "hatch_thickness".to_owned()),
                ("hatch_min_hole_area", "0.3".to_owned()),
            ] {
                set_value(doc, fill, name, &value)?;
            }
            Ok::<_, EditError>(())
        })??;
        e.set_layers(node, &self.layers)?;
        Ok(Some(node))
    }
}
