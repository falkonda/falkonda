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
    t("curve", "curve", "Curve", "Shift W", "Shape", "A helix, a spiral, or a line through points in space", "helix, coil, spring, spiral, 3D sketch, 3D curve, 3D spline, route, wire"),
    t("loft", "loft", "Loft", "", "Shape", "Blend from one shape to the next", "blend, multi-section"),
    t("text3d", "text3d", "Text", "", "Shape", "Raised or engraved letters on any face", "emboss, engrave, letters, words, label, wrap"),
    t("project", "project", "Project", "Shift P", "Shape", "Put a sketch onto a face of any form: as lines, engraved or raised", "project to surface, projected curve, split line, emboss, deboss, engrave, wrap, imprint"),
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
    t("pattern", "pattern", "Pattern", "P", "Copies", "Repeat steps in rows or in a circle", "array, circular pattern"),
    t("mirror", "mirror", "Mirror", "Shift M", "Copies", "The other half for free", "symmetry"),
    t("combine", "combine", "Combine", "", "Bodies", "Join, cut or keep the overlap of bodies", "boolean, union, subtract"),
    t("split", "split", "Split", "", "Bodies", "Cut a body in two along a plane or a face", "slice, cut body"),
    t("move", "move", "Move", "M", "Bodies", "Shift or turn a body, or leave a copy", "transform, rotate, translate"),
    t("pull", "moveface", "Pull", "Q", "Direct edits", "Drag a face. The step that made it changes with it.", "move face, push pull, offset face"),
    t("plane", "plane", "Plane", "", "Helpers", "A flat place to draw on, anywhere", "datum, work plane, construction plane"),
    t("measure", "measure", "Measure", "I", "Look and check", "Point at one thing, then another", "distance, dimension, inspect"),
    t("section", "section", "Section", "X", "Look and check", "Cut the view open. The part stays whole.", "section view, clip"),
];

/// The strip above the stage, in groups. The first two are always there.
pub const STRIP: &[&[&str]] = &[&["sketch"], &["extrude", "revolve", "sweep", "loft", "curve", "project"], &["hole", "thread"], &["round", "chamfer", "shell", "draft"], &["pattern", "mirror"], &["combine", "split", "move"], &["measure", "section"]];
pub const GROUPS: &[&str] = &["Shape", "Ready shapes", "Holes", "Edges", "Copies", "Bodies", "Direct edits", "Helpers", "Look and check"];

pub fn tool(id: &str) -> &'static Tool { TOOLS.iter().find(|t| t.id == id).unwrap_or(&TOOLS[0]) }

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
