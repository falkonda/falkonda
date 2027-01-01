//! Draws the filter that was chosen for a plug, or what protects it, into the schematic of its board.

use ecad_bench::conducted::{Entry, Filter, Spot as Place};
use ecad_bench::{Contact, Fix, FixKind, FixSpot, Plug, Role};
use ecad_blocks::before::{Job, Piece, Put, Spot, before, before_all};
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
    before(design, "Add an EMI filter", reference, &on(entry.net), &ground, &pieces.collect::<Vec<_>>())
}

/// Puts a circuit that protects at a plug into the schematic, in one step that can be undone.
pub fn add_protection(design: &mut Design, plug: &Plug, reference: &str, fix: &Fix) -> Result<Put, EditError> {
    let on = |fits: &dyn Fn(&Contact) -> bool| {
        let mut numbers: Vec<String> = plug.contacts.iter().filter(|c| fits(c)).map(|c| c.number.clone()).collect();
        numbers.sort();
        numbers.dedup();
        numbers
    };
    let pieces: Vec<Piece> = fix.bought.iter().map(|b| Piece {
        spot: match b.spot {
            FixSpot::In => Spot::Coil,
            FixSpot::Across => Spot::Behind,
            FixSpot::Back => Spot::Back,
            FixSpot::Over => Spot::Over,
            FixSpot::Gate => Spot::Gate,
            FixSpot::GateZener => Spot::GateZener,
            FixSpot::Off => Spot::Off,
            FixSpot::OffZener => Spot::OffZener,
            FixSpot::OffBase => Spot::OffBase,
            FixSpot::OffLine => Spot::OffLine,
        },
        symbol: b.symbol.to_owned(),
        value: b.value.clone(),
        footprint: b.footprint.to_owned(),
    }).collect();
    let (name, mark) = match fix.kind {
        FixKind::Line { .. } => ("LINE", "_IN"),
        FixKind::Limit { .. } => ("VOUT", "_OUT"),
        _ => ("VIN", "_IN"),
    };
    let jobs: Vec<Job> = fix.nets.iter().map(|net| Job { pins: on(&|c| c.net == *net), name: name.to_owned(), mark, pieces: pieces.clone() }).collect();
    // All grounds of a plug are one, or nothing could be said of it.
    let low = plug.contacts.iter().find(|c| c.role == Role::Ground).map(|c| c.net);
    before_all(design, "Protect a plug", reference, &on(&|c| Some(c.net) == low), &jobs)
}
