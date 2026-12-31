//! What designs call their parts and nets, to find out which schematic of Capture and which board of
//! Allegro belong together.

use crate::allegro::blocks::Block;
use crate::allegro::file::{File, Role};
use crate::capture::{Design, Scope};
use ecad_import::pair::Names;

/// The names in a schematic or a board. `None` if the file is something else.
pub fn names(data: &[u8]) -> Option<Names> {
    if let Some(design) = crate::open(data) {
        return design.settings.design.then(|| of_design(&design));
    }
    if !crate::allegro::is_one(data) {
        return None;
    }
    File::read(data).filter(|f| f.head.role != Role::Footprint).map(|f| of_board(&f))
}

fn of_board(file: &File) -> Names {
    let parts = file.all().filter_map(|(_, b)| match b {
        Block::Instance(i) => Some(file.string(i.reference)),
        _ => None,
    });
    let nets = file.all().filter_map(|(_, b)| match b {
        Block::Net(n) => Some(file.string(n.name)),
        _ => None,
    });
    Names::new(true, parts, nets)
}

fn of_design(design: &Design) -> Names {
    let (mut parts, mut nets) = (Vec::new(), Vec::new());
    add(&design.scope, &mut parts, &mut nets);
    if parts.iter().all(|p| p.trim().is_empty()) {
        let placed = design.folders.iter().flat_map(|f| &f.pages).flat_map(|p| &p.parts);
        parts.extend(placed.map(|p| p.reference.as_str()));
    }
    Names::new(false, parts, nets)
}

fn add<'a>(scope: &'a Scope, parts: &mut Vec<&'a str>, nets: &mut Vec<&'a str>) {
    parts.extend(scope.parts.values().map(|u| u.reference.as_str()));
    nets.extend(scope.nets.values().map(String::as_str));
    scope.blocks.iter().for_each(|b| add(&b.2, parts, nets));
}
