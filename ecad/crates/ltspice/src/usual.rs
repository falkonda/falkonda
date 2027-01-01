//! What LTspice's own symbols look like for people who don't have LTspice on their computer.

use crate::asy::{Drawing, Drawn, Line, Pin, Window, Words};
use crate::text::Stand;
use ecad_geom::pt;
use std::collections::HashMap;
use std::sync::LazyLock;

/// A symbol that comes with LTspice. Of some, only the letter for SPICE is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usual {
    pub drawing: Drawing,
    pub about: &'static str,
}

static ALL: LazyLock<HashMap<&'static str, Usual>> = LazyLock::new(|| all(include_str!("usual.txt")));

fn all(text: &'static str) -> HashMap<&'static str, Usual> {
    let mut out: HashMap<&str, Usual> = HashMap::new();
    let mut names: Vec<&str> = Vec::new();
    let mut now = Usual::default();
    let lines = text.lines().filter(|l| !l.starts_with('#'));
    for line in lines.chain(std::iter::once("= :  : ")) {
        let mut words = Words(line);
        let kind = words.next();
        if kind == "=" {
            for name in names.drain(..) {
                out.insert(name, now.clone());
            }
            let mut parts = line[1..].split(" : ");
            names = parts.next().unwrap_or("").split_whitespace().collect();
            let letter = parts.next().unwrap_or("").trim();
            now = Usual { about: parts.next().unwrap_or("").trim(), ..Usual::default() };
            now.drawing.attributes.push(("Prefix".to_owned(), letter.to_owned()));
            continue;
        }
        let d = &mut now.drawing;
        let mut add = |shape| d.lines.push(Line { shape, wide: false, style: 0 });
        match kind {
            "L" => {
                let mut from = words.point();
                while !words.0.trim().is_empty() {
                    let to = words.point();
                    add(Drawn::Line(from, to));
                    from = to;
                }
            }
            "R" => add(Drawn::Rect(words.point(), words.point())),
            "C" => add(Drawn::Circle(words.point(), words.point())),
            "A" => add(Drawn::Arc(words.point(), words.point(), words.point(), words.point())),
            "P" => {
                let at = pt(words.int(), words.int());
                let order = words.next().parse().ok();
                let side = Stand::read("none");
                d.pins.push(Pin { at, name: words.next().to_owned(), order, side, offset: 0, guessed: false });
            }
            "0" | "3" => {
                let (at, stand) = (words.point(), Stand::read(words.next()));
                d.windows.insert(if kind == "0" { 0 } else { 3 }, Window { at, stand, size: 2 });
            }
            "V" => d.attributes.push(("Value".to_owned(), words.rest().to_owned())),
            _ => {}
        }
    }
    out
}

/// One by its name in small letters, `opamps/opamp2`.
pub fn find(name: &str) -> Option<&'static Usual> {
    let name = name.trim_start_matches('/');
    let own = ALL.get(name);
    // All of these amplifiers look the same.
    own.or_else(|| name.starts_with("opamps/").then(|| ALL.get("opamps/opamp2"))?)
        .or_else(|| name.starts_with("comparators/").then(|| ALL.get("opamps/opamp2"))?)
}

/// The two ways in which amplifiers are drawn.
pub const AMPLIFIERS: [&str; 2] = ["opamps/opamp2", "opamps/universalopamp2"];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_are_sound() {
        assert!(ALL.len() > 60 && !ALL.contains_key(""));
        for (name, u) in ALL.iter() {
            assert!(!u.about.is_empty() && !u.drawing.attribute("Prefix").is_empty(), "{name}");
            let orders: HashSet<_> = u.drawing.pins.iter().map(|p| p.order).collect();
            let places: HashSet<_> = u.drawing.pins.iter().map(|p| p.at).collect();
            assert_eq!((orders.len(), places.len()), (u.drawing.pins.len(), u.drawing.pins.len()), "{name}");
            assert_eq!(u.drawing.pins.is_empty(), u.drawing.windows.is_empty(), "{name}");
            // Lines of digital parts can end beside a pin that is seldom used.
            let ends: HashSet<_> = u.drawing.lines.iter().flat_map(|l| match l.shape {
                Drawn::Line(a, b) => [a, b],
                _ => [pt(0, 0); 2],
            }).collect();
            let is_logic = u.drawing.attribute("Prefix") == "A" || name.contains("opamp");
            assert!(is_logic || places.iter().all(|p| ends.contains(p)), "{name}");
        }
        assert_eq!(find("opamps/lt1001").unwrap().drawing.pins.len(), 5);
        assert!(find("powerproducts/lt1054").is_none());
    }
}
