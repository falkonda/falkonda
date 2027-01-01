//! A language and its file.

use crate::Value;
use crate::pattern::{self, Piece};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

/// Which form a number takes, after the rules of Unicode (CLDR).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plural {
    /// One form for all: Chinese, Japanese, Korean, Vietnamese, Indonesian.
    Same,
    /// One for 1: English, German, Dutch, Spanish, Italian, Malayalam, Tamil.
    #[default]
    One,
    /// One for 0 and 1: French, Portuguese, Hindi, Bengali.
    ZeroOne,
    /// 1, 21, 31 …; 2 to 4, 22 to 24 …; the others: Russian, Ukrainian.
    Russian,
    /// 1; 2 to 4, 22 to 24 …; the others.
    Polish,
    /// 1; 2 to 4; the others: Czech, Slovak.
    Czech,
    /// 0; 1; 2; 3 to 10; 11 to 99; the others.
    Arabic,
}

impl Plural {
    const NAMES: [(&str, Plural); 7] = [
        ("same", Plural::Same),
        ("one", Plural::One),
        ("zero-one", Plural::ZeroOne),
        ("russian", Plural::Russian),
        ("polish", Plural::Polish),
        ("czech", Plural::Czech),
        ("arabic", Plural::Arabic),
    ];

    /// How many forms there are.
    pub fn forms(self) -> usize {
        match self {
            Plural::Same => 1,
            Plural::One | Plural::ZeroOne => 2,
            Plural::Russian | Plural::Polish | Plural::Czech => 3,
            Plural::Arabic => 6,
        }
    }

    pub fn form(self, n: i64) -> usize {
        let n = n.unsigned_abs();
        let few = (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100));
        match self {
            Plural::Same => 0,
            Plural::One => (n != 1) as usize,
            Plural::ZeroOne => (n > 1) as usize,
            Plural::Russian if n % 10 == 1 && n % 100 != 11 => 0,
            Plural::Polish | Plural::Czech if n == 1 => 0,
            Plural::Russian | Plural::Polish => 2 - few as usize,
            Plural::Czech => 2 - (2..=4).contains(&n) as usize,
            Plural::Arabic => match (n, n % 100) {
                (0..=2, _) => n as usize,
                (_, 3..=10) => 3,
                (_, 11..=99) => 4,
                _ => 5,
            },
        }
    }
}

/// Who translated a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Read by somebody who speaks the language.
    Person,
    Machine,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub sense: String,
    pub by: By,
    /// As it stands in the file.
    pub text: String,
    forms: Vec<Vec<Piece>>,
}

/// A line of a file that can't be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub line: usize,
    pub what: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

/// A language with what is translated into it.
#[derive(Clone, Debug, Default)]
pub struct Language {
    /// As in `de.txt`. Empty for English.
    pub id: String,
    /// As its own people call it.
    pub name: String,
    pub plural: Plural,
    pub decimal: Option<char>,
    pub is_right_to_left: bool,
    /// What its keyboards and sentences call what the program joins itself: `Ctrl`, `Shift`, `and`.
    small: HashMap<String, String>,
    texts: HashMap<String, Vec<Entry>>,
    /// Everyday words by which one looks for something.
    usual: HashMap<String, Vec<String>>,
    is_trial: bool,
}

/// Letters and signs of Chinese and Japanese, which are as wide as high.
pub(crate) fn is_wide(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{9fff}' | '\u{ff01}'..='\u{ff60}')
}

impl Language {
    pub fn english() -> Language {
        Language { name: "English".to_owned(), ..Language::default() }
    }

    /// Not a language: every text between ⟦ ⟧ and 40 % longer, to see what was forgotten and what gets cut.
    pub fn trial() -> Language {
        Language { id: "trial".to_owned(), name: "Trial".to_owned(), decimal: Some(','), is_trial: true, ..Language::default() }
    }

