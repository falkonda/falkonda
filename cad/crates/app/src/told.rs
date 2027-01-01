//! What the program `cad-exchange` says is English, as a command says it. Here its sentences are found again, with the names and numbers
//! in them, so that the window can say them in its own language. What it can say stands in `told.txt`, one key of `say!` in each
//! line; the test `words` of `app-ui` holds the list against the source. A sentence that is not in it stays as it came.
use app_doc::pic::{Coat, Skin, Tint};
use ecad_say::{Said, Value};
use std::sync::LazyLock;

/// A sentence with its words, and behind each of them the name of what stands there. The last one has none if nothing does.
struct Form { key: &'static str, bits: Vec<(String, Option<&'static str>)>, long: usize }
/// Shorter ones, such as `{a}: {b}`, would fit everywhere.
const LEAST: usize = 9;

/// Those with something in them, the ones with the most words first, and those of words alone.
static FORMS: LazyLock<(Vec<Form>, Vec<&'static str>)> = LazyLock::new(|| {
    let (mut with, mut alone) = (vec![], vec![]);
    for key in include_str!("told.txt").lines().filter(|l| !l.is_empty()) {
        if !key.contains('{') { alone.push(key); continue; }
        for form in key.split('|') {
            let mut bits = vec![];
            let mut rest = form;
            while let Some((words, (name, more))) = rest.split_once('{').and_then(|(w, r)| Some((w, r.split_once('}')?))) { bits.push((words.to_string(), Some(name))); rest = more; }
            bits.push((rest.to_string(), None));
            let long = bits.iter().map(|b| b.0.len()).sum();
            if long >= LEAST { with.push(Form { key, bits, long }); }
        }
    }
    with.sort_by_key(|f| std::cmp::Reverse(f.long));
    (with, alone)
});

impl Form {
    fn read(&self, text: &str) -> Option<Said> {
        // where several things are joined by `and`
        let listed = ["{names} are", "The drawing has"].iter().any(|k| self.key.starts_with(k));
        let mut rest = text.strip_prefix(&*self.bits[0].0)?;
        let mut all = vec![];
        for p in self.bits.windows(2) {
            let (name, next) = (p[0].1?, &*p[1].0);
            let (is, more) = if p[1].1.is_none() { (rest.strip_suffix(next)?, "") } else { rest.split_once(next)? };
            if is.is_empty() { return None; }
            all.push((name, if listed { both(is) } else { value(is) }));
            rest = more;
        }
        // a sentence for one and for several goes by a number, never by `Arm: 2`
        if self.key.contains('|') && !all.iter().any(|v| matches!(v.1, Value::Count(..))) { return None; }
        Some(Said::with(self.key, "", all)).filter(|s| s == text)
    }
}

fn value(text: &str) -> Value {
    if let Ok(n) = text.parse::<i64>() { return Value::Count(n, text.into()); }
    find(text).or_else(|| look(text)).map_or_else(|| Value::Name(text.into()), Value::Said)
}
/// `a, b and c`.
fn both(text: &str) -> Value {
    match (value(text), text.rsplit_once(" and ")) { (Value::Name(_), Some((a, b))) => Value::Said(Said::with("{a} and {b}", "", vec![("a", both(a)), ("b", value(b))])), (v, _) => v }
}
/// An appearance, as `orange glossy paint`.
fn look(text: &str) -> Option<Said> {
    let skin = |t: &str| Skin::ALL.into_iter().find(|s| s.says() == t);
    if let Some(s) = skin(text) { return Some(Said::known(s.says())); }
    let (tint, rest) = text.split_once(' ')?;
    let (tint, skin) = (Tint::ALL.into_iter().find(|t| t.called() == tint)?, skin(rest)?);
    Some(crate::view::picture::full_name(Coat { skin, tint }).inside())
}

/// One of the sentences, or several of them one behind the other.
fn find(text: &str) -> Option<Said> {
    let (with, alone) = &*FORMS;
    if alone.contains(&text) { return Some(Said::known(text.to_string())); }
    if let Some(s) = with.iter().find_map(|f| f.read(text)) { return Some(s); }
    for (i, _) in text.match_indices(". ") {
        let (a, b) = (&text[..i], &text[i + 2..]);
        if let Some(s) = find(&text[..=i]) { return Some(s.then(said(b), " ")); }
        if let Some(s) = find(a) { return Some(s.then(said(b), ". ")); }
    }
    for (i, _) in text.match_indices(", ") { if let (Some(a), Some(b)) = (find(&text[..i]), find(&text[i + 2..])) { return Some(a.then(b, ", ")); } }
    // a note of one of several designs begins with its name
    if let Some((name, note)) = text.split_once(": ") && let Some(s) = find(note) { return Some(Said::name(name.to_string()).then(s, ": ")); }
    find(text.strip_suffix('.')?).map(Said::sentence)
}

/// What the other program said.
pub fn said(text: &str) -> Said { find(text).filter(|s| s == text).unwrap_or_else(|| Said::known(text.to_string())) }

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_say::Language;

    #[test]
    fn sentences_are_found_again() {
        let trial = Language::trial();
        // the brackets of the language for tests stand around each text that it knows
        for (text, is) in [
            ("There is no solid in this file.", "⟦⟧"),
            ("3 steps can be edited (1 of them could not be checked), 1 came over as an exact solid, 1 is missing. Not every solid is the same as in the file.", "⟦⟧, ⟦⟧, ⟦⟧. ⟦⟧"),
            ("All 4 components stand in their places, 1 of them in an earlier shape.", "⟦⟧, ⟦⟧."),
            ("4 joints came along: drag a part to move it.", "⟦⟧"),
            ("Arm: 2 joints were left out: J, K. Its two sides do not stand in one line.", "Arm: ⟦⟦⟧⟧"),
            ("Lid is a look in #102030 in the file. The closest look here is orange glossy paint.", "⟦⟦⟧⟦⟦⟧⟦⟧⟧⟧"),
            ("Lid, Pin and Rod are oak in the file. The closest look here is pine.", "⟦⟦⟧⟦⟧⟧"),
            ("The drawing has a spline and a curve in space, which sketches here do not have.", "⟦⟦⟦⟧⟦⟧⟧⟧"),
            ("This is how it was after an earlier step. The last solid in its file cannot be read: it is too odd.", "⟦⟧"),
        ] {
            let s = said(text);
            assert_eq!(s, text);
            let shown = s.shown(&trial);
            let mut left = String::new();
            let mut deep = 0;
            for c in shown.chars() { match c { '⟦' => { deep += 1; left.push(c); } '⟧' => { deep -= 1; left.push(c); } c if deep == 0 => left.push(c), _ => {} } }
            assert_eq!(left, is, "{shown}");
        }
        assert!(!said("Something new that it says 3 times.").is_plain());
    }
}
