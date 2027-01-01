//! Gives lines the time that they lack, by making them longer or shorter.
//!
//! Each line may come earlier or later by what it has to spare, and no table of lengths is needed for that: the same
//! sum that tells red from green gives the lengths between which a line is good. Only what is red gets another length.
//! Where a line comes too late and can't be made shorter, its strobe or clock gets longer instead, and the lines beside
//! it only as far as they then need to.

use crate::budget::{Bus, Line, Options, Share, check};
use ecad_advice::Advisor;
use ecad_board::{Board, EditError, NetId};
use ecad_channel::Models;
use ecad_connect::settle_nets;
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_tune::{Ask, tune, wants};
use std::collections::{BTreeMap, HashMap, HashSet};

/// So often lengths are set and the time is worked out anew.
const ROUNDS: usize = 4;
/// What a repaired line should have to spare at least, in picoseconds, if there is so much.
const SPARE: f64 = 10.0;
/// How long a signal takes for a millimetre, in picoseconds. What it really takes shows in the next round.
const DELAY: f64 = 6.7;
const MM: f64 = 1e6;

/// What a repair did.
#[derive(Clone, Debug)]
pub struct Repaired {
    pub before: Vec<Bus>,
    pub after: Vec<Bus>,
    /// Lines that have another length now, with how much longer they are in millimetres.
    pub changed: Vec<(NetId, f64)>,
    /// Lines that are still bad, and why length doesn't help them.
    pub left: Vec<(NetId, String)>,
}

impl Repaired {
    pub fn has_changed(&self) -> bool {
        !self.changed.is_empty()
    }
}

/// By how much later a line may come, in picoseconds: at least and at most. Together for all ways that it goes.
#[derive(Clone, Copy, Debug)]
struct Room {
    least: f64,
    most: f64,
}

impl Room {
    fn of<'a>(ways: impl Iterator<Item = &'a Line>) -> Room {
        let all = Room { least: f64::NEG_INFINITY, most: f64::INFINITY };
        ways.fold(all, |r, l| Room { least: r.least.max(-l.left[1]), most: r.most.min(l.left[0]) })
    }

    fn is_good(self) -> bool {
        self.least <= 0.0 && self.most >= 0.0
    }

    /// How much is left at each side once it is repaired.
    fn spare(self) -> f64 {
        SPARE.min((self.most - self.least) / 2.0)
    }

    /// The least change that leaves something to spare, once its strobe comes later by `shift`.
    fn nearest(self, shift: f64) -> f64 {
        let spare = self.spare();
        if self.least > self.most {
            return shift + f64::midpoint(self.least, self.most);
        }
        // Who is good and stays so is left alone.
        if self.least + shift <= 0.0 && self.most + shift >= 0.0 {
            return 0.0;
        }
        0_f64.clamp(self.least + spare + shift, self.most - spare + shift)
    }
}

/// What is read with one strobe or clock.
struct Group {
    with: NetId,
    lines: BTreeMap<Vec<NetId>, Room>,
}

fn groups(buses: &[Bus]) -> Vec<Group> {
    let mut ways: BTreeMap<NetId, BTreeMap<Vec<NetId>, Vec<&Line>>> = BTreeMap::new();
    for l in buses.iter().flat_map(|b| &b.lines).filter(|l| !l.is_extra) {
        ways.entry(l.with).or_default().entry(l.nets.clone()).or_default().push(l);
    }
    let room = |(nets, ways): (Vec<NetId>, Vec<&Line>)| (nets, Room::of(ways.into_iter()));
    ways.into_iter().map(|(with, lines)| Group { with, lines: lines.into_iter().map(room).collect() }).collect()
}

/// The fewer the better: lines without enough time, and how much they lack.
fn harm(buses: &[Bus]) -> (usize, f64) {
    let bad = || buses.iter().flat_map(Bus::bad);
    (bad().count(), bad().map(|l| -l.spare()).sum())
}

fn is_better(a: (usize, f64), b: (usize, f64)) -> bool {
    a.0 < b.0 || a.0 == b.0 && a.1 < 0.9 * b.1
}

fn advisor(board: &Board, older: Option<&Advisor>) -> Advisor {
    let rules = Rules::load(board, &Places::new(board));
    match older {
        Some(a) => a.again(board, &rules),
        None => Advisor::new(board, &rules),
    }
}

/// How long the copper of each net is, in nanometres.
fn lengths(board: &Board, nets: &[NetId]) -> HashMap<NetId, i64> {
    let all = wants(board, &Ask::Nets { nets: nets.to_vec(), to: None });
    all.into_iter().filter(|w| !w.is_open).map(|w| (w.nets[0], w.length)).collect()
}

/// What is the same in all rounds.
struct Task<'a> {
    first: &'a Advisor,
    /// Only for the groups with bad lines.
    options: &'a Options,
    only: &'a [NetId],
    models: Option<&'a Models>,
    along: bool,
    told: &'a dyn Fn(usize),
}

