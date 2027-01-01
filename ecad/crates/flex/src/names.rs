//! The names of rule areas that stand for something flexible, such as "Bend 1: 90° up, radius 2 mm".
//! People may write them by hand in KiCad, so what can be left out has a usual value.

use ecad_say::{Said, Word, say, word};
use ecad_geom::{Nm, format_mm, parse_mm};
use std::fmt;

/// What a stiffener is made of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Material {
    #[default]
    Fr4,
    Polyimide,
    Steel,
    Aluminium,
}

impl Material {
    pub const ALL: [Material; 4] = [Material::Fr4, Material::Polyimide, Material::Steel, Material::Aluminium];

    pub fn name(self) -> &'static str {
        match self {
            Material::Fr4 => "FR4",
            Material::Polyimide => word!("Polyimide"),
            Material::Steel => word!("Steel"),
            Material::Aluminium => word!("Aluminium"),
        }
    }

    /// The same inside of a sentence.
    pub fn in_words(self) -> &'static str {
        match self {
            Material::Fr4 => "FR4",
            Material::Polyimide => word!("polyimide"),
            Material::Steel => word!("steel"),
            Material::Aluminium => word!("aluminium"),
        }
    }

    pub fn from_name(name: &str) -> Option<Material> {
        Some(match name.to_lowercase().as_str() {
            "fr4" | "fr-4" => Material::Fr4,
            "polyimide" | "pi" | "kapton" => Material::Polyimide,
            "steel" | "stainless" => Material::Steel,
            "aluminium" | "aluminum" => Material::Aluminium,
            _ => return None,
        })
    }

    /// What usually is in stock, in nanometres: jlcpcb.com/capabilities/flex-pcb-capabilities, December 2026.
    pub fn sizes(self) -> &'static [Nm] {
        match self {
            Material::Fr4 => &[100_000, 200_000, 400_000, 600_000, 800_000, 1_000_000, 1_200_000, 1_600_000],
            Material::Polyimide => &[100_000, 125_000, 150_000, 175_000, 200_000, 225_000, 250_000],
            Material::Steel | Material::Aluminium => &[100_000, 200_000, 300_000],
        }
    }
}

/// How a bend is made.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Way {
    /// In degrees. Above zero if what moves comes up towards who looks at the front, below if it goes down.
    pub angle: f64,
    /// On the inside of the bend. `None` for the smallest that is good.
    pub radius: Option<Nm>,
    /// Bends again and again while the product is used, and not only once when it is put together.
    pub moves: bool,
    /// Areas of copper over it become crossed lines, which bend better.
    pub is_hatched: bool,
}

impl Default for Way {
    fn default() -> Way {
        Way { angle: 90.0, radius: None, moves: false, is_hatched: false }
    }
}

/// What a rule area stands for.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Meaning {
    /// With crossed lines in place of solid copper, or not.
    Area(bool),
    Bend(Way),
    Stiffener(Material, Nm),
    /// Made by [`crate::settle`] around the place where an area goes over into the rigid board.
    Edge(Free),
}

/// What has to stay away from where rigid becomes flexible.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Free {
    Vias,
    Copper,
}

impl Free {
    pub(crate) const ALL: [Free; 2] = [Free::Vias, Free::Copper];

    fn name(self) -> &'static str {
        match self {
            Free::Vias => "no vias",
            Free::Copper => "no copper",
        }
    }
}

/// Reads the name of a rule area: its number, and what it is.
pub(crate) fn read(name: &str) -> Option<(u32, Meaning)> {
    let lower = name.trim().to_lowercase();
    let (title, rest) = lower.split_once(':').unwrap_or((&lower, ""));
    let mut title = title.split_whitespace();
    let (kind, number) = (title.next()?, title.next()?.parse().ok()?);
    let is_edge = match title.next() {
        None => false,
        Some("edge") if kind == "flex" && title.next().is_none() => true,
        Some(_) => return None,
    };
    let words = || rest.split([' ', ',', ';']).filter(|w| !w.is_empty());
    Some((number, match kind {
        "flex" if is_edge => Meaning::Edge(Free::ALL.into_iter().find(|f| rest.trim() == f.name())?),
        "flex" => Meaning::Area(words().any(|w| w == HATCHED)),
        "bend" => Meaning::Bend(way(words())),
        "stiffener" => {
            let material = words().find_map(Material::from_name).unwrap_or_default();
            let length = words().find_map(|w| parse_mm(w.trim_end_matches("mm"))).filter(|l| *l > 0);
            Meaning::Stiffener(material, length.unwrap_or(400_000))
        }
        _ => return None,
    }))
}

/// What a rule area of this name is, and what it does. `None` for any other.
pub fn explain(name: &str) -> Option<(Said, &'static str)> {
    let (number, meaning) = read(name)?;
    Some(match meaning {
        Meaning::Area(_) => (
            say!("Flexible part {number}"),
            word!("Only film and the copper layers that go on are here, so the board bends. The layers named here end at its edge."),
        ),
        Meaning::Bend(way) => (Said::name(format!("Bend {number}: {way}")), word!("The board is folded here. Tracks go straight over it, and holes and parts stay away.")),
        Meaning::Stiffener(material, thickness) => (
            say!("Stiffener {number}: {} {} mm", Word(material.name()), format_mm(thickness)),
            word!("A plate that is glued to the film, so that it does not bend where parts are soldered."),
        ),
        Meaning::Edge(Free::Vias) => (
            say!("Edge of a flexible part"),
            word!("Holes this near to where the rigid board ends crack when it is bent."),
        ),
        Meaning::Edge(Free::Copper) => (
            say!("Edge of a flexible part"),
            word!("The layers that end here have to keep their copper back a little."),
        ),
    })
}

