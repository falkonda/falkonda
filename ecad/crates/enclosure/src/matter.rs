//! What the case is made of.

use ecad_say::{Said, word};

/// How a material passes warmth on and how much it glows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Matter {
    pub name: &'static str,
    /// Other names for it, in small letters.
    words: &'static [&'static str],
    /// In watts for each metre and degree.
    pub passes: f64,
    /// Compared with a black body.
    pub glows: f64,
    /// Whether it conducts, and so keeps radio in.
    pub is_metal: bool,
}

const fn matter(name: &'static str, words: &'static [&'static str], passes: f64, glows: f64, is_metal: bool) -> Matter {
    Matter { name, words, passes, glows, is_metal }
}

/// What passes warmth on as a board with its copper does, in watts for each metre and degree.
pub(crate) const fn circuit(passes: f64, is_metal: bool) -> Matter {
    matter(word!("circuit board"), &[], passes, 0.9, is_metal)
}

/// Parts on a board: mostly plastic, with some metal in it.
pub(crate) const PART: Matter = matter("part", &[], 1.0, 0.9, false);

/// Values from tables of handbooks. The surface counts as much as what is under it: a bare metal case hardly glows.
/// Those with longer names come before those that they contain.
pub const ALL: [Matter; 14] = [
    matter(word!("plastic"), &["plastic", "abs", "asa", "pla", "petg", "pet", "resin", "nylon", "pa12", "pa6", "polycarbonate", "pmma", "acrylic", "polymer"], 0.2, 0.9, false),
    matter(word!("painted aluminium"), &["painted alumin", "powder coated alumin", "coated alumin"], 160.0, 0.9, true),
    matter(word!("anodised aluminium"), &["anodi", "eloxal"], 160.0, 0.8, true),
    matter(word!("bare aluminium"), &["bare alumin", "alumin", "alu"], 160.0, 0.1, true),
    matter(word!("painted steel"), &["painted steel", "powder coated steel", "coated steel"], 50.0, 0.9, true),
    matter(word!("stainless steel"), &["stainless", "inox"], 16.0, 0.2, true),
    matter(word!("bare steel"), &["bare steel", "steel", "zinc", "galvani"], 50.0, 0.25, true),
    matter(word!("brass"), &["brass"], 115.0, 0.1, true),
    matter(word!("copper"), &["copper"], 390.0, 0.1, true),
    matter(word!("glass"), &["glass", "lens"], 1.0, 0.9, false),
    matter(word!("wood"), &["wood", "plywood", "mdf"], 0.15, 0.9, false),
    matter(word!("thermal pad"), &["thermal", "gap pad", "gap filler", "heat pad"], 3.0, 0.9, false),
    matter(word!("rubber"), &["rubber", "silicone", "tpu", "gasket", "seal"], 0.2, 0.9, false),
    matter(word!("foam"), &["foam"], 0.04, 0.9, false),
];

pub const PLASTIC: Matter = ALL[0];

impl Matter {
    /// By a name that a person or a file gives.
    pub fn named(text: &str) -> Option<Matter> {
        let text = text.to_lowercase();
        let exact = ALL.iter().find(|m| m.name == text);
        // Short words only by themselves: `pla` is in `plate`.
        let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
        let has = |w: &&str| if w.len() <= 4 { words.contains(w) } else { text.contains(*w) };
        // Those that say more come first.
        exact.or_else(|| ALL.iter().find(|m| m.words.iter().any(|w| has(&w)))).copied()
    }

    /// All names, for people.
    pub fn names() -> Said {
        Said::join(ALL.iter().map(|m| Said::known(m.name)), ", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_materials_by_name() {
        let name = |t| Matter::named(t).map(|m| m.name);
        assert_eq!(name("Aluminium"), Some("bare aluminium"));
        assert_eq!(name("anodized aluminum lid"), Some("anodised aluminium"));
        assert_eq!(name("Painted steel"), Some("painted steel"));
        assert_eq!(name("PLA"), Some("plastic"));
        assert_eq!(name("face plate"), None);
        assert_eq!(name("thermal pad"), Some("thermal pad"));
        assert_eq!(name("Body1"), None);
        assert!(ALL.iter().all(|m| Matter::named(m.name) == Some(*m)));
    }
}
