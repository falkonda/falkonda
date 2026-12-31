//! Tables and lists of notes.

use crate::sheet::{HAIR, LETTER, P2, THIN, Sheet};
use crate::pen::Pen;
use ecad_scene::Stand;

const ROW: f64 = 5.5;
const PAD: f64 = 1.8;

/// Rows of texts under a head.
#[derive(Clone, PartialEq, Debug)]
pub struct Table {
    pub title: String,
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    fn columns(&self) -> Vec<f64> {
        let width = |i: usize| {
            let cells = self.rows.iter().filter_map(|r| r.get(i)).map(|c| Pen::width(c, LETTER));
            cells.fold(Pen::width(&self.head[i], LETTER), f64::max) + 2.0 * PAD
        };
        (0..self.head.len()).map(width).collect()
    }

    pub fn size(&self) -> P2 {
        [self.columns().iter().sum(), ROW * (self.rows.len() as f64 + 2.0)]
    }

    /// The same in pieces that are not higher than this, each with its head. They stand beside each other.
    pub fn parts(&self, high: f64) -> Vec<Table> {
        let count = ((high / ROW).floor() as usize).saturating_sub(2).max(3);
        let one = |(i, rows): (usize, &[Vec<String>])| Table {
            title: if i == 0 { self.title.clone() } else { String::new() },
            head: self.head.clone(),
            rows: rows.to_vec(),
        };
        self.rows.chunks(count).enumerate().map(one).collect()
    }

    /// Draws it with its upper left corner here.
    pub fn draw(&self, sheet: &mut Sheet, [x, y]: P2) {
        let c = &mut sheet.canvas;
        c.text(&self.title, [x, y + ROW / 2.0], Stand::left(LETTER).bold());
        let top = y + ROW;
        let columns = self.columns();
        let (right, bottom) = (x + columns.iter().sum::<f64>(), top + ROW * (self.rows.len() as f64 + 1.0));
        for i in 0..=self.rows.len() + 1 {
            let y = top + ROW * i as f64;
            let is_strong = i <= 1 || i == self.rows.len() + 1;
            c.line(&[[x, y], [right, y]], if is_strong { THIN } else { HAIR });
        }
        let mut left = x;
        for (i, width) in columns.iter().enumerate() {
            c.line(&[[left, top], [left, bottom]], if i == 0 { THIN } else { HAIR });
            c.text(&self.head[i], [left + PAD, top + ROW / 2.0], Stand::left(LETTER));
            for (n, row) in self.rows.iter().enumerate() {
                if let Some(text) = row.get(i) {
                    c.text(text, [left + PAD, top + ROW * (n as f64 + 1.5)], Stand::left(LETTER));
                }
            }
            left += width;
        }
        c.line(&[[right, top], [right, bottom]], THIN);
    }
}

/// Text broken between its words where the room ends.
pub fn wrapped(text: &str, width: f64) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let last = lines.last_mut().expect("there is one");
        let longer = if last.is_empty() { word.to_owned() } else { format!("{last} {word}") };
        if last.is_empty() || Pen::width(&longer, LETTER) <= width {
            *last = longer;
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

/// Numbered lines, broken where the room ends.
pub struct Notes(pub Vec<String>);

pub const LINE: f64 = 4.4;
const NUMBER: f64 = 6.0;

impl Notes {
    fn lines(&self, width: f64) -> Vec<Vec<String>> {
        self.0.iter().map(|note| wrapped(note, width - NUMBER)).collect()
    }

    pub fn height(&self, width: f64) -> f64 {
        ROW + LINE * self.lines(width).iter().map(Vec::len).sum::<usize>() as f64 + self.0.len() as f64
    }

    pub fn draw(&self, sheet: &mut Sheet, [x, y]: P2, width: f64) {
        let c = &mut sheet.canvas;
        c.text("Notes", [x, y + ROW / 2.0], Stand::left(LETTER).bold());
        let mut at = y + ROW + LINE / 2.0;
        for (i, lines) in self.lines(width).iter().enumerate() {
            c.text(&format!("{}.", i + 1), [x, at], Stand::left(LETTER));
            for line in lines {
                c.text(line, [x + NUMBER, at], Stand::left(LETTER));
                at += LINE;
            }
            at += 1.0;
        }
    }
}

pub fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| (*w).to_owned()).collect()
}
