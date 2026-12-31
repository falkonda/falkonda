//! Symbols and footprints of a library. Their pins and pads are known by their numbers and their drawings by how they
//! look, as programs give new ids to the same things.

use crate::tree::{NO_MATTER, is_plain, key, parts, same, shown, title};
use ecad_sexpr::{Doc, Kind, NodeId};
use std::collections::HashMap;

/// More than this is not told about one change.
const MOST: usize = 12;
/// What a program writes for itself.
pub(crate) const IDS: [&str; 2] = ["uuid", "tstamp"];

pub(crate) fn is_of_library(doc: &Doc) -> bool {
    matches!(doc.head(doc.root()), Some("footprint" | "module" | "kicad_symbol_lib"))
}

/// What a list of a part is known by.
pub(crate) fn own_key(doc: &Doc, node: NodeId) -> String {
    let head = doc.head(node).unwrap_or_default();
    let word = |n: NodeId| doc.arg(n, 0).filter(|a| doc.kind(*a) != Kind::List).map(|a| doc.text(a));
    let name = match head {
        // `(pin passive line … (number "3"))`
        "pin" => doc.find(node, "number").or(Some(node)).and_then(word),
        "file" => doc.find(node, "name").and_then(word),
        "pad" | "property" | "symbol" | "model" | "unit" | "pin_map" => word(node),
        "fp_text" => word(node).filter(|w| w != "user"),
        _ => None,
    };
    name.map_or(head.to_owned(), |name| format!("{head} {name}"))
}

/// Whether there can be many of these, of which none has a name.
fn is_figure(key: &str) -> bool {
    let all = ["polyline", "rectangle", "circle", "arc", "bezier", "ellipse", "text", "text_box", "image", "zone", "group", "dimension", "table"];
    key.starts_with("fp_") && !key.contains(' ') || all.contains(&key)
}

/// All that a list says, without ids.
fn words(doc: &Doc, node: NodeId, out: &mut String) {
    if doc.kind(node) != Kind::List {
        out.push_str(doc.raw(node));
        return out.push(' ');
    }
    if doc.head(node).is_some_and(|h| IDS.contains(&h)) {
        return;
    }
    out.push('(');
    doc.children(node).for_each(|c| words(doc, c, out));
    out.push(')');
}

pub(crate) fn says(doc: &Doc, node: NodeId) -> String {
    let mut out = String::new();
    words(doc, node, &mut out);
    out
}

fn stem(key: &str) -> &str {
    key.rsplit_once('#').filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit())).map_or(key, |(stem, _)| stem)
}

/// Gives the lists of `side` that have no name of their own the keys of those in `base` that they were. A line that was
/// taken out before another one must not make that one look changed.
pub(crate) fn match_up(base: (&Doc, &[(String, NodeId)]), side: (&Doc, &mut [(String, NodeId)])) {
    let mut before: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (key, _)) in base.1.iter().enumerate() {
        before.entry(stem(key).to_owned()).or_default().push(i);
    }
    let mut now: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (key, _)) in side.1.iter().enumerate() {
        now.entry(stem(key).to_owned()).or_default().push(i);
    }
    for (stem, all) in now {
        let mut old = before.remove(&stem).unwrap_or_default();
        if all.len() < 2 && old.len() < 2 && !is_figure(&stem) {
            continue;
        }
        let mut same: HashMap<String, Vec<usize>> = HashMap::new();
        for &i in old.iter().rev() {
            same.entry(says(base.0, base.1[i].1)).or_default().push(i);
        }
        let mut left = Vec::new();
        for i in all {
            let text = says(side.0, side.1[i].1);
            match same.get_mut(&text).and_then(Vec::pop) {
                Some(k) => {
                    side.1[i].0.clone_from(&base.1[k].0);
                    old.retain(|o| *o != k);
                }
                None => left.push((i, text)),
            }
        }
        let mut old = old.into_iter();
        let mut twice: HashMap<String, usize> = HashMap::new();
        for (i, text) in left {
            side.1[i].0 = match old.next() {
                Some(k) => base.1[k].0.clone(),
                // The same new line from both sides is one line.
                None => {
                    let n = twice.entry(text.clone()).or_default();
                    *n += 1;
                    format!("{stem} new {n} {text}")
                }
            };
        }
    }
}

