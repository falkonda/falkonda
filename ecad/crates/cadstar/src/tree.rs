//! The archives of CADSTAR: words in brackets, such as `(PT 100 200)`.

/// A word in brackets with what follows it.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub atoms: Vec<Atom>,
    pub nodes: Vec<Node>,
}

/// A value, and whether it stood in quotes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atom {
    pub text: String,
    pub quoted: bool,
}

/// Brackets in brackets. Files have some ten.
const DEEPEST: usize = 100;

/// `None` if a bracket is not closed.
pub fn read(text: &str) -> Option<Node> {
    let mut open: Vec<Node> = Vec::new();
    let mut rest = text.trim_start_matches('\u{feff}');
    loop {
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        match first {
            '(' => {
                rest = rest[1..].trim_start();
                let end = rest.find(|c: char| c.is_whitespace() || "()\"".contains(c))?;
                if open.len() >= DEEPEST {
                    return None;
                }
                open.push(Node { name: rest[..end].to_owned(), ..Node::default() });
                rest = &rest[end..];
            }
            ')' => {
                rest = &rest[1..];
                let done = open.pop()?;
                match open.last_mut() {
                    Some(parent) => parent.nodes.push(done),
                    None => return Some(done),
                }
            }
            '"' => {
                let (text, end) = quoted(&rest[1..])?;
                open.last_mut()?.atoms.push(Atom { text, quoted: true });
                rest = &rest[1 + end..];
            }
            _ => {
                let end = rest.find(|c: char| c.is_whitespace() || "()\"".contains(c))?;
                open.last_mut()?.atoms.push(Atom { text: rest[..end].to_owned(), quoted: false });
                rest = &rest[end..];
            }
        }
    }
}

/// The text up to the closing quote, and where it goes on behind it. A quote in the text is
/// written twice or behind a backslash.
fn quoted(text: &str) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut all = text.char_indices().peekable();
    while let Some((i, c)) = all.next() {
        match c {
            '\\' => match all.next()?.1 {
                'n' => out.push('\n'),
                c @ ('"' | '\\') => out.push(c),
                c => out.extend(['\\', c]),
            },
            '"' if all.peek().is_some_and(|n| n.1 == '"') => {
                all.next();
                out.push('"');
            }
            '"' => return Some((out, i + 1)),
            c => out.push(c),
        }
    }
    None
}

impl Node {
    pub fn text(&self, i: usize) -> &str {
        self.atoms.get(i).map_or("", |a| &a.text)
    }

    pub fn int(&self, i: usize) -> i64 {
        self.text(i).parse().unwrap_or(0)
    }

    pub fn get(&self, name: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.nodes.iter().filter(move |n| n.name == name)
    }

    /// The node behind several names.
    pub fn at(&self, path: &[&str]) -> Option<&Node> {
        path.iter().try_fold(self, |n, name| n.get(name))
    }
}