impl Task<'_> {
    /// The best board of a few rounds. `trusts`: nobody looks whether teeth cut an area apart.
    fn rounds(&self, original: &Board, buses: &[Bus], trusts: bool) -> Result<((usize, f64), Board), EditError> {
        let partner = |net: NetId| self.first.intent.net(net).partner;
        let mut buses = buses.to_vec();
        let mut best = (harm(&buses), original.clone());
        let mut tried = original.clone();
        let mut has_changed = self.along;
        // Lines that could not be made shorter.
        let mut stuck: HashSet<NetId> = HashSet::new();
        for round in 0..ROUNDS {
            (self.told)(round);
            let all = groups(&buses);
            let nets: Vec<NetId> = all.iter().flat_map(|g| g.lines.keys().flatten().copied().chain([Some(g.with), partner(g.with)].into_iter().flatten())).collect();
            let long = lengths(&tried, &nets);
            let (goals, shorter) = goals(&all, &long, &stuck, self.only, partner);
            if goals.is_empty() {
                break;
            }
            let how = ecad_tune::Options { along: has_changed, trusts, ..Default::default() };
            let done = tune(&mut tried, &Ask::Each(goals.into_iter().collect()), &how)?;
            has_changed |= done.has_changed();
            let too_long = done.all.iter().filter(|t| t.length > t.want.most).map(|t| t.want.nets[0]);
            let new: Vec<NetId> = too_long.filter(|n| shorter.contains(n)).filter(|n| !stuck.contains(n)).collect();
            if !done.has_changed() && new.is_empty() {
                break;
            }
            stuck.extend(new);
            buses = check(&advisor(&tried, Some(self.first)), &tried, self.options, self.models);
            let harm = harm(&buses);
            if is_better(harm, best.0) {
                best = (harm, tried.clone());
            }
            if harm.0 == 0 {
                break;
            }
        }
        Ok(best)
    }
}

/// Repairs those of the lines that have too little time, or only some of them. The board stays as it was if that does
/// not help. It is one step to undo. `told` hears which round has begun.
pub fn repair(board: &mut Board, options: &Options, only: &[NetId], models: Option<&Models>, along: bool, told: impl Fn(usize)) -> Result<Repaired, EditError> {
    settle_nets(board);
    let first = advisor(board, None);
    let before = check(&first, board, options, models);
    let nobody = |before: Vec<Bus>| Repaired { after: before.clone(), before, changed: Vec::new(), left: Vec::new() };
    let is_asked = |l: &Line| only.is_empty() || l.nets.iter().any(|n| only.contains(n));
    let bad_groups: HashSet<NetId> = before.iter().flat_map(Bus::bad).filter(|l| is_asked(l)).map(|l| l.with).collect();
    if bad_groups.is_empty() {
        return Ok(nobody(before));
    }
    let original = board.clone();
    let of_groups = Options { only: Some(bad_groups.clone()), ..options.clone() };
    let mut buses: Vec<Bus> = before.clone();
    buses.iter_mut().for_each(|b| b.lines.retain(|l| bad_groups.contains(&l.with)));
    let task = Task { first: &first, options: &of_groups, only, models, along, told: &told };
    let mut best = task.rounds(&original, &buses, true)?;
    // That seldom happens, and to look for it in each round takes most of the time.
    if is_better(best.0, harm(&buses)) && ecad_tune::is_cut(&best.1, &original) {
        best = task.rounds(&original, &buses, false)?;
    }
    let after = check(&advisor(&best.1, Some(&first)), &best.1, options, models);
    let is_worth = is_better(harm(&after), harm(&before));
    let after = if is_worth { after } else { before.clone() };
    let mut changed = Vec::new();
    if is_worth {
        let all: Vec<NetId> = (0..board.nets.len() as u32).map(NetId).collect();
        let [old, new] = [&original, &best.1].map(|b| lengths(b, &all));
        changed = new.iter().filter_map(|(n, l)| Some((*n, (l - old.get(n)?) as f64 / MM))).filter(|c| c.1.abs() > 0.01).collect();
        changed.sort_by_key(|c| c.0);
        *board = best.1;
    }
    let mut left: Vec<(NetId, String)> = Vec::new();
    for l in after.iter().flat_map(Bus::bad).filter(|l| is_asked(l)) {
        if !left.iter().any(|k| k.0 == l.nets[0]) {
            left.push((l.nets[0], why(l, board)));
        }
    }
    Ok(Repaired { before, after, changed, left })
}

