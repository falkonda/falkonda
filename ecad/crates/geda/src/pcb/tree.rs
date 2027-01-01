//! The words of a board: `Name[1 2 "text"] ( ... )`.

use ecad_geom::Nm;

#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    /// A number as it is written, with its unit.
    Number(String),
    Text(String),
}

/// Something with a name, its values, and what stands in the brackets behind it. The corners of an
/// area have no name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub name: String,
    /// In square brackets, where lengths are 1/100 mil. In round ones they are mil.
    pub is_fine: bool,
    pub words: Vec<Word>,
    pub items: Vec<Item>,
}

impl Item {
    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Item> {
        self.items.iter().filter(move |i| i.is(name))
    }

    pub fn text(&self, i: usize) -> &str {
        match self.words.get(i) {
            Some(Word::Text(t) | Word::Number(t)) => t,
            None => "",
        }
    }

    pub fn number(&self, i: usize) -> f64 {
        split(self.text(i)).map_or(0.0, |s| s.0)
    }

    pub fn length(&self, i: usize) -> Nm {
        length(self.text(i), if self.is_fine { 254.0 } else { 25_400.0 })
    }
}

/// A number and its unit.
fn split(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return Some((u64::from_str_radix(hex, 16).ok()? as f64, ""));
    }
    let end = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(text.len());
    let (value, unit) = text.split_at(end);
    value.parse().ok().filter(|v: &f64| v.is_finite()).map(|v| (v, unit.trim()))
}

/// A length in nanometres, `usual` if it has no unit.
pub fn length(text: &str, usual: f64) -> Nm {
    let Some((v, unit)) = split(text) else { return 0 };
    let one = match unit.to_ascii_lowercase().as_str() {
        "mil" | "th" => 25_400.0,
        "cmil" => 254.0,
        "mm" => 1e6,
        "in" => 25.4e6,
        "um" => 1e3,
        "nm" => 1.0,
        "cm" => 1e7,
        "dmil" => 2_540.0,
        _ => usual,
    };
    // Nothing real is longer than half a metre.
    (v * one).round().clamp(-5e8, 5e8) as Nm
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

/// How deep brackets may be in brackets. Real files have four.
const DEEP: usize = 12;

impl Reader<'_> {
    /// The next letter that says something.
    fn peek(&mut self) -> Option<u8> {
        loop {
            let c = *self.text.get(self.at)?;
            if c == b'#' {
                self.at += self.text[self.at..].iter().position(|c| *c == b'\n').unwrap_or(self.text.len() - self.at);
            } else if c.is_ascii_whitespace() || c == b',' {
                self.at += 1;
            } else {
                return Some(c);
            }
        }
    }

    /// Something between quotes.
    fn quoted(&mut self) -> Option<String> {
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.text.get(self.at)?;
            self.at += 1;
            match c {
                b'\\' => {
                    out.push(*self.text.get(self.at)?);
                    self.at += 1;
                }
                b'"' => return Some(crate::letters(&out)),
                c => out.push(c),
            }
        }
    }

    fn word(&mut self) -> String {
        let rest = &self.text[self.at..];
        let n = rest.iter().position(|c| c.is_ascii_whitespace() || b"[]()\",'#".contains(c)).unwrap_or(rest.len());
        self.at += n;
        String::from_utf8_lossy(&rest[..n]).into_owned()
    }

    fn item(&mut self, deep: usize) -> Option<Item> {
        let mut out = Item::default();
        if !matches!(self.peek()?, b'[' | b'(') {
            out.name = self.word();
            if out.name.is_empty() {
                return None;
            }
        }
        let open = self.peek()?;
        if !matches!(open, b'[' | b'(') || deep > DEEP {
            return None;
        }
        out.is_fine = open == b'[';
        self.at += 1;
        loop {
            match self.peek()? {
                b']' | b')' => break,
                b'"' => out.words.push(Word::Text(self.quoted()?)),
                // One letter, which can be a quote itself.
                b'\'' => {
                    let rest = &self.text[self.at + 1..];
                    let from = usize::from(rest.first() == Some(&b'\\') && rest.get(2) == Some(&b'\''));
                    let n = from + 1 + rest.get(from + 1..)?.iter().position(|c| *c == b'\'')?;
                    out.words.push(Word::Text(crate::letters(&rest[from..n])));
                    self.at += n + 2;
                }
                // `Hole (` has its corners at once.
                b'[' | b'(' => out.items.push(self.item(deep + 1)?),
                _ => {
                    let from = self.at;
                    let w = self.word();
                    if w.is_empty() {
                        return None;
                    }
                    if matches!(self.peek()?, b'[' | b'(') && w.starts_with(|c: char| c.is_ascii_alphabetic()) {
                        self.at = from;
                        out.items.push(self.item(deep + 1)?);
                    } else {
                        out.words.push(Word::Number(w));
                    }
                }
            }
        }
        self.at += 1;
        if !out.name.is_empty() && self.peek() == Some(b'(') {
            self.at += 1;
            while self.peek()? != b')' {
                out.items.push(self.item(deep + 1)?);
            }
            self.at += 1;
        }
        Some(out)
    }
}

/// All of a file. `None` if it is damaged or ends too early.
pub fn read(data: &[u8]) -> Option<Vec<Item>> {
    let mut r = Reader { text: data, at: 0 };
    let mut out = Vec::new();
    while r.peek().is_some() {
        out.push(r.item(0)?);
    }
    Some(out)
}
