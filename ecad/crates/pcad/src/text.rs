//! How texts look.

use crate::shape;
use crate::tree::Node;
use ecad_geom::{Nm, Pt, pt};
use ecad_import::board::{Layer, Text};
use std::collections::HashMap;

/// How high and wide capitals are, for the height of the letters made of lines.
const LINES: (f64, f64) = (0.66, 0.66);
/// The same for fonts of Windows, whose height is that of a whole line.
const FONT: (f64, f64) = (0.62, 0.62);

/// How the texts of a style look.
#[derive(Clone, Debug, PartialEq)]
pub struct Letters {
    pub pen: Nm,
    pub size: Pt,
    /// `None` for the letters made of lines.
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
}

impl Default for Letters {
    fn default() -> Letters {
        Letters { pen: 254_000, size: pt(1_778_000, 1_778_000), font: None, bold: false, italic: false }
    }
}

/// All styles by their names.
pub fn letters(root: &Node) -> HashMap<String, Letters> {
    let all = root.all("library").flat_map(|l| l.all("textstyledef"));
    all.map(|s| (s.text(0).to_owned(), one(s))).collect()
}

fn one(s: &Node) -> Letters {
    let is_font = |f: &&Node| f.word("fonttype").eq_ignore_ascii_case("truetype");
    let fonts: Vec<&Node> = s.all("font").collect();
    let only = fonts.iter().all(is_font);
    let shown = if s.has("textstyledisplayttype") { s.is("textstyledisplayttype") } else { only };
    let find = |wanted: bool| fonts.iter().rev().find(|f| is_font(f) == wanted).copied();
    let Some(f) = find(shown).or(find(!shown)) else { return Letters::default() };
    let shown = is_font(&f);
    let high = f64::from(f.length("fontheight").unwrap_or(2_540_000).max(10_000));
    let (h, w) = if shown { FONT } else { LINES };
    let size = pt((high * w).round() as Nm, (high * h).round() as Nm);
    let pen = f.length("strokewidth").unwrap_or(0).max(0);
    let pen = if pen == 0 { size.y / 8 } else { pen };
    Letters {
        pen: pen.clamp(1_000, (size.y / 3).max(1_000)),
        size,
        font: Some(f.word("fontface").trim().to_owned()).filter(|n| shown && !n.is_empty()),
        bold: shown && f.get("fontweight").is_some_and(|w| w.int(0) >= 600),
        italic: shown && f.is("fontitalic"),
    }
}

/// A text or an attribute as it is shown, with the words given.
pub fn text(words: &str, n: &Node, at: Pt, letters: &Letters, layer: Layer) -> Text {
    let (h_align, v_align) = shape::alignment(n);
    Text {
        angle: shape::angle(n),
        size: letters.size,
        thickness: Some(letters.pen),
        bold: letters.bold,
        italic: letters.italic,
        mirror: n.is("isflipped"),
        font: letters.font.clone(),
        h_align,
        v_align,
        ..Text::new(words, at, layer)
    }
}
