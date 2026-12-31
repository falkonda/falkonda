//! A page for whoever puts the parts of a board on by hand: the board from both sides, the list beside it, and
//! what is done already. One file that every browser opens, without a network.
//!
//! Names come from the design, and a design can come from anywhere. So nothing of it is ever read as part of the page:
//! it lies there as data, the page writes it as plain text, and the browser is told to run this one script and
//! no other, by its sum.

mod path;
mod plan;
mod whole;

pub use plan::{Line, PadShape, Part, Plan, Side, Step, Variant};
pub use whole::Page;

use ecad_board::Board;

/// What is in every such page, so that one of ours can be told from other files.
pub const MARK: &str = "<meta name=\"generator\" content=\"Falkonda, page for soldering\">";

/// The page of a board. `date` is the day on which it is made.
pub fn page(board: &Board, name: &str, date: &str) -> String {
    write(&Plan::new(board, name, date))
}

pub fn write(plan: &Plan) -> String {
    let own = Page { body: include_str!("page.html"), style: include_str!("page.css"), script: include_str!("page.js"), mark: MARK };
    own.with(&plan.name, plan)
}
