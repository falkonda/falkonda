// What stands between the quotes of `say!`. The macro and the crate read it with the same code.

/// A piece of a text: words, or a place for a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Words(String),
    /// Its name (`1`, `2` … for `{}`) and how the English form writes it (`.2`).
    Value(String, String),
}

/// Reads one text, as `format!` does.
pub(crate) fn pieces(text: &str) -> Result<Vec<Piece>, String> {
    let mut all = Vec::new();
    let mut words = String::new();
    let mut unnamed = 0;
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '{' | '}' if rest.peek() == Some(&c) => {
                rest.next();
                words.push(c);
            }
            '{' => {
                let mut inside = String::new();
                loop {
                    match rest.next() {
                        Some('}') => break,
                        Some(c) => inside.push(c),
                        None => return Err(format!("a {{ is not closed in \"{text}\"")),
                    }
                }
                let (name, form) = inside.split_once(':').unwrap_or((&inside, ""));
                let name = match name.trim() {
                    "" => {
                        unnamed += 1;
                        unnamed.to_string()
                    }
                    n if n.chars().all(|c| c.is_alphanumeric() || c == '_') => n.to_owned(),
                    n => return Err(format!("{{{n}}} is not a name")),
                };
                if !words.is_empty() {
                    all.push(Piece::Words(std::mem::take(&mut words)));
                }
                all.push(Piece::Value(name, form.to_owned()));
            }
            '}' => return Err(format!("a }} is too much in \"{text}\"")),
            c => words.push(c),
        }
    }
    if !words.is_empty() {
        all.push(Piece::Words(words));
    }
    Ok(all)
}

/// The forms of a text for one and for several, which stand with `|` between them. `||` is a real one.
pub(crate) fn forms(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let last = all.last_mut().expect("there is always one");
        match c {
            '|' if rest.peek() == Some(&'|') => {
                rest.next();
                last.push('|');
            }
            '|' => all.push(String::new()),
            c => last.push(c),
        }
    }
    all
}

/// How a text stands in the files of the languages: as in the code, without how numbers are written.
#[allow(dead_code)]
pub(crate) fn key(text: &str) -> Result<String, String> {
    let mut key = String::new();
    for (i, form) in forms(text).iter().enumerate() {
        if i > 0 {
            key.push('|');
        }
        for piece in pieces(form)? {
            match piece {
                Piece::Words(w) => {
                    for c in w.chars() {
                        key.push(c);
                        if matches!(c, '{' | '}' | '|') {
                            key.push(c);
                        }
                    }
                }
                Piece::Value(name, _) => {
                    key.push('{');
                    key.push_str(&name);
                    key.push('}');
                }
            }
        }
    }
    Ok(key)
}

/// The same for a text without places for values.
#[allow(dead_code)]
pub(crate) fn plain_key(text: &str) -> String {
    text.replace('{', "{{").replace('}', "}}").replace('|', "||")
}
