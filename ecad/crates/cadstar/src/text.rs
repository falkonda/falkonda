//! Texts: their letters, and the fields in them.

use crate::path::{self, Frame, nm};
use crate::tree::Node;
use ecad_geom::{Angle, Nm, Pt, pt};
use ecad_import::board::{Layer, Text};
use std::collections::HashMap;

/// How high capitals are for the height of a letter's room.
const CAPITAL: f64 = 0.8;

/// How a kind of text looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Letters {
    pub pen: Nm,
    /// Width and height of a capital.
    pub size: Pt,
    /// `None` for the letters made of lines.
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
}

impl Default for Letters {
    fn default() -> Letters {
        Letters { pen: 150_000, size: pt(1_000_000, 1_000_000), font: None, bold: false, italic: false }
    }
}

/// All kinds of texts by their ids.
pub fn letters(codes: &Node) -> HashMap<String, Letters> {
    codes.all("TEXTCODE").map(|c| (c.text(0).to_owned(), one(c))).collect()
}

fn one(c: &Node) -> Letters {
    let (pen, high) = (nm(c.int(2)), nm(c.int(3)).max(10_000));
    // A width of nothing is the usual one of a font.
    let wide = match nm(c.int(4)) {
        w if w > 0 => w,
        _ => high,
    };
    let of = |v: Nm| (f64::from(v) * CAPITAL).round() as Nm;
    let font = c.get("FONT");
    let modifiers = font.map_or(0, |f| f.int(1));
    Letters {
        pen: pen.clamp(1_000, (of(high.min(wide)) / 4).max(1_000)),
        size: pt(of(wide), of(high)),
        font: font.map(|f| f.text(0).to_owned()).filter(|f| !f.is_empty()),
        bold: modifiers >= 600,
        italic: font.is_some_and(|f| f.has("ITALIC")),
    }
}

/// What stands for something that the program knows, such as `<@DATE1/2/2020@>`.
const KNOWN: [(&str, &str); 14] = [
    ("SHEET_NUMBER", "${#}"),
    ("SHEET_NAME", "${SHEETNAME}"),
    ("NUM_OF_SHEETS", "${##}"),
    ("DESIGN TITLE", ""),
    ("SHORT_JOBNAME", ""),
    ("LONG_JOBNAME", ""),
    ("DATE", ""),
    ("TIME", ""),
    ("DISTANCE", ""),
    ("UNITS SHORT", ""),
    ("UNITS ABBREV", ""),
    ("VARIANT_NAME", ""),
    ("VARIANT_DESCRIPTION", ""),
    ("REG_USER", ""),
];

/// A text as one reads it.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<@") {
        out.push_str(&rest[..at]);
        let inside = &rest[at + 2..];
        let Some(end) = inside.find("@>") else {
            rest = &rest[at..];
            break;
        };
        out.push_str(&field(&inside[..end]));
        rest = &inside[end + 2..];
    }
    out.push_str(rest);
    out.replace('\r', "")
}

fn field(f: &str) -> String {
    if let Some(link) = f.strip_prefix("HYPERLINK").or_else(|| f.strip_prefix("FROM_FILE")) {
        // The address in quotes, and what is shown.
        return link.rsplit('"').next().unwrap_or_default().to_owned();
    }
    for (name, ours) in KNOWN {
        if let Some(value) = f.strip_prefix(name) {
            return if ours.is_empty() { value.trim().to_owned() } else { ours.to_owned() };
        }
    }
    f.to_owned()
}

/// The addresses that a text links to.
pub fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("<@HYPERLINK\"").skip(1).filter_map(|t| t.split('"').next())
}

/// A text of the board or of a part. Names have `~{...}` in ours where `~` stands.
pub fn text(words: &str, n: &Node, code: &Letters, frame: Frame, version: i64, layer: Layer) -> Text {
    let (h_align, v_align) = path::alignment(n);
    let angle: Angle = path::angle(n, version);
    Text {
        angle,
        size: code.size,
        thickness: Some(code.pen),
        bold: code.bold,
        italic: code.italic,
        mirror: n.has("MIRROR"),
        font: code.font.clone(),
        h_align,
        v_align,
        ..Text::new(plain(&ecad_import::letters::plain(words)), frame.of(n), layer)
    }
}
