//! Tolerance stack-ups of an assembly: between which two faces a gap is watched, what it has to be, and how far sizes of its parts may be off
//! where somebody has said so. The chain of sizes in between is found anew each time.
use crate::assembly::Grip;
use crate::{choice, record};

record! {
    /// A face of a part in an assembly: the number of its component, which one of an assembly inside it is, and where on it.
    pub struct Spot { pub part: (u32, u32) = (0, 0), pub at: Grip = Grip::default() }
}
choice! {
    /// How sizes are spread within their tolerances when many are made.
    pub enum Made { /** Like a bell, 3 of 1,000 outside. */ Usual = "usual", /** A bell with room to both sides. */ Well = "well", /** The middle drifts, as tools wear. */ Drifts = "drifts", /** Anything that is allowed is as likely. */ Even = "even" }
}
choice! {
    /// Where a pin lies in its hole.
    pub enum Lies { Any = "any", Middle = "middle", Wide = "wide", Tight = "tight" }
}
record! { pub struct Lean { pub hole: Spot = Spot::default(), pub lies: Lies = Lies::Any } }
record! {
    /// A gap that is watched.
    pub struct Stack {
        pub id: u32 = 0,
        pub name: String = String::new(),
        pub a: Spot = Spot::default(), pub b: Spot = Spot::default(),
        /// The smallest and the largest it may be, in mm.
        pub min: Option<f64> = Some(0.0), pub max: Option<f64> = None,
        /// So many of 1,000 may not fit. None: each one has to, whatever comes together.
        pub out: Option<f64> = None,
        pub made: Made = Made::Usual,
        pub leans: Vec<Lean> = vec![],
        /// Faces that do not touch, whatever it looks like, so that the chain goes another way.
        pub skip: Vec<(Spot, Spot)> = vec![],
    }
}
record! {
    /// What somebody has said about a size of a part. It holds wherever the part stands.
    pub struct Told {
        /// The number of the part, and which row of its table.
        pub of: (u32, Option<usize>) = (0, None),
        /// Between which faces. Without a second one it is the diameter of the first.
        pub a: Grip = Grip::default(), pub b: Option<Grip> = None,
        /// Not the distance itself, but how far off to the side.
        pub aside: bool = false,
        pub up: f64 = 0.0, pub lo: f64 = 0.0,
        /// A fit such as `H7`, where it was told as one.
        pub fit: String = String::new(),
    }
}
record! {
    pub struct Stacks {
        pub list: Vec<Stack> = vec![],
        pub told: Vec<Told> = vec![],
        /// The class of ISO 2768 for all sizes that say nothing and have no drawing: `f`, `m`, `c` or `v`.
        pub class: String = "m".into(),
    }
}
impl Stacks {
    pub fn none(&self) -> bool { *self == Self::default() }
    pub fn get(&self, id: u32) -> Option<&Stack> { self.list.iter().find(|s| s.id == id) }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Stack> { self.list.iter_mut().find(|s| s.id == id) }
    /// Watches another gap. Gives its number.
    pub fn add(&mut self, mut s: Stack) -> u32 { s.id = self.list.iter().map(|s| s.id).max().unwrap_or(0) + 1; let id = s.id; self.list.push(s); id }
    /// The same size, told from either end. Where its faces have moved since, their names have to do.
    pub fn told(&self, of: (u32, Option<usize>), a: &Grip, b: Option<&Grip>, aside: bool) -> Option<&Told> { self.told.iter().find(|t| is(t, of, a, b, aside, true)).or_else(|| self.told.iter().find(|t| is(t, of, a, b, aside, false))) }
    /// Says how far a size may be off. None takes back what was said.
    pub fn tell(&mut self, t: Told, said: bool) { if let Some(o) = self.told(t.of, &t.a, t.b.as_ref(), t.aside).cloned() { self.told.retain(|q| *q != o); } if said { self.told.push(t); } }
    /// Forgets gaps whose parts are gone.
    pub fn sweep(&mut self, here: impl Fn(u32) -> bool) {
        self.list.retain(|s| here(s.a.part.0) && here(s.b.part.0));
        for s in &mut self.list { s.leans.retain(|l| here(l.hole.part.0)); s.skip.retain(|k| here(k.0.part.0) && here(k.1.part.0)); }
    }
}
fn is(t: &Told, of: (u32, Option<usize>), a: &Grip, b: Option<&Grip>, aside: bool, here: bool) -> bool {
    let same = |x: &Grip, y: &Grip| x.body == y.body && x.on == y.on && (!here || near(x, y));
    t.of == of && t.aside == aside && match (&t.b, b) { (None, None) => same(&t.a, a), (Some(q), Some(b)) => (same(&t.a, a) && same(q, b)) || (same(&t.a, b) && same(q, a)), _ => false }
}
/// Faces are equal by their names. Several pieces of one wall share a name: those are told apart by where they are.
fn near(x: &Grip, y: &Grip) -> bool {
    use crate::steps::Pick::Face;
    match (&x.on, &y.on) { (Some(Face(p)), Some(Face(q))) => (0..3).all(|i| (p.near[i] - q.near[i]).abs() < 0.5), _ => true }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::{Body, Face, Side};
    use crate::steps::Pick;
    use crate::tree::{Node, Save};
    fn grip(end: u32, at: f64) -> Grip { Grip { body: Some(Body { step: 1, piece: 0 }), on: Some(Pick::Face(Face { step: 1, side: Side::End(end), copy: 0, near: [at, 0.0, 0.0], comp: 0 })), spot: 0, inner: vec![] } }
    #[test]
    fn it_is_read_as_it_was_written() {
        let spot = |c, e| Spot { part: (c, 0), at: grip(e, 0.0) };
        let mut s = Stacks::default();
        assert!(s.none());
        let id = s.add(Stack { name: "Play of the \"lid\"".into(), a: spot(1, 0), b: spot(2, 1), max: Some(0.3), out: Some(2.7), made: Made::Drifts, leans: vec![Lean { hole: spot(1, 2), lies: Lies::Tight }], skip: vec![(spot(1, 1), spot(2, 0))], ..Stack::default() });
        assert_eq!((id, s.add(Stack { a: spot(9, 0), ..Stack::default() })), (1, 2));
        s.tell(Told { of: (4, Some(1)), a: grip(0, 0.0), b: Some(grip(1, 0.0)), up: 0.1, lo: -0.02, fit: "h6".into(), ..Told::default() }, true);
        let mut t = String::new();
        s.save().write(&mut t);
        assert_eq!(Stacks::load(&Node::read(&t).unwrap()[0].1).unwrap(), s, "{t}");
        s.sweep(|c| c < 5);
        assert_eq!(s.list.len(), 1);
    }
    #[test]
    fn a_size_is_told_once_and_from_either_end() {
        let mut s = Stacks::default();
        let t = Told { of: (4, None), a: grip(0, 0.0), b: Some(grip(1, 5.0)), up: 0.1, lo: -0.1, ..Told::default() };
        s.tell(t.clone(), true);
        s.tell(Told { a: grip(1, 5.0), b: Some(grip(0, 0.0)), up: 0.2, ..t.clone() }, true);
        assert_eq!((s.told.len(), s.told[0].up), (1, 0.2));
        assert!(s.told((4, None), &grip(0, 0.0), Some(&grip(1, 5.0)), false).is_some() && s.told((4, None), &grip(0, 0.0), Some(&grip(1, 5.0)), true).is_none() && s.told((5, None), &grip(0, 0.0), Some(&grip(1, 5.0)), false).is_none());
        // the part got longer: it is still that size
        assert!(s.told((4, None), &grip(0, 0.0), Some(&grip(1, 25.0)), false).is_some());
        // and a diameter is another one
        assert!(s.told((4, None), &grip(0, 0.0), None, false).is_none());
        s.tell(t, false);
        assert!(s.told.is_empty());
    }
}
