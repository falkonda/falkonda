//! Finds the places of several boards in one case. Boards that are plugged together move as one. What each board alone
//! would like is tried for all that hang on it, and then the best way is looked for in which all of them have room.

use crate::case::Case;
use crate::fitted::{Fitted, Seat};
use crate::seat::{Found, How, Judge, Ring, extra, places, posts, rings};
use crate::tree::{P, Room, length, size, sub};
use crate::want::Want;
use rayon::prelude::*;

/// Where a board is.
#[derive(Clone, PartialEq, Debug)]
pub struct Put {
    pub seat: Seat,
    pub how: How,
    /// Pieces of the file that are this board and its parts.
    pub own: Vec<usize>,
    /// No other place is nearly as good.
    pub is_sure: bool,
    /// Boards with the same number move together.
    pub group: usize,
}

/// A board that wants a place.
pub(crate) struct One<'a> {
    pub fitted: &'a Fitted<'a>,
    /// Without the plugs that go to other boards in the case.
    pub wants: &'a [Want],
    /// Where it is in the product.
    pub place: Seat,
    pub group: usize,
    pub told: Option<Seat>,
}

/// A cable from one board to another: the plugs in the space of the product, and how long it is.
pub(crate) struct Tie {
    pub boards: [usize; 2],
    pub at: [P; 2],
    pub long: f64,
}

/// A place for a group: from the product into the case, how good it is, and what that means for each of its boards.
struct Way {
    turn: Seat,
    points: f64,
    each: Vec<(Seat, How, Vec<usize>)>,
    /// The plate of each board and its parts, in the case.
    rooms: Vec<(Room, Vec<Room>)>,
}

struct Group {
    boards: Vec<usize>,
    ways: Vec<Way>,
}

/// So many places of each board are tried, and so many ways to put all of them are followed.
const EACH: usize = 24;
const FOLLOWED: usize = 48;
/// Where the boards of a group come out so much better in one place than in the next one, it is sure.
const SURE: f64 = 4.0;

/// The places of all boards, and for each group others that it could have, the best first.
pub(crate) fn put(case: &Case, all: &[Option<One>], ties: &[Tie], is_laid: bool) -> (Vec<Option<Put>>, Vec<(usize, Vec<Seat>)>) {
    let rings = rings(case);
    let found: Vec<Vec<Found>> = all.par_iter().map(|o| o.as_ref().map_or(Vec::new(), |o| places(case, o.fitted, o.wants, EACH, true))).collect();
    let mut numbers: Vec<usize> = all.iter().flatten().map(|o| o.group).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let search = Search { case, all, found: &found, rings: &rings, ties };
    let apart = numbers.iter().map(|g| (0..all.len()).filter(|b| all[*b].as_ref().is_some_and(|o| o.group == *g)).collect()).collect();
    let mut best = search.best(apart);
    // Somebody has laid all of them where they are to each other.
    if is_laid && numbers.len() > 1 {
        let together = search.best(vec![(0..all.len()).filter(|b| all[*b].is_some()).collect()]);
        if together.0 + 10.0 > best.0 {
            best = together;
        }
    }
    (best.1, best.2)
}

struct Search<'a> {
    case: &'a Case,
    all: &'a [Option<One<'a>>],
    found: &'a [Vec<Found>],
    rings: &'a [Ring],
    ties: &'a [Tie],
}

/// How good, the place of each board, and the other places of each group.
type Best = (f64, Vec<Option<Put>>, Vec<(usize, Vec<Seat>)>);

