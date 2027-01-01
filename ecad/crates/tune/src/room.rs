//! Lays single tracks anew that are too short and have no room beside them for shapes. The router then looks for a way that has
//! it, around all that is there.

use crate::{Ask, Done, LABEL, Options, Told, tune};
use ecad_autoroute::{route_as_wished, wishes::Wishes};
use ecad_board::{Board, EditError, NetId};
use ecad_compute::{Choice, Compute, Watch};
use ecad_connect::settle_nets;
use ecad_route::SavedShape;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::HashSet;

/// So much room in millimetres is looked for, one after the other.
const ROOMS: [f64; 3] = [1.6, 1.0, 0.6];
/// Up to so many are tried each one alone.
const FEW: usize = 8;

fn is_bad(t: &Told) -> bool {
    !t.want.is_open && !t.is_good()
}

fn count_bad(done: &Done) -> usize {
    done.all.iter().filter(|t| is_bad(t)).count()
}

/// The nets that alone make a connection too short. Lines of pairs belong together, and have to stay so.
fn too_short(done: &Done, may_move: &HashSet<NetId>) -> HashSet<NetId> {
    let bad = done.all.iter().filter(|t| is_bad(t) && t.length < t.want.least && t.want.partner.is_none());
    bad.flat_map(|t| t.want.nets.iter().copied()).filter(|n| may_move.contains(n)).collect()
}

/// Tries to get right what is not right yet: all at once first, then each one alone if they are few. The board only changes if
/// more is right afterwards. It ends when `watch` is stopped.
pub fn look(board: &mut Board, mut done: Done, may_move: &HashSet<NetId>, options: &Options, watch: &Watch) -> Result<Done, EditError> {
    for room in ROOMS {
        let nets = too_short(&done, may_move);
        done = lay_and_tune(board, done, nets, room, options, watch)?;
    }
    let mut left: Vec<NetId> = too_short(&done, may_move).into_iter().collect();
    if left.len() > FEW {
        return Ok(done);
    }
    left.sort_unstable();
    for net in left {
        for room in ROOMS {
            if too_short(&done, may_move).contains(&net) {
                done = lay_and_tune(board, done, HashSet::from([net]), room, options, watch)?;
            }
        }
    }
    Ok(done)
}

/// One such try. Those that find no way with the others stay as they are.
fn lay_and_tune(board: &mut Board, done: Done, mut nets: HashSet<NetId>, room: f64, options: &Options, watch: &Watch) -> Result<Done, EditError> {
    while !nets.is_empty() && !watch.is_stopped() {
        let mut next = board.clone();
        let open = lay_anew(&mut next, &nets, room, watch)?;
        if open.is_empty() {
            let now = tune(&mut next, &Ask::Rules, options)?;
            if count_bad(&now) < count_bad(&done) {
                *board = next;
                return Ok(now);
            }
            break;
        }
        let count = nets.len();
        nets.retain(|n| !open.contains(n));
        // What is open may also be a plane that they cut.
        if nets.len() == count {
            break;
        }
    }
    Ok(done)
}

/// Lays the tracks of some nets anew with so much room beside them. Gives those that are not connected again.
fn lay_anew(board: &mut Board, nets: &HashSet<NetId>, room: f64, watch: &Watch) -> Result<HashSet<NetId>, EditError> {
    let is_own = |b: &Board, t: usize| nets.contains(&b.tracks[t].net);
    let shapes: Vec<SavedShape> = SavedShape::all(board).into_iter().filter(|s| s.tracks.iter().any(|&t| is_own(board, t))).collect();
    board.edit_along(LABEL, |e| {
        for s in &shapes {
            s.take_off(e)?;
        }
        Ok(())
    })?;
    settle_nets(board);
    let tracks = board.tracks.iter().filter(|t| nets.contains(&t.net) && !t.locked).map(|t| t.node);
    let vias = board.vias.iter().filter(|v| nets.contains(&v.net) && !v.locked).map(|v| v.node);
    let nodes: Vec<_> = tracks.chain(vias).collect();
    board.edit_along(LABEL, |e| e.delete(&nodes))?;
    let names: Vec<String> = nets.iter().map(|n| board.nets[n.0 as usize].clone()).collect();
    let mut wishes = Wishes::of(board).0;
    wishes.room = names.iter().map(|n| (n.clone(), room)).collect();
    wishes.only = names;
    (wishes.no_ground_vias, wishes.no_supply_areas) = (true, true);
    let rules = Rules::load(board, &Places::new(board));
    let found = route_as_wished(board, &rules, &wishes, &Compute::new(Choice::default()), &watch.quiet_part());
    if !found.open.is_empty() {
        return Ok(found.open.iter().map(|o| o.net).collect());
    }
    let names = board.nets.clone();
    board.edit_along(LABEL, |e| found.copper.store(e, &names))?;
    settle_nets(board);
    Ok(HashSet::new())
}