/// The same in as few words as a heading has room for: what it is, and which one.
pub fn heading(name: &str) -> Option<(&'static str, String)> {
    let (number, meaning) = read(name)?;
    let (kind, title) = match meaning {
        Meaning::Area(_) => (word!("Flexible part"), "Flex"),
        Meaning::Bend(_) => (word!("Bend of the board"), "Bend"),
        Meaning::Stiffener(..) => (word!("Plate on the film"), "Stiffener"),
        Meaning::Edge(_) => (word!("Kept up to date by the program"), "Edge of Flex"),
    };
    Some((kind, format!("{title} {number}")))
}

/// Whether a rule area of this name makes a part of a rigid board flexible.
pub fn is_area(name: &str) -> bool {
    matches!(read(name), Some((_, Meaning::Area(_))))
}

/// Whether it is one of those around a flexible part that the program draws and keeps up to date by itself.
pub fn is_edge(name: &str) -> bool {
    matches!(read(name), Some((_, Meaning::Edge(_))))
}

fn way<'a>(words: impl Iterator<Item = &'a str>) -> Way {
    let mut out = Way::default();
    let (mut is_down, mut is_radius) = (false, false);
    for w in words {
        match w {
            "up" => is_down = false,
            "down" => is_down = true,
            "radius" | "r" => is_radius = true,
            "moves" | "moving" | "dynamic" => out.moves = true,
            HATCHED => out.is_hatched = true,
            "mm" | "degrees" | "deg" => {}
            _ if is_radius => {
                out.radius = parse_mm(w.trim_end_matches("mm")).filter(|r| *r > 0);
                is_radius = false;
            }
            _ => {
                let number = w.trim_end_matches("°").trim_end_matches("deg").parse::<f64>().ok();
                if let Some(a) = number.filter(|a| a.abs() > 0.0 && a.abs() <= MOST_ANGLE) {
                    out.angle = a;
                }
            }
        }
    }
    if is_down {
        out.angle = -out.angle.abs();
    }
    out
}

/// More than a half turn has to be made of two bends.
pub const MOST_ANGLE: f64 = 180.0;

impl fmt::Display for Way {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}° {}", (self.angle.abs() * 100.0).round() / 100.0, if self.angle < 0.0 { "down" } else { "up" })?;
        if let Some(r) = self.radius {
            write!(f, ", radius {} mm", format_mm(r))?;
        }
        if self.moves {
            write!(f, ", moves")?;
        }
        if self.is_hatched { write!(f, ", {HATCHED} copper") } else { Ok(()) }
    }
}

/// The name that says it.
pub(crate) fn write(number: u32, meaning: &Meaning) -> String {
    match meaning {
        Meaning::Area(false) => format!("Flex {number}"),
        Meaning::Area(true) => format!("Flex {number}: {HATCHED} copper"),
        Meaning::Bend(way) => format!("Bend {number}: {way}"),
        Meaning::Stiffener(material, thickness) => {
            format!("Stiffener {number}: {} {} mm", material.name(), format_mm(*thickness))
        }
        Meaning::Edge(free) => format!("Flex {number} edge: {}", free.name()),
    }
}

/// How crossed lines of copper are asked for in a name.
const HATCHED: &str = "hatched";

/// The name of an area of crossed lines that [`crate::settle`] makes for a bend or for a flexible part.
pub(crate) fn hatched_name(is_bend: bool, number: u32) -> String {
    format!("{} {number} copper: {HATCHED}", if is_bend { "Bend" } else { "Flex" })
}

/// Whether an area of copper of this name is one of those that the program makes where a board bends, and keeps up to
/// date by itself.
pub fn is_hatched(name: &str) -> bool {
    let mut words = name.split_whitespace();
    let is_it = matches!(words.next(), Some("Bend" | "Flex")) && words.next().is_some_and(|n| n.parse::<u32>().is_ok());
    is_it && words.next() == Some("copper:") && words.next() == Some(HATCHED) && words.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_as_they_are_written() {
        let bend = |angle, radius, moves| Meaning::Bend(Way { angle, radius, moves, is_hatched: moves });
        for m in [
            Meaning::Area(false),
            Meaning::Area(true),
            Meaning::Edge(Free::Vias),
            Meaning::Edge(Free::Copper),
            bend(90.0, Some(2_000_000), false),
            bend(-45.5, Some(1_250_000), true),
            bend(180.0, None, false),
            Meaning::Stiffener(Material::Polyimide, 225_000),
            Meaning::Stiffener(Material::Fr4, 400_000),
        ] {
            let name = write(7, &m);
            assert_eq!(read(&name), Some((7, m)), "{name}");
        }
        assert_eq!(write(1, &bend(-90.0, Some(2_000_000), true)), "Bend 1: 90° down, radius 2 mm, moves, hatched copper");
    }

    #[test]
    fn people_may_write_less() {
        let way = |name: &str| match read(name) {
            Some((_, Meaning::Bend(w))) => w,
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(way("bend 3"), Way::default());
        assert_eq!(way("Bend 3: down").angle, -90.0);
        assert_eq!(way("Bend 3: 120 deg, r 1.5mm"), Way { angle: 120.0, radius: Some(1_500_000), ..Way::default() });
        assert_eq!(read("Stiffener 2"), Some((2, Meaning::Stiffener(Material::Fr4, 400_000))));
        // Names that people give their own areas are left alone.
        for name in ["", "Flex", "Flex connector", "Flexible 1", "Bend", "Flex 1 edge", "Flex 1 side: no vias", "max 5 mm", "Flex 1 edge: no parts"] {
            assert_eq!(read(name), None, "{name}");
        }
    }
}
