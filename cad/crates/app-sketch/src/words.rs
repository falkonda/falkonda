//! What is said in words: refusals, constraints in a few words, and lists of them.

use crate::geom::round;
use crate::model::{Axis, ConId, ConKind as K, Constraint, Entity, Sketch};
use std::fmt;

/// Why something was not done. The sketch is as it was before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refusal {
    /// What is wrong, in one or two sentences for the user.
    pub why: String,
    /// The constraints that are in the way.
    pub clash: Vec<ConId>,
    /// It holds already, so there is nothing to add.
    pub already: bool,
    /// What a size has to be, when the others leave it no choice.
    pub value: Option<f64>,
    /// The largest radius there is room for.
    pub most: Option<f64>,
}

impl fmt::Display for Refusal { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.why) } }
impl std::error::Error for Refusal {}

/// A refusal that is only a sentence.
pub(crate) fn say(why: impl Into<String>) -> Refusal { Refusal { why: why.into(), ..Refusal::default() } }

/// A number the way people write it, with no more than two decimals.
pub(crate) fn num(v: f64) -> String {
    let v = round(v * 100.0) / 100.0;
    if v == 0.0 { "0".into() } else { v.to_string() }
}

/// The first letter as a capital.
pub(crate) fn cap(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
}

/// `one, two and three`
pub(crate) fn and(list: &[String]) -> String {
    match list { [] => String::new(), [one] => one.clone(), [most @ .., last] => format!("{} and {last}", most.join(", ")) }
}

impl Sketch {
    /// One of a kind, and several of it.
    fn kind(&self, k: &K) -> [&'static str; 2] {
        match *k {
            K::Level(_) => ["level", "level lines"],
            K::Upright(_) => ["upright", "upright lines"],
            K::Together(..) => ["two joined points", "joined points"],
            K::Fix(_) => ["a fixed point", "fixed points"],
            K::On(_, e) => match self.entity(e) {
                Some(Entity::Axis(_)) => ["a point on an axis", "points on an axis"],
                Some(Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_)) => ["a point on a curve", "points on curves"],
                Some(Entity::Circle { .. } | Entity::Arc { .. }) => ["a point on a circle", "points on circles"],
                Some(Entity::Dot { .. }) => ["two joined points", "joined points"],
                Some(Entity::Line { .. }) | None => ["a point on a line", "points on lines"],
            },
            K::Middle(..) => ["a point in the middle", "points in the middle"],
            K::Parallel(..) => ["parallel lines", "parallel lines"],
            K::Square(..) => ["a right angle", "right angles"],
            K::Inline(..) => ["two lines in a row", "lines in a row"],
            K::Tangent(..) => ["a tangent", "tangents"],
            K::Curvature(..) => ["equal curvature", "equal curvatures"],
            K::Equal(..) => ["equal sizes", "equal sizes"],
            K::Concentric(..) => ["a shared centre", "shared centres"],
            K::Alike(..) => ["a mirrored pair", "mirrored pairs"],
            K::Len(_) => ["length", "lengths"],
            K::Dist { along: Some(Axis::X), .. } => ["width", "widths"],
            K::Dist { along: Some(Axis::Y), .. } => ["height", "heights"],
            K::Dist { .. } | K::Gap(..) | K::Apart(..) => ["distance", "distances"],
            K::Dia(_) => ["diameter", "diameters"],
            K::Rad(_) => ["radius", "radii"],
            K::Angle(..) => ["angle", "angles"],
        }
    }

    /// A constraint in a few words: `a tangent`, `length 40`, `angle 30°`. A size without a number is only named.
    pub fn describe(&self, k: &K, value: Option<f64>) -> String {
        let name = self.kind(k)[0];
        let Some(v) = value.filter(|_| k.is_size()) else { return name.into() };
        let n = num(v.abs());
        match k { K::Dia(_) => format!("⌀{n}"), K::Angle(..) => format!("{name} {n}°"), _ => format!("{name} {n}") }
    }
    pub(crate) fn name_of(&self, c: &Constraint) -> String { self.describe(&c.kind, Some(c.value)) }

    /// A list of constraints in one breath: sizes first, the same thing only once, and never more than four.
    pub(crate) fn listed<'a>(&self, list: impl Iterator<Item = &'a Constraint> + Clone) -> String {
        struct Said { text: String, n: u32, many: Option<&'static str> }
        let mut said: Vec<Said> = vec![];
        for sizes in [true, false] {
            for c in list.clone().filter(|c| c.kind.is_size() == sizes) {
                let text = self.name_of(c);
                match said.iter_mut().find(|o| o.text == text) { Some(o) => o.n += 1, None => said.push(Said { text, n: 1, many: (!sizes).then_some(self.kind(&c.kind)[1]) }) }
            }
        }
        let mut words: Vec<String> = said.into_iter().map(|o| match (o.n, o.many) {
            (1, _) => o.text,
            (_, Some(many)) => many.into(),
            (2, None) => o.text + " twice",
            (n, None) => format!("{} {n} times", o.text),
        }).collect();
        if words.len() > 4 {
            let more = format!("{} more", words.len() - 3);
            words.truncate(3);
            words.push(more);
        }
        and(&words)
    }
}
