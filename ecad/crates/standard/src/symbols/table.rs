//! Symbols that stand in tables: see `device.txt` for how one is written.

use super::figures::draw;
use super::sign::{Leg, Other, Point, Shape, Sign, Tell};
use std::collections::HashMap;

pub(crate) type Legs = Vec<Leg>;
/// Name and file.
pub(crate) type File = (String, String);

const KINDS: [&str; 12] = [
    "input",
    "output",
    "power_in",
    "power_out",
    "no_connect",
    "bidirectional",
    "tri_state",
    "passive",
    "free",
    "unspecified",
    "open_collector",
    "open_emitter",
];

const LOOKS: [&str; 8] = [
    "line",
    "inverted",
    "clock",
    "inverted_clock",
    "input_low",
    "output_low",
    "clock_low",
    "non_logic",
];

/// What a part says besides its pins and its drawing.
pub(crate) struct Kind {
    pub reference: &'static str,
    pub tell: Tell,
    pub about: String,
    pub keywords: &'static str,
    pub filters: &'static str,
    pub footprint: String,
    pub sheet: &'static str,
    /// What the sheet says in numbers, as in `facts.txt` of `ecad-library`.
    pub figures: String,
    pub is_drawn: bool,
    pub is_apart: bool,
    pub is_dead: bool,
    pub is_power: bool,
    pub simulated: &'static str,
    pub is_locked: bool,
}

impl Kind {
    pub fn new(
        reference: &'static str,
        about: String,
        keywords: &'static str,
        filters: &'static str,
    ) -> Kind {
        Kind {
            reference,
            tell: Tell::Numbers,
            about,
            keywords,
            filters,
            footprint: String::new(),
            sheet: "",
            figures: String::new(),
            is_drawn: false,
            is_apart: false,
            is_dead: false,
            is_power: false,
            simulated: "",
            is_locked: false,
        }
    }
}

/// Reads `number=name@x,y`, the way to the part with the length, the kind, and how it is drawn behind a colon.
fn leg(word: &str) -> Leg {
    let read = || {
        let (who, place) = word.rsplit_once('@')?;
        let (number, name) = who.split_once('=').unwrap_or((who, ""));
        let way = place.find(['r', 'l', 'u', 'd'])?;
        let (x, y) = place[..way].split_once(',')?;
        let rest = &place[way + 1..];
        let end = rest.find(|c: char| c.is_ascii_alphabetic() || c == ':').unwrap_or(rest.len());
        let what = rest[end..].trim_end_matches("hidden");
        let (kind, look) = what.split_once(':').unwrap_or((what, ""));
        Some(Leg {
            look: match look {
                "" => LOOKS[0],
                look => LOOKS.into_iter().find(|&l| l == look)?,
            },
            kind: match kind {
                "" => "passive",
                kind => KINDS.into_iter().find(|&k| k == kind)?,
            },
            at: (x.parse().ok()?, y.parse().ok()?),
            turn: match place.as_bytes()[way] {
                b'r' => 0,
                b'u' => 90,
                b'l' => 180,
                _ => 270,
            },
            length: rest[..end].parse().ok()?,
            name: name.to_owned(),
            number: number.to_owned(),
            size: 1.27,
            is_hidden: rest.ends_with("hidden"),
            others: Vec::new(),
        })
    };
    read().unwrap_or_else(|| panic!("{word:?} is no pin"))
}

/// Pins without a place follow the one before at the usual distance: down, or to the right where pins stand.
pub(crate) fn legs(words: &str) -> Legs {
    let mut legs: Legs = Vec::new();
    for word in words.split_whitespace() {
        let next = if word.contains('@') {
            leg(word)
        } else {
            let (number, name) = word.split_once('=').unwrap_or((word, ""));
            let mut next = legs.last().unwrap_or_else(|| panic!("{word:?} has no place")).clone();
            (next.number, next.name) = (number.to_owned(), name.to_owned());
            if next.turn == 0 || next.turn == 180 {
                next.at.1 = ((next.at.1 - 2.54) * 1000.0).round() / 1000.0;
            } else {
                next.at.0 = ((next.at.0 + 2.54) * 1000.0).round() / 1000.0;
            }
            next
        };
        legs.push(next);
    }
    legs
}

/// What a pin can be besides: `NAME` or `NAME:kind:look`, with commas between.
fn others(text: &'static str) -> Vec<Other> {
    let one = |word: &'static str| {
        let mut word = word.split(':');
        let name = word.next().unwrap_or_default();
        (name, word.next().unwrap_or("bidirectional"), word.next().unwrap_or("line"))
    };
    text.split(',').map(one).collect()
}

