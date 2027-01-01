// Shared with the tool in `ecad-say`, which reads the same source.

/// What a text in the source means: `"a\n"` or `r#"a"#`. Nothing for other things in quotes.
pub(crate) fn pattern_text(source: &str) -> Option<String> {
    if let Some(raw) = source.strip_prefix('r') {
        let marks = raw.len() - raw.trim_start_matches('#').len();
        return raw.get(marks + 1..raw.len().checked_sub(marks + 1)?).map(str::to_owned);
    }
    let inside = source.strip_prefix('"')?.strip_suffix('"')?;
    let mut text = String::new();
    let mut rest = inside.chars().peekable();
    while let Some(c) = rest.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match rest.next()? {
            'n' => text.push('\n'),
            't' => text.push('\t'),
            'r' => text.push('\r'),
            '0' => text.push('\0'),
            'x' => text.push(u8::from_str_radix(&[rest.next()?, rest.next()?].iter().collect::<String>(), 16).ok()? as char),
            'u' => {
                let code: String = rest.by_ref().skip(1).take_while(|c| *c != '}').filter(|c| *c != '_').collect();
                text.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
            }
            '\n' => while rest.next_if(|c| c.is_whitespace()).is_some() {},
            c => text.push(c),
        }
    }
    Some(text)
}
