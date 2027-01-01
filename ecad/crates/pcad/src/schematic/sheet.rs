//! The frame of a sheet and the words in it.

use super::Drawer;
use super::drawing::{self, round, text};
use crate::names::plain;
use crate::tree::Node;
use ecad_geom::{Nm, Pt, pt};
use ecad_import::schematic::{Figure, Paint, Pen, Shape, Text, Turn};

/// The frame that a sheet has, or that of the whole design.
pub fn title(to: &mut Drawer) {
    let design = to.d.root.get("schematicdesign");
    let usual = design.and_then(|d| d.get("titlesheet").or_else(|| d.at(&["schdesignheader", "titlesheet"])));
    let own = to.sheet.get("titlesheet").filter(|t| t.nodes.iter().any(|n| !["isvisible", "offset"].contains(&n.name.as_str())));
    // The one of the design says whether all of them are seen.
    let Some(t) = own.or(usual).filter(|_| usual.or(own).is_some_and(|u| u.is("isvisible"))) else { return };
    let scale = t.atoms.iter().filter(|a| !a.quoted).find_map(|a| a.text.parse::<f64>().ok()).filter(|s| *s > 0.0).unwrap_or(1.0);
    let by = t.get("offset").map_or(Pt::default(), Node::point);
    let (figures, texts) = (to.to.page.figures.len(), to.to.page.texts.len());
    t.nodes.iter().for_each(|n| to.draw(n));
    let size = |v: Nm| drawing::step((f64::from(v) * scale) as Nm);
    let place = |p: Pt| round(pt(size(p.x), size(p.y)) + by);
    for f in &mut to.to.page.figures[figures..] {
        f.shape.map(place);
        if let Shape::Circle { radius, .. } = &mut f.shape {
            *radius = size(*radius);
        }
    }
    for t in &mut to.to.page.texts[texts..] {
        t.at = place(t.at);
        t.style.size = pt(size(t.style.size.x), size(t.style.size.y));
    }
    if let Some(b) = t.get("border").filter(|b| b.is("isvisible")) {
        let (w, h) = (b.length("width").unwrap_or(0), b.length("height").unwrap_or(0));
        let at = b.get("offset").map_or(Pt::default(), Node::point);
        if w > 0 && h > 0 {
            let shape = Shape::Rect { a: round(at), b: round(at + pt(w, -h)), radius: 0 };
            to.to.page.figures.push(Figure { shape, pen: Pen { width: 254_000, ..Pen::default() }, paint: Paint::None });
        }
    }
}

/// A word that the design says once for all of its sheets.
pub fn field(to: &mut Drawer, n: &Node) {
    let name = n.text(0).trim();
    let own = to.sheet.word("fieldsetref");
    let sets = || to.d.root.all("schematicdesign").flat_map(|d| d.all("schdesignheader")).flat_map(|h| h.all("designinfo")).flat_map(|i| i.all("fieldset"));
    let set = sets().find(|s| s.text(0) == own).or_else(|| sets().next());
    let value = set.into_iter().flat_map(|s| s.all("fielddef")).find(|f| f.text(0).eq_ignore_ascii_case(name)).map_or("", |f| f.text(1).trim());
    let value = match name.to_ascii_lowercase().as_str() {
        _ if !value.is_empty() => plain(value),
        "sheet number" | "current sheet" => (to.index + 1).to_string(),
        "number of sheets" | "total sheets" => to.d.sheets.len().to_string(),
        "sheet name" => plain(to.sheet.text(0)),
        _ => return,
    };
    let made: Text = text(&value, n, &to.letters(Some(n), "(Default)"), n.place(), Turn::NONE);
    to.to.page.texts.push(made);
}
