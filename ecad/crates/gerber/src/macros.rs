//! Shapes that a Gerber file describes itself: aperture macros.

use ecad_say::{Said, say};
use crate::model::Shape;
use ecad_geom::{Angle, Geometry, Nm, Pt, Vec2, pt, round};
use ecad_import::outline::stroke;
use ecad_poly::{PolySet, Polygon, Ring};
use std::collections::HashMap;

/// Corners of an outline. More than any real one has.
const MOST_CORNERS: usize = 100_000;
const DEEPEST: usize = 64;

/// The words of a macro as they are in the file.
#[derive(Clone, Debug, Default)]
pub struct Macro {
    statements: Vec<Statement>,
}

#[derive(Clone, Debug)]
enum Statement {
    /// `$4=$1x0.5`
    Set(usize, Sum),
    /// The number of the kind, and what follows it.
    Draw(u32, Vec<Sum>),
}

#[derive(Clone, Debug)]
enum Sum {
    Number(f64),
    Variable(usize),
    Minus(Box<Sum>),
    Both(char, Box<Sum>, Box<Sum>),
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn sum(&mut self) -> Option<Sum> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let mut all = self.product()?;
        while let Some(sign @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            all = Sum::Both(sign as char, Box::new(all), Box::new(self.product()?));
        }
        self.depth -= 1;
        Some(all)
    }

    fn product(&mut self) -> Option<Sum> {
        let mut all = self.one()?;
        while let Some(sign @ (b'x' | b'X' | b'/')) = self.peek() {
            self.at += 1;
            let sign = if sign == b'/' { '/' } else { 'x' };
            all = Sum::Both(sign, Box::new(all), Box::new(self.one()?));
        }
        Some(all)
    }

    fn one(&mut self) -> Option<Sum> {
        match self.peek()? {
            b'(' => {
                self.at += 1;
                let sum = self.sum()?;
                (self.peek()? == b')').then(|| self.at += 1)?;
                Some(sum)
            }
            sign @ (b'-' | b'+') => {
                self.at += 1;
                self.depth += 1;
                let one = if self.depth > DEEPEST { None } else { self.one() }?;
                self.depth -= 1;
                Some(if sign == b'-' { Sum::Minus(Box::new(one)) } else { one })
            }
            b'$' => {
                self.at += 1;
                Some(Sum::Variable(self.digits(false)?.parse().ok()?))
            }
            _ => Some(Sum::Number(self.digits(true)?.parse().ok()?)),
        }
    }

    fn digits(&mut self, point: bool) -> Option<&str> {
        self.peek()?;
        let start = self.at;
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_digit() || (point && *c == b'.')) {
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at]).ok().filter(|t| !t.is_empty())
    }
}

fn read_sum(text: &str) -> Option<Sum> {
    let mut r = Reader { text: text.as_bytes(), at: 0, depth: 0 };
    let sum = r.sum()?;
    // Some programs leave a comma or a sign at the end.
    r.peek().is_none().then_some(sum)
}

impl Sum {
    fn value(&self, known: &HashMap<usize, f64>) -> f64 {
        match self {
            Sum::Number(n) => *n,
            // One that nobody has set is zero.
            Sum::Variable(n) => known.get(n).copied().unwrap_or(0.0),
            Sum::Minus(s) => -s.value(known),
            Sum::Both(sign, a, b) => {
                let (a, b) = (a.value(known), b.value(known));
                match sign {
                    '+' => a + b,
                    '-' => a - b,
                    '/' if b == 0.0 => 0.0,
                    '/' => a / b,
                    _ => a * b,
                }
            }
        }
    }
}

/// What was drawn, as far as it helps to recognise a simple shape.
#[derive(Default)]
struct Seen {
    circles: Vec<(Pt, Nm)>,
    /// Ends and width.
    lines: Vec<(Vec2, Vec2, f64)>,
    corners: Vec<Ring>,
    has_other: bool,
}

