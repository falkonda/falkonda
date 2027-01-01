//! What the window says, in every language.
//!
//! English stands in the code and is the key: `say!("Track {net} is {gap:.2} mm too close")`. That gives no text but a
//! [`Said`], which knows its pattern and its values and becomes a text only when it is drawn. So another language shows at once,
//! also in what was said before, and what goes into files, scripts and the terminal stays English.
//!
//! - Names of nets, parts and files are values, or a [`Name`], and stay as they are.
//! - Numbers get the decimal sign of the language. A size that is a text already is a [`Measure`].
//! - `say!("{n} part|{n} parts")` has a form for one and one for several. A language has as many as it needs.
//! - `say!("Route", as "job")` tells two meanings of a word apart.
//!
//! The languages are text files, see [`Language::read`]. The program `words` (feature `tool`) finds what is missing in them.

mod language;
#[allow(dead_code)]
#[path = "../../say-macro/src/pattern.rs"]
mod pattern;
#[cfg(feature = "tool")]
pub mod source;
#[cfg(feature = "tool")]
pub mod table;

pub use ecad_say_macro::say;
pub use language::{By, Entry, Fault, Language, Plural};

use pattern::Piece;
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

/// Something the window says. As a `str` it is English.
#[derive(Clone, Default)]
pub struct Said {
    english: Cow<'static, str>,
    made: Made,
}

#[derive(Clone, Default)]
enum Made {
    /// Of words alone: the key and which of its meanings.
    Words(&'static str, &'static str),
    With(Arc<With>),
    /// Several after another, with something between them.
    Joined(Arc<(Vec<Said>, String)>),
    /// Another text inside of a sentence.
    Inside(Arc<Said>),
    /// Another text with a capital in front.
    Large(Arc<Said>),
    /// Another text as a sentence of its own.
    Sentence(Arc<Said>),
    /// A text that some `word!` holds, see [`Said::known`].
    Known,
    /// The same in every language.
    Name,
    Measure,
    /// A text of which nobody said what it is.
    #[default]
    Plain,
}

struct With {
    key: &'static str,
    sense: &'static str,
    values: Vec<(&'static str, Value)>,
}

/// What stands in a text at a `{name}`.
#[derive(Clone, Debug)]
pub enum Value {
    Name(String),
    Number(String),
    Count(i64, String),
    Said(Said),
}

impl Value {
    fn english(&self) -> &str {
        match self {
            Value::Name(t) | Value::Number(t) | Value::Count(_, t) => t,
            Value::Said(s) => s.english(),
        }
    }

    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        match self {
            Value::Name(t) => language.bare(t),
            Value::Number(t) | Value::Count(_, t) => language.number(t),
            Value::Said(s) => s.shown(language),
        }
    }
}

impl Said {
    /// Use [`say!`].
    #[doc(hidden)]
    pub const fn words(key: &'static str, sense: &'static str, english: &'static str) -> Said {
        Said { english: Cow::Borrowed(english), made: Made::Words(key, sense) }
    }

