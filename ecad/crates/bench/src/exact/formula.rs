//! Works out the formulas of `gains.txt`, which tell what chips give, without a simulator.

use crate::live::Bit;

/// Something that a formula looks at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Node(usize),
    /// The current out of an item of the mesh, by its number.
    Amps(usize),
}

#[derive(Clone, PartialEq, Debug)]
enum Word {
    Number(f64),
    See(usize),
    Sign(char),
    /// `tanh`, `max` and the like.
    Name(String),
}

/// A formula with the places that it looks at.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Law {
    words: Vec<Word>,
    /// What each place stands for.
    pub places: Vec<Place>,
    /// Numbers that take the place of some: what it feels is one.
    fixed: Vec<Option<f64>>,
    /// Which of those is what it feels.
    feels: Option<usize>,
}

impl Law {
    /// `see` tells where a part of the formula is that looks at something, or what number stands there.
    pub fn new(bits: &[Bit], see: impl Fn(&Bit) -> Option<Result<Place, f64>>) -> Option<Law> {
        let mut law = Law { words: Vec::new(), places: Vec::new(), fixed: Vec::new(), feels: None };
        for bit in bits {
            if let Bit::Text(text) = bit {
                law.words.extend(words(text)?);
                continue;
            }
            let (place, fixed) = match see(bit)? {
                Ok(place) => (place, None),
                Err(number) => (Place::Node(0), Some(number)),
            };
            if *bit == Bit::Feel {
                law.feels = Some(law.places.len());
            }
            law.words.push(Word::See(law.places.len()));
            law.places.push(place);
            law.fixed.push(fixed);
        }
        law.value(&vec![1.0; law.places.len()]).map(|_| law)
    }

    pub fn feels(&self) -> bool {
        self.feels.is_some()
    }

    pub fn feel(&mut self, value: f64) {
        // It may stand there more than once, with the same number.
        let Some(k) = self.feels else { return };
        let before = self.fixed[k];
        for f in self.fixed.iter_mut().filter(|f| **f == before) {
            *f = Some(value);
        }
    }

    fn value(&self, at: &[f64]) -> Option<f64> {
        let mut reader = Reader { words: &self.words, next: 0, at };
        let out = reader.sum()?;
        (reader.next == self.words.len()).then_some(out)
    }

    /// What it gives, and how much that changes for a little of each thing that it looks at.
    pub fn line(&self, volts: &impl Fn(usize) -> f64, amps: &impl Fn(usize) -> f64) -> (f64, Vec<(Place, f64)>) {
        let here = |(place, fixed): (&Place, &Option<f64>)| {
            fixed.unwrap_or_else(|| match place {
                Place::Node(n) => volts(*n),
                Place::Amps(i) => amps(*i),
            })
        };
        let at: Vec<f64> = self.places.iter().zip(&self.fixed).map(here).collect();
        let value = self.value(&at).unwrap_or(0.0);
        let slope = |k: usize| {
            let step = match self.places[k] {
                Place::Node(_) => 1e-4,
                Place::Amps(_) => 1e-7,
            };
            let moved = |by: f64| {
                let mut at = at.clone();
                at[k] += by;
                self.value(&at).unwrap_or(0.0)
            };
            (self.places[k], (moved(step) - moved(-step)) / (2.0 * step))
        };
        (value, (0..at.len()).filter(|k| self.fixed[*k].is_none()).map(slope).collect())
    }
}

fn words(text: &str) -> Option<Vec<Word>> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(c) = rest.chars().next() {
        let own = if c.is_ascii_digit() || c == '.' {
            let is_sign = |i: usize, c: char| matches!(c, '+' | '-') && matches!(rest.as_bytes()[i - 1], b'e' | b'E');
            let fits = |(i, c): &(usize, char)| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E') || *i > 0 && is_sign(*i, *c);
            let end = rest.char_indices().take_while(fits).count();
            out.push(Word::Number(rest[..end].parse().ok()?));
            end
        } else if c.is_ascii_alphabetic() {
            let end = rest.chars().take_while(char::is_ascii_alphanumeric).count();
            out.push(Word::Name(rest[..end].to_owned()));
            end
        } else {
            out.push(Word::Sign(c));
            c.len_utf8()
        };
        rest = rest[own..].trim_start();
    }
    Some(out)
}