impl Macro {
    /// The statements between the name and the end, each without its star.
    pub fn read<'a>(statements: impl Iterator<Item = &'a str>) -> Result<Macro, Said> {
        let mut out = Macro::default();
        for s in statements {
            let s = s.trim();
            if s.is_empty() || s == "0" || s.starts_with("0 ") || s.starts_with("0,") {
                continue;
            }
            let wrong = || say!("a macro has “{}”, which is no shape", s.chars().take(40).collect::<String>());
            if let Some((name, sum)) = s.strip_prefix('$').and_then(|s| s.split_once('=')) {
                let name = name.trim().parse().map_err(|_| wrong())?;
                out.statements.push(Statement::Set(name, read_sum(sum).ok_or_else(wrong)?));
                continue;
            }
            let mut parts = s.split(',');
            let kind = parts.next().and_then(|k| k.trim().parse().ok());
            // A remark without a space after its zero.
            let Some(kind) = kind else {
                if s.starts_with('0') {
                    continue;
                }
                return Err(wrong());
            };
            let filled = parts.filter(|p| !p.trim().is_empty());
            let sums: Option<Vec<Sum>> = filled.map(read_sum).collect();
            out.statements.push(Statement::Draw(kind, sums.ok_or_else(wrong)?));
        }
        Ok(out)
    }

    /// The shape for these values. `unit` is the length of 1 in nanometres.
    pub fn shape(&self, values: &[f64], unit: f64) -> Result<Shape, Said> {
        let mut known: HashMap<usize, f64> = (1..).zip(values.iter().copied()).collect();
        let mut all = PolySet::new();
        let mut seen = Seen::default();
        for s in &self.statements {
            let (kind, sums) = match s {
                Statement::Set(name, sum) => {
                    let value = sum.value(&known);
                    known.insert(*name, value);
                    continue;
                }
                Statement::Draw(kind, sums) => (*kind, sums),
            };
            let v: Vec<f64> = sums.iter().map(|s| s.value(&known)).collect();
            let (mut area, dark) = draw(kind, &v, unit, &mut seen)?;
            area.simplify();
            if dark {
                all.union(&area);
            } else {
                seen.has_other = true;
                all.subtract(&area);
            }
        }
        Ok(simple(&seen, &all).unwrap_or(Shape::Free(all)))
    }
}

/// A place in the macro as one of ours, turned around the origin.
/// Half a metre. Anything larger comes from damaged numbers, and is left out later on.
pub const LARGEST: f64 = 500_000_000.0;

fn place(x: f64, y: f64, turn: f64) -> Vec2 {
    Vec2::new(x, -y).rotated(Angle(turn))
}

