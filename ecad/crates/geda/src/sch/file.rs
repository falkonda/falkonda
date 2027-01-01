//! Reads schematics (`.sch`) and symbols (`.sym`): one thing in a line, in mil, upwards.
//!
//! Points have their y downwards from here on, as everything else here.

use ecad_geom::{Pt, pt};
use ecad_import::schematic::Turn;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub width: i32,
    pub dash: i32,
    pub fill: i32,
}

/// A text. Those of the form `name=value` are attributes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub at: Pt,
    /// In points.
    pub size: i32,
    pub visible: bool,
    /// 0 is name and value, 1 the value, 2 the name.
    pub show: i32,
    pub angle: i32,
    /// From 0 to 8: left, middle, right in threes, and bottom, middle, top in each.
    pub align: i32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Thing {
    Line(Pt, Pt, Look),
    Box(Pt, Pt, Look),
    Circle(Pt, i32, Look),
    /// Its middle, radius, start and how far it goes, in degrees against the clock.
    Arc(Pt, i32, i32, i32, Look),
    /// Lines through corners. Curves are many short ones.
    Path(Vec<Vec<Pt>>, Look),
    Text(Note),
    Net(Pt, Pt),
    Bus(Pt, Pt),
    /// Where wires connect, and the other end.
    Pin(Pt, Pt),
    Part(Box<Part>),
    /// Its lower left corner and its size.
    Picture(Pt, Pt, i32, String, Vec<u8>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub at: Pt,
    pub angle: i32,
    pub mirror: bool,
    /// The name of the symbol, without `.sym`.
    pub name: String,
    /// The symbol, if the file has it with it.
    pub inside: Option<Vec<Object>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub thing: Thing,
    /// What belongs to it.
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub objects: Vec<Object>,
    /// What could not be read, with how often.
    pub unknown: std::collections::BTreeMap<String, usize>,
    /// How many lines are damaged or missing.
    pub damaged: usize,
}

impl Note {
    /// The name and the value of an attribute.
    pub fn pair(&self) -> Option<(&str, &str)> {
        let (name, value) = self.text.split_once('=')?;
        let fits = |c: char| !c.is_whitespace() && c != '"';
        (!name.is_empty() && !value.is_empty() && !value.starts_with(' ') && name.chars().all(fits)).then_some((name, value))
    }

    /// The text as it is seen.
    pub fn shown(&self) -> &str {
        match (self.pair(), self.show) {
            (Some((_, value)), 1) => value,
            (Some((name, _)), 2) => name,
            _ => &self.text,
        }
    }
}

/// The first value with this name.
pub fn value<'a>(notes: impl IntoIterator<Item = &'a Note>, name: &str) -> Option<&'a str> {
    notes.into_iter().filter_map(Note::pair).find(|p| p.0 == name).map(|p| p.1)
}

impl Object {
    pub fn value(&self, name: &str) -> Option<&str> {
        value(&self.notes, name)
    }

    pub fn note(&self, name: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.pair().is_some_and(|p| p.0 == name))
    }
}

impl Part {
    /// How it stands: mirrored from left to right first, and then turned.
    pub fn turn(&self) -> Turn {
        let side = Turn { x: (if self.mirror { -1 } else { 1 }, 0), y: (0, 1) };
        side.then(Turn::new(self.angle, None))
    }

    pub fn place(&self, p: Pt) -> Pt {
        self.at + self.turn().apply(p)
    }

