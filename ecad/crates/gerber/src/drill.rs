//! Reads drill files: Excellon, in the many ways in which programs write it.
//!
//! Most of them don't say everything: how many digits are behind the point, or which zeros are
//! left out. So a file is read as it claims to be, and again in other ways if its holes are not
//! where the pads are.

use ecad_say::{Said, say};
use crate::model::{Motion, Path, Step};
use ecad_geom::{Nm, Pt, Vec2, pt, round};
use std::collections::HashMap;
use std::sync::Arc;

const MOST_HOLES: usize = 4_000_000;
const MOST_FAULTS: usize = 40;

#[derive(Clone, PartialEq, Debug)]
pub struct Hole {
    pub at: Pt,
    /// A slot, or a way that is milled.
    pub way: Option<Path>,
    pub size: Nm,
    /// `None` if the file does not say.
    pub plated: Option<bool>,
    /// Such as `ViaDrill`.
    pub function: Option<Arc<str>>,
}

impl Hole {
    pub(crate) fn is_near(&self) -> bool {
        let at = Path { start: self.at, steps: Vec::new() };
        at.is_near(self.size) && self.way.as_ref().is_none_or(|w| w.is_near(self.size))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zeros {
    /// Zeros in front are left out, so numbers count from the last digit.
    WithoutLeading,
    /// Zeros at the end are left out, so numbers count from the first digit.
    WithoutTrailing,
}

/// How numbers are written that have no point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Form {
    pub inches: bool,
    pub whole: u32,
    pub after: u32,
    pub zeros: Zeros,
}

#[derive(Clone, Debug)]
pub struct Drills {
    pub holes: Vec<Hole>,
    /// Copper layers from and to, counted from 1 at the front, if the file says so.
    pub span: Option<(u32, u32)>,
    pub remarks: Vec<String>,
    pub program: Option<String>,
    pub faults: Vec<Said>,
    pub form: Form,
    /// The file itself says all of [`Drills::form`].
    pub is_sure: bool,
    /// Every number has a point, so the form plays no part.
    pub has_points: bool,
}

/// Whether a file that begins like this is a drill file.
pub fn is_one(head: &[u8]) -> bool {
    let head = &head[..head.len().min(1 << 14)];
    if head.contains(&0) || head.contains(&b'*') && head.windows(3).any(|w| w == b"%FS" || w == b"%MO") {
        return false;
    }
    let text = String::from_utf8_lossy(head);
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    let has = |what: &str| lines().any(|l| l == what);
    if has("M48") {
        return true;
    }
    // Without a head: tools and places, each in a line of its own.
    let place = |l: &str| {
        let l = l.strip_prefix("G00").unwrap_or(l);
        l.starts_with(['X', 'Y']) && l.len() > 1 && l.bytes().all(|b| b.is_ascii_digit() || b"XYGR+-.".contains(&b))
    };
    let tool = |l: &str| l.starts_with('T') && l[1..].starts_with(|c: char| c.is_ascii_digit());
    let begins = lines().next().is_some_and(|l| l == "%" || l.starts_with(';') || tool(l));
    begins && lines().any(tool) && lines().filter(|l| place(l)).take(2).count() > 0
        && lines().filter(|l| !l.starts_with(';')).all(|l| l.len() < 100)
}

struct Tool {
    size: Nm,
    plated: Option<bool>,
    function: Option<Arc<str>>,
}

struct Reader<'a> {
    out: Drills,
    /// Wanted by the caller, whatever the file says.
    forced: Option<Form>,
    has_unit: bool,
    has_digits: bool,
    has_zeros: bool,
    header: bool,
    incremental: bool,
    tools: HashMap<u32, Tool>,
    tool: Option<u32>,
    at: Vec2,
    zero: Vec2,
    /// Moves along a way instead of drilling.
    routes: bool,
    down: bool,
    has_downs: bool,
    way: u8,
    path: Option<Path>,
    plated: Option<bool>,
    of_file: Option<bool>,
    function: Option<Arc<str>>,
    /// Where a pattern that is repeated begins, and how far it was moved.
    pattern: Option<(usize, Option<usize>, Vec2)>,
    text: &'a str,
}

