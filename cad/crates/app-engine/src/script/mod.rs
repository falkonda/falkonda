//! The part as a script: every step in the words of the language, and every number in it is still the number of the part.
mod flat;
mod pencil;
pub mod pick;
mod read;
mod write;

pub use read::{Fact, Said, amiss, ask, ask_in, checked, read};
pub use write::{write, write_named};

use ecad_say::Said as Told;
use app_doc::At;
use app_doc::names::Body as Name;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Bit {
    Code(String),
    /// A number of the part. `code` is how it stands in the script, `v` what it comes to.
    Num { at: At, code: String, v: f64 },
    /// A lot of text that tells a reader little, such as the points of an outline.
    Long(String),
    /// Not for the language, only for people.
    Say(String),
}

/// What a line belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Of { Head, Param(String), Step(u32) }

#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub of: Of, pub bits: Vec<Bit> }

#[derive(Clone, Debug, Default)]
pub struct Script {
    pub lines: Vec<Line>,
    /// The variables that hold the finished bodies.
    pub out: Vec<String>,
    /// The files it loads, by the names it has for them.
    pub files: BTreeMap<String, Arc<String>>,
    /// Steps that could not be said, so that the script makes something else than the part.
    pub unsaid: Vec<u32>,
    /// The variables with finished bodies, and which these are.
    pub holds: Vec<(String, Vec<Name>)>,
    /// How a line speaks of a step: by its variable, or by a name in quotes.
    pub calls: BTreeMap<u32, String>,
    /// What the numbers with a name are called in the script.
    pub names: BTreeMap<String, String>,
}

impl Line {
    pub fn text(&self) -> String { self.bits.iter().map(|b| match b { Bit::Code(t) | Bit::Long(t) | Bit::Say(t) | Bit::Num { code: t, .. } => t.as_str() }).collect() }
    /// Nothing in it is for the language.
    pub fn is_note(&self) -> bool { matches!(self.bits.first(), Some(Bit::Say(_))) }
}
impl Script {
    pub fn text(&self) -> String { self.lines.iter().map(|l| l.text() + "\n").collect() }
}

/// A mistake and what helps, in sentences without the signs that a terminal needs.
pub fn sentence(why: &str, fix: Option<&str>) -> String {
    let one = |s: &str| { let s = crate::fault::sentence(s.replace('`', "").trim()); if s.ends_with(['.', '?', '!']) { s } else { s + "." } };
    match fix { Some(f) if !f.trim().is_empty() => format!("{} {}", one(why), one(f)), _ => crate::fault::sentence(why.replace('`', "").trim()) }
}

/// The same for the window. The language has its own words for its mistakes, and they come as they are.
pub(crate) fn told(why: &str, fix: Option<&str>) -> Told {
    match fix { Some(f) if !f.trim().is_empty() => Told::known(sentence(why, None)).sentence().then(Told::known(sentence(f, None)).sentence(), " "), _ => Told::known(sentence(why, None)) }
}

/// A plain number with all its digits, but without the last bits of rounding.
pub fn num(v: f64) -> String { let r = (v * 1e9).round() / 1e9 + 0.0; format!("{}", if (r - v).abs() < 2e-9 { r } else { v }) }
/// A free curve that goes on from its first pole. Its knots and weights stand there to the last digit: they have no unit.
pub fn nurbs<P: Copy>(c: &kern_script::kernel::Nurbs<P>, say: impl Fn(P) -> String) -> String {
    let row = |l: &[f64]| l.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(",");
    let mut t = format!("nurbs({}", c.poles[1..].iter().map(|p| say(*p)).collect::<Vec<_>>().join(","));
    if c.degree != 3 { t += &format!(",degree={}", c.degree); }
    t += &format!(",knots=[{}]", row(&c.knots));
    if !c.weights.is_empty() { t += &format!(",weights=[{}]", row(&c.weights)); }
    t + ")"
}

/// Words in a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text(pub Vec<Bit>);
impl Text {
    pub fn of(s: impl Into<String>) -> Self { Self(vec![Bit::Code(s.into())]) }
    pub fn code(&mut self, s: impl AsRef<str>) -> &mut Self {
        let s = s.as_ref();
        if let Some(Bit::Code(t)) = self.0.last_mut() { t.push_str(s); } else if !s.is_empty() { self.0.push(Bit::Code(s.into())); }
        self
    }
    pub fn say(&mut self, s: impl Into<String>) -> &mut Self { self.0.push(Bit::Say(s.into())); self }
    pub fn add(&mut self, o: Text) -> &mut Self { for b in o.0 { if let Bit::Code(t) = b { self.code(t); } else { self.0.push(b); } } self }
    /// `least` is how firmly it has to hold together here; see [`app_doc::sums::code`].
    pub fn val(&mut self, v: &Val, least: u8) -> &mut Self { v.put(self, least); self }
    pub fn in_brackets(self) -> Self { let mut t = Self::of("("); t.add(self).code(")"); t }
}

