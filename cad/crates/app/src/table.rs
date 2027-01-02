//! Every tool with its picture, its key and the words people know it by. A tool that is listed here works.
use ecad_say::{Said, say};
#[derive(Debug)]
pub struct Tool { pub id: &'static str, pub icon: &'static str, pub name: Said, pub key: &'static str, pub group: Said, pub say: Said, /** What other programs call it. */ pub also: Said }

/// Its key, also if it came without one and was given one.
impl Tool { pub fn key(&self) -> String { crate::keys::of(self.key, self.name.english()) } }

const fn t(id: &'static str, icon: &'static str, name: Said, key: &'static str, group: Said, say: Said, also: Said) -> Tool { Tool { id, icon, name, key, group, say, also } }

pub const TOOLS: &[Tool] = &[
    t("sketch", "sketch", say!("Sketch"), "Shift S", say!("Draw and build"), say!("Draw on a flat face or a plane"), say!("")),
    t("extrude", "extrude", say!("Extrude"), "E", say!("Draw and build"), say!("Pull a shape up, or push it in to cut"), say!("pad, boss, cut, pocket")),
    t("revolve", "revolve", say!("Revolve"), "", say!("Draw and build"), say!("Turn a shape around a line"), say!("lathe, groove")),
    t("sweep", "sweep", say!("Sweep"), "W", say!("Draw and build"), say!("Pull a shape along a path"), say!("pipe, swept boss")),
    t("curve", "curve", say!("Curve"), "Shift W", say!("Curves in space"), say!("A helix, a spiral, a line through points in space, or one from a formula"), say!("helix, coil, spring, spiral, 3D sketch, 3D curve, 3D spline, route, 3D line, polyline, piping, cable, tube route, wire, equation driven curve, equation curve, formula, function, parametric curve, involute, cycloid, sine wave, parabola")),
    t("meet", "meet", say!("Intersection curve"), "", say!("Curves in space"), say!("The curve where two sketches, faces or surfaces meet"), say!("intersection curve, projected curve, project curve, combined curve, sketch on sketch, 3D curve from two sketches, 3D sketch, intersect, weld bead, seam, trace, section curve")),
    t("bridge", "bridge", say!("Bridge curve"), "", say!("Curves in space"), say!("A smooth curve from the end of one curve to the end of another"), say!("bridge curve, blend curve, connect curve, connecting curve, join curves, fill gap, transition, close curve, 3D fillet, G2")),
    t("loft", "loft", say!("Loft"), "", say!("Draw and build"), say!("Blend from one shape to the next"), say!("blend, multi-section")),
    t("text3d", "text3d", say!("Text"), "", say!("Draw and build"), say!("Raised or engraved letters on any face"), say!("emboss, engrave, letters, words, label, wrap")),
    t("project", "project", say!("Project"), "Shift P", say!("Draw and build"), say!("Put a sketch onto a face of any form: as lines, engraved or raised"), say!("project to surface, projected curve, split line, emboss, deboss, engrave, wrap, imprint")),
    t("rib", "rib", say!("Rib"), "", say!("Draw and build"), say!("Grow thin walls from lines until the part stops them"), say!("web, stiffener, gusset, support, grid")),
    t("block", "block", say!("Box"), "", say!("Ready shapes"), say!("A block on a plane or a face"), say!("block, cube, cuboid")),
    t("cylinder", "cylinder", say!("Cylinder"), "", say!("Ready shapes"), say!("A round post on a plane or a face"), say!("rod, disc")),
    t("cone", "cone", say!("Cone"), "", say!("Ready shapes"), say!("Pointed, or cut off flat"), say!("frustum")),
    t("ball", "ball", say!("Sphere"), "", say!("Ready shapes"), say!("A ball anywhere in space"), say!("ball")),
    t("ring", "ring", say!("Torus"), "", say!("Ready shapes"), say!("A ring: a round tube closed to a circle"), say!("ring, donut")),
    t("form", "form", say!("Form"), "", say!("Draw and build"), say!("Shape something soft like clay: a handle, a mouse, a helmet"), say!("freeform, free form, sculpt, T-spline, subdivision, SubD, clay, organic, soft shape, sculpting, power surfacing, box modeling, handle, grip, ergonomic")),
    t("norm", "norm", say!("Standard part"), "", say!("Ready shapes"), say!("Screws, nuts, bearings and profiles in the sizes of the shop"), say!("Toolbox, Content Center, McMaster-Carr, fastener, hardware, screw, bolt, nut, washer, bearing, dowel pin, heat-set insert, extrusion, profile, tube")),
    t("gear", "gear", say!("Gears"), "", say!("Ready shapes"), say!("A pair, a planetary set or a worm that holds your torque, with everything that turns"), say!("gear, cog, toothed wheel, spur, helical, planetary, epicyclic, worm, worm gear, gearbox, transmission, ring gear, sun gear, involute, module, GearTrax, design accelerator, spur gear generator, ISO 6336, AGMA, ratio, reduction")),
    t("case", "case", say!("Case"), "", say!("Ready shapes"), say!("A case around a circuit board of KiCad, with openings for its plugs"), say!("enclosure, housing, box, PCB, KiCad")),
    t("shaft", "shaft", say!("Shaft"), "", say!("Machine parts"), say!("Say what sits on it and what acts on it: how thick it has to be, with its steps and grooves"), say!("design a shaft, shaft generator, axle, spindle, bending, torsion, shaft diameter, keyway, key, shoulder, critical speed, whirling, deflection, design accelerator, machine element, DIN 743, fatigue")),
    t("bearing", "n-ball", say!("Bearing"), "", say!("Machine parts"), say!("Say load, speed and how long it has to last: the smallest one that does it"), say!("bearing life, L10, bearing calculator, rolling bearing, ball bearing, roller bearing, tapered roller, angular contact, thrust bearing, ISO 281, design accelerator, machine element")),
    t("boltjoint", "bolt", say!("Bolted joint"), "", say!("Machine parts"), say!("Say what pulls and shoves: how thick, how many, and how hard to tighten"), say!("bolt strength, bolt calculator, preload, tightening torque, torque spec, bolted connection, clamp force, flange, VDI 2230, 8.8, 10.9, design accelerator, machine element")),
    t("spring", "spring", say!("Spring"), "", say!("Machine parts"), say!("Say two forces and the way between them: to push, to pull or to twist"), say!("compression spring, extension spring, tension spring, torsion spring, coil spring, spring rate, spring calculator, spring generator, helical, EN 13906, design accelerator, machine element")),
    t("hole", "hole", say!("Hole"), "H", say!("Holes and threads"), say!("Click a face, or take the points of a sketch"), say!("drill, hole wizard, blind hole, through hole, sunk screw head, cone head, counterbore, countersink, tap, tapped hole, tapping, screw hole, clearance hole, holes from sketch points, tapered hole, conical hole, taper pin, pipe thread, NPT, BSP, BSPP, BSPT, G thread, UNC, UNF, inch thread, imperial")),
    t("thread", "thread", say!("Thread"), "T", say!("Holes and threads"), say!("In a bore or on a shaft. Drawn, or cut for a 3D printer."), say!("screw thread, external thread, helix, screw, nut, pipe thread, NPT, BSP, BSPP, BSPT, G thread, UNC, UNF, inch thread, imperial")),
    t("round", "round", say!("Fillet"), "F", say!("Edges and walls"), say!("Rounds off edges or whole faces"), say!("round, radius, blend, smooth, G2, curvature")),
    t("chamfer", "chamfer", say!("Chamfer"), "Shift F", say!("Edges and walls"), say!("Cut edges at an angle"), say!("bevel")),
    t("shell", "shell", say!("Shell"), "", say!("Edges and walls"), say!("Hollow the part and leave a wall"), say!("hollow")),
    t("draft", "draft", say!("Draft"), "", say!("Edges and walls"), say!("Tilt walls so the part leaves its mould"), say!("taper")),
    t("plate", "sheet", say!("Base flange"), "", say!("Sheet metal"), say!("Begin with a flat sheet, or one that follows a bent line"), say!("sheet, sheet metal, base sheet, contour flange, tab, plate, bending")),
    t("flange", "flange", say!("Flange"), "", say!("Sheet metal"), say!("Fold a new side up from an edge"), say!("edge flange, bend, side, wall, sheet metal, reliefs, corners, miter flange")),
    t("hem", "hem", say!("Hem"), "", say!("Sheet metal"), say!("Fold an edge over, so that it is stiff and cuts nobody"), say!("curl, drop, rolled edge, teardrop, sheet metal, safe edge")),
    t("fold", "fold", say!("Bend"), "", say!("Sheet metal"), say!("Bend the sheet along a line drawn on it, or let it step to another level"), say!("jog, fold, sketched bend, offset, joggle, sheet metal")),
    t("frame", "frame", say!("Frame"), "", say!("Frames"), say!("Profiles along lines, with corners cut to fit"), say!("weldment, weldments, structural member, structure, steel frame, tube frame, square tube, beam, extrusion, welding, table, rack, stand, chassis, space frame, skeleton, miter, mitre, trim, extend")),
    t("net", "net", say!("Lines in space"), "", say!("Frames"), say!("Draw a frame as lines between points, or begin with a ready table"), say!("3D sketch, 3D line, skeleton, wireframe, layout, polyline, truss, nodes, table")),
    t("gusset", "gusset", say!("Gusset"), "", say!("Frames"), say!("Plates that stiffen the corners of a frame"), say!("corner plate, stiffener, brace, triangle, weldment")),
    t("endcap", "endcap", say!("End cap"), "", say!("Frames"), say!("Plates that close the open ends of tubes"), say!("cover, plug, close tube, cap plate, weldment")),
    t("cutlist", "cutlist", say!("Cut list"), "", say!("Frames"), say!("Every bar and every board with its sizes, and what to buy"), say!("bill of materials, BOM, saw list, panel list, board list, drilling, hole table, length list, nesting, stock, bar list, lengths, weldment cut list")),
    t("cabinet", "cabinet", say!("Cabinet"), "", say!("Wood"), say!("A cabinet out of three sizes, with shelves, doors, drawers and every hole"), say!("furniture, cupboard, wardrobe, shelf, shelves, bookcase, kitchen, drawer unit, sideboard, carcass, carcase, plywood, chipboard, melamine, woodworking, system 32, door, hinge")),
    t("chest", "chest", say!("Box or drawer"), "", say!("Wood"), say!("A box out of three sizes: laser cut, a drawer, or with dovetails"), say!("laser cut box, finger joint box, box joint, tab and slot, enclosure, crate, case, chest, dovetail box, tray, compartments, plywood, woodworking, makercase, boxes.py")),
    t("joinery", "joinery", say!("Wood joint"), "", say!("Wood"), say!("Finds where boards meet, and drills or cuts what holds them together"), say!("joint, joinery, dowel, screw, confirmat, finger joint, box joint, dovetail, dado, rabbet, groove, housing, tongue, tenon, mortise, tab and slot, woodworking")),
    t("edgeband", "edgeband", say!("Edge band"), "", say!("Wood"), say!("A band on edges of boards. The cut list takes it off the size"), say!("edging, edge banding, ABS edge, veneer, lipping, chipboard, melamine, woodworking")),
    t("stamp", "louver", say!("Forming tool"), "", say!("Sheet metal"), say!("Press a louver, a bridge, an emboss, a bead, a dimple or a collar into the sheet"), say!("louver, louvre, vent, air slots, bridge lance, lance, emboss, deboss, bead, rib, swage, stiffening rib, dimple, countersink, extruded hole, burring, plunging, flow drill, collar, stamp, stamping, punch, form, pressed, half shear, sheet metal")),
    t("tosheet", "tosheet", say!("Convert to sheet"), "", say!("Sheet metal"), say!("A solid block becomes a sheet: choose what is bent and what is torn open"), say!("convert to sheet metal, convert solid, block to sheet, rip, rips, tear open, insert bends, sheet metal conversion, unfold solid, box, enclosure, recognize sheet metal, import, shell")),
    t("loftedbend", "loftedbend", say!("Lofted bend"), "", say!("Sheet metal"), say!("A sheet from one open line to another one, as from a square duct to a round one"), say!("lofted flange, transition, square to round, duct, funnel, hopper, chute, cone, air duct, HVAC, sheet metal")),
    t("flat", "flat", say!("Flat pattern"), "", say!("Sheet metal"), say!("Unfolds the sheet: the blank for laser or shears, with its bend lines"), say!("unfold, unbend, blank, K factor, bend table, bend order, bend sequence, press brake, punch and die, gooseneck, bend allowance, bend deduction, DXF, laser, sheet metal, development")),
    t("nest", "nest", say!("Nest"), "", say!("Sheet metal"), say!("Lays all flat parts onto sheets with little waste, ready for laser, plasma or water"), say!("nesting, sheet layout, cut from sheet, laser cutting, laser cutter, plasma, waterjet, water jet, CNC cutting, router, kerf, lead-in, bridges, tabs, cut list, DXF, SVG, SigmaNEST, Deepnest, Arrange, plywood, acrylic, offcut")),
    t("boss", "boss", say!("Screw boss"), "", say!("Plastic parts"), say!("A post for a screw, with its ribs and the hole in the other half"), say!("post, screw post, mounting boss, standoff, spacer, heat-set insert, threaded insert, self-tapping screw, stud, pillar, rib and boss")),
    t("snapfit", "snapfit", say!("Snap hooks"), "", say!("Plastic parts"), say!("Hooks that click two halves together, and say how far they may bend"), say!("snap fit, snap-fit, snap hook, clip, latch, catch, cantilever, click, fastening feature, closure, without screws, strain")),
    t("lip", "lip", say!("Lip and groove"), "", say!("Plastic parts"), say!("A lip on one half and its groove in the other, with the same gap all round"), say!("lip, groove, tongue and groove, rabbet, step joint, overlap, seal, dust, light leak, shadow gap, case halves, lid")),
    t("livinghinge", "livinghinge", say!("Living hinge"), "", say!("Plastic parts"), say!("A film so thin that the plastic folds there"), say!("film hinge, flexure, fold line, flip lid, flip top, PP, polypropylene, compliant, bend")),
    t("vent", "vent", say!("Vent"), "", say!("Plastic parts"), say!("Slots, holes or a honeycomb that let air through a wall"), say!("grille, grill, louver, slots, air holes, perforation, honeycomb, speaker holes, cooling, ventilation, mesh, grid")),
    t("feet", "feet", say!("Feet"), "", say!("Plastic parts"), say!("Feet below the part, or seats for feet that are stuck on"), say!("rubber feet, bumpers, stand, bumpon, legs, standoff")),
    t("sheet", "surface", say!("Surface"), "", say!("Surfaces"), say!("A surface without thickness: a copy of faces, also at a distance, or a closed shape"), say!("copy face, offset surface, planar surface, knit, quilt")),
    t("thicken", "thicken", say!("Thicken"), "", say!("Surfaces"), say!("Give a surface a thickness, so that it becomes solid"), say!("thickness, offset, make solid")),
    t("sew", "sew", say!("Stitch"), "", say!("Surfaces"), say!("Sew surfaces together at their edges. What closes becomes solid."), say!("sew, knit, join surfaces, quilt, make solid")),
    t("extend", "extend", say!("Extend"), "", say!("Surfaces"), say!("Let a surface go on beyond its open edges, or end earlier"), say!("enlarge surface, shorten, lengthen")),
    t("patch", "patch", say!("Patch"), "", say!("Surfaces"), say!("Close an opening with a surface, flat or curved as its edges ask for"), say!("tight, tangent, same bend, fill surface, filled surface, cap, close hole, dome, N-sided, G2, continuity")),
    t("blendsurface", "blendsurface", say!("Blend surface"), "", say!("Surfaces"), say!("A smooth surface from one edge to another"), say!("bridge surface, connect surfaces, freeform, transition, fillet surface, join surfaces, blend, G2, class A, continuity")),
    t("boundary", "boundary", say!("Boundary surface"), "", say!("Surfaces"), say!("A surface through lines that cross each other like a net"), say!("network surface, net, through curves, curve mesh, curve network, lofted surface with guides, gordon, four sided, body panel, G2")),
    t("matchedge", "matchedge", say!("Match edge"), "", say!("Surfaces"), say!("Move the edge of a surface onto another edge, so that they join smoothly"), say!("match surface, align surface, close gap, continuity, G1, G2, repair, heal")),
    t("trim", "trimsurface", say!("Trim surface"), "", say!("Surfaces"), say!("Cut a piece off a surface with a sketch, a surface or a plane"), say!("trim, cut surface, split surface, cookie cutter, trim to curve")),
    t("untrim", "untrim", say!("Untrim"), "", say!("Surfaces"), say!("Bring back what was cut away from a surface: holes, notches, borders"), say!("remove trim, delete hole, close hole, restore, shrink trim, untrim surface")),
    t("ruled", "ruled", say!("Ruled surface"), "", say!("Surfaces"), say!("Straight strips along edges: flanges, parting faces, walls that lean"), say!("strip, flange surface, parting surface, draft surface, skirt, tapered wall, ribbon")),
    t("mend", "meshmend", say!("Repair mesh"), "", say!("Mesh"), say!("Close holes, turn and join what is wrong, take crumbs away"), say!("heal mesh, fix STL, make watertight, manifold, close holes, fill holes, mesh repair, 3D print repair, Netfabb, Mesh Prep Wizard, flipped normals")),
    t("fewer", "meshfewer", say!("Reduce mesh"), "", say!("Mesh"), say!("Fewer triangles, by number or by how far off they may be"), say!("decimate, simplify, reduce triangles, lighter, remesh, polygon count, mesh too large, quadric")),
    t("calm", "meshcalm", say!("Smooth mesh"), "", say!("Mesh"), say!("Take the noise of a scan away. Sharp edges stay."), say!("smooth scan, denoise, relax, global smoothing, noise, bumps")),
    t("unmesh", "meshsolid", say!("Mesh to solid"), "", say!("Mesh"), say!("Give triangles faces and edges, with holes and rounds found again"), say!("convert mesh, mesh to BRep, STL to STEP, convert to solid, ScanTo3D, make solid, form solid")),
    t("tomesh", "meshbody", say!("Convert to mesh"), "", say!("Mesh"), say!("Make triangles of a solid or a surface"), say!("tessellate, mesh from solid, BRep to mesh, facets, convert to mesh body")),
    t("pattern", "pattern", say!("Pattern"), "P", say!("Repeat and mirror"), say!("Repeat steps in rows or in a circle, and leave out or change single copies"), say!("array, in rows, in a circle, circular pattern, linear pattern, rectangular pattern, polar array, skip instance, instances to skip, suppress copy, vary instances, leave out")),
    t("mirror", "mirror", say!("Mirror"), "Shift M", say!("Repeat and mirror"), say!("The other half for free"), say!("symmetry")),
    t("combine", "combine", say!("Combine"), "", say!("Join, split and move"), say!("Join, cut or keep the overlap of bodies"), say!("boolean, union, subtract")),
    t("split", "split", say!("Split"), "", say!("Join, split and move"), say!("Cut a body in two with a plane, a sketch, a face or a surface"), say!("slice, cut body, split with surface, split with sketch, trim body")),
    t("mould", "mould", say!("Mould"), "", say!("Join, split and move"), say!("Halves, slides, pins and sprue around a part: for injection moulding, silicone or printed moulds"), say!("mold, core and cavity, parting line, parting surface, shut-off, tooling, cavity, die, casting, injection mold, silicone mold, slide, side action, lifter, sprue, runner, gate, vent, shrinkage, scale, resin, two-part mold")),
    t("move", "move", say!("Move"), "M", say!("Join, split and move"), say!("Shift or turn a body, or leave a copy"), say!("transform, rotate, translate")),
    t("flex", "flex", say!("Bend or twist"), "", say!("Join, split and move"), say!("Bend, twist, taper or stretch a finished body between two planes"), say!("flex, bend, bend body, bending, twist, torsion, taper, stretch, lengthen, shorten, curve, curl, warp, deform, deform body, wrap around, hook, spiral, conical, narrow, banana")),
    t("pull", "moveface", say!("Press pull"), "Q", say!("Change faces"), say!("Drag a face. The step that made it changes with it."), say!("pull, move face, push pull, offset face")),
    t("push", "offsetface", say!("Offset face"), "", say!("Change faces"), say!("Move faces out or in. Those around them follow."), say!("move face, push pull, press pull, offset faces, thicken wall, enlarge hole")),
    t("erase", "deleteface", say!("Delete face"), "", say!("Change faces"), say!("Take faces away. Those around them close the gap."), say!("remove face, heal, defeature, fill hole, remove round, remove fillet")),
    t("swap", "replaceface", say!("Replace face"), "", say!("Change faces"), say!("A face takes the place of another one"), say!("replace face, substitute, extend to, level")),
    t("score", "splitface", say!("Split face"), "", say!("Change faces"), say!("Divide faces with lines, a plane or a surface. The shape stays."), say!("split line, divide face, imprint, scribe, partition, parting line, mark area")),
    t("plane", "plane", say!("Plane"), "", say!("Something to draw on"), say!("To draw on: away from a face, tilted or through points"), say!("datum, work plane, construction plane, reference plane, reference geometry, offset plane, angled plane, plane at angle, tangent plane, midplane, mid plane, plane through three points, 3 point plane, normal to curve, perpendicular plane")),
    t("axis", "axis", say!("Axis"), "", say!("Something to draw on"), say!("A line to turn things around, to repeat them along or to measure from"), say!("datum axis, work axis, construction axis, reference axis, reference geometry, centerline, centreline, center line, helper line, axis through two points, axis of cylinder")),
    t("point", "point", say!("Point"), "", say!("Something to draw on"), say!("A place in space that planes, axes and other points go by"), say!("datum point, work point, construction point, reference point, reference geometry, centre of mass, midpoint, vertex, helper point")),
    t("image", "image", say!("Canvas"), "", say!("Something to draw on"), say!("A photo or a scan to draw over, in its true size, or to trace"), say!("base picture, attached canvas, sketch picture, reference image, underlay, backdrop, blueprint, trace, scan, photo, logo, vectorize")),
    t("measure", "measure", say!("Measure"), "I", say!("Measure and look inside"), say!("Point at one thing, then another"), say!("distance, dimension, inspect")),
    t("flatten", "flatten", say!("Flatten"), "", say!("Surfaces"), say!("Lays curved faces flat to cut them out of fabric, leather or veneer, with seams, and says how far it stretches"), say!("sewing pattern, pattern, cover, upholstery, seat cover, leather, fabric, cloth, textile, veneer, vinyl wrap, foil, unroll, unwrap, develop, surface flatten, flatten surface, ExactFlat, UV, UV unwrap, LSCM, seam, sew, dart, gore, papercraft, pepakura, template, carbon fibre, composite ply, balloon, tent, shoe, bag, glove")),
    t("make", "make", say!("Can it be made?"), "", say!("Measure and look inside"), say!("Printed, milled, bent from a sheet or moulded: what stands in the way, in colours, and what mends it"), say!("DFM, design for manufacturing, manufacturability, undercut, undercut analysis, wall thickness, thickness analysis, draft analysis, minimum radius, accessibility, machinable, printable, mouldable")),
    t("differ", "differ", say!("Compare"), "", say!("Measure and look inside"), say!("What changed between two versions, or in a part that somebody sent back: gone in red, new in green. Takes over single changes and puts two people's work together"), say!("diff, compare parts, compare versions, revision compare, part compare, DriveWorks, SolidWorks Compare, what changed, what is different, merge, difference, supplier, STEP, red green")),
    t("remark", "note", say!("Notes"), "", say!("Measure and look inside"), say!("Click a place and write what there is to say about it"), say!("annotation, comment, markup, callout, label, pin, remark, review, redline, leader, text on model")),
    t("section", "section", say!("Section"), "X", say!("Measure and look inside"), say!("Cut the view open. The part stays whole."), say!("section view, clip")),
    t("zebra", "zebra", say!("Zebra stripes"), "", say!("Measure and look inside"), say!("Stripes that break where faces do not join smoothly"), say!("zebra analysis, environment map, continuity, highlight, surface check")),
    t("reflect", "reflect", say!("Reflection lines"), "", say!("Measure and look inside"), say!("Lines of light that stay on the part while it turns"), say!("highlight lines, isophotes, light lines, class A, surface check, continuity, zebra")),
    t("bends", "bends", say!("Curvature"), "", say!("Measure and look inside"), say!("How strongly faces bend, in colours, with a scale"), say!("curvature analysis, curvature map, colour map, gaussian, radius of curvature, minimum radius, surface check")),
    t("joins", "joins", say!("Edge joins"), "", say!("Measure and look inside"), say!("Gap, angle and jump in curvature along every edge, as numbers"), say!("continuity check, deviation analysis, edge continuity, G0, G1, G2, tangency, surface check, gap")),
];

/// What there is to work on. The bar goes by it: a tool stands there while it has something to do, and never moves while one is in the hand.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Has { /** Something drawn: a sketch, or a curve in space. */ pub drawn: bool, pub body: bool, /** More than one body. */ pub bodies: bool, /** Lines or bars of a frame. */ pub frame: bool, /** A surface without thickness. */ pub surface: bool, /** Sheet metal. */ pub metal: bool, /** Something thin enough to be cut out of a sheet. */ pub flat: bool, /** A body that is only triangles. */ pub mesh: bool, /** Boards of wood. */ pub wood: bool, /** Nothing but such bodies. */ pub only: bool, /** Something with walls around a room, as a case has. */ pub hollow: bool }
type Group = (fn(&Has) -> bool, &'static [&'static str]);
/// The bar above the stage, in groups, each with what it waits for. What belongs to a sketch is not here but in the bar of the sketch, and
/// what is needed now and then is in "All tools", in the search and beside what is picked.
const STRIP: &[&[Group]] = &[
    &[(|_| true, &["sketch"])],
    &[(|_| true, &["extrude"]), (|h| h.drawn, &["revolve", "sweep", "loft"])],
    &[(|h| !h.body, &["form"])],
    &[(|h| h.body && !h.only, &["hole", "thread"])],
    &[(|h| h.body && !h.only, &["round", "chamfer", "shell", "draft"])],
    &[(|h| h.surface, &["sheet", "patch", "blendsurface", "boundary", "matchedge", "trim", "untrim", "extend", "ruled", "sew", "thicken"])],
    &[(|h| h.mesh, &["mend", "fewer", "calm", "unmesh"])],
    &[(|h| h.metal, &["plate", "flange", "hem", "fold", "stamp", "flat"]), (|h| h.flat, &["nest"])],
    &[(|h| h.frame, &["frame"]), (|h| h.frame && h.body, &["gusset", "endcap"]), (|h| h.frame && h.body && !h.wood, &["cutlist"])],
    &[(|h| h.wood, &["cabinet", "chest", "joinery", "edgeband", "cutlist"])],
    &[(|h| h.hollow, &["boss", "vent", "feet"]), (|h| h.hollow && h.bodies, &["snapfit", "lip"]), (|h| h.flat && !h.metal, &["livinghinge"])],
    &[(|h| h.body, &["pattern", "mirror"])],
    &[(|h| h.bodies, &["combine"]), (|h| h.body, &["split", "move", "flex"])],
    &[(|h| h.body, &["measure", "section"]), (|h| h.body && !h.only, &["remark", "make", "flatten", "mould"]), (|h| h.body, &["differ"])],
];
/// The groups of the bar for a part that has this.
pub fn strip(h: &Has) -> Vec<Vec<&'static str>> { STRIP.iter().map(|g| g.iter().filter(|q| q.0(h)).flat_map(|q| q.1.iter().copied()).collect::<Vec<_>>()).filter(|g| !g.is_empty()).collect() }
/// In the order of the work: begin, change, repeat and join, the special kinds, look. Each name says what one wants to do.
pub const GROUPS: &[Said] = &[say!("Draw and build"), say!("Ready shapes"), say!("Machine parts"), say!("Something to draw on"), say!("Curves in space"), say!("Holes and threads"), say!("Edges and walls"), say!("Change faces"), say!("Repeat and mirror"), say!("Join, split and move"), say!("Surfaces"), say!("Mesh"), say!("Sheet metal"), say!("Frames"), say!("Wood"), say!("Plastic parts"), say!("Measure and look inside")];

/// What a tool waits for before it can do anything, in the words for the one who looks for it. It stays in "All tools" and in the search, and says so there.
pub fn lacks(id: &str, h: &Has) -> Option<Said> {
    match id {
        "mend" | "fewer" | "calm" | "unmesh" if !h.mesh => Some(say!("Needs a mesh first")),
        "tomesh" if !h.body => Some(say!("Needs something solid first")),
        "tomesh" if h.only => Some(say!("Everything is a mesh already")),
        "hole" | "thread" | "round" | "chamfer" | "shell" | "draft" | "erase" | "swap" | "score" | "push" | "pull" | "patch" | "ruled" | "make" | "flatten" | "nest" if h.only => Some(say!("Needs faces and edges, a mesh has none")),
        "flange" | "hem" | "fold" | "flat" | "stamp" if !h.metal => Some(say!("Needs a sheet first")),
        "tosheet" if !h.body => Some(say!("Needs something solid first")),
        "loftedbend" if !h.drawn => Some(say!("Needs two sketches with open lines first")),
        "gusset" | "endcap" if !h.frame || !h.body => Some(say!("Needs a frame first")),
        "cutlist" if !h.body || !h.frame && !h.wood => Some(say!("Needs a frame or boards first")),
        "joinery" if !h.bodies => Some(say!("Needs two boards")),
        "edgeband" if !h.body => Some(say!("Needs a board first")),
        "nest" if !h.body => Some(say!("Needs something flat first")),
        "thicken" | "sew" | "extend" | "matchedge" | "trim" | "untrim" if !h.surface => Some(say!("Needs a surface first")),
        "revolve" | "loft" if !h.drawn && !h.body => Some(say!("Needs a sketch first")),
        "sweep" | "meet" | "bridge" | "sheet" | "blendsurface" | "boundary" if !h.drawn && !h.body => Some(say!("Needs something drawn or solid first")),
        "project" | "rib" if !h.drawn => Some(say!("Needs a sketch first")),
        "project" | "rib" | "hole" | "thread" | "round" | "chamfer" | "shell" | "draft" | "erase" | "swap" | "score" | "push" | "pull" | "patch" | "ruled" | "pattern" | "mirror" | "combine" | "split" | "move" | "flex" | "mould" | "measure" | "section" | "zebra" | "reflect" | "bends" | "joins" | "remark" | "make" | "flatten" | "differ" if !h.body => Some(say!("Needs something solid first")),
        "boss" | "snapfit" | "lip" | "livinghinge" | "vent" | "feet" if !h.body => Some(say!("Needs something solid first")),
        "snapfit" | "lip" if !h.bodies => Some(say!("Needs two halves. Split makes them")),
        "combine" if !h.bodies => Some(say!("Needs two bodies")),
        _ => None,
    }
}

pub fn tool(id: &str) -> &'static Tool { TOOLS.iter().find(|t| t.id == id).unwrap_or(&TOOLS[0]) }

/// The tools that need a sheet.
pub fn of_metal(id: &str) -> bool { matches!(id, "flange" | "hem" | "fold" | "flat" | "stamp") }
/// Tools of the guide about frames.
pub fn of_frames(id: &str) -> bool { matches!(id, "net" | "frame" | "gusset" | "endcap" | "cutlist") }

/// Tools of the guide about wood.
pub fn of_wood(id: &str) -> bool { matches!(id, "cabinet" | "chest" | "joinery" | "edgeband") }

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
        assert_eq!(all(file), ["sketch", "extrude", "hole", "thread", "round", "chamfer", "shell", "draft", "pattern", "mirror", "split", "move", "flex", "measure", "section", "remark", "make", "flatten", "mould", "differ"]);
        assert!(all(Has { bodies: true, ..file }).contains(&"combine"));
        assert!(all(Has { surface: true, ..file }).contains(&"sew") && all(Has { metal: true, ..file }).contains(&"flange"));
        // these begin with a sketch or are rare: never in the bar of the part
        let most = all(Has { drawn: true, body: true, bodies: true, surface: true, metal: true, flat: true, mesh: true, only: false, frame: true, wood: true, hollow: true });
        assert_eq!(most.iter().filter(|id| **id == "cutlist").count(), 1);
        for id in ["project", "curve", "rib"] { assert!(!most.contains(&id) && TOOLS.iter().any(|t| t.id == id)); }
        // every one that can stand there knows when it steps aside
        for id in &most { assert!(*id == "sketch" || crate::view::bar::ASIDE.contains(id), "{id} never steps aside"); }
    }
}
