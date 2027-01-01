//! What a board is made of, as the file has it.

use crate::{Edit, EditError, Layer};
use ecad_geom::{Nm, format_mm};
use ecad_sexpr::{Doc, Error, NodeId};

/// Puts a list such as `(stackup (layer "F.Cu" ...) ...)` into a board in place of the one it has,
/// and says how thick all of it is.
pub fn set_stackup(doc: &mut Doc, stackup: &str, thickness: Nm) -> Result<(), Error> {
    let root = doc.root();
    let new = doc.new_from_text(stackup)?;
    let after = |doc: &mut Doc, before: &str, name: &str| -> Result<_, Error> {
        if let Some(known) = doc.find(root, name) {
            return Ok(known);
        }
        let node = doc.new_from_text(&format!("({name})"))?;
        match doc.find(root, before).or(doc.args(root).next()) {
            Some(before) => doc.insert_after(before, node),
            None => doc.append(root, node),
        }
        Ok(node)
    };
    let general = after(doc, "generator", "general")?;
    let setup = after(doc, "layers", "setup")?;
    doc.remove_where(setup, |doc, n| doc.head(n) == Some("stackup"));
    match doc.children(setup).next() {
        // It comes before the other settings.
        Some(head) => doc.insert_after(head, new),
        None => doc.append(setup, new),
    }
    let thickness = format_mm(thickness);
    let old = doc.find(general, "thickness").and_then(|n| doc.arg(n, 0));
    match old {
        Some(old) => doc.set_atom(old, &thickness),
        None => {
            let node = doc.new_from_text(&format!("(thickness {thickness})"))?;
            doc.append(general, node);
        }
    }
    Ok(())
}

fn stackup(doc: &Doc) -> Option<NodeId> {
    doc.find(doc.find(doc.root(), "setup")?, "stackup")
}

/// What the list says about something, such as the `color` of a layer, or about the whole board. `None` also for words
/// that would have to be written with care.
pub fn stack_word(doc: &Doc, layer: Option<Layer>, name: &str) -> Option<String> {
    let mut at = stackup(doc)?;
    if let Some(l) = layer {
        let is_it = |n: &NodeId| doc.arg(*n, 0).is_some_and(|a| doc.text(a) == l.name());
        at = doc.find_all(at, "layer").find(is_it)?;
    }
    let word = doc.text(doc.arg(doc.find(at, name)?, 0)?).into_owned();
    (!word.contains(['"', '\\'])).then_some(word)
}

/// Whether somebody chose what a board is made of. A list that was only made to hold a colour does
/// not name any material.
pub fn has_chosen_stack(doc: &Doc) -> bool {
    stackup(doc).is_some_and(|s| doc.find_all(s, "layer").any(|l| doc.find(l, "material").is_some()))
}

/// Whether a sheet is aluminium, by the name of its material. KiCad calls it `Al`.
pub fn is_aluminium(material: &str) -> bool {
    let name = material.trim().to_lowercase();
    name == "al" || (name.contains("alumin") && !name.contains("alumina") && !name.contains("oxide"))
}

/// Whether a board is built on a sheet of metal, so that there is copper only on its front.
pub fn is_on_metal(doc: &Doc) -> bool {
    let named = |n: NodeId| doc.arg(n, 0).is_some_and(|a| is_aluminium(&doc.text(a)));
    stackup(doc).is_some_and(|s| doc.find_all(s, "layer").any(|l| doc.find_all(l, "material").any(named)))
}

/// So far copper stays from holes of a board on metal, in millimetres, as the metal lies bare there. Factories ask for
/// less: 0.3 mm at a milled edge, 0.5 at a cut one and 0.2 at holes (leiton.de/technology-alu-printed-circuits.html, read
/// in December 2026). But a burr or a drop of solder has to have no way over.
pub const METAL_HOLE: f64 = 0.5;
/// And so far from the edge, where a case or a screwed ring may touch it. Lamps that are sold keep 0.8 to 1.6 mm.
pub const METAL_EDGE: f64 = 0.8;
/// A screw presses its head on the mask, which is thin and gets scratched. So a hole of at least the first size gets so
/// much room around it: for M2.5, M3 and M4 with a washer (DIN 125).
pub const METAL_HEADS: [(f64, f64); 3] = [(2.6, 1.7), (3.1, 1.9), (4.2, 2.4)];

