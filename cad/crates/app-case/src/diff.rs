//! What is different on a newer board, and what that does to the case.
use crate::check::{list, who};
use crate::{Fit, Set, say};
use app_doc::case::{Board, Thing};

#[derive(Clone, Debug, PartialEq)]
pub struct Change { /** The part or hole, for finding it on the stage. */ pub no: Option<u32>, pub name: String, pub say: String }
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
fn way(x: f64, y: f64) -> Option<String> {
    let one = |v: f64, plus: &str, minus: &str| (v.abs() > 0.02).then(|| format!("{} mm {}", say(v.abs()), if v > 0.0 { plus } else { minus }));
    match (one(x, "to the right", "to the left"), one(y, "to the back", "to the front")) { (Some(a), Some(b)) => Some(format!("{a} and {b}")), (a, b) => a.or(b) }
}

pub fn changes(old: &Board, new: &Board, c: &Set) -> Changes {
    let mut v = Changes::default();
    let mut put = |no: Option<u32>, name: String, say: String| v.board.push(Change { no, name, say });
    // Parts are compared by their place in the file, unless the whole drawing was moved: then by their place on the board.
    let by = [new.from[0] - old.from[0], old.from[1] - new.from[1]];
    let pairs: Vec<(&Thing, &Thing)> = new.things.iter().filter_map(|t| Some((old.things.iter().find(|q| q.id == t.id)?, t))).collect();
    let still = |by: [f64; 2]| pairs.iter().filter(|(a, z)| { let (p, q) = (a.middle(), z.middle()); (q[0] + by[0] - p[0]).hypot(q[1] + by[1] - p[1]) < 0.02 }).count();
    let by = if still([0.0; 2]) >= still(by) { [0.0; 2] } else { by };

    if (old.w - new.w).abs() > 0.02 || (old.d - new.d).abs() > 0.02 { put(None, "The board".into(), format!("is {} × {} mm now. It was {} × {} mm.", say(new.w), say(new.d), say(old.w), say(old.d))); }
    if (old.t - new.t).abs() > 0.02 { put(None, "The board".into(), format!("is {} mm thick now. It was {} mm.", say(new.t), say(old.t))); }
    if (old.r - new.r).abs() > 0.1 && !new.odd { put(None, "Its corners".into(), format!("have R{} now. They had R{}.", say(new.r), say(old.r))); }
    for p in &new.pegs {
        let name = format!("Hole {}", p.id);
        let Some(o) = old.pegs.iter().find(|q| q.id == p.id) else { put(Some(p.no), name, "is new".into()); continue };
        if let Some(w) = way(p.x + by[0] - o.x, p.y + by[1] - o.y) { put(Some(p.no), name.clone(), format!("moved {w}")); }
        if (p.d - o.d).abs() > 0.02 { put(Some(p.no), name, format!("is ⌀{} mm now. It was ⌀{} mm.", say(p.d), say(o.d))); }
    }
    for p in &old.pegs { if !new.pegs.iter().any(|q| q.id == p.id) { put(None, format!("Hole {}", p.id), "is gone".into()); } }
    let mut small: Vec<&str> = vec![];
    for t in &new.things {
        let Some(o) = old.things.iter().find(|q| q.id == t.id) else { put(Some(t.no), who(t), "is new".into()); continue };
        let (p, q) = (o.middle(), t.middle());
        let turned = |b: Option<[f64; 5]>| b.map_or([0.0; 2], |b| [b[2] - b[0], b[3] - b[1]]);
        let (a, z) = (turned(o.above.or(o.below)), turned(t.above.or(t.below)));
        let other = (a[0] - z[0]).abs() > 0.05 || (a[1] - z[1]).abs() > 0.05 || o.above.is_some() != t.above.is_some();
        let high = t.high() - o.high();
        let mut l = vec![];
        if let Some(w) = way(q[0] + by[0] - p[0], q[1] + by[1] - p[1]) { l.push(format!("moved {w}")); }
        if high.abs() > 0.05 && o.above.is_some() && t.above.is_some() { l.push(format!("is {} mm {}", say(high.abs()), if high > 0.0 { "taller" } else { "lower" })); }
        if other && high.abs() <= 0.05 { l.push(if o.above.is_some() == t.above.is_some() { "was turned or has another size" } else { "is on the other side now" }.into()); }
        if l.is_empty() { continue; }
        // where a small part moved on the board does not change the case
        if t.mouth.is_none() && t.kind == app_doc::case::Kind::Part && high.abs() <= 0.05 { small.push(&t.id); } else { put(Some(t.no), who(t), l.join(" and ")); }
    }
    for o in &old.things { if !new.things.iter().any(|q| q.id == o.id) { put(None, who(o), "is gone".into()); } }
    if !small.is_empty() { let n = small.len(); put(None, list(&small), format!("moved, which changes nothing {}", if n == 1 { "outside of the board" } else { "for the walls" })); }

    let (a, z) = (Fit::of(old, c), Fit::of(new, c));
    let mut then = |name: &str, say: String| v.case.push(Change { no: None, name: name.into(), say });
    let by = [z.off[0] - a.off[0], z.off[1] - a.off[1]];
    let (p, q) = (a.size(), z.size());
    if (p[0] - q[0]).abs() > 0.02 || (p[1] - q[1]).abs() > 0.02 { then("Outside", format!("{} × {} mm, was {} × {} mm", say(q[0]), say(q[1]), say(p[0]), say(p[1]))); }
    if (p[2] - q[2]).abs() > 0.02 { then("Height", format!("{} mm, was {} mm", say(q[2]), say(p[2]))); }
    let mut moved: Vec<&str> = vec![];
    // both as seen from the middle of the board
    let along = |m: &Fit, w: &crate::Want| { let (u, _) = w.look.ways(); w.big.x0 - m.off[0] * u[0] - m.off[1] * u[1] };
    for k in &z.wants { let is = a.wants.iter().find(|o| o.no == k.no).is_none_or(|o| o.look != k.look || (along(&a, o) - along(&z, k)).abs() > 0.02 || (o.big.y0 - k.big.y0).abs() > 0.02 || (o.big.w() - k.big.w()).abs() > 0.02); if is && let Some(t) = new.thing(k.no) { moved.push(&t.id); } }
    for k in &z.lid { if a.lid.iter().find(|o| o.no == k.no && o.over == k.over).is_none_or(|o| (o.at.x0 - k.at.x0 + by[0]).hypot(o.at.y0 - k.at.y0 + by[1]) > 0.02) && let Some(t) = new.thing(k.no) && !moved.contains(&&t.id[..]) { moved.push(&t.id); } }
    if !moved.is_empty() { then(if moved.len() == 1 { "Opening" } else { "Openings" }, format!("new or in another place for {}", list(&moved))); }
    let less = a.wants.iter().map(|w| w.no).chain(a.lid.iter().map(|w| w.no)).filter(|no| new.thing(*no).is_none()).collect::<std::collections::BTreeSet<_>>().len();
    if less > 0 { then("Openings", format!("{less} closed, their part is gone")); }
    let posts = z.posts.iter().filter(|p| a.posts.iter().find(|q| q.no == p.no).is_none_or(|q| (p.x - q.x - by[0]).hypot(p.y - q.y - by[1]) > 0.02)).count();
    if posts > 0 || z.posts.len() != a.posts.len() { then("Posts", if posts == 0 { format!("{}, there were {}", z.posts.len(), a.posts.len()) } else { format!("{posts} in another place") }); }
    let name = |m: &Fit| m.screw.map_or("none".to_string(), |s| format!("{} × {}", s.screw.name, say(s.long)));
    if name(&a) != name(&z) { then("Screws", format!("{}, were {}", name(&z), name(&a))); }
    v
}
