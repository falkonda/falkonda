//! A circuit board as a part of its own, so that it can stand in an assembly: its true outline with its holes, and a box for
//! every part on it. How it looks with its real parts comes from its file, see [`crate::case::Board`].
use crate::case::Board;
use crate::names::Body;
use crate::part::Part;
use crate::record;
use crate::steps::Does;
use ecad_say::{Said, say};
use std::sync::Arc;

record! {
    /// A closed line of the board. Each corner has a third number for the way to the next one: 0 goes straight, else it is the tangent of a
    /// quarter of the angle that an arc turns by, above zero to the left.
    pub struct Rim { pub at: Vec<[f64; 3]> = vec![] }
}
record! {
    pub struct Circuit { pub board: Arc<Board> = Arc::default(), /** The outline first, then what is cut out of it. */ pub rims: Vec<Rim> = vec![] }
}
/// The materials of its bodies, unless somebody gave them others.
pub const PLATE: &str = "fr4";
pub const PARTS: &str = "electronics";

/// A box on the board: which of its things it is, and its corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block { pub thing: usize, pub lo: [f64; 3], pub hi: [f64; 3] }

impl Circuit {
    /// The boxes in the order of the bodies after the board itself. The upper side of the board is at height zero.
    pub fn blocks(&self) -> Vec<Block> {
        let t = self.board.t;
        self.board.things.iter().enumerate().flat_map(|(thing, q)| {
            [q.above.map(|b| Block { thing, lo: [b[0], b[1], 0.0], hi: [b[2], b[3], b[4]] }), q.below.map(|b| Block { thing, lo: [b[0], b[1], -t - b[4]], hi: [b[2], b[3], -t] })]
        }).flatten().filter(|b| (0..3).all(|i| b.hi[i] - b.lo[i] > 0.01)).collect()
    }
    /// What a body of it is called.
    pub fn name(&self, piece: u32) -> Said { if piece == 0 { say!("Board") } else { self.blocks().get(piece as usize - 1).map_or_else(|| say!("Part {piece}"), |b| Said::name(self.board.things[b.thing].id.clone())) } }
}
impl Part {
    /// The board a body belongs to, if it is one.
    pub fn circuit(&self, b: Body) -> Option<&Circuit> { self.step(b.step).and_then(|s| if let Does::Circuit(c) = &s.does { Some(c) } else { None }) }
    pub fn circuits(&self) -> impl Iterator<Item = (u32, &Circuit)> { self.steps.iter().take(self.now).filter(|s| !s.off).filter_map(|s| if let Does::Circuit(c) = &s.does { Some((s.id, c)) } else { None }) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::case::Thing;
    pub(crate) fn circuit() -> Circuit {
        let board = Board { w: 40.0, d: 20.0, things: vec![Thing { id: "J1".into(), above: Some([-4.0, -11.0, 4.0, -3.0, 3.0]), below: Some([-3.0, -9.0, 3.0, -5.0, 1.0]), ..Thing::default() }, Thing { id: "U1".into(), above: Some([5.0, 0.0, 9.0, 4.0, 1.0]), ..Thing::default() }], ..Board::default() };
        Circuit { board: Arc::new(board), rims: vec![Rim { at: vec![[-20.0, -10.0, 0.0], [20.0, -10.0, 1.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0]] }] }
    }
    #[test]
    fn its_bodies_have_the_names_of_their_parts() {
        let c = circuit();
        assert_eq!((0..5).map(|i| c.name(i)).collect::<Vec<_>>(), ["Board", "J1", "J1", "U1", "Part 4"]);
        assert_eq!(c.blocks()[1].lo[2], -2.6);
    }
}
