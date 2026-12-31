//! Small formulas from `parts.txt`, which every language can be given, and which can be worked out here to check them.

use std::collections::HashMap;
use std::fmt::Write;

#[derive(Clone, PartialEq, Debug)]
pub enum Formula {
    Number(f64),
    Name(String),
    /// Of the bytes with a name, from a place on.
    Bytes(Take, String, usize),
    /// `+`, `-`, `*` or `/`.
    Both(char, Box<Formula>, Box<Formula>),
    Minus(Box<Formula>),
    /// `mod(a, b)`, `floor(a)` or `pow2(a)`.
    Call(Call, Vec<Formula>),
}

/// How bytes become a number. Those with `l` have their lowest byte first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Take {
    U8,
    S8,
    U16,
    S16,
    L16,
    Sl16,
    U24,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    Mod,
    Floor,
    Pow2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Rust,
    Arduino,
    Python,
}

impl Take {
    const ALL: [(&'static str, Take); 7] = [
        ("u8", Take::U8),
        ("s8", Take::S8),
        ("u16", Take::U16),
        ("s16", Take::S16),
        ("l16", Take::L16),
        ("sl16", Take::Sl16),
        ("u24", Take::U24),
    ];

    /// How the functions for it are called in every language.
    pub fn word(self) -> &'static str {
        Take::ALL.iter().find(|t| t.1 == self).map_or("", |t| t.0)
    }
}

impl Formula {
    pub fn read(text: &str) -> Result<Formula, String> {
        let mut words = Vec::new();
        let mut rest = text.trim_start();
        while let Some(c) = rest.chars().next() {
            let is_word = c.is_ascii_alphanumeric();
            let end = rest.find(|c: char| !is_word || !(c.is_ascii_alphanumeric() || c == '.' || c == '_')).unwrap_or(rest.len());
            let end = end.max(c.len_utf8());
            words.push(&rest[..end]);
            rest = rest[end..].trim_start();
        }
        let mut at = 0;
        let out = sum(&words, &mut at)?;
        if at < words.len() { Err(format!("'{}' in '{text}'", words[at])) } else { Ok(out) }
    }

    /// The value, with those of its names and bytes.
    pub fn value(&self, names: &HashMap<String, f64>, bytes: &HashMap<String, Vec<u8>>) -> Option<f64> {
        let of = |f: &Formula| f.value(names, bytes);
        Some(match self {
            Formula::Number(n) => *n,
            Formula::Name(n) => *names.get(n)?,
            Formula::Bytes(take, name, at) => {
                let b = bytes.get(name)?.get(*at..)?;
                let two = |a: usize, z: usize| Some(u16::from(*b.get(a)?) << 8 | u16::from(*b.get(z)?));
                match take {
                    Take::U8 => f64::from(*b.first()?),
                    Take::S8 => f64::from(*b.first()? as i8),
                    Take::U16 => f64::from(two(0, 1)?),
                    Take::S16 => f64::from(two(0, 1)? as i16),
                    Take::L16 => f64::from(two(1, 0)?),
                    Take::Sl16 => f64::from(two(1, 0)? as i16),
                    Take::U24 => f64::from(two(0, 1)?) * 256.0 + f64::from(*b.get(2)?),
                }
            }
            Formula::Both(op, a, b) => {
                let (a, b) = (of(a)?, of(b)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    _ => a / b,
                }
            }
            Formula::Minus(a) => -of(a)?,
            Formula::Call(Call::Mod, all) => of(&all[0])? % of(&all[1])?,
            Formula::Call(Call::Floor, all) => of(&all[0])?.floor(),
            Formula::Call(Call::Pow2, all) => of(&all[0])?.exp2(),
        })
    }

    /// The same in a language.
    pub fn write(&self, language: Language) -> String {
        let mut out = String::new();
        self.put(language, 0, &mut out);
        out
    }

    fn put(&self, language: Language, outer: u8, out: &mut String) {
        match self {
            Formula::Number(n) if language == Language::Rust => _ = write!(out, "{n:?}"),
            Formula::Number(n) if language == Language::Arduino && n.fract() == 0.0 => _ = write!(out, "{n:.1}"),
            Formula::Number(n) => _ = write!(out, "{n}"),
            Formula::Name(n) => out.push_str(n),
            Formula::Bytes(take, name, at) => {
                let by = if language == Language::Rust { "&" } else { "" };
                _ = write!(out, "{}({by}{name}, {at})", take.word());
            }
            Formula::Both(op, a, b) => {
                let own = if matches!(op, '+' | '-') { 1 } else { 2 };
                let has_braces = own < outer;
                out.push_str(if has_braces { "(" } else { "" });
                a.put(language, own, out);
                _ = write!(out, " {op} ");
                b.put(language, own + 1, out);
                out.push_str(if has_braces { ")" } else { "" });
            }
            Formula::Minus(a) => {
                out.push('-');
                a.put(language, 3, out);
            }
            Formula::Call(call, all) => {
                let of = |k: usize| all[k].write(language);
                _ = match (call, language) {
                    (Call::Mod, Language::Arduino) => write!(out, "fmod({}, {})", of(0), of(1)),
                    (Call::Mod, _) => {
                        let mut a = String::new();
                        all[0].put(language, 3, &mut a);
                        write!(out, "({a} % {})", of(1))
                    }
                    (Call::Floor, Language::Rust) => write!(out, "floor({})", of(0)),
                    (Call::Floor, Language::Arduino) => write!(out, "floor({})", of(0)),
                    (Call::Floor, Language::Python) => write!(out, "int({})", of(0)),
                    (Call::Pow2, Language::Rust) => write!(out, "pow2({})", of(0)),
                    (Call::Pow2, Language::Arduino) => write!(out, "pow(2.0, {})", of(0)),
                    (Call::Pow2, Language::Python) => write!(out, "2 ** ({})", of(0)),
                };
            }
        }
    }

