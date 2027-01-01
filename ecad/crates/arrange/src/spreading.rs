//! Spreads equal parts of a board that is there already: at once, without a search, so that a picture can follow the
//! hand. All other parts stay where they are; who is in the way then is told.

use crate::pattern::{Spread, others_on, spread_one, wanted_of};
use ecad_board::{Board, Edit, EditError, Footprint, Layer};
use ecad_geom::{Angle, Pt, pt};
use ecad_pattern::{Beam, Pattern, groups};
use ecad_poly::PolySet;
use ecad_roles::{Kind, Roles};
use ecad_sexpr::NodeId;
use ecad_shape::closed::{board_area, courtyard};
use std::collections::HashSet;

/// The name of areas that take the heat of lights away. They are made anew for each layout.
pub use ecad_autoroute::HEAT_AREA as HEAT;

/// Where the parts of patterns are to go on a board.
#[derive(Clone, Debug)]
pub struct Spreading {
    pub spreads: Vec<Spread>,
    /// Each part with its new place and angle.
    pub moves: Vec<(NodeId, Pt, Angle)>,
    /// Parts outside the patterns that would lie under one of theirs.
    pub in_way: Vec<NodeId>,
    /// What drives the lights of a lamp, with the places that fit theirs. Empty before [`Spreading::with_drivers`].
    pub drivers: Vec<(NodeId, Pt, Angle)>,
    /// What stands in the field of its parts afterwards, if somebody chose the parts or the pattern.
    words: Option<String>,
}

/// The patterns that a board has: those that people asked for, or the lights of a lamp. With places as they are now,
/// not as they should be.
pub fn as_it_is(board: &Board) -> Vec<Spread> {
    let roles = Roles::of(board);
    groups(board, &roles, &|_| false).into_iter().map(|g| Spread::as_it_is(board, &g)).collect()
}

/// Works out new places. Without `parts` it takes the patterns that are there, and without a `pattern` what each says.
pub fn spread_anew(board: &Board, parts: Option<&HashSet<NodeId>>, pattern: Option<&Pattern>) -> Result<Spreading, String> {
    const CURVES: i32 = 5000;
    let roles = Roles::of(board);
    let area = board_area(board, CURVES);
    if !area.is_good {
        return Err("The board needs an edge first, as the pattern goes by it".into());
    }
    let mut all = groups(board, &roles, &|f| parts.is_some_and(|p| !p.contains(&f.node)));
    if let Some(parts) = parts {
        // Whatever they say themselves, these belong together now.
        let own: Vec<usize> = (0..board.footprints.len()).filter(|&i| parts.contains(&board.footprints[i].node)).collect();
        let Some(&first) = own.first() else { return Err("No part is chosen".into()) };
        let kind = board.footprints[first].lib_id.clone();
        if own.iter().any(|&i| board.footprints[i].lib_id != kind) {
            return Err("Parts of one pattern have to be alike; choose only equal ones".into());
        }
        let said = all.first().map(|g| g.pattern.clone()).unwrap_or_default();
        all = vec![ecad_pattern::group(board, &roles, &own, said, true)];
    }
    if all.is_empty() {
        return Err("No parts are spread evenly here. Name them, such as D1 to D12, or give them the field Pattern".into());
    }
    if let Some(p) = pattern {
        if parts.is_none() && all.len() > 1 {
            return Err(format!("There are {} patterns here; name the parts of the one you mean", all.len()));
        }
        all[0].pattern = p.clone();
    }
    let mut out = Spreading { spreads: Vec::new(), moves: Vec::new(), in_way: Vec::new(), drivers: Vec::new(), words: None };
    let mut covered = PolySet::new();
    let members: HashSet<usize> = all.iter().flat_map(|g| g.parts.iter().copied()).collect();
    for g in all {
        let room = others_on(board, &roles, &members);
        let wanted = wanted_of(board, g);
        let Some((spread, places)) = spread_one(board, &wanted, &area.area, room) else {
            return Err("The parts have no room for this pattern on the board; make the steps smaller or the board larger".into());
        };
        for (&i, (to, angle)) in wanted.parts().iter().zip(&places) {
            let f = &board.footprints[i];
            let by = angle.0 - f.transform.rotate.0;
            let mut yard = yard(f);
            let from = f.transform.translate;
            yard.shift(pt(-from.x, -from.y));
            yard.rotate(Angle(by));
            yard.shift(*to);
            covered.polygons.extend(yard.polygons);
            out.moves.push((f.node, *to, *angle));
        }
        out.spreads.push(spread);
    }
    let is_free = |i: &usize| !members.contains(i) && roles.parts[*i].kind != Kind::MountingHole;
    let hits = |i: &usize| {
        let mut own = yard(&board.footprints[*i]);
        own.intersect(&covered);
        !own.is_empty()
    };
    out.in_way = (0..board.footprints.len()).filter(is_free).filter(hits).map(|i| board.footprints[i].node).collect();
    if parts.is_some() || pattern.is_some() {
        // What was open stays open, so that it fits again on another board or with more parts.
        let kind = out.spreads[0].pattern.kind.clone();
        let words = match pattern {
            // Rings that were counted for more or fewer parts than there are.
            Some(p) if p.places().is_some_and(|n| n != out.moves.len()) && matches!(kind, ecad_pattern::Kind::Rings(_)) => Pattern { kind, ..p.clone() },
            Some(p) => p.clone(),
            None => Pattern { kind, ..Pattern::default() },
        };
        out.words = Some(words.to_string());
    }
    Ok(out)
}

