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
pub(crate) struct Shape {
    text: String,
    /// The points it goes through.
    points: Vec<Point>,
    /// Another way to draw the same part, with its pins: a NAND is an OR of inverted inputs too.
    pub second: Option<Box<(Shape, Vec<Leg>)>>,
}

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

    /// The lowest and the highest place in both directions.
    pub fn bounds(&self) -> (Point, Point) {
        let mut out = (self.points[0], self.points[0]);
        for p in &self.points {
            out.0 = (out.0.0.min(p.0), out.0.1.min(p.1));
            out.1 = (out.1.0.max(p.0), out.1.1.max(p.1));
        }
        out
    }

    fn end(mut self, width: f64, fill: Fill) -> Shape {
        let _ = write!(
            self.text,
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
        self.text.push_str("(polyline (pts");
        self.points.extend(points);
        for &(x, y) in points {
            let _ = write!(self.text, " (xy {} {})", mm(x), mm(y));
        }
        self.text.push(')');
        self.end(width, fill)
    }

    pub fn rect(mut self, a: Point, b: Point, width: f64, fill: Fill) -> Shape {
        self.points.extend([a, b]);
        let _ = write!(
            self.text,
            "(rectangle (start {} {}) (end {} {})",
            mm(a.0),
            mm(a.1),
            mm(b.0),
            mm(b.1)
        );
        self.end(width, fill)
    }

    pub fn circle(mut self, at: Point, radius: f64, width: f64, fill: Fill) -> Shape {
        self.points.extend([(at.0 - radius, at.1 - radius), (at.0 + radius, at.1 + radius)]);
        let _ =
            write!(self.text, "(circle (center {} {}) (radius {})", mm(at.0), mm(at.1), mm(radius));
        self.end(width, fill)
    }

    /// From the first point through the second to the third.
    pub fn arc(mut self, [a, b, c]: [Point; 3], width: f64) -> Shape {
        self.points.extend([a, b, c]);
        let p = |p: Point| format!("{} {}", mm(p.0), mm(p.1));
        let _ = write!(self.text, "(arc (start {}) (mid {}) (end {})", p(a), p(b), p(c));
        self.end(width, Fill::None)
    }

    pub fn word(mut self, text: &str, at: Point, size: f64) -> Shape {
        let half = size / 2.0;
        self.points.extend([(at.0, at.1 - half), (at.0, at.1 + half)]);
        let (x, y, size) = (mm(at.0), mm(at.1), mm(size));
        let _ = write!(
            self.text,
            "(text \"{text}\" (at {x} {y} 0) (effects (font (size {size} {size}))))"
        );
        self
    }
}

/// A pin. `at` is where wires go, `turn` the way from there to the part, in degrees.
#[derive(Clone)]
pub(crate) struct Leg {
    pub kind: &'static str,
    /// How it is drawn: `line`, `inverted`, `clock` and so on.
    pub look: &'static str,
    pub at: Point,
    pub turn: u32,
    pub length: f64,
    pub name: String,
    pub number: String,
    /// How large the name is written.
    pub size: f64,
    /// It lies on another one that is seen.
    pub is_hidden: bool,
    /// What else the pin can be.
    pub others: Vec<Other>,
}

