//! Every tool with its picture, its key and the words people know it by. A tool that is listed here works.
#[derive(Debug)]
pub struct Tool { pub id: &'static str, pub icon: &'static str, pub name: &'static str, pub key: &'static str, pub group: &'static str, pub say: &'static str, /** What other programs call it. */ pub also: &'static str }

/// Its key, also if it came without one and was given one.
impl Tool { pub fn key(&self) -> String { crate::keys::of(self.key, self.name) } }

const fn t(id: &'static str, icon: &'static str, name: &'static str, key: &'static str, group: &'static str, say: &'static str, also: &'static str) -> Tool { Tool { id, icon, name, key, group, say, also } }

pub const TOOLS: &[Tool] = &[
    t("sketch", "sketch", "Sketch", "Shift S", "Draw and build", "Draw on a flat face or a plane", ""),
    t("extrude", "extrude", "Extrude", "E", "Draw and build", "Pull a shape up, or push it in to cut", "pad, boss, cut, pocket"),
    t("revolve", "revolve", "Revolve", "", "Draw and build", "Turn a shape around a line", "lathe, groove"),
    t("sweep", "sweep", "Sweep", "W", "Draw and build", "Pull a shape along a path", "pipe, swept boss"),
    t("curve", "curve", "Curve", "Shift W", "Curves in space", "A helix, a spiral, a line through points in space, or one from a formula", "helix, coil, spring, spiral, 3D sketch, 3D curve, 3D spline, route, 3D line, polyline, piping, cable, tube route, wire, equation driven curve, equation curve, formula, function, parametric curve, involute, cycloid, sine wave, parabola"),
    t("meet", "meet", "Intersection curve", "", "Curves in space", "The curve where two sketches, faces or surfaces meet", "intersection curve, projected curve, project curve, combined curve, sketch on sketch, 3D curve from two sketches, 3D sketch, intersect, weld bead, seam, trace, section curve"),
    t("bridge", "bridge", "Bridge curve", "", "Curves in space", "A smooth curve from the end of one curve to the end of another", "bridge curve, blend curve, connect curve, connecting curve, join curves, fill gap, transition, close curve, 3D fillet, G2"),
    t("loft", "loft", "Loft", "", "Draw and build", "Blend from one shape to the next", "blend, multi-section"),
    t("text3d", "text3d", "Text", "", "Draw and build", "Raised or engraved letters on any face", "emboss, engrave, letters, words, label, wrap"),
    t("project", "project", "Project", "Shift P", "Draw and build", "Put a sketch onto a face of any form: as lines, engraved or raised", "project to surface, projected curve, split line, emboss, deboss, engrave, wrap, imprint"),
    t("rib", "rib", "Rib", "", "Draw and build", "Grow thin walls from lines until the part stops them", "web, stiffener, gusset, support, grid"),
    t("block", "block", "Box", "", "Ready shapes", "A block on a plane or a face", "block, cube, cuboid"),
    t("cylinder", "cylinder", "Cylinder", "", "Ready shapes", "A round post on a plane or a face", "rod, disc"),
    t("cone", "cone", "Cone", "", "Ready shapes", "Pointed, or cut off flat", "frustum"),
    t("ball", "ball", "Sphere", "", "Ready shapes", "A ball anywhere in space", "ball"),
    t("ring", "ring", "Torus", "", "Ready shapes", "A ring: a round tube closed to a circle", "ring, donut"),
    t("form", "form", "Form", "", "Draw and build", "Shape something soft like clay: a handle, a mouse, a helmet", "freeform, free form, sculpt, T-spline, subdivision, SubD, clay, organic, soft shape, sculpting, power surfacing, box modeling, handle, grip, ergonomic"),
    t("norm", "norm", "Standard part", "", "Ready shapes", "Screws, nuts, bearings and profiles in the sizes of the shop", "Toolbox, Content Center, McMaster-Carr, fastener, hardware, screw, bolt, nut, washer, bearing, dowel pin, heat-set insert, extrusion, profile, tube"),
    t("case", "case", "Case", "", "Ready shapes", "A case around a circuit board of KiCad, with openings for its plugs", "enclosure, housing, box, PCB, KiCad"),
    t("hole", "hole", "Hole", "H", "Holes and threads", "Click a face, or take the points of a sketch", "drill, hole wizard, counterbore, countersink, tap, tapped hole, tapping, screw hole, clearance hole, holes from sketch points, tapered hole, conical hole, taper pin, pipe thread, NPT, BSP, BSPP, BSPT, G thread, UNC, UNF, inch thread, imperial"),
    t("thread", "thread", "Thread", "T", "Holes and threads", "In a bore or on a shaft. Drawn, or cut for a 3D printer.", "screw thread, external thread, helix, screw, nut, pipe thread, NPT, BSP, BSPP, BSPT, G thread, UNC, UNF, inch thread, imperial"),
    t("round", "round", "Fillet", "F", "Edges and walls", "Rounds off edges or whole faces", "round, radius, blend, smooth, G2, curvature"),
    t("chamfer", "chamfer", "Chamfer", "Shift F", "Edges and walls", "Cut edges at an angle", "bevel"),
    t("shell", "shell", "Shell", "", "Edges and walls", "Hollow the part and leave a wall", "hollow"),
    t("draft", "draft", "Draft", "", "Edges and walls", "Tilt walls so the part leaves its mould", "taper"),
    t("plate", "sheet", "Base flange", "", "Sheet metal", "Begin with a flat sheet, or one that follows a bent line", "sheet, sheet metal, base sheet, contour flange, tab, plate, bending"),
    t("flange", "flange", "Flange", "", "Sheet metal", "Fold a new side up from an edge", "edge flange, bend, side, wall, sheet metal, reliefs, corners, miter flange"),
    t("hem", "hem", "Hem", "", "Sheet metal", "Fold an edge over, so that it is stiff and cuts nobody", "curl, rolled edge, teardrop, sheet metal, safe edge"),
    t("fold", "fold", "Bend", "", "Sheet metal", "Bend the sheet along a line drawn on it, or let it step to another level", "jog, fold, sketched bend, offset, joggle, sheet metal"),
    t("flat", "flat", "Flat pattern", "", "Sheet metal", "Unfolds the sheet: the blank for laser or shears, with its bend lines", "unfold, unbend, blank, K factor, bend table, bend allowance, bend deduction, DXF, laser, sheet metal, development"),
    t("nest", "nest", "Nest", "", "Sheet metal", "Lays all flat parts onto sheets with little waste, ready for laser, plasma or water", "nesting, sheet layout, cut from sheet, laser cutting, laser cutter, plasma, waterjet, water jet, CNC cutting, router, kerf, lead-in, bridges, tabs, cut list, DXF, SVG, SigmaNEST, Deepnest, Arrange, plywood, acrylic, offcut"),
    t("sheet", "surface", "Surface", "", "Surfaces", "A surface without thickness: a copy of faces, also at a distance, or a closed shape", "copy face, offset surface, planar surface, knit, quilt"),
    t("thicken", "thicken", "Thicken", "", "Surfaces", "Give a surface a thickness, so that it becomes solid", "thickness, offset, make solid"),
    t("sew", "sew", "Stitch", "", "Surfaces", "Sew surfaces together at their edges. What closes becomes solid.", "sew, knit, join surfaces, quilt, make solid"),
    t("extend", "extend", "Extend", "", "Surfaces", "Let a surface go on beyond its open edges, or end earlier", "enlarge surface, shorten, lengthen"),
    t("patch", "patch", "Patch", "", "Surfaces", "Close an opening with a surface, flat or curved as its edges ask for", "fill surface, filled surface, cap, close hole, dome, N-sided, G2, continuity"),
    t("blendsurface", "blendsurface", "Blend surface", "", "Surfaces", "A smooth surface from one edge to another", "bridge surface, connect surfaces, freeform, transition, fillet surface, join surfaces, blend, G2, class A, continuity"),
    t("boundary", "boundary", "Boundary surface", "", "Surfaces", "A surface through lines that cross each other like a net", "network surface, net, through curves, curve mesh, curve network, lofted surface with guides, gordon, four sided, body panel, G2"),
    t("matchedge", "matchedge", "Match edge", "", "Surfaces", "Move the edge of a surface onto another edge, so that they join smoothly", "match surface, align surface, close gap, continuity, G1, G2, repair, heal"),
    t("trim", "trimsurface", "Trim surface", "", "Surfaces", "Cut a piece off a surface with a sketch, a surface or a plane", "trim, cut surface, split surface, cookie cutter, trim to curve"),
    t("untrim", "untrim", "Untrim", "", "Surfaces", "Bring back what was cut away from a surface: holes, notches, borders", "remove trim, delete hole, close hole, restore, shrink trim, untrim surface"),
    t("ruled", "ruled", "Ruled surface", "", "Surfaces", "Straight strips along edges: flanges, parting faces, walls that lean", "strip, flange surface, parting surface, draft surface, skirt, tapered wall, ribbon"),
    t("pattern", "pattern", "Pattern", "P", "Repeat and mirror", "Repeat steps in rows or in a circle, and leave out or change single copies", "array, circular pattern, linear pattern, rectangular pattern, polar array, skip instance, instances to skip, suppress copy, vary instances, leave out"),
    t("mirror", "mirror", "Mirror", "Shift M", "Repeat and mirror", "The other half for free", "symmetry"),
    t("combine", "combine", "Combine", "", "Join, split and move", "Join, cut or keep the overlap of bodies", "boolean, union, subtract"),
    t("split", "split", "Split", "", "Join, split and move", "Cut a body in two with a plane, a sketch, a face or a surface", "slice, cut body, split with surface, split with sketch, trim body"),
    t("move", "move", "Move", "M", "Join, split and move", "Shift or turn a body, or leave a copy", "transform, rotate, translate"),
    t("pull", "moveface", "Press pull", "Q", "Change faces", "Drag a face. The step that made it changes with it.", "pull, move face, push pull, offset face"),
    t("push", "offsetface", "Offset face", "", "Change faces", "Move faces out or in. Those around them follow.", "move face, push pull, press pull, offset faces, thicken wall, enlarge hole"),
    t("erase", "deleteface", "Delete face", "", "Change faces", "Take faces away. Those around them close the gap.", "remove face, heal, defeature, fill hole, remove round, remove fillet"),
    t("swap", "replaceface", "Replace face", "", "Change faces", "A face takes the place of another one", "replace face, substitute, extend to, level"),
    t("score", "splitface", "Split face", "", "Change faces", "Divide faces with lines, a plane or a surface. The shape stays.", "split line, divide face, imprint, scribe, partition, parting line, mark area"),
    t("plane", "plane", "Plane", "", "Something to draw on", "To draw on: away from a face, tilted or through points", "datum, work plane, construction plane, reference plane, reference geometry, offset plane, angled plane, plane at angle, tangent plane, midplane, mid plane, plane through three points, 3 point plane, normal to curve, perpendicular plane"),
    t("axis", "axis", "Axis", "", "Something to draw on", "A line to turn things around, to repeat them along or to measure from", "datum axis, work axis, construction axis, reference axis, reference geometry, centerline, centreline, center line, helper line, axis through two points, axis of cylinder"),
    t("point", "point", "Point", "", "Something to draw on", "A place in space that planes, axes and other points go by", "datum point, work point, construction point, reference point, reference geometry, centre of mass, midpoint, vertex, helper point"),
    t("image", "image", "Canvas", "", "Something to draw on", "A photo or a scan to draw over, in its true size, or to trace", "base picture, attached canvas, sketch picture, reference image, underlay, backdrop, blueprint, trace, scan, photo, logo, vectorize"),
    t("measure", "measure", "Measure", "I", "Measure and look inside", "Point at one thing, then another", "distance, dimension, inspect"),
    t("make", "make", "Can it be made?", "", "Measure and look inside", "Printed, milled, bent from a sheet or moulded: what stands in the way, in colours, and what mends it", "DFM, design for manufacturing, manufacturability, undercut, undercut analysis, wall thickness, thickness analysis, draft analysis, minimum radius, accessibility, machinable, printable, mouldable"),
    t("section", "section", "Section", "X", "Measure and look inside", "Cut the view open. The part stays whole.", "section view, clip"),
    t("zebra", "zebra", "Zebra stripes", "", "Measure and look inside", "Stripes that break where faces do not join smoothly", "zebra analysis, environment map, continuity, highlight, surface check"),
    t("reflect", "reflect", "Reflection lines", "", "Measure and look inside", "Lines of light that stay on the part while it turns", "highlight lines, isophotes, light lines, class A, surface check, continuity, zebra"),
    t("bends", "bends", "Curvature", "", "Measure and look inside", "How strongly faces bend, in colours, with a scale", "curvature analysis, curvature map, colour map, gaussian, radius of curvature, minimum radius, surface check"),
    t("joins", "joins", "Edge joins", "", "Measure and look inside", "Gap, angle and jump in curvature along every edge, as numbers", "continuity check, deviation analysis, edge continuity, G0, G1, G2, tangency, surface check, gap"),
];

/// What there is to work on. The bar goes by it: a tool stands there while it has something to do, and never moves while one is in the hand.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Has { /** Something drawn: a sketch, or a curve in space. */ pub drawn: bool, pub body: bool, /** More than one body. */ pub bodies: bool, /** A surface without thickness. */ pub surface: bool, /** Sheet metal. */ pub metal: bool, /** Something thin enough to be cut out of a sheet. */ pub flat: bool }
type Group = (fn(&Has) -> bool, &'static [&'static str]);
/// The bar above the stage, in groups, each with what it waits for. What belongs to a sketch is not here but in the bar of the sketch, and
/// what is needed now and then is in "All tools", in the search and beside what is picked.
const STRIP: &[&[Group]] = &[
    &[(|_| true, &["sketch"])],
    &[(|_| true, &["extrude"]), (|h| h.drawn, &["revolve", "sweep", "loft"])],
    &[(|h| !h.body, &["form"])],
    &[(|h| h.body, &["hole", "thread"])],
    &[(|h| h.body, &["round", "chamfer", "shell", "draft"])],
    &[(|h| h.surface, &["sheet", "patch", "blendsurface", "boundary", "matchedge", "trim", "untrim", "extend", "ruled", "sew", "thicken"])],
    &[(|h| h.metal, &["plate", "flange", "hem", "fold", "flat"]), (|h| h.flat, &["nest"])],
    &[(|h| h.body, &["pattern", "mirror"])],
    &[(|h| h.bodies, &["combine"]), (|h| h.body, &["split", "move"])],
    &[(|h| h.body, &["measure", "section", "make"])],
];
/// The groups of the bar for a part that has this.
pub fn strip(h: &Has) -> Vec<Vec<&'static str>> { STRIP.iter().map(|g| g.iter().filter(|q| q.0(h)).flat_map(|q| q.1.iter().copied()).collect::<Vec<_>>()).filter(|g| !g.is_empty()).collect() }
/// In the order of the work: begin, change, repeat and join, the special kinds, look. Each name says what one wants to do.
pub const GROUPS: &[&str] = &["Draw and build", "Ready shapes", "Something to draw on", "Curves in space", "Holes and threads", "Edges and walls", "Change faces", "Repeat and mirror", "Join, split and move", "Surfaces", "Sheet metal", "Measure and look inside"];

/// What a tool waits for before it can do anything, in the words for the one who looks for it. It stays in "All tools" and in the search, and says so there.
pub fn lacks(id: &str, h: &Has) -> Option<&'static str> {
    match id {
        "flange" | "hem" | "fold" | "flat" if !h.metal => Some("Needs a sheet first"),
        "nest" if !h.body => Some("Needs something flat first"),
        "thicken" | "sew" | "extend" | "matchedge" | "trim" | "untrim" if !h.surface => Some("Needs a surface first"),
        "revolve" | "loft" if !h.drawn && !h.body => Some("Needs a sketch first"),
        "sweep" | "meet" | "bridge" | "sheet" | "blendsurface" | "boundary" if !h.drawn && !h.body => Some("Needs something drawn or solid first"),
        "project" | "rib" if !h.drawn => Some("Needs a sketch first"),
        "project" | "rib" | "hole" | "thread" | "round" | "chamfer" | "shell" | "draft" | "erase" | "swap" | "score" | "push" | "pull" | "patch" | "ruled" | "pattern" | "mirror" | "combine" | "split" | "move" | "measure" | "section" | "zebra" | "reflect" | "bends" | "joins" | "make" if !h.body => Some("Needs something solid first"),
        "combine" if !h.bodies => Some("Needs two bodies"),
        _ => None,
    }
}