/// What a person would call something of a part. Empty for the part itself.
pub(crate) fn own_title(doc: &Doc, node: NodeId) -> Option<String> {
    let head = doc.head(node).unwrap_or_default();
    let word = |n: NodeId| doc.arg(n, 0).map(|a| doc.text(a).into_owned());
    Some(match head {
        "symbol" => {
            let name = word(node).unwrap_or_default();
            // `LM358_2_1` is the second half. 0 is what all have, and a chip of one piece has only a first.
            let unit = name.rsplit('_').nth(1).filter(|_| doc.find(node, "property").is_none());
            unit.and_then(|u| u.parse::<u32>().ok()).filter(|u| *u > 1).map_or(String::new(), |u| format!("unit {u}"))
        }
        "pin" => format!("pin {}", doc.find(node, "number").or(Some(node)).and_then(word).unwrap_or_default()),
        "footprint" | "module" => String::new(),
        "descr" => "description".to_owned(),
        "tags" => "keywords".to_owned(),
        "model" | "embedded_files" => "3D model".to_owned(),
        h if is_figure(h) => "drawing".to_owned(),
        _ => return None,
    })
}

/// Says in short sentences what is different in a symbol or a footprint, and nothing about its looks as a file.
pub fn told(old: &Doc, new: &Doc) -> Vec<String> {
    let mut out = Vec::new();
    list(old, old.root(), new, new.root(), "", &mut out);
    let mut all: Vec<String> = Vec::new();
    for line in out {
        if !all.contains(&line) {
            all.push(line);
        }
    }
    if all.len() > MOST {
        let more = all.len() - MOST + 1;
        all.truncate(MOST - 1);
        all.push(format!("and {more} more changes"));
    }
    all
}

fn list(old: &Doc, b: NodeId, new: &Doc, m: NodeId, above: &str, out: &mut Vec<String>) {
    let (base_words, base) = parts(old, b, true);
    let (own_words, mut own) = parts(new, m, true);
    match_up((old, &base), (new, &mut own));
    let text = |doc: &Doc, all: &[NodeId]| {
        let words = all.iter().skip(1).map(|w| doc.text(*w).into_owned());
        words.filter(|w| w != "hide").map(|w| if w == "~" { String::new() } else { w }).collect::<Vec<_>>()

    };
    let (x, y) = (text(old, &base_words), text(new, &own_words));
    match (is_hidden(old, b), is_hidden(new, m)) {
        _ if above.is_empty() => {}
        (false, true) => out.push(format!("{above}: hidden now")),
        (true, false) => out.push(format!("{above}: shown now")),
        _ => {}
    }
    if x != y && !(above.is_empty() && x.len() == 1) {
        let (x, y): (Vec<_>, Vec<_>) = match x.len() == y.len() {
            true => x.into_iter().zip(y).filter(|(a, b)| a != b).unzip(),
            false => (x, y),
        };
        out.push(instead(above, &x.join(" "), &y.join(" ")));
    }
    let of: HashMap<&str, NodeId> = base.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    let has: HashMap<&str, NodeId> = own.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    let is_told = |doc: &Doc, n: NodeId| {
        !doc.head(n).is_some_and(|h| IDS.contains(&h) || NO_MATTER.contains(&h) || h == "version" || h == "hide")
    };
    // Newer files say more, also where it is as it always was.
    let is_told_alone = |doc: &Doc, n: NodeId| is_told(doc, n) && !is_usual(doc, n);
    for (key, n) in own.iter().filter(|(_, n)| is_told(new, *n)) {
        let what = title(new, *n, above, true);
        let head = new.head(*n).unwrap_or_default();
        let Some(&o) = of.get(key.as_str()) else {
            if is_usual(new, *n) {
                continue;
            }
            out.push(match (is_figure(head) || what.ends_with("3D model"), head) {
                (true, _) => format!("{what} changed"),
                (_, "pin") => format!("{what} is new, {}", name_of(new, *n)),
                (_, "property") => format!("{what} is new: {}", shown(new, *n).unwrap_or_default()),
                _ => format!("{what} is new"),
            });
            continue;
        };
        if same(old, o, new, *n) || says(old, o) == says(new, *n) {
            continue;
        }
        if head == "effects" && looks(old, o) == looks(new, *n) {
            continue;
        }
        let is_field = head == "property";
        if head == "at" {
            out.push(if above.is_empty() { what } else { above.to_owned() } + " moved");
        } else if is_figure(head) || ["effects", "model", "embedded_files"].contains(&head) {
            out.push(match head {
                "effects" => format!("{above}: looks of its text changed"),
                _ => format!("{what} changed"),
            });
        } else if is_plain(new, *n) && is_plain(old, o) || is_field && !is_alike(shown(old, o), shown(new, *n)) {
            let (a, b) = (shown(old, o), shown(new, *n));
            if !is_alike(a.clone(), b.clone()) {
                out.push(instead(&what, &a.unwrap_or_default(), &b.unwrap_or_default()));
            }
        } else {
            list(old, o, new, *n, &what, out);
        }
    }
    for (_, n) in base.iter().filter(|(k, n)| !has.contains_key(k.as_str()) && is_told_alone(old, *n)) {
        let what = title(old, *n, above, true);
        let is_drawing = is_figure(old.head(*n).unwrap_or_default());
        out.push(if is_drawing { format!("{what} changed") } else { format!("{what} is gone") });
    }
}

