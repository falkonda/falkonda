//! The points of a sketch that something can stand on: those that were drawn alone, the middles of circles, and the ends of lines.
use crate::Plan;
use app_sketch::{Entity, EntityId, Point2};

/// A line and what of it: 0 is a lone point or a middle, 1 and 2 are its ends, 3 is halfway along a straight one.
pub type No = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot { pub no: No, pub p: Point2 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class { Lone, Middle, End, Half }

/// All points of a drawing, in the order it was drawn, each place once: a lone point counts before a middle, and that before an end.
fn all(plan: &Plan) -> Vec<(Class, Dot)> {
    let mut l = vec![];
    for e in plan.sketch.entities() {
        let mut put = |c, which, p: Option<Point2>| if let Some(p) = p { l.push((c, e.help, Dot { no: (e.id.number(), which), p })); };
        let at = |p| plan.sketch.point(p);
        match &e.what {
            Entity::Axis(_) => continue,
            Entity::Dot { p } => { put(Class::Lone, 0, at(*p)); continue; }
            Entity::Line { a, b } => put(Class::Half, 3, at(*a).zip(at(*b)).map(|(a, b)| a.lerp(b, 0.5))),
            w => if let Some(c) = w.centre() { put(Class::Middle, 0, at(c)); }
        }
        if let Some([a, b]) = e.what.ends() { put(Class::End, 1, at(a)); put(Class::End, 2, at(b)); }
    }
    let mut out: Vec<(Class, bool, Dot)> = vec![];
    l.sort_by_key(|d| (d.0, d.1));
    for d in l { if !out.iter().any(|o| o.2.p.dist(d.2.p) < 1e-6) { out.push(d); } }
    out.sort_by_key(|d| (d.2.no.0, d.2.no.1));
    out.into_iter().filter(|d| !d.1 || d.0 == Class::Lone).map(|d| (d.0, d.2)).collect()
}

/// Everything that can be picked in it.
pub fn dots(plan: &Plan) -> Vec<Dot> { all(plan).into_iter().map(|d| d.1).collect() }

/// Those that count when nobody picked any: the lone points, without them the middles of circles, and without those the ends of lines.
pub fn usual(plan: &Plan) -> Vec<Dot> {
    let l = all(plan);
    [Class::Lone, Class::Middle, Class::End].into_iter().map(|c| l.iter().filter(|d| d.0 == c).map(|d| d.1).collect::<Vec<_>>()).find(|l| !l.is_empty()).unwrap_or_default()
}

/// Where one of them is now.
pub fn at(plan: &Plan, (line, which): No) -> Option<Point2> {
    let e = plan.sketch.entity(EntityId::new(line))?;
    let at = |p| plan.sketch.point(p);
    match (which, &e) {
        (0, Entity::Dot { p }) => at(*p),
        (0, e) => at(e.centre()?),
        (1 | 2, e) => at(e.ends()?[which as usize - 1]),
        (_, Entity::Line { a, b }) => Some(at(*a)?.lerp(at(*b)?, 0.5)),
        _ => None,
    }
}
