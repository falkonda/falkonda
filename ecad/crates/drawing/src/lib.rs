//! Drawings of a board on paper, made by themselves: one for the board house with sizes, layers and
//! holes, and one for each side with parts on it that shows where each of them goes.
//!
//! A person can move what is on them, take it off, and add views, sizes, notes, tables and whole sheets. What they
//! changed is kept beside the board ([`Changes`]), and everything else goes on to follow the board. [`edit`] has all
//! that can be done, for the window and for the command.
//!
//! Sheets, lines, letters and scales follow ISO 5457, 128, 3098 and 5455, sizes ISO 129, the title block ISO 7200.

mod added;
mod anchor;
mod bends;
mod changes;
pub mod edit;
mod facts;
mod model;
mod parts;
mod pen;
mod plate;
mod sheet;
mod size;
mod table;
mod views;

pub use added::{around_part, from_corner, measured, new_table, new_view, usual_scale};
pub use anchor::{Anchor, near_round};
pub use changes::{Added, Changes, ENDING, How, Own, SheetChange, Thing};
pub use plate::{Facts, Outline, View};
pub use sheet::{Area, P2, PAPERS, Piece, Scale, Sort, paper_of, room};
pub use size::{Measured, away, placing, value};
pub use views::Shows;

use ecad_board::{Board, Layer};
use ecad_paper::{Page, pdf, svg};
pub use model::for_model;
use ecad_scene::{Scene, Surface, TABLE, Word};
use pen::PALE;
use sheet::Sheet;
use std::sync::Arc;

/// Copper is grey, and all else black.
pub const INKS: [(Surface, [f32; 4]); 2] = [(PALE, [0.72, 0.72, 0.72, 1.0]), (TABLE, [0.0, 0.0, 0.0, 1.0])];

/// One sheet of paper.
#[derive(Clone)]
pub struct Drawing {
    /// `board`, `bends`, `front`, `back`, or `own 1` and so on.
    pub key: String,
    pub title: String,
    /// `A3` and so on.
    pub paper: &'static str,
    /// In millimetres.
    pub size: [f64; 2],
    pub scale: Scale,
    /// What lies on it and can be moved.
    pub pieces: Vec<Piece>,
    /// What a person took off, by its name and in words.
    pub hidden: Vec<(String, String)>,
    /// What can't be drawn as it was asked for.
    pub doubts: Vec<String>,
    pub scene: Scene,
    words: Vec<Word>,
}

/// The sheets that are made by themselves, by their names and in words.
pub fn usual_sheets(board: &Board) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![("board", "The board")];
    // How a board that bends is made comes before where its parts go.
    if !ecad_flex::Flex::of(board).is_none() {
        out.push(("bends", "Flexible parts"));
    }
    let sides = [(Layer::F_CU, ("front", "Parts on the front")), (Layer::B_CU, ("back", "Parts on the back"))];
    out.extend(sides.into_iter().filter(|(side, _)| parts::has_parts(board, *side)).map(|s| s.1));
    out
}

/// All drawings of a board, the one for the board house first, with what a person changed on them. `date` is as
/// `2026-12-28`.
pub fn drawings(board: &Board, name: &str, date: &str) -> Vec<Drawing> {
    // A sheet with several boards on it is not the one whose drawings were changed.
    let is_own = board.path.file_stem().is_some_and(|s| s.to_string_lossy() == name);
    let changes = if is_own { Changes::beside(&board.path) } else { Ok(Changes::default()) };
    let (changes, why) = changes.map_or_else(|e| (Changes::default(), Some(e)), |c| (c, None));
    let mut all = drawings_with(&Facts::new(board, name, date), &changes);
    if let (Some(first), Some(why)) = (all.first_mut(), why) {
        first.doubts.insert(0, format!("What you changed on the drawings can't be read: {why}"));
    }
    all
}

/// What on the drawings can't be drawn as a person asked for it, mostly as something on the board is gone. Costs nothing
/// where nobody changed them.
pub fn doubts(board: &Board) -> Vec<String> {
    let name = board.path.file_stem().unwrap_or_default().to_string_lossy();
    if name.is_empty() || !Changes::file(&board.path).exists() {
        return Vec::new();
    }
    let told = |d: Drawing| d.doubts.into_iter().map(move |why| format!("Drawing \u{201c}{}\u{201d}: {why}", d.title));
    drawings(board, &name, "").into_iter().flat_map(told).collect()
}

pub fn drawings_with(facts: &Facts, changes: &Changes) -> Vec<Drawing> {
    let all = Kept::default().drawings(facts, changes);
    all.into_iter().map(Arc::unwrap_or_clone).collect()
}