/// Writes names smaller that would meet those of the other side, or leave the drawing.
fn fit(shape: &Shape, legs: &mut Legs) {
    let (low, high) = shape.bounds();
    let end = |l: &Leg| {
        let (sin, cos) = (l.turn as f64).to_radians().sin_cos();
        (l.at.0 + l.length * cos, l.at.1 + l.length * sin)
    };
    // `~{RESET}` and `V_{CC}` have marks that nobody sees.
    let letters = |l: &Leg| l.name.chars().filter(|c| !"~{}_".contains(*c)).count() as f64;
    let sizes: Vec<f64> = (legs.iter())
        .map(|l| {
            let is_upright = l.turn == 90 || l.turn == 270;
            // Along the pin, and across.
            let turned = |p: Point| if is_upright { (p.1, p.0) } else { p };
            let (own, low, high) = (turned(end(l)), turned(low), turned(high));
            let other = legs.iter().find(|o| {
                !o.is_hidden
                    && o.turn == (l.turn + 180) % 360
                    && (turned(end(o)).1 - own.1).abs() < 0.1
            });
            let middle = (low.0 + high.0) / 2.0;
            let room = match other {
                Some(o) => (turned(end(o)).0 - own.0).abs(),
                None => 2.0 * (middle - own.0).abs(),
            };
            let names = letters(l) + other.map_or(0.0, letters);
            // The names begin 1.016 mm behind the line, and need the space of a letter between.
            let largest = (room - 2.032) / (names + 1.0);
            [1.27, 1.016, 0.762, 0.635].into_iter().find(|s| *s <= largest * 1.05).unwrap_or(0.508)
        })
        .collect();
    legs.iter_mut().zip(sizes).for_each(|(l, size)| l.size = size);
    // The space of a name: left, low, right, high.
    let space = |l: &Leg| {
        let (sin, cos) = (l.turn as f64).to_radians().sin_cos();
        let (from, half) = (end(l), l.size * 0.55);
        let to = |far: f64| (from.0 + far * cos, from.1 + far * sin);
        let (a, b) = (to(1.016), to(1.016 + letters(l) * l.size * 0.9));
        let (wide, high) = (half * sin.abs(), half * cos.abs());
        [a.0.min(b.0) - wide, a.1.min(b.1) - high, a.0.max(b.0) + wide, a.1.max(b.1) + high]
    };
    let crosses = |a: &Leg, b: &Leg| {
        let (a, b) = (space(a), space(b));
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
    };
    let has_name = |l: &Leg| !l.is_hidden && !l.name.is_empty() && l.name != "~";
    // Names from above and below that would meet those from the sides get smaller first, then the others.
    for (is_upright, least) in [(true, 0.8), (false, 0.8), (true, 0.7)] {
        for i in 0..legs.len() {
            while (legs[i].turn % 180 == 90) == is_upright
                && has_name(&legs[i])
                && legs[i].size > least
                && (legs.iter()).any(|o| {
                    has_name(o) && (o.turn + legs[i].turn) % 180 == 90 && crosses(o, &legs[i])
                })
            {
                legs[i].size = match legs[i].size {
                    s if s > 1.1 => 1.016,
                    s if s > 0.9 => 0.762,
                    _ => 0.635,
                };
            }
        }
    }
}

/// One part of several in a case. Behind ` // ` stands a second way to draw it, with its pins.
pub(crate) fn unit(
    drawing: &str,
    pins: &str,
    is_full: bool,
    shared: &HashMap<&str, &'static str>,
) -> (Shape, Legs) {
    let mut looks = drawing.split(" // ").zip(pins.split(" // "));
    let mut one = || {
        let (d, p) = looks.next()?;
        let (shape, mut legs) = (draw(d, is_full), legs(p));
        for leg in &mut legs {
            let Some((name, key)) = leg.name.split_once("::") else { continue };
            let text = shared.get(key).unwrap_or_else(|| panic!("no ${key}"));
            leg.others = others(text);
            leg.name = name.to_owned();
        }
        fit(&shape, &mut legs);
        Some((shape, legs))
    };
    let (mut shape, pins) = one().expect("splitting gives one at least");
    shape.second = one().map(Box::new);
    (shape, pins)
}

