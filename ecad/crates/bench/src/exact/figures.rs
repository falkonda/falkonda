//! What is known of parts that measure: offsets, drifts, tolerances, noise. First comes what the part itself tells
//! in its field `Figures`, then the data sheets that were read for the library, then `exact.txt`.

use crate::view::View;
use ecad_library::facts::{FIELD, Fact, Facts};
use std::collections::HashMap;
use std::sync::LazyLock;

static OWN: LazyLock<HashMap<&'static str, Facts>> = LazyLock::new(|| {
    let mut all = HashMap::new();
    for line in include_str!("exact.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let (names, rest) = line.split_once(' ').unwrap_or((line, ""));
        // A test looks for lines that can't be read.
        let Ok(facts) = rest.parse::<Facts>() else { continue };
        names.split('|').for_each(|n| _ = all.insert(n, facts.clone()));
    }
    all
});

/// Where a figure is from.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// The part itself or the drawing.
    Drawing,
    /// A data sheet or the page of a shop, by its name.
    Sheet(String),
    /// What nearly all parts of that kind are, as nothing tells it.
    Usual,
}

/// All that is known of one part.
#[derive(Clone, Default, Debug)]
pub(crate) struct Figures {
    all: Vec<(Source, Facts)>,
}

fn find(names: &str) -> Option<&'static Facts> {
    let is_edge = |c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ')' | ',');
    let longest = |word: &str| {
        let ends = (3..=word.len()).rev().filter(|&end| word.is_char_boundary(end));
        let digit = |at: usize| word.as_bytes().get(at).is_some_and(u8::is_ascii_digit);
        // `LM35` is not the LM358.
        ends.filter(|&end| !(digit(end) && digit(end - 1))).find_map(|end| OWN.get(&word[..end]))
    };
    names.split(is_edge).find_map(longest)
}

impl Figures {
    pub fn named(names: &str) -> Figures {
        let sheet = |f: &Facts| Source::Sheet(f.sheet.clone().unwrap_or_default());
        let all = [ecad_library::facts(names), find(names)].into_iter().flatten();
        Figures { all: all.map(|f| (sheet(f), f.clone())).collect() }
    }

    pub fn of(view: &View, part: u32) -> Figures {
        let mut out = Figures::named(&view.names(part));
        let told = view.footprint(part).field(FIELD).and_then(|t| t.parse::<Facts>().ok());
        if let Some(own) = told.filter(|f| *f != Facts::default()) {
            out.all.insert(0, (Source::Drawing, own));
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    fn get(&self, key: &str) -> Option<(&Fact, &Source)> {
        self.all.iter().find_map(|(s, f)| Some((f.get(key)?, s)))
    }

    /// What is usual.
    pub fn usual(&self, key: &str) -> Option<(f64, Source)> {
        self.get(key).and_then(|(f, s)| Some((f.value()?, s.clone())))
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        self.usual(key).map(|v| v.0)
    }

    /// The most that it may be off, up or down. Where only the usual one is told, three times as much: that is how
    /// makers mean it mostly, one in three being worse than usual.
    pub fn most(&self, key: &str) -> Option<(f64, Source)> {
        let (f, s) = self.get(key)?;
        let limits = [f.least, f.most].into_iter().flatten().map(f64::abs).reduce(f64::max);
        Some((limits.or_else(|| Some(3.0 * f.usual?.abs()))?, s.clone()))
    }

    /// The point of a figure that holds nearest to some value of something else, as the noise for a gain.
    pub fn at(&self, key: &str, what: &str, value: f64) -> Option<(f64, Source)> {
        let (facts, s) = self.all.iter().map(|(s, f)| (f.all(key), s)).find(|f| !f.0.is_empty())?;
        let away = |f: &&Fact| f.at(what).map_or(1e9, |a| (a / value).ln().abs());
        let best = facts.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
        Some((best.value()?, s.clone()))
    }

    /// Of a converter that goes by the reference in the chip: its error is that of all that it reads.
    pub fn goes_by_its_own(&mut self, key: &str) {
        let Some(off) = [key, "tells"].iter().find_map(|k| self.get(k)).map(|(f, _)| f.clone()) else { return };
        let Some(usual) = off.usual else { return };
        let most = [off.least, off.most].into_iter().flatten().map(|v| (v / usual - 1.0).abs()).fold(0.0, f64::max);
        if let Ok(own) = format!("gerr=-~-~{most}").parse::<Facts>() {
            self.all.insert(0, (Source::Sheet(String::new()), own));
        }
    }

    /// Whether its figures, or their limits, were written down without looking at a data sheet.
    pub fn is_remembered(&self) -> bool {
        matches!(self.all.iter().find(|(s, _)| *s != Source::Sheet(String::new())), Some((Source::Sheet(s), _)) if s.contains("by_heart") || s.contains("by heart"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lines_can_be_read() {
        let lines = include_str!("exact.txt").lines();
        let mut names = std::collections::HashSet::new();
        for line in lines.filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let (own, rest) = line.split_once(' ').expect(line);
            let facts: Facts = rest.parse().unwrap_or_else(|e| panic!("{line}: {e}"));
            assert!(facts.sheet.is_some() && facts.way.is_some(), "from where, and what is it? {line}");
            for key in facts.keys() {
                assert!(KEYS.contains(&key), "{key} in {line}");
            }
            for name in own.split('|') {
                assert!(name.len() >= 3 && *name == name.to_uppercase(), "{line}");
                assert!(names.insert(name), "{name} is there twice");
            }
        }
    }

    const KEYS: [&str; 42] = [
        "vos", "drift", "ib", "ios", "en", "corner", "in", "gbw", "cin", "gerr", "gdrift", "tol", "tc", "age", "npp", "nd", "psrr",
        "bits", "total", "off", "offv", "offdrift", "inl", "noise", "nlsb", "rate", "zin", "leak", "band", "cs", "ts", "iref", "totalv", "inner", "tells", "buffer",
        "vout", "gain", "drive", "span", "two", "iq",
    ];
}
