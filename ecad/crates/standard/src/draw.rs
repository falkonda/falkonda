//! Writes footprint files.

use ecad_sexpr::{Doc, Style};
use std::fmt::Write;

pub(crate) type Point = (f64, f64);

/// Between the part and others.
pub(crate) const ROOM: f64 = 0.25;

/// Six digits are nanometres.
pub(crate) fn mm(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

pub(crate) struct Page {
    text: String,
}

impl Page {
    /// `top` and `bottom` are where the free room ends, for the texts beside it.
    pub fn new(name: &str, about: &str, tags: &str, middle: f64, ends: [f64; 2]) -> Page {
        let attr = "exclude_from_pos_files exclude_from_bom";
        Page::with(attr, name, about, tags, middle, 1.0, ends)
    }

    /// For holes that are no part: nothing is printed beside them.
    pub fn silent(name: &str, about: &str, tags: &str, ends: [f64; 2]) -> Page {
        let attr = "board_only exclude_from_pos_files exclude_from_bom dnp";
        let mut page = Page::with(attr, name, about, tags, 0.0, 0.5, ends);
        let printed = "(layer \"F.SilkS\") ";
        page.text = page.text.replacen(printed, &format!("{printed}(hide yes) "), 1);
        page
    }

    /// For pads that solder is meant to join.
    pub fn bridge(name: &str, about: &str, tags: &str, ends: [f64; 2]) -> Page {
        let attr = "exclude_from_pos_files exclude_from_bom allow_soldermask_bridges";
        Page::with(attr, name, about, tags, 0.0, 0.5, ends)
    }

    /// The same for something that is bought and soldered through the board.
    pub fn part(name: &str, about: &str, tags: &str, middle: f64, ends: [f64; 2]) -> Page {
        Page::with("through_hole", name, about, tags, middle, 1.0, ends)
    }

    /// For a part that is soldered to the surface. `inside` is the size of the text in its body.
    pub fn flat(name: &str, about: &str, tags: &str, inside: f64, ends: [f64; 2]) -> Page {
        Page::with("smd", name, about, tags, 0.0, inside, ends)
    }

    /// The same, where the middle of the part is not at 0.
    pub fn flat_at(name: &str, about: &str, tags: &str, middle: f64, ends: [f64; 2]) -> Page {
        Page::with("smd", name, about, tags, middle, 1.0, ends)
    }

    fn with(
        attr: &str,
        name: &str,
        about: &str,
        tags: &str,
        middle: f64,
        inside: f64,
        [top, bottom]: [f64; 2],
    ) -> Page {
        let mut text = format!(
            "(footprint \"{name}\" (version 20240108) (generator \"ecad\") (generator_version \"8.0\") \
             (layer \"F.Cu\") (descr \"{about}\") (tags \"{tags}\") \
             (attr {attr})"
        );
        for (what, y, size, layer) in [
            ("property \"Reference\" \"REF**\"".to_owned(), top - 0.7, 1.0, "F.SilkS"),
            (format!("property \"Value\" \"{name}\""), bottom + 0.7, 1.0, "F.Fab"),
            ("fp_text user \"${REFERENCE}\"".to_owned(), (top + bottom) / 2.0, inside, "F.Fab"),
        ] {
            let (x, y, size, thick) = (mm(middle), mm(y), mm(size), mm(0.15 * size));
            let _ = write!(
                text,
                "({what} (at {x} {y} 0) (layer \"{layer}\") \
                 (effects (font (size {size} {size}) (thickness {thick}))))"
            );
        }
        Page { text }
    }

    pub fn add(&mut self, text: &str) {
        self.text.push_str(text);
    }

    pub fn line(&mut self, a: Point, b: Point, width: f64, layer: &str) {
        let _ = write!(
            self.text,
            "(fp_line (start {} {}) (end {} {}) (stroke (width {width}) (type solid)) (layer \"{layer}\"))",
            mm(a.0),
            mm(a.1),
            mm(b.0),
            mm(b.1)
        );
    }

    /// Lines from corner to corner, and back to the first.
    pub fn shape(&mut self, corners: &[Point], width: f64, layer: &str) {
        for (i, &a) in corners.iter().enumerate() {
            self.line(a, corners[(i + 1) % corners.len()], width, layer);
        }
    }

    /// The area between corners.
    pub fn fill(&mut self, corners: &[Point], layer: &str) {
        self.text.push_str("(fp_poly (pts");
        for (x, y) in corners {
            let _ = write!(self.text, " (xy {} {})", mm(*x), mm(*y));
        }
        let _ = write!(
            self.text,
            ") (stroke (width 0.12) (type solid)) (fill solid) (layer \"{layer}\"))"
        );
    }

    /// A circle, or what a slot is: two half circles with straight lines between them. `more` is how
    /// far the middles of the two are apart.
    pub fn round(&mut self, radius: f64, more: f64, layer: &str, width: f64) {
        let stroke = format!("(stroke (width {}) (type solid))", mm(width));
        if more == 0.0 {
            let r = mm(radius);
            let _ = write!(
                self.text,
                "(fp_circle (center 0 0) (end {r} 0) {stroke} (fill none) (layer \"{layer}\"))"
            );
            return;
        }
        let (r, x) = (radius, more / 2.0);
        for side in [-1.0, 1.0] {
            let line = |a: Point, b: Point| {
                format!("(start {} {}) (end {} {})", mm(a.0), mm(a.1), mm(b.0), mm(b.1))
            };
            let (x, y) = (side * x, side * r);
            let edge = line((-x, -y), (x, -y));
            let _ = write!(self.text, "(fp_line {edge} {stroke} (layer \"{layer}\"))");
            let _ = write!(
                self.text,
                "(fp_arc (start {0} {1}) (mid {2} 0) (end {0} {3}) {stroke} (layer \"{layer}\"))",
                mm(x),
                mm(-y),
                mm(x + y),
                mm(y),
            );
        }
    }

    pub fn write(mut self) -> String {
        self.text.push(')');
        let doc = Doc::parse(self.text).expect("brackets are in pairs");
        doc.write(Style::Normal)
    }
}

/// A file of `ecad-package` under another name, with another description and a 3D body.
pub(crate) fn renamed(text: &str, name: [&str; 2], about: [&str; 2], model: &str) -> String {
    let quoted = |t: &str| format!("\"{t}\"");
    let text = text.replace(&quoted(about[0]), &quoted(about[1]));
    let text = text.replace(&quoted(name[0]), &quoted(name[1]));
    let end = text.rfind(')').expect("it is a file with brackets");
    let doc = Doc::parse(format!("{}{model})", &text[..end])).expect("brackets are in pairs");
    doc.write(Style::Normal)
}

/// Number 1 at the left and number 2 at the right, from `inner` to `outer`, with round corners.
pub(crate) fn two_pads(inner: f64, outer: f64, wide: f64) -> String {
    let long = outer - inner;
    let round = f64::min(0.25 / long.min(wide), 0.25);
    let mut out = String::new();
    for (number, side) in [("1", -1.0), ("2", 1.0)] {
        let _ = write!(
            out,
            "(pad \"{number}\" smd roundrect (at {} 0) (size {} {}) \
             (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (roundrect_rratio {}))",
            mm(side * (inner + outer) / 2.0),
            mm(long),
            mm(wide),
            mm(round)
        );
    }
    out
}

/// How much longer pads get for soldering by hand, where the tip of the iron needs room.
pub(crate) const BY_HAND: f64 = 1.0;

/// The same footprint with pads that reach further out to the left and right, for soldering by hand. What
/// lies outside of the pads goes out with them. It has to be a file with a line for each point and size.
pub(crate) fn longer(text: &str) -> String {
    let numbers = |line: &str, head: &str| -> Option<[f64; 2]> {
        let rest = line.trim_start().strip_prefix(head)?;
        let mut all = rest.trim_end_matches(')').split(' ').map(str::parse);
        Some([all.next()?.ok()?, all.next()?.ok()?])
    };
    let (mut is_pad, mut edge, mut at) = (false, 0.0, [0.0; 2]);
    for line in text.lines() {
        is_pad = line.trim_start().starts_with("(pad ") || is_pad && !line.contains("(layers");
        if let Some(place) = numbers(line, "(at ").filter(|_| is_pad) {
            at = place;
        } else if let Some(size) = numbers(line, "(size ").filter(|_| is_pad) {
            edge = f64::max(edge, at[0].abs() + size[0] / 2.0);
        }
    }
    let mut out = String::new();
    for line in text.lines() {
        is_pad = line.trim_start().starts_with("(pad ") || is_pad && !line.contains("(layers");
        let is_moved = |x: f64| if x.abs() > edge { x + x.signum() * BY_HAND } else { x };
        let mut new = None;
        for head in ["(at ", "(size ", "(start ", "(end ", "(xy "] {
            let Some([x, y]) = numbers(line, head) else { continue };
            let x = match head {
                "(at " if is_pad => x + x.signum() * BY_HAND / 2.0,
                "(size " if is_pad => x + BY_HAND,
                "(at " | "(size " => break,
                _ => is_moved(x),
            };
            let tabs = &line[..line.len() - line.trim_start().len()];
            new = Some(format!("{tabs}{head}{} {})", mm(x), mm(y)));
        }
        out += new.as_deref().unwrap_or(line);
        out.push('\n');
    }
    out
}
