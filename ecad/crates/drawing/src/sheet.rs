//! The paper: its frame and title block, what fits on it, and the things that lie on it.

use ecad_say::Said;
use crate::changes::SheetChange;
use crate::facts::About;
use crate::pen::Pen;
use crate::plate::View;
use ecad_scene::Stand;
use serde::{Deserialize, Serialize};

pub type P2 = [f64; 2];

pub const THICK: f64 = 0.5;
pub const THIN: f64 = 0.25;
pub const HAIR: f64 = 0.13;
pub const LETTER: f64 = 2.5;
pub const LARGE: f64 = 3.5;
const LEFT: f64 = 20.0;
const EDGE: f64 = 10.0;
/// The title block.
const BLOCK: P2 = [180.0, 43.0];
pub const GAP: f64 = 8.0;

/// A4 stands and the others lie.
pub const PAPERS: [(&str, P2); 5] =
    [("A4", [210.0, 297.0]), ("A3", [420.0, 297.0]), ("A2", [594.0, 420.0]), ("A1", [841.0, 594.0]), ("A0", [1189.0, 841.0])];
/// Larger than it is, or smaller.
const SCALES: [(f64, f64); 11] = [
    (20.0, 1.0),
    (10.0, 1.0),
    (5.0, 1.0),
    (2.0, 1.0),
    (1.0, 1.0),
    (1.0, 2.0),
    (1.0, 5.0),
    (1.0, 10.0),
    (1.0, 20.0),
    (1.0, 50.0),
    (1.0, 100.0),
];

/// So much on paper for each millimetre of the board, written as `2:1`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Scale(f64, f64);

impl TryFrom<String> for Scale {
    type Error = String;

    fn try_from(text: String) -> Result<Scale, String> {
        Scale::parse(&text).ok_or(format!("{text} is no scale: write 2:1 or 1:5"))
    }
}

impl From<Scale> for String {
    fn from(s: Scale) -> String {
        s.text()
    }
}

impl Scale {
    pub const ONE: Scale = Scale(1.0, 1.0);

    pub fn parse(text: &str) -> Option<Scale> {
        let (a, b) = text.split_once(':')?;
        let one = |t: &str| t.trim().parse::<f64>().ok().filter(|v| (0.01..=1000.0).contains(v));
        Some(Scale(one(a)?, one(b)?))
    }

    pub fn factor(self) -> f64 {
        self.0 / self.1
    }

    /// For a picture that has none.
    pub const NONE: Scale = Scale(0.0, 0.0);

    pub fn text(self) -> String {
        if self == Scale::NONE {
            return "none".to_owned();
        }
        format!("{}:{}", self.0, self.1)
    }

    /// The next of the usual ones, or the same if there is none.
    pub fn next(self, is_larger: bool) -> Scale {
        let mut all = SCALES.map(|(a, b)| Scale(a, b));
        if is_larger {
            all.reverse();
        }
        let is_beyond = |s: &Scale| if is_larger { s.factor() > self.factor() * 1.001 } else { s.factor() < self.factor() * 0.999 };
        all.into_iter().find(is_beyond).unwrap_or(self)
    }

    /// The largest at which this has room, but none above `most`.
    pub fn fitting(size: P2, room: P2, most: f64) -> Scale {
        let fits = |s: &Scale| {
            s.factor() <= most && size[0] * s.factor() <= room[0] && size[1] * s.factor() <= room[1]
        };
        let last = SCALES[SCALES.len() - 1];
        SCALES.map(|(a, b)| Scale(a, b)).into_iter().find(fits).unwrap_or(Scale(last.0, last.1))
    }
}

/// A box on the paper.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Area {
    pub min: P2,
    pub max: P2,
}

impl Area {
    pub fn around(middle: P2, size: P2) -> Area {
        let end = |s: f64| [middle[0] + s * size[0] / 2.0, middle[1] + s * size[1] / 2.0];
        Area { min: end(-1.0), max: end(1.0) }
    }

    pub fn size(&self) -> P2 {
        [self.max[0] - self.min[0], self.max[1] - self.min[1]]
    }

    pub fn middle(&self) -> P2 {
        [(self.min[0] + self.max[0]) / 2.0, (self.min[1] + self.max[1]) / 2.0]
    }