/// The names of the sheets there are, in their order.
fn keys(board: &Board, changes: &Changes) -> Vec<String> {
    let mut keys: Vec<String> = usual_sheets(board).into_iter().map(|s| s.0.to_owned()).collect();
    keys.retain(|k| changes.sheet(k).is_none_or(|s| !s.left_out));
    keys.extend(changes.sheets.iter().filter(|s| s.is_own()).map(|s| s.key.clone()));
    keys
}

fn change_of(changes: &Changes, key: &str) -> SheetChange {
    changes.sheet(key).cloned().unwrap_or(SheetChange { key: key.to_owned(), ..SheetChange::default() })
}

/// The sheets as they were drawn last, to draw only those again that are another way now.
#[derive(Default)]
pub struct Kept(Vec<(SheetChange, [usize; 2], Arc<Drawing>)>);

impl Kept {
    pub fn drawings(&mut self, facts: &Facts, changes: &Changes) -> Vec<Arc<Drawing>> {
        let keys = keys(facts.board, changes);
        let old = std::mem::take(&mut self.0);
        self.0 = std::thread::scope(|s| {
            let one = |(i, key): (usize, &String)| {
                let (change, number) = (change_of(changes, key), [i + 1, keys.len()]);
                match old.iter().find(|o| o.0 == change && o.1 == number) {
                    Some(o) => Ok(o.clone()),
                    None => Err(s.spawn(move || {
                        let drawing = Arc::new(one(facts, &change, number));
                        (change, number, drawing)
                    })),
                }
            };
            let begun: Vec<_> = keys.iter().enumerate().map(one).collect();
            // A fault in there is a fault here.
            begun.into_iter().map(|b| b.unwrap_or_else(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))).collect()
        });
        self.0.iter().map(|k| k.2.clone()).collect()
    }
}

/// Draws one sheet anew. The others stay as they are.
pub fn again(facts: &Facts, changes: &Changes, key: &str, number: [usize; 2]) -> Drawing {
    one(facts, &change_of(changes, key), number)
}

fn one(facts: &Facts, change: &SheetChange, number: [usize; 2]) -> Drawing {
    let mut sheet = match &*change.key {
        "board" => Some(plate::draw(facts, number, change)),
        "bends" => bends::draw(facts, number, change),
        "front" => Some(parts::draw(facts, Layer::F_CU, number, change)),
        "back" => Some(parts::draw(facts, Layer::B_CU, number, change)),
        _ => None,
    }
    .unwrap_or_else(|| empty(facts, number, change));
    added::draw(&mut sheet, facts);
    finished(sheet)
}

fn finished(sheet: Sheet) -> Drawing {
    let Sheet { key, canvas, title, paper, size, scale, pieces, hidden, doubts, .. } = sheet;
    let (scene, words) = canvas.finish();
    Drawing { key, title, paper, size, scale, pieces, hidden, doubts, scene, words }
}

/// A sheet of a person, on which only their own things are.
fn empty(facts: &Facts, number: [usize; 2], change: &SheetChange) -> Sheet {
    let paper = change.paper.as_deref().and_then(paper_of).unwrap_or(PAPERS[1]);
    let scale = change.added.iter().find_map(|a| match &a.what {
        Thing::View { of, scale, area, .. } => {
            Some(scale.unwrap_or_else(|| usual_scale(facts, Shows::parse(facts.board, of).unwrap_or(Shows::Board), *area, paper.1)))
        }
        _ => None,
    });
    Sheet::new(paper, "Drawing", &facts.about, scale.unwrap_or(Scale::ONE), number, change)
}

impl Drawing {
    /// Ready to be written.
    pub fn page(&self) -> Page<'_> {
        let [w, h] = self.size.map(|v| ecad_geom::round(v * 1e6));
        Page {
            scene: &self.scene,
            paints: INKS.to_vec(),
            paper: None,
            area: ecad_geom::Rect { min: ecad_geom::pt(0, 0), max: ecad_geom::pt(w, h) },
            scale: 1.0,
            flipped: false,
            title: self.title.clone(),
            depth: 0,
            words: self.words.clone(),
            links: Vec::new(),
            frame: None,
        }
    }

    pub fn svg(&self) -> String {
        svg(&self.page())
    }

    /// Everything that is written on it.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(|w| w.text.as_str())
    }

    pub fn piece(&self, id: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.id == id)
    }
}

/// One file with a page for each drawing.
pub fn as_pdf(all: &[Drawing]) -> Vec<u8> {
    pdf(&all.iter().map(Drawing::page).collect::<Vec<_>>())
}
