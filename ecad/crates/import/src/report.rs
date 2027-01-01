use ecad_say::{Said, say, word};
use std::fmt;

/// How much a note matters.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Level {
    /// Good to know. Nothing needs to be done.
    Info,
    /// It came over in another form than it had.
    Changed,
    /// It is missing here, or may be wrong.
    Lost,
}

/// What the user has to know about one kind of thing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    pub level: Level,
    pub text: Said,
    /// What it is about, such as references of parts.
    pub items: Vec<Said>,
}

impl Note {
    /// The note with what it is about, in one line. Long lists are cut short.
    pub fn said(&self) -> Said {
        const SHOWN: usize = 12;
        let mut items: Vec<&Said> = Vec::new();
        for i in &self.items {
            if !items.contains(&i) && items.len() <= SHOWN {
                items.push(i);
            }
        }
        let more = items.len() > SHOWN;
        items.truncate(SHOWN);
        let list = Said::join(items.iter().map(|i| (*i).clone()), ", ");
        match (items.is_empty(), more) {
            (true, _) => self.text.clone(),
            (_, false) => say!("{}: {}", self.text, list),
            _ => {
                let n = self.items.len();
                say!("{}: {} and more ({} in all)", self.text, list, n.to_string())
            }
        }
    }
}

/// What a note is about: a name, or a text in every language.
pub struct Item(Said);

impl From<Said> for Item {
    fn from(said: Said) -> Item {
        Item(said)
    }
}

impl From<String> for Item {
    fn from(name: String) -> Item {
        Item(Said::name(name))
    }
}

impl From<&String> for Item {
    fn from(name: &String) -> Item {
        Item(Said::name(name.clone()))
    }
}

impl From<std::borrow::Cow<'_, str>> for Item {
    fn from(name: std::borrow::Cow<str>) -> Item {
        Item(Said::name(name.into_owned()))
    }
}

impl From<&str> for Item {
    fn from(name: &str) -> Item {
        Item(Said::name(name.to_owned()))
    }
}

/// What did not come over as it was.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Report {
    pub notes: Vec<Note>,
}

impl Report {
    pub fn add(&mut self, level: Level, text: impl Into<Said>) {
        self.item(level, text, "");
    }

    /// Notes with the same text become one that lists all its items. A text that is no [`Said`] stands in a `word!`.
    pub fn item(&mut self, level: Level, text: impl Into<Said>, item: impl Into<Item>) {
        let (text, Item(item)): (Said, Item) = (text.into(), item.into());
        let text = if text.is_plain() { Said::known(text.english().to_owned()) } else { text };
        let at = self.notes.iter().position(|n| n.level == level && n.text == text);
        let at = at.unwrap_or_else(|| {
            self.notes.push(Note { level, text, items: Vec::new() });
            self.notes.len() - 1
        });
        if !item.is_empty() {
            self.notes[at].items.push(item);
        }
    }

    pub fn has_losses(&self) -> bool {
        self.notes.iter().any(|n| n.level == Level::Lost)
    }

    /// What people read above the notes of a level, from the most important on.
    pub const TITLES: [(Level, &str); 3] =
        [(Level::Lost, word!("Missing")), (Level::Changed, word!("Changed")), (Level::Info, word!("Good to know"))];

    pub fn append(&mut self, other: Report) {
        for n in other.notes {
            if n.items.is_empty() {
                self.add(n.level, n.text);
            } else {
                n.items.into_iter().for_each(|i| self.item(n.level, n.text.clone(), i));
            }
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (level, title) in Report::TITLES {
            let mut notes = self.notes.iter().filter(|n| n.level == level).peekable();
            if notes.peek().is_some() {
                writeln!(f, "{title}:")?;
            }
            for n in notes {
                writeln!(f, "  {}", n.said().english())?;
            }
        }
        Ok(())
    }
}

impl Note {
    /// What it is about in one English line, with `between` in the gaps.
    pub fn about(&self, between: &str) -> String {
        self.items.iter().map(Said::english).collect::<Vec<_>>().join(between)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_notes_are_joined() {
        let mut r = Report::default();
        r.item(Level::Changed, "Square holes became round", "J1");
        r.item(Level::Changed, "Square holes became round", "J2");
        r.add(Level::Lost, "Splines");
        assert_eq!(r.notes.len(), 2);
        assert_eq!(
            r.to_string(),
            "Missing:\n  Splines\nChanged:\n  Square holes became round: J1, J2\n"
        );
    }
}