/// Early files wrote nothing as a tilde.
fn is_alike(a: Option<String>, b: Option<String>) -> bool {
    let plain = |s: Option<String>| s.filter(|s| s != "~").unwrap_or_default();
    plain(a) == plain(b)
}

/// What a file means as well when it does not say it.
fn is_usual(doc: &Doc, n: NodeId) -> bool {
    let value = doc.arg(n, 0).map(|a| doc.text(a).into_owned());
    match doc.head(n) {
        Some("in_pos_files" | "in_bom" | "on_board") => value.as_deref() == Some("yes"),
        Some(
            "show_name" | "do_not_autoplace" | "duplicate_pin_numbers_are_jumpers" | "exclude_from_sim" | "dnp"
            | "embedded_fonts" | "unlocked" | "locked" | "bold" | "italic" | "power",
        ) => value.as_deref() == Some("no"),
        _ => false,
    }
}

/// Early files say it as a word, some deep inside of the look of a text.
fn is_hidden(doc: &Doc, n: NodeId) -> bool {
    doc.args(n).any(|a| doc.raw(a) == "hide")
        || doc.find(n, "hide").is_some_and(|h| doc.arg(h, 0).is_none_or(|a| doc.raw(a) == "yes"))
        || doc.find(n, "effects").is_some_and(|e| is_hidden(doc, e))
}

/// How a text looks, but for whether it is hidden.
fn looks(doc: &Doc, effects: NodeId) -> Vec<String> {
    let all = doc.children(effects).skip(1).filter(|c| doc.head(*c) != Some("hide") && !is_usual(doc, *c));
    let mut all: Vec<String> = all.map(|c| says(doc, c)).filter(|s| s.trim() != "hide").collect();
    all.sort();
    all
}

fn name_of(doc: &Doc, pin: NodeId) -> String {

    let name = doc.find(pin, "name").and_then(|n| doc.arg(n, 0)).map(|a| doc.text(a).into_owned());
    name.unwrap_or_default()
}

fn instead(what: &str, old: &str, new: &str) -> String {
    match (old.is_empty(), new.is_empty()) {
        (true, true) => format!("{what} changed"),
        (true, false) => format!("{what}: {new}"),
        (false, true) => format!("{what}: empty instead of {old}"),
        _ => format!("{what}: {new} instead of {old}"),
    }
}

/// Numbers that two pins of a unit, or two pads, have now, and had on neither side before.
pub(crate) fn numbers(doc: &Doc) -> HashMap<(String, String), usize> {
    let mut out = HashMap::new();
    let mut open = vec![(doc.root(), String::new())];
    while let Some((n, unit)) = open.pop() {
        for c in doc.children(n).filter(|c| doc.kind(*c) == Kind::List) {
            match doc.head(c) {
                Some("symbol") => open.push((c, doc.arg(c, 0).map_or(String::new(), |a| doc.text(a).into_owned()))),
                Some("pin" | "pad") => *out.entry((key(doc, c, true), unit.clone())).or_default() += 1,
                _ => {}
            }
        }
    }
    out
}