    /// The symbol that the file has with it. It is drawn there as it stands on the page.
    pub fn drawing(&self) -> Option<Vec<Object>> {
        let back = self.turn().back();
        let f = |p: Pt| back.apply(p - self.at);
        let text = |n: &Note| {
            let mut n = Note { at: f(n.at), angle: n.angle - self.angle, ..n.clone() };
            if self.mirror {
                n.align = if n.angle.rem_euclid(180) == 0 { 6 - n.align / 3 * 3 + n.align % 3 } else { n.align / 3 * 3 + 2 - n.align % 3 };
            }
            n.angle = n.angle.rem_euclid(360);
            n
        };
        let thing = |t: &Thing| match t {
            Thing::Line(a, b, l) => Thing::Line(f(*a), f(*b), *l),
            Thing::Box(a, b, l) => Thing::Box(f(*a), f(*b), *l),
            Thing::Circle(c, r, l) => Thing::Circle(f(*c), *r, *l),
            Thing::Arc(c, r, start, sweep, l) => {
                let start = start - self.angle;
                let (start, sweep) = if self.mirror { (180 - start, -sweep) } else { (start, *sweep) };
                Thing::Arc(f(*c), *r, start, sweep, *l)
            }
            Thing::Path(all, l) => Thing::Path(all.iter().map(|p| p.iter().map(|p| f(*p)).collect()).collect(), *l),
            Thing::Text(n) => Thing::Text(text(n)),
            Thing::Net(a, b) => Thing::Net(f(*a), f(*b)),
            Thing::Bus(a, b) => Thing::Bus(f(*a), f(*b)),
            Thing::Pin(a, b) => Thing::Pin(f(*a), f(*b)),
            Thing::Part(p) => Thing::Part(p.clone()),
            Thing::Picture(at, size, angle, name, data) => Thing::Picture(f(*at), *size, *angle, name.clone(), data.clone()),
        };
        let all = self.inside.as_ref()?;
        Some(all.iter().map(|o| Object { thing: thing(&o.thing), notes: o.notes.iter().map(text).collect() }).collect())
    }
}

/// Whether a file begins like one: `v` and a date.
pub fn is_one(head: &[u8]) -> bool {
    let line = head.split(|b| *b == b'\n').next().unwrap_or_default();
    let Ok(line) = std::str::from_utf8(line) else { return false };
    let mut words = line.split_ascii_whitespace();
    let date = words.next().filter(|w| *w == "v").and_then(|_| words.next());
    date.is_some_and(|d| d.len() == 8 && d.starts_with(['1', '2']) && d.bytes().all(|b| b.is_ascii_digit())) && words.all(|w| w.len() < 4 && w.parse::<u32>().is_ok())
}

struct Reader<'a> {
    lines: std::iter::Peekable<std::str::Lines<'a>>,
    /// Files before the year 2000 have less in each line.
    release: u32,
    out: Sheet,
}

pub fn read(data: &[u8]) -> Sheet {
    let text = crate::letters(data);
    let mut r = Reader { lines: text.lines().peekable(), release: 0, out: Sheet::default() };
    let head = r.lines.next().unwrap_or_default();
    r.release = head.split_ascii_whitespace().nth(1).and_then(|d| d.parse().ok()).unwrap_or(0);
    let mut objects = Vec::new();
    while r.lines.peek().is_some() {
        // One bracket too many ends nothing.
        objects.extend(r.objects(0));
        r.out.damaged += usize::from(r.lines.next().is_some());
    }
    old_pins(&mut objects);
    Sheet { objects, ..r.out }
}

/// Coordinates of whole mil that stay within what a page can be.
fn whole(word: Option<&&str>) -> i32 {
    let v = word.and_then(|w| w.parse::<f64>().ok()).unwrap_or(0.0);
    v.clamp(-1e7, 1e7).round() as i32
}

