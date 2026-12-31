//! Writes files of symbols.

use crate::draw::mm;
use ecad_sexpr::{Doc, Style};
use std::fmt::Write;

pub(crate) type Point = (f64, f64);

/// The distance of pins, on the grid of schematics.
pub(crate) const STEP: f64 = 2.54;
/// The line around a part.
pub(crate) const BODY: f64 = 0.254;
/// As thin as the settings of the schematic say.
pub(crate) const USUAL: f64 = 0.0;

/// Lines and areas of a symbol.
#[derive(Clone, Default)]
pub(crate) struct Shape(String);

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Fill {
    None,
    /// In the colour of the line.
    Full,
    /// In the light colour of parts.
    Part,
}

impl Fill {
    fn word(self) -> &'static str {
        match self {
            Fill::None => "none",
            Fill::Full => "outline",
            Fill::Part => "background",
        }
    }
}

impl Shape {
    pub fn new() -> Shape {
        Shape::default()
    }

    fn end(mut self, width: f64, fill: Fill) -> Shape {
        let _ = write!(
            self.0,
            "(stroke (width {}) (type default)) (fill (type {})))",
            mm(width),
            fill.word()
        );
        self
    }

    /// Through all these points.
    pub fn line(self, points: &[Point], width: f64) -> Shape {
        self.area(points, width, Fill::None)
    }

    pub fn area(mut self, points: &[Point], width: f64, fill: Fill) -> Shape {
        self.0.push_str("(polyline (pts");
        for &(x, y) in points {
            let _ = write!(self.0, " (xy {} {})", mm(x), mm(y));
        }
        self.0.push(')');
        self.end(width, fill)
    }

    pub fn rect(mut self, a: Point, b: Point, width: f64, fill: Fill) -> Shape {
        let _ = write!(
            self.0,
            "(rectangle (start {} {}) (end {} {})",
            mm(a.0),
            mm(a.1),
            mm(b.0),
            mm(b.1)
        );
        self.end(width, fill)
    }

    pub fn circle(mut self, at: Point, radius: f64, width: f64, fill: Fill) -> Shape {
        let _ =
            write!(self.0, "(circle (center {} {}) (radius {})", mm(at.0), mm(at.1), mm(radius));
        self.end(width, fill)
    }

    /// From the first point through the second to the third.
    pub fn arc(mut self, [a, b, c]: [Point; 3], width: f64) -> Shape {
        let p = |p: Point| format!("{} {}", mm(p.0), mm(p.1));
        let _ = write!(self.0, "(arc (start {}) (mid {}) (end {})", p(a), p(b), p(c));
        self.end(width, Fill::None)
    }

    pub fn word(mut self, text: &str, at: Point, size: f64) -> Shape {
        let (x, y, size) = (mm(at.0), mm(at.1), mm(size));
        let _ = write!(
            self.0,
            "(text \"{text}\" (at {x} {y} 0) (effects (font (size {size} {size}))))"
        );
        self
    }
}

/// A pin. `at` is where wires go, `turn` the way from there to the part, in degrees.
#[derive(Clone)]
pub(crate) struct Leg {
    pub kind: &'static str,
    pub at: Point,
    pub turn: u32,
    pub length: f64,
    pub name: String,
    pub number: String,
}

/// How pins say their names and numbers.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tell {
    /// Only the numbers, or nothing of both.
    Numbers,
    Nothing,
}

pub(crate) struct Sign {
    pub name: String,
    pub reference: &'static str,
    pub about: String,
    pub keywords: &'static str,
    /// Which footprints fit it, with `*` and `?`.
    pub filters: &'static str,
    pub tell: Tell,
    /// A supply: it names the net at its pin.
    pub is_power: bool,
    /// Where the reference and the value stand. `None` hides it.
    pub texts: [Option<(Point, &'static str)>; 2],
    pub shape: Shape,
    pub legs: Vec<Leg>,
}

impl Sign {
    pub fn file(&self) -> (String, String) {
        let name = self.name.replace('/', "{slash}").replace(':', "{colon}");
        let mut out =
            format!("(kicad_symbol_lib (version 20241209) (generator \"ecad\") (symbol \"{name}\"");
        if self.is_power {
            out.push_str("(power)");
        }
        out.push_str(match self.tell {
            Tell::Numbers => "(pin_names (offset 1.016) (hide yes))",
            Tell::Nothing => "(pin_numbers (hide yes)) (pin_names (offset 0) (hide yes))",
        });
        out.push_str("(exclude_from_sim no) (in_bom yes) (on_board yes)");
        let [reference, value] = self.texts;
        let fields = [
            ("Reference", self.reference, reference),
            ("Value", &self.name, value),
            ("Footprint", "", None),
            ("Datasheet", "", None),
            ("Description", &self.about, None),
            ("ki_keywords", self.keywords, None),
            ("ki_fp_filters", self.filters, None),
        ];
        for (field, text, place) in fields {
            if field == "ki_fp_filters" && text.is_empty() {
                continue;
            }
            let ((x, y), justify) = place.unwrap_or(((0.0, 0.0), "hidden"));
            let _ = write!(
                out,
                "(property \"{field}\" \"{text}\" (at {} {} 0) (effects (font (size 1.27 1.27))",
                mm(x),
                mm(y)
            );
            match justify {
                "" => {}
                "hidden" => out.push_str("(hide yes)"),
                side => {
                    let _ = write!(out, "(justify {side})");
                }
            }
            out.push_str("))");
        }
        let _ = write!(out, "(symbol \"{name}_0_1\" {}) (symbol \"{name}_1_1\"", self.shape.0);
        for l in &self.legs {
            let _ = write!(
                out,
                "(pin {} line (at {} {} {}) (length {}) (name \"{}\" (effects (font (size 1.27 1.27)))) \
                 (number \"{}\" (effects (font (size 1.27 1.27)))))",
                l.kind,
                mm(l.at.0),
                mm(l.at.1),
                l.turn,
                mm(l.length),
                l.name,
                l.number
            );
        }
        out.push_str(")))");
        let text = Doc::parse(out).expect("written above").write(Style::Normal);
        (self.name.clone(), text)
    }
}
