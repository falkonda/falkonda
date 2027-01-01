//! The replacements that makers name themselves for parts of others, each with its source.

use crate::nature::letters;
use std::sync::LazyLock;

/// A line of a maker's list of replacements.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Named {
    /// The part of somebody else. With a `*` at its end, any ending will do.
    pub of: &'static str,
    pub by: &'static str,
    pub maker: &'static str,
    /// Where the maker says so.
    pub source: &'static str,
}

static ALL: LazyLock<Vec<Named>> = LazyLock::new(|| {
    let (mut maker, mut source, mut out) = ("", "", Vec::new());
    for line in include_str!("../data/makers.txt").lines() {
        let line = line.trim();
        if let Some(head) = line.strip_prefix('[') {
            (maker, source) = head.trim_end_matches(']').split_once(' ').unwrap_or((head, ""));
        } else if !line.starts_with('#')
            && let Some((by, of)) = line.split_once(':')
        {
            out.extend(of.split_whitespace().map(|of| Named { of, by, maker, source }));
        }
    }
    out
});

/// All of them.
pub fn all() -> &'static [Named] {
    &ALL
}

/// Order numbers add letters for the package and the reel. Digits can be another part.
pub fn is_of(name: &str, family: &str) -> bool {
    let (family, any) = family.strip_suffix('*').map_or((family, false), |f| (f, true));
    let mut rest = name;
    for wanted in letters(family).chars() {
        rest = rest.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        match rest.chars().next() {
            Some(c) if c.eq_ignore_ascii_case(&wanted) => rest = &rest[c.len_utf8()..],
            _ => return false,
        }
    }
    // After a dash comes the voltage, and not the rest of another number.
    any || !rest.starts_with(|c: char| c.is_ascii_digit())
}

/// The maker who names `by` as a replacement of `of`.
pub fn named_by(of: &str, by: &str) -> Option<&'static Named> {
    ALL.iter().find(|n| is_of(by, n.by) && is_of(of, n.of))
}