    /// Reads a file:
    ///
    /// ```text
    /// name: Deutsch
    /// plural: one
    /// decimal: ,
    /// small: and = und, Ctrl = Strg, Page Up = Bild auf
    ///
    /// # A remark.
    /// Autoroute
    /// = Automatisch verlegen
    /// + entflechten, Leiterbahnen
    ///
    /// {n} part|{n} parts
    /// ~ {n} Teil|{n} Teile
    ///
    /// Route @job
    /// ?
    /// ```
    ///
    /// The English text, then the translation: `=` was read by a person, `~` was made by a machine, `?` is missing. `+` adds
    /// everyday words for the search. ` @job` is the meaning, for a word that has several. An English text that starts with one of
    /// these signs has a `\` before it, and a new line in a text is `\n`.
    pub fn read(id: &str, file: &str) -> (Language, Vec<Fault>) {
        let mut l = Language { id: id.to_owned(), name: id.to_owned(), ..Language::default() };
        let faults = l.add(file);
        (l, faults)
    }

    /// Adds another file of the same language. What is in it takes the place of what was there.
    pub fn add(&mut self, file: &str) -> Vec<Fault> {
        let mut faults = Vec::new();
        for line in lines(file) {
            let at = line.at;
            let mut fault = |what: String| faults.push(Fault { line: at, what });
            match line.what {
                What::Head("name", value) => self.name = value.to_owned(),
                What::Head("plural", value) => match Plural::NAMES.iter().find(|n| n.0 == value) {
                    Some(n) => self.plural = n.1,
                    None => fault(format!("no such rule for one and several: {value}")),
                },
                What::Head("decimal", value) => self.decimal = value.chars().next().filter(|c| *c != '.'),
                What::Head("direction", value) => self.is_right_to_left = value == "right to left",
                What::Head("small", value) => {
                    let all = value.split(',').filter_map(|p| p.split_once('='));
                    self.small.extend(all.map(|(a, b)| (a.trim().to_owned(), b.trim().to_owned())));
                }
                What::Head(..) | What::Remark | What::Key(..) | What::Missing => {}
                What::Lost => fault("this belongs to no English text above it".to_owned()),
                What::Usual(key, words) => {
                    let words = words.split(',').map(|w| w.trim().to_owned()).filter(|w| !w.is_empty());
                    self.usual.insert(key.0, words.collect());
                }
                What::Text((key, _), _, text) if text.contains(" + ") && !key.contains('+') => {
                    fault("words to search by belong into a line of their own, with + in front".to_owned());
                }
                What::Text((key, sense), by, text) => match fitting(&key, &text.replace("\\n", "\n"), self.plural) {
                    Ok(forms) => {
                        let all = self.texts.entry(key).or_default();
                        all.retain(|e| e.sense != sense);
                        all.push(Entry { sense, by, text: text.to_owned(), forms });
                    }
                    Err(what) => fault(what),
                },
            }
        }
        faults
    }

    pub fn is_english(&self) -> bool {
        self.texts.is_empty() && !self.is_trial
    }

    /// How many texts it has, and how many of them a person has read.
    pub fn size(&self) -> (usize, usize) {
        let all = self.texts.values().flatten();
        (all.clone().count(), all.filter(|e| e.by == By::Person).count())
    }

    /// Whether only a machine has translated it, or nearly.
    pub fn is_by_machine(&self) -> bool {
        let (all, read) = self.size();
        read * 10 < all * 9
    }

    pub fn entry(&self, key: &str, sense: &str) -> Option<&Entry> {
        let all = self.texts.get(key.trim())?;
        all.iter().find(|e| e.sense == sense).or_else(|| all.iter().find(|e| e.sense.is_empty()))
    }

    /// Everyday words for a tool, by its English name.
    pub fn usual(&self, key: &str) -> &[String] {
        self.usual.get(key.trim()).map_or(&[], Vec::as_slice)
    }