    /// Use [`say!`].
    #[doc(hidden)]
    pub fn with(key: &'static str, sense: &'static str, values: Vec<(&'static str, Value)>) -> Said {
        let forms = pattern::forms(key);
        let form = if count(&values) == Some(1) { &forms[0] } else { &forms[forms.len() - 1] };
        let mut english = String::with_capacity(form.len() + 16);
        for piece in pattern::pieces(form).unwrap_or_default() {
            match piece {
                Piece::Words(w) => english.push_str(&w),
                Piece::Value(name, _) => english.push_str(values.iter().find(|v| v.0 == name).map_or("", |v| v.1.english())),
            }
        }
        Said { english: Cow::Owned(english), made: Made::With(Arc::new(With { key, sense, values })) }
    }

    /// Something that is the same in every language, as the name of a net.
    pub fn name(text: impl Into<Cow<'static, str>>) -> Said {
        Said { english: text.into(), made: Made::Name }
    }

    /// The same as [`Said::name`] for a constant.
    pub const fn same(text: &'static str) -> Said {
        Said { english: Cow::Borrowed(text), made: Made::Name }
    }

    /// A number with its unit, as `0.25 mm`. It gets the decimal sign of the language.
    pub fn measure(text: impl Into<Cow<'static, str>>) -> Said {
        Said { english: text.into(), made: Made::Measure }
    }

    /// A text that came along as a `str`, as the name of a step that can be undone. The code that made it writes it in [`word!`].
    pub fn known(text: impl Into<Cow<'static, str>>) -> Said {
        Said { english: text.into(), made: Made::Known }
    }

    /// What an error says: the text it carries as [`Told`], or its own, which some `word!` holds.
    pub fn of(error: &(dyn std::error::Error + 'static)) -> Said {
        let inside = error.downcast_ref::<std::io::Error>().and_then(|e| e.get_ref());
        let told = match inside {
            Some(e) => e.downcast_ref::<Told>(),
            None => error.downcast_ref::<Told>(),
        };
        told.map_or_else(|| Said::known(error.to_string()), |t| t.0.clone())
    }

    /// All after another with `between` in the gaps. Empty ones are left out.
    pub fn join(all: impl IntoIterator<Item = Said>, between: &str) -> Said {
        let mut all: Vec<Said> = all.into_iter().filter(|s| !s.is_empty()).collect();
        if all.len() < 2 {
            return all.pop().unwrap_or_default();
        }
        let english = all.iter().map(Said::english).collect::<Vec<_>>().join(between);
        Said { english: Cow::Owned(english), made: Made::Joined(Arc::new((all, between.to_owned()))) }
    }

    /// Names of nets, parts or files after another.
    pub fn names<T: AsRef<str>>(all: impl IntoIterator<Item = T>, between: &str) -> Said {
        Said::join(all.into_iter().map(|n| Said::name(n.as_ref().to_owned())), between)
    }

    /// What was said, then this.
    pub fn then(self, next: Said, between: &str) -> Said {
        Said::join([self, next], between)
    }

    /// The same inside of a sentence: small letters in English, except for LED. Other languages have their own rule for that.
    pub fn inside(self) -> Said {
        let is_short = self.english.len() < 5 && self.english.chars().all(char::is_uppercase);
        let english = if is_short { self.english.clone() } else { self.english.to_lowercase().into() };
        Said { english, made: Made::Inside(Arc::new(self)) }
    }

    /// The same with a capital in front, in every language.
    pub fn large(self) -> Said {
        Said { english: large(&self.english).into(), made: Made::Large(Arc::new(self)) }
    }

    /// The same as a sentence: with a capital in front and a full stop behind, in every language.
    pub fn sentence(self) -> Said {
        Said { english: sentence(&self.english).into(), made: Made::Sentence(Arc::new(self)) }
    }

    /// For files, scripts and the terminal, and to compare it.
    pub fn english(&self) -> &str {
        &self.english
    }

    /// Whether the English text begins so. For tests and for texts that begin with a name.
    pub fn starts_with(&self, words: &str) -> bool {
        self.english.starts_with(words)
    }

    pub fn ends_with(&self, words: &str) -> bool {
        self.english.ends_with(words)
    }

    pub fn contains(&self, words: &str) -> bool {
        self.english.contains(words)
    }

    pub fn is_empty(&self) -> bool {
        self.english.is_empty()
    }

    /// The text in this language, or in English if it lacks it.
    pub fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        match &self.made {
            Made::Plain => language.bare(&self.english),
            Made::Name => Cow::Borrowed(&self.english),
            Made::Known => language.words(&pattern::plain_key(&self.english), "", &self.english),
            Made::Measure => language.number(&self.english),
            Made::Words(key, sense) => language.words(key, sense, &self.english),
            Made::With(with) => match language.with(with.key, with.sense, &with.values) {
                Some(text) => Cow::Owned(text),
                None => Cow::Borrowed(&self.english),
            },
            Made::Inside(_) if language.is_english() => Cow::Borrowed(&self.english),
            Made::Inside(said) => said.shown(language),
            Made::Large(said) => Cow::Owned(large(&said.shown(language))),
            Made::Sentence(said) => Cow::Owned(sentence(&said.shown(language))),
            Made::Joined(all) => {
                if language.is_english() {
                    return Cow::Borrowed(&self.english);
                }
                let mut whole = String::new();
                for said in &all.0 {
                    let next = said.shown(language);
                    if !whole.is_empty() {
                        whole += &language.between(&all.1, &whole, &next);
                    }
                    whole += &next;
                }
                Cow::Owned(whole)
            }
        }
    }

    /// Texts in it that only a look into the source tells whether a language can have them: those of [`Said::known`], and names
    /// that look like a word.
    pub fn doubts(&self) -> Vec<&str> {
        match &self.made {
            Made::Known => vec![self.english()],
            Made::Inside(said) | Made::Large(said) => said.doubts(),
            Made::Sentence(said) => said.doubts(),
            Made::Joined(all) => all.0.iter().flat_map(Said::doubts).collect(),
            Made::With(with) => with.values.iter().flat_map(|v| match &v.1 {
                Value::Said(s) => s.doubts(),
                Value::Name(n) if n.trim().split(' ').all(|w| w.len() > 2 && w.chars().all(|c| c.is_ascii_lowercase())) => vec![n.as_str()],
                _ => Vec::new(),
            }).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether a part of it is a text of which nobody said what it is.
    pub fn is_plain(&self) -> bool {
        match &self.made {
            Made::Plain => true,
            Made::Inside(said) | Made::Large(said) => said.is_plain(),
            Made::Sentence(said) => said.is_plain(),
            Made::Joined(all) => all.0.iter().any(Said::is_plain),
            _ => false,
        }
    }
}

fn large(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

fn sentence(text: &str) -> String {
    let mut out = large(text.trim_end());
    match out.chars().last() {
        None | Some('.' | '!' | '?' | ':' | '\u{2026}' | '\u{3002}' | '\u{0964}' | '\u{ff01}' | '\u{ff1a}' | '\u{ff1f}') => {}
        // A sentence in Chinese or Japanese may end with a name.
        Some(_) if out.contains(language::is_wide) => out.push('\u{3002}'),
        Some('\u{0900}'..='\u{097f}') => out.push('\u{0964}'),
        Some(_) => out.push('.'),
    }
    out
}

/// The number that decides which form is taken: the first that counts something.
fn count(values: &[(&'static str, Value)]) -> Option<i64> {
    values.iter().find_map(|v| match &v.1 {
        Value::Count(n, _) => Some(*n),
        _ => None,
    })
}

// There is no `Deref` and no `Display`: a text that lands in a `&str` or in `format!` would be English for ever without anybody
// noticing. Who wants the English one says so.
impl fmt::Debug for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self.english(), f)
    }
}

/// Goes on right after it. A sentence of its own is better, as other languages have another order.
impl std::ops::AddAssign for Said {
    fn add_assign(&mut self, next: Said) {
        *self = Said::join([std::mem::take(self), next], "");
    }
}

impl std::ops::Add for Said {
    type Output = Said;
    fn add(self, next: Said) -> Said {
        Said::join([self, next], "")
    }
}

impl PartialEq for Said {
    fn eq(&self, other: &Said) -> bool {
        self.english == other.english
    }
}

impl Eq for Said {}

impl PartialEq<str> for Said {
    fn eq(&self, other: &str) -> bool {
        self.english == *other
    }
}

impl PartialEq<&str> for Said {
    fn eq(&self, other: &&str) -> bool {
        self.english == **other
    }
}

impl PartialEq<String> for Said {
    fn eq(&self, other: &String) -> bool {
        self.english == *other
    }
}

impl PartialEq<Said> for &str {
    fn eq(&self, other: &Said) -> bool {
        *self == other.english
    }
}

impl PartialEq<Said> for String {
    fn eq(&self, other: &Said) -> bool {
        *self == other.english
    }
}

impl std::hash::Hash for Said {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.english.hash(state);
    }
}

impl PartialOrd for Said {
    fn partial_cmp(&self, other: &Said) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Said {
    fn cmp(&self, other: &Said) -> std::cmp::Ordering {
        self.english.cmp(&other.english)
    }
}

/// English, for files, scripts and the terminal.
impl From<Said> for String {
    fn from(said: Said) -> String {
        said.english.into_owned()
    }
}

impl From<String> for Said {
    fn from(text: String) -> Said {
        Said { english: Cow::Owned(text), made: Made::Plain }
    }
}

impl From<&'static str> for Said {
    fn from(text: &'static str) -> Said {
        Said { english: Cow::Borrowed(text), made: Made::Plain }
    }
}

/// A text that came along, such as a mistake of another part of the program.
impl From<&String> for Said {
    fn from(text: &String) -> Said {
        text.clone().into()
    }
}

impl From<&Said> for Said {
    fn from(said: &Said) -> Said {
        said.clone()
    }
}

/// A text as an error, to go through a [`std::io::Error`]. [`Said::of`] gives it back.
#[derive(Clone, Debug)]
pub struct Told(pub Said);

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.english())
    }
}