fn draw(kind: u32, v: &[f64], unit: f64, seen: &mut Seen) -> Result<(PolySet, bool), Said> {
    let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
    let mm = |i: usize| (at(i) * unit).clamp(-LARGEST, LARGEST);
    let least = match kind {
        1 => 4,
        2 | 20 => 6,
        21 | 22 | 5 => 5,
        4 => 4,
        6 | 7 => 5,
        n => return Err(say!("a macro has a shape of the unknown kind {n}")),
    };
    if v.len() < least {
        return Err(say!("a macro has a shape without all of its numbers"));
    }
    let dark = !matches!(kind, 1 | 2 | 20 | 21 | 22 | 4 | 5) || at(0) != 0.0;
    let area = match kind {
        1 => {
            let (center, d) = (place(mm(2), mm(3), at(4)).round(), round(mm(1)));
            seen.circles.push((center, d));
            if d <= 0 { PolySet::new() } else { stroke(&Geometry::Line(center, center), d) }
        }
        2 | 20 => {
            let (width, turn) = (mm(1), at(6));
            let (a, b) = (place(mm(2), mm(3), turn), place(mm(4), mm(5), turn));
            seen.lines.push((a, b, width));
            bar(a, b, width)
        }
        21 | 22 => {
            let (w, h, turn) = (mm(1), mm(2), at(5));
            let (x, y) = if kind == 21 { (mm(3), mm(4)) } else { (mm(3) + w / 2.0, mm(4) + h / 2.0) };
            let (a, b) = (place(x - w / 2.0, y, turn), place(x + w / 2.0, y, turn));
            seen.lines.push((a, b, h));
            bar(a, b, h)
        }
        4 => {
            let n = at(1);
            if !(1.0..=MOST_CORNERS as f64).contains(&n) || v.len() < 2 + 2 * (n as usize + 1) {
                return Err(say!("a macro has an outline without all of its corners"));
            }
            let n = n as usize;
            let turn = at(2 + 2 * (n + 1));
            let mut ring: Ring = (0..=n).map(|i| place(mm(2 + 2 * i), mm(3 + 2 * i), turn).round()).collect();
            if ring.first() == ring.last() {
                ring.pop();
            }
            ring.dedup();
            seen.corners.push(ring.clone());
            if ring.len() < 3 { PolySet::new() } else { PolySet::from(ring) }
        }
        5 => {
            let n = (at(1) as usize).clamp(3, 12);
            seen.has_other = true;
            let r = mm(4) / 2.0;
            let corner = |i: usize| {
                let a = (i as f64 * 360.0 / n as f64).to_radians();
                place(mm(2) + r * a.cos(), mm(3) + r * a.sin(), at(5)).round()
            };
            PolySet::from((0..n).map(corner).collect::<Ring>())
        }
        6 => {
            seen.has_other = true;
            target(v, unit)
        }
        _ => {
            seen.has_other = true;
            let (center, turn) = ((mm(0), mm(1)), at(5));
            let (outer, inner, gap) = (mm(2), mm(3), mm(4));
            let middle = place(center.0, center.1, turn).round();
            let mut all = disc(middle, outer);
            all.subtract(&disc(middle, inner));
            let reach = outer;
            let across = [(reach, 0.0), (0.0, reach)];
            for (x, y) in across {
                let ends = [-1.0, 1.0].map(|s| place(center.0 + s * x, center.1 + s * y, turn));
                all.subtract(&bar(ends[0], ends[1], gap));
            }
            all
        }
    };
    Ok((area, dark))
}

fn disc(center: Pt, diameter: f64) -> PolySet {
    let d = round(diameter);
    if d <= 0 { PolySet::new() } else { stroke(&Geometry::Line(center, center), d) }
}

/// A line with square ends that do not go beyond its own.
pub fn bar(a: Vec2, b: Vec2, width: f64) -> PolySet {
    let way = b - a;
    let long = way.length();
    if long <= 0.0 || width <= 0.0 {
        return PolySet::new();
    }
    let side = Vec2::new(-way.y, way.x).scaled(width / 2.0 / long);
    PolySet::from(vec![(a + side).round(), (b + side).round(), (b - side).round(), (a - side).round()])
}

/// Rings around a cross, to line films up.
fn target(v: &[f64], unit: f64) -> PolySet {
    let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
    let mm = |i: usize| (at(i) * unit).clamp(-LARGEST, LARGEST);
    let turn = at(8);
    let center = place(mm(0), mm(1), turn);
    let (mut size, line, gap) = (mm(2), mm(3), mm(4));
    let mut all = PolySet::new();
    for _ in 0..(at(5).clamp(0.0, 100.0) as usize) {
        if size <= 0.0 {
            break;
        }
        let mut ring = disc(center.round(), size);
        ring.subtract(&disc(center.round(), size - 2.0 * line));
        all.union(&ring);
        size -= 2.0 * (line + gap);
    }
    let (thick, long) = (mm(6), mm(7));
    for (x, y) in [(long / 2.0, 0.0), (0.0, long / 2.0)] {
        let [a, b] = [-1.0, 1.0].map(|s| place(mm(0) + s * x, mm(1) + s * y, turn));
        all.union(&bar(a, b, thick));
    }
    all
}

/// Whether two areas are the same but for rounding and curves.
fn same(a: &PolySet, b: &PolySet) -> bool {
    let mut other = a.clone();
    other.xor(b);
    let around: f64 = a.rings().flat_map(|r| ecad_poly::edges(r)).map(|e| e.a.distance(e.b)).sum();
    // As if every edge was off by this much.
    other.area() <= around * 1_500.0
}

