//! Libraries of footprints as text (`.d`). Their lines are those of a board in most places, but have
//! other columns.

use super::Reader;
use super::lines::{Lines, Words, number};
use crate::design::*;
use ecad_geom::Vec2;
use std::collections::HashMap;

/// The footprints, and how many could not be read.
pub fn footprints(data: &[u8]) -> (Vec<Decal>, usize) {
    let mut r = Reader {
        basic: false,
        lines: Lines::new(data),
        design: Design::default(),
        styles: false,
        fonts: true,
        tags: 0,
        nets: HashMap::new(),
        library: true,
    };
    let _head = r.lines.any();
    let mut out = Vec::new();
    let mut odd = 0;
    let mut in_step = true;
    while let Some(line) = r.lines.next() {
        match head(&line) {
            Some((name, unit, counts)) => {
                r.lines.unit = unit;
                out.push(r.footprint(name, counts));
                in_step = true;
            }
            // What is left of one that has more lines than it says.
            None if !in_step => {}
            None => {
                odd += 1;
                in_step = false;
            }
        }
    }
    (out, odd)
}

/// `name unit x y attributes labels pieces texts pins stacks layers`.
fn head(line: &str) -> Option<(String, f64, [usize; 6])> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let first = words.len().checked_sub(10)?;
    let unit = match words[first] {
        "I" => 25_400.0,
        "M" => 1_000_000.0,
        _ => return None,
    };
    let mut counts = [0; 6];
    for (to, word) in counts.iter_mut().zip(&words[first + 3..]) {
        *to = word.parse().ok()?;
    }
    (first > 0).then(|| (words[..first].join(" "), unit, counts))
}

impl Reader {
    fn footprint(&mut self, name: String, counts: [usize; 6]) -> Decal {
        let [values, labels, pieces, texts, pins, stacks] = counts;
        let mut out = Decal { name, ..Decal::default() };
        if self.lines.peek().is_some_and(|l| l.starts_with("TIMESTAMP")) {
            self.lines.next();
        }
        while out.values.len() < values
            && let Some(line) = self.lines.peek().and_then(|l| l.strip_prefix('"'))
            && let Some((key, value)) = line.split_once('"')
        {
            out.values.push((key.to_owned(), value.trim().to_owned()));
            self.lines.next();
        }
        while out.labels.len() < labels
            && let Some(label) = self.library_label()
        {
            out.labels.push(label);
        }
        out.pieces = self.pieces(pieces, Vec2::default());
        while out.texts.len() < texts
            && let Some(text) = self.library_text()
        {
            out.texts.push(text);
        }
        while out.pins.len() < pins {
            let Some(pin) = self.pin(out.pins.len() + 1) else { break };
            out.pins.push(pin);
        }
        for _ in 0..stacks {
            let Some((index, stack)) = self.stack() else { break };
            out.stacks.insert(index, stack);
        }
        out
    }

    /// The numbers that the next line begins with, and the font behind them.
    fn numbers_and_font(&mut self, least: usize) -> Option<(Vec<f64>, String)> {
        let line = self.lines.peek()?.to_owned();
        let numbers = self.lines.numbers(least)?;
        let font = line.split_once('"').map_or("", |l| l.1).trim_end_matches('"');
        Some((numbers, font.to_owned()))
    }

    /// `x y angle mirrored height width layer hold flags "font"`, then the name of the attribute.
    fn library_label(&mut self) -> Option<Label> {
        let (n, font) = self.numbers_and_font(9)?;
        let name = self.lines.raw().trim().to_owned();
        let look = self.library_look([n[0], n[1], n[2], n[4], n[5], n[3], n[7]], &font);
        let look = Text { layer: n[6] as i32, ..look };
        Some(crate::library::label(&name, look, n[8] as i32))
    }

    /// `x y angle layer height width mirrored hold drawing field "font"`, then the text.
    fn library_text(&mut self) -> Option<Text> {
        let (n, font) = self.numbers_and_font(8)?;
        let text = self.lines.raw().replace("\\n", "\n").trim_end().to_owned();
        let look = self.library_look([n[0], n[1], n[2], n[4], n[5], n[6], n[7]], &font);
        Some(Text { layer: n[3] as i32, text, ..look })
    }

    /// Place, angle, height, width, mirrored and hold.
    fn library_look(&self, n: [f64; 7], font: &str) -> Text {
        let hold = n[6] as i32;
        let along = |v: i32| match v & 15 {
            0 => Along::Start,
            1 => Along::Middle,
            _ => Along::End,
        };
        let mut out = Text {
            at: self.lines.point(n[0], n[1]),
            angle: n[2],
            height: self.lines.length(n[3]),
            width: self.lines.length(n[4]),
            mirrored: n[5] != 0.0,
            across: along(hold),
            up: along(hold >> 4),
            ..Text::default()
        };
        super::shapes::font_of(&mut out, font);
        // Names in letters of other countries come out wrong, as nothing says which ones they are.
        out.font = out.font.filter(|f| f.is_ascii());
        out
    }

    /// `PAD pin rows plated drill` and, for slots, their angle, length and offset. Then the rows.
    fn stack(&mut self) -> Option<(usize, Stack)> {
        let line = self.lines.peek()?.strip_prefix("PAD ")?.to_owned();
        self.lines.next();
        let mut w = Words::new(&line);
        let (index, rows) = (w.integer().max(0) as usize, w.integer());
        let plated = w.word() != "N";
        let drill = self.lines.length(w.number().unwrap_or_default());
        let mut out = Stack { drill, plated, ..Stack::default() };
        if let (Some(angle), Some(length), offset) = (w.number(), w.number(), w.number()) {
            let length = self.lines.length(length);
            let offset = self.lines.length(offset.unwrap_or_default());
            out.slot = (length > 0.0).then_some(Slot { angle, length, offset });
        }
        for _ in 0..rows {
            let Some(line) = self.lines.peek() else { break };
            let line = line.to_owned();
            let mut w = Words::new(&line);
            let (Some(layer), Some(size), name) = (w.number(), w.number(), w.word()) else { break };
            if name.is_empty() || number(name).is_some() {
                break;
            }
            self.lines.next();
            let n: Vec<f64> = std::iter::from_fn(|| w.number()).collect();
            let form = self.form(name, &n);
            out.rows.push(Copper { layer: layer as i32, size: self.lines.length(size), form });
        }
        Some((index, out))
    }

    fn form(&mut self, name: &str, n: &[f64]) -> Form {
        let at = |i: usize| n.get(i).copied().unwrap_or_default();
        let unit = self.lines.unit;
        match name {
            "R" => Form::Round,
            "S" => Form::Square { corner: at(0) * unit },
            "A" => Form::Ring { inner: at(0) * unit },
            "OF" | "RF" => {
                // Here the corner comes first.
                let (corner, first) = if name == "RF" { (at(0) * unit, 1) } else { (0.0, 0) };
                Form::Finger {
                    round: name == "OF",
                    angle: at(first),
                    length: at(first + 1) * unit,
                    offset: at(first + 2) * unit,
                    corner,
                }
            }
            "RT" | "ST" => Form::Thermal {
                round: name == "RT",
                angle: at(0),
                outer: at(1) * unit,
                spoke: at(2) * unit,
                spokes: at(3).clamp(0.0, 64.0) as u32,
            },
            "RA" | "SA" => Form::Anti { round: name == "RA" },
            _ => Form::Odd,
        }
    }
}