/// A name that a pin can have instead of its own, with its kind and look.
pub(crate) type Other = (&'static str, &'static str, &'static str);

impl Leg {
    fn write(&self, out: &mut String) {
        let other = |(name, kind, look): &Other| format!(" (alternate \"{name}\" {kind} {look})");
        let others: String = self.others.iter().map(other).collect();
        let _ = write!(
            out,
            "(pin {} {} (at {} {} {}) (length {}){} (name \"{}\" (effects (font (size {size} {size})))) \
             (number \"{}\" (effects (font (size 1.27 1.27)))){})",
            self.kind,
            self.look,
            mm(self.at.0),
            mm(self.at.1),
            self.turn,
            mm(self.length),
            if self.is_hidden { " (hide yes)" } else { "" },
            self.name,
            self.number,
            others,
            size = mm(self.size),
        );
    }
}

/// How pins say their names and numbers.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tell {
    /// Only the numbers, only the names, both or nothing.
    Numbers,
    Names,
    All,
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
    /// The footprint it goes with, as `Library:Name`, and its data sheet.
    pub footprint: String,
    pub sheet: &'static str,
    /// What the sheet says in numbers. The simulation and the checks read it.
    pub figures: String,
    /// The parts in its case are not all alike, so that one can't stand for another.
    pub is_locked: bool,
    /// Only copper: nobody buys it.
    pub is_drawn: bool,
    /// Nothing for the board, and nothing for the simulation.
    pub is_apart: bool,
    pub is_dead: bool,
    pub shape: Shape,
    pub legs: Vec<Leg>,
    /// How it is simulated, for what only a simulation knows: `Device=V; Pins=1=+ 2=-`. `Value` is its value.
    pub simulated: &'static str,
    /// The second part of several in one case and those after it, each with a place of its own on the schematic.
    pub others: Vec<(Shape, Vec<Leg>)>,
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
            Tell::Names => "(pin_numbers (hide yes)) (pin_names (offset 0))",
            Tell::All => "(pin_names (offset 1.016))",
            Tell::Nothing => "(pin_numbers (hide yes)) (pin_names (offset 0) (hide yes))",
        });
        let bought = if self.is_drawn { "no" } else { "yes" };
        let [placed, dead] = [!self.is_apart, self.is_dead].map(|is| if is { "yes" } else { "no" });
        let _ = write!(out, "(exclude_from_sim {dead}) (in_bom {bought}) (on_board {placed})");
        let [reference, value] = self.texts;
        let simulated: Vec<(&str, String)> = self
            .simulated
            .split("; ")
            .filter_map(|f| f.split_once('='))
            .map(|(k, v)| (k, v.replace('"', "\\\"")))
            .collect();
        let own_value = simulated.iter().find(|f| f.0 == "Value").map_or(&self.name, |f| &f.1);
        let fields = [
            ("Reference", self.reference, reference),
            ("Value", own_value, value),
            ("Footprint", &self.footprint, None),
            ("Datasheet", self.sheet, None),
            ("Description", &self.about, None),
            ("Figures", &self.figures, None),
            ("ki_keywords", self.keywords, None),
            ("ki_fp_filters", self.filters, None),
        ];
        for (field, text, place) in fields {
            if ["ki_fp_filters", "Figures"].contains(&field) && text.is_empty() {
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
        for (field, text) in simulated.iter().filter(|f| f.0 != "Value") {
            let _ = write!(
                out,
                "(property \"Sim.{field}\" \"{text}\" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))"
            );
        }
        if self.is_locked {
            out.push_str("(property \"ki_locked\" \"\" (at 0 0 0) (effects (font (size 1.27 1.27)) (hide yes)))");
        }
        let single = [(&self.shape, &self.legs)];
        let others = self.others.iter().map(|(shape, legs)| (shape, legs));
        let has_second = single.into_iter().chain(others.clone()).any(|u| u.0.second.is_some());
        if self.others.is_empty() && !has_second {
            let _ = write!(out, "(symbol \"{name}_0_1\" {})", self.shape.text);
            let _ = write!(out, "(symbol \"{name}_1_1\"");
            self.legs.iter().for_each(|l| l.write(&mut out));
            out.push(')');
        } else {
            for (i, (shape, legs)) in single.into_iter().chain(others).enumerate() {
                // What has one look only belongs to both ways.
                let style = u8::from(!has_second || shape.second.is_some());
                let second = shape.second.iter().map(|s| (2, &s.0, &s.1));
                for (style, shape, legs) in [(style, shape, legs)].into_iter().chain(second) {
                    let _ = write!(out, "(symbol \"{name}_{}_{style}\" {}", i + 1, shape.text);
                    legs.iter().for_each(|l| l.write(&mut out));
                    out.push(')');
                }
            }
        }
        out.push_str("))");
        let text = Doc::parse(out).expect("written above").write(Style::Normal);
        (self.name.clone(), text)
    }
}
