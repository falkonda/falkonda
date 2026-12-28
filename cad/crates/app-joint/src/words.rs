//! What is said in words: refusals, names of parts and joints, numbers and lists.

use crate::assembly::Assembly;
use crate::model::{CompId, Joint, JointId, Kind, LinkId, Unit};
use std::fmt;

/// By how much joints miss each other in the best compromise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Miss {
    /// How far the two connectors stay apart where the joint does not allow it.
    pub mm: f64,
    /// How far they stay turned against each other.
    pub degrees: f64,
}

/// Why something was not done. The assembly is as it was before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refusal {
    /// What is wrong, in one or two sentences for the user.
    pub why: String,
    /// The joints that are in the way.
    pub joints: Vec<JointId>,
    /// The links between numbers that are in the way.
    pub links: Vec<LinkId>,
    /// By how much they miss.
    pub miss: Option<Miss>,
    /// How far a number got when it was asked to go further than it can.
    pub reach: Option<f64>,
}

impl fmt::Display for Refusal { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.why) } }
impl std::error::Error for Refusal {}

/// A refusal that is only a sentence.
pub(crate) fn say(why: impl Into<String>) -> Refusal { Refusal { why: why.into(), ..Refusal::default() } }

/// A number the way people write it, with no more than two decimals.
pub(crate) fn num(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    if v == 0.0 { "0".into() } else { v.to_string() }
}
/// A distance that is never told as nothing: small ones keep one digit that says something.
pub(crate) fn small(v: f64) -> String {
    let v = v.abs();
    if v >= 0.01 || v == 0.0 { return num(v); }
    if v < 1e-6 { return "less than 0.000001".into(); }
    let digits = (-v.log10()).ceil() as usize;
    format!("{v:.digits$}")
}
/// With its unit: `40 mm`, `30°`.
pub(crate) fn with_unit(v: f64, unit: Unit) -> String { match unit { Unit::Mm => format!("{} mm", num(v)), Unit::Degrees => format!("{}°", num(v)) } }

/// The first letter as a capital.
pub(crate) fn cap(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
}

/// `one, two and three`
pub(crate) fn and(list: &[String]) -> String {
    match list { [] => String::new(), [one] => one.clone(), [most @ .., last] => format!("{} and {last}", most.join(", ")) }
}
/// The same, but long lists are cut: `one, two, three and 5 more`.
pub(crate) fn some(list: &[String]) -> String {
    if list.len() <= 4 { return and(list); }
    let mut l = list[..3].to_vec();
    l.push(format!("{} more", list.len() - 3));
    and(&l)
}

/// A name inside a sentence: `Upper link` becomes `the upper link`, but `Link 2` and `M3 screw` stay as they are written.
pub(crate) fn the(name: &str) -> String {
    let name = name.trim();
    let last = name.rsplit(' ').next().unwrap_or("");
    if last.ends_with(|c: char| c.is_ascii_digit()) || (last.chars().count() == 1 && last.starts_with(|c: char| c.is_uppercase())) { return name.into(); }
    let mut c = name.chars();
    let word = match (c.next(), c.next()) {
        (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase() => a.to_lowercase().chain(name.chars().skip(1)).collect(),
        _ => name.to_string(),
    };
    if word.starts_with("the ") { word } else { format!("the {word}") }
}

/// A kind of joint in words.
pub(crate) fn kind_word(k: &Kind) -> &'static str {
    match k {
        Kind::Rigid => "rigid joint",
        Kind::Turning => "turning joint",
        Kind::Sliding => "sliding joint",
        Kind::Cylinder => "turning and sliding joint",
        Kind::Flat => "flat joint",
        Kind::Ball => "ball joint",
        Kind::Screw { .. } => "screw joint",
        Kind::Slot => "slot joint",
    }
}

impl Assembly {
    /// A component in a sentence: `the upper link`, `the ground`.
    pub(crate) fn who(&self, id: CompId) -> String {
        if id == CompId::GROUND { return "the ground".into(); }
        match self.component(id) { Some(c) if !c.name.trim().is_empty() => the(&c.name), _ => format!("component {}", id.0) }
    }
    /// A joint in a sentence: `“Elbow”`, or `the turning joint between the upper link and the forearm`.
    pub fn joint_name(&self, id: JointId) -> String { self.joint(id).map_or_else(|| format!("joint {}", id.0), |j| self.name_of(j)) }
    pub(crate) fn name_of(&self, j: &Joint) -> String {
        if !j.name.trim().is_empty() { return format!("“{}”", j.name.trim()); }
        format!("the {} between {} and {}", kind_word(&j.kind), self.who(j.a.on), self.who(j.b.on))
    }
    pub(crate) fn link_name(&self, id: LinkId) -> String {
        let Some(l) = self.link_of(id) else { return format!("link {}", id.0) };
        if !l.name.trim().is_empty() { return format!("“{}”", l.name.trim()); }
        format!("the link from {} to {}", self.joint_name(l.from.joint), self.joint_name(l.to.joint))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_well() {
        for (name, said) in [("Upper link", "the upper link"), ("Link 2", "Link 2"), ("M3 screw", "the M3 screw"), ("Arm B", "Arm B"), ("LED ring", "the LED ring"), ("the frame", "the frame"), ("Base", "the base")] { assert_eq!(the(name), said); }
        assert_eq!(small(0.000_123), "0.0001");
        assert_eq!((small(3.14159), small(1e-9), num(-0.001)), ("3.14".into(), "less than 0.000001".into(), "0".into()));
        let l: Vec<String> = ["a", "b", "c", "d", "e"].map(String::from).into();
        assert_eq!((some(&l), some(&l[..3]), some(&l[..1])), ("a, b, c and 2 more".into(), "a, b and c".into(), "a".into()));
    }
}
