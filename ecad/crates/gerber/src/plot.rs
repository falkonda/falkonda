//! Reads a Gerber file, also of the kinds before today's: RS-274X with and without attributes.

use crate::macros::{LARGEST, Macro, holed, regular};
use crate::model::{Motion, Object, Part, Path, Plot, Shape, Stamp, Step, Tag, What};
use ecad_geom::{Nm, Pt, Vec2, pt, round};
use ecad_poly::PolySet;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// More things than any real layer has. A damaged file could ask for an endless number.
const MOST_OBJECTS: usize = 8_000_000;
const MOST_REMARKS: usize = 60;
const MOST_FAULTS: usize = 40;
/// Blocks inside blocks.
const DEEPEST: usize = 12;

/// Whether a file that begins like this is a Gerber file.
pub fn is_one(head: &[u8]) -> bool {
    let head = &head[..head.len().min(1 << 16)];
    if head.contains(&0) || head.starts_with(b"M48") {
        return false;
    }
    let has = |what: &[u8]| head.windows(what.len()).any(|w| w == what);
    let has_apertures = has(b"%ADD") || has(b"%AMMACRO") || has(b"%FSLA") || has(b"%FSTA") || has(b"%FSDA") || has(b"%FSLI");
    has_apertures || (has(b"%MOIN*%") || has(b"%MOMM*%")) || (has(b"%TF.FileFunction") && has(b"*"))
}

#[derive(Clone, Copy, Debug)]
struct Digits {
    whole: u32,
    after: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Straight,
    Clockwise,
    Counter,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Draw,
    Move,
    Flash,
}

#[derive(Clone, Debug)]
enum Tool {
    Stamp(Arc<Stamp>),
    Block(Arc<Vec<Object>>),
}

/// Objects that will be there several times.
struct Repeat {
    /// Where they begin in the list.
    from: usize,
    count: (usize, usize),
    by: (f64, f64),
}

struct Reader {
    plot: Plot,
    unit: f64,
    /// The file has said so.
    has_unit: bool,
    digits: Option<(Digits, Digits)>,
    trailing: bool,
    incremental: bool,
    way: Way,
    /// `G74`: arcs of a quarter at most. `None` as long as the file says nothing.
    quarter: Option<bool>,
    region: bool,
    at: Pt,
    action: Option<Action>,
    tool: Option<i64>,
    tools: HashMap<i64, (Tool, Option<Arc<str>>)>,
    macros: HashMap<String, Macro>,
    /// The path that is being drawn.
    path: Option<Path>,
    dark: bool,
    motion: Motion,
    /// For the whole picture.
    whole: Motion,
    offset: Pt,
    swaps_axes: bool,
    function: Option<Arc<str>>,
    tag: Tag,
    parts: HashMap<Arc<str>, Part>,
    names: HashMap<String, Arc<str>>,
    repeat: Option<Repeat>,
    blocks: Vec<(i64, Vec<Object>, Motion, bool)>,
    /// Shapes that were already turned for `LR` and its kin.
    turned: HashMap<(usize, [u64; 2], [bool; 2]), Arc<Stamp>>,
    has_stopped: bool,
    count: usize,
}

/// Reads a file. An error is a sentence for its owner.
pub fn read(data: &[u8]) -> Result<Plot, String> {
    if data.starts_with(b"PK") || data.contains(&0) {
        return Err("it is no text, so it is no Gerber file or it is damaged".to_owned());
    }
    let text = String::from_utf8_lossy(data);
    let mut r = Reader::new();
    let mut rest = text.trim_start_matches('\u{feff}');
    while let Some(c) = rest.chars().next() {
        if r.has_stopped {
            break;
        }
        if c == '%' {
            let Some(end) = rest[1..].find('%') else {
                r.fault("the file ends in the middle of a command");
                break;
            };
            r.extended(&rest[1..1 + end])?;
            rest = &rest[end + 2..];
        } else if c == '*' || c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
        } else {
            // A forgotten star before a command ends the word too.
            let is_remark = rest.starts_with("G04") || rest.starts_with("G4 ");
            let end = rest.find(if is_remark { &['*'][..] } else { &['*', '%'][..] }).unwrap_or(rest.len());
            // Only up to the star: a look through the whole file for each remark takes minutes.
            let end = if is_remark { rest[..end].find("\n%").unwrap_or(end) } else { end };
            r.word(&rest[..end])?;
            if end == rest.len() && !rest.trim().starts_with('M') {
                r.fault("the file ends in the middle of a command");
            }
            rest = &rest[end..];
        }
    }
    if !r.has_stopped {
        r.fault("the end of the file is missing, so there may be more to it");
    }
    let mut plot = r.finish()?;
    plot.keep_near();
    Ok(plot)
}

