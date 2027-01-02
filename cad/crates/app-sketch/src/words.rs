//! What is said in words: refusals, constraints in a few words, and lists of them.

use crate::geom::round;
use crate::model::{Axis, ConId, ConKind as K, Constraint, Entity, Sketch};
use ecad_say::{Said, say};

/// Why something was not done. The sketch is as it was before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refusal {
    /// What is wrong, in one or two sentences for the user.
    pub why: Said,
    /// The constraints that are in the way.
    pub clash: Vec<ConId>,
    /// It holds already, so there is nothing to add.
    pub already: bool,
    /// What a size has to be, when the others leave it no choice.
    pub value: Option<f64>,
    /// The largest radius there is room for.
    pub most: Option<f64>,
}

/// A refusal that is only a sentence.
pub(crate) fn say(why: impl Into<Said>) -> Refusal { Refusal { why: why.into(), ..Refusal::default() } }

/// A number the way people write it, with no more than two decimals.
pub(crate) fn num(v: f64) -> String {
    let v = round(v * 100.0) / 100.0;
    if v == 0.0 { "0".into() } else { v.to_string() }
}

/// `one, two and three`
pub(crate) fn and(list: &[Said]) -> Said {
    match list { [] => Said::default(), [one] => one.clone(), [most @ .., last] => say!("{} and {last}", Said::join(most.iter().cloned(), ", ")) }
}

impl Sketch {
    /// One of a kind, and several of it.
    fn kind(&self, k: &K) -> [Said; 2] {
        match *k {
            K::Level(_) => [say!("level"), say!("level lines")],
            K::Upright(_) => [say!("upright"), say!("upright lines")],
            K::Together(..) => [say!("two joined points"), say!("joined points")],
            K::Fix(_) => [say!("a fixed point"), say!("fixed points")],
            K::On(_, e) => match self.entity(e) {
                Some(Entity::Axis(_)) => [say!("a point on an axis"), say!("points on an axis")],
                Some(Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_)) => [say!("a point on a curve"), say!("points on curves")],
                Some(Entity::Circle { .. } | Entity::Arc { .. }) => [say!("a point on a circle"), say!("points on circles")],
                Some(Entity::Dot { .. }) => [say!("two joined points"), say!("joined points")],
                Some(Entity::Line { .. }) | None => [say!("a point on a line"), say!("points on lines")],
            },
            K::Middle(..) => [say!("a point in the middle"), say!("points in the middle")],
            K::Parallel(..) => [say!("parallel lines"), say!("parallel lines")],
            K::Square(..) => [say!("a right angle"), say!("right angles")],
            K::Inline(..) => [say!("two lines in a row"), say!("lines in a row")],
            K::Tangent(..) => [say!("a tangent"), say!("tangents")],
            K::Curvature(..) => [say!("equal curvature"), say!("equal curvatures")],
            K::Equal(..) => [say!("equal sizes"), say!("equal sizes")],
            K::Concentric(..) => [say!("a shared centre"), say!("shared centres")],
            K::Alike(..) => [say!("a mirrored pair"), say!("mirrored pairs")],
            K::Len(_) => [say!("length"), say!("lengths")],
            K::Dist { along: Some(Axis::X), .. } => [say!("width"), say!("widths")],
            K::Dist { along: Some(Axis::Y), .. } => [say!("height"), say!("heights")],
            K::Dist { .. } | K::Gap(..) | K::Apart(..) => [say!("distance"), say!("distances")],
            K::Dia(_) => [say!("diameter"), say!("diameters")],
            K::Rad(_) => [say!("radius"), say!("radii")],
            K::Angle(..) => [say!("angle"), say!("angles")],
        }
    }

    /// A constraint in a few words: `a tangent`, `length 40`, `angle 30°`. A size without a number is only named.
    pub fn describe(&self, k: &K, value: Option<f64>) -> Said {
        let [name, _] = self.kind(k);
        let Some(v) = value.filter(|_| k.is_size()) else { return name };
        let n = num(v.abs());
        match k { K::Dia(_) => Said::measure(format!("⌀{n}")), K::Angle(..) => name.then(Said::measure(n + "°"), " "), _ => name.then(Said::measure(n), " ") }
    }
    pub(crate) fn name_of(&self, c: &Constraint) -> Said { self.describe(&c.kind, Some(c.value)) }

    /// A list of constraints in one breath: sizes first, the same thing only once, and never more than four.
    pub(crate) fn listed<'a>(&self, list: impl Iterator<Item = &'a Constraint> + Clone) -> Said {
        struct One { text: Said, n: u32, many: Option<Said> }
        let mut said: Vec<One> = vec![];
        for sizes in [true, false] {
            for c in list.clone().filter(|c| c.kind.is_size() == sizes) {
                let text = self.name_of(c);
                match said.iter_mut().find(|o| o.text == text) { Some(o) => o.n += 1, None => { let [_, many] = self.kind(&c.kind); said.push(One { text, n: 1, many: (!sizes).then_some(many) }) } }
            }
        }
        let mut words: Vec<Said> = said.into_iter().map(|o| match (o.n, o.many) {
            (1, _) => o.text,
            (_, Some(many)) => many,
            (2, None) => say!("{} twice", o.text),
            (n, None) => say!("{} {n} times", o.text),
        }).collect();
        if words.len() > 4 {
            let more = say!("{} more", words.len() - 3);
            words.truncate(3);
            words.push(more);
        }
        and(&words)
    }
}
