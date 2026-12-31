//! Switches teardrops on and off. Each pad and via says in the file whether it wants some, and the
//! project says it for the ends of tracks, and for pads and vias that come later.

use crate::{STYLES, are_made};
use ecad_board::{Board, Edit, EditError, Footprint, Pad, PadKind, PadShape, Via};
use ecad_geom::Nm;
use ecad_rules::{Settings, TeardropStyle, Teardrops};
use ecad_sexpr::{Doc, NodeId};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt;

/// What is to be other than before. What is `None` stays.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shape {
    pub curved: Option<bool>,
    /// Parts of the size of what the track leads to.
    pub length: Option<f64>,
    pub width: Option<f64>,
    /// 0 for no limit.
    pub longest: Option<Nm>,
    pub widest: Option<Nm>,
    /// Also where a zone joins the pad and the track.
    pub in_zones: Option<bool>,
}

impl Shape {
    fn give(&self, s: &mut TeardropStyle) {
        s.curved = self.curved.unwrap_or(s.curved);
        s.length_ratio = self.length.unwrap_or(s.length_ratio);
        s.width_ratio = self.width.unwrap_or(s.width_ratio);
        s.max_length = self.longest.unwrap_or(s.max_length);
        s.max_width = self.widest.unwrap_or(s.max_width);
        s.in_zones = self.in_zones.unwrap_or(s.in_zones);
    }
}

/// Which things a switch is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kinds {
    pub pads: bool,
    pub vias: bool,
    /// Where a track goes on as a wider one. Only for the whole board.
    pub track_ends: bool,
}

impl Kinds {
    pub const ALL: Kinds = Kinds { pads: true, vias: true, track_ends: true };
}

#[derive(Clone, Debug)]
pub struct Switch {
    pub on: bool,
    pub kinds: Kinds,
    pub shape: Shape,
    /// Pads, vias and footprints, or `None` for the whole board.
    pub only: Option<HashSet<NodeId>>,
}

impl Switch {
    pub fn board(on: bool) -> Switch {
        Switch { on, kinds: Kinds::ALL, shape: Shape::default(), only: None }
    }
}

/// How many are as wanted now, whether they were before or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Switched {
    pub pads: usize,
    pub vias: usize,
    /// Teardrops of an older program that went away, because new ones take their place.
    pub replaced: usize,
}