impl Reader<'_> {
    fn objects(&mut self, depth: usize) -> Vec<Object> {
        let mut out: Vec<Object> = Vec::new();
        while let Some(line) = self.lines.peek().copied() {
            let words: Vec<&str> = line.split_ascii_whitespace().collect();
            let n = |i: usize| whole(words.get(i));
            let at = |i: usize| pt(n(i), -n(i + 1));
            let look = |i: usize, fill: usize| Look { width: n(i), dash: n(i + 2), fill: if fill > 0 { n(fill) } else { 0 } };
            let Some(kind) = words.first().copied() else {
                self.lines.next();
                continue;
            };
            if matches!(kind, "}" | "]") {
                break;
            }
            self.lines.next();
            let numbers = match kind {
                "L" | "B" | "N" | "U" | "P" | "T" | "G" | "C" => 5,
                "V" => 4,
                "A" => 6,
                _ => 0,
            };
            if words.len() <= numbers || words[1..=numbers].iter().any(|w| w.parse::<f64>().is_err()) {
                self.out.damaged += 1;
                continue;
            }
            let thing = match kind {
                "L" => Thing::Line(at(1), at(3), look(6, 0)),
                "B" => Thing::Box(at(1), pt(n(1) + n(3), -(n(2) + n(4))), look(6, 11)),
                "V" => Thing::Circle(at(1), n(3).max(1), look(5, 10)),
                "A" => Thing::Arc(at(1), n(3).max(1), n(4), n(5), look(7, 0)),
                "N" => Thing::Net(at(1), at(3)),
                "U" => Thing::Bus(at(1), at(3)),
                "P" if words.len() < 8 => {
                    out.push(Object { thing: Thing::Pin(at(1), at(3)), notes: vec![Note { text: OLD_PIN.to_owned(), ..Note::default() }] });
                    continue;
                }
                "P" => match n(7) {
                    0 => Thing::Pin(at(1), at(3)),
                    _ => Thing::Pin(at(3), at(1)),
                },
                "T" => Thing::Text(self.text(&words)),
                "H" => {
                    let count = whole(words.get(13)).clamp(0, 1_000_000);
                    let lines: Vec<&str> = (0..count).map_while(|_| self.lines.next()).collect();
                    self.out.damaged += usize::from(lines.len() < count as usize);
                    let (corners, is_whole) = path(&lines.join("\n"));
                    if !is_whole {
                        *self.out.unknown.entry("curve".to_owned()).or_default() += 1;
                    }
                    Thing::Path(corners, look(2, 7))
                }
                "G" => {
                    let name = self.lines.next().unwrap_or_default().trim().to_owned();
                    let mut data = Vec::new();
                    if n(7) == 1 {
                        let lines = self.lines.by_ref().take_while(|l| l.trim() != ".");
                        data = base64(&lines.collect::<Vec<_>>().concat());
                    }
                    Thing::Picture(at(1), pt(n(3), n(4)), n(5), name, data)
                }
                "C" => {
                    let name = line.split_ascii_whitespace().skip(6).collect::<Vec<_>>().join(" ");
                    let name = name.strip_prefix("EMBEDDED").unwrap_or(&name);
                    Thing::Part(Box::new(Part { at: at(1), angle: n(4).rem_euclid(360) / 90 * 90, mirror: n(5) == 1, name: name.strip_suffix(".sym").unwrap_or(name).to_owned(), inside: None }))
                }
                "{" | "[" => {
                    let own = if depth < 8 { self.objects(depth + 1) } else { Vec::new() };
                    self.out.damaged += usize::from(self.lines.next().is_none());
                    match (kind, out.last_mut()) {
                        ("{", Some(o)) => o.notes.extend(own.into_iter().filter_map(|o| if let Thing::Text(n) = o.thing { Some(n) } else { None })),
                        ("[", Some(Object { thing: Thing::Part(p), .. })) => {
                            let mut own = own;
                            old_pins(&mut own);
                            p.inside = Some(own);
                        }
                        _ => {}
                    }
                    continue;
                }
                "v" => continue,
                other => {
                    let short: String = other.chars().take(12).collect();
                    *self.out.unknown.entry(short).or_default() += 1;
                    continue;
                }
            };
            out.push(Object { thing, notes: Vec::new() });
        }
        out
    }

    fn text(&mut self, words: &[&str]) -> Note {
        let n = |i: usize| whole(words.get(i));
        let count = if words.len() > 9 { n(9).clamp(1, 1_000_000) } else { 1 };
        let lines: Vec<&str> = (0..count).map_while(|_| self.lines.next()).collect();
        self.out.damaged += usize::from(lines.len() < count as usize);
        let align = if words.len() > 8 && self.release >= 2000_0220 { n(8).clamp(0, 8) } else { 0 };
        Note { at: pt(n(1), -n(2)), size: n(4).clamp(1, 1000), visible: n(5) == 1, show: n(6), angle: n(7).rem_euclid(360) / 90 * 90, align, text: lines.join("\n") }
    }
}

const OLD_PIN: &str = "\u{1}old";

/// Old pins do not say at which end wires connect. It is the one farther out.
fn old_pins(all: &mut [Object]) {
    if !all.iter().any(|o| o.notes.first().is_some_and(|n| n.text == OLD_PIN)) {
        return;
    }
    let room = bounds(all.iter().filter(|o| !matches!(o.thing, Thing::Text(_))));
    let middle = room.map_or(Pt::default(), |(a, b)| pt((a.x + b.x) / 2, (a.y + b.y) / 2));
    let far = |p: Pt| f64::from(p.x - middle.x).hypot(f64::from(p.y - middle.y));
    for o in all.iter_mut().filter(|o| o.notes.first().is_some_and(|n| n.text == OLD_PIN)) {
        o.notes.remove(0);
        if let Thing::Pin(a, b) = &mut o.thing
            && far(*b) > far(*a)
        {
            std::mem::swap(a, b);
        }
    }
}

