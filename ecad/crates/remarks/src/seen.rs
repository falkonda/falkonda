//! What a design was like when somebody looked at a point of a review, as a short number. If it is another one now, the
//! point has to be looked at again.

use crate::Half;
use ecad_board::Board;
use ecad_schematic::Design;
use ecad_sexpr::{Doc, Kind, NodeId};
use rayon::prelude::*;

/// Fowler, Noll and Vo's, as it has to be the same in every version of this program.
#[derive(Clone, Copy)]
struct Sum(u64);

impl Sum {
    fn new() -> Sum {
        Sum(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for b in bytes.iter().chain(&[0xFF]) {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Who wrote the file, and copper areas as they were last filled, say nothing about the design.
const SKIPPED: [&str; 5] = ["generator", "generator_version", "version", "filled_polygon", "tedit"];

fn read(doc: &Doc, n: NodeId, sum: &mut Sum) {
    if doc.kind(n) != Kind::List {
        return sum.add(doc.text(n).as_bytes());
    }
    if doc.head(n).is_some_and(|h| SKIPPED.contains(&h)) {
        return;
    }
    sum.add(b"(");
    doc.children(n).for_each(|c| read(doc, c, sum));
    sum.add(b")");
}

/// The order of things in the file doesn't count, as other programs sort them otherwise.
fn all(doc: &Doc, wanted: impl Fn(NodeId) -> bool + Sync) -> u64 {
    let own: Vec<NodeId> = doc.args(doc.root()).filter(|n| wanted(*n)).collect();
    let one = |n: &NodeId| {
        let mut sum = Sum::new();
        read(doc, *n, &mut sum);
        sum.0
    };
    own.par_iter().map(one).reduce(|| 0, u64::wrapping_add)
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Seen {
    /// The whole board, and only its shape and where its parts are.
    board: Option<[u64; 2]>,
    schematic: Option<u64>,
}

impl Seen {
    pub fn of(board: Option<&Board>, design: Option<&Design>) -> Seen {
        let of_board = |b: &Board| {
            let is_edge = |n: NodeId| {
                b.doc.find(n, "layer").and_then(|l| b.doc.arg(l, 0)).is_some_and(|l| b.doc.text(l) == "Edge.Cuts")
            };
            let mut places = all(&b.doc, is_edge);
            for f in &b.footprints {
                let mut sum = Sum::new();
                let t = &f.transform;
                sum.add(b.id_of(f.node).unwrap_or_default().as_bytes());
                sum.add(f.lib_id.as_bytes());
                sum.add(format!("{} {} {:?} {:?}", t.translate.x, t.translate.y, t.rotate, f.side).as_bytes());
                places = places.wrapping_add(sum.0);
            }
            [all(&b.doc, |_| true), places]
        };
        let of_design = |d: &Design| d.pages.iter().map(|p| all(&p.1.doc, |_| true)).fold(0, u64::wrapping_add);
        Seen { board: board.map(of_board), schematic: design.map(of_design) }
    }

    /// For one point. `None` if that half of the design is not there to be looked at.
    pub fn on(&self, half: Half, only_places: bool) -> Option<String> {
        let own = match half {
            Half::Board => self.board?[usize::from(only_places)],
            Half::Schematic => self.schematic?,
        };
        Some(format!("{own:016x}"))
    }
}
