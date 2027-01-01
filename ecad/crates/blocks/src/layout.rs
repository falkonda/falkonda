//! Finished layouts that belong to a page of the schematic: the board of the same name beside it, or the one that was
//! kept with the block that the page came from. A page that is taken into another project finds its layout by that.

use ecad_say::word;
use crate::shelf::Shelf;
use ecad_board::{Board, EditError, Layer};
use ecad_library::Libraries;
use ecad_repeat::{Fresh, Kept, Wish, lay_new};
use ecad_schematic::{Design, Page};
use ecad_sexpr::NodeId;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// The way that the parts of a sheet have on the board, `/uuid/uuid`. Empty for the first page.
pub(crate) fn way(design: &Design, sheet: usize) -> &str {
    let path = design.sheets[sheet].path.as_str();
    path.get(1..).and_then(|p| p.find('/')).map_or("", |at| &path[at + 1..])
}

/// Where the layout of a page is, if there is one.
fn file_of(path: &Path, page: &Page, shelf: Option<&Shelf>) -> Option<PathBuf> {
    let beside = path.with_extension("kicad_pcb");
    beside.is_file().then_some(beside).or_else(|| shelf?.layout_of(&page.uuid))
}

/// The layouts that are kept with the pages of a design, ready for its board.
#[derive(Default)]
pub struct Layouts {
    kept: Vec<Kept>,
    /// Pages without one, as the way and the name of each of their sheets. If one turns out to be a supply, its
    /// layout is worked out.
    without: Vec<(String, String)>,
}

impl Layouts {
    /// Those that this board may take over. `shelf` is where blocks are kept.
    pub fn of(design: &Design, board: &Path, shelf: Option<&Shelf>) -> Layouts {
        let mut pages: BTreeMap<usize, Vec<(String, String)>> = BTreeMap::new();
        for (i, s) in design.sheets.iter().enumerate() {
            let way = way(design, i);
            if !way.is_empty() {
                pages.entry(s.page).or_default().push((way.to_owned(), s.own_name.clone()));
            }
        }
        let mut out = Layouts::default();
        for (page, sheets) in pages {
            let (path, page) = &design.pages[page];
            let found = file_of(path, page, shelf).filter(|f| f != board).and_then(|f| Board::open(&f).ok());
            match found {
                Some(board) => {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    out.kept.push(Kept { name, board, sheets, is_worked_out: false });
                }
                None => out.without.extend(sheets),
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.without.is_empty()
    }

    /// How many copper layers a board needs at least so that none of their tracks is left out.
    pub fn layers(&self) -> usize {
        let needs = |k: &Kept| {
            let is_inner = |l: Layer| l.is_copper() && l != Layer::F_CU && l != Layer::B_CU;
            let all = k.board.layers.iter().filter(|l| l.layer.is_copper()).count();
            if k.board.tracks.iter().any(|t| is_inner(t.layer)) { all } else { 0 }
        };
        self.kept.iter().map(needs).max().unwrap_or(0)
    }

    /// Lets their footprints stand in for those that no library has.
    pub fn lend(&self, libraries: &mut Libraries) {
        for k in &self.kept {
            ecad_update::lend(libraries, &k.board);
        }
    }

    /// Lays out what an update brought to the board, as a part of that change. A sheet whose parts are all new lies
    /// like the same sheet elsewhere on the board if that is finished, and else like the layout that is kept with its
    /// page. That of a supply is worked out here if none is kept.
    pub fn lay_out(&self, board: &mut Board, new: &HashSet<NodeId>, wish: Wish) -> Result<Vec<Fresh>, EditError> {
        let mut kept = self.kept.clone();
        for (way, name) in &self.without {
            // Only a sheet that is new as a whole gets one.
            let own = ecad_repeat::on_sheet(board, way);
            if own.is_empty() || !own.iter().all(|&p| new.contains(&board.footprints[p].node)) {
                continue;
            }
            let Some(parts) = ecad_repeat::only_parts(board, way)? else { continue };
            if let Some(done) = crate::ready::lay::lay(&parts)? {
                kept.push(Kept { name: name.clone(), board: done, sheets: vec![(way.clone(), name.clone())], is_worked_out: true });
            }
        }
        lay_new(board, new, &kept, wish, word!("Update from schematic"))
    }
}
