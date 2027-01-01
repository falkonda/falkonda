//! Which chips were compared with their data sheets or something else that is real.

use std::sync::LazyLock;

/// What was read, and of what.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Checked {
    /// The maker of the sheet, and its number or date, or a driver and its version, or a shop.
    pub with: &'static str,
    /// What was compared.
    pub what: &'static str,
    /// What wasn't, if it is known only in part.
    pub open: Option<&'static str>,
}

static TABLE: LazyLock<Vec<(Vec<&str>, Checked)>> = LazyLock::new(|| {
    let lines =
        include_str!("checked.txt").lines().filter(|l| !l.starts_with('#') && !l.is_empty());
    let read = |line: &'static str| {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let (names, with, what, open) = match parts[..] {
            [names, with, what] => (names, with, what, None),
            [names, with, what, open] => (names, with, what, Some(open)),
            _ => panic!("{line}"),
        };
        (names.split_whitespace().collect(), Checked { with, what, open })
    };
    lines.map(read).collect()
});

/// The names are in capitals.
pub fn checked(names: &str) -> Option<Checked> {
    let is_edge = |c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ')' | ',');
    let fits = |word: &str, name: &str| {
        let is_same = |(w, n): (u8, u8)| w == n || n == b'#' && w.is_ascii_digit();
        // `LM35` is not the LM358.
        let (name, goes_on) = name.strip_suffix('*').map_or((name, false), |n| (n, true));
        let ends = goes_on || word.as_bytes().get(name.len()).is_none_or(|c| !c.is_ascii_digit());
        word.len() >= name.len() && ends && word.bytes().zip(name.bytes()).all(is_same)
    };
    // The longest name counts: an `MCP9808*` is no `MCP980*`.
    let of = |word: &str| {
        let long = |all: &[&str]| all.iter().filter(|n| fits(word, n)).map(|n| n.trim_end_matches('*').len()).max();
        let all = TABLE.iter().filter_map(|(all, own)| Some((long(all)?, own)));
        all.reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|a| *a.1)
    };
    names.split(is_edge).find_map(of)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_table_can_be_read() {
        assert!(super::checked("ULN2003ADR SOIC-16").is_some());
        assert_eq!(super::checked("ACME123"), None);
        assert!(super::checked("LM358D").unwrap().open.is_none());
        assert!(super::checked("TMP75BQDRQ1").unwrap().with.ends_with("lm75.c"));
        assert!(super::checked("MCP9808T-E_MS").unwrap().with.ends_with("jc42.c"));
        assert!(super::checked("SN74LVC1G14DCK").unwrap().open.is_some());
        assert!(super::TABLE.iter().all(|(names, own)| {
            !names.is_empty() && !own.with.is_empty() && !own.what.is_empty()
        }));
    }
}
