//! Puts several boards on one sheet, the same or different ones, so that a factory makes them together and one breaks them apart.
//! The sheet is a board of its own, so everything that can be done with a board works with it too.
//!
//! The numbers are from what JLCPCB and PCBWay write about panels, read on 2026-12-28. Where each one is from
//! stands in `docs/notes/panels.md`.

mod copies;
mod list;
mod mixed;
mod pack;
mod piece;
mod plan;
mod settings;

pub use copies::for_the_mill;
pub use list::{ENDING, List, Other};
pub use plan::{Copy, Plan, Tab};
pub use settings::settings;

use ecad_say::{Said, say};
use ecad_board::Board;
use ecad_geom::{MM, Nm};

/// How the boards come apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    /// Straight grooves from edge to edge, along which the sheet breaks.
    Score,
    /// Gaps are milled between the boards, and small bridges with rows of holes hold them.
    Tabs,
    /// Nothing is cut. Lines are printed around the boards, along which one saws them apart.
    Uncut,
}

/// What a person wants. Everything that is left open is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Wish {
    /// How many boards beside each other, and how many below each other.
    pub across: Option<usize>,
    pub down: Option<usize>,
    pub cut: Option<Cut>,
    /// Strips along the edges that a machine can hold, with marks and holes for it.
    pub rails: Option<bool>,
}

/// Several boards on one sheet.
#[derive(Clone, Debug)]
pub struct Panel {
    pub board: Board,
    pub plan: Plan,
    /// Why it is as it is, and what to know when one orders it. Whole sentences.
    pub says: Vec<Said>,
}

/// More copies than this are refused, as nobody could look through them.
pub const MOST: usize = 400;

pub(crate) fn mm(v: Nm) -> f64 {
    f64::from(v) / f64::from(MM)
}

/// A size for people.
pub(crate) fn short(v: Nm) -> f64 {
    (mm(v) * 100.0).round() / 100.0
}

/// A board for a sheet with several different ones.
#[derive(Clone, Copy, Debug)]
pub struct Design<'a> {
    pub board: &'a Board,
    /// What people call it. No two on a sheet should have the same.
    pub name: &'a str,
    /// One if it is left open, or as many as fit if it is for all of them.
    pub count: Option<usize>,
    /// Whether it is turned by a quarter. Chosen if left open.
    pub turned: Option<bool>,
}

impl<'a> Design<'a> {
    pub fn new(board: &'a Board, name: &'a str) -> Design<'a> {
        Design { board, name, count: None, turned: None }
    }
}

/// Lays different boards on one sheet, or one that has a number or is turned. Rows and columns of the wish count only for a
/// single board that is left as it is. Says in words why it can't.
pub fn mixed(designs: &[Design], wish: &Wish) -> Result<Panel, Said> {
    let one = match designs {
        [] => return Err(say!("A panel needs a board")),
        [one] if one.count.is_none() && one.turned != Some(true) => return panel(one.board, wish),
        _ => designs,
    };
    let kinds = one.iter().map(|d| {
        let piece = piece::Piece::of(d.board).map_err(|e| if one.len() == 1 { e } else { say!("{}: {e}", d.name) })?;
        Ok(mixed::Kind { name: d.name.to_owned(), pieces: [piece.clone(), piece.turned()] })
    });
    let kinds: Vec<mixed::Kind> = kinds.collect::<Result<_, Said>>()?;
    let (plan, mut says) = mixed::plan(&kinds, designs, wish)?;
    let base = copies::base(designs);
    says.extend(mixed::differences(designs, base));
    let board = copies::lay(designs, base, &plan).map_err(|e| say!("The copies could not be made: {e}"))?;
    Ok(Panel { board, plan, says })
}

/// Lays out copies of a board. Says in words why it can't.
pub fn panel(board: &Board, wish: &Wish) -> Result<Panel, Said> {
    let piece = piece::Piece::of(board)?;
    let (plan, says) = plan::plan(&piece, wish)?;
    let board = copies::lay(&[Design::new(board, "")], 0, &plan).map_err(|e| say!("The copies could not be made: {e}"))?;
    Ok(Panel { board, plan, says })
}
