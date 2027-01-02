//! What a board is made of, kept as long as the board stays as it is. To find it, the whole file has to be gone
//! through, and the window asks for it several times in each picture.

use ecad_board::Board;
use ecad_geom::Nm;
use ecad_metal::Metal;
use ecad_space::Look;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Weak};

pub(crate) struct Known {
    /// How many copper layers it has.
    pub copper: usize,
    /// Its metal and the colour of its mask, if it is on aluminium.
    pub metal: Option<(Metal, String)>,
    /// Material and thickness of what is between the copper layers, from the front to the back.
    pub between: Vec<(String, Nm)>,
    pub look: Look,
}

impl Known {
    fn of(board: &Board) -> Known {
        let mask = || ecad_metal::mask(board).unwrap_or_else(|| "White".to_owned());
        Known {
            copper: crate::layers::count(board),
            metal: Metal::of(board).map(|m| (m, mask())),
            between: ecad_fab::between_copper(board),
            look: Look::new(board),
        }
    }
}

thread_local! {
    /// A board that is changed while somebody points at it weakly becomes another one, so none of these gets old.
    static KNOWN: RefCell<Vec<(Weak<Board>, Rc<Known>)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn known(board: &Arc<Board>) -> Rc<Known> {
    KNOWN.with_borrow_mut(|all| {
        all.retain(|(b, _)| b.strong_count() > 0);
        if let Some((_, known)) = all.iter().find(|(b, _)| std::ptr::eq(b.as_ptr(), Arc::as_ptr(board))) {
            return known.clone();
        }
        let known = Rc::new(Known::of(board));
        all.push((Arc::downgrade(board), known.clone()));
        known
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_board_is_looked_at_again() {
        let text = |layers: &str| format!("(kicad_pcb (version 20240108) (layers (0 \"F.Cu\" signal) {layers} (31 \"B.Cu\" signal)))");
        let mut board = Arc::new(Board::parse(&text("")).unwrap());
        assert_eq!(known(&board).copper, 2);
        assert!(Rc::ptr_eq(&known(&board), &known(&board)));
        *Arc::make_mut(&mut board) = Board::parse(&text("(1 \"In1.Cu\" signal) (2 \"In2.Cu\" signal)")).unwrap();
        assert_eq!(known(&board).copper, 4);
    }
}