struct Reader<'a> {
    words: &'a [Word],
    next: usize,
    at: &'a [f64],
}

impl Reader<'_> {
    fn sign(&mut self, wanted: &[char]) -> Option<char> {
        let Some(Word::Sign(c)) = self.words.get(self.next) else { return None };
        wanted.contains(c).then(|| {
            self.next += 1;
            *c
        })
    }

    fn sum(&mut self) -> Option<f64> {
        let mut out = self.product()?;
        while let Some(c) = self.sign(&['+', '-']) {
            let next = self.product()?;
            out += if c == '+' { next } else { -next };
        }
        Some(out)
    }

    fn product(&mut self) -> Option<f64> {
        let mut out = self.single()?;
        while let Some(c) = self.sign(&['*', '/']) {
            let next = self.single()?;
            out = if c == '*' { out * next } else { out / next };
        }
        Some(out)
    }

    fn single(&mut self) -> Option<f64> {
        if let Some(c) = self.sign(&['-', '+', '(']) {
            return match c {
                '-' => self.single().map(|v| -v),
                '+' => self.single(),
                _ => {
                    let own = self.sum()?;
                    self.sign(&[')']).map(|_| own)
                }
            };
        }
        let word = self.words.get(self.next)?;
        self.next += 1;
        match word {
            Word::Number(v) => Some(*v),
            Word::See(k) => self.at.get(*k).copied(),
            Word::Sign(_) => None,
            Word::Name(name) => {
                self.sign(&['('])?;
                let mut all = vec![self.sum()?];
                while self.sign(&[',']).is_some() {
                    all.push(self.sum()?);
                }
                self.sign(&[')'])?;
                match (&**name, &all[..]) {
                    ("tanh", [a]) => Some(a.tanh()),
                    ("exp", [a]) => Some(a.exp()),
                    ("ln" | "log", [a]) => Some(a.ln()),
                    ("sqrt", [a]) => Some(a.sqrt()),
                    ("abs", [a]) => Some(a.abs()),
                    ("min", [a, b]) => Some(a.min(*b)),
                    ("max", [a, b]) => Some(a.max(*b)),
                    ("pow", [a, b]) => Some(a.powf(*b)),
                    _ => None,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_worked_out() {
        let bits = [
            Bit::Text("1.5e-1*(".to_owned()),
            Bit::Pin(0),
            Bit::Text("-".to_owned()),
            Bit::Feel,
            Bit::Text(")+tanh(0)*3-max(1, 2)/4".to_owned()),
        ];
        let see = |b: &Bit| Some(if *b == Bit::Feel { Err(2.0) } else { Ok(Place::Node(7)) });
        let mut law = Law::new(&bits, see).unwrap();
        let (value, slopes) = law.line(&|_| 12.0, &|_| 0.0);
        assert!((value - 1.0).abs() < 1e-12);
        assert!((slopes[0].1 - 0.15).abs() < 1e-9 && slopes.len() == 1);
        law.feel(12.0);
        assert!((law.line(&|_| 12.0, &|_| 0.0).0 + 0.5).abs() < 1e-12);
        assert!(Law::new(&[Bit::Text("3*(4".to_owned())], see).is_none());
    }

    /// All that stand in the table can be read.
    #[test]
    fn every_formula_of_the_table_can_be_read() {
        let lines = include_str!("../live/gains.txt").lines().filter(|l| l.starts_with("gives ") || l.starts_with("each ") || l.starts_with("flow "));
        let mut count = 0;
        for line in lines {
            let text = line.rsplit_once(' ').unwrap().1;
            let mut bare = String::new();
            let mut depth = 0;
            for c in text.replace("i[", "[").chars() {
                match c {
                    '[' | '{' => depth += 1,
                    ']' | '}' => {
                        depth -= 1;
                        bare += if depth == 0 { "1.0" } else { "" };
                    }
                    _ if depth == 0 => bare.push(c),
                    _ => {}
                }
            }
            assert!(Law::new(&[Bit::Text(bare.clone())], |_| None).is_some(), "{line}: {bare}");
            count += 1;
        }
        assert!(count > 100);
    }
}