impl std::error::Error for Told {}

impl From<Said> for Box<dyn std::error::Error> {
    fn from(said: Said) -> Self {
        Box::new(Told(said))
    }
}

impl From<Said> for Box<dyn std::error::Error + Send + Sync> {
    fn from(said: Said) -> Self {
        Box::new(Told(said))
    }
}

/// A text that stays as it is, without keeping it: `Name(&net.name)`.
#[derive(Clone, Copy, Debug)]
pub struct Name<'a>(pub &'a str);

/// A text that the code made with [`word!`], or that stands in a table the tool knows, without keeping it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word<'a>(pub &'a str);

/// A number with its unit, without keeping it.
#[derive(Clone, Copy, Debug)]
pub struct Measure<'a>(pub &'a str);

impl fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Display for Measure<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Display for Word<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What the functions that draw take.
pub trait Say {
    fn english(&self) -> &str;

    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str>;

    /// Whether nobody said what this text is, so that it is English in every language.
    fn is_plain(&self) -> bool;
}

impl Say for Said {
    fn english(&self) -> &str {
        Said::english(self)
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        Said::shown(self, language)
    }
    fn is_plain(&self) -> bool {
        Said::is_plain(self)
    }
}

impl Say for Name<'_> {
    fn english(&self) -> &str {
        self.0
    }
    fn shown<'a>(&'a self, _: &'a Language) -> Cow<'a, str> {
        Cow::Borrowed(self.0)
    }
    fn is_plain(&self) -> bool {
        false
    }
}