/// Without line ends, which may stand anywhere.
fn joined(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// `\u002A` stands for a sign that means something else here.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let digits = match rest.as_bytes().get(at + 1) {
            Some(b'u') => 4,
            Some(b'U') => 8,
            _ => 0,
        };
        let code = rest.get(at + 2..at + 2 + digits).filter(|_| digits > 0);
        match code.and_then(|c| u32::from_str_radix(c, 16).ok()).and_then(char::from_u32) {
            Some(c) => {
                out.push(c);
                rest = &rest[at + 2 + digits..];
            }
            None => {
                out.push('\\');
                rest = &rest[at + 1..];
            }
        }
    }
    out + rest
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let text = text.strip_prefix('+').unwrap_or(text);
    text.parse().ok().filter(|n: &f64| n.is_finite() && !text.contains(['e', 'E', 'n', 'N', 'i', 'I']))
}

impl Reader {
    fn new() -> Reader {
        Reader {
            plot: Plot::default(),
            unit: 25_400_000.0,
            has_unit: false,
            digits: None,
            trailing: false,
            incremental: false,
            way: Way::Straight,
            quarter: None,
            region: false,
            at: Pt::default(),
            action: None,
            tool: None,
            tools: HashMap::new(),
            macros: HashMap::new(),
            path: None,
            dark: true,
            motion: Motion::default(),
            whole: Motion::default(),
            offset: Pt::default(),
            swaps_axes: false,
            function: None,
            tag: Tag::default(),
            parts: HashMap::new(),
            names: HashMap::new(),
            repeat: None,
            blocks: Vec::new(),
            turned: HashMap::new(),
            has_stopped: false,
            count: 0,
        }
    }

    fn fault(&mut self, text: impl Into<String>) {
        let text = text.into();
        if self.plot.faults.len() < MOST_FAULTS && !self.plot.faults.contains(&text) {
            self.plot.faults.push(text);
        }
    }

    fn name(&mut self, text: &str) -> Arc<str> {
        if let Some(known) = self.names.get(text) {
            return known.clone();
        }
        let new: Arc<str> = unescape(text).into();
        self.names.insert(text.to_owned(), new.clone());
        new
    }

    fn finish(mut self) -> Result<Plot, String> {
        self.end_path();
        self.end_repeat()?;
        while let Some((_, objects, ..)) = self.blocks.pop() {
            self.fault("a block of shapes has no end");
            self.plot.objects = objects;
        }
        if self.offset != Pt::default() || !self.whole.is_none() {
            for o in &mut self.plot.objects {
                o.what = o.what.moved(&self.whole, self.offset);
            }
        }
        self.plot.parts = self.parts.into_iter().collect::<BTreeMap<_, _>>();
        Ok(self.plot)
    }

    // ---- Commands between percent signs

    fn extended(&mut self, text: &str) -> Result<(), String> {
        let text = joined(text);
        let text = text.trim();
        if let Some(rest) = text.strip_prefix("AM") {
            let (name, body) = rest.split_once('*').unwrap_or((rest, ""));
            match Macro::read(body.split('*')) {
                Ok(m) => _ = self.macros.insert(name.trim().to_owned(), m),
                Err(e) => self.fault(e),
            }
            return Ok(());
        }
        for c in text.split('*').map(str::trim).filter(|c| !c.is_empty()) {
            self.command(c)?;
        }
        Ok(())
    }