/// Reads a file as it says, or in another form.
pub fn read(data: &[u8], forced: Option<Form>) -> Result<Drills, Said> {
    if data.contains(&0) {
        return Err(say!("it is no text, so it is no drill file or it is damaged"));
    }
    let text = String::from_utf8_lossy(data);
    let form = forced.unwrap_or(Form { inches: true, whole: 2, after: 4, zeros: Zeros::WithoutLeading });
    let mut r = Reader {
        out: Drills {
            holes: Vec::new(),
            span: None,
            remarks: Vec::new(),
            program: None,
            faults: Vec::new(),
            form,
            is_sure: false,
            has_points: true,
        },
        forced,
        has_unit: false,
        has_digits: false,
        has_zeros: false,
        header: false,
        incremental: false,
        tools: HashMap::new(),
        tool: None,
        at: Vec2::new(0.0, 0.0),
        zero: Vec2::new(0.0, 0.0),
        routes: false,
        down: false,
        has_downs: text.lines().any(|l| l.trim().starts_with("M15")),
        way: 1,
        path: None,
        plated: None,
        of_file: None,
        function: None,
        pattern: None,
        text: &text,
    };
    r.read_remarks_first();
    let mut has_end = false;
    for line in text.lines() {
        let line = line.trim().trim_end_matches('*').trim_end();
        if line.is_empty() {
            continue;
        }
        if matches!(line, "M30" | "M00") {
            has_end = true;
            break;
        }
        r.line(line);
        if r.out.holes.len() > MOST_HOLES {
            return Err(say!("it asks for more holes than any board has, so it is damaged"));
        }
    }
    r.end_way();
    if !has_end {
        r.fault(say!("the end of the drill file is missing, so there may be more holes"));
    }
    let mut out = r.out;
    let before = out.holes.len();
    out.holes.retain(Hole::is_near);
    if out.holes.len() < before {
        out.faults.push(crate::model::far_away(before - out.holes.len()));
    }
    out.is_sure = r.has_unit && r.has_digits && r.has_zeros;
    Ok(out)
}

/// The number after a letter.
fn value<'t>(text: &'t str, letter: char) -> Option<&'t str> {
    let rest = &text[text.find(letter)? + letter.len_utf8()..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(rest.len());
    Some(&rest[..end]).filter(|t| !t.is_empty())
}

/// `2:4`, `2.4` or `{2:4/`: digits before and after the point.
fn digits(text: &str) -> Option<(u32, u32)> {
    let text = text.trim_start_matches([' ', '=', '{', ':']);
    let b = text.as_bytes();
    let digit = |i: usize| b.get(i).filter(|b| b.is_ascii_digit()).map(|b| u32::from(b - b'0'));
    let (whole, after) = (digit(0)?, digit(2)?);
    (matches!(b.get(1), Some(b':' | b'.')) && digit(3).is_none()).then_some((whole, after))
}

