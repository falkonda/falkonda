//! What a message may say, and what is added up from it.

use serde::Deserialize;
use std::collections::BTreeMap;

/// No honest message is longer.
pub const LONGEST: usize = 16_384;
const MOST_TOOLS: usize = 300;
const MOST_TIMES: u32 = 10_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    version: String,
    system: String,
    graphics: Option<String>,
    start: Option<f64>,
    tools: BTreeMap<String, u32>,
    faults: u32,
}

/// One more message under this name, and so many times.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: &'static str,
    pub name: String,
    pub times: u32,
}

/// None if it is not from the program.
pub fn rows(text: &str) -> Option<Vec<Row>> {
    if text.len() > LONGEST {
        return None;
    }
    let m: Message = serde_json::from_str(text).ok()?;
    let fits = is_version(&m.version)
        && is_name(&m.system)
        && m.graphics.as_deref().is_none_or(is_name)
        && m.start.is_none_or(|s| (0.0..3600.0).contains(&s))
        && m.tools.len() <= MOST_TOOLS
        && m.tools.keys().all(|t| is_name(t));
    if !fits {
        return None;
    }
    let row = |kind, name: &str, times: u32| Row { kind, name: name.to_owned(), times: times.min(MOST_TIMES) };
    let mut out = vec![row("version", &m.version, 1), row("system", &m.system, 1)];
    out.extend(m.graphics.iter().map(|g| row("graphics", g, 1)));
    out.extend(m.start.map(|s| row("start", span(s), 1)));
    out.extend((m.faults > 0).then(|| row("faults", &m.version, m.faults)));
    out.extend(m.tools.iter().filter(|t| *t.1 > 0).map(|(name, times)| row("tool", name, *times)));
    Some(out)
}

fn is_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_name(name: &str) -> bool {
    (1..=80).contains(&name.len()) && name.bytes().all(|b| (b' '..=b'~').contains(&b) && !b"<>\"\\{}".contains(&b))
}

/// Seconds until the first picture, in a few steps.
fn span(s: f64) -> &'static str {
    match s {
        s if s < 1.0 => "under 1 s",
        s if s < 2.0 => "1 to 2 s",
        s if s < 5.0 => "2 to 5 s",
        s if s < 10.0 => "5 to 10 s",
        _ => "over 10 s",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"version":"0.9.0","system":"Windows 11","graphics":"Intel HD 3000","start":4.2,"tools":{"Fillet":6,"Hole":0},"faults":1}"#;

    #[test]
    fn a_message_becomes_rows() {
        let rows = rows(GOOD).unwrap();
        let all: Vec<_> = rows.iter().map(|r| (r.kind, r.name.as_str(), r.times)).collect();
        assert_eq!(all, [
            ("version", "0.9.0", 1), ("system", "Windows 11", 1), ("graphics", "Intel HD 3000", 1),
            ("start", "2 to 5 s", 1), ("faults", "0.9.0", 1), ("tool", "Fillet", 6),
        ]);
    }

    #[test]
    fn what_is_strange_is_refused() {
        for (from, to) in [
            ("0.9.0", "x"), ("Windows 11", "<script>"), ("4.2", "-1"), ("\"faults\":1", "\"faults\":1,\"name\":\"a\""),
            ("Fillet", ""), ("\"faults\":1", "\"faults\":-1"), ("Windows 11", "a\\nb"),
        ] {
            assert!(rows(&GOOD.replace(from, to)).is_none(), "{to}");
        }
        assert!(rows("").is_none() && rows(&format!("{GOOD}{}", " ".repeat(LONGEST))).is_none());
        assert_eq!(rows(&GOOD.replace(":6", ":4000000")).unwrap()[5].times, MOST_TIMES);
    }
}