    fn command(&mut self, c: &str) -> Result<(), String> {
        let (Some(name), Some(rest)) = (c.get(..2), c.get(2..)) else {
            self.fault(format!("“{c}” is no command"));
            return Ok(());
        };
        let on = |t: &str| t.trim() == "1" || t.trim().eq_ignore_ascii_case("X") || t.trim().eq_ignore_ascii_case("Y");
        match name {
            "FS" => self.format(rest),
            "MO" => {
                self.end_path();
                match rest.trim() {
                    "MM" => self.unit = 1e6,
                    "IN" => self.unit = 25.4e6,
                    other => self.fault(format!("“{other}” is no unit")),
                }
                self.has_unit = true;
            }
            "AD" => self.define(rest),
            "LP" => {
                self.end_path();
                self.dark = !rest.trim().eq_ignore_ascii_case("C");
            }
            "LM" => (self.motion.mirror_x, self.motion.mirror_y) = (rest.contains('X'), rest.contains('Y')),
            "LR" => match number(rest) {
                Some(turn) => self.motion.turn = turn,
                None => self.fault("a turn without its angle"),
            },
            "LS" => match number(rest).filter(|s| *s > 0.0) {
                Some(scale) => self.motion.scale = scale,
                None => self.fault("a scale without its number"),
            },
            "SR" => self.step_and_repeat(rest)?,
            "AB" => self.block(rest)?,
            "TJ" => {}
            "TF" => self.of_file(rest),
            "TA" => {
                if let Some(f) = rest.strip_prefix(".AperFunction,") {
                    self.function = Some(self.name(f));
                }
            }
            "TO" => self.of_object(rest),
            "TD" => self.forget(rest.trim()),
            "IP" => self.plot.negative = rest.trim().starts_with("NEG"),
            "IR" => self.whole.turn = number(rest).unwrap_or(0.0),
            "MI" => {
                self.whole.mirror_x = value_after(rest, 'A').is_some_and(on);
                self.whole.mirror_y = value_after(rest, 'B').is_some_and(on);
            }
            "OF" => {
                let of = |c| value_after(rest, c).and_then(number).unwrap_or(0.0);
                self.offset = pt(round(of('A') * self.unit), round(-of('B') * self.unit));
            }
            "SF" => {
                let of = |c| value_after(rest, c).and_then(number).unwrap_or(1.0);
                let (a, b) = (of('A'), of('B'));
                if a > 0.0 && a == b {
                    self.whole.scale = a;
                } else {
                    self.fault("a picture that is stretched in one direction only is shown as it was before");
                }
            }
            "AS" => self.swaps_axes = rest.trim().starts_with("AY"),
            "IF" => self.fault(format!("a part of the picture is in another file, “{}”", rest.trim())),
            "IN" | "LN" => {
                if self.plot.remarks.len() < MOST_REMARKS {
                    self.plot.remarks.push(rest.to_owned());
                }
            }
            "IJ" | "IO" | "KO" | "PF" | "RO" | "IC" | "ID" => {}
            // Some programs put ordinary words between percent signs.
            _ if name.starts_with(['G', 'X', 'Y', 'D', 'M']) => self.word(c)?,
            _ => self.fault(format!("the command “{name}” is not known")),
        }
        Ok(())
    }

    fn format(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let read = |c: u8| {
            let at = bytes.iter().position(|b| *b == c)?;
            let digit = |i: usize| bytes.get(i).filter(|b| b.is_ascii_digit()).map(|b| u32::from(b - b'0'));
            Some(Digits { whole: digit(at + 1)?, after: digit(at + 2)? })
        };
        let (x, y) = (read(b'X'), read(b'Y'));
        match (x.or(y), y.or(x)) {
            (Some(x), Some(y)) => self.digits = Some((x, y)),
            _ => self.fault("the number of digits is missing in the head"),
        }
        let head = text.split('X').next().unwrap_or("");
        self.trailing = head.contains('T');
        self.incremental = head.contains('I');
    }

    fn define(&mut self, text: &str) {
        let text = text.trim();
        let digits = text.strip_prefix('D').map_or(0, |t| t.bytes().take_while(u8::is_ascii_digit).count());
        let Some(n) = text.get(1..1 + digits).and_then(|n| n.parse::<i64>().ok()) else {
            return self.fault(format!("an aperture without a number, “{text}”"));
        };
        let rest = &text[1 + digits..];
        let (kind, values) = rest.split_once(',').unwrap_or((rest, ""));
        let values: Vec<f64> = values.split(['X', 'x']).filter_map(number).collect();
        let mm = |i: usize| (values.get(i).copied().unwrap_or(0.0).max(0.0) * self.unit).min(LARGEST);
        let hole = |i: usize| round(mm(i));
        let shape = match kind.trim() {
            "C" => holed(Shape::Circle(round(mm(0))), hole(1)),
            "R" => holed(Shape::Rect(pt(round(mm(0)), round(mm(1))), 0.0), hole(2)),
            "O" => holed(Shape::Oval(pt(round(mm(0)), round(mm(1))), 0.0), hole(2)),
            "P" => {
                let n = values.get(1).copied().unwrap_or(0.0) as usize;
                let turn = values.get(2).copied().unwrap_or(0.0);
                holed(regular(n.clamp(3, 12), mm(0), turn), hole(3))
            }
            name => match self.macros.get(name).map(|m| m.shape(&values, self.unit)) {
                Some(Ok(shape)) => shape,
                Some(Err(e)) => return self.fault(e),
                None => return self.fault(format!("the shape “{name}” is not described")),
            },
        };
        self.tools.insert(n, (Tool::Stamp(Stamp::new(shape)), self.function.clone()));
    }

