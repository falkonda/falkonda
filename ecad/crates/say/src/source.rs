//! Finds in the source what the window says: what stands in `say!`, and what was written straight into the code.

use crate::pattern;
use proc_macro2::{Delimiter, LineColumn, TokenStream, TokenTree};
use std::path::{Path, PathBuf};

include!("../../say-macro/src/quoted.rs");

/// A text in `say!`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub line: usize,
    pub key: String,
    pub sense: String,
}

/// Words that nobody marked, so that they are English in every language.
#[derive(Clone, Debug)]
pub struct Forgotten {
    pub line: usize,
    pub text: String,
    /// What to write in its place: from, to, and the new source.
    mend: (LineColumn, LineColumn, String),
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub told: Vec<Told>,
    pub forgotten: Vec<Forgotten>,
}

/// Macros whose texts nobody sees in the window.
const SILENT: [&str; 25] = [
    "assert", "assert_eq", "assert_ne", "debug_assert", "debug_assert_eq", "panic", "unreachable", "todo", "unimplemented", "include_str",
    "include_bytes", "env", "option_env", "concat", "matches", "println", "eprintln", "print", "eprint", "cfg", "compile_error", "json", "plain", "write", "writeln",
];
/// Functions that take a name for the program, for a file or for the owner of a thread, not for people.
const NAMED: [&str; 17] = [
    "Name", "code", "same", "expect", "id", "name", "contains", "starts_with", "ends_with", "strip_prefix", "strip_suffix", "split", "split_once", "find",
    "replace", "replacen", "report",
];
/// Tables whose texts are known as they stand. A second text behind the first is a key.
const TABLES: [&str; 1] = ["commands"];
/// Functions that take the name of a step, which is shown later: see `Said::known`.
const STEPS: [&str; 5] = ["change", "edit", "take_moved", "take_new", "New"];
/// Units, which look like words.
const UNITS: [&str; 8] = ["MHz", "GHz", "kHz", "Mbit", "Gbit", "kbit", "Ohm", "Hz"];
/// Functions of the window whose first text only tells one thing on the screen from another.
const FIRST_IS_ID: [&str; 12] = [
    "icon_button", "button", "side_button", "check", "slider", "scrolled", "scroll_by", "reveal", "one_of", "begin_list", "typed", "field",
];

/// Looks through one file.
pub fn look(source: &str) -> Result<Found, String> {
    let tokens: TokenStream = source.parse().map_err(|e| format!("not Rust: {e}"))?;
    let mut found = Found::default();
    walk(tokens, &mut found, false)?;
    Ok(found)
}

/// Every Rust file below a folder, or the file itself, in order.
pub fn files(at: &Path) -> Vec<PathBuf> {
    if at.is_file() {
        return vec![at.to_owned()];
    }
    let mut all: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !["tests", "target", "examples", "benches"].iter().any(|n| path.ends_with(n)) {
                all.extend(files(&path));
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            all.push(path);
        }
    }
    all.sort();
    all
}

/// The texts of lessons and courses, which are files of their own: `.md` in a folder `en`.
pub fn lessons(at: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && !path.ends_with("target") {
            all.extend(lessons(&path));
        } else if at.ends_with("en") && path.extension().is_some_and(|e| e == "md") {
            all.push(path);
        }
    }
    all.sort();
    all
}