/// How far copper stays from an unplated hole of this size in a board on metal, both in millimetres.
pub fn metal_hole_room(size: f64) -> f64 {
    METAL_HEADS.iter().rev().find(|h| size >= h.0).map_or(METAL_HOLE, |h| h.1)
}

/// The layers as they are, for a board that says nothing about them.
fn plain(doc: &Doc, thickness: Nm) -> String {
    let named = |n| doc.arg(n, 0).and_then(|a| Layer::from_name(&doc.text(a)));
    let all: Vec<Layer> = doc.find(doc.root(), "layers").map_or(Vec::new(), |l| doc.args(l).filter_map(named).collect());
    let mut copper: Vec<Layer> = all.iter().copied().filter(|l| l.is_copper()).collect();
    copper.sort_by_key(|l| l.copper_depth());
    const COPPER: Nm = 35_000;
    const MASK: Nm = 10_000;
    let count = copper.len().max(2) as Nm;
    let between = format_mm(((thickness - 2 * MASK - count * COPPER) / (count - 1)).max(COPPER));
    let one = |l: Layer, kind: &str, high: Nm| {
        let high = if high > 0 { format!(" (thickness {})", format_mm(high)) } else { String::new() };
        if all.contains(&l) { format!(" (layer \"{}\" (type \"{kind}\"){high})", l.name()) } else { String::new() }
    };
    let mut out = "(stackup".to_owned() + &one(Layer::F_SILK, "Top Silk Screen", 0);
    out += &(one(Layer::F_PASTE, "Top Solder Paste", 0) + &one(Layer::F_MASK, "Top Solder Mask", MASK));
    for (i, &l) in copper.iter().enumerate() {
        if i > 0 {
            let kind = if i % 2 == copper.len() / 2 % 2 { "core" } else { "prepreg" };
            out += &format!(" (layer \"dielectric {i}\" (type \"{kind}\") (thickness {between}))");
        }
        out += &one(l, "copper", COPPER);
    }
    out += &(one(Layer::B_MASK, "Bottom Solder Mask", MASK) + &one(Layer::B_PASTE, "Bottom Solder Paste", 0));
    out + &one(Layer::B_SILK, "Bottom Silk Screen", 0) + " (copper_finish \"None\") (dielectric_constraints no))"
}

/// Paints the solder mask of both sides. White takes black letters, as nobody could read them
/// otherwise, and any other colour then takes white ones again.
pub fn set_mask_color(doc: &mut Doc, thickness: Nm, color: &str) -> Result<(), Error> {
    if stackup(doc).is_none() {
        let list = plain(doc, thickness);
        set_stackup(doc, &list, thickness)?;
    }
    let Some(list) = stackup(doc) else { return Ok(()) };
    let on = |doc: &Doc, l: Layer| doc.find_all(list, "layer").find(|&n| doc.arg(n, 0).is_some_and(|a| doc.text(a) == l.name()));
    let is_white = |doc: &Doc, n: NodeId| {
        doc.find(n, "color").and_then(|c| doc.arg(c, 0)).is_some_and(|c| doc.text(c).eq_ignore_ascii_case("White"))
    };
    for (mask, silk) in [(Layer::F_MASK, Layer::F_SILK), (Layer::B_MASK, Layer::B_SILK)] {
        let Some(mask) = on(doc, mask) else { continue };
        let was_white = is_white(doc, mask);
        paint(doc, mask, color)?;
        let letters = match (was_white, color.eq_ignore_ascii_case("White")) {
            (false, true) => "Black",
            (true, false) => "White",
            _ => continue,
        };
        if let Some(silk) = on(doc, silk) {
            paint(doc, silk, letters)?;
        }
    }
    Ok(())
}

fn paint(doc: &mut Doc, layer: NodeId, color: &str) -> Result<(), Error> {
    if let Some(old) = doc.find(layer, "color").and_then(|c| doc.arg(c, 0)) {
        doc.set_str(old, color);
        return Ok(());
    }
    let new = doc.new_from_text("(color \"\")")?;
    if let Some(word) = doc.arg(new, 0) {
        doc.set_str(word, color);
    }
    match doc.find(layer, "type") {
        Some(kind) => doc.insert_after(kind, new),
        None => doc.append(layer, new),
    }
    Ok(())
}

