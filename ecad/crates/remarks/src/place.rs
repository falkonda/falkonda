//! Where a remark is. It goes along with the part it was put on.

use ecad_board::{Board, Footprint, Layer};
use ecad_geom::Pt;
use ecad_schematic::{Design, Page, Symbol};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Half {
    Schematic,
    Board,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Where {
    Front,
    Back,
    /// The file of the page, seen from the folder of the project, with `/` between folders.
    Page(String),
}

/// The part a remark was put on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct On {
    pub id: String,
    /// What it was called then.
    pub name: String,
    /// From its middle, as if it stood upright.
    pub off: Pt,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    pub on: Where,
    /// Where it was when it was made.
    pub at: Pt,
    pub with: Option<On>,
}

/// Where a remark is now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stands {
    pub on: Where,
    pub at: Pt,
    /// What its part is called now.
    pub part: Option<String>,
    /// The part was taken away since. The place is the old one.
    pub is_gone: bool,
}

impl Place {
    pub fn half(&self) -> Half {
        if matches!(self.on, Where::Page(_)) { Half::Schematic } else { Half::Board }
    }

    fn still(&self, is_gone: bool) -> Stands {
        Stands { on: self.on.clone(), at: self.at, part: None, is_gone }
    }
}

fn side(f: &Footprint) -> Where {
    if f.side == Layer::B_CU { Where::Back } else { Where::Front }
}

/// A place on the board, and on this part.
pub fn on_board(board: &Board, at: Pt, is_back: bool, part: Option<&Footprint>) -> Place {
    let with = part.and_then(|f| {
        let off = f.transform.invert(at);
        Some(On { id: board.id_of(f.node)?.to_owned(), name: f.reference().to_owned(), off })
    });
    let on = match part.filter(|_| with.is_some()) {
        Some(f) => side(f),
        None if is_back => Where::Back,
        None => Where::Front,
    };
    Place { on, at, with }
}

/// The name of a page's file as it goes into the remarks.
fn page_name(design: &Design, page: usize) -> String {
    let file = &design.pages[page].0;
    let folder = design.sheets.first().and_then(|s| design.pages[s.page].0.parent()).unwrap_or(Path::new(""));
    file.strip_prefix(folder).unwrap_or(file).to_string_lossy().replace('\\', "/")
}

/// A place on a page, an index into the pages of the design, and on this symbol there.
pub fn on_page(design: &Design, page: usize, at: Pt, symbol: Option<&Symbol>) -> Place {
    let name = |s: &Symbol| s.field("Reference").unwrap_or_default().to_owned();
    let with = symbol.filter(|s| !s.uuid.is_empty()).map(|s| On { id: s.uuid.clone(), name: name(s), off: at - s.at });
    Place { on: Where::Page(page_name(design, page)), at, with }
}

/// Finds a place in the design as it is now. `None` if its half of the design is not there, or its page.
pub fn stands(place: &Place, board: Option<&Board>, design: Option<&Design>) -> Option<Stands> {
    let Where::Page(name) = &place.on else {
        let board = board?;
        let Some(on) = &place.with else { return Some(place.still(false)) };
        let Some(f) = board.footprints.iter().find(|f| board.id_of(f.node) == Some(&on.id)) else {
            return Some(place.still(true));
        };
        let at = f.transform.apply(on.off);
        return Some(Stands { on: side(f), at, part: Some(f.reference().to_owned()), is_gone: false });
    };
    let design = design?;
    let find = |page: &Page, on: &On| page.symbols.iter().find(|s| s.uuid == on.id).map(|s| s.at + on.off);
    let called = |on: &On| {
        let own = design.parts.iter().find(|p| design.symbol(p).uuid == on.id);
        own.map_or(on.name.clone(), |p| p.reference.clone())
    };
    let own = (0..design.pages.len()).find(|p| page_name(design, *p) == *name);
    let Some(on) = &place.with else { return own.map(|_| place.still(false)) };
    // It may have been moved to another page.
    let first = own.into_iter().chain((0..design.pages.len()).filter(|p| Some(*p) != own));
    let found = first.into_iter().find_map(|p| Some((p, find(&design.pages[p].1, on)?)));
    match found {
        Some((page, at)) => {
            Some(Stands { on: Where::Page(page_name(design, page)), at, part: Some(called(on)), is_gone: false })
        }
        None => own.map(|_| place.still(true)),
    }
}

impl Where {
    /// The page of the design with this file.
    pub fn page(&self, design: &Design) -> Option<usize> {
        let Where::Page(name) = self else { return None };
        (0..design.pages.len()).find(|p| page_name(design, *p) == *name)
    }
}