    pub fn has(&self, p: P2) -> bool {
        (0..2).all(|i| p[i] >= self.min[i] && p[i] <= self.max[i])
    }

    /// Around both.
    pub fn and(&self, o: Area) -> Area {
        Area { min: [0, 1].map(|i| self.min[i].min(o.min[i])), max: [0, 1].map(|i| self.max[i].max(o.max[i])) }
    }

    pub fn grown(&self, by: f64) -> Area {
        Area { min: self.min.map(|v| v - by), max: self.max.map(|v| v + by) }
    }

    pub fn touches(&self, o: &Area) -> bool {
        (0..2).all(|i| self.min[i] < o.max[i] && o.min[i] < self.max[i])
    }

    /// Takes a strip off its right side.
    pub fn cut_right(&mut self, width: f64) -> Area {
        let x = self.max[0] - width;
        let strip = Area { min: [x, self.min[1]], max: self.max };
        self.max[0] = x - GAP;
        strip
    }
}

/// What kind of thing lies on a sheet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    View,
    Table,
    Size,
    Note,
}

/// Something on a sheet that can be moved, changed and taken off.
#[derive(Clone, Debug)]
pub struct Piece {
    pub id: String,
    /// What a person calls it.
    pub name: String,
    pub sort: Sort,
    /// A person put it there.
    pub is_added: bool,
    /// The room it takes.
    pub area: Area,
    /// Where it is, as it is kept: see [`crate::Added::at`].
    pub at: P2,
    /// For sizes, where on the paper `at` leads: the change of the place for each step of it, or `None` if it is a
    /// place on the paper as for all others.
    pub way: Option<P2>,
    /// How the board lies in it.
    pub view: Option<View>,
}

pub struct Sheet {
    pub key: String,
    pub canvas: Pen,
    pub title: String,
    pub paper: &'static str,
    pub size: P2,
    pub scale: Scale,
    pub pieces: Vec<Piece>,
    /// What is there by itself but was taken off, with its name.
    pub hidden: Vec<(String, String)>,
    /// What can't be drawn as it was asked for.
    pub doubts: Vec<Said>,
    pub change: SheetChange,
}

/// The room inside the frame, above the title block, of a paper.
pub fn room(paper: P2) -> Area {
    Area {
        min: [LEFT + GAP / 2.0, EDGE + GAP / 2.0],
        max: [paper[0] - EDGE - GAP / 2.0, paper[1] - EDGE - BLOCK[1] - GAP / 2.0],
    }
}

pub fn paper_of(name: &str) -> Option<(&'static str, P2)> {
    PAPERS.into_iter().find(|p| p.0.eq_ignore_ascii_case(name))
}