/// All parts of the pattern that these `new` ones belong to, as they are like those that are in it, and how many are new.
pub fn joins(board: &Board, new: &HashSet<NodeId>) -> Option<(HashSet<NodeId>, usize)> {
    as_it_is(board).into_iter().find_map(|s| {
        let old: HashSet<NodeId> = s.parts.into_iter().filter(|n| !new.contains(n)).collect();
        let like = board.footprints.iter().find(|f| old.contains(&f.node))?;
        let is_alike = |f: &&Footprint| new.contains(&f.node) && f.lib_id == like.lib_id && f.side == like.side && f.value() == like.value();
        let fresh: Vec<NodeId> = board.footprints.iter().filter(is_alike).map(|f| f.node).collect();
        // One alone is a light that has been there before.
        (old.len() > 1 && !fresh.is_empty()).then(|| (old.into_iter().chain(fresh.iter().copied()).collect(), fresh.len()))
    })
}

/// Another place for parts that would lie under a pattern, on the board that has it already. `None` if there is none.
pub fn make_way(board: &Board, in_way: &[NodeId]) -> Option<crate::Proposal> {
    let only: HashSet<NodeId> = in_way.iter().copied().collect();
    let options = crate::Options { only: Some(only), move_connectors: true, count: 1, ..crate::Options::default() };
    crate::arrange(board, Roles::of(board), &options, &|_| true).into_iter().next().filter(|p| p.no_room.is_empty())
}

/// The room that a part needs on its side.
fn yard(f: &Footprint) -> PolySet {
    let area = courtyard(f, if f.side == Layer::B_CU { Layer::B_COURTYARD } else { Layer::F_COURTYARD }).area;
    if !area.is_empty() {
        return area;
    }
    // Nobody drew one, so its pads count.
    let mut out = PolySet::new();
    for p in &f.pads {
        let half = p.stack.on(f.side).size;
        let half = pt(half.x / 2, half.y / 2);
        let corners = [pt(-half.x, -half.y), pt(half.x, -half.y), half, pt(-half.x, half.y)];
        out.append(PolySet::from(corners.map(|c| c.rotated(p.angle) + p.position).to_vec()));
    }
    out
}

impl Spreading {
    /// Gives the drivers of a lamp new places too, as those they have belong to the old pattern. This searches for a while.
    pub fn with_drivers(mut self, board: &Board) -> Result<Spreading, EditError> {
        if self.is_change(board) {
            let mut new = board.clone();
            new.edit("Pattern", |e| self.apply(e))?;
            self.drivers = crate::pattern::drivers(&new, &self.moves.iter().map(|m| m.0).collect(), &self.in_way);
            self.in_way.retain(|n| !self.drivers.iter().any(|d| d.0 == *n));
        }
        Ok(self)
    }

    /// How the light of the parts falls on a wall so many millimetres away: the darkest place compared with the brightest.
    pub fn light(&self, beam: Beam, away: f64) -> f64 {
        let all: Vec<_> = self.spreads.iter().flat_map(|s| s.spots.iter().map(|s| s.at)).collect();
        beam.spread(&all, away)
    }

    /// Whether any part gets another place.
    pub fn is_change(&self, board: &Board) -> bool {
        self.moves.iter().any(|m| is_change(board, m))
    }

    /// The tracks and vias that hang on parts which move. They have to be laid anew.
    pub fn old_tracks(&self, board: &Board) -> Vec<NodeId> {
        let moved: HashSet<NodeId> = self.moves.iter().chain(&self.drivers).filter(|m| is_change(board, m)).map(|m| m.0).collect();
        let nets: HashSet<_> = board.footprints.iter().filter(|f| moved.contains(&f.node)).flat_map(|f| f.pads.iter().map(|p| p.net)).collect();
        let tracks = board.tracks.iter().filter(|t| nets.contains(&t.net)).map(|t| t.node);
        let heat = board.zones.iter().filter(|z| z.keepout.is_none() && z.name == HEAT).map(|z| z.node);
        let heat = heat.filter(|_| !moved.is_empty());
        tracks.chain(board.vias.iter().filter(|v| nets.contains(&v.net)).map(|v| v.node)).chain(heat).collect()
    }

    /// Moves the parts, takes their old tracks away and notes the pattern in them, as one step.
    pub fn apply(&self, e: &mut Edit) -> Result<(), EditError> {
        let old = self.old_tracks(e.board());
        e.delete(&old)?;
        for (m @ (node, to, angle), is_driver) in self.moves.iter().map(|m| (m, false)).chain(self.drivers.iter().map(|m| (m, true))) {
            if let Some(words) = self.words.as_ref().filter(|_| !is_driver) {
                e.set_field(*node, ecad_pattern::FIELD, words)?;
            }
            let Some(f) = e.board().footprints.iter().find(|f| f.node == *node) else { continue };
            if !is_change(e.board(), m) {
                continue;
            }
            let (from, by) = (f.transform.translate, Angle(angle.0 - f.transform.rotate.0).normalized());
            if by.0 != 0.0 {
                e.rotate(&[*node], from, by)?;
            }
            e.translate(&[*node], pt(to.x - from.x, to.y - from.y))?;
        }
        Ok(())
    }
}

fn is_change(board: &Board, (node, to, angle): &(NodeId, Pt, Angle)) -> bool {
    let f = board.footprints.iter().find(|f| f.node == *node);
    // A hair is no move: the places were rounded, and the tracks still fit.
    let by = |f: &Footprint| (Angle(angle.0 - f.transform.rotate.0).normalized().0 + 180.0).rem_euclid(360.0) - 180.0;
    f.is_some_and(|f| f.transform.translate.distance(*to) > 10_000.0 || by(f).abs() > 0.1)
}