    /// Every character it needs, for the letters that come with the program.
    pub fn characters(&self) -> std::collections::BTreeSet<char> {
        let texts = self.texts.values().flatten().flat_map(|e| e.text.chars());
        texts.chain(self.name.chars()).chain(self.usual.values().flatten().flat_map(|w| w.chars())).collect()
    }

    /// What stands between the members of a list: " and " is "und" in German, and needs no room around it in Chinese.
    /// Chinese and Japanese have signs of their own, except between names in other letters.
    pub(crate) fn between<'a>(&self, text: &'a str, before: &str, after: &str) -> Cow<'a, str> {
        if before.ends_with(is_wide) || after.starts_with(is_wide) {
            let is_japanese = self.id.starts_with("ja");
            let sign = match text {
                ". " if before.ends_with(['\u{3002}', '\u{ff1f}', '\u{ff01}', '?', '!']) => "",
                ". " => "\u{3002}",
                ", " if is_japanese => "\u{3001}",
                ", " => "\u{ff0c}",
                "; " if !is_japanese => "\u{ff1b}",
                ": " if !is_japanese => "\u{ff1a}",
                _ => text,
            };
            if sign != text {
                return Cow::Borrowed(sign);
            }
        }
        let word = text.trim_matches([' ', ',']);
        let Some(own) = self.small.get(word) else { return Cow::Borrowed(text) };
        let is_wide = own.chars().all(|c| c >= '\u{3000}');
        if !is_wide {
            return Cow::Owned(text.replace(word, own));
        }
        let room = |is_narrow: bool| if is_narrow { " " } else { "" };
        let narrow = |c: char| c.is_ascii_graphic();
        Cow::Owned(format!("{}{own}{}", room(before.ends_with(narrow)), room(after.starts_with(narrow))))
    }

    /// Keys such as `Ctrl Shift F8` as the keyboards of the language name them.
    pub(crate) fn keys(&self, text: &str) -> Option<String> {
        if self.small.is_empty() || !is_keys(text) {
            return None;
        }
        let whole = |t: &str| self.small.get(t).cloned();
        Some(whole(text).unwrap_or_else(|| {
            let text = ["Page Up", "Page Down"].iter().fold(text.to_owned(), |t, k| t.replace(k, &whole(k).unwrap_or_else(|| (*k).to_owned())));
            text.split(' ').map(|k| whole(k).unwrap_or_else(|| k.to_owned())).collect::<Vec<_>>().join(" ")
        }))
    }

    /// A text that nobody said anything about: a size and keys are told by how they look.
    pub(crate) fn bare<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match self.keys(text) {
            Some(keys) => Cow::Owned(keys),
            None if is_measure(text) => self.number(text),
            None => Cow::Borrowed(text),
        }
    }

    pub(crate) fn number<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let Some(sign) = self.decimal.filter(|_| text.contains('.')) else { return Cow::Borrowed(text) };
        let bytes = text.as_bytes();
        let is_digit = |i: Option<usize>| i.and_then(|i| bytes.get(i)).is_some_and(u8::is_ascii_digit);
        let is_decimal = |i: usize| is_digit(i.checked_sub(1)) && is_digit(Some(i + 1));
        Cow::Owned(text.char_indices().map(|(i, c)| if c == '.' && is_decimal(i) { sign } else { c }).collect())
    }

    pub(crate) fn words<'a>(&'a self, key: &str, sense: &str, english: &'a str) -> Cow<'a, str> {
        if self.is_trial {
            return Cow::Owned(format!("⟦{}⟧", longer(english)));
        }
        match self.entry(key, sense).and_then(|e| e.forms.first()).map(Vec::as_slice) {
            Some([Piece::Words(text)]) => around(key, Cow::Borrowed(text)),
            _ => Cow::Borrowed(english),
        }
    }

    pub(crate) fn with(&self, key: &str, sense: &str, values: &[(&'static str, Value)]) -> Option<String> {
        let n = crate::count(values);
        let trial;
        let form = if self.is_trial {
            let forms = pattern::forms(key);
            trial = pattern::pieces(&forms[self.plural.form(n.unwrap_or(2)).min(forms.len() - 1)]).ok()?;
            &trial
        } else {
            let forms = &self.entry(key, sense)?.forms;
            &forms[self.plural.form(n.unwrap_or(2)).min(forms.len() - 1)]
        };
        let mut text = String::new();
        for piece in form {
            match piece {
                Piece::Words(w) if self.is_trial => text.push_str(&longer(w)),
                Piece::Words(w) => text.push_str(w),
                Piece::Value(name, _) => text.push_str(&values.iter().find(|v| v.0 == name)?.1.shown(self)),
            }
        }
        Some(if self.is_trial { format!("⟦{text}⟧") } else { around(key, Cow::Owned(text)).into_owned() })
    }
}

/// The room before and behind the English text, which a file does not show.
fn around<'a>(key: &str, text: Cow<'a, str>) -> Cow<'a, str> {
    let front = &key[..key.len() - key.trim_start().len()];
    let back = &key[key.trim_end().len()..];
    if front.is_empty() && back.is_empty() { text } else { Cow::Owned(format!("{front}{text}{back}")) }
}