/// A turned rectangle from its corners: size, turn and middle.
fn rect(c: &[Pt]) -> Option<(Pt, f64, Vec2)> {
    let [a, b, c, d] = c else { return None };
    let v = |p: &Pt| p.vec();
    let middle = (v(a) + v(b) + v(c) + v(d)).scaled(0.25);
    let (one, two) = (v(b) - v(a), v(d) - v(a));
    let (w, h) = (one.length(), two.length());
    let near = |x: Vec2, y: Vec2| (x - y).length() <= 6.0;
    if w < 1.0 || h < 1.0 || (one.dot(two) / w / h).abs() * w.max(h) > 6.0 || !near(v(c) - v(d), one) {
        return None;
    }
    let (turn, stands) = turn_of(one, w.max(h));
    let size = if stands { pt(round(h), round(w)) } else { pt(round(w), round(h)) };
    Some((size, turn, middle))
}

/// The turn of a direction, as small as possible, so that what lies straight has none at all, and
/// whether width and height change places for it. `reach` is how far it is seen.
fn turn_of(way: Vec2, reach: f64) -> (f64, bool) {
    let turn = (-way.y).atan2(way.x).to_degrees().rem_euclid(180.0);
    let near = (turn * 1000.0).round() / 1000.0;
    // An angle that nobody can tell from this one.
    let turn = if (near - turn).abs().to_radians() * reach <= 2.0 { near } else { turn };
    match turn {
        t if (45.0..135.0).contains(&t) => (t - 90.0, true),
        t if t >= 135.0 => (t - 180.0, false),
        t => (t, false),
    }
}

/// A rectangle, an oval or one with round corners, if it is nothing else.
fn simple(seen: &Seen, all: &PolySet) -> Option<Shape> {
    if seen.has_other || all.polygons.len() != 1 || !all.polygons[0].holes.is_empty() {
        return None;
    }
    let centered = |middle: Vec2| middle.length() <= 6.0;
    let fits = |s: Shape| same(crate::model::Stamp::new(s.clone()).area(), all).then_some(s);
    match (&seen.circles[..], &seen.lines[..], &seen.corners[..]) {
        ([(c, d)], [], []) if centered(c.vec()) => Some(Shape::Circle(*d)),
        ([], [line], []) => {
            let (way, wide) = (line.1 - line.0, line.2);
            let (long, middle) = (way.length(), (line.0 + line.1).scaled(0.5));
            let (turn, stands) = turn_of(way, long.max(wide));
            let size = pt(round(long), round(wide));
            centered(middle).then_some(Shape::Rect(if stands { pt(size.y, size.x) } else { size }, turn))
        }
        ([], [], [corners]) => {
            let (size, turn, middle) = rect(corners)?;
            centered(middle).then_some(Shape::Rect(size, turn))
        }
        (circles, ..) => {
            let (_, d) = *circles.first()?;
            if circles.iter().any(|c| (c.1 - d).abs() > 4) {
                return None;
            }
            let mut at: Vec<Pt> = Vec::new();
            for (c, _) in circles {
                if !at.iter().any(|p| p.distance(*c) <= 4.0) {
                    at.push(*c);
                }
            }
            if let [a, b] = at[..] {
                let (way, middle) = (b.vec() - a.vec(), (a.vec() + b.vec()).scaled(0.5));
                if !centered(middle) {
                    return None;
                }
                let long = round(way.length()) + d;
                let (turn, stands) = turn_of(way, f64::from(long));
                return fits(Shape::Oval(if stands { pt(d, long) } else { pt(long, d) }, turn));
            }
            if at.len() != 4 {
                return None;
            }
            // In order around the middle.
            let middle = at.iter().fold(Vec2::new(0.0, 0.0), |s, p| s + p.vec()).scaled(0.25);
            at.sort_by(|a, b| {
                let angle = |p: &Pt| (p.vec() - middle).y.atan2((p.vec() - middle).x);
                angle(a).total_cmp(&angle(b))
            });
            let (core, turn, middle) = rect(&at)?;
            if !centered(middle) {
                return None;
            }
            fits(Shape::RoundRect(pt(core.x + d, core.y + d), d / 2, turn))
        }
    }
}

