//! Names of faces and edges that last. A face is called after the step that made it and what it is there:
//! "the side of step 2 that line 7 of its sketch made". So a round stays where it was put, however the
//! numbers before it change. Where a name fits more than one face, the nearest to where it was last seen wins.
use ecad_say::say;
use crate::tree::{Node, Read, Save, bad, named, word};

pub type Pos = [f64; 3];

/// What a face is for the step that made it. The number says which one, where a step makes several of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    /// Where a pulled or turned shape begins. The number is the shape's place in the step.
    Start(u32),
    End(u32),
    /// Made by a line or an arc of the sketch, by its number there.
    Wall(u32),
    /// The bore of a hole, its bottom, the wall and the floor of the seat, and the slope of a countersink.
    Bore, Tip, Seat, SeatFloor, Sink,
    /// A round or a chamfer along the edge with this number in the step.
    Edge(u32),
    /// Where one round meets others.
    Corner(u32),
    /// The inside of a hollow part, behind the face with this number.
    Inside(u32),
    /// The cut of a split, or the face an operation left.
    Cut(u32),
    /// Faces of a file, a block, a cylinder and so on, counted.
    Piece(u32),
    /// A face of another part, by half of its number there. The other half is the copy, and the step says which part: see [`Face::beside`].
    Beside(u32),
}

/// Numbers for others who know nothing of names, for example a workshop drawing. They are written to files, so they must never change.
fn number(of: &[u32]) -> u64 { of.iter().flat_map(|n| n.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)) }

impl Side {
    const WORDS: [&str; 14] = ["start", "end", "wall", "bore", "tip", "seat", "floor", "sink", "edge", "corner", "inside", "cut", "piece", "beside"];
    fn code(self) -> (usize, Option<u32>) {
        match self {
            Side::Start(n) => (0, Some(n)), Side::End(n) => (1, Some(n)), Side::Wall(n) => (2, Some(n)), Side::Bore => (3, None), Side::Tip => (4, None), Side::Seat => (5, None),
            Side::SeatFloor => (6, None), Side::Sink => (7, None), Side::Edge(n) => (8, Some(n)), Side::Corner(n) => (9, Some(n)), Side::Inside(n) => (10, Some(n)), Side::Cut(n) => (11, Some(n)), Side::Piece(n) => (12, Some(n)), Side::Beside(n) => (13, Some(n)),
        }
    }
    /// The same kind of side, whatever its number.
    pub fn alike(self, o: Side) -> bool { self.code().0 == o.code().0 }
    /// Flat by its nature: a place to draw on.
    pub fn is_cap(self) -> bool { matches!(self, Side::Start(_) | Side::End(_) | Side::SeatFloor | Side::Cut(_)) }
}

impl Save for Side {
    fn save(&self) -> Node { let (i, n) = self.code(); match n { Some(n) => Node::List(vec![word(Self::WORDS[i]), n.save()]), None => word(Self::WORDS[i]) } }
    fn load(n: &Node) -> Read<Self> {
        let (w, k) = match n { Node::List(l) if l.len() == 2 => (l[0].str()?, u32::load(&l[1])?), _ => (n.str()?, 0) };
        Ok(match Self::WORDS.iter().position(|x| *x == w) {
            Some(0) => Side::Start(k), Some(1) => Side::End(k), Some(2) => Side::Wall(k), Some(3) => Side::Bore, Some(4) => Side::Tip, Some(5) => Side::Seat, Some(6) => Side::SeatFloor,
            Some(7) => Side::Sink, Some(8) => Side::Edge(k), Some(9) => Side::Corner(k), Some(10) => Side::Inside(k), Some(11) => Side::Cut(k), Some(12) => Side::Piece(k), Some(13) => Side::Beside(k), _ => return bad(say!("no side is called {w}")),
        })
    }
}

