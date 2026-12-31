//! What keys are called on the computer in use. The code writes them as on a PC, `Ctrl Shift Z`; on a Mac people read
//! `Cmd Shift Z`, as it is the key they press there.

use std::borrow::Cow;

/// The words as they are read here.
pub fn here(words: &str) -> Cow<'_, str> {
    if cfg!(target_os = "macos") { on_a_mac(words) } else { Cow::Borrowed(words) }
}

/// Keys of more than one letter that follow `Ctrl` in our words.
const LONG: [&str; 23] = [
    "Enter", "Esc", "Up", "Down", "Left", "Right", "Home", "End", "Page", "PageUp", "PageDown", "Backspace", "Del",
    "Shift", "Alt", "Ctrl", "Tab", "Space", "click", "Click", "middle", "wheel", "right",
];
/// A Mac keeps these for itself with Cmd: it hides or minimises the window, changes to another program, or searches the
/// computer. The key Control works everywhere as well, so they keep their name.
const KEPT: [&str; 4] = ["H", "M", "Tab", "Space"];

fn on_a_mac(words: &str) -> Cow<'_, str> {
    if !words.contains("Ctrl") && !words.contains("Alt") {
        return Cow::Borrowed(words);
    }
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = ["Ctrl", "Alt"].iter().filter_map(|k| rest.find(k)).min() {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let key = if from.starts_with("Ctrl") { "Ctrl" } else { "Alt" };
        let after = &from[key.len()..];
        let inside = out.ends_with(char::is_alphanumeric) || after.starts_with(char::is_alphanumeric);
        out.push_str(match key {
            _ if inside || !is_key(after) => key,
            "Ctrl" if !keeps(after) => "Cmd",
            "Alt" => "Option",
            _ => key,
        });
        rest = after;
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The next word, without what joins keys and what ends a sentence.
fn next(after: &str) -> &str {
    let word = after.trim_start_matches([' ', '+', '-', '\u{a0}']);
    let end = word.char_indices().find(|(i, c)| *i > 0 && !c.is_alphanumeric());
    &word[..end.map_or(word.len(), |(i, _)| i)]
}

/// A part may be called "Ctrl panel", and keeps its name.
fn is_key(after: &str) -> bool {
    let word = next(after);
    word.chars().count() <= 1 || LONG.contains(&word) || !after.starts_with([' ', '+', '-', '\u{a0}'])
        || word.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok())
}

fn keeps(after: &str) -> bool {
    let word = next(after);
    // also with Shift, which goes through the tabs the other way
    KEPT.contains(&word) || after.starts_with(" Shift Tab")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_reads_its_own_keys() {
        for (pc, mac) in [
            ("Ctrl Z", "Cmd Z"),
            ("Ctrl ,", "Cmd ,"),
            ("Moved. Ctrl Z takes it back", "Moved. Cmd Z takes it back"),
            ("Ctrl Shift S", "Cmd Shift S"),
            ("Ctrl Alt E or Alt F4", "Cmd Option E or Option F4"),
            ("Ctrl + middle", "Cmd + middle"),
            ("Ctrl", "Cmd"),
            ("Ctrl.", "Cmd."),
            ("Ctrl H", "Ctrl H"),
            ("Ctrl Shift Tab", "Ctrl Shift Tab"),
            ("Ctrl Tab, Ctrl W", "Ctrl Tab, Cmd W"),
            ("Ctrl panel", "Ctrl panel"),
            ("Alternator, MotorCtrl", "Alternator, MotorCtrl"),
            ("Ctrl Panel und Ä", "Ctrl Panel und Ä"),
            ("Nothing here", "Nothing here"),
        ] {
            assert_eq!(on_a_mac(pc), mac);
        }
    }

    #[test]
    fn everybody_else_reads_what_stands_there() {
        assert_eq!(here("Ctrl Z") == "Ctrl Z", !cfg!(target_os = "macos"));
    }
}