/// Whether a text is one or more keys: `Ctrl Z`, `Shift F8`, `Del`. Words that also name other things, such as Home, need one
/// of the keys that are held before them.
fn is_keys(text: &str) -> bool {
    let first = text.split(' ').next().unwrap_or("");
    if !["Ctrl", "Shift", "Alt"].contains(&first) {
        return ["Del", "Esc", "Enter", "Page Up", "Page Down", "Backspace"].contains(&text);
    }
    text.split(' ').all(|k| {
        let named = ["Ctrl", "Shift", "Alt", "Del", "Esc", "Enter", "Page", "Up", "Down", "Left", "Right", "Home", "End", "Space", "Tab", "Backspace", "Insert"];
        k.chars().count() == 1 || named.contains(&k) || k.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok())
    })
}

/// Every vowel twice.
fn longer(text: &str) -> String {
    let mut long = String::with_capacity(text.len() * 3 / 2);
    for c in text.chars() {
        long.push(c);
        if "aeiouyAEIOUY".contains(c) {
            long.push(c.to_ascii_lowercase());
        }
    }
    long
}

/// The forms of a translation, if it has the values of the English text.
fn fitting(key: &str, text: &str, plural: Plural) -> Result<Vec<Vec<Piece>>, String> {
    let names = |forms: &[Vec<Piece>]| -> Vec<String> {
        let mut all = Vec::new();
        for piece in forms.iter().flatten() {
            if let Piece::Value(name, _) = piece
                && !all.contains(name)
            {
                all.push(name.clone());
            }
        }
        all
    };
    let read = |t: &str| pattern::forms(t).iter().map(|f| pattern::pieces(f)).collect::<Result<Vec<_>, _>>();
    let (english, forms) = (read(key)?, read(text)?);
    let (wanted, given) = (names(&english), names(&forms));
    if let Some(name) = given.iter().find(|n| !wanted.contains(n)) {
        return Err(format!("{{{name}}} is not in the English text \"{key}\""));
    }
    // "1 part" may do without its number, but what is said of many may not.
    let last = names(&forms[forms.len() - 1..]);
    if let Some(name) = wanted.iter().find(|n| !last.contains(n)) {
        return Err(format!("{{{name}}} of \"{key}\" is missing"));
    }
    if forms.len() != 1 && forms.len() != plural.forms() || forms.len() == 1 && english.len() > 1 && plural.forms() > 1 {
        return Err(format!("\"{key}\" needs {} forms with | between them", plural.forms()));
    }
    if forms.iter().any(Vec::is_empty) {
        return Err(format!("the translation of \"{key}\" is empty"));
    }
    Ok(forms)
}

