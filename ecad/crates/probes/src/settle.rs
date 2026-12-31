//! Pours the areas around new spots and looks whether anything lost its connection. Two spots that do no harm alone
//! can cut an area together.

use crate::{On, Plan, Why, add};
use ecad_board::{Board, NetId};
use ecad_connect::Network;
use ecad_geom::Pt;
use ecad_shape::item::Outlines;
use std::collections::BTreeMap;

const ROUNDS: usize = 5;

/// Both ends of what is open once the areas are poured, by net.
fn open(mut board: Board) -> BTreeMap<NetId, Vec<[Pt; 2]>> {
    let new = ecad_fill::refill(board.clone());
    // Copper that can't be written stays as it was.
    let _ = board.edit("Fill zones", |e| new.store(e));
    let mut out: BTreeMap<NetId, Vec<[Pt; 2]>> = BTreeMap::new();
    for g in Network::new(&Outlines::without_rules(&board, crate::ERROR)).gaps() {
        out.entry(g.net).or_default().push(g.ends.map(|e| e.at));
    }
    out
}

/// Takes back spots that would leave something open.
pub(crate) fn settle(board: &Board, plan: &mut Plan) {
    if plan.new_spots() == 0 || board.zones.iter().all(|z| z.fills.is_empty()) {
        return;
    }
    let before = open(board.clone());
    for _ in 0..ROUNDS {
        let mut trial = board.clone();
        if add(&mut trial, plan).is_err() {
            return;
        }
        let after = open(trial);
        let mut bad: Vec<usize> = Vec::new();
        for (net, gaps) in after.iter().filter(|(n, g)| g.len() > before.get(n).map_or(0, Vec::len)) {
            for [a, b] in gaps {
                // What cut it is on the way, or beside it.
                let far = |p: Pt| (p - *a).vec().length() + (p - *b).vec().length();
                let others = plan.probes.iter().enumerate();
                let others = others.filter(|(i, p)| p.net != *net && matches!(p.on, On::New(_)) && !bad.contains(i));
                bad.extend(others.min_by(|x, y| far(x.1.at).total_cmp(&far(y.1.at))).map(|p| p.0));
            }
        }
        if bad.is_empty() {
            return;
        }
        bad.sort();
        for i in bad.into_iter().rev() {
            let gone = plan.probes.remove(i);
            let left = plan.probes.iter().filter(|p| p.net == gone.net).count();
            match plan.few.iter_mut().find(|f| f.0 == gone.net) {
                _ if left == 0 => {
                    plan.few.retain(|f| f.0 != gone.net);
                    plan.missed.push((gone.net, Why::Cuts));
                }
                Some(few) => few.1 = left,
                None => plan.few.push((gone.net, left, left + 1)),
            }
        }
    }
}
