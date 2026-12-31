//! Every tool with its picture, its key and the words people know it by. A tool that is listed here works.
#[derive(Debug)]
pub struct Tool { pub id: &'static str, pub icon: &'static str, pub name: &'static str, pub key: &'static str, pub group: &'static str, pub say: &'static str, /** What other programs call it. */ pub also: &'static str }

/// Its key, also if it came without one and was given one.
impl Tool { pub fn key(&self) -> String { crate::keys::of(self.key, self.name) } }

const fn t(id: &'static str, icon: &'static str, name: &'static str, key: &'static str, group: &'static str, say: &'static str, also: &'static str) -> Tool { Tool { id, icon, name, key, group, say, also } }

pub const TOOLS: &[Tool] = &[
    t("sketch", "sketch", "Sketch", "Shift S", "Shape", "Draw on a flat face or a plane", ""),
    t("extrude", "extrude", "Extrude", "E", "Shape", "Pull a shape up, or push it in to cut", "pad, boss, cut, pocket"),
    t("revolve", "revolve", "Revolve", "", "Shape", "Turn a shape around a line", "lathe, groove"),
    t("sweep", "sweep", "Sweep", "W", "Shape", "Pull a shape along a path", "pipe, swept boss"),
    t("curve", "curve", "Curve", "Shift W", "Shape", "A helix, a spiral, a line through points in space, or one from a formula", "helix, coil, spring, spiral, 3D sketch, 3D curve, 3D spline, route, wire, equation driven curve, equation curve, formula, function, parametric curve, involute, cycloid, sine wave, parabola"),
    t("loft", "loft", "Loft", "", "Shape", "Blend from one shape to the next", "blend, multi-section"),
    t("text3d", "text3d", "Text", "", "Shape", "Raised or engraved letters on any face", "emboss, engrave, letters, words, label, wrap"),
    t("project", "project", "Project", "Shift P", "Shape", "Put a sketch onto a face of any form: as lines, engraved or raised", "project to surface, projected curve, split line, emboss, deboss, engrave, wrap, imprint"),
    t("rib", "rib", "Rib", "", "Shape", "Grow thin walls from lines until the part stops them", "web, stiffener, gusset, support, grid"),
    t("block", "block", "Block", "", "Ready shapes", "A box on a plane or a face", "box, cube, cuboid"),
    t("cylinder", "cylinder", "Cylinder", "", "Ready shapes", "A round post on a plane or a face", "rod, disc"),
    t("cone", "cone", "Cone", "", "Ready shapes", "Pointed, or cut off flat", "frustum"),
    t("ball", "ball", "Ball", "", "Ready shapes", "A sphere anywhere in space", "sphere"),
    t("ring", "ring", "Ring", "", "Ready shapes", "A round tube closed to a circle", "torus, donut"),
    t("norm", "norm", "Standard part", "", "Ready shapes", "Screws, nuts, bearings and profiles in the sizes of the shop", "Toolbox, Content Center, McMaster-Carr, fastener, hardware, screw, bolt, nut, washer, bearing, dowel pin, heat-set insert, extrusion, profile, tube"),
    t("case", "case", "Case", "", "Ready shapes", "A case around a circuit board of KiCad, with openings for its plugs", "enclosure, housing, box, PCB, KiCad"),
    t("hole", "hole", "Hole", "H", "Holes", "Click anywhere on a face. No sketch needed.", "drill, hole wizard, counterbore, tap"),
    t("thread", "thread", "Thread", "T", "Holes", "In a bore or on a shaft. Drawn, or cut for a 3D printer.", "screw thread, external thread, helix, screw, nut"),
    t("round", "round", "Round", "F", "Edges", "Round off edges or whole faces", "fillet, blend, smooth, G2, curvature"),
    t("chamfer", "chamfer", "Chamfer", "Shift F", "Edges", "Cut edges at an angle", "bevel"),
    t("shell", "shell", "Shell", "", "Edges", "Hollow the part and leave a wall", "hollow"),
    t("draft", "draft", "Draft", "", "Edges", "Tilt walls so the part leaves its mould", "taper"),
    t("plate", "sheet", "Sheet", "", "Sheet metal", "A flat sheet, or one that follows a bent line", "sheet metal, base flange, base sheet, contour flange, tab, plate, bending"),
    t("flange", "flange", "Flange", "", "Sheet metal", "Fold a new side up from an edge", "edge flange, bend, side, wall, sheet metal, reliefs, corners, miter flange"),
    t("hem", "hem", "Hem", "", "Sheet metal", "Fold an edge over, so that it is stiff and cuts nobody", "curl, rolled edge, teardrop, sheet metal, safe edge"),
    t("fold", "fold", "Bend", "", "Sheet metal", "Bend the sheet along a line drawn on it, or let it step to another level", "jog, fold, sketched bend, offset, joggle, sheet metal"),
    t("flat", "flat", "Unfold", "", "Sheet metal", "The flat blank for laser or shears, with its bend lines", "flat pattern, unbend, blank, K factor, bend table, bend allowance, bend deduction, DXF, laser, sheet metal, development"),
    t("sheet", "surface", "Surface", "", "Surfaces", "A surface without thickness: a copy of faces, also at a distance, or a closed shape", "copy face, offset surface, planar surface, knit, quilt"),
    t("thicken", "thicken", "Thicken", "", "Surfaces", "Give a surface a thickness, so that it becomes solid", "thickness, offset, make solid"),
    t("sew", "sew", "Sew", "", "Surfaces", "Join surfaces at their edges. What closes becomes solid.", "stitch, knit, join surfaces, quilt, make solid"),
    t("extend", "extend", "Extend", "", "Surfaces", "Let a surface go on beyond its open edges, or end earlier", "enlarge surface, untrim, shorten, trim surface"),
    t("patch", "patch", "Patch", "", "Surfaces", "Close an opening with a surface, flat or curved as its edges ask for", "fill surface, filled surface, boundary surface, cap, close hole, dome, N-sided"),
    t("ruled", "ruled", "Strip", "", "Surfaces", "Straight strips along edges: flanges, parting faces, walls that lean", "ruled surface, flange surface, parting surface, draft surface, skirt, tapered wall, ribbon"),
    t("pattern", "pattern", "Pattern", "P", "Copies", "Repeat steps in rows or in a circle", "array, circular pattern"),
    t("mirror", "mirror", "Mirror", "Shift M", "Copies", "The other half for free", "symmetry"),
    t("combine", "combine", "Combine", "", "Bodies", "Join, cut or keep the overlap of bodies", "boolean, union, subtract"),
    t("split", "split", "Split", "", "Bodies", "Cut a body in two with a plane, a face or a surface", "slice, cut body, trim surface, split with surface, trim body"),
    t("move", "move", "Move", "M", "Bodies", "Shift or turn a body, or leave a copy", "transform, rotate, translate"),
    t("pull", "moveface", "Pull", "Q", "Direct edits", "Drag a face. The step that made it changes with it.", "move face, push pull, offset face"),
    t("erase", "deleteface", "Delete face", "", "Direct edits", "Take faces away. Those around them close the gap.", "remove face, heal, defeature, fill hole, remove round"),
    t("swap", "replaceface", "Replace face", "", "Direct edits", "A face takes the place of another one", "replace face, substitute, extend to, level"),
    t("plane", "plane", "Plane", "", "Helpers", "A flat place to draw on, anywhere", "datum, work plane, construction plane"),
    t("image", "image", "Base picture", "", "Helpers", "A photo or a scan to draw over, in its true size, or to trace", "canvas, attached canvas, sketch picture, reference image, underlay, backdrop, blueprint, trace, scan, photo, logo, vectorize"),
    t("measure", "measure", "Measure", "I", "Look and check", "Point at one thing, then another", "distance, dimension, inspect"),
    t("section", "section", "Section", "X", "Look and check", "Cut the view open. The part stays whole.", "section view, clip"),
];

/// The strip above the stage, in groups. The first two are always there.
pub const STRIP: &[&[&str]] = &[&["sketch"], &["extrude", "revolve", "sweep", "loft", "curve", "project", "rib"], &["hole", "thread"], &["round", "chamfer", "shell", "draft"], &["sheet", "thicken", "sew", "extend", "patch", "ruled"], &["plate", "flange", "hem", "fold", "flat"], &["pattern", "mirror"], &["combine", "split", "move"], &["measure", "section"]];
pub const GROUPS: &[&str] = &["Shape", "Ready shapes", "Holes", "Edges", "Surfaces", "Sheet metal", "Copies", "Bodies", "Direct edits", "Helpers", "Look and check"];

pub fn tool(id: &str) -> &'static Tool { TOOLS.iter().find(|t| t.id == id).unwrap_or(&TOOLS[0]) }

/// The tools for sheets. All but the first stand in the strip only while there is a sheet.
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
        for id in STRIP.iter().copied().flatten() { assert!(ids.contains(id), "{id} is not a tool"); }
    }
}