impl Reader<'_> {
    fn fault(&mut self, text: impl Into<Said>) {
        let text = text.into();
        if self.out.faults.len() < MOST_FAULTS && !self.out.faults.contains(&text) {
            self.out.faults.push(text);
        }
    }

    fn set_unit(&mut self, inches: bool) {
        self.has_unit = true;
        if self.forced.is_none() {
            let f = &mut self.out.form;
            if f.inches != inches && !self.has_digits {
                (f.whole, f.after) = if inches { (2, 4) } else { (3, 3) };
            }
            f.inches = inches;
        }
    }

    fn set_digits(&mut self, whole: u32, after: u32) {
        self.has_digits = true;
        if self.forced.is_none() {
            (self.out.form.whole, self.out.form.after) = (whole, after);
        }
    }

    fn set_zeros(&mut self, zeros: Zeros) {
        self.has_zeros = true;
        if self.forced.is_none() {
            self.out.form.zeros = zeros;
        }
    }

    /// Remarks that hold for all of the file, wherever they stand.
    fn read_remarks_first(&mut self) {
        let text = self.text;
        for line in text.lines().map(str::trim).filter(|l| l.starts_with(';')).take(400) {
            let own = line.trim_start_matches(';').trim();
            let low = own.to_lowercase();
            if self.out.remarks.len() < 60 {
                self.out.remarks.push(own.to_owned());
            }
            if let Some(form) = low.strip_prefix("file_format") {
                if let Some((w, a)) = digits(form) {
                    self.set_digits(w, a);
                }
            } else if let Some(form) = low.strip_prefix("format") {
                // KiCad's and that of PADS and Xpedition.
                if form.contains("inch") {
                    self.set_unit(true);
                } else if form.contains("metric") || form.contains("mm") {
                    self.set_unit(false);
                }
                if let Some((w, a)) = digits(form) {
                    self.set_digits(w, a);
                }
                if form.contains("suppress leading") {
                    self.set_zeros(Zeros::WithoutLeading);
                } else if form.contains("suppress trailing") {
                    self.set_zeros(Zeros::WithoutTrailing);
                } else if form.contains("keep zeros") {
                    self.set_zeros(Zeros::WithoutLeading);
                }
            } else if let Some(f) = own.strip_prefix("#@! TF.FileFunction,") {
                let mut all = f.split(',');
                self.of_file = match all.next() {
                    Some("Plated") => Some(true),
                    Some("NonPlated") => Some(false),
                    _ => None,
                };
                let mut number = || all.next()?.trim().parse::<u32>().ok();
                self.out.span = number().zip(number());
            } else if let Some(p) = own.strip_prefix("#@! TF.GenerationSoftware,") {
                self.out.program = p.split(',').nth(1).or(p.split(',').next()).map(str::to_owned);
            } else if let Some(rest) = low.strip_prefix("contents:") {
                self.of_file = Some(!rest.contains("non-plated"));
            }
            self.allegro_tool(own);
        }
    }

    /// `T01 Holesize 1. = 12.0 Tolerance = +0.0/-0.0 PLATED MILS Quantity = 241`
    fn allegro_tool(&mut self, own: &str) {
        let Some((head, rest)) = own.split_once("Holesize") else { return };
        let Some((number, rest)) = rest.split_once('=') else { return };
        let words: Vec<&str> = rest.split_whitespace().collect();
        let Some(size) = words.first().and_then(|w| w.parse::<f64>().ok()) else { return };
        let number = number.trim().trim_end_matches('.').parse::<u32>().ok();
        let Some(tool) = head.trim().strip_prefix('T').and_then(|t| t.parse().ok()).or(number) else { return };
        let has = |w: &str| words.iter().any(|x| x.eq_ignore_ascii_case(w));
        let plated = if has("NON_PLATED") { Some(false) } else if has("PLATED") { Some(true) } else { None };
        let unit = if has("MILS") {
            25_400.0
        } else if has("MM") || has("MILLIMETERS") {
            1e6
        } else if has("INCH") || has("INCHES") {
            25.4e6
        } else {
            return;
        };
        // The numbers of such a file have the unit of its list.
        if !self.has_unit {
            self.set_unit(unit != 1e6);
            self.has_unit = false;
        }
        self.tools.insert(tool, Tool { size: round(size * unit), plated, function: None });
    }

    fn remark(&mut self, line: &str) {
        let own = line.trim_start_matches(';').trim();
        if let Some(kind) = own.strip_prefix("TYPE=") {
            self.plated = match kind.trim() {
                "PLATED" => Some(true),
                "NON_PLATED" | "NONPLATED" => Some(false),
                _ => self.plated,
            };
        } else if let Some(f) = own.strip_prefix("#@! TA.AperFunction,") {
            // Newer files say here too whether it is plated: `Plated,PTH,ViaDrill`.
            let f = f.trim();
            let rest = match f.split_once(',') {
                Some(("Plated", rest)) => (Some(true), rest),
                Some(("NonPlated", rest)) => (Some(false), rest),
                _ => (None, f),
            };
            self.plated = rest.0.or(self.plated);
            let f = ["PTH,", "NPTH,", "Buried,", "Blind,"].iter().find_map(|p| rest.1.strip_prefix(p)).unwrap_or(rest.1);
            self.function = Some(f.into());
        } else if own.starts_with("#@! TD") {
            self.function = None;
        }
    }

    fn line(&mut self, line: &str) {
        if line.starts_with(';') {
            return self.remark(line);
        }
        let bytes = line.as_bytes();
        match line {
            "M48" => return self.header = true,
            "%" | "M95" => return self.header = false,
            "M71" => return self.set_unit(false),
            "M72" => return self.set_unit(true),
            "G90" => return self.incremental = false,
            "G91" => return self.incremental = true,
            "G05" | "G81" => {
                self.end_way();
                return self.routes = false;
            }
            _ => {}
        }
        let up = line.to_ascii_uppercase();
        for (name, inches) in [("INCH", true), ("METRIC", false), ("M71,", false), ("M72,", true)] {
            if let Some(rest) = up.strip_prefix(name) {
                self.set_unit(inches);
                for part in rest.split(',').map(str::trim) {
                    match part {
                        // These name the zeros that are kept.
                        "LZ" => self.set_zeros(Zeros::WithoutTrailing),
                        "TZ" => self.set_zeros(Zeros::WithoutLeading),
                        p if !p.is_empty() && p.bytes().all(|b| b == b'0' || b == b'.') => {
                            if let Some((w, a)) = p.split_once('.') {
                                self.set_digits(w.len() as u32, a.len() as u32);
                            }
                        }
                        _ => {}
                    }
                }
                return;
            }
        }
        if up.starts_with("ICI") {
            return self.incremental = up.ends_with("ON");
        }
        if !line.is_ascii() {
            return self.fault(say!("some characters in the drill file are damaged"));
        }
        match bytes[0] {
            b'T' => self.tool_line(line),
            b'G' | b'X' | b'Y' | b'A' | b'I' | b'J' | b'R' if !self.header => self.move_line(line),
            b'M' => self.machine(line),
            // The head has settings of machines that say nothing about the holes.
            _ if self.header => {}
            b'%' | b'F' | b'S' | b'C' | b'N' | b'V' | b'D' | b'(' | b'/' | b'P' | b'Z' | b'H' => {}
            _ => {
                let start: String = line.chars().take(24).collect();
                self.fault(say!("“{start}” is not understood"));
            }
        }
    }

    fn machine(&mut self, line: &str) {
        let number = line[1..].bytes().take_while(u8::is_ascii_digit).count();
        match line[1..1 + number].parse::<u32>() {
            Ok(15) => self.down = true,
            Ok(16 | 17) => {
                self.end_way();
                self.down = false;
            }
            // A pattern begins, ends, is there again, and is done with.
            Ok(25) => self.pattern = Some((self.out.holes.len(), None, Vec2::new(0.0, 0.0))),
            Ok(1) => {
                if let Some(p) = &mut self.pattern {
                    p.1 = Some(self.out.holes.len());
                }
            }
            Ok(2) => self.repeat(line),
            Ok(8) => self.pattern = None,
            _ => {}
        }
    }

    fn repeat(&mut self, line: &str) {
        let of = |r: &mut Self, c| value(line, c).map_or(0.0, |v| r.length(v));
        let by = Vec2::new(of(self, 'X'), -of(self, 'Y'));
        let Some((from, Some(to), moved)) = self.pattern else { return };
        let moved = moved + by;
        self.pattern = Some((from, Some(to), moved));
        if to - from > MOST_HOLES.saturating_sub(self.out.holes.len()) {
            return self.fault(say!("a pattern is repeated without end"));
        }
        for i in from..to {
            let h = self.out.holes[i].clone();
            let by = moved.round();
            let way = h.way.map(|w| w.moved(&Motion::default(), by));
            self.out.holes.push(Hole { at: h.at + by, way, ..h });
        }
    }

    fn tool_line(&mut self, line: &str) {
        self.end_way();
        let count = line[1..].bytes().take_while(u8::is_ascii_digit).count();
        let Ok(number) = line[1..1 + count].parse::<u32>() else { return };
        let rest = &line[1 + count..];
        let unit = if self.out.form.inches { 25.4e6 } else { 1e6 };
        if let Some(size) = value(rest, 'C').and_then(|c| c.parse::<f64>().ok()) {
            // Some programs write thousandths without a point.
            let size = if size > 20.0 && self.out.form.inches { size / 1000.0 } else { size };
            let tool = Tool { size: round(size * unit), plated: self.plated, function: self.function.take() };
            self.tools.insert(number, tool);
        }
        if self.header {
            return;
        }
        self.tool = (number != 0).then_some(number);
        // Older files of Altium say it here instead of in the head.
        if let (Some(p), Some(t)) = (self.plated, self.tools.get_mut(&number))
            && t.plated.is_none()
        {
            t.plated = Some(p);
        }
        if let Some(at) = rest.find(['X', 'Y']) {
            self.move_line(&rest[at..].to_owned());
        }
    }

    /// A length in nanometres.
    fn length(&mut self, text: &str) -> f64 {
        let f = self.out.form;
        let unit = if f.inches { 25.4e6 } else { 1e6 };
        if text.contains('.') {
            return text.trim_start_matches('+').parse::<f64>().unwrap_or(0.0) * unit;
        }
        self.out.has_points = false;
        let (sign, digits) = match text.as_bytes().first() {
            Some(b'-') => (-1.0, &text[1..]),
            Some(b'+') => (1.0, &text[1..]),
            _ => (1.0, text),
        };
        let Ok(v) = digits.parse::<u64>() else {
            self.fault(say!("some numbers in the drill file are damaged"));
            return 0.0;
        };
        let after = match f.zeros {
            Zeros::WithoutLeading => f.after as i32,
            Zeros::WithoutTrailing => digits.len() as i32 - f.whole as i32,
        };
        sign * v as f64 * unit / 10f64.powi(after)
    }

    fn target(&mut self, text: &str) -> Vec2 {
        let (at, zero, incremental) = (self.at, self.zero, self.incremental);
        let mut on = |c, old: f64, zero: f64, sign: f64| match value(text, c) {
            Some(v) => sign * self.length(v) + if incremental { old } else { zero },
            None => old,
        };
        let x = on('X', at.x, zero.x, 1.0);
        let y = on('Y', at.y, zero.y, -1.0);
        Vec2::new(x, y)
    }

    fn move_line(&mut self, line: &str) {
        let mut rest = line;
        while let Some(after) = rest.strip_prefix('G') {
            let count = after.bytes().take_while(u8::is_ascii_digit).count();
            let code = after[..count].parse::<u32>().unwrap_or(999);
            rest = &after[count..];
            match code {
                0 => {
                    self.end_way();
                    (self.routes, self.way) = (true, 0);
                }
                1..=3 => (self.routes, self.way) = (true, code as u8),
                5 | 81 => {
                    self.end_way();
                    self.routes = false;
                }
                85 => {
                    // `G85` in front of its two places does not happen.
                    return;
                }
                90 => self.incremental = false,
                91 => self.incremental = true,
                93 | 92 => {
                    let incremental = std::mem::replace(&mut self.incremental, false);
                    let zero = std::mem::replace(&mut self.zero, Vec2::new(0.0, 0.0));
                    self.at = zero;
                    self.zero = self.target(rest);
                    self.at = self.zero;
                    self.incremental = incremental;
                    return;
                }
                71 => self.set_unit(false),
                70 => self.set_unit(true),
                _ => {}
            }
        }
        if !rest.contains(['X', 'Y', 'R', 'I', 'J']) {
            return;
        }
        if let Some((from, to)) = rest.split_once("G85") {
            self.at = self.target(from);
            let start = self.at;
            self.at = self.target(to);
            let way = Path { start: start.round(), steps: vec![Step { to: self.at.round(), arc: None }] };
            return self.put(start.round(), Some(way));
        }
        if let Some(count) = rest.strip_prefix('R').and_then(|_| value(rest, 'R')).and_then(|n| n.parse::<usize>().ok()) {
            let by = {
                let (at, incremental) = (self.at, std::mem::replace(&mut self.incremental, true));
                let to = self.target(&rest[1..]);
                self.incremental = incremental;
                to - at
            };
            for _ in 0..count.min(100_000) {
                self.at = self.at + by;
                self.put(self.at.round(), None);
            }
            return;
        }
        let from = self.at;
        let to = self.target(rest);
        self.at = to;
        if !self.routes {
            return self.put(to.round(), None);
        }
        if self.way == 0 || self.has_downs && !self.down {
            return;
        }
        let arc = if self.way == 1 { None } else { self.center(rest, from, to) };
        let path = self.path.get_or_insert_with(|| Path { start: from.round(), steps: Vec::new() });
        path.steps.push(Step { to: to.round(), arc });
    }

    fn center(&mut self, text: &str, from: Vec2, to: Vec2) -> Option<(Vec2, bool)> {
        let clockwise = self.way == 2;
        if let Some(a) = value(text, 'A') {
            let r = self.length(a);
            let way = to - from;
            let half = way.length() / 2.0;
            if half < 1.0 {
                return None;
            }
            let high = (r * r - half * half).max(0.0).sqrt();
            // The shorter way round, so the middle is to the right of the way if it goes clockwise as one sees it.
            let right = Vec2::new(-way.y, way.x).scaled(high / way.length());
            let middle = (from + to).scaled(0.5);
            return Some((if clockwise { middle + right } else { middle - right }, clockwise));
        }
        let of = |r: &mut Self, c| value(text, c).map(|v| r.length(v));
        let (i, j) = (of(self, 'I'), of(self, 'J'));
        if i.is_none() && j.is_none() {
            return None;
        }
        Some((from + Vec2::new(i.unwrap_or(0.0), -j.unwrap_or(0.0)), clockwise))
    }

    fn end_way(&mut self) {
        if let Some(path) = self.path.take() {
            self.put(path.start, Some(path));
        }
    }

    fn put(&mut self, at: Pt, way: Option<Path>) {
        let Some(tool) = self.tool.and_then(|t| self.tools.get(&t)) else {
            let what = match self.tool {
                Some(t) => say!("the size of tool {t} is missing, so its holes are"),
                None => say!("holes come before any tool"),
            };
            return self.fault(what);
        };
        let plated = tool.plated.or(self.of_file);
        let hole = Hole { at, way, size: tool.size, plated, function: tool.function.clone() };
        self.out.holes.push(hole);
    }
}

