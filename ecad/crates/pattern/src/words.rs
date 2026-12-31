//! A pattern as a person writes it: "ring", "rings 12 6", "grid 6 x 3 pitch 12", "along the edge 4", "row".

use std::fmt;
use std::str::FromStr;

/// The field of a symbol or footprint that says it. Equal parts with the same words make one pattern.
pub const FIELD: &str = "Pattern";

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Kind {
    /// Whatever spreads them best on this board.
    #[default]
    Auto,
    /// Nobody spreads them: each goes where it fits best.
    Free,
    /// How many are in each ring, the outer one first. Empty if that is open.
    Rings(Vec<usize>),
    /// Columns and rows, if somebody said them. In a staggered one, each second row is half a step further.
    Grid { size: Option<[usize; 2]>, is_staggered: bool },
    /// One after the other along the edge of the board, so many millimetres inside.
    Edge(Option<f64>),
    /// One line in the middle of a long board.
    Row,
    /// Each has the same share of a board of any shape.
    Even,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pattern {
    pub kind: Kind,
    /// From one to the next, in millimetres.
    pub pitch: Option<f64>,
    /// The outer ring from side to side, in millimetres.
    pub across: Option<f64>,
    /// Where the first one stands on its ring, in degrees counterclockwise from the right.
    pub starts: Option<f64>,
    /// So many degrees more than the pattern turns them.
    pub turned: Option<f64>,
    /// All lie the same way, whichever way their string runs.
    pub is_upright: bool,
}

impl Pattern {
    /// So many rings for so many parts: the outer ones hold more, as they are longer.
    pub fn in_rings(parts: usize, rings: usize) -> Kind {
        let rings = rings.clamp(1, parts.max(1));
        let weights: Vec<f64> = (1..=rings).rev().map(|k| k as f64).collect();
        let mut counts = crate::spots::shared(parts, &weights);
        counts.iter_mut().for_each(|c| *c = (*c).max(1));
        // Whoever got one too many gives it back.
        let over = counts.iter().sum::<usize>().saturating_sub(parts);
        counts[0] -= over.min(counts[0] - 1);
        Kind::Rings(counts)
    }

    /// How many parts it was counted for, if somebody counted.
    pub fn places(&self) -> Option<usize> {
        match &self.kind {
            Kind::Rings(counts) => Some(counts.iter().sum()).filter(|n| *n > 0),
            Kind::Grid { size: Some([columns, rows]), .. } => Some(columns * rows),
            _ => None,
        }
    }
}

const FILLERS: [&str; 10] = ["the", "of", "in", "a", "an", "mm", "degrees", "and", "with", "at"];

impl FromStr for Pattern {
    type Err = String;

    fn from_str(text: &str) -> Result<Pattern, String> {
        let lower = text.to_lowercase().replace([',', ';', '/', '(', ')', '°', '×', ':'], " ").replace("mm", " ");
        let words: Vec<&str> = lower.split_whitespace().filter(|w| !FILLERS.contains(w)).collect();
        let number = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok()).filter(|n| n.abs() <= 2000.0);
        let count = |i: usize| words.get(i).and_then(|w| w.parse::<usize>().ok()).filter(|n| (1..=5000).contains(n));
        let mut out = Pattern::default();
        let (mut i, mut kind) = (0, None);
        let mut say = |k: Kind| match kind.replace(k) {
            Some(_) => Err("one pattern is enough".to_owned()),
            None => Ok(()),
        };
        let mut is_staggered = false;
        while let Some(&word) = words.get(i) {
            i += 1;
            let mut value = |what: &str, least: f64| {
                let v = number(i).filter(|v| *v >= least).ok_or(format!("after \"{word}\" comes {what}"))?;
                i += 1;
                Ok::<f64, String>(v)
            };
            match word {
                "auto" | "yes" | "evenly" => say(Kind::Auto)?,
                "free" | "none" | "no" => say(Kind::Free)?,
                "pitch" | "apart" | "step" => out.pitch = Some(value("a distance in millimetres", 0.1)?),
                "across" | "diameter" => out.across = Some(value("a diameter in millimetres", 0.1)?),
                "starts" | "start" => out.starts = Some(value("an angle in degrees", -360.0)?),
                "turned" => out.turned = Some(value("an angle in degrees", -360.0)?),
                "upright" => out.is_upright = true,
                "ring" | "circle" | "rings" | "circles" => {
                    let mut counts = Vec::new();
                    while let Some(n) = count(i) {
                        counts.push(n);
                        i += 1;
                    }
                    // "ring" alone is one ring, however many are in it.
                    if counts.is_empty() && word.ends_with('g') | word.ends_with('e') {
                        counts.push(0);
                    }
                    say(Kind::Rings(counts))?;
                }
                "staggered" => is_staggered = true,
                "grid" => {
                    let mut size = None;
                    if let Some(columns) = count(i) {
                        let at = i + 1 + usize::from(words.get(i + 1) == Some(&"x"));
                        let rows = count(at).ok_or("after \"grid\" come the columns and the rows, as in \"grid 6 x 3\"")?;
                        (size, i) = (Some([columns, rows]), at + 1);
                    } else if let Some((c, r)) = words.get(i).and_then(|w| w.split_once('x')) {
                        let read = |t: &str| t.parse::<usize>().ok().filter(|n| (1..=5000).contains(n));
                        let bad = "after \"grid\" come the columns and the rows, as in \"grid 6 x 3\"";
                        (size, i) = (Some([read(c).ok_or(bad)?, read(r).ok_or(bad)?]), i + 1);
                    }
                    say(Kind::Grid { size, is_staggered: false })?;
                }
                "edge" | "outline" | "along" => {
                    if word == "along" && words.get(i).is_some_and(|w| ["edge", "outline"].contains(w)) {
                        i += 1;
                    }
                    let inset = number(i).filter(|v| *v > 0.0);
                    i += usize::from(inset.is_some());
                    say(Kind::Edge(inset))?;
                }
                "row" | "line" | "strip" => say(Kind::Row)?,
                "even" | "spread" => say(Kind::Even)?,
                _ => return Err(format!("\"{word}\" is no pattern; use ring, rings 12 6, grid 6 x 3, staggered grid, row, along the edge, even, free")),
            }
        }
        out.kind = kind.unwrap_or_default();
        if is_staggered {
            out.kind = match out.kind {
                Kind::Grid { size, .. } => Kind::Grid { size, is_staggered: true },
                Kind::Auto => Kind::Grid { size: None, is_staggered: true },
                _ => return Err("only a grid can be staggered".into()),
            };
        }
        Ok(out)
    }
}

