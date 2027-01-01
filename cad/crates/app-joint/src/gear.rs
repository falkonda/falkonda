//! Which numbers make two parts turn or slide as seen from what carries both of them: what gears, belts, racks and cams are tied to.
//!
//! Two wheels on one frame are simple: each has its own joint there. The sun and a planet of a gearbox are not, for the arm that carries the
//! planet turns itself. Seen from the arm the sun then turns by its own angle less the one of the arm, so both take part.

use crate::assembly::Assembly;
use crate::mech::Mech;
use crate::model::{CompId, Kind, Unit, Val};
use kern_math::{Point3, Vec3};

/// How a part moves as seen from another one: by the sum of these numbers, each once forwards (1) or backwards (-1).
#[derive(Clone, Debug, PartialEq)]
pub struct Moves {
    pub terms: Vec<(Val, f64)>,
    /// It turns about its axis, or slides along it.
    pub unit: Unit,
    /// The axis in the world, as things stand.
    pub at: Point3,
    pub axis: Vec3,
}
/// Two parts as seen from what carries both.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair { pub a: Moves, pub b: Moves }

/// How far two lines may be apart and still be one, in mm, and how much their directions may differ.
const NEAR: f64 = 1e-3;

impl Moves {
    fn on_axis(&self, at: Point3, axis: Vec3) -> bool { self.axis.cross(axis).norm() < 1e-6 && (self.unit == Unit::Mm || { let d = at - self.at; (d - self.axis * d.dot(self.axis)).norm() < NEAR }) }
}

impl Assembly {
    /// The ways in which two parts move against something that carries both, the simplest one first: turning before sliding, few numbers
    /// before many. The second part always moves by one number only, or it is asked for the other way round. None if one of them stands
    /// still, or if both sit on one axis.
    pub fn pairs(&self, a: CompId, b: CompId) -> Vec<Pair> {
        let m = Mech::new(self, None);
        let (Some(x), Some(y)) = (self.body_of(&m, a), self.body_of(&m, b)) else { return vec![] };
        if x == y { return vec![]; }
        let (p, q) = (self.moves_of(&m, x), self.moves_of(&m, y));
        let mut out: Vec<Pair> = vec![];
        for (c, p) in &p { for (d, q) in &q {
            if c != d || *c == x || *c == y || q.terms.len() > 1 || p.terms.iter().any(|t| t.0 == q.terms[0].0) { continue; }
            if p.unit == q.unit && p.on_axis(q.at, q.axis) { continue; }
            out.push(Pair { a: p.clone(), b: q.clone() });
        } }
        out.sort_by_key(|p| (p.a.terms.len(), p.a.unit == Unit::Mm, p.b.unit == Unit::Mm));
        out
    }
    /// The parts that carry this one on an axle, such as the arm that holds a roller.
    pub fn axles(&self, c: CompId) -> Vec<(CompId, Vec3)> {
        self.joints.iter().filter(|j| self.sleeps(j).is_none() && matches!(j.kind, Kind::Turning | Kind::Cylinder)).filter_map(|j| {
            let to = if j.a.on == c { j.b.on } else if j.b.on == c { j.a.on } else { return None };
            Some((to, self.connector_frame(&j.a)?.z()))
        }).collect()
    }
    /// Whether two parts move as one piece.
    pub fn is_one(&self, a: CompId, b: CompId) -> bool { let m = Mech::new(self, None); self.body_of(&m, a).is_some_and(|x| self.body_of(&m, b) == Some(x)) }
    fn body_of(&self, m: &Mech, c: CompId) -> Option<u32> { if c == CompId::GROUND { Some(0) } else { Some(m.at(self.comp_index(c)?)?.0) } }

    /// Every body from which this one is seen to turn about one axis, or to slide along one direction, and how.
    fn moves_of(&self, m: &Mech, body: u32) -> Vec<(u32, Moves)> {
        let mut out: Vec<(u32, Moves)> = vec![];
        let mut from: Vec<(u32, Option<Moves>)> = vec![(body, None)];
        while let Some((at, so)) = from.pop() {
            for e in m.edges.iter().filter(|e| e.a != e.b && (e.a == at || e.b == at)) {
                let j = &self.joints[e.joint as usize];
                let Some(f) = self.connector_frame(&j.a) else { continue };
                let (next, sign) = if e.b == at { (e.a, 1.0) } else { (e.b, -1.0) };
                if next == body { continue; }
                let ways: &[(u8, Unit, bool)] = match j.kind { Kind::Turning | Kind::Screw { .. } => &[(0, Unit::Degrees, false)], Kind::Sliding => &[(0, Unit::Mm, false)], Kind::Cylinder => &[(1, Unit::Degrees, false), (0, Unit::Mm, false)], Kind::Slot => &[(0, Unit::Mm, true)], _ => &[] };
                for &(k, unit, x) in ways {
                    let axis = if x { f.x() } else { f.z() };
                    let term = (j.id.val(k), sign);
                    let go = match &so {
                        None => Moves { terms: vec![term], unit, at: f.origin(), axis },
                        Some(s) => {
                            // the next one has to go on about the same axis, and is told along the first one
                            if s.unit != unit || !s.on_axis(f.origin(), axis) || s.terms.iter().any(|t| t.0 == term.0) { continue; }
                            let mut s = s.clone();
                            s.terms.push((term.0, sign * axis.dot(s.axis).signum()));
                            s
                        }
                    };
                    if out.iter().any(|(b, o)| *b == next && o.unit == unit && o.on_axis(go.at, go.axis) && o.terms.len() <= go.terms.len()) { continue; }
                    if go.terms.len() < 6 { from.insert(0, (next, Some(go.clone()))); }
                    out.push((next, go));
                }
            }
        }
        out
    }
}
