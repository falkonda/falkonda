//! Where the name and the value of a part stand at each of its units.
//!
//! The format of KiCad has one place for all units of a symbol. What differs from it is kept in a
//! hidden field of the symbol, which KiCad carries along: `2 -7.62 6.35 Reference; 2 -7.62 -6.35 Value`.
//! Places are as in files of symbols: up is positive.

use crate::EditError;
use crate::values::quoted;
use ecad_geom::{Pt, format_mm, parse_mm, pt};
use ecad_sexpr::{Doc, NodeId};
use std::collections::BTreeMap;

pub const FIELD: &str = "ki_unit_places";

/// By unit and name of the field.
pub type Places = BTreeMap<(u32, String), Pt>;

fn field(doc: &Doc, symbol: NodeId) -> Option<NodeId> {
    doc.find_all(symbol, "property").find(|p| doc.arg(*p, 0).is_some_and(|a| doc.text(a) == FIELD))
}

/// What can't be read is left out.
pub fn read(doc: &Doc, symbol: NodeId) -> Places {
    let value = field(doc, symbol).and_then(|f| doc.arg(f, 1)).map(|a| doc.text(a).into_owned());
    let one = |text: &str| {
        let mut words = text.trim().splitn(4, ' ');
        let unit = words.next()?.parse().ok()?;
        let at = pt(parse_mm(words.next()?)?, parse_mm(words.next()?)?);
        Some(((unit, words.next()?.to_owned()), at))
    };
    value.unwrap_or_default().split(';').filter_map(one).collect()
}

pub fn write(doc: &mut Doc, symbol: NodeId, places: &Places) -> Result<(), EditError> {
    let one = |((unit, name), at): (&(u32, String), &Pt)| {
        format!("{unit} {} {} {name}", format_mm(at.x), format_mm(at.y))
    };
    let text = places.iter().map(one).collect::<Vec<_>>().join("; ");
    match (field(doc, symbol), places.is_empty()) {
        (Some(old), true) => {
            doc.remove(symbol, old);
        }
        (Some(old), false) => {
            if let Some(a) = doc.arg(old, 1) {
                doc.set_str(a, &text);
            }
        }
        (None, true) => {}
        (None, false) => {
            let look = "(at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes))";
            let new = doc.new_from_text(&format!("(property {} {} {look})", quoted(FIELD), quoted(&text)))?;
            match doc.find_all(symbol, "property").last() {
                Some(last) => doc.insert_after(last, new),
                None => doc.append(symbol, new),
            }
        }
    }
    Ok(())
}