/// Without digits that say nothing.
pub(crate) fn short(mm: f64) -> String {
    let text = format!("{mm:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut words = vec![match &self.kind {
            Kind::Auto => "auto".to_owned(),
            Kind::Free => "free".to_owned(),
            Kind::Rings(counts) if counts.is_empty() => "rings".to_owned(),
            Kind::Rings(counts) if counts[..] == [0] => "ring".to_owned(),
            Kind::Rings(counts) => {
                let counts: Vec<String> = counts.iter().map(usize::to_string).collect();
                format!("{} {}", if counts.len() == 1 { "ring" } else { "rings" }, counts.join(" "))
            }
            Kind::Grid { size, is_staggered } => {
                let name = if *is_staggered { "staggered grid" } else { "grid" };
                size.map_or(name.to_owned(), |[c, r]| format!("{name} {c} x {r}"))
            }
            Kind::Edge(inset) => inset.map_or("along edge".to_owned(), |i| format!("along edge {}", short(i))),
            Kind::Row => "row".to_owned(),
            Kind::Even => "even".to_owned(),
        }];
        let mut more = |name: &str, v: Option<f64>| words.extend(v.map(|v| format!("{name} {}", short(v))));
        more("pitch", self.pitch);
        more("across", self.across);
        more("starts", self.starts);
        more("turned", self.turned);
        words.extend(self.is_upright.then(|| "upright".to_owned()));
        f.write_str(&words.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_people_write_and_writes_it_the_same() {
        let read = |t: &str| t.parse::<Pattern>().map(|p| p.to_string());
        for (text, same) in [
            ("", "auto"),
            ("Ring", "ring"),
            ("in rings of 12, 6", "rings 12 6"),
            ("rings", "rings"),
            ("ring 24 across 44mm", "ring 24 across 44"),
            ("grid 6x3, pitch 12.5 mm", "grid 6 x 3 pitch 12.5"),
            ("a grid of 4 × 4", "grid 4 x 4"),
            ("staggered grid", "staggered grid"),
            ("along the edge, 4 mm", "along edge 4"),
            ("row turned 90° upright", "row turned 90 upright"),
            ("free", "free"),
        ] {
            assert_eq!(read(text).as_deref(), Ok(same), "{text}");
            assert_eq!(read(same).as_deref(), Ok(same));
        }
        for bad in ["ring grid", "grid 6", "pitch", "somewhere", "staggered ring", "pitch 0"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
