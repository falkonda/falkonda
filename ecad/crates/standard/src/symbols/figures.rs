//! Drawings of symbols, written as words: see `figures.txt`.

use super::sign::{BODY, Fill, Point, Shape, USUAL};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Moves, turns and sizes a drawing.
#[derive(Clone, Copy)]
struct Place {
    /// Where (1, 0), (0, 1) and (0, 0) go.
    x: Point,
    y: Point,
    at: Point,
    scale: f64,
}

impl Place {
    const HERE: Place = Place { x: (1.0, 0.0), y: (0.0, 1.0), at: (0.0, 0.0), scale: 1.0 };

    fn of(self, p: Point) -> Point {
        let at = |x: f64, y: f64, o: f64| x * p.0 + y * p.1 + o;
        (at(self.x.0, self.y.0, self.at.0), at(self.x.1, self.y.1, self.at.1))
    }

    /// Whether boxes stay boxes.
    fn is_straight(self) -> bool {
        self.x.0.abs() < 1e-9 || self.x.1.abs() < 1e-9
    }

    /// `rest` is what stands behind the name of a figure.
    fn inner(self, rest: &[&str]) -> Place {
        let (mut turn, mut scale, mut mirror, mut flip) = (0.0, 1.0, 1.0, 1.0);
        for word in &rest[1..] {
            match (*word, word.strip_prefix('*')) {
                ("m", _) => mirror = -1.0,
                ("v", _) => flip = -1.0,
                (_, Some(s)) => scale = number(s),
                (t, _) => turn = number(t),
            }
        }
        let (sin, cos) = f64::to_radians(turn).sin_cos();
        let at = point(rest[0]);
        let to = |p: Point| {
            let (x, y) = (p.0 * mirror * scale, p.1 * flip * scale);
            self.of((x * cos - y * sin + at.0, x * sin + y * cos + at.1))
        };
        let (zero, x, y) = (to((0.0, 0.0)), to((1.0, 0.0)), to((0.0, 1.0)));
        Place {
            x: (x.0 - zero.0, x.1 - zero.1),
            y: (y.0 - zero.0, y.1 - zero.1),
            at: zero,
            scale: self.scale * scale,
        }
    }
}

fn number(text: &str) -> f64 {
    text.parse().unwrap_or_else(|_| panic!("{text:?} is no number"))
}

fn point(text: &str) -> Point {
    let (x, y) = text.split_once(',').unwrap_or_else(|| panic!("{text:?} is no point"));
    (number(x), number(y))
}

fn known() -> &'static HashMap<&'static str, &'static str> {
    static KNOWN: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        include_str!("figures.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|l| l.split_once('=').expect("a name and words"))
            .map(|(name, words)| (name.trim(), words.trim()))
            .collect()
    })
}

/// The drawing of these words. `is_full` fills the areas that can be filled.
pub(crate) fn draw(words: &str, is_full: bool) -> Shape {
    add(Shape::new(), words, Place::HERE, is_full)
}

fn add(mut shape: Shape, words: &str, place: Place, is_full: bool) -> Shape {
    for one in words.split(';').map(str::trim).filter(|w| !w.is_empty()) {
        let all: Vec<&str> = one.split_whitespace().collect();
        let (what, rest) = (all[0], &all[1..]);
        if let Some(name) = what.strip_prefix('@') {
            let inner = known().get(name).unwrap_or_else(|| panic!("no figure {name}"));
            shape = add(shape, inner, place.inner(rest), is_full);
            continue;
        }
        let points = || -> Vec<Point> { rest.iter().map(|p| place.of(point(p))).collect() };
        // Small symbols have thin lines.
        let body = if place.scale < 0.55 { 0.1524 } else { BODY };
        let radius = || number(rest[1]) * place.scale;
        shape = match what {
            "l" => shape.line(&points(), USUAL),
            "L" => shape.line(&points(), body),
            "b" => shape.line(&points(), 1.5 * body),
            "F" => shape.area(&points(), body, if is_full { Fill::Full } else { Fill::None }),
            "G" => shape.area(&points(), body, Fill::Part),
            "A" => shape.area(&points(), USUAL, Fill::Full),
            "R" | "P" => {
                let fill = if what == "P" { Fill::Part } else { Fill::None };
                let (a, b) = (point(rest[0]), point(rest[1]));
                if place.is_straight() {
                    shape.rect(place.of(a), place.of(b), body, fill)
                } else {
                    let around = [a, (b.0, a.1), b, (a.0, b.1), a].map(|p| place.of(p));
                    shape.area(&around, body, fill)
                }
            }
            "C" => shape.circle(place.of(point(rest[0])), radius(), body, Fill::None),
            "E" => shape.circle(place.of(point(rest[0])), radius(), body, Fill::Part),
            "O" => shape.circle(place.of(point(rest[0])), 0.254, USUAL, Fill::Full),
            "V" => shape.arc([0, 1, 2].map(|i| place.of(point(rest[i]))), body),
            "T" => {
                let n = rest.len();
                let size = number(rest[n - 1]) * place.scale;
                shape.word(&rest[..n - 2].join(" "), place.of(point(rest[n - 2])), size)
            }
            _ => panic!("{one:?} says nothing"),
        };
    }
    shape
}