impl Sheet {
    /// A paper with its frame and title block filled in.
    pub fn new((paper, size): (&'static str, P2), title: &str, about: &About, scale: Scale, [number, count]: [usize; 2], change: &SheetChange) -> Sheet {
        let title = change.title.as_deref().unwrap_or(title);
        let mut c = Pen::default();
        let (right, bottom) = (size[0] - EDGE, size[1] - EDGE);
        c.ring(&[[LEFT, EDGE], [right, EDGE], [right, bottom], [LEFT, bottom]], THICK);
        let (x, y) = (right - BLOCK[0], bottom - BLOCK[1]);
        c.line(&[[x, bottom], [x, y], [right, y]], THICK);
        // Three rows, as on the workshop drawings of parts.
        const ROWS: [f64; 4] = [0.0, 17.0, 29.0, 43.0];
        let mut cell = |x0: f64, x1: f64, row: usize, head: &str, text: &str, height: f64| {
            let (top, bottom) = (y + ROWS[row], y + ROWS[row + 1]);
            let (x0, x1) = (x + x0, x + x1);
            c.line(&[[x0, top], [x0, bottom]], THIN);
            c.line(&[[x0, top], [x1, top]], if row == 0 { THICK } else { THIN });
            c.text(head, [x0 + 1.5, top + 2.6], Stand::left(1.8));
            let room = x1 - x0 - 3.0;
            let width = Pen::width(text, height);
            let height = if width > room { height * room / width } else { height };
            c.text(text, [x0 + 1.5, (top + bottom) / 2.0 + 1.6], Stand::left(height));
        };
        cell(0.0, 154.0, 0, "Title", &about.name, 7.0);
        cell(154.0, 180.0, 0, "Revision", &about.revision, 5.0);
        cell(0.0, 52.0, 1, about.what, &about.made_of, LARGE);
        cell(52.0, 78.0, 1, "Unit", "mm", LARGE);
        cell(78.0, 104.0, 1, "Scale", &if about.is_to_scale { scale.text() } else { "none".to_owned() }, LARGE);
        cell(104.0, 143.0, 1, "Drawn by", &about.company, LARGE);
        cell(143.0, 180.0, 1, "Date", &about.date, LARGE);
        cell(0.0, 104.0, 2, "Drawing", title, LARGE);
        cell(104.0, 143.0, 2, "Sheet", &format!("{number} / {count}"), LARGE);
        cell(143.0, 180.0, 2, "Paper", paper, LARGE);
        Sheet {
            key: change.key.clone(),
            canvas: c,
            title: title.to_owned(),
            paper,
            size,
            scale,
            pieces: Vec::new(),
            hidden: Vec::new(),
            doubts: Vec::new(),
            change: change.clone(),
        }
    }

    /// The sheet as it is, with nothing more to come.
    pub fn finish(self) -> crate::Drawing {
        let Sheet { key, canvas, title, paper, size, scale, pieces, hidden, doubts, .. } = self;
        let (scene, words) = canvas.finish();
        crate::Drawing { key, title, paper, size, scale, pieces, hidden, doubts, scene, words }
    }

    /// Draws something that is there by itself, where it would be or where a person put it.
    pub fn piece(&mut self, id: &str, name: &str, sort: Sort, at: P2, view: Option<View>, draw: impl FnOnce(&mut Sheet, P2)) {
        let own = self.change.own(id);
        if own.hidden {
            return self.hidden.push((id.to_owned(), name.to_owned()));
        }
        let at = own.at.unwrap_or(at);
        self.put(Piece { id: id.to_owned(), name: name.to_owned(), sort, is_added: false, area: Area::default(), at, way: None, view }, |s| {
            draw(s, at);
            None
        });
    }

    /// Draws something and remembers where it lies. The drawing may say which way `at` leads.
    pub fn put(&mut self, mut piece: Piece, draw: impl FnOnce(&mut Sheet) -> Option<P2>) {
        self.canvas.used = None;
        piece.way = draw(self);
        piece.area = self.canvas.used.unwrap_or(Area { min: piece.at, max: piece.at });
        self.pieces.push(piece);
    }

    pub fn view(&self, id: &str) -> Option<View> {
        self.pieces.iter().find(|p| p.id == id).and_then(|p| p.view)
    }

    /// An arrow with its tip here, that points along `way`.
    pub fn arrow(&mut self, tip: P2, [dx, dy]: P2) {
        let (long, half) = (3.0, 0.5);
        let back = [tip[0] - dx * long, tip[1] - dy * long];
        self.canvas.area(&[tip, [back[0] - dy * half, back[1] + dx * half], [back[0] + dy * half, back[1] - dx * half]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_largest_scale_that_fits() {
        let scale = |size, room| Scale::fitting(size, room, 5.0).text();
        assert_eq!(scale([10.0, 10.0], [200.0, 200.0]), "5:1");
        assert_eq!(scale([100.0, 60.0], [200.0, 200.0]), "2:1");
        assert_eq!(scale([300.0, 60.0], [200.0, 200.0]), "1:2");
        assert_eq!(scale([1e9, 60.0], [200.0, 200.0]), "1:100");
    }

    #[test]
    fn reads_scales_and_finds_the_next() {
        let of = |t: &str| Scale::parse(t).unwrap();
        assert_eq!(of("2.5:1").factor(), 2.5);
        assert_eq!([of("2:1").next(true).text(), of("3:1").next(false).text(), of("20:1").next(true).text()], ["5:1", "2:1", "20:1"]);
        assert!(Scale::parse("0:1").is_none() && Scale::parse("two").is_none());
    }
}
