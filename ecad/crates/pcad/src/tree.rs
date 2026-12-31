//! The text files of P-CAD: words in brackets, such as `(pt 100.0 200.0)`, several of them one after
//! the other. How large the words are written does not matter, so here all are in small letters.

use ecad_geom::{Nm, Pt, pt};

/// A word in brackets with what follows it.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub atoms: Vec<Atom>,
    pub nodes: Vec<Node>,
    /// The nanometres in one of the numbers that have no unit.
    unit: f64,
}

/// A value, and whether it stood in quotes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atom {
    pub text: String,
    pub quoted: bool,
}

/// Brackets in brackets. Files have some ten.
const DEEPEST: usize = 100;

const MIL: f64 = 25_400.0;

/// Nanometres in a unit.
fn unit(word: &str) -> Option<f64> {
    match word.trim().to_ascii_lowercase().as_str() {
        "mil" | "mils" => Some(MIL),
        "mm" => Some(1e6),
        "in" | "inch" => Some(25.4e6),
        _ => None,
    }
}

/// A length such as `0.17mm`, `12.0 mil` or, in the usual unit, `12`.
pub fn length(text: &str, usual: f64) -> Option<Nm> {
    let text = text.trim();
    let end = text.find(|c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E')).unwrap_or(text.len());
    let (number, rest) = text.split_at(end);
    let scale = if rest.is_empty() { usual } else { unit(rest)? };
    let v = number.trim().parse::<f64>().ok()? * scale;
    v.is_finite().then(|| v.round().clamp(-2e9, 2e9) as Nm)
}

/// All that a file has, in one node without a name. `None` if a bracket is not closed.
pub fn read(text: &str) -> Option<Node> {
    let usual = text.to_ascii_lowercase().find("(fileunits").and_then(|at| {
        let rest = &text[at + "(fileunits".len()..];
        unit(&rest[..rest.find(')')?])
    });
    let usual = usual.unwrap_or(MIL);
    let new = |name: &str| Node { name: name.to_ascii_lowercase(), unit: usual, ..Node::default() };
    let mut open = vec![new("")];
    let mut rest = text.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else { break };
        match first {
            '(' => {
                rest = rest[1..].trim_start();
                let end = rest.find(|c: char| c.is_whitespace() || "()\"".contains(c))?;
                if open.len() >= DEEPEST {
                    return None;
                }
                open.push(new(&rest[..end]));
                rest = &rest[end..];
            }
            ')' => {
                rest = &rest[1..];
                // One too many at the end does no harm.
                if open.len() > 1 {
                    let done = open.pop()?;
                    open.last_mut()?.nodes.push(done);
                }
            }
            '"' => {
                let (text, end) = quoted(&rest[1..])?;
                open.last_mut()?.atoms.push(Atom { text, quoted: true });
                rest = &rest[1 + end..];
            }
            // Behind this is a note up to the end of the line.
            ';' => rest = rest.find('\n').map_or("", |at| &rest[at..]),
            '\u{1a}' => break,
            _ => {
                let end = rest.find(|c: char| c.is_whitespace() || "()\"".contains(c)).unwrap_or(rest.len());
                open.last_mut()?.atoms.push(Atom { text: rest[..end].to_owned(), quoted: false });
                rest = &rest[end..];
            }
        }
    }
    if open.len() == 1 { open.pop() } else { None }
}

/// The text up to the closing quote, and where it goes on behind it.
fn quoted(text: &str) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut all = text.char_indices();
    while let Some((i, c)) = all.next() {
        match c {
            '\\' => match all.next()?.1 {
                'n' => out.push('\n'),
                'r' | 'f' => {}
                't' => out.push('\t'),
                c @ ('"' | '\\') => out.push(c),
                // Paths of files are not written with two of them.
                c => out.extend(['\\', c]),
            },
            '"' => return Some((out, i + 1)),
            c => out.push(c),
        }
    }
    None
}

impl Node {
    pub fn text(&self, i: usize) -> &str {
        self.atoms.get(i).map_or("", |a| &a.text)
    }

    /// The value of a word inside of this one, such as that of `netNameRef`.
    pub fn word(&self, name: &str) -> &str {
        self.get(name).map_or("", |n| n.text(0))
    }

    pub fn number(&self, i: usize) -> f64 {
        self.text(i).parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or(0.0)
    }

    pub fn int(&self, i: usize) -> i64 {
        self.number(i) as i64
    }

    /// Its values as lengths. The unit is a part of the number or follows it.
    pub fn lengths(&self) -> Vec<Nm> {
        let mut out = Vec::new();
        let mut all = self.atoms.iter().filter(|a| !a.quoted).peekable();
        while let Some(a) = all.next() {
            let own = all.peek().and_then(|n| unit(&n.text));
            if own.is_some() {
                all.next();
            }
            out.extend(length(&a.text, own.unwrap_or(self.unit)));
        }
        out
    }

    /// The length that a word inside of this one has.
    pub fn length(&self, name: &str) -> Option<Nm> {
        self.get(name)?.lengths().first().copied()
    }

    /// A length in a text, in the units of the file if it has none.
    pub fn length_in(&self, text: &str) -> Option<Nm> {
        length(text, self.unit)
    }

    /// The two lengths of a `pt`, with y down.
    pub fn point(&self) -> Pt {
        match self.lengths()[..] {
            [x, y, ..] => pt(x, -y),
            _ => pt(0, 0),
        }
    }

    /// Where it is.
    pub fn place(&self) -> Pt {
        self.get("pt").map_or(pt(0, 0), Node::point)
    }

    /// Whether a word inside of this one says yes.
    pub fn is(&self, name: &str) -> bool {
        self.word(name).eq_ignore_ascii_case("true")
    }

    pub fn is_not(&self, name: &str) -> bool {
        self.word(name).eq_ignore_ascii_case("false")
    }

    pub fn get(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.nodes.iter().filter(move |n| n.name == name)
    }

    /// The node behind several names.
    pub fn at(&self, path: &[&str]) -> Option<&Node> {
        path.iter().try_fold(self, |n, name| n.get(name))
    }

    /// A name and what belongs to it. Some files have both in one pair of quotes.
    pub fn pair(&self) -> (String, String) {
        let (name, value) = self.pair_of();
        (name.to_owned(), value.to_owned())
    }

    fn pair_of(&self) -> (&str, &str) {
        let is_one = self.atoms.len() == 1;
        let (name, value) = self.text(0).split_once(' ').filter(|_| is_one).unwrap_or((self.text(0), self.text(1)));
        (name.trim(), value)
    }

    /// The attributes of something with their names.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.all("attr").map(Node::pair_of)
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes().find(|a| a.0.eq_ignore_ascii_case(name)).map(|a| a.1)
    }
}
