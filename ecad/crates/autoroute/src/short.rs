//! Vias that need not go through the whole board, for what has no way with those that do.

use ecad_say::{Said, say};
use crate::task::{Short, ViaSize, planned_via};
use crate::wishes::ShortVias;
use ecad_board::{Board, Layer, NetId, ViaKind};
use ecad_geom::{Pt, Rect};
use ecad_rules::{Item, Kind, NoShapes, Rules};
use ecad_stackup::{Pressing, short_vias};

/// The kinds that a router may use and where, for a [`Plan`](crate::wishes::Plan).
#[derive(Clone, Debug, Default)]
pub struct Allowed {
    pub kinds: Vec<Short>,
    /// Everywhere without a list.
    pub places: Option<Vec<Rect>>,
    pub most: Option<usize>,
}

impl Allowed {
    /// What can be made on this board, its rules allow and a person wants. Also says what is wrong with the wish.
    pub fn of(board: &Board, rules: &Rules, wish: &ShortVias) -> (Allowed, Vec<String>) {
        let (places, notes) = wish.places(board);
        if places.as_ref().is_some_and(Vec::is_empty) {
            return (Allowed::default(), notes);
        }
        let mut copper: Vec<Layer> = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect();
        copper.sort_by_key(|l| l.copper_depth());
        let place = |l: Layer| copper.iter().position(|c| *c == l);
        let setup = &rules.settings.setup;
        let kinds = short_vias(board).into_iter().filter_map(|v| {
            let layers = (place(v.top)?..=place(v.bottom)?).fold(0, |m, l| m | 1 << l);
            let is_laser = v.kind == ecad_board::ViaKind::Micro;
            let least = if is_laser { (setup.microvia_diameter, setup.microvia_drill) } else { (setup.via_diameter, setup.hole_size) };
            // The copper around the hole stays as wide if the hole has to be wider.
            let drill = v.drill.max(least.1);
            let width = (v.diameter - v.drill + drill).max(least.0).max(drill + 2 * setup.annular_width);
            Some(Short { layers, size: ViaSize { width: width as f64, drill: drill as f64 }, kind: v.kind })
        });
        let mut kinds: Vec<Short> = kinds.collect();
        if may_stack(board, rules) {
            let lasers: Vec<Short> = kinds.iter().copied().filter(|k| k.kind == ViaKind::Micro).collect();
            for (a, b) in lasers.iter().flat_map(|a| lasers.iter().map(move |b| (a, b))).filter(|(a, b)| a.layers << 1 == b.layers) {
                let size = ViaSize { width: a.size.width.max(b.size.width), drill: a.size.drill.max(b.size.drill) };
                kinds.push(Short { layers: a.layers | b.layers, size, kind: ViaKind::Micro });
            }
        }
        (Allowed { kinds, places, most: wish.most }, notes)
    }
}

/// Whether two laser holes may stand on top of each other. They have to be filled then, which older files cannot say.
fn may_stack(board: &Board, rules: &Rules) -> bool {
    let mut via = planned_via(board, Pt::default(), ViaSize { width: 250_000.0, drill: 100_000.0 }, NetId::NONE);
    via.kind = ViaKind::Micro;
    let limit = rules.on(board, &NoShapes).eval(Kind::MicroviaStackDepth, Item::Via(&via), None, Some(Layer::F_CU));
    board.version >= crate::KNOWS_FILLED && limit.and_then(|l| l.range.max).is_none_or(|most| most > 1)
}

/// What vias that end inside the board brought for a net.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gain {
    pub net: NetId,
    pub vias: usize,
    /// How many of its connections had no way without them. 0 if the net only made room for others, and for all
    /// if the whole board is too full for vias that all go through it.
    pub connections: u32,
}

/// Why a board that is routed has vias that end inside it, how many, and what they ask of the factory. `None` if it
/// got none.
pub fn told(board: &Board, gains: &[Gain]) -> Option<Said> {
    /// So many nets are named.
    const NAMED: usize = 4;
    let vias = gains.iter().map(|g| g.vias).sum::<usize>();
    if vias == 0 {
        return None;
    }
    let connections = gains.iter().map(|g| g.connections).sum::<u32>();
    let mut most: Vec<&Gain> = gains.iter().filter(|g| g.connections > 0).collect();
    most.sort_by_key(|g| (std::cmp::Reverse(g.connections), g.net));
    let mut names: Vec<Said> = most.iter().take(NAMED).map(|g| Said::name(board.nets[g.net.0 as usize].rsplit('/').next().unwrap_or_default().to_owned())).collect();
    if most.len() > NAMED {
        names.push(say!("others"));
    }
    let what = match connections {
        0 => say!("The board is too full for vias that all go through it"),
        n => say!("{n} connection has no room for vias through the whole board|{n} connections have no room for vias through the whole board"),
    };
    let what = if names.is_empty() { what } else { say!("{what} ({})", Said::join(names, ", ")) };
    let how = say!("{vias} via ends inside it|{vias} vias end inside it");
    let all = say!("{what}, so {how}");
    Some(match Pressing::of(board).says_with_price() {
        Some(factory) => all.then(factory, ". "),
        None => all,
    })
}

/// The same for a finished board of which nobody knows any more what each via brought.
pub fn told_of(board: &Board) -> Option<Said> {
    let vias = board.vias.iter().filter(|v| v.kind != ecad_board::ViaKind::Through).count();
    let factory = Pressing::of(board).says_with_price()?;
    let what = say!("{vias} via ends inside the board, where one through all of it had no room.|{vias} vias end inside the board, where one through all of it had no room.");
    Some(what.then(factory, " "))
}
