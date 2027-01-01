//! Words in a filled box, as beside plugs on boards for hobbyists, and codes that a phone reads.

use crate::{Art, Frame, FINEST, Shapes, Unread};
use ecad_barcode::{Kind, Pattern, encode};
use ecad_geom::{Nm, pt};
use ecad_poly::PolySet;
use std::fmt::Write;

/// The ends of the box around a label.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum End {
    #[default]
    Round,
    Square,
    /// Leads somewhere, such as to a pin.
    Pointed,
}

/// Words, and what is around them.
#[derive(Clone, PartialEq, Debug)]
pub struct Label {
    pub text: String,
    /// Left and right end of the box. `None` is only the words.
    pub ends: Option<[End; 2]>,
    /// The name of a font of this computer. Empty takes one without serifs.
    pub font: String,
    pub bold: bool,
}

/// Height of the letters in the drawing.
const SIZE: f64 = 100.0;

impl Label {
    pub fn new(text: &str) -> Label {
        Label { text: text.to_owned(), ends: Some([End::Round; 2]), font: String::new(), bold: true }
    }

    /// As art whose width follows from its height: `art.shape()` says how both go together.
    pub fn art(&self) -> Result<Art, Unread> {
        let safe = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        let lines: Vec<&str> = self.text.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            return Err(Unread::Empty);
        }
        let font = if self.font.is_empty() { "Inter, Arial, Helvetica, Liberation Sans, DejaVu Sans, sans-serif".to_owned() } else { format!("{}, sans-serif", safe(&self.font)) };
        let words = |color: &str, [x, y]: [f64; 2]| {
            let mut out = String::new();
            for (i, line) in lines.iter().enumerate() {
                let y = y + i as f64 * SIZE * 1.15;
                let weight = if self.bold { 700 } else { 400 };
                _ = write!(out, "<text x=\"{x}\" y=\"{y}\" fill=\"{color}\" text-anchor=\"middle\" font-family=\"{font}\" font-weight=\"{weight}\" font-size=\"{SIZE}\">{}</text>", safe(line.trim()));
            }
            out
        };
        let page = |inner: &str, [w, h]: [f64; 2]| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\">{inner}</svg>");
        // The words alone say how large the box has to be. Their page has room for the longest ones.
        let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
        let room = [(longest + 4.0) * SIZE * 1.4, (lines.len() as f64 + 2.0) * SIZE * 1.3];
        let start = [room[0] / 2.0, SIZE * 1.5];
        let alone = Art::read(page(&words("black", start), room).as_bytes())?;
        let Some(ends) = self.ends else { return Ok(alone) };
        let inner = alone.size();
        // Letters without anything below the line sit in the middle of the box, whatever the others do.
        let high = lines.len() as f64 * SIZE * 1.15 + SIZE * 0.2;
        let long = inner[0] + SIZE * 0.7;
        let reach = |e: End| if e == End::Square { 0.0 } else { high / if e == End::Round { 4.0 } else { 2.0 } };
        let [left, right] = ends.map(reach);
        let whole = left + long + right;
        let (a, b) = (left, left + long);
        let mut way = format!("M{a} 0 L{b} 0");
        way += &match ends[1] {
            End::Round => format!(" A{r} {r} 0 0 1 {b} {high}", r = high / 2.0),
            End::Pointed => format!(" L{whole} {} L{b} {high}", high / 2.0),
            End::Square => format!(" L{b} {high}"),
        };
        way += &format!(" L{a} {high}");
        way += &match ends[0] {
            End::Round => format!(" A{r} {r} 0 0 1 {a} 0", r = high / 2.0),
            End::Pointed => format!(" L0 {} Z", high / 2.0),
            End::Square => " Z".to_owned(),
        };
        // Round ends reach half the height out, of which the words may use half.
        let out = ends.map(|e| if e == End::Round { high / 2.0 } else { reach(e) });
        let shift = out[0] - left;
        let inside = words("white", [shift + left + long / 2.0, SIZE * 0.96]);
        let box_of = format!("<path transform=\"translate({shift} 0)\" fill=\"black\" d=\"{way}\"/>");
        Art::read(page(&(box_of + &inside), [shift + left + long + out[1], high]).as_bytes())
    }
}

/// The cells of a code, and how much stays free around them.
pub(crate) struct Cells {
    pattern: Pattern,
    pub wide: usize,
    pub high: usize,
    /// At the sides, and above and below.
    pub quiet: [usize; 2],
}

impl Cells {
    pub fn of(kind: Kind, text: &str) -> Option<Cells> {
        let pattern = encode(kind, text)?;
        let (wide, rows) = (pattern.width, pattern.dark.len() / pattern.width);
        // Codes made of bars have one row and get a height.
        let (high, quiet) = match kind {
            _ if rows == 1 => ((wide / 4).max(12), [10, 10]),
            Kind::DataMatrix | Kind::MicroQr(_) => (rows, [2, 2]),
            _ => (rows, [4, 4]),
        };
        Some(Cells { pattern, wide, high, quiet })
    }

    pub fn whole(&self) -> [f64; 2] {
        [(self.wide + 2 * self.quiet[0]) as f64, (self.high + 2 * self.quiet[1]) as f64]
    }
}

/// A code of dark and light cells. On a dark board the light ones are printed, with the frame that phones need around it;
/// on a light board the dark ones. `None` if this kind can't hold the text.
pub fn code(kind: Kind, text: &str, width: Nm, on_dark: bool) -> Option<Shapes> {
    let cells = Cells::of(kind, text)?;
    let (whole, [side, above]) = (cells.whole(), cells.quiet);
    let frame = Frame::new(whole, width);
    let block = |x: [usize; 2], y: [usize; 2]| {
        let (a, b) = (frame.at(x[0] as f64, y[0] as f64), frame.at(x[1] as f64, y[1] as f64));
        vec![a, pt(b.x, a.y), b, pt(a.x, b.y)]
    };
    let is_bars = cells.pattern.dark.len() == cells.wide;
    let mut print = PolySet::new();
    for b in cells.pattern.blocks() {
        let y = if is_bars { [above, above + cells.high] } else { [b.y.0 + above, b.y.1 + above] };
        print.push(block([b.x.0 + side, b.x.1 + side], y));
    }
    if on_dark {
        let mut all = PolySet::from(block([0, whole[0] as usize], [0, whole[1] as usize]));
        all.subtract(&print);
        print = all;
    } else {
        print.simplify();
    }
    Some(Shapes { print, ..Shapes::default() })
}

/// How wide a code has to be so that the factory prints its cells and a phone reads them.
pub fn least_width(kind: Kind, text: &str) -> Option<Nm> {
    Some(ecad_geom::round(Cells::of(kind, text)?.whole()[0] * f64::from(FINEST) * 2.0))
}