    fn of_file(&mut self, text: &str) {
        if let Some(f) = text.strip_prefix(".FileFunction,") {
            self.plot.function = Some(unescape(f));
        } else if let Some(p) = text.strip_prefix(".FilePolarity,") {
            // The mask is said to be negative though it is drawn as openings, as for all programs.
            let is_mask = self.plot.function.as_ref().is_some_and(|f| f.starts_with("Soldermask"));
            self.plot.negative |= p.trim() == "Negative" && !is_mask;
        } else if let Some(p) = text.strip_prefix(".GenerationSoftware,") {
            let mut names = p.split(',').map(|t| unescape(t.trim()));
            let (maker, program) = (names.next().unwrap_or_default(), names.next().unwrap_or_default());
            self.plot.program = [program, maker].into_iter().find(|n| !n.is_empty());
        }
    }

    fn of_object(&mut self, text: &str) {
        // A line that was drawn before still has the old ones.
        if !self.region {
            self.end_path();
        }
        let mut all = text.split(',');
        let key = all.next().unwrap_or("").trim();
        let mut next = || all.next().unwrap_or("").trim().to_owned();
        match key {
            ".N" => {
                let net = next();
                self.tag.net = Some(self.name(&net));
            }
            ".P" => {
                let (part, pad, pin) = (next(), next(), next());
                self.tag.pad = Some((self.name(&part), self.name(&pad)));
                self.tag.pin = (!pin.is_empty()).then(|| self.name(&pin));
            }
            ".C" => {
                let part = next();
                self.tag.part = Some(self.name(&part));
            }
            _ => {
                let Some(part) = self.tag.part.clone().or_else(|| Some(self.tag.pad.clone()?.0)) else { return };
                let value = unescape(&next());
                let part = self.parts.entry(part).or_default();
                match key {
                    ".CVal" => part.value = value,
                    ".CFtp" => part.package = value,
                    ".CPgN" if part.package.is_empty() => part.package = value,
                    ".CMfr" => part.maker = value,
                    ".CMPN" => part.order_number = value,
                    ".CRot" => part.turn = number(&value),
                    _ => {}
                }
            }
        }
    }

    fn forget(&mut self, what: &str) {
        // A line that was drawn before still has the old ones.
        if !self.region {
            self.end_path();
        }
        match what {
            "" => (self.tag, self.function) = (Tag::default(), None),
            ".AperFunction" => self.function = None,
            ".N" => self.tag.net = None,
            ".P" => (self.tag.pad, self.tag.pin) = (None, None),
            ".C" => self.tag.part = None,
            _ => {}
        }
    }

    fn step_and_repeat(&mut self, text: &str) -> Result<(), String> {
        self.end_path();
        self.end_repeat()?;
        let of = |c| value_after(text, c).and_then(number);
        let count = |c| of(c).unwrap_or(1.0).clamp(0.0, 1e6) as usize;
        let count = (count('X'), count('Y'));
        if count.0 * count.1 > 1 {
            let by = (of('I').unwrap_or(0.0) * self.unit, of('J').unwrap_or(0.0) * self.unit);
            self.repeat = Some(Repeat { from: self.plot.objects.len(), count, by });
        }
        Ok(())
    }

    fn end_repeat(&mut self) -> Result<(), String> {
        let Some(r) = self.repeat.take() else { return Ok(()) };
        let own = self.plot.objects[r.from.min(self.plot.objects.len())..].to_vec();
        self.expect(own.len().saturating_mul((r.count.0 * r.count.1).saturating_sub(1)))?;
        for x in 0..r.count.0 {
            for y in 0..r.count.1 {
                if (x, y) != (0, 0) {
                    let by = pt(round(x as f64 * r.by.0), round(-(y as f64) * r.by.1));
                    let copy = |o: &Object| Object { what: o.what.moved(&Motion::default(), by), ..o.clone() };
                    self.plot.objects.extend(own.iter().map(copy));
                }
            }
        }
        Ok(())
    }

    /// Counts what will be drawn, and ends it if a file asks for far too much.
    fn expect(&mut self, more: usize) -> Result<(), String> {
        self.count = self.count.saturating_add(more);
        if self.count > MOST_OBJECTS {
            return Err("it asks for more shapes than any board has, so it is damaged".to_owned());
        }
        Ok(())
    }

    fn block(&mut self, text: &str) -> Result<(), String> {
        self.end_path();
        if let Some(n) = text.trim().strip_prefix('D').and_then(|n| n.parse().ok()) {
            if self.blocks.len() >= DEEPEST {
                return Err("it has blocks inside blocks without an end, so it is damaged".to_owned());
            }
            let outer = std::mem::take(&mut self.plot.objects);
            self.blocks.push((n, outer, self.motion, self.dark));
            (self.motion, self.dark) = (Motion::default(), true);
        } else if let Some((n, outer, motion, dark)) = self.blocks.pop() {
            let own = std::mem::replace(&mut self.plot.objects, outer);
            self.tools.insert(n, (Tool::Block(Arc::new(own)), None));
            (self.motion, self.dark) = (motion, dark);
        } else {
            self.fault("a block of shapes ends that never began");
        }
        Ok(())
    }

