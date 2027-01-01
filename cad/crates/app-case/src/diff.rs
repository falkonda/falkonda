//! What is different on a newer board, and what that does to the case.
use crate::check::{list, who};
use crate::{Fit, Set};
use app_doc::case::{Board, Thing};
use ecad_say::{Said, say};

#[derive(Clone, Debug, PartialEq)]
pub struct Change { /** The part or hole, for finding it on the stage. */ pub no: Option<u32>, pub name: Said, pub say: Said }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes { pub board: Vec<Change>, pub case: Vec<Change> }
impl Changes { pub fn none(&self) -> bool { self.board.is_empty() } }

/// Gives everything the number it had on the board before, by its name, so that what was done to its faces stays.
pub fn keep_numbers(new: &mut Board, old: &Board) {
    let mut last = old.pegs.iter().map(|p| p.no).chain(old.things.iter().map(|t| t.no)).max().unwrap_or(0);
    let mut fresh = || { last += 1; last };
    for p in &mut new.pegs { p.no = old.pegs.iter().find(|q| q.id == p.id).map_or_else(&mut fresh, |q| q.no); }
    for t in &mut new.things { t.no = old.things.iter().find(|q| q.id == t.id).map_or_else(&mut fresh, |q| q.no); }
}

/// `3 mm to the right and 1.5 mm up`, seen from above.
fn way(x: f64, y: f64) -> Option<Said> {
    let far = |v: f64| (v.abs() > 0.02).then(|| crate::say(v.abs()));
    let across = far(x).map(|d| if x > 0.0 { say!("{d} mm to the right") } else { say!("{d} mm to the left") });
    let along = far(y).map(|d| if y > 0.0 { say!("{d} mm to the back") } else { say!("{d} mm to the front") });
    match (across, along) { (Some(a), Some(b)) => Some(say!("{a} and {b}")), (a, b) => a.or(b) }
}

