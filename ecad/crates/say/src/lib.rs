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
            Value::Said(s) => s,
        }
    }

    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        match self {
            Value::Name(t) => Cow::Borrowed(t),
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

    /// A number with its unit, as `0.25 mm`. It gets the decimal sign of the language.
    pub fn measure(text: impl Into<Cow<'static, str>>) -> Said {
        Said { english: text.into(), made: Made::Measure }
    }

    /// All after another with `between` in the gaps. Empty ones are left out.
    pub fn join(all: impl IntoIterator<Item = Said>, between: &str) -> Said {
        let mut all: Vec<Said> = all.into_iter().filter(|s| !s.is_empty()).collect();
        if all.len() < 2 {
            return all.pop().unwrap_or_default();
        }
        let english = all.iter().map(|s| &**s).collect::<Vec<_>>().join(between);
        Said { english: Cow::Owned(english), made: Made::Joined(Arc::new((all, between.to_owned()))) }
    }

    /// What was said, then this.
    pub fn then(self, next: Said, between: &str) -> Said {
        Said::join([self, next], between)
    }

    pub fn english(&self) -> &str {
        &self.english
    }

    /// The text in this language, or in English if it lacks it.
    pub fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str> {
        match &self.made {
            Made::Name | Made::Plain => Cow::Borrowed(&self.english),
            Made::Measure => language.number(&self.english),
            Made::Words(key, sense) => language.words(key, sense, &self.english),
            Made::With(with) => match language.with(with.key, with.sense, &with.values) {
                Some(text) => Cow::Owned(text),
                None => Cow::Borrowed(&self.english),
            },
            Made::Joined(all) => {
                if language.is_english() {
                    return Cow::Borrowed(&self.english);
                }
                Cow::Owned(all.0.iter().map(|s| s.shown(language)).collect::<Vec<_>>().join(&all.1))
            }
        }
    }

    /// Whether a part of it is a text of which nobody said what it is.
    pub fn is_plain(&self) -> bool {
        match &self.made {
            Made::Plain => true,
            Made::Joined(all) => all.0.iter().any(Said::is_plain),
            _ => false,
        }
    }
}

/// The number that decides which form is taken: the first that counts something.
fn count(values: &[(&'static str, Value)]) -> Option<i64> {
    values.iter().find_map(|v| match &v.1 {
        Value::Count(n, _) => Some(*n),
        _ => None,
    })
}

impl std::ops::Deref for Said {
    type Target = str;
    fn deref(&self) -> &str {
        &self.english
    }
}

impl AsRef<str> for Said {
    fn as_ref(&self) -> &str {
        self
    }
}

impl std::borrow::Borrow<str> for Said {
    fn borrow(&self) -> &str {
        self
    }
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl fmt::Debug for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl PartialEq for Said {
    fn eq(&self, other: &Said) -> bool {
        **self == **other
    }
}

impl Eq for Said {}

impl PartialEq<str> for Said {
    fn eq(&self, other: &str) -> bool {
        **self == *other
    }
}

impl PartialEq<&str> for Said {
    fn eq(&self, other: &&str) -> bool {
        **self == **other
    }
}

impl PartialEq<String> for Said {
    fn eq(&self, other: &String) -> bool {
        **self == **other
    }
}

impl std::hash::Hash for Said {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl PartialOrd for Said {
    fn partial_cmp(&self, other: &Said) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Said {
    fn cmp(&self, other: &Said) -> std::cmp::Ordering {
        (**self).cmp(&**other)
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

impl From<&Said> for Said {
    fn from(said: &Said) -> Said {
        said.clone()
    }
}

/// A text that stays as it is, without keeping it: `Name(&net.name)`.
#[derive(Clone, Copy, Debug)]
pub struct Name<'a>(pub &'a str);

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

/// What the functions that draw take.
pub trait Say {
    fn english(&self) -> &str;

    fn shown<'a>(&'a self, language: &'a Language) -> Cow<'a, str>;

    /// Whether nobody said what this text is, so that it is English in every language.
    fn is_plain(&self) -> bool;
}

impl Say for Said {
    fn english(&self) -> &str {
        self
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
    fn shown<'a>(&'a self, _: &'a Language) -> Cow<'a, str> {
        Cow::Borrowed(self)
    }
    fn is_plain(&self) -> bool {
        true
    }
}

impl Say for String {
    fn english(&self) -> &str {
        self
    }
    fn shown<'a>(&'a self, _: &'a Language) -> Cow<'a, str> {
        Cow::Borrowed(self)
    }
    fn is_plain(&self) -> bool {
        true
    }
}

impl Say for Cow<'_, str> {
    fn english(&self) -> &str {
        self
    }
    fn shown<'a>(&'a self, _: &'a Language) -> Cow<'a, str> {
        Cow::Borrowed(self)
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
    use super::{Measure, Said, Value};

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

    impl<T: Known + ?Sized> First for &Worth<'_, T> {
        fn worth(&self, english: String) -> Value {
            self.0.value(english)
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
                use $crate::worth::{First as _, Second as _};
                ($name, (&&$crate::worth::Worth(value)).worth(::std::format!($form, value)))
            }
        }
    };
}