pub fn tool(id: &str) -> &'static Tool { TOOLS.iter().find(|t| t.id == id).unwrap_or(&TOOLS[0]) }

/// The tools that need a sheet.
pub fn of_metal(id: &str) -> bool { matches!(id, "flange" | "hem" | "fold" | "flat") }

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn the_table_holds_together() {
        let icons = app_ui::scene::Icons::parse(include_str!("../assets/icons.txt")).unwrap();
        let mut ids = HashSet::new();
        let mut keys = HashSet::new();
        for t in TOOLS {
            assert!(ids.insert(t.id), "{} is there twice", t.id);
            assert!(t.key.is_empty() || keys.insert(t.key), "{} has two tools", t.key);
            assert!(icons.has(t.icon), "no icon {}", t.icon);
            assert!(GROUPS.contains(&t.group), "{} is in no group", t.id);
        }
        for (_, l) in STRIP.iter().copied().flatten() { for id in *l { assert!(ids.contains(id), "{id} is not a tool"); } }
    }

    #[test]
    fn the_bar_holds_what_can_be_used() {
        let all = |h: Has| strip(&h).concat();
        assert_eq!(all(Has::default()), ["sketch", "extrude", "form"]);
        assert_eq!(all(Has { drawn: true, ..Has::default() }), ["sketch", "extrude", "revolve", "sweep", "loft", "form"]);
        // a file of another program: nothing is drawn in it
        let file = Has { body: true, ..Has::default() };
        assert_eq!(all(file), ["sketch", "extrude", "hole", "thread", "round", "chamfer", "shell", "draft", "pattern", "mirror", "split", "move", "measure", "section", "make"]);
        assert!(all(Has { bodies: true, ..file }).contains(&"combine"));
        assert!(all(Has { surface: true, ..file }).contains(&"sew") && all(Has { metal: true, ..file }).contains(&"flange"));
        // these begin with a sketch or are rare: never in the bar of the part
        let most = all(Has { drawn: true, body: true, bodies: true, surface: true, metal: true, flat: true });
        for id in ["project", "curve", "rib"] { assert!(!most.contains(&id) && TOOLS.iter().any(|t| t.id == id)); }
        // every one that can stand there knows when it steps aside
        for id in &most { assert!(*id == "sketch" || crate::view::bar::ASIDE.contains(id), "{id} never steps aside"); }
    }
}