pub fn changes(old: &Board, new: &Board, c: &Set) -> Changes {
    let mut v = Changes::default();
    let mut put = |no: Option<u32>, name: Said, say: Said| v.board.push(Change { no, name, say });
    // Parts are compared by their place in the file, unless the whole drawing was moved: then by their place on the board.
    let by = [new.from[0] - old.from[0], old.from[1] - new.from[1]];
    let pairs: Vec<(&Thing, &Thing)> = new.things.iter().filter_map(|t| Some((old.things.iter().find(|q| q.id == t.id)?, t))).collect();
    let still = |by: [f64; 2]| pairs.iter().filter(|(a, z)| { let (p, q) = (a.middle(), z.middle()); (q[0] + by[0] - p[0]).hypot(q[1] + by[1] - p[1]) < 0.02 }).count();
    let by = if still([0.0; 2]) >= still(by) { [0.0; 2] } else { by };

    if (old.w - new.w).abs() > 0.02 || (old.d - new.d).abs() > 0.02 { put(None, say!("The board"), say!("is {} × {} mm now. It was {} × {} mm.", crate::say(new.w), crate::say(new.d), crate::say(old.w), crate::say(old.d))); }
    if (old.t - new.t).abs() > 0.02 { put(None, say!("The board"), say!("is {} mm thick now. It was {} mm.", crate::say(new.t), crate::say(old.t))); }
    if (old.r - new.r).abs() > 0.1 && !new.odd { put(None, say!("Its corners"), say!("have R{} now. They had R{}.", crate::say(new.r), crate::say(old.r))); }
    for p in &new.pegs {
        let name = say!("Hole {}", p.id);
        let Some(o) = old.pegs.iter().find(|q| q.id == p.id) else { put(Some(p.no), name, say!("is new")); continue };
        if let Some(w) = way(p.x + by[0] - o.x, p.y + by[1] - o.y) { put(Some(p.no), name.clone(), say!("moved {w}")); }
        if (p.d - o.d).abs() > 0.02 { put(Some(p.no), name, say!("is ⌀{} mm now. It was ⌀{} mm.", crate::say(p.d), crate::say(o.d))); }
    }
    for p in &old.pegs { if !new.pegs.iter().any(|q| q.id == p.id) { put(None, say!("Hole {}", p.id), say!("is gone")); } }
    let mut small: Vec<&str> = vec![];
    for t in &new.things {
        let Some(o) = old.things.iter().find(|q| q.id == t.id) else { put(Some(t.no), who(t), say!("is new")); continue };
        let (p, q) = (o.middle(), t.middle());
        let turned = |b: Option<[f64; 5]>| b.map_or([0.0; 2], |b| [b[2] - b[0], b[3] - b[1]]);
        let (a, z) = (turned(o.above.or(o.below)), turned(t.above.or(t.below)));
        let other = (a[0] - z[0]).abs() > 0.05 || (a[1] - z[1]).abs() > 0.05 || o.above.is_some() != t.above.is_some();
        let high = t.high() - o.high();
        let mut l = vec![];
        if let Some(w) = way(q[0] + by[0] - p[0], q[1] + by[1] - p[1]) { l.push(say!("moved {w}")); }
        if high.abs() > 0.05 && o.above.is_some() && t.above.is_some() { { let by = crate::say(high.abs()); l.push(if high > 0.0 { say!("is {by} mm taller") } else { say!("is {by} mm lower") }); }; }
        if other && high.abs() <= 0.05 { l.push(if o.above.is_some() == t.above.is_some() { say!("was turned or has another size") } else { say!("is on the other side now") }); }
        if l.is_empty() { continue; }
        // where a small part moved on the board does not change the case
        if t.mouth.is_none() && t.kind == app_doc::case::Kind::Part && high.abs() <= 0.05 { small.push(&t.id); } else { put(Some(t.no), who(t), l.into_iter().reduce(|a, b| say!("{a} and {b}")).unwrap_or_default()); }
    }
    for o in &old.things { if !new.things.iter().any(|q| q.id == o.id) { put(None, who(o), say!("is gone")); } }
    if !small.is_empty() { put(None, list(&small), if small.len() == 1 { say!("moved, which changes nothing outside of the board") } else { say!("moved, which changes nothing for the walls") }); }

    let (a, z) = (Fit::of(old, c), Fit::of(new, c));
    let mut then = |name: Said, say: Said| v.case.push(Change { no: None, name, say });
    let by = [z.off[0] - a.off[0], z.off[1] - a.off[1]];
    let (p, q) = (a.size(), z.size());
    if (p[0] - q[0]).abs() > 0.02 || (p[1] - q[1]).abs() > 0.02 { then(say!("Outside"), say!("{} × {} mm, was {} × {} mm", crate::say(q[0]), crate::say(q[1]), crate::say(p[0]), crate::say(p[1]))); }
    if (p[2] - q[2]).abs() > 0.02 { then(say!("Height"), say!("{} mm, was {} mm", crate::say(q[2]), crate::say(p[2]))); }
    let mut moved: Vec<&str> = vec![];
    // both as seen from the middle of the board
    let along = |m: &Fit, w: &crate::Want| { let (u, _) = w.look.ways(); w.big.x0 - m.off[0] * u[0] - m.off[1] * u[1] };
    for k in &z.wants { let is = a.wants.iter().find(|o| o.no == k.no).is_none_or(|o| o.look != k.look || (along(&a, o) - along(&z, k)).abs() > 0.02 || (o.big.y0 - k.big.y0).abs() > 0.02 || (o.big.w() - k.big.w()).abs() > 0.02); if is && let Some(t) = new.thing(k.no) { moved.push(&t.id); } }
    for k in &z.lid { if a.lid.iter().find(|o| o.no == k.no && o.over == k.over).is_none_or(|o| (o.at.x0 - k.at.x0 + by[0]).hypot(o.at.y0 - k.at.y0 + by[1]) > 0.02) && let Some(t) = new.thing(k.no) && !moved.contains(&&t.id[..]) { moved.push(&t.id); } }
    if !moved.is_empty() { then(if moved.len() == 1 { say!("Opening") } else { say!("Openings") }, say!("new or in another place for {}", list(&moved))); }
    let less = a.wants.iter().map(|w| w.no).chain(a.lid.iter().map(|w| w.no)).filter(|no| new.thing(*no).is_none()).collect::<std::collections::BTreeSet<_>>().len();
    if less > 0 { then(say!("Openings"), say!("{less} closed, their part is gone")); }
    let posts = z.posts.iter().filter(|p| a.posts.iter().find(|q| q.no == p.no).is_none_or(|q| (p.x - q.x - by[0]).hypot(p.y - q.y - by[1]) > 0.02)).count();
    if posts > 0 || z.posts.len() != a.posts.len() { then(say!("Posts"), if posts == 0 { say!("{}, there were {}", z.posts.len(), a.posts.len()) } else { say!("{posts} in another place") }); }
    let name = |m: &Fit| m.screw.map_or(say!("none"), |s| say!("{} × {}", s.screw.name, crate::say(s.long)));
    if name(&a) != name(&z) { then(say!("Screws"), say!("{}, were {}", name(&z), name(&a))); }
    v
}