impl Say for Word<'_> {
    fn english(&self) -> &str {
        self.0
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        language.words(&pattern::plain_key(self.0), "", self.0)
    }
    fn is_plain(&self) -> bool {
        false
    }
}

impl Say for Measure<'_> {
    fn english(&self) -> &str {
        self.0
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        language.number(self.0)
    }
    fn is_plain(&self) -> bool {
        false
    }
}

impl Say for str {
    fn english(&self) -> &str {
        self
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        language.bare(self)
    }
    fn is_plain(&self) -> bool {
        true
    }
}

impl Say for String {
    fn english(&self) -> &str {
        self
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        self.as_str().shown(language)
    }
    fn is_plain(&self) -> bool {
        true
    }
}

impl Say for Cow<'_, str> {
    fn english(&self) -> &str {
        self
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        (**self).shown(language)
    }
    fn is_plain(&self) -> bool {
        true
    }
}

impl<T: Say + ?Sized> Say for &T {
    fn english(&self) -> &str {
        (**self).english()
    }
    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        (**self).shown(language)
    }
    fn is_plain(&self) -> bool {
        (**self).is_plain()
    }
}

/// Words that go on their way as a `&'static str` and are shown by [`Said::known`].
#[macro_export]
macro_rules! word {
    ($text:literal) => {
        $text
    };
}

/// Marks a text that only the program reads: words of KiCad that are looked for in a report, and names of fields.
pub const fn code(text: &str) -> &str {
    text
}