/// A number that is worked out from numbers of the part, and that says how.
#[derive(Clone, Debug)]
pub struct Val { terms: Vec<(bool, Text, u8)>, c: f64, pub v: f64 }
impl Val {
    pub fn plain(v: f64) -> Self { Self { terms: vec![], c: v, v } }
    pub fn zero() -> Self { Self::plain(0.0) }
    pub fn live(at: At, code: String, holds: u8, v: f64) -> Self { Self { terms: vec![(false, Text(vec![Bit::Num { at, code, v }]), holds)], c: 0.0, v } }
    /// Any words, with what they come to.
    pub fn words(t: Text, holds: u8, v: f64) -> Self { Self { terms: vec![(false, t, holds)], c: 0.0, v } }
    pub fn none(&self) -> bool { self.v.abs() < 1e-9 }
    /// Nothing of the part is in it.
    pub fn is_plain(&self) -> bool { self.terms.is_empty() }
    pub fn neg(mut self) -> Self { for t in &mut self.terms { t.0 = !t.0; } self.c = -self.c; self.v = -self.v; self }
    pub fn plus(mut self, o: &Self) -> Self { self.terms.extend(o.terms.iter().cloned()); self.c += o.c; self.v += o.v; self }
    pub fn minus(self, o: &Self) -> Self { self.plus(&o.clone().neg()) }
    pub fn half(self) -> Self { if self.is_plain() { return Self::plain(self.v / 2.0); } let mut t = Text::default(); t.val(&self, 1).code("/2"); Self::words(t, 1, self.v / 2.0) }
    pub fn twice(self) -> Self { if self.is_plain() { return Self::plain(self.v * 2.0); } let mut t = Text::default(); t.val(&self, 1).code("*2"); Self::words(t, 1, self.v * 2.0) }
    /// What a hundredth of it is, as a plain number where it is one.
    pub fn percent(self) -> Self {
        let v = self.v / 100.0;
        if self.is_plain() || self.terms.iter().all(|t| t.1.0.iter().all(|b| matches!(b, Bit::Num { code, .. } if code.parse::<f64>().is_ok()))) { return Self::plain(v); }
        let mut t = Text::default();
        t.val(&self, 1).code("/100");
        Self::words(t, 1, v)
    }
    pub fn sign(self, up: bool) -> Self { if up { self } else { self.neg() } }

    fn put(&self, out: &mut Text, least: u8) {
        let minus = |t: &Text| matches!(t.0.first(), Some(Bit::Code(s) | Bit::Num { code: s, .. }) if s.starts_with('-'));
        let own = match &self.terms[..] { [] => if self.c < 0.0 { 2 } else { 3 }, [t] if self.c == 0.0 => if t.0 { 2.min(t.2.max(1)) } else { t.2 }, _ => 0 };
        if own < least { out.code("("); }
        // what is added comes before what is taken away
        for (i, (neg, t, holds)) in self.terms.iter().filter(|t| !t.0).chain(self.terms.iter().filter(|t| t.0)).enumerate() {
            if *neg { out.code("-"); } else if i > 0 { out.code("+"); }
            if *neg && *holds == 0 || (*neg || i > 0) && minus(t) { out.add(t.clone().in_brackets()); } else { out.add(t.clone()); }
        }
        if self.terms.is_empty() { out.code(num(self.c)); } else if self.c != 0.0 { out.code(if self.c < 0.0 { "-" } else { "+" }).code(num(self.c.abs())); }
        if own < least { out.code(")"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_doc::Key;

    fn live(code: &str, holds: u8, v: f64) -> Val { Val::live(At::Step(1, Key::new("h")), code.into(), holds, v) }
    fn said(v: &Val, least: u8) -> String { let mut t = Text::default(); t.val(v, least); Line { of: Of::Head, bits: t.0 }.text() }

    #[test]
    fn numbers_say_how_they_come_about() {
        let (h, n, k) = (live("thick", 3, 20.0), live("a+b", 0, 7.0), live("-5", 2, -5.0));
        assert_eq!(said(&Val::plain(1.0 / 3.0), 0), "0.333333333");
        assert_eq!(said(&Val::plain(19.999999999999996), 0), "20");
        assert_eq!(said(&h.clone().neg(), 0), "-thick");
        assert_eq!(said(&h.clone().minus(&n), 0), "thick-(a+b)");
        assert_eq!(said(&h.clone().plus(&n), 0), "thick+a+b");
        assert_eq!(said(&h.clone().plus(&k), 0), "thick+(-5)");
        assert_eq!(said(&k.clone().neg(), 0), "-(-5)");
        assert_eq!(said(&n.clone().half(), 0), "(a+b)/2");
        assert_eq!(said(&n.clone().neg().plus(&h), 0), "thick-(a+b)");
        assert_eq!(said(&h.clone().plus(&Val::plain(-3.0)), 1), "(thick-3)");
        assert_eq!(said(&h.clone().half().neg(), 0), "-thick/2");
        assert!((h.clone().half().minus(&n).v - 3.0).abs() < 1e-12);
    }
}