    // ---- Words that draw

    fn word(&mut self, text: &str) -> Result<(), String> {
        let trimmed = text.trim_start();
        for sign in ["G04", "G4 ", "G4,"] {
            if let Some(remark) = trimmed.strip_prefix(sign) {
                return { self.remark(remark); Ok(()) };
            }
        }
        let text = joined(trimmed);
        if !text.is_ascii() {
            self.fault("some characters are damaged");
            return Ok(());
        }
        let bytes = text.as_bytes();
        let (mut x, mut y, mut i, mut j) = (None, None, None, None);
        let mut action = None;
        let mut at = 0;
        while at < bytes.len() {
            let letter = bytes[at].to_ascii_uppercase();
            at += 1;
            if letter.is_ascii_whitespace() {
                continue;
            }
            let start = at;
            while bytes.get(at).is_some_and(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')) {
                at += 1;
            }
            let value = &text[start..at];
            match letter {
                b'G' => self.general(value.parse().unwrap_or(-1)),
                b'D' => match value.parse::<i64>().unwrap_or(-1) {
                    1 => action = Some(Action::Draw),
                    2 => action = Some(Action::Move),
                    3 => action = Some(Action::Flash),
                    n if n >= 10 => {
                        self.end_path();
                        self.tool = Some(n);
                    }
                    _ => self.fault(format!("“D{value}” is no command")),
                },
                b'M' => {
                    if matches!(value.parse::<i64>(), Ok(0 | 2 | 30)) {
                        self.has_stopped = true;
                    }
                }
                b'X' => x = Some(value),
                b'Y' => y = Some(value),
                b'I' => i = Some(value),
                b'J' => j = Some(value),
                b'N' => {}
                _ => {
                    // Text, or a file that is something else.
                    let start: String = text.chars().take(24).collect();
                    self.fault(format!("“{start}” is not understood"));
                    return Ok(());
                }
            }
        }
        if x.is_none() && y.is_none() && action.is_none() && i.is_none() && j.is_none() {
            return Ok(());
        }
        let [x, y] = [(x, false), (y, true)].map(|(v, is_y)| v.map(|v| self.coordinate(v, is_y)));
        let [i, j] = [(i, false), (j, true)].map(|(v, is_y)| v.map_or(0.0, |v| self.coordinate(v, is_y)));
        let to = self.target(x, y);
        // One that says nothing goes on like the one before.
        let action = action.or(self.action).unwrap_or(Action::Move);
        self.action = Some(action);
        self.act(action, to, Vec2::new(i, -j))
    }

    fn remark(&mut self, text: &str) {
        let text = joined(text);
        let text = text.trim();
        // Attributes for programs that do not know them stand in remarks.
        if let Some(own) = text.strip_prefix("#@!") {
            let own = own.trim().trim_matches('%');
            if let (Some(name), Some(rest)) = (own.get(..2), own.get(2..)) {
                match name {
                    "TF" => self.of_file(rest),
                    "TA" => {
                        if let Some(f) = rest.strip_prefix(".AperFunction,") {
                            self.function = Some(self.name(f));
                        }
                    }
                    "TO" => self.of_object(rest),
                    "TD" => self.forget(rest.trim()),
                    _ => {}
                }
            }
            return;
        }
        if self.plot.remarks.len() < MOST_REMARKS && !text.is_empty() {
            self.plot.remarks.push(text.to_owned());
        }
    }

    fn general(&mut self, n: i64) {
        match n {
            0 | 1 | 10 | 11 | 12 => self.way = Way::Straight,
            2 => self.way = Way::Clockwise,
            3 => self.way = Way::Counter,
            36 => {
                self.end_path();
                self.region = true;
            }
            37 => {
                self.end_path();
                self.region = false;
            }
            54 | 55 => {}
            70 => (self.unit, self.has_unit) = (25.4e6, true),
            71 => (self.unit, self.has_unit) = (1e6, true),
            74 => self.quarter = Some(true),
            75 => self.quarter = Some(false),
            90 => self.incremental = false,
            91 => self.incremental = true,
            _ => self.fault(format!("the command “G{n:02}” is not known")),
        }
    }