/// What a lesson or a course says: titles, paragraphs, and the words in its figures.
pub fn read_lesson(text: &str) -> Vec<Told> {
    /// Lines that are for the program.
    const SILENT: [&str; 6] = ["see:", "minutes:", "level:", "goal:", "do:", "lesson:"];
    const SPOKEN: [&str; 3] = ["short:", "rule:", "try:"];
    let mut all: Vec<Told> = Vec::new();
    let mut add = |line: usize, text: &str| {
        let text = text.trim();
        if text.chars().any(char::is_alphabetic) {
            all.push(Told { line, key: crate::pattern::plain_key(text), sense: String::new() });
        }
    };
    let (mut paragraph, mut start, mut is_figure) = (String::new(), 0, false);
    for (i, line) in text.lines().chain([""]).enumerate() {
        let (at, line) = (i + 1, line.trim());
        if line.starts_with("```") {
            is_figure = !is_figure && line.starts_with("```figure");
            continue;
        }
        if is_figure {
            let mut words = line.split_whitespace();
            if words.next() == Some("text") {
                add(at, &words.skip(3).collect::<Vec<_>>().join(" "));
            }
            continue;
        }
        let title = line.strip_prefix("## ").or(line.strip_prefix("# "));
        let is_silent = SILENT.iter().any(|s| line.starts_with(s));
        if line.is_empty() || is_silent || title.is_some() {
            add(start, &std::mem::take(&mut paragraph));
            title.into_iter().for_each(|t| add(at, t));
            continue;
        }
        let spoken = SPOKEN.iter().find_map(|s| line.strip_prefix(s));
        if spoken.is_some() {
            add(start, &std::mem::take(&mut paragraph));
        }
        if paragraph.is_empty() {
            start = at;
        } else {
            paragraph.push(' ');
        }
        paragraph += spoken.unwrap_or(line).trim();
    }
    all
}

/// Puts `say!` around all that is forgotten. What does not compile after it wants a look by hand.
pub fn wrapped(source: &str) -> Result<String, String> {
    let found = look(source)?;
    let mut starts = vec![0];
    starts.extend(source.match_indices('\n').map(|(i, _)| i + 1));
    // Columns count characters.
    let byte = |at: LineColumn| {
        let line = starts[at.line - 1];
        line + source[line..].char_indices().nth(at.column).map_or(source.len() - line, |(i, _)| i)
    };
    let mut out = source.to_owned();
    for f in found.forgotten.iter().rev() {
        out.replace_range(byte(f.mend.0)..byte(f.mend.1), &f.mend.2);
    }
    let has_it = out.lines().any(|l| l.starts_with("use ecad_say::") && l.contains("say"));
    if !found.forgotten.is_empty() && !has_it {
        let first = out.find("\nuse ").map_or(0, |i| i + 1);
        let both = (out.contains("say!("), out.contains("word!("));
        out.insert_str(first, match both {
            (true, true) => "use ecad_say::{say, word};\n",
            (false, _) => "use ecad_say::word;\n",
            _ => "use ecad_say::say;\n",
        });
    }
    Ok(out)
}

fn walk(tokens: TokenStream, found: &mut Found, silent: bool) -> Result<(), String> {
    walk_in(tokens, found, silent, "say")
}