/// All ways to read numbers, those that are used most first.
pub fn forms(said: Form) -> Vec<Form> {
    use Zeros::{WithoutLeading as L, WithoutTrailing as T};
    let mut out = vec![said];
    let other = if said.zeros == L { T } else { L };
    let digits = |inches: bool| -> &[(u32, u32)] {
        if inches { &[(2, 4), (2, 3), (2, 5), (3, 5), (2, 6), (3, 4), (1, 4)] } else { &[(3, 3), (4, 2), (3, 2), (4, 4), (4, 3), (5, 3), (3, 4), (2, 4), (4, 5), (3, 5), (4, 6)] }
    };
    for inches in [said.inches, !said.inches] {
        for zeros in [said.zeros, other] {
            out.push(Form { inches, zeros, ..said });
            out.extend(digits(inches).iter().map(|&(whole, after)| Form { inches, whole, after, zeros }));
        }
    }
    let mut seen = Vec::new();
    out.retain(|f| {
        let is_new = !seen.contains(f);
        seen.push(*f);
        is_new
    });
    out
}

/// A place in whole nanometres.
pub fn place(x: f64, y: f64) -> Pt {
    pt(round(x), round(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm(x: f64, y: f64) -> Pt {
        pt(round(x * 1e6), round(-y * 1e6))
    }

    fn places(text: &str) -> Vec<Pt> {
        read(text.as_bytes(), None).unwrap().holes.iter().map(|h| h.at).collect()
    }

    #[test]
    fn zeros() {
        assert_eq!(places("M48\nINCH,TZ\nT1C0.02\n%\nT1\nX10000Y-500\nM30"), [mm(25.4, -1.27)]);
        assert_eq!(places("M48\nINCH,LZ\nT1C0.02\n%\nT1\nX01Y-0005\nM30"), [mm(25.4, -1.27)]);
        assert_eq!(places("M48\nMETRIC,LZ,0000.00\nT1C0.2\n%\nT1\nX0010Y00005\nM30"), [mm(10.0, 0.5)]);
        assert_eq!(places("M48\n;FILE_FORMAT=4:4\nMETRIC,LZ\nT1C0.2\n%\nT1\nX0010Y00005\nY001\nM30"), [mm(10.0, 0.5), mm(10.0, 10.0)]);
        assert_eq!(places("M48\nMETRIC\nT1C0.2\n%\nT1\nX1.5Y2\nR2X1.0\nM30"), [mm(1.5, 0.002), mm(2.5, 0.002), mm(3.5, 0.002)]);
    }

    #[test]
    fn tools() {
        let text = "M48\nMETRIC\n;TYPE=PLATED\nT1F00S00C0.3\n;TYPE=NON_PLATED\nT02C3.\n%\nT01\nX1.0Y1.0\nT2\nX2.0Y1.0\nM30";
        let d = read(text.as_bytes(), None).unwrap();
        assert_eq!((d.holes[0].size, d.holes[0].plated), (300_000, Some(true)));
        assert_eq!((d.holes[1].size, d.holes[1].plated), (3_000_000, Some(false)));
        let allegro = ";T01 Holesize 1. = 12.000000 Tolerance = +0.000000/-0.000000 NON_PLATED MILS Quantity = 1\n%\nG90\nT01\nX010000Y020000\nM30";
        assert!(is_one(allegro.as_bytes()));
        let d = read(allegro.as_bytes(), None).unwrap();
        assert_eq!((d.holes[0].at, d.holes[0].size, d.holes[0].plated), (mm(25.4, 50.8), 304_800, Some(false)));
    }

    #[test]
    fn ways() {
        let head = "M48\nMETRIC\nT1C1.0\n%\nT1\n";
        let ways = |body: &str| {
            let d = read(format!("{head}{body}\nM30").as_bytes(), None).unwrap();
            assert!(d.faults.is_empty(), "{:?}", d.faults);
            d.holes.into_iter().map(|h| h.way.unwrap()).collect::<Vec<_>>()
        };
        let one = &ways("X1.0Y1.0G85X3.0Y1.0")[0];
        assert_eq!((one.start, one.end()), (mm(1.0, 1.0), mm(3.0, 1.0)));
        let two = ways("G00X1.0Y1.0\nM15\nG01X3.0\nM16\nG00X5.0Y1.0\nM15\nG01Y3.0\nM16\nG05");
        assert_eq!((two.len(), two[1].end()), (2, mm(5.0, 3.0)));
        // The same quarter in both ways to say it.
        for arc in ["A1.0", "I0J-1.0"] {
            let way = &ways(&format!("G00X0.0Y1.0\nG02X1.0Y0.0{arc}"))[0];
            let mid = way.pieces().next().unwrap().1.unwrap();
            assert!(mid.distance(mm(0.5f64.sqrt(), 0.5f64.sqrt())) < 3.0, "{arc} {mid:?}");
        }
    }

    #[test]
    fn damaged() {
        let whole = "M48\n;FILE_FORMAT=2:4\nINCH,LZ\nT1F00S00C0.0280\n%\nT01\nX01Y02\nG00X01Y01\nM15\nG01X02\nG02X03Y03A01\nM16\nM25\nX01\nM01\nM02X01Y01\nM08\nR5X01\nM30";
        for n in 0..whole.len() {
            let _ = read(&whole.as_bytes()[..n], None);
            for with in [b'*', b'%', b'9', b'\n', 0xff, b'G'] {
                let mut other = whole.as_bytes().to_vec();
                other[n] = with;
                let _ = read(&other, None);
            }
        }
    }
}