    /// A length in nanometres, with y still going up.
    fn coordinate(&mut self, text: &str, is_y: bool) -> f64 {
        if text.contains('.') {
            return number(text).unwrap_or(0.0) * self.unit;
        }
        let (sign, digits) = match text.as_bytes().first() {
            Some(b'-') => (-1.0, &text[1..]),
            Some(b'+') => (1.0, &text[1..]),
            _ => (1.0, text),
        };
        let Some((of_x, of_y)) = self.digits else {
            self.fault("nothing says how many digits the numbers have, so 2 before and 4 after the point were taken");
            self.digits = Some((Digits { whole: 2, after: 4 }, Digits { whole: 2, after: 4 }));
            return self.coordinate(text, is_y);
        };
        let form = if is_y { of_y } else { of_x };
        let Ok(value) = digits.parse::<u64>() else {
            if !digits.is_empty() {
                self.fault("some numbers are too long or damaged");
            }
            return 0.0;
        };
        let after = if self.trailing {
            // Zeros at the end are left out.
            digits.len() as i32 - form.whole as i32
        } else {
            form.after as i32
        };
        // Whole nanometres stay exact this way.
        sign * (value as f64 * self.unit) / 10f64.powi(after)
    }

    fn target(&self, x: Option<f64>, y: Option<f64>) -> Pt {
        let (x, y) = if self.swaps_axes { (y, x) } else { (x, y) };
        let on = |new: Option<f64>, old: Nm, sign: f64| match new {
            Some(v) if self.incremental => round(f64::from(old) + sign * v),
            Some(v) => round(sign * v),
            None => old,
        };
        pt(on(x, self.at.x, 1.0), on(y, self.at.y, -1.0))
    }

    fn act(&mut self, action: Action, to: Pt, middle: Vec2) -> Result<(), String> {
        let from = std::mem::replace(&mut self.at, to);
        match action {
            Action::Move => self.end_path(),
            Action::Flash => {
                self.end_path();
                self.flash(to)?;
            }
            Action::Draw => {
                let arc = match self.way {
                    Way::Straight => None,
                    way => self.center(from, to, middle, way == Way::Clockwise),
                };
                self.expect(1)?;
                let path = self.path.get_or_insert_with(|| Path { start: from, steps: Vec::new() });
                path.steps.push(Step { to, arc });
            }
        }
        Ok(())
    }

    /// The middle of an arc's circle. `None` if it is a line in truth.
    fn center(&mut self, from: Pt, to: Pt, middle: Vec2, clockwise: bool) -> Option<(Vec2, bool)> {
        let start = from.vec();
        let miss = |c: Vec2| ((start - c).length() - (to.vec() - c).length()).abs();
        let full = start + middle;
        let is_right = |c: Vec2| miss(c) <= (start - c).length() * 0.02 + 2_000.0;
        let quarter = self.quarter.unwrap_or_else(|| from != to && !is_right(full));
        if !quarter {
            if middle.length() < 1.0 || from != to && from.distance(to) < 1.0 {
                return None;
            }
            if from != to && !is_right(full) {
                self.fault("some arcs do not end on their circle");
            }
            return Some((full, clockwise));
        }
        if from == to {
            return None;
        }
        // The signs are left out, so all four middles are tried.
        let (i, j) = (middle.x.abs(), middle.y.abs());
        let all = [(i, j), (-i, j), (i, -j), (-i, -j)].map(|(x, y)| start + Vec2::new(x, y));
        let sweep = |c: Vec2| {
            let (a, b) = (start - c, to.vec() - c);
            let turn = (a.cross(b)).atan2(a.dot(b));
            // Clockwise as one sees it is positive with y down.
            if clockwise { turn } else { -turn }
        };
        let fits = all.into_iter().filter(|c| (-1e-4..=std::f64::consts::FRAC_PI_2 + 0.02).contains(&sweep(*c)));
        let best = fits.min_by(|a, b| miss(*a).total_cmp(&miss(*b)));
        if best.is_none() {
            self.fault("some arcs do not end on their circle");
        }
        best.map(|c| (c, clockwise))
    }

    fn tag_now(&self, function: Option<Arc<str>>) -> Tag {
        Tag { function, ..self.tag.clone() }
    }

    fn end_path(&mut self) {
        let Some(path) = self.path.take() else { return };
        if self.region {
            let what = What::Area(path);
            let tag = self.tag_now(self.function.clone());
            return self.plot.objects.push(Object { what, dark: self.dark, tag });
        }
        let Some((tool, function)) = self.tool.and_then(|t| self.tools.get(&t)).cloned() else {
            let what = self.tool.map_or("a line comes before any aperture".to_owned(), |t| format!("the aperture D{t} is not described"));
            return self.fault(what);
        };
        let Tool::Stamp(stamp) = tool else {
            return self.fault("a line cannot be drawn with a block of shapes");
        };
        let stamp = self.turned_stamp(&stamp);
        let tag = self.tag_now(function);
        if let Shape::Circle(d) = stamp.shape {
            let what = What::Line(d, path);
            return self.plot.objects.push(Object { what, dark: self.dark, tag });
        }
        let shape = swept(&stamp, &path);
        let what = What::Shape(Arc::new(shape));
        self.plot.objects.push(Object { what, dark: self.dark, tag });
    }