/// A shape with a round hole.
pub fn holed(shape: Shape, hole: Nm) -> Shape {
    if hole <= 0 {
        return shape;
    }
    let mut area = crate::model::Stamp::new(shape).area().clone();
    area.subtract(&disc(Pt::default(), f64::from(hole)));
    Shape::Free(area)
}

/// A polygon with equal sides, by the circle around it.
pub fn regular(corners: usize, diameter: f64, turn: f64) -> Shape {
    let r = diameter / 2.0;
    let corner = |i: usize| {
        let a = i as f64 * 360.0 / corners as f64 + turn;
        Vec2::new(r, 0.0).rotated(Angle(a)).round()
    };
    let ring: Ring = (0..corners).map(corner).collect();
    if corners == 4
        && let Some((size, turn, _)) = rect(&ring)
    {
        return Shape::Rect(size, turn);
    }
    Shape::Free(Polygon::new(ring).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(text: &str, values: &[f64]) -> Shape {
        Macro::read(text.split('*')).unwrap().shape(values, 1e6).unwrap()
    }

    #[test]
    fn sums() {
        let value = |t: &str| read_sum(t).unwrap().value(&HashMap::from([(1, 3.0), (2, 4.0)]));
        assert_eq!(value("$1+$2x2"), 11.0);
        assert_eq!(value("($1+$2)x2-1"), 13.0);
        assert_eq!(value("-$1/2"), -1.5);
        assert_eq!(value("$1--$2"), 7.0);
        assert!(read_sum("1+").is_none() && read_sum(&"(".repeat(100_000)).is_none());
    }

    #[test]
    fn knows_simple_shapes() {
        let round = "0 made by hand*21,1,$1,$2-$3-$3,0,0,0*21,1,$1-$3-$3,$2,0,0,0*$4=$1/2-$3*$5=$2/2-$3*\
                     1,1,$3x2,$4,$5*1,1,$3x2,0-$4,$5*1,1,$3x2,0-$4,0-$5*1,1,$3x2,$4,0-$5*";
        assert_eq!(shape(round, &[2.0, 1.0, 0.25]), Shape::RoundRect(pt(2_000_000, 1_000_000), 250_000, 0.0));
        assert_eq!(shape("21,1,$1,$2,0,0,$3*", &[2.0, 1.0, 30.0]), Shape::Rect(pt(2_000_000, 1_000_000), 30.0));
        let oval = "20,1,$1,$2,$3,$4,$5,0*1,1,$1,$2,$3*1,1,$1,$4,$5*";
        assert_eq!(shape(oval, &[1.0, -1.0, 0.0, 1.0, 0.0]), Shape::Oval(pt(3_000_000, 1_000_000), 0.0));
        assert_eq!(shape(oval, &[1.0, 0.0, -0.1, 0.0, 0.1]), Shape::Oval(pt(1_000_000, 1_200_000), 0.0));
        assert_eq!(shape("4,1,4,0,0,1,0,1,1,0,1,0,0,0*", &[]).moved(&Default::default()), {
            Shape::Free(PolySet::from(vec![pt(1_000_000, 0), pt(0, 0), pt(0, -1_000_000), pt(1_000_000, -1_000_000)]))
        });
    }

    #[test]
    fn takes_away() {
        let Shape::Free(p) = shape("1,1,2,0,0*1,0,1,0,0*", &[]) else { panic!() };
        assert_eq!(p.polygons[0].holes.len(), 1);
        assert!(Macro::read("9,1,2".split('*')).unwrap().shape(&[], 1e6).is_err());
        assert!(Macro::read("4,1,99999999,2".split('*')).unwrap().shape(&[], 1e6).is_err());
    }
}