/// `format!` for what only the program reads: lines of a file, code of a script, ids. The tool that looks for forgotten words lets it be.
#[macro_export]
macro_rules! plain {
    ($($text:tt)*) => { ::std::format!($($text)*) };
}

/// Reads a number that somebody typed, with a point or a comma.
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.parse() {
        Ok(n) => Some(n),
        Err(_) if text.matches(',').count() == 1 && !text.contains('.') => text.replace(',', ".").parse().ok(),
        Err(_) => None,
    }
}

/// Which [`Value`] something is, for the macro.
#[doc(hidden)]
pub mod worth {
    use super::{Measure, Said, Value, Word};

    pub struct Worth<'a, T: ?Sized>(pub &'a T);

    /// Things that differ between languages.
    pub trait Known {
        fn value(&self, english: String) -> Value;
    }

    macro_rules! counts {
        ($($t:ty)*) => { $(impl Known for $t {
            fn value(&self, english: String) -> Value {
                Value::Count(i64::try_from(*self).unwrap_or(i64::MAX), english)
            }
        })* };
    }
    counts!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);

    impl Known for f64 {
        fn value(&self, english: String) -> Value {
            Value::Number(english)
        }
    }

    impl Known for f32 {
        fn value(&self, english: String) -> Value {
            Value::Number(english)
        }
    }

    impl Known for Said {
        fn value(&self, _: String) -> Value {
            Value::Said(self.clone())
        }
    }

    impl Known for Word<'_> {
        fn value(&self, english: String) -> Value {
            Value::Said(Said::known(english))
        }
    }

    impl Known for Measure<'_> {
        fn value(&self, english: String) -> Value {
            Value::Number(english)
        }
    }

    impl<T: Known + ?Sized> Known for &T {
        fn value(&self, english: String) -> Value {
            (**self).value(english)
        }
    }

    pub trait First {
        fn worth(&self, english: String) -> Value;
    }

    impl<T: Known + ?Sized> First for &&Worth<'_, T> {
        fn worth(&self, english: String) -> Value {
            self.0.value(english)
        }
    }

    /// What an error says is shown in another language if all of it is one text that some `word!` holds.
    pub trait Fault {
        fn worth(&self, english: String) -> Value;
    }

    impl<T: std::error::Error + ?Sized> Fault for &Worth<'_, T> {
        fn worth(&self, english: String) -> Value {
            Value::Said(Said::known(english))
        }
    }

    impl Known for std::io::Error {
        fn value(&self, _: String) -> Value {
            Value::Said(Said::of(self))
        }
    }

    /// What `format!` can write, as a `Said` is none.
    pub trait Written {
        type As: ?Sized;
        fn written(&self) -> &Self::As;
    }

    impl<T: Holds + ?Sized> Written for &Worth<'_, T> {
        type As = str;
        fn written(&self) -> &str {
            self.0.held().english()
        }
    }

    pub trait Holds {
        fn held(&self) -> &Said;
    }

    impl Holds for Said {
        fn held(&self) -> &Said {
            self
        }
    }

    impl<T: Holds + ?Sized> Holds for &T {
        fn held(&self) -> &Said {
            (**self).held()
        }
    }

    pub trait WrittenItself<'a, T: ?Sized> {
        fn written(&self) -> &'a T;
    }

    impl<'a, T: ?Sized> WrittenItself<'a, T> for Worth<'a, T> {
        fn written(&self) -> &'a T {
            self.0
        }
    }

    /// All others are names.
    pub trait Second {
        fn worth(&self, english: String) -> Value;
    }

    impl<T: ?Sized> Second for Worth<'_, T> {
        fn worth(&self, english: String) -> Value {
            Value::Name(english)
        }
    }
}

#[doc(hidden)]
#[macro_export]
macro_rules! value {
    ($name:literal, $form:literal, $value:expr) => {
        match &$value {
            value => {
                #[allow(unused_imports)]
                use $crate::worth::{Fault as _, First as _, Second as _, Written as _, WrittenItself as _};
                let worth = $crate::worth::Worth(value);
                ($name, (&&&worth).worth(::std::format!($form, (&&worth).written())))
            }
        }
    };
}