    /// The shape as it is turned now.
    fn turned_stamp(&mut self, stamp: &Arc<Stamp>) -> Arc<Stamp> {
        if self.motion.is_none() {
            return stamp.clone();
        }
        let m = self.motion;
        let key = (Arc::as_ptr(stamp) as usize, [m.turn.to_bits(), m.scale.to_bits()], [m.mirror_x, m.mirror_y]);
        self.turned.entry(key).or_insert_with(|| Stamp::new(stamp.shape.moved(&m))).clone()
    }

    fn flash(&mut self, at: Pt) -> Result<(), String> {
        let Some((tool, function)) = self.tool.and_then(|t| self.tools.get(&t)).cloned() else {
            let what = self.tool.map_or("a shape comes before any aperture".to_owned(), |t| format!("the aperture D{t} is not described"));
            self.fault(what);
            return Ok(());
        };
        match tool {
            Tool::Stamp(stamp) => {
                self.expect(1)?;
                let what = What::Flash(at, self.turned_stamp(&stamp));
                let tag = self.tag_now(function);
                self.plot.objects.push(Object { what, dark: self.dark, tag });
            }
            Tool::Block(own) => {
                self.expect(own.len())?;
                for o in own.iter() {
                    let what = o.what.moved(&self.motion, at);
                    self.plot.objects.push(Object { what, dark: o.dark == self.dark, tag: o.tag.clone() });
                }
            }
        }
        Ok(())
    }
}