/// `with` is the macro that a text gets here.
fn walk_in(tokens: TokenStream, found: &mut Found, silent: bool, with: &str) -> Result<(), String> {
    let all: Vec<TokenTree> = tokens.into_iter().collect();
    let is = |i: usize, c: char| matches!(all.get(i), Some(TokenTree::Punct(p)) if p.as_char() == c);
    let word = |i: Option<usize>| match i.and_then(|i| all.get(i)) {
        Some(TokenTree::Ident(w)) => w.to_string(),
        _ => String::new(),
    };
    let mut i = 0;
    while i < all.len() {
        match &all[i] {
            // `#[…]`, and what `#[cfg(test)]` stands before.
            TokenTree::Punct(p) if p.as_char() == '#' => {
                let at = if is(i + 1, '!') { i + 2 } else { i + 1 };
                if let Some(TokenTree::Group(g)) = all.get(at) {
                    i = at;
                    let what = g.stream().to_string().replace(' ', "");
                    if what == "cfg(test)" || what == "test" {
                        while i + 1 < all.len() && !matches!(&all[i + 1], TokenTree::Group(g) if g.delimiter() == Delimiter::Brace) && !is(i + 1, ';') {
                            i += 1;
                        }
                        i += 1;
                    }
                }
            }
            TokenTree::Ident(name) if is(i + 1, '!') && matches!(all.get(i + 2), Some(TokenTree::Group(_))) => {
                let Some(TokenTree::Group(g)) = all.get(i + 2) else { unreachable!() };
                let name = name.to_string();
                let inside: Vec<TokenTree> = g.stream().into_iter().collect();
                let text = inside.first().and_then(literal);
                if name == "say" {
                    let line = g.span_open().start().line;
                    let text = text.ok_or(format!("line {line}: say! without a text"))?;
                    let sense = inside.windows(2).find(|w| matches!(&w[0], TokenTree::Ident(a) if a == "as")).and_then(|w| literal(&w[1]));
                    let key = pattern::key(&text).map_err(|e| format!("line {line}: {e}"))?;
                    found.told.push(Told { line, key, sense: sense.unwrap_or_default() });
                    // the sense is for who translates
                    let at = inside.iter().position(|t| matches!(t, TokenTree::Ident(a) if a == "as")).filter(|i| inside.get(i + 1).and_then(literal).is_some());
                    walk(inside.into_iter().enumerate().filter(|(i, _)| *i > 0 && at.is_none_or(|a| *i != a + 1)).map(|t| t.1).collect(), found, silent)?;
                } else if name == "word" {
                    let key = text.map(|t| pattern::plain_key(&t)).unwrap_or_default();
                    found.told.push(Told { line: g.span_open().start().line, key, sense: String::new() });
                } else if TABLES.contains(&name.as_str()) {
                    for (i, t) in inside.iter().enumerate() {
                        let is_key = i > 0 && literal(&inside[i - 1]).is_some();
                        if let Some(text) = literal(t).filter(|t| !is_key && is_words(t)) {
                            found.told.push(Told { line: t.span().start().line, key: pattern::plain_key(&text), sense: String::new() });
                        }
                    }
                } else if name == "format" && !silent && text.as_deref().is_some_and(is_words) {
                    let (from, to) = (all[i].span().start(), all[i + 1].span().end());
                    found.forgotten.push(Forgotten { line: from.line, text: text.unwrap_or_default(), mend: (from, to, "say!".to_owned()) });
                    walk(inside.into_iter().skip(1).collect(), found, silent)?;
                } else {
                    walk(g.stream(), found, silent || SILENT.contains(&name.as_str()))?;
                }
                i += 2;
            }
            // `(3.4, "What it shows.", draw)`, a moving picture of a tool.
            TokenTree::Group(g) if let Some((line, text)) = film(g) => {
                found.told.push(Told { line, key: pattern::plain_key(&text), sense: String::new() });
            }
            TokenTree::Group(g) => {
                let name = if g.delimiter() == Delimiter::Parenthesis { word(i.checked_sub(1)) } else { String::new() };
                if FIRST_IS_ID.contains(&name.as_str()) {
                    let inside: Vec<TokenTree> = g.stream().into_iter().collect();
                    let comma = inside.iter().position(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')).unwrap_or(0);
                    walk(inside.into_iter().skip(comma).collect(), found, silent)?;
                } else if name == "closable" || name == "row" && ends_with_id(g) {
                    let mut inside: Vec<TokenTree> = g.stream().into_iter().collect();
                    let comma = |t: &TokenTree| matches!(t, TokenTree::Punct(p) if p.as_char() == ',');
                    inside.pop_if(|t| comma(t));
                    let last = inside.iter().rposition(comma).unwrap_or(0);
                    walk(inside.into_iter().take(last).collect(), found, silent)?;
                } else if STEPS.contains(&name.as_str()) {
                    walk_in(g.stream(), found, silent, "word")?;
                } else {
                    walk(g.stream(), found, silent || NAMED.contains(&name.as_str()))?;
                }
            }
            t @ TokenTree::Literal(_) if !silent => {
                let compared = i >= 2 && is(i - 1, '=') && (is(i - 2, '=') || is(i - 2, '!'));
                let matched = is(i + 1, '=') && is(i + 2, '>') || is(i + 1, '|') || i >= 1 && is(i - 1, '|') && !is(i + 1, ',') && i >= 2 && literal(&all[i - 2]).is_some();
                if let Some(text) = literal(t).filter(|t| is_words(t) && !compared && !matched) {
                    let owned = is(i + 1, '.') && ["to_owned", "to_string", "into"].contains(&word(Some(i + 2)).as_str());
                    let to = if owned { all.get(i + 3).unwrap_or(t) } else { t };
                    // In `say!` a bracket and a line mean something.
                    let step = with == "word" || is_step(&all[..i]);
                    let source = if step { t.to_string() } else { t.to_string().replace('{', "{{").replace('}', "}}").replace('|', "||") };
                    let mend = (t.span().start(), to.span().end(), format!("{}!({source})", if step { "word" } else { "say" }));
                    found.forgotten.push(Forgotten { line: t.span().start().line, text, mend });
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

fn film(g: &proc_macro2::Group) -> Option<(usize, String)> {
    let inside: Vec<TokenTree> = g.stream().into_iter().filter(|t| !matches!(t, TokenTree::Punct(p) if p.as_char() == ',')).collect();
    let [TokenTree::Literal(seconds), words, TokenTree::Ident(_)] = inside.as_slice() else { return None };
    seconds.to_string().parse::<f32>().ok()?;
    Some((words.span().start().line, literal(words)?))
}

/// `const LABEL: &str =`
fn is_step(before: &[TokenTree]) -> bool {
    let text: String = before.iter().rev().take(6).map(|t| t.to_string()).collect::<Vec<_>>().into_iter().rev().collect();
    text.ends_with("LABEL:&str=")
}

fn literal(t: &TokenTree) -> Option<String> {
    match t {
        TokenTree::Literal(l) => pattern_text(&l.to_string()),
        _ => None,
    }
}

/// The name of a key, or of several at once: `Ctrl Shift S`, `Enter`.
fn is_keys(text: &str) -> bool {
    const KEYS: [&str; 10] = ["Ctrl", "Shift", "Alt", "Enter", "Esc", "Tab", "Del", "Backspace", "PageUp", "PageDown"];
    const OTHERS: [&str; 7] = ["Space", "Up", "Down", "Left", "Right", "Home", "End"];
    let keys: Vec<&str> = text.split(' ').collect();
    keys.iter().any(|k| KEYS.contains(k)) && keys.iter().all(|k| KEYS.contains(k) || OTHERS.contains(k) || k.chars().count() < 2)
}

/// Whether a text is one for people: a word that begins with a capital, or several words.
pub fn is_words(text: &str) -> bool {
    if is_keys(text) {
        return false;
    }
    let bare = pattern::pieces(text).map_or(text.to_owned(), |p| {
        p.iter().map(|p| if let pattern::Piece::Words(w) = p { w.as_str() } else { "0" }).collect()
    });
    // Paths, addresses, S-expressions and names with signs in them.
    if bare.contains("://") || bare.starts_with(['(', '/', '.', '-']) || bare.contains("::") {
        return false;
    }
    let is_word = |w: &str| w.chars().count() >= 2 && w.chars().all(|c| c.is_alphabetic() || "'’-".contains(c)) && w.chars().skip(1).any(char::is_lowercase);
    let words: Vec<&str> = bare.split(|c: char| c.is_whitespace() || ",.;:!?()…\"/".contains(c)).filter(|w| is_word(w)).collect();
    match words.as_slice() {
        [] => false,
        [one] if UNITS.contains(one) => false,
        [one] => {
            let alone = bare.trim().trim_end_matches(['.', ':', '…', '?', '!']) == *one;
            alone && one.chars().next().is_some_and(char::is_uppercase) || !alone && bare.contains(' ')
        }
        _ => bare.contains(' '),
    }
}

/// `row(.., ("a name", 3))`: a pair at the end is what the place is called inside.
fn ends_with_id(g: &proc_macro2::Group) -> bool {
    let last = g.stream().into_iter().filter(|t| !matches!(t, TokenTree::Punct(p) if p.as_char() == ',')).last();
    matches!(last, Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis && g.stream().into_iter().next().as_ref().and_then(literal).is_some())
}
