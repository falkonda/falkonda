//! Text with numbers in it: `{width}` shows what the parameter is, `{width/2}` half of it. A brace that stands
//! alone is only a brace, and `{{` is one that never begins anything.
use crate::sums::{names_in, rename};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Bit<'a> { Say(&'a str), /** A brace that was written twice. */ Twice(&'a str), Sum(&'a str) }

fn bits(text: &str) -> Vec<Bit<'_>> {
    let (mut out, mut rest) = (vec![], text);
    while let Some(i) = rest.find(['{', '}']) {
        let (sign, next) = (&rest[i..i + 1], &rest[i + 1..]);
        if i > 0 { out.push(Bit::Say(&rest[..i])); }
        if next.starts_with(sign) { out.push(Bit::Twice(sign)); rest = &next[1..]; continue; }
        let end = next.find(['{', '}']).filter(|k| sign == "{" && next[*k..].starts_with('}') && !next[..*k].trim().is_empty());
        match end { Some(k) => { out.push(Bit::Sum(&next[..k])); rest = &next[k + 1..]; } None => { out.push(Bit::Say(sign)); rest = next; } }
    }
    if !rest.is_empty() { out.push(Bit::Say(rest)); }
    out
}

/// The text as it is read, with an answer in the place of every sum.
pub fn fill(text: &str, mut ask: impl FnMut(&str) -> Result<String, String>) -> Result<String, String> {
    let mut out = String::new();
    for b in bits(text) { match b { Bit::Say(s) | Bit::Twice(s) => out.push_str(s), Bit::Sum(s) => out.push_str(&ask(s.trim())?) } }
    Ok(out)
}

/// The names its sums use.
pub fn names(text: &str) -> BTreeSet<String> { bits(text).into_iter().filter_map(|b| if let Bit::Sum(s) = b { Some(names_in(s)) } else { None }).flatten().collect() }

/// The same text with a parameter called something else.
pub fn renamed(text: &str, from: &str, to: &str) -> String {
    bits(text).into_iter().map(|b| match b { Bit::Say(s) => s.to_string(), Bit::Twice(s) => s.repeat(2), Bit::Sum(s) => format!("{{{}}}", rename(s, from, to)) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_in_braces_are_answered() {
        let say = |t: &str| fill(t, |s| crate::sums::evaluate(s, &|n| (n == "width").then_some(40.0)).map(crate::sums::number));
        assert_eq!(say("W {width} × { width / 2 } mm").unwrap(), "W 40 × 20 mm");
        assert_eq!(say("ä{width}ö").unwrap(), "ä40ö");
        // while it is being typed, and for whoever wants a brace
        for (t, is) in [("{wid", "{wid"), ("a}b", "a}b"), ("{}", "{}"), ("{ }", "{ }"), ("{{width}}", "{width}"), ("{{{width}}}", "{40}"), ("{a{width}", "{a40"), ("", ""), ("{{", "{")] { assert_eq!(say(t).unwrap(), is, "{t}"); }
        assert_eq!(say("{high}").unwrap_err(), "No parameter is called high");
        assert_eq!(names("{a+b} c {{d}} {sqrt(e)}").into_iter().collect::<Vec<_>>(), ["a", "b", "e"]);
        assert_eq!(renamed("{{a}} a {a*2}{b", "a", "long"), "{{a}} a {long*2}{b");
    }
}
