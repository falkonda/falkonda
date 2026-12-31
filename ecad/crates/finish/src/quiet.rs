//! Draws the filter that was chosen for a plug into the schematic of its board.

use ecad_bench::conducted::{Entry, Filter, Spot as Place};
use ecad_blocks::before::{Piece, Put, Spot, before};
use ecad_board::{Board, NetId};
use ecad_edit::EditError;
use ecad_roles::{NetKind, Roles};
use ecad_schematic::Design;

/// Puts a filter between the plug of an entry and what it feeds, in one step that can be undone.
pub fn add_emi_filter(
    design: &mut Design,
    board: &Board,
    roles: &Roles,
    entry: &Entry,
    filter: &Filter,
) -> Result<Put, EditError> {
    let pads = &board.footprints[entry.part as usize].pads;
    let on = |net: NetId| {
        let mut numbers: Vec<String> = pads.iter().filter(|p| p.net == net).map(|p| p.number.to_string()).collect();
        numbers.sort();
        numbers.dedup();
        numbers
    };
    // Of several grounds, the one that most of the board is on.
    let uses = |net: NetId| board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.net == net).count();
    let grounds = pads.iter().map(|p| p.net).filter(|n| roles.kind(*n) == NetKind::Ground);
    let ground = grounds.max_by_key(|n| uses(*n)).map_or(Vec::new(), on);
    let pieces = filter.bought(entry.volts).into_iter().map(|b| Piece {
        spot: match b.spot {
            Place::Choke => Spot::Choke,
            Place::First => Spot::First,
            Place::Coil => Spot::Coil,
            Place::Behind => Spot::Behind,
            Place::Resistor => Spot::Resistor,
        },
        symbol: b.symbol.to_owned(),
        value: b.value,
        footprint: b.footprint.to_owned(),
    });
    let reference = &roles.parts[entry.part as usize].reference;
    before(design, reference, &on(entry.net), &ground, &pieces.collect::<Vec<_>>())
}
