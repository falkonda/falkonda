//! What the sheets of a board are made of, and how the board lies on the glass in them.

use crate::write::{number, stackup};
use ecad_board::{Board, Edit, EditError, Layer, has_chosen_stack, set_stackup};
use ecad_geom::{Nm, Pt, Rect, format_mm};
use ecad_shape::closed::board_area;
use ecad_sexpr::{Doc, Kind, NodeId};
use ecad_signal::material::{Cloth, Foil, Laminate};

/// A material to build a board of. What is `None` stays as it is.
#[derive(Clone, Copy, Default, Debug)]
pub struct Material {
    pub laminate: Option<&'static Laminate>,
    /// The glass in all sheets that are thin enough for one or two cloths of it.
    pub cloth: Option<&'static Cloth>,
    pub foil: Option<&'static Foil>,
}

/// Values at this frequency are what tools for impedances ask for.
const HERTZ: f64 = 1e10;
/// Thicker cores are made of thick glass, in millimetres.
const THIN: f64 = 0.26;

fn written(doc: &Doc, node: NodeId, out: &mut String) {
    let children: Vec<NodeId> = doc.children(node).collect();
    if children.is_empty() {
        let quote = if doc.kind(node) == Kind::Str { "\"" } else { "" };
        out.extend([quote, doc.raw(node), quote]);
        return;
    }
    out.push('(');
    for (i, c) in children.into_iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        written(doc, c, out);
    }
    out.push(')');
}

impl Material {
    /// Such as `FR408HR 1080 hvlp`.
    fn name(&self, old: &str, height: f64) -> String {
        let is_cloth = |w: &&str| Cloth::named(w).is_some_and(|c| c.name == *w);
        let is_foil = |w: &&str| Foil::named(w).is_some();
        let words = || old.split_whitespace();
        let mut out: Vec<&str> = match self.laminate {
            Some(l) => vec![l.name],
            None => words().filter(|w| !is_cloth(w) && !is_foil(w)).collect(),
        };
        let own = words().find(is_cloth);
        out.extend(self.cloth.filter(|_| height <= THIN).map(|c| c.name).or(own));
        out.extend(self.foil.map(|f| f.name).or(words().find(is_foil)));
        out.join(" ")
    }
}

/// The list of materials of a board with another material in all sheets between its copper, for
/// [`ecad_board::Edit::set_stackup`]. A board that does not say how it is built gets a usual stack first. `None` if no
/// stack is known for so many layers.
pub fn with_material(board: &Board, new: &Material) -> Option<(String, Nm)> {
    let mut doc = board.doc.clone();
    let mut thickness = board.thickness;
    if !has_chosen_stack(&doc) {
        let (text, high) = stackup(&doc, &crate::usual(board)?);
        set_stackup(&mut doc, &text, high).ok()?;
        thickness = high;
    }
    let list = doc.find(doc.find(doc.root(), "setup")?, "stackup")?;
    let layers: Vec<NodeId> = doc.find_all(list, "layer").collect();
    for layer in layers {
        let name = doc.text(doc.arg(layer, 0)?).into_owned();
        if Layer::from_name(&name).is_some_and(|l| l.name() == name) {
            continue;
        }
        // Several sheets follow each other, with a word in between.
        let nodes: Vec<NodeId> = doc.args(layer).collect();
        for sheet in nodes.split(|&n| doc.children(n).next().is_none() && doc.text(n) == "addsublayer").map(<[_]>::to_vec).collect::<Vec<_>>() {
            let find = |doc: &Doc, name: &str| sheet.iter().copied().find(|&n| doc.head(n) == Some(name));
            let Some(thick) = find(&doc, "thickness") else { continue };
            let height: f64 = doc.arg(thick, 0).and_then(|a| doc.text(a).parse().ok()).unwrap_or(0.0);
            let old = find(&doc, "material").and_then(|m| doc.arg(m, 0)).map(|a| doc.text(a).into_owned());
            let mut words = vec![("material", ecad_sexpr::escape(&new.name(old.as_deref().unwrap_or("FR4"), height)).into_owned())];
            if let Some(l) = new.laminate {
                let at = l.at(HERTZ);
                words.push(("epsilon_r", number(at.permittivity)));
                words.push(("loss_tangent", number(at.loss)));
            }
            let mut last = thick;
            for (name, value) in words {
                let node = doc.new_from_text(&if name == "material" { format!("({name} \"{value}\")") } else { format!("({name} {value})") }).ok()?;
                match find(&doc, name) {
                    Some(old) => {
                        doc.insert_after(old, node);
                        doc.remove(layer, old);
                    }
                    None => doc.insert_after(last, node),
                }
                last = node;
            }
        }
    }
    let mut out = String::new();
    written(&doc, list, &mut out);
    Some((out, thickness))
}

/// What a remark for the factory begins with that wants the board turned on its production panel.
const TURN: &str = "Rotate artwork on the production panel by ";

/// By how many degrees the factory is to turn the board against the glass, and the remark that says so.
pub fn turned(board: &Board) -> Option<(f64, NodeId)> {
    board.texts.iter().find_map(|t| {
        let angle = t.text.strip_prefix(TURN)?.split_whitespace().next()?.parse().ok()?;
        Some((angle, t.node))
    })
}

/// Writes that remark beside the board, on a layer for comments, or takes it off if the angle is 0.
pub fn turn(e: &mut Edit, angle: f64) -> Result<(), EditError> {
    if let Some((_, old)) = turned(e.board()) {
        e.delete(&[old])?;
    }
    if angle == 0.0 {
        return Ok(());
    }
    let area = board_area(e.board(), 10_000).area;
    let outline = if area.is_empty() { Rect { min: Pt { x: 0, y: 0 }, max: Pt { x: 0, y: 0 } } } else { area.bounds() };
    let (x, y) = (format_mm(outline.min.x), format_mm(outline.max.y + 4_000_000));
    let words = format!("{TURN}{angle} degrees against the glass weave, for the fast pairs");
    e.add(&format!("(gr_text \"{words}\" (at {x} {y} 0) (layer \"Cmts.User\") (effects (font (size 1 1) (thickness 0.15)) (justify left)))"))?;
    Ok(())
}