/// A face by name. Equal means the same face; where it was last seen does not count.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub step: u32,
    pub side: Side,
    /// Which copy, where a pattern, a mirror or several holes repeat it. 0 is the first.
    pub copy: u32,
    /// The component it belongs to where whole assemblies are asked something. 0 in a part.
    pub comp: u32,
    /// A point on it when it was last built.
    pub near: Pos,
}
impl Face {
    /// Whichever face is nearest to this place, where nobody knows its name: no step has the number 0.
    pub fn at(near: Pos) -> Self { Self { step: 0, side: Side::Cut(0), copy: 0, near, comp: 0 } }
    /// What a face of another part is called in this one, where `step` stands for that part. It lasts as long as the name there does.
    pub fn beside(&self, step: u32, near: Pos) -> Face { let n = self.number(); Face { step, side: Side::Beside(n as u32), copy: (n >> 32) as u32, comp: 0, near } }
    /// It belongs to another part.
    pub fn is_beside(&self) -> bool { matches!(self.side, Side::Beside(_)) }
    fn key(&self) -> (u32, u32, Side, u32) { (self.comp, self.step, self.side, self.copy) }
    /// The same for the same name, today and in ten years.
    pub fn number(&self) -> u64 { let (k, n) = self.side.code(); number(&[self.step, k as u32, n.map_or(0, |n| n.wrapping_add(1)), self.copy]) }
}
impl PartialEq for Face { fn eq(&self, o: &Self) -> bool { self.key() == o.key() } }
impl Eq for Face {}
impl std::hash::Hash for Face { fn hash<H: std::hash::Hasher>(&self, h: &mut H) { self.key().hash(h) } }
impl PartialOrd for Face { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for Face { fn cmp(&self, o: &Self) -> std::cmp::Ordering { self.key().cmp(&o.key()) } }
impl Save for Face {
    fn whole(&self) -> Node { named("#face", self.save()) }
    fn save(&self) -> Node { let mut l = vec![self.step.save(), self.side.save(), self.copy.save(), near(self.near)]; if self.comp != 0 { l.push(self.comp.save()); } Node::List(l) }
    fn load(n: &Node) -> Read<Self> {
        let (l, comp) = match n.list()? { [l @ .., c] if l.len() == 4 => (l, u32::load(c)?), l => (l, 0) };
        match l { [s, d, c, p] => Ok(Face { step: u32::load(s)?, side: Side::load(d)?, copy: u32::load(c)?, comp, near: Save::load(p)? }), _ => bad(say!("a face has a step, a side, a copy and a place")) }
    }
}
/// A place only has to be good enough to tell neighbours apart.
fn near(p: Pos) -> Node { p.map(|x| (x * 1e3).round() / 1e3).save() }

/// An edge lies between two faces. The smaller name comes first.
#[derive(Clone, Copy, Debug)]
pub struct Edge { pub a: Face, pub b: Face, pub near: Pos }
impl Edge { pub fn new(a: Face, b: Face, near: Pos) -> Self { let (a, b) = if b < a { (b, a) } else { (a, b) }; Self { a, b, near } }
    pub fn is_beside(&self) -> bool { self.a.is_beside() }
    /// The same for all edges between the same two faces.
    pub fn number(&self) -> u64 { let (a, b) = (self.a.number(), self.b.number()); number(&[a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32]) }
}
/// Two faces can meet along several edges, for example a wall and the ends of a slot, so the place counts, roughly.
impl PartialEq for Edge { fn eq(&self, o: &Self) -> bool { self.a == o.a && self.b == o.b && (0..3).all(|i| (self.near[i] - o.near[i]).abs() < 1e-3) } }
impl Save for Edge {
    fn whole(&self) -> Node { named("#edge", self.save()) }
    fn save(&self) -> Node { Node::List(vec![self.a.save(), self.b.save(), near(self.near)]) }
    fn load(n: &Node) -> Read<Self> { match n.list()? { [a, b, p] => Ok(Edge { a: Save::load(a)?, b: Save::load(b)?, near: Save::load(p)? }), _ => bad(say!("an edge has two faces and a place")) } }
}

/// A body by the step that made it and, where the step made several, by a place inside.
#[derive(Clone, Copy, Debug)]
pub struct Body { pub step: u32, pub piece: u32 }
impl Body { pub fn number(&self) -> u64 { u64::from(self.step) << 32 | u64::from(self.piece) } }
impl PartialEq for Body { fn eq(&self, o: &Self) -> bool { (self.step, self.piece) == (o.step, o.piece) } }
impl Eq for Body {}
impl std::hash::Hash for Body { fn hash<H: std::hash::Hasher>(&self, h: &mut H) { (self.step, self.piece).hash(h) } }
impl PartialOrd for Body { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
impl Ord for Body { fn cmp(&self, o: &Self) -> std::cmp::Ordering { (self.step, self.piece).cmp(&(o.step, o.piece)) } }
impl Save for Body {
    fn whole(&self) -> Node { named("#body", self.save()) }
    fn save(&self) -> Node { Node::List(vec![self.step.save(), self.piece.save()]) }
    fn load(n: &Node) -> Read<Self> { <(u32, u32)>::load(n).map(|(step, piece)| Body { step, piece }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(step: u32, side: Side, near: Pos) -> Face { Face { step, side, copy: 0, comp: 0, near } }

    #[test]
    fn names_are_equal_wherever_they_were_seen() {
        assert_eq!(f(2, Side::Wall(7), [0.0; 3]), f(2, Side::Wall(7), [5.0; 3]));
        assert_ne!(f(2, Side::Wall(7), [0.0; 3]), f(2, Side::Wall(8), [0.0; 3]));
        assert_ne!(f(2, Side::Bore, [0.0; 3]), Face { copy: 1, ..f(2, Side::Bore, [0.0; 3]) });
        let e = Edge::new(f(5, Side::Bore, [0.0; 3]), f(2, Side::End(0), [0.0; 3]), [1.0, 2.0, 3.0]);
        assert_eq!(e.a.step, 2);
        assert_eq!(e, Edge::new(e.b, e.a, e.near));
    }

    #[test]
    fn numbers_of_names_stay() {
        // these stand in files
        let w = f(2, Side::Wall(7), [0.0; 3]);
        assert_eq!((w.number(), f(2, Side::Bore, [0.0; 3]).number()), (0x336b7c512907748d, 0x4651c06876beead4));
        assert_eq!(w.number(), f(2, Side::Wall(7), [9.0; 3]).number());
        let all: Vec<u64> = (0..9).flat_map(|s| (0..9).flat_map(move |n| [Side::Wall(n), Side::Start(n), Side::Bore].map(|k| (s, n, k)))).map(|(s, n, k)| Face { step: s, side: k, copy: if k == Side::Bore { n } else { 0 }, comp: 0, near: [0.0; 3] }.number()).collect();
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
    }

    #[test]
    fn names_survive_being_written() {
        for s in [Side::Start(3), Side::End(0), Side::Wall(19), Side::Bore, Side::Tip, Side::Seat, Side::SeatFloor, Side::Sink, Side::Edge(2), Side::Corner(1), Side::Inside(4), Side::Cut(0), Side::Piece(33), Side::Beside(u32::MAX)] {
            let e = Edge::new(f(9, s, [1.0, -2.5, 0.125]), Face { copy: 4, ..f(1, Side::Start(0), [0.0; 3]) }, [1.0, 2.0, 3.0]);
            let mut t = String::new();
            e.save().write(&mut t);
            let g = Edge::load(&Node::read(&t).unwrap()[0].1).unwrap();
            assert_eq!(g, e, "{t}");
            assert_eq!(g.b.near, [1.0, -2.5, 0.125]);
        }
    }
}