/// The part with its texts beside it if wires come from above and below, else above and below it.
pub(crate) fn sign(
    name: String,
    mut kind: Kind,
    shape: Shape,
    legs: Legs,
    others: Vec<(Shape, Legs)>,
) -> File {
    if kind.filters == "R?Array?SIP*" {
        let pins = legs.len() + others.iter().map(|o| o.1.len()).sum::<usize>();
        kind.footprint = format!("Resistor_THT:R_Array_SIP{pins}");
    }
    let (mut low, mut high) = shape.bounds();
    // All parts of a case share the places of the texts. One that is a lot taller would have them inside.
    for (other, _) in &others {
        let (under, over) = other.bounds();
        if over.1 > high.1 + 2.54 || under.1 < low.1 - 2.54 {
            (low.1, high.1) = (low.1.min(under.1), high.1.max(over.1));
        }
    }
    let from = |turn: u32| legs.iter().filter(move |l| l.turn == turn && !l.is_hidden);
    // The parts of a case share the places of the texts, so wires of all of them count.
    let every = || legs.iter().chain(others.iter().flat_map(|o| &o.1)).filter(|l| !l.is_hidden);
    let right = || every().filter(|l| l.turn == 180);
    // Beside the drawing, unless a pin with its number is in the way there.
    let is_free = |l: &Leg| l.turn != 180 || l.at.1.abs() < 1.27 || l.at.1.abs() > 3.81;
    // Between wires a text would be in the way of what they lead to.
    let is_middle = |l: &Leg| l.at.1.abs() < 1.27;
    let is_between =
        right().any(is_middle) && right().any(|l| !is_middle(l) && l.at.1.abs() < 7.62);
    let is_tall = from(270).next().is_some()
        && !is_between
        && every().all(|l| l.at.0 <= high.0 + 2.54 && is_free(l));
    let texts = if kind.reference.starts_with('#') {
        // Only a picture: at most its value, in the middle.
        [None, (kind.tell == Tell::Names).then_some(((0.0, 0.0), ""))]
    } else if is_tall {
        let x = high.0 + 1.27;
        // Over and under a wire that comes from the right.
        let y = if right().any(is_middle) { 2.54 } else { 1.27 };
        [Some(((x, y), "left")), Some(((x, -y), "left"))]
    } else {
        // Beside the wires, also those of the other parts if they pass at the height of the text.
        let passes = |l: &&Leg| match l.turn {
            270 => l.at.1 > high.1 + 0.1 && l.at.1 - l.length < high.1 + 2.54,
            _ => l.at.1 < low.1 - 0.1 && l.at.1 + l.length > low.1 - 2.54,
        };
        let beside = |turn| match (every().filter(|l| l.turn == turn).filter(passes))
            .chain(from(turn))
            .map(|l| l.at.0)
            .reduce(f64::max)
        {
            Some(x) => (x + 1.27, "left"),
            None => ((low.0 + high.0) / 2.0, ""),
        };
        let (above, below) = (beside(270), beside(90));
        [Some(((above.0, high.1 + 1.27), above.1)), Some(((below.0, low.1 - 1.27), below.1))]
    };
    Sign {
        name,
        reference: kind.reference,
        about: kind.about,
        keywords: kind.keywords,
        filters: kind.filters,
        tell: kind.tell,
        is_power: kind.is_power,
        texts,
        is_drawn: kind.is_drawn,
        is_apart: kind.is_apart,
        is_dead: kind.is_dead,
        simulated: kind.simulated,
        is_locked: kind.is_locked,
        footprint: kind.footprint,
        sheet: kind.sheet,
        figures: kind.figures,
        shape,
        legs,
        others,
    }
    .file()
}

/// All symbols of a table. A line `$name = text` gives a name to pins or a drawing that many have.
pub(crate) fn read(table: &'static str) -> Vec<File> {
    let mut out = Vec::new();
    let mut shared: HashMap<&str, &'static str> = HashMap::new();
    for line in table.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        if let Some((name, text)) = line.strip_prefix('$').and_then(|l| l.split_once(" = ")) {
            shared.insert(name, text);
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let [name, kind, pins, drawing, about, keywords, filters, ref rest @ ..] = cells[..] else {
            panic!("{line:?} has {} cells", cells.len());
        };
        let full = |text: &str| {
            let word = |w: &str| match w.strip_prefix('$') {
                Some(name) => {
                    (*shared.get(name).unwrap_or_else(|| panic!("no ${name}"))).to_owned()
                }
                None => w.to_owned(),
            };
            text.split(' ').map(word).collect::<Vec<_>>().join(" ")
        };
        let (pins, drawing) = (full(pins), full(drawing));
        let mut kind = kind.split(' ');
        let reference = kind.next().unwrap_or_default();
        let tell = match kind.next() {
            Some("all") => Tell::All,
            Some("names") => Tell::Names,
            Some("numbers") => Tell::Numbers,
            Some("nothing") => Tell::Nothing,
            _ => panic!("{line:?} says not what its pins say"),
        };
        let rest_of_kind: Vec<&str> = kind.collect();
        let [is_drawn, is_locked, is_apart, is_dead, is_power] =
            ["!", "lock", "apart", "dead", "power"].map(|w| rest_of_kind.contains(&w));
        let stem = name.trim_end_matches('~');
        for is_full in [false, true] {
            if is_full && stem == name {
                continue;
            }
            let kind = Kind {
                tell,
                footprint: rest.first().copied().unwrap_or_default().to_owned(),
                sheet: rest.get(1).copied().unwrap_or_default(),
                is_drawn,
                is_apart,
                is_dead,
                is_power,
                simulated: rest.get(2).copied().unwrap_or_default(),
                is_locked,
                ..Kind::new(
                    reference,
                    format!("{about}{}", if is_full { ", filled" } else { "" }),
                    keywords,
                    filters,
                )
            };
            let name = format!("{stem}{}", if is_full { "_Filled" } else { "" });
            // Several parts in one case.
            let units = drawing.split(" / ").zip(pins.split(" / "));
            let mut units = units.map(|(d, p)| unit(d, p, is_full, &shared));
            let (shape, pins) = units.next().expect("splitting gives one at least");
            out.push(sign(name, kind, shape, pins, units.collect()));
        }
    }
    out
}