impl Edit<'_> {
    /// Paints the solder mask of both sides, see [`set_mask_color`].
    pub fn set_mask_color(&mut self, color: &str) -> Result<(), EditError> {
        let thickness = self.board.thickness;
        Ok(set_mask_color(&mut self.board.doc, thickness, color)?)
    }

    /// Says what the board is made of, see [`set_stackup`].
    pub fn set_stackup(&mut self, stackup: &str, thickness: Nm) -> Result<(), EditError> {
        Ok(set_stackup(&mut self.board.doc, stackup, thickness)?)
    }
}

#[cfg(test)]
mod tests {
    use crate::{BLANK, Board};

    #[test]
    fn a_colour_changes_nothing_else() {
        let mut board = Board::parse(BLANK).unwrap();
        let before = board.doc.write(Default::default());
        let colors = |b: &Board| b.doc.write(Default::default()).matches("(color \"Black\")").count();
        board.edit("Colour", |e| e.set_mask_color("Black")).unwrap();
        assert_eq!((board.thickness, colors(&board)), (1_600_000, 2));
        // The layers are still open.
        assert!(!super::has_chosen_stack(&board.doc));
        board.edit("Colour", |e| e.set_mask_color("White")).unwrap();
        assert_eq!(colors(&board), 2, "the letters");
        board.edit("Colour", |e| e.set_mask_color("Green")).unwrap();
        assert_eq!(colors(&board), 0);
        assert_eq!(board.doc.write(Default::default()).matches("(stackup").count(), 1);
        (0..3).for_each(|_| drop(board.undo()));
        assert_eq!(board.doc.write(Default::default()), before);
    }

    #[test]
    fn a_stack_can_be_taken_back() {
        let mut board = Board::parse(BLANK).unwrap();
        let before = board.doc.write(Default::default());
        let list = "(stackup (layer \"F.Cu\" (type \"copper\") (thickness 0.035)))";
        board.edit("Layer stack", |e| e.set_stackup(list, 1_580_000)).unwrap();
        assert_eq!(board.thickness, 1_580_000);
        let text = board.doc.write(Default::default());
        assert!(text.contains("(stackup") && text.contains("(thickness 1.58)"), "{text}");
        board.edit("Again", |e| e.set_stackup(list, 1_000_000)).unwrap();
        assert_eq!(board.doc.write(Default::default()).matches("(stackup").count(), 1);
        board.undo();
        board.undo();
        assert_eq!((board.thickness, board.doc.write(Default::default())), (1_600_000, before));
    }
}

/// What a material says about its heat, as in `Thermal prepreg 1.5 W/mK`.
pub fn conducts(material: &str) -> Option<f64> {
    let name = material.to_lowercase();
    let end = name.find("w/m").or_else(|| name.find("w/(m"))?;
    let words = name[..end].trim_end();
    let start = words.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |i| i + 1);
    words[start..].parse().ok().filter(|v| *v > 0.0)
}

/// What a board on metal has not, though KiCad always lists it: everything on the bare side.
pub const BEHIND_METAL: [Layer; 5] = [Layer::B_CU, Layer::B_MASK, Layer::B_PASTE, Layer::B_SILK, Layer::B_ADHES];

/// The sheets of one entry in the list of layers, each with its height and material.
pub fn sheets(doc: &Doc, layer: NodeId) -> Vec<(f64, String)> {
    let mut out = vec![(0.0, String::new())];
    for a in doc.args(layer).skip(1) {
        let value = || doc.arg(a, 0).map(|v| doc.text(v).into_owned()).unwrap_or_default();
        let last = out.last_mut().expect("there is one");
        match doc.head(a) {
            None if doc.raw(a) == "addsublayer" => out.push((0.0, String::new())),
            Some("thickness") => last.0 = value().parse().unwrap_or(0.0),
            Some("material") => last.1 = value(),
            _ => {}
        }
    }
    out
}