/// A key and its meaning.
pub(crate) type Key = (String, String);

pub(crate) struct Line<'a> {
    pub at: usize,
    pub what: What<'a>,
}

pub(crate) enum What<'a> {
    Head(&'a str, &'a str),
    Remark,
    Key(#[cfg_attr(not(feature = "tool"), allow(dead_code))] Key),
    Text(Key, By, &'a str),
    Missing,
    Usual(Key, &'a str),
    /// A translation without anything it belongs to.
    Lost,
}

/// What the lines of a file are. New lines inside of texts stand in them as `\n`.
pub(crate) fn lines(file: &str) -> impl Iterator<Item = Line<'_>> {
    let mut key: Option<Key> = None;
    let mut in_head = true;
    file.lines().enumerate().filter_map(move |(i, line)| {
        let line = line.trim_end();
        let sign = line.chars().next()?;
        let rest = line[sign.len_utf8()..].trim_start();
        let what = match sign {
            '#' => What::Remark,
            '=' | '~' => {
                let by = if sign == '=' { By::Person } else { By::Machine };
                match &key {
                    Some(k) => What::Text(k.clone(), by, rest),
                    None => What::Lost,
                }
            }
            '?' if rest.is_empty() => if key.is_some() { What::Missing } else { What::Lost },
            '+' => match &key {
                Some(k) => What::Usual(k.clone(), rest),
                None => What::Lost,
            },
            _ => match line.split_once(':') {
                Some((name, value)) if in_head && ["name", "plural", "decimal", "direction", "small"].contains(&name) => {
                    What::Head(name, value.trim())
                }
                _ => {
                    in_head = false;
                    let k = split(line);
                    key = Some(k.clone());
                    What::Key(k)
                }
            },
        };
        Some(Line { at: i + 1, what })
    })
}

/// The key in a line of a file, and its meaning.
fn split(line: &str) -> Key {
    let line = line.trim_start();
    let line = line.strip_prefix('\\').unwrap_or(line);
    let (key, sense) = match line.rsplit_once(" @") {
        Some((key, sense)) if !sense.is_empty() && !sense.contains(' ') => (key, sense),
        _ => (line, ""),
    };
    (key.replace("\\n", "\n"), sense.to_owned())
}

/// How a key stands in a file.
#[cfg(feature = "tool")]
pub(crate) fn join(key: &str, sense: &str) -> String {
    let mut line = key.replace('\n', "\\n");
    if line.starts_with(['#', '=', '~', '?', '+', '\\']) {
        line.insert(0, '\\');
    }
    if !sense.is_empty() {
        line.push_str(" @");
        line.push_str(sense);
    }
    line
}

/// Whether a text is nothing but numbers with a point and their units, as `0.25 mm` or `1.6 × 0.8 mm`. A version, `1.2.3`, is none.
pub(crate) fn is_measure(text: &str) -> bool {
    const UNITS: [&str; 34] = [
        "mm", "mm²", "cm", "cm²", "m", "µm", "nm", "mil", "in", "V", "mV", "µV", "kV", "A", "mA", "µA", "W", "mW", "Ω", "mΩ", "kΩ", "MΩ", "°C",
        "°", "%", "s", "ms", "µs", "ns", "ps", "MHz", "GHz", "kHz", "dB",
    ];
    let mut has_point = false;
    let all = text.split_whitespace().all(|w| {
        if UNITS.contains(&w) || matches!(w, "×" | "/" | "±" | "to" | "–") {
            return true;
        }
        let digits = w.trim_start_matches(['-', '−', '+', '±', '<', '>', '~', '≈']).trim_end_matches(['%', '°', 'V', 'A', 'W', 'Ω']);
        let mut parts = digits.split('.');
        let is_number = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        let whole = is_number(parts.next());
        let rest = parts.next();
        has_point |= rest.is_some();
        whole && (rest.is_none() || is_number(rest)) && parts.next().is_none()
    });
    all && has_point
}