#[derive(Debug)]
pub enum Refused {
    /// The file cannot say it.
    Old,
    /// The board has teardrops of an older program. They could only go all at once.
    Drawn,
    Edit(EditError),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refused::Old => f.write_str(
                "this board is from KiCad 7 or older, whose files cannot say what wants teardrops. Save it once in a newer KiCad",
            ),
            Refused::Drawn => f.write_str(
                "the teardrops of this board were made by an older program. Switch them on for the whole board first, \
                 then new ones take their place",
            ),
            Refused::Edit(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Refused {}

impl From<EditError> for Refused {
    fn from(e: EditError) -> Refused {
        Refused::Edit(e)
    }
}

/// How many pads and vias want teardrops, of how many that can have some.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    pub pads: [usize; 2],
    pub vias: [usize; 2],
}

pub fn counts(board: &Board) -> Counts {
    let is_on = |n: NodeId| usize::from(is_on(&board.doc, n));
    let mut all = Counts::default();
    for p in board.footprints.iter().flat_map(|f| &f.pads).filter(|p| can_have(p)) {
        all.pads = [all.pads[0] + is_on(p.node), all.pads[1] + 1];
    }
    for v in &board.vias {
        all.vias = [all.vias[0] + is_on(v.node), all.vias[1] + 1];
    }
    all
}

/// Whether a pad or via wants teardrops.
pub fn is_on(doc: &Doc, item: NodeId) -> bool {
    TeardropStyle::of(doc, item).is_some_and(|s| s.enabled)
}

/// Whether tracks can end at a pad.
pub fn can_have(p: &Pad) -> bool {
    p.kind != PadKind::Mechanical && p.layers.iter().any(|l| l.is_copper())
}

/// Says for one pad or via whether it wants teardrops. It keeps its own shape, or else gets the usual one.
pub fn put(doc: &mut Doc, item: NodeId, on: bool, usual: &TeardropStyle, shape: &Shape, version: u32) -> Result<(), EditError> {
    let old = TeardropStyle::of(doc, item);
    // Nothing said means none, unless the project wants them everywhere.
    if old.is_none() && !on && !usual.enabled {
        return Ok(());
    }
    let mut new = old.clone().unwrap_or_else(|| usual.clone());
    new.enabled = on;
    shape.give(&mut new);
    if old.as_ref() == Some(&new) {
        return Ok(());
    }
    let new = doc.new_from_text(&new.text_in(version))?;
    match doc.find(item, "teardrops") {
        Some(place) => {
            doc.insert_after(place, new);
            doc.remove(item, place);
        }
        None => doc.append(item, new),
    }
    Ok(())
}

/// The same as a part of another change, for one pad or via.
pub fn one(edit: &mut Edit, item: NodeId, on: bool, usual: &Teardrops) -> Result<(), EditError> {
    let board = edit.board();
    let is_square = board.footprints.iter().flat_map(|f| &f.pads).any(|p| p.node == item && !is_round(p));
    let (usual, version) = (if is_square { &usual.rect } else { &usual.round }, board.version);
    edit.change(item, |doc| put(doc, item, on, usual, &Shape::default(), version))?
}

fn is_round(p: &Pad) -> bool {
    p.layers.iter().filter(|l| l.is_copper()).all(|l| matches!(p.stack.on(l).shape, PadShape::Circle))
}

/// The pads and vias that nobody has said anything about, if the project wants teardrops for new ones.
pub fn unsaid(board: &Board, settings: &Settings) -> Vec<(NodeId, TeardropStyle)> {
    let all = &settings.teardrops;
    if !all.round.enabled && !all.rect.enabled || !are_made(board) {
        return Vec::new();
    }
    let pads = board.footprints.iter().flat_map(|f| &f.pads).filter(|p| all.on_pads && can_have(p));
    let pads = pads.map(|p| (p.node, if is_round(p) { &all.round } else { &all.rect }));
    let all = pads.chain(board.vias.iter().filter(|_| all.on_vias).map(|v| (v.node, &all.round)));
    let all = all.filter(|(n, style)| style.enabled && board.doc.find(*n, "teardrops").is_none());
    all.map(|(n, style)| (n, style.clone())).collect()
}

/// Changes what the board and its project say, as one change. The copper follows with the next fill.
pub fn switch(board: &mut Board, wish: &Switch, label: &str) -> Result<Switched, Refused> {
    if board.version < STYLES {
        return Err(Refused::Old);
    }
    let is_drawn = !are_made(board);
    if is_drawn && wish.only.is_some() {
        return Err(Refused::Drawn);
    }
    let settings = Settings::of(board);
    let is_meant = |f: Option<&Footprint>, n: NodeId| {
        wish.only.as_ref().is_none_or(|all| all.contains(&n) || f.is_some_and(|f| all.contains(&f.node)))
    };
    let pads = board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p)));
    let pads = pads.filter(|(f, p)| wish.kinds.pads && can_have(p) && is_meant(Some(f), p.node));
    let mut todo: Vec<(NodeId, bool)> = pads.map(|(_, p)| (p.node, is_round(p))).collect();
    let mut done = Switched { pads: todo.len(), ..Switched::default() };
    let is_via = |v: &&Via| wish.kinds.vias && is_meant(None, v.node);
    todo.extend(board.vias.iter().filter(is_via).map(|v| (v.node, true)));
    done.vias = todo.len() - done.pads;

    let drawn = board.zones.iter().filter(|z| is_drawn && z.teardrop.is_some()).map(|z| z.node);
    let drawn: Vec<NodeId> = drawn.collect();
    done.replaced = drawn.len();

    let mut is_begun = false;
    if wish.only.is_none() {
        let now = board.beside_now().settings;
        let mut json: Value = now.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let old = json.clone();
        let mut all = settings.teardrops.clone();
        let was_on = |on: bool| on && (all.round.enabled || all.rect.enabled);
        let pads = if wish.kinds.pads { wish.on } else { was_on(all.on_pads) };
        let vias = if wish.kinds.vias { wish.on } else { was_on(all.on_vias) };
        // With none at all, everything is as in a new project.
        (all.on_pads, all.on_vias) = (pads || !vias, vias || !pads);
        (all.round.enabled, all.rect.enabled) = (pads || vias, pads);
        if wish.kinds.track_ends {
            all.track_ends.enabled = wish.on;
            wish.shape.give(&mut all.track_ends);
        }
        if wish.kinds.pads {
            wish.shape.give(&mut all.rect);
        }
        if wish.kinds.pads || wish.kinds.vias {
            wish.shape.give(&mut all.round);
        }
        if all != settings.teardrops {
            all.write(&mut json);
        }
        if json != old {
            board.set_beside(label, json.to_string());
            is_begun = true;
        }
    }
    let version = board.version;
    let usual = &settings.teardrops;
    let change = |edit: &mut Edit| {
        if !drawn.is_empty() {
            edit.delete(&drawn)?;
        }
        if is_drawn {
            edit.forget_old_teardrops();
        }
        for &(node, is_round) in &todo {
            let usual = if is_round { &usual.round } else { &usual.rect };
            edit.change(node, |doc| put(doc, node, wish.on, usual, &wish.shape, version))??;
        }
        Ok::<_, EditError>(())
    };
    if is_begun { board.edit_along(label, change)? } else { board.edit(label, change)? }
    Ok(done)
}