/// Lengths between which each net is good, with the best one in the middle. Also those that have to get shorter.
fn goals(
    all: &[Group],
    long: &HashMap<NetId, i64>,
    stuck: &HashSet<NetId>,
    only: &[NetId],
    partner: impl Fn(NetId) -> Option<NetId>,
) -> (BTreeMap<NetId, [i64; 3]>, Vec<NetId>) {
    // Of a line with a resistor in the way, the longer end takes it.
    let main = |nets: &[NetId]| nets.iter().copied().filter_map(|n| Some((*long.get(&n)?, n))).max().map(|m| m.1);
    let (mut goals, mut shorter) = (BTreeMap::new(), Vec::new());
    for g in all {
        let is_fixed = |nets: &[NetId]| main(nets).is_none_or(|n| stuck.contains(&n));
        let late = g.lines.iter().filter(|(nets, room)| is_fixed(nets) && room.most < 0.0 && room.most >= room.least && is_asked_line(nets, only));
        let shift = late.map(|(_, room)| -room.most + room.spare()).fold(0.0, f64::max);
        for (nets, room) in &g.lines {
            let Some(net) = main(nets) else { continue };
            if shift == 0.0 && (room.is_good() || !is_asked_line(nets, only)) {
                continue;
            }
            let by = room.nearest(shift);
            if by == 0.0 || by < 0.0 && stuck.contains(&net) {
                continue;
            }
            let at = |ps: f64| long[&net] + (ps / DELAY * MM) as i64;
            // Half of what is to spare at each side is for what the next round finds.
            let near = ((room.most - room.least) / 4.0).clamp(1.0, SPARE / 2.0);
            goals.insert(net, [at(by - near), at(by), at(by + near)]);
            if by < 0.0 {
                shorter.push(net);
            }
        }
        if shift > 0.0 {
            for net in [Some(g.with), partner(g.with)].into_iter().flatten() {
                let Some(&now) = long.get(&net) else { continue };
                let to = now + (shift / DELAY * MM) as i64;
                goals.insert(net, [to - 100_000, to, to + 100_000]);
            }
        }
    }
    (goals, shorter)
}

fn is_asked_line(nets: &[NetId], only: &[NetId]) -> bool {
    only.is_empty() || nets.iter().any(|n| only.contains(n))
}

/// Why another length does not help a line.
fn why(l: &Line, board: &Board) -> String {
    if l.left[0] + l.left[1] >= 0.0 {
        return match l.is_late() {
            true => format!("it comes {:.0} ps too late, and no shorter way is free. Take it off and route it before the lines around it", -l.spare()),
            false => format!("it comes {:.0} ps too early, and there is no room for teeth beside it", -l.spare()),
        };
    }
    let worst = [Share::Echoes, Share::Neighbours].into_iter().min_by(|a, b| l.share(*a).total_cmp(&l.share(*b)));
    let name = |n: NetId| board.nets[n.0 as usize].trim_start_matches('/');
    match (worst, l.loudest) {
        (Some(Share::Neighbours), Some((net, _))) if l.share(Share::Neighbours) < -10.0 => {
            format!("{} runs too close beside it, so lay one of them further away", name(net))
        }
        (Some(Share::Echoes), _) if l.share(Share::Echoes) < -10.0 => {
            "echoes take too much: it needs a resistor at its end, or shorter branches on the way".to_owned()
        }
        _ => "the chips leave too little time at this speed, so choose a slower one".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_as_much_as_needed() {
        let room = Room { least: -40.0, most: 60.0 };
        assert!(room.is_good());
        assert_eq!(room.nearest(0.0), 0.0);
        // The strobe comes 100 ps later, so a line that may be 40 ps early has to follow.
        assert_eq!(room.nearest(100.0), 70.0);
        let late = Room { least: -90.0, most: -30.0 };
        assert_eq!(late.nearest(0.0), -40.0);
        let early = Room { least: 30.0, most: 32.0 };
        assert_eq!(early.nearest(0.0), 31.0);
        assert_eq!(Room { least: 10.0, most: -10.0 }.nearest(0.0), 0.0);
    }

    #[test]
    fn what_cant_get_shorter_waits_for_its_strobe() {
        let [strobe, other, late, good, tight] = [1, 2, 3, 4, 5].map(NetId);
        let room = |least, most| Room { least, most };
        let lines = [(late, room(-200.0, -67.0)), (good, room(-90.0, 90.0)), (tight, room(-10.0, 20.0))];
        let all = [Group { with: strobe, lines: lines.into_iter().map(|(n, r)| (vec![n], r)).collect() }];
        let long: HashMap<NetId, i64> = [strobe, other, late, good, tight].map(|n| (n, 30_000_000)).into();
        let partner = |n: NetId| (n == strobe).then_some(other);
        let best = |stuck: &[NetId]| {
            let (goals, shorter) = goals(&all, &long, &stuck.iter().copied().collect(), &[], partner);
            (goals.into_iter().map(|(n, g)| (n, (g[1] as f64 / MM - 30.0) * DELAY)).collect::<Vec<_>>(), shorter)
        };
        let is = |found: &[(NetId, f64)], wanted: &[(NetId, f64)]| {
            assert_eq!(found.len(), wanted.len(), "{found:?}");
            assert!(found.iter().zip(wanted).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.01), "{found:?}");
        };
        let (found, shorter) = best(&[]);
        is(&found, &[(late, -77.0)]);
        assert_eq!(shorter, [late]);
        // Both lines of the strobe get longer, and only what would now be too early goes with them.
        let (found, shorter) = best(&[late]);
        is(&found, &[(strobe, 77.0), (other, 77.0), (tight, 77.0)]);
        assert!(shorter.is_empty());
    }
}