/// The corners of the space that things take, without texts.
pub fn bounds<'a>(all: impl IntoIterator<Item = &'a Object>) -> Option<(Pt, Pt)> {
    let mut points: Vec<Pt> = Vec::new();
    for o in all {
        match &o.thing {
            Thing::Line(a, b, _) | Thing::Box(a, b, _) | Thing::Net(a, b) | Thing::Bus(a, b) | Thing::Pin(a, b) => points.extend([*a, *b]),
            Thing::Circle(c, r, _) | Thing::Arc(c, r, ..) => points.extend([*c - pt(*r, *r), *c + pt(*r, *r)]),
            Thing::Path(all, _) => points.extend(all.iter().flatten()),
            Thing::Picture(at, size, ..) => points.extend([*at, *at + pt(size.x, -size.y)]),
            Thing::Part(p) => points.push(p.at),
            Thing::Text(_) => {}
        }
    }
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(a, b), p| (pt(a.x.min(p.x), a.y.min(p.y)), pt(b.x.max(p.x), b.y.max(p.y)))))
}

/// The corners of a path as SVG writes it, and whether all of it was understood.
fn path(text: &str) -> (Vec<Vec<Pt>>, bool) {
    let mut words: Vec<String> = Vec::new();
    for c in text.chars() {
        match c {
            c if c.is_ascii_alphabetic() && c != 'e' => words.extend([c.to_string(), String::new()]),
            ',' | ' ' | '\n' | '\t' | '\r' => words.push(String::new()),
            '-' if words.last().is_some_and(|w| !w.is_empty() && !w.ends_with('e')) => words.push("-".to_owned()),
            c => match words.last_mut() {
                Some(w) => w.push(c),
                None => words.push(c.to_string()),
            },
        }
    }
    words.retain(|w| !w.is_empty());
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let mut is_whole = true;
    let (mut i, mut command) = (0, ' ');
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let round = |p: (f64, f64)| pt(p.0.clamp(-1e7, 1e7).round() as i32, -p.1.clamp(-1e7, 1e7).round() as i32);
    while i < words.len() {
        if let Some(c) = words[i].chars().next().filter(char::is_ascii_alphabetic) {
            command = c;
            i += 1;
        }
        let own = command.is_ascii_lowercase();
        let count = match command.to_ascii_uppercase() {
            'M' | 'L' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'Z' => 0,
            _ => return (out, false),
        };
        let numbers: Vec<f64> = words[i..].iter().take(count).map_while(|w| w.parse().ok()).collect();
        if numbers.len() < count || (count == 0 && words.get(i).is_some_and(|w| !w.starts_with(|c: char| c.is_ascii_alphabetic()))) {
            is_whole = false;
            break;
        }
        i += count;
        let base = if own { at } else { (0.0, 0.0) };
        let point = |k: usize| (base.0 + numbers[k], base.1 + numbers[k + 1]);
        match command.to_ascii_uppercase() {
            'M' => {
                at = point(0);
                start = at;
                out.push(vec![round(at)]);
                // More numbers after it are lines.
                command = if own { 'l' } else { 'L' };
                continue;
            }
            'Z' => {
                at = start;
                out.last_mut().into_iter().for_each(|l| l.push(round(start)));
                continue;
            }
            _ => {}
        }
        if out.is_empty() {
            out.push(vec![round(at)]);
        }
        let line = out.last_mut().expect("there is one");
        match command.to_ascii_uppercase() {
            'H' => at.0 = base.0 + numbers[0],
            'V' => at.1 = base.1 + numbers[0],
            'C' => {
                let all = [at, point(0), point(2), point(4)];
                for k in 1..12 {
                    let t = f64::from(k) / 12.0;
                    let s = 1.0 - t;
                    let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                    line.push(round(all.iter().zip(w).fold((0.0, 0.0), |sum, (p, w)| (sum.0 + p.0 * w, sum.1 + p.1 * w))));
                }
                at = all[3];
            }
            _ => at = point(0),
        }
        line.push(round(at));
    }
    (out, is_whole)
}

fn base64(text: &str) -> Vec<u8> {
    let (mut out, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = (bits << 6 | u32::from(v)) & 0xff_ffff;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}