/// The number after a letter, as in `X3Y2I5.0J4.0`.
fn value_after(text: &str, letter: char) -> Option<&str> {
    let rest = &text[text.find(letter)? + letter.len_utf8()..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// What a shape covers on its way along a path.
pub fn swept(stamp: &Stamp, path: &Path) -> PolySet {
    let shape = stamp.area();
    let mut out = PolySet::new();
    let mut put = |at: Pt, area: &PolySet| {
        let mut area = area.clone();
        area.shift(at);
        out.append(area);
    };
    if let Shape::Free(_) = stamp.shape {
        put(path.start, shape);
    }
    for (a, mid, b) in path.pieces() {
        let points = match mid {
            Some(mid) => ecad_geom::Arc { start: a, mid, end: b }.points(crate::model::ERROR),
            None => vec![a, b],
        };
        for w in points.windows(2) {
            let mut both = shape.clone();
            both.shift(w[0]);
            let mut end = shape.clone();
            end.shift(w[1]);
            both.append(end);
            // Each of the simple shapes covers what lies between both ends.
            put(Pt::default(), &both.hull());
        }
    }
    if path.steps.is_empty() || out.is_empty() {
        let mut one = shape.clone();
        one.shift(path.start);
        out.append(one);
    }
    out.simplify();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plot(body: &str) -> Plot {
        read(format!("%FSLAX24Y24*%%MOMM*%{body}M02*").as_bytes()).unwrap()
    }

    fn mm(x: f64, y: f64) -> Pt {
        pt(round(x * 1e6), round(-y * 1e6))
    }

    #[test]
    fn lines_flashes_and_areas() {
        let p = plot("%ADD10C,0.2*%%ADD11R,1X2*%D10*X0Y0D02*X10000D01*Y5000D01*D11*X20000Y20000D03*G36*X0Y0D02*X1000D01*Y1000D01*X0Y0D01*G37*");
        assert!(p.faults.is_empty(), "{:?}", p.faults);
        let What::Line(200_000, path) = &p.objects[0].what else { panic!() };
        assert_eq!((path.start, path.end(), path.steps.len()), (mm(0.0, 0.0), mm(1.0, 0.5), 2));
        assert_eq!(p.objects[1].what, What::Flash(mm(2.0, 2.0), Stamp::new(Shape::Rect(pt(1_000_000, 2_000_000), 0.0))));
        assert_eq!(p.objects[2].what.area().area(), 5e9);
    }

    #[test]
    fn numbers() {
        let at = |head: &str, body: &str| {
            let p = read(format!("%{head}*%%ADD10C,1*%D10*{body}D03*M02*").as_bytes()).unwrap();
            let What::Flash(at, _) = p.objects[0].what else { panic!() };
            at
        };
        assert_eq!(at("FSLAX25Y25*MOIN", "X100000Y-50000"), pt(25_400_000, 12_700_000));
        assert_eq!(at("FSTAX24Y24*MOMM", "X01Y1"), pt(1_000_000, -10_000_000));
        assert_eq!(at("FSLAX46Y46*MOMM", "X1234567Y1"), pt(1_234_567, -1));
        assert_eq!(at("FSLAX24Y24*MOMM", "X1.5Y1"), pt(1_500_000, -100));
    }

    #[test]
    fn arcs() {
        // A quarter with and without signs, and a whole circle.
        let p = plot("%ADD10C,0.1*%D10*X10000Y0D02*G75*G03*X0Y10000I-10000J0D01*G74*X10000Y0D02*X0Y10000I10000J0D01*G75*X10000Y0D02*I-10000D01*");
        assert!(p.faults.is_empty(), "{:?}", p.faults);
        let mid = |i: usize| match &p.objects[i].what {
            What::Line(_, path) => path.pieces().next().unwrap().1.unwrap(),
            _ => panic!(),
        };
        let near = |a: Pt, b: Pt| assert!(a.distance(b) < 3.0, "{a:?} {b:?}");
        near(mid(0), mm(0.5f64.sqrt(), 0.5f64.sqrt()));
        near(mid(1), mid(0));
        near(mid(2), mm(-1.0, 0.0));
    }

    #[test]
    fn repeats_and_blocks() {
        let p = plot("%ADD10C,1*%%SRX3Y2I5J4*%D10*X0Y0D03*%SR*%X90000D03*");
        assert_eq!(p.objects.len(), 7);
        assert_eq!(p.bounds().unwrap().min.y, -4_000_000 - 707_200);
        let p = plot("%ADD10R,2X1*%%ABD12*%D10*X10000Y0D03*%AB*%D12*%LR90*%X0Y0D03*%LMX*%%LR0*%X0Y0D03*");
        assert_eq!(p.objects[0].what, What::Flash(mm(0.0, 1.0), Stamp::new(Shape::Rect(pt(2_000_000, 1_000_000), 90.0))));
        let What::Flash(at, _) = p.objects[1].what else { panic!() };
        assert_eq!(at, mm(-1.0, 0.0));
        let endless = "%SRX1000000Y1000000I1J1*%D10*X0Y0D03*%SR*%";
        assert!(read(format!("%FSLAX24Y24*%%MOMM*%%ADD10C,1*%{endless}M02*").as_bytes()).is_err());
    }

    #[test]
    fn taking_away() {
        let p = plot("%ADD10C,0.5*%%ADD11C,1*%G36*X0Y0D02*X100000D01*Y100000D01*X0D01*Y0D01*G37*D10*X0Y200000D02*X100000D01*%LPC*%D11*X50000Y50000D03*%LPD*%D10*X50000Y50000D03*");
        let flat = p.clone().flattened();
        assert!(flat.objects.iter().all(|o| o.dark));
        assert_eq!(flat.objects.len(), 3);
        // The line far away is still one.
        assert!(matches!(flat.objects[1].what, What::Line(..)));
        let (a, b) = (p.picture().area(), flat.picture().area());
        assert!((a - b).abs() < 1e6, "{a} {b}");
        assert_eq!(p.picture().polygons.len(), 3);
    }

    #[test]
    fn owners() {
        let p = plot("%TF.FileFunction,Copper,L1,Top*%%TA.AperFunction,ViaPad*%%ADD10C,0.6*%%TD*%%TO.N,A\\u002CB*%%TO.P,R1,2,OUT*%D10*X0Y0D03*%TD*%X1Y1D03*");
        assert_eq!(p.function.as_deref(), Some("Copper,L1,Top"));
        let t = &p.objects[0].tag;
        assert_eq!((t.net.as_deref(), t.function.as_deref(), t.pin.as_deref()), (Some("A,B"), Some("ViaPad"), Some("OUT")));
        assert_eq!(t.pad, Some(("R1".into(), "2".into())));
        assert_eq!(p.objects[1].tag.net, None);
        let old = plot("G04 #@! TA.AperFunction,SMDPad,CuDef*%ADD10C,0.6*%G04 #@! TD*D10*X0Y0D03*");
        assert_eq!(old.objects[0].tag.function.as_deref(), Some("SMDPad,CuDef"));
    }

    #[test]
    fn damaged() {
        let whole = "%FSLAX24Y24*%%MOMM*%%AMA*21,1,$1,$2,0,0,0*%%ADD10A,1X2*%D10*X0Y0D03*%ADD11C,1*%D11*X0Y0D02*G03*X100Y100I50J50D01*M02*";
        for n in 0..whole.len() {
            let _ = read(&whole.as_bytes()[..n]);
            let mut other = whole.as_bytes().to_vec();
            for with in [b'*', b'%', b'9', 0xff] {
                other[n] = with;
                let _ = read(&other).map(|p| p.flattened().picture());
            }
        }
        assert!(read(b"PK\x03\x04").is_err());
        let cut = read(&whole.as_bytes()[..90]).unwrap();
        assert!(!cut.faults.is_empty());
    }
}
