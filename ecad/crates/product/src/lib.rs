//! Several boards that are one product: which plug goes into which, over which cable, and whether what meets there
//! belongs together. Each board stays a project of its own; a small file beside them says how they are joined.
//!
//! [`Product`] is that file, [`Member`] what has to be known of a board, [`Whole`] all of them joined, [`judge`]
//! what is wrong between them, [`suggest`] which plugs seem to belong together, [`cables`] what to order and build, [`plan`] the drawing of a cable.

mod branch;
mod bundle;
pub mod cables;
mod color;
pub mod family;
mod face;
mod file;
mod judge;
pub mod lay;
mod loose;
mod make;
pub mod meet;
mod member;
mod names;
pub mod plan;
mod suggest;
mod whole;
pub mod table;
pub mod trial;
pub mod warm;
pub mod wires;
pub mod workshop;
pub mod wireviz;

pub use branch::branch;
pub use bundle::{Bundle, Node, SHORTEST, Way};
pub use color::Color;
pub use face::{Face, face, in_order};
pub use loose::{Loose, LoosePlug, LooseShield, LooseWire, Tip};
pub use file::{By, Cable, ENDING, End, Link, Made, Product, Shield, Spot, USUAL_LENGTH, Used, is_product, nearby, place_for, product_of};
pub use judge::{Finding, Fix, Level, Place, judge};
pub use names::at_other_end;
pub use make::{Folder, make};
pub use member::{Member, Net, Pad, Part, Pin, Sort, Stands, is_contact};
pub use suggest::{Suggestion, how, join_sure, partners, suggest};
pub use warm::Warmth;
pub use whole::{At, Seen, Whole, Wire};

use std::path::Path;
use std::sync::Arc;

/// Reads all boards of a product that lies at `file`, those that several of its boards share only once.
pub fn members(product: &Product, file: &Path) -> Vec<Result<Arc<Member>, String>> {
    use rayon::prelude::*;
    let mut projects: Vec<&str> = product.boards.iter().map(|b| &*b.project).collect();
    projects.sort_unstable();
    projects.dedup();
    let read: Vec<Result<Arc<Member>, String>> = projects
        .par_iter()
        .map(|p| {
            let used = product.boards.iter().find(|b| b.project == **p).ok_or("no such board")?;
            Member::open(&Product::project_of(file, used)).map(Arc::new)
        })
        .collect();
    let place = |b: &Used| projects.binary_search(&&*b.project).unwrap_or(0);
    product.boards.iter().map(|b| read[place(b)].clone()).collect()
}
