//! The paper around a model that can be turned.

use crate::sheet::{LARGE, LETTER, P2, PAPERS, Scale, Sheet, room};
use crate::{Drawing, SheetChange, facts, finished};
use ecad_board::Board;
use ecad_scene::Stand;

/// A sheet with room for the model, and the corners of that room in millimetres from the upper left corner.
pub fn for_model(board: &Board, name: &str, date: &str) -> (Drawing, [P2; 2]) {
    let paper = PAPERS[1];
    let area = room(paper.1);
    let about = facts::About::new(board, name, date);
    let mut s = Sheet::new(paper, "Board in 3D", &about, Scale::NONE, [1, 1], &SheetChange::default());
    let hints = [
        ("Click the picture, then turn it with the mouse.", LARGE),
        ("Works in Adobe Acrobat Reader. If it asks, allow 3D content.", LETTER),
        ("The list beside it hides parts, copper and print, and has five ready views.", LETTER),
        ("Other programs show the still picture only.", LETTER),
    ];
    let mut y = area.max[1] + 12.0;
    for (text, height) in hints {
        s.canvas.text(text, [area.min[0], y], Stand::left(height));
        y += height + 3.5;
    }
    (finished(s), [area.min, area.max])
}