    /// Calls something with everything that it is made of.
    pub fn each(&self, f: &mut impl FnMut(&Formula)) {
        f(self);
        match self {
            Formula::Both(_, a, b) => {
                a.each(f);
                b.each(f);
            }
            Formula::Minus(a) => a.each(f),
            Formula::Call(_, all) => all.iter().for_each(|a| a.each(f)),
            _ => {}
        }
    }
}

fn sum(words: &[&str], at: &mut usize) -> Result<Formula, String> {
    let mut out = product(words, at)?;
    while let Some(op) = words.get(*at).copied().filter(|w| matches!(*w, "+" | "-")) {
        *at += 1;
        out = Formula::Both(if op == "+" { '+' } else { '-' }, Box::new(out), Box::new(product(words, at)?));
    }
    Ok(out)
}

fn product(words: &[&str], at: &mut usize) -> Result<Formula, String> {
    let mut out = one(words, at)?;
    while let Some(op) = words.get(*at).copied().filter(|w| matches!(*w, "*" | "/")) {
        *at += 1;
        out = Formula::Both(if op == "*" { '*' } else { '/' }, Box::new(out), Box::new(one(words, at)?));
    }
    Ok(out)
}

fn one(words: &[&str], at: &mut usize) -> Result<Formula, String> {
    let word = *words.get(*at).ok_or("something is missing at the end")?;
    *at += 1;
    let mut expect = |want: &str, at: &mut usize| {
        let is_it = words.get(*at) == Some(&want);
        *at += 1;
        if is_it { Ok(()) } else { Err(format!("'{want}' is missing behind '{word}'")) }
    };
    if word == "-" {
        return Ok(Formula::Minus(Box::new(one(words, at)?)));
    }
    if word == "(" {
        let out = sum(words, at)?;
        expect(")", at)?;
        return Ok(out);
    }
    if let Ok(n) = word.parse() {
        return Ok(Formula::Number(n));
    }
    if let Some((_, take)) = Take::ALL.iter().find(|t| t.0 == word) {
        expect("(", at)?;
        let name = words.get(*at).ok_or("bytes are missing")?.to_string();
        *at += 1;
        expect(",", at)?;
        let place = words.get(*at).and_then(|w| w.parse().ok()).ok_or("a place is missing")?;
        *at += 1;
        expect(")", at)?;
        return Ok(Formula::Bytes(*take, name, place));
    }
    let call = match word {
        "mod" => Some((Call::Mod, 2)),
        "floor" => Some((Call::Floor, 1)),
        "pow2" => Some((Call::Pow2, 1)),
        _ => None,
    };
    if let Some((call, count)) = call {
        expect("(", at)?;
        let mut all = vec![sum(words, at)?];
        while all.len() < count {
            expect(",", at)?;
            all.push(sum(words, at)?);
        }
        expect(")", at)?;
        return Ok(Formula::Call(call, all));
    }
    if word.starts_with(|c: char| c.is_ascii_alphabetic()) { Ok(Formula::Name(word.to_owned())) } else { Err(format!("'{word}'")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_is_the_same_in_every_language() {
        let f = Formula::read("-45 + 175 * u16(b, 0) / 65535 - (mod(u8(b, 1), 16) - 2) * k").unwrap();
        let bytes = HashMap::from([("b".to_owned(), vec![0x80, 0x13])]);
        let names = HashMap::from([("k".to_owned(), 3.0)]);
        let right = -45.0 + 175.0 * f64::from(0x8013) / 65535.0 - 3.0;
        assert!((f.value(&names, &bytes).unwrap() - right).abs() < 1e-9);
        assert_eq!(f.write(Language::Rust), "-45.0 + 175.0 * u16(&b, 0) / 65535.0 - ((u8(&b, 1) % 16.0) - 2.0) * k");
        assert_eq!(f.write(Language::Arduino), "-45.0 + 175.0 * u16(b, 0) / 65535.0 - (fmod(u8(b, 1), 16.0) - 2.0) * k");
        assert_eq!(f.write(Language::Python), "-45 + 175 * u16(b, 0) / 65535 - ((u8(b, 1) % 16) - 2) * k");
        assert!(Formula::read("1 + ").is_err() && Formula::read("u16(b)").is_err() && Formula::read("1 2").is_err());
    }
}
