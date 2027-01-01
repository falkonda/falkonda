//! JSON as people write it: names without quotes, commas at the end, and several things without a list around them.

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Map(all) => all.iter().find(|(n, _)| n == name).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            Value::Number(v) => Some(*v),
            _ => None,
        }
    }

    pub fn list(&self) -> Option<&[Value]> {
        match self {
            Value::List(all) => Some(all),
            _ => None,
        }
    }
}

/// How deep lists may lie in each other.
const DEPTH: usize = 64;

/// All that the text holds. One thing alone is itself, several are a list.
pub fn read(text: &str) -> Option<Value> {
    let mut r = Reader { rest: text.trim_start_matches('\u{feff}') };
    let mut all = Vec::new();
    loop {
        r.skip();
        if r.rest.is_empty() {
            break;
        }
        all.push(r.value(0)?);
        r.skip();
        if !r.eat(',') && !r.rest.is_empty() {
            return None;
        }
    }
    if all.len() == 1 { all.pop() } else { (!all.is_empty()).then_some(Value::List(all)) }
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn skip(&mut self) {
        loop {
            self.rest = self.rest.trim_start();
            if let Some(after) = self.rest.strip_prefix("//") {
                self.rest = after.split_once('\n').map_or("", |s| s.1);
            } else if let Some(after) = self.rest.strip_prefix("/*") {
                self.rest = after.split_once("*/").map_or("", |s| s.1);
            } else {
                return;
            }
        }
    }

    fn eat(&mut self, c: char) -> bool {
        match self.rest.strip_prefix(c) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        self.skip();
        if depth > DEPTH {
            return None;
        }
        match self.rest.chars().next()? {
            '[' => {
                self.eat('[');
                let mut all = Vec::new();
                loop {
                    self.skip();
                    if self.eat(']') {
                        return Some(Value::List(all));
                    }
                    all.push(self.value(depth + 1)?);
                    self.skip();
                    if !self.eat(',') && !self.rest.starts_with(']') {
                        return None;
                    }
                }
            }
            '{' => {
                self.eat('{');
                let mut all = Vec::new();
                loop {
                    self.skip();
                    if self.eat('}') {
                        return Some(Value::Map(all));
                    }
                    let name = match self.rest.chars().next()? {
                        '"' | '\'' => self.text()?,
                        _ => self.word(),
                    };
                    self.skip();
                    if name.is_empty() || !self.eat(':') {
                        return None;
                    }
                    all.push((name, self.value(depth + 1)?));
                    self.skip();
                    if !self.eat(',') && !self.rest.starts_with('}') {
                        return None;
                    }
                }
            }
            '"' | '\'' => Some(Value::Text(self.text()?)),
            _ => match self.word().as_str() {
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                "null" => Some(Value::Null),
                number => number.parse().ok().filter(|v: &f64| v.is_finite()).map(Value::Number),
            },
        }
    }

    fn word(&mut self) -> String {
        let end = self.rest.find(|c: char| !(c.is_alphanumeric() || "_$-+.".contains(c))).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word.to_owned()
    }

    fn text(&mut self) -> Option<String> {
        let mut chars = self.rest.char_indices();
        let quote = chars.next()?.1;
        let mut out = String::new();
        while let Some((i, c)) = chars.next() {
            match c {
                c if c == quote => {
                    self.rest = &self.rest[i + c.len_utf8()..];
                    return Some(out);
                }
                '\\' => match chars.next()?.1 {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' | 'b' | 'f' => {}
                    'u' => {
                        let code: String = (0..4).map_while(|_| chars.next()).map(|c| c.1).collect();
                        // Half of a pair stands for no letter by itself. Nothing here asks for such letters.
                        out.push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'));
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }
}