impl Search<'_> {
    fn one(&self, board: usize) -> &One<'_> {
        self.all[board].as_ref().expect("only boards that are there are in a group")
    }

    fn best(&self, groups: Vec<Vec<usize>>) -> Best {
        let mut groups: Vec<Group> = groups.into_par_iter().map(|boards| Group { ways: self.ways(&boards), boards }).collect();
        // The largest first, as it has the least choice.
        let area = |g: &Group| g.boards.iter().map(|b| size(self.one(*b).fitted.plate)).map(|s| s[0] * s[1]).sum::<f64>();
        groups.sort_by(|a, b| area(b).total_cmp(&area(a)));
        let mut open: Vec<(f64, Vec<usize>)> = vec![(0.0, Vec::new())];
        for (n, g) in groups.iter().enumerate() {
            let next = |(points, taken): &(f64, Vec<usize>)| -> Vec<(f64, Vec<usize>)> {
                let one = |w: usize| {
                    let there = taken.iter().zip(&groups).map(|(t, g)| (g, &g.ways[*t]));
                    let cost: f64 = there.clone().map(|o| overlap(&g.ways[w], o.1)).sum::<f64>() + self.stretch(n, w, &groups, taken);
                    (points + g.ways[w].points - cost, taken.iter().copied().chain([w]).collect())
                };
                (0..g.ways.len()).map(one).collect()
            };
            let mut all: Vec<_> = open.par_iter().flat_map_iter(next).collect();
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            all.truncate(FOLLOWED);
            open = all;
        }
        let Some((points, taken)) = open.first().cloned() else { return (f64::NEG_INFINITY, Vec::new(), Vec::new()) };
        let mut put = vec![None; self.all.len()];
        let mut others = Vec::new();
        for (n, (g, w)) in groups.iter().zip(&taken).enumerate() {
            let own = &g.ways[*w];
            let is_guess = own.each.iter().all(|e| matches!(e.1, How::Middle | How::Plugged));
            let second = open.iter().find(|o| o.1[n] != *w && !g.ways[o.1[n]].each.iter().all(|e| matches!(e.1, How::Middle | How::Plugged)));
            let is_sure = !is_guess && second.is_none_or(|s| s.0 + SURE < points);
            for (b, (seat, how, pieces)) in g.boards.iter().zip(&own.each) {
                put[*b] = Some(Put { seat: *seat, how: *how, own: pieces.clone(), is_sure: is_sure || *how == How::Told, group: g.boards[0] });
            }
            // First what fits with all others where they are, then the rest.
            let mut rest: Vec<usize> = Vec::new();
            open.iter().map(|o| o.1[n]).chain(0..g.ways.len()).filter(|i| i != w).for_each(|i| if !rest.contains(&i) { rest.push(i) });
            let first = self.one(g.boards[0]).place;
            others.push((g.boards[0], rest.iter().take(7).map(|i| g.ways[*i].turn.after(&first)).collect()));
        }
        (points, put, others)
    }

    /// All places that a group could have.
    fn ways(&self, boards: &[usize]) -> Vec<Way> {
        let told = boards.iter().find_map(|b| Some((*b, self.one(*b).told?)));
        let turns: Vec<Seat> = match told {
            Some((b, seat)) => vec![seat.after(&self.one(b).place.inverse())],
            None => {
                let mut out: Vec<Seat> = Vec::new();
                for (b, f) in boards.iter().flat_map(|b| self.found[*b].iter().map(move |f| (*b, f))) {
                    let turn = f.seat.after(&self.one(b).place.inverse());
                    if !out.iter().any(|o| o.is_like(&turn)) {
                        out.push(turn);
                    }
                }
                out
            }
        };
        let judges: Vec<Judge> = boards.iter().map(|b| Judge::new(self.case, self.one(*b).fitted, self.one(*b).wants)).collect();
        let way = |turn: Seat| {
            let mut points = 0.0;
            let mut each: Vec<(Seat, How, Vec<usize>)> = Vec::new();
            for &b in boards {
                let one = self.one(b);
                let seat = one.told.unwrap_or_else(|| turn.after(&one.place));
                let known = self.found[b].iter().find(|f| f.seat.is_like(&seat));
                let count = one.fitted.screws().len();
                let over = || posts(self.rings, one.fitted, &seat).filter(|p| p.1.abs() < 0.05).map(|p| How::Holes(p.0, count));
                let how = known.map(|f| f.how).filter(|h| *h != How::Middle || boards.len() == 1).or_else(over);
                let how = how.unwrap_or(if boards.len() > 1 { How::Plugged } else { How::Middle });
                points += extra(self.case, one.fitted, &seat, how);
                let how = if one.told.is_some() { How::Told } else { how };
                each.push((seat, how, known.map_or(Vec::new(), |f| f.own.clone())));
            }
            let own: Vec<usize> = each.iter().flat_map(|e| e.2.iter().copied()).collect();
            points += judges.iter().zip(&each).map(|(j, e)| j.points(&e.0, &own)).sum::<f64>();
            let room = |(b, e): (&usize, &(Seat, How, Vec<usize>))| {
                let f = self.one(*b).fitted;
                (e.0.room(f.plate), f.parts.iter().map(|p| e.0.room(p.room)).collect())
            };
            let rooms = boards.iter().zip(&each).map(room).collect();
            Way { turn, points, each, rooms }
        };
        let mut out: Vec<Way> = turns.into_par_iter().map(way).collect();
        out.sort_by(|a, b| b.points.total_cmp(&a.points));
        out.truncate(EACH);
        out
    }

    /// What it costs that cables are long, or have to be longer than they are.
    fn stretch(&self, n: usize, way: usize, groups: &[Group], taken: &[usize]) -> f64 {
        let turn = |board: usize| {
            let g = groups.iter().take(n + 1).position(|g| g.boards.contains(&board))?;
            Some((g, groups[g].ways[if g == n { way } else { taken[g] }].turn))
        };
        let one = |t: &Tie| {
            let [(g, a), (h, b)] = [turn(t.boards[0])?, turn(t.boards[1])?];
            if g == h || g != n && h != n {
                return None;
            }
            let far = length(sub(a.point(t.at[0]), b.point(t.at[1])));
            Some(4.0 * (far / t.long).min(1.0) + 60.0 * (far / t.long - 1.0).clamp(0.0, 1.0))
        };
        self.ties.iter().filter_map(one).sum()
    }
}

/// What it costs that two groups are in the same place.
fn overlap(a: &Way, b: &Way) -> f64 {
    // Boxes around tilted boards don't come up, as boards are only turned by quarters unless somebody says so.
    let deep = |a: &Room, b: &Room| (0..3).map(|k| a[1][k].min(b[1][k]) - a[0][k].max(b[0][k])).fold(f64::INFINITY, f64::min);
    let mut out = 0.0;
    for (plate, parts) in &a.rooms {
        for (other, others) in &b.rooms {
            if deep(plate, other) > 0.2 {
                out += 400.0;
            }
            let hits = parts.iter().filter(|p| deep(p, other) > 0.3 || others.iter().any(|o| deep(p, o) > 0.3)).count() + others.iter().filter(|o| deep(o, plate) > 0.3).count();
            out += (25.0 * hits as f64).min(200.0);
        }
    }
    out
}
