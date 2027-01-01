//! What a person tells us about the program. It becomes a form on GitHub that is filled in already,
//! and nothing is sent before the person presses the button there. What goes along is shown first,
//! word for word, and holds no design, no name of a file and no name of the person.

mod clean;
mod trace;

pub use clean::{clean, without};
pub use trace::shorter;

const NEW: &str = "https://github.com/falkonda/falkonda/issues/new";

/// What an address may be long. Windows cuts off or refuses more than about 2,000 letters, and
/// GitHub refuses more than about 8,000.
const LONGEST: usize = if cfg!(windows) { 1_900 } else { 6_000 };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Problem,
    Idea,
    Question,
}

/// All that goes into the form.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Letter {
    pub kind: Kind,
    /// In the words of the person.
    pub says: String,
    /// Name and version of the program.
    pub version: String,
    pub system: String,
    /// What the program wrote down when it went wrong.
    pub report: Option<String>,
}

impl Letter {
    /// The address of the form with everything filled in.
    pub fn link(&self) -> String {
        self.link_of(LONGEST)
    }

    fn link_of(&self, longest: usize) -> String {
        let (form, field) = match self.kind {
            Kind::Problem => ("1-problem.yml", "what"),
            Kind::Idea => ("2-idea.yml", "goal"),
            Kind::Question => ("3-question.yml", "question"),
        };
        let mut link = format!("{NEW}?template={form}");
        // One's own words come first: if they are very long, the rest has to give way.
        let mut add = |name: &str, value: &str, most: usize| {
            let room = most.saturating_sub(link.len() + name.len() + 2);
            let value = fitting(value.trim(), room);
            if !value.is_empty() {
                link.push_str(&format!("&{name}={value}"));
            }
        };
        add("title", &self.title(), longest);
        add(field, &self.says, longest);
        if self.kind == Kind::Problem {
            add("version", &self.version, longest);
            add("system", &self.system, longest);
            add("log", self.report.as_deref().unwrap_or_default(), longest);
        }
        link
    }

    /// What goes along with the words of the person, exactly as it stands in the form.
    pub fn along(&self) -> Vec<(&'static str, String)> {
        let link = self.link();
        let names = [("version", "Version"), ("system", "Computer"), ("log", "Report")];
        let value = |name: &str| {
            let part = link.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('='))?;
            Some(unpercent(part))
        };
        names.into_iter().filter_map(|(name, shown)| Some((shown, value(name)?))).collect()
    }

    /// For a fault the place in our code, so that the same one is found again on GitHub.
    fn title(&self) -> String {
        let place = self.report.as_deref().and_then(place);
        let says = self.says.trim();
        match place {
            _ if !says.is_empty() => short(says),
            Some(place) => format!("Fault at {place}"),
            None if self.report.is_some() => "Falkonda had to close".to_owned(),
            None => String::new(),
        }
    }
}

/// The first sentence or line, and not much of it.
fn short(says: &str) -> String {
    let line = says.lines().next().unwrap_or_default();
    let line = line.split_inclusive(". ").next().unwrap_or(line).trim();
    if line.chars().count() <= 90 {
        return line.to_owned();
    }
    let cut: String = line.chars().take(88).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(cut, _)| cut);
    format!("{cut}…")
}

/// Where in the source it happened, such as `app/src/window.rs:120`.
fn place(report: &str) -> Option<String> {
    let word = report.split_whitespace().find(|w| w.contains(".rs:"))?;
    let (file, rest) = word.split_once(".rs:")?;
    let line: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let file = file.rsplit_once("crates/").map_or(file, |(_, file)| file);
    Some(format!("{file}.rs:{line}"))
}

/// The text for an address, as many whole lines of it as there is room for.
fn fitting(text: &str, room: usize) -> String {
    let all = percent(text);
    if all.len() <= room {
        return all;
    }
    let mut out = String::new();
    for line in text.lines() {
        let next = percent(line);
        if out.len() + next.len() + 3 > room {
            if out.is_empty() {
                // One line only: as many whole letters of it as go in.
                for c in line.chars() {
                    let c = percent(c.encode_utf8(&mut [0; 4]));
                    if out.len() + c.len() > room {
                        break;
                    }
                    out.push_str(&c);
                }
            }
            break;
        }
        if !out.is_empty() {
            out.push_str("%0A");
        }
        out.push_str(&next);
    }
    out
}

fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn unpercent(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&b, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| b == b'%').and_then(hex);
        bytes.push(code.unwrap_or(b));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hex(code: &[u8]) -> Option<u8> {
    u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter() -> Letter {
        Letter {
            says: "The board stays empty. I opened it twice & nothing came".to_owned(),
            version: "Falkonda 0.9.0".to_owned(),
            system: "Linux".to_owned(),
            report: Some("panicked at crates/app/src/window.rs:12:4:\nthe list is empty".to_owned()),
            ..Letter::default()
        }
    }

    #[test]
    fn a_problem_is_filled_in() {
        let link = letter().link();
        let fields = "?template=1-problem.yml&title=The%20board%20stays%20empty.&what=The%20board";
        assert!(link.starts_with(&format!("{NEW}{fields}")), "{link}");
        assert!(link.contains("twice%20%26%20nothing"), "{link}");
        assert!(link.contains("&version=Falkonda%200.9.0&system=Linux&log=panicked%20at"), "{link}");
    }

    #[test]
    fn ideas_and_questions_take_nothing_along() {
        for (kind, field) in [(Kind::Idea, "&goal="), (Kind::Question, "&question=")] {
            let letter = Letter { kind, ..letter() };
            let link = letter.link();
            assert!(link.contains(field) && !link.contains("version"), "{link}");
            assert!(letter.along().is_empty());
        }
    }

    #[test]
    fn what_is_shown_is_what_goes() {
        let mut letter = letter();
        let lines: Vec<String> = (0..900).map(|i| format!("{i}: ecad_drc::größe")).collect();
        letter.report = Some(lines.join("\n"));
        assert!(letter.link().len() <= LONGEST);
        let along = letter.along();
        let (name, shown) = along.last().unwrap();
        assert_eq!(*name, "Report");
        assert!(shown.lines().count() > 20 && shown.lines().count() < 900);
        // Whole lines only.
        assert!(shown.lines().zip(&lines).all(|(a, b)| a == b));
        assert!(letter.link().ends_with(&percent(shown)));
    }

    #[test]
    fn a_very_long_story_still_opens() {
        let mut letter = letter();
        letter.says = "ü".repeat(20_000);
        for longest in [1_900, 6_000] {
            let link = letter.link_of(longest);
            assert!(link.len() <= longest && link.contains("&what=%C3%BC"));
        }
    }

    #[test]
    fn a_fault_without_words_is_called_by_its_place() {
        let mut letter = Letter { says: String::new(), ..letter() };
        assert_eq!(letter.title(), "Fault at app/src/window.rs:12");
        letter.report = Some("ended by the system (signal 11)".to_owned());
        assert_eq!(letter.title(), "Falkonda had to close");
        letter.report = None;
        assert_eq!(letter.title(), "");
    }

    #[test]
    fn long_first_sentences_are_cut_between_words() {
        let title = short(&"word ".repeat(40));
        assert!(title.chars().count() <= 90 && title.ends_with("word…"), "{title}");
    }
}
