// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
//! Text variables, `${NAME}`, and formulas, `@{1 + 2}`.

use crate::formula;
use ecad_sexpr::markup::closing_brace;
use std::cell::Cell;

/// Variables can refer to each other in a circle.
const DEEPEST: u32 = 20;
/// So many may be filled in for one text, and it may become so long. Ten names that each stand for ten others
/// would be more than any memory holds.
const MOST: u32 = 10_000;
const LONGEST: usize = 1 << 20;

thread_local! {
    static LEFT: Cell<u32> = const { Cell::new(MOST) };
}

/// These add a message to the list of rule violations. Nothing shows in the text.
const CHECKS: [&str; 4] = ["ERC_WARNING", "ERC_ERROR", "DRC_WARNING", "DRC_ERROR"];

/// Replaces every `${NAME}` that `lookup` knows, and every formula that makes sense. The others
/// stay as they are.
pub fn expand(text: &str, depth: u32, lookup: &dyn Fn(&str, u32) -> Option<String>) -> String {
    if depth == 0 {
        LEFT.set(MOST);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = next_opening(rest) {
        let is_formula = rest[start..].starts_with('@');
        let inside = &rest[start + 2..];
        let Some(end) = closing_brace(inside) else { break };
        // `\\${NAME}` stands for itself.
        if let Some(before) = rest[..start].strip_suffix('\\') {
            out.push_str(before);
            out.push_str(&rest[start..start + 3 + end]);
            rest = &inside[end + 1..];
            continue;
        }
        if LEFT.get() == 0 || out.len() > LONGEST {
            break;
        }
        LEFT.set(LEFT.get() - 1);
        out.push_str(&rest[..start]);
        let (name, value) = if depth < DEEPEST {
            let name = expand(&inside[..end], depth + 1, lookup);
            let value = if is_formula {
                formula::evaluate(&name)
            } else if CHECKS.iter().any(|c| name.starts_with(c)) {
                Some(String::new())
            } else {
                lookup(&name, depth + 1)
            };
            (name, value)
        } else {
            (String::new(), None)
        };
        let sign = if is_formula { '@' } else { '$' };
        out.push_str(&value.unwrap_or_else(|| format!("{sign}{{{name}}}")));
        rest = &inside[end + 1..];
    }
    out.push_str(rest);
    out
}

fn next_opening(text: &str) -> Option<usize> {
    let before_brace = |(i, _): (usize, &str)| {
        (i > 0 && matches!(text.as_bytes()[i - 1], b'$' | b'@')).then(|| i - 1)
    };
    text.match_indices('{').find_map(before_brace)
}

pub fn has_variable(text: &str) -> bool {
    next_opening(text).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_names() {
        let known = |name: &str, _: u32| (name == "A").then(|| "1".to_owned());
        let read = |text| expand(text, 0, &known);
        assert_eq!(read("x${A}y${B}"), "x1y${B}");
        assert_eq!(read("@{${A} + 1}"), "2");
        assert_eq!(read("\\${A} ${A}"), "${A} 1");
        assert_eq!(read("a${DRC_ERROR what}b"), "ab");
    }

    #[test]
    fn names_for_names_come_to_an_end() {
        fn known(name: &str, depth: u32) -> Option<String> {
            Some(expand(&format!("${{{name}A}}").repeat(10), depth, &known))
        }
        assert!(expand("${A}", 0, &known).len() < 2 * LONGEST);
    }
}
