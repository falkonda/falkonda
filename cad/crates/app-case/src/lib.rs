//! A case around a circuit board. A few numbers say how it should be, everything else follows from the board: how high it
//! is, where its posts stand, which openings the plugs need. What does not fit is found here too, with a number that
//! works. The measures and the rules come from the approved concept (`concept/js/boardview.js`).
//!
//! The case stands on height 0, its middle is the middle of the board. Millimetres.
mod airs;
mod check;
mod diff;
mod order;

pub use airs::{Blower, FAN, FANS, Slit};
pub use check::{Check, Fix, Level};
pub use diff::{Change, Changes, changes, keep_numbers};
pub use order::{Move, Order, along_now, order};

use app_doc::case::{Board, Case, Hold, Kind, Look, Mouth, Peg, Thing, Way};
use app_doc::tables::{SCREWS, Screw};
use app_doc::{Key, Values};
use ecad_say::{Said, say};

/// The least material that stays: in front of a plug, and between two openings before they become one.
const WEB: f64 = 0.8;
const JOIN: f64 = 1.0;
/// The thinnest wall that prints well: three lines of a 0.4 mm nozzle.
pub const THIN: f64 = 1.2;
pub const LINE: f64 = 0.4;
/// The short walls under the lid that keep it in place: thickness, height, and the play beside them.
const RAIL: [f64; 2] = [1.2, 2.0];
const PLAY: f64 = 0.2;
/// Between the board and what holds it down.
const AIR: f64 = 0.1;
/// Plastic that stays under a screw.
const BASE: f64 = 1.0;
/// Standard lengths of screws.
const LONG: [f64; 16] = [4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0];
/// How wide the hole for a printed button is, and for a screwdriver.
const BUTTON: f64 = 4.0;
const DRIVER: f64 = 3.6;
/// The numbers with the range they may have.
pub const RANGE: [(&str, f64, f64); 15] = [("fan", 20.0, 140.0), ("gap", 0.2, 20.0), ("wall", 0.4, 10.0), ("floor", 0.4, 10.0), ("lid", 0.6, 10.0), ("below", 0.0, 50.0), ("above", 0.0, 80.0), ("corner", 0.5, 50.0), ("room", 0.0, 5.0), ("post", 3.0, 20.0), ("light", 0.5, 12.0), ("wide", 5.0, 1000.0), ("deep", 5.0, 1000.0), ("high", 3.0, 500.0), ("along", 0.0, 1000.0)];
/// A number is out of its range. Each is called as on the card of the case, which may be closed when something does not fit.
fn outside(k: &str, lo: f64, hi: f64) -> Said {
    let (lo, hi) = (say(lo), say(hi));
    match k {
        "gap" => say!("The room around the board can be {lo} to {hi} mm"),
        "wall" => say!("The walls can be {lo} to {hi} mm"),
        "floor" => say!("The floor can be {lo} to {hi} mm"),
        "lid" => say!("The lid can be {lo} to {hi} mm"),
        "below" => say!("The room below the board can be {lo} to {hi} mm"),
        "above" => say!("The room over the tallest part can be {lo} to {hi} mm"),
        "corner" => say!("The corners can be {lo} to {hi} mm"),
        "room" => say!("The room around the plugs can be {lo} to {hi} mm"),
        "post" => say!("The posts can be {lo} to {hi} mm"),
        "light" => say!("The holes over the lights can be {lo} to {hi} mm"),
        "fan" => say!("A fan can be {lo} to {hi} mm"),
        "wide" => say!("The width can be {lo} to {hi} mm"),
        "deep" => say!("The depth can be {lo} to {hi} mm"),
        "high" => say!("The height can be {lo} to {hi} mm"),
        _ => say!("The place along the wall can be {lo} to {hi} mm"),
    }
}
/// So high the walls stand over the board at least.
pub(crate) const RISE: f64 = 4.0;

pub(crate) fn r3(v: f64) -> f64 { let v = (v * 1e3).round() / 1e3; if v == 0.0 { 0.0 } else { v } }
/// A number as people read it.
pub(crate) fn say(v: f64) -> String { app_doc::sums::number((v * 100.0).round() / 100.0) }

/// The numbers of a case, worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Set { pub gap: f64, pub wall: f64, pub floor: f64, pub lid: f64, pub below: f64, pub above: f64, pub corner: f64, pub room: f64, pub post: f64, pub light: f64, pub hold: Hold, pub lights: bool, pub pins: bool, pub drive: bool, /** Sides with slits for air, and the one with a fan and how large that is. */ pub slits: Vec<Look>, pub fan: Option<(Look, f64)>, pub own: Vec<(u32, Way, Option<f64>)>, /** The outside somebody wants: width, depth, height. */ pub size: [Option<f64>; 3], /** Plugs that have to be on another wall, or so far from the left end of theirs. */ pub at: Vec<(u32, Option<Look>, Option<f64>)> }

/// A number that cannot be used, why, and one that can.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong { pub key: Key, pub why: Said, pub works: Option<f64> }

impl Set {
    pub fn of(c: &Case, v: &Values) -> Result<Set, Wrong> {
        let num = |k: &'static str, no: u32, n: &app_doc::Num| {
            let x = v.num(n).map_err(|why| Wrong { key: Key(k, no), why: why.into(), works: None })?;
            let (_, lo, hi) = RANGE.into_iter().find(|r| r.0 == k).unwrap_or((k, 0.0, 100.0));
            if (lo - 1e-9..=hi + 1e-9).contains(&x) { Ok(x) } else { Err(Wrong { key: Key(k, no), why: outside(k, lo, hi), works: Some(x.clamp(lo, hi)) }) }
        };
        Ok(Set {
            gap: num("gap", 0, &c.gap)?, wall: num("wall", 0, &c.wall)?, floor: num("floor", 0, &c.floor)?, lid: num("lid", 0, &c.lid)?, below: num("below", 0, &c.below)?, above: num("above", 0, &c.above)?,
            corner: num("corner", 0, &c.corner)?, room: num("room", 0, &c.room)?, post: num("post", 0, &c.post)?, light: num("light", 0, &c.light)?, hold: c.hold.clone(), lights: c.lights, pins: c.pins, drive: c.drive,
            slits: c.slits.clone(), fan: c.fan.map(|l| num("fan", 0, &c.fan_size).map(|d| (l, d))).transpose()?,
            own: c.own.iter().map(|o| Ok((o.no, o.way, o.room.as_ref().map(|r| num("room", o.no, r)).transpose()?))).collect::<Result<_, Wrong>>()?,
            size: [("wide", &c.wide), ("deep", &c.deep), ("high", &c.high)].map(|(k, n)| n.as_ref().map(|n| num(k, 0, n)).transpose()).into_iter().collect::<Result<Vec<_>, Wrong>>()?.try_into().unwrap_or([None; 3]),
            at: c.own.iter().filter(|o| o.wall.is_some() || o.along.is_some()).map(|o| Ok((o.no, o.wall, o.along.as_ref().map(|a| num("along", o.no, a)).transpose()?))).collect::<Result<_, Wrong>>()?,
        })
    }
    fn own(&self, no: u32) -> (Way, Option<f64>) { self.own.iter().find(|o| o.0 == no).map_or((Way::Usual, None), |o| (o.1, o.2)) }
    pub fn room_of(&self, no: u32) -> f64 { self.own(no).1.unwrap_or(self.room) }
    pub fn wall_of(&self, no: u32) -> Option<Look> { self.at.iter().find(|a| a.0 == no)?.1 }
    pub fn along_of(&self, no: u32) -> Option<f64> { self.at.iter().find(|a| a.0 == no)?.2 }
    /// Whether the case opens for this part.
    pub fn opens(&self, t: &Thing) -> bool {
        match (self.own(t.no).0, t.kind) { (Way::Closed, _) => false, (Way::Open, k) => t.mouth.is_some() || matches!(k, Kind::Light | Kind::Button), (_, Kind::Plug) => t.mouth.is_some(), (_, Kind::Light) => self.lights, (_, Kind::Button) => self.pins, _ => false }
    }
}

/// A box with round corners on a wall or on the lid. Along a wall `x` runs from left to right seen from outside, `y` upwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat { pub x0: f64, pub y0: f64, pub x1: f64, pub y1: f64, pub r: f64 }
impl Flat {
    fn at(x: f64, y: f64, [w, h, r]: [f64; 3], more: f64) -> Self { let (w, h) = (w + 2.0 * more, h + 2.0 * more); Self { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0, r: (r + more).min(w / 2.0).min(h / 2.0) } }
    pub fn w(&self) -> f64 { self.x1 - self.x0 }
    pub fn h(&self) -> f64 { self.y1 - self.y0 }
    pub fn mid(&self) -> [f64; 2] { [(self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0] }
    pub fn round(&self) -> bool { (self.w() - self.h()).abs() < 1e-6 && self.r > self.w() / 2.0 - 1e-6 }
    /// Kept inside of these limits. None when nothing is left.
    fn trim(self, x: f64, low: f64, high: f64) -> Option<Self> {
        let mut t = Self { x0: self.x0.max(-x), x1: self.x1.min(x), y0: self.y0.max(low), y1: self.y1.min(high), r: self.r };
        if t.w() < 1.0 || t.h() < 1.0 { return None; }
        t.r = t.r.min(t.w() / 2.0).min(t.h() / 2.0);
        // half of a circle that was cut off is no circle any more
        if t != self { t.r = t.r.min(t.w() / 2.0 - 0.01).min(t.h() / 2.0 - 0.01); }
        Some(t)
    }
    fn inside(&self, o: &Flat) -> bool { self.x0 > o.x0 + 0.05 && self.x1 < o.x1 - 0.05 && self.y0 > o.y0 + 0.05 && self.y1 < o.y1 - 0.05 }
    /// How far a circle around a place reaches into it.
    fn hit(&self, x: f64, y: f64, r: f64) -> f64 {
        // round corners leave more room: measured from the box inside of the rounding
        let k = self.r.min(self.w() / 2.0).min(self.h() / 2.0).max(0.0);
        r + k - (self.x0 + k - x).max(x - self.x1 + k).max(0.0).hypot((self.y0 + k - y).max(y - self.y1 + k).max(0.0))
    }
}
fn flat_of(b: [f64; 5]) -> Flat { Flat { x0: b[0], y0: b[1], x1: b[2], y1: b[3], r: 0.0 } }

/// Between a pillar and a hole in the lid beside it.
const HOLE_WEB: f64 = 0.6;

/// What a plug wants to have in the wall, before the limits of the wall and its neighbours are looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Want { pub no: u32, pub look: Look, pub big: Flat, pub nose: Option<Flat>, /** How deep the wide part goes from outside; nothing means through. */ pub depth: f64, /** What has to go through it. */ pub plug: [f64; 2], pub grip: bool }
/// An opening in a wall as it is cut, for one plug or for several that stand close together.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut { pub nos: Vec<u32>, pub look: Look, pub big: Flat, pub nose: Option<Flat>, pub depth: f64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over { Plug, Light, Button, /** The screw with this number of a terminal. */ Driver(u32) }
#[derive(Clone, Debug, PartialEq)]
pub struct LidCut { pub no: u32, pub over: Over, pub at: Flat }
/// What the board stands on, and what holds it down from above. Without a bore there is no screw.
#[derive(Clone, Debug, PartialEq)]
pub struct Post { pub no: u32, pub id: Said, pub x: f64, pub y: f64, pub r: f64, pub bore: f64, /** The one under the lid; none where parts leave no room for it. */ pub over: Option<f64> }
/// A printed button that reaches through the lid. The collar keeps it from falling out.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin { pub no: u32, pub x: f64, pub y: f64, pub r: f64, pub low: f64, pub high: f64, pub collar: Option<(f64, f64, f64)> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold1 { pub screw: &'static Screw, pub long: f64, /** How much of it holds in the post. */ pub bite: f64, /** How deep the hole in the post is. */ pub deep: f64, pub least: f64, pub grip: f64 }

/// A case, worked out.
#[derive(Clone, Debug)]
pub struct Fit {
    /// Where the middle of the board stands. All other places are seen from the middle of the case.
    pub off: [f64; 2],
    /// From the edges of the board to the walls, in the order of `Look::WALLS`.
    pub gaps: [f64; 4],
    /// Half of the inside and of the outside, and the rounding of the corners there.
    pub xi: f64, pub yi: f64, pub xo: f64, pub yo: f64, pub ri: f64, pub ro: f64,
    /// Heights: the lower and the upper side of the board, the upper edge of the walls, the outside of the lid.
    pub under: f64, pub top: f64, pub rim: f64, pub out: f64,
    /// Where the holes in the posts end.
    pub low: f64,
    pub posts: Vec<Post>, pub screw: Option<Hold1>, pub wants: Vec<Want>, pub cuts: Vec<Cut>, pub lid: Vec<LidCut>, pub rails: Vec<Flat>, pub pins: Vec<Pin>,
    pub slits: Vec<Slit>, pub fan: Option<Blower>,
    pub checks: Vec<Check>,
}

/// The largest screw that goes through a hole of the board.
fn screw_for(d: f64) -> Option<&'static Screw> { SCREWS.iter().filter(|s| s.d < d - 0.05 && s.d <= 6.0).max_by(|a, b| a.d.total_cmp(&b.d)) }
/// The bore a screw holds in, and how much of it has to be in there.
fn bore(s: &Screw, h: &Hold) -> (f64, f64) { match (h, s.insert) { (Hold::Insert, Some(i)) => (i.0, s.d), _ => ((s.d * 9.3).round() / 10.0, (s.d * 5.0 / 3.0 * 10.0).round() / 10.0) } }

/// How far parts stand out over each edge of the board, in the order of `Look::WALLS`.
pub(crate) fn over(b: &Board, [x, y]: [f64; 2]) -> [f64; 4] {
    let all = || b.things.iter().flat_map(|t| [t.above, t.below]).flatten();
    [all().map(|q| y - b.d / 2.0 - q[1]).fold(0.0, f64::max), all().map(|q| q[2] - x - b.w / 2.0).fold(0.0, f64::max), all().map(|q| q[3] - y - b.d / 2.0).fold(0.0, f64::max), all().map(|q| x - b.w / 2.0 - q[0]).fold(0.0, f64::max)]
}
/// The same board somewhere else.
fn moved(b: &Board, [x, y]: [f64; 2]) -> Board {
    let mut b = b.clone();
    if x == 0.0 && y == 0.0 { return b; }
    for p in &mut b.pegs { p.x += x; p.y += y; }
    for t in &mut b.things {
        for q in [&mut t.above, &mut t.below].into_iter().flatten() { q[0] += x; q[1] += y; q[2] += x; q[3] += y; }
        for q in &mut t.turn { q[0] += x; q[1] += y; }
        if let Some(m) = &mut t.mouth { match m.look { Look::Up => { m.at += x; m.up += y; } Look::Front | Look::Back => m.at += x, _ => m.at += y } }
    }
    b
}

impl Fit {
    pub fn of(b: &Board, c: &Set) -> Fit {
        // a side where something stands out over the edge of the board gets more room, the others stay close
        let gaps = over(b, [0.0; 2]).map(|o| check::gap(o, c.gap));
        let off = [(gaps[3] - gaps[1]) / 2.0, (gaps[0] - gaps[2]) / 2.0].map(r3);
        let b = &moved(b, off);
        let (xi, yi) = (b.w / 2.0 + (gaps[1] + gaps[3]) / 2.0, b.d / 2.0 + (gaps[0] + gaps[2]) / 2.0);
        let (xo, yo) = (xi + c.wall, yi + c.wall);
        let ro = c.corner.min(xo.min(yo) - 1.0).max(0.5);
        let ri = (ro - c.wall).max(0.5);
        let (under, low) = (c.floor + c.below, BASE.min(c.floor * 0.5));
        let top = under + b.t;
        let tall = b.things.iter().map(Thing::high).fold(0.0, f64::max);
        let rim = r3((top + RISE).max(top + tall + c.above));
        let out = r3(rim + c.lid);
        let mut m = Fit { off, gaps, xi, yi, xo, yo, ri, ro, under, top, rim, out, low, posts: vec![], screw: None, wants: vec![], cuts: vec![], lid: vec![], rails: vec![], pins: vec![], slits: vec![], fan: None, checks: vec![] };
        m.hold(b, c);
        for t in b.things.iter().filter(|t| t.kind != Kind::Part && c.opens(t)) { m.open(t, c); }
        m.keep_clear(b, c);
        m.join(c);
        m.rails(b);
        m.airs(c);
        m.checks = check::all(b, c, &m);
        m
    }

    /// From the middle of a hole to the inner wall, also where that is round.
    fn free(&self, x: f64, y: f64) -> f64 {
        let (a, b, r) = (self.xi - x.abs(), self.yi - y.abs(), self.ri);
        if r > a && r > b { a.min(b).min(r - (r - a).hypot(r - b)) } else { a.min(b) }
    }

    fn hold(&mut self, b: &Board, c: &Set) {
        let used = |p: &Peg| c.own(p.no).0 != Way::Closed;
        let small = b.pegs.iter().filter(|p| used(p)).map(|p| p.d).fold(f64::INFINITY, f64::min);
        let screw = screw_for(small);
        let hole = screw.map_or((0.0, 0.0), |s| bore(s, &c.hold));
        let mut at: Vec<(u32, Said, f64, f64, bool)> = b.pegs.iter().filter(|p| used(p)).map(|p| (p.no, Said::name(p.id.clone()), p.x, p.y, screw.is_some())).collect();
        // too few holes: the corners rest on something as well
        if at.len() < 3 {
            let (x, y, n) = (b.w / 2.0 - 1.8 - b.r * 0.3, b.d / 2.0 - 1.8 - b.r * 0.3, 0.3 * b.w.min(b.d));
            for (i, (u, v)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].into_iter().enumerate() {
                let (x, y) = (x * u + self.off[0], y * v + self.off[1]);
                if !at.iter().any(|p| (p.2 - x).hypot(p.3 - y) < n) { at.push((9001 + i as u32, say!("corner {}", i + 1), x, y, false)); }
            }
        }
        for (no, id, x, y, screwed) in at {
            let d = if screwed { hole.0 } else { 0.0 };
            let to_wall = |r: f64| self.to_wall(x, y, r, c);
            let least = d / 2.0 + 0.6;
            let mut r = c.post / 2.0;
            if !screwed {
                let near = b.things.iter().filter_map(|t| t.below).map(|q| -flat_of(q).hit(x, y, 0.0)).fold(f64::INFINITY, f64::min);
                r = 2.5f64.min(near - 0.3);
                if r < 1.0 { continue; }
            }
            let r = to_wall(r.max(least));
            // the pillar from the lid down to the board, as wide as the parts around it allow
            let clear = screw.filter(|_| screwed).map_or(0.0, |s| s.clear / 2.0);
            let near = b.things.iter().filter_map(|t| t.above).map(|q| -flat_of(q).hit(x, y, 0.0)).fold(f64::INFINITY, f64::min);
            let over = to_wall((clear + 1.5).min(near - 0.2));
            let over = (over >= clear + 0.8 - 1e-6).then(|| r3(over));
            self.posts.push(Post { no, id, x, y, r: r3(r), bore: d, over });
        }
        if let Some(s) = screw && b.pegs.iter().any(used) {
            let (grip, deep) = (c.lid + self.rim - self.top + b.t, self.under - self.low);
            let long = LONG.into_iter().rfind(|l| l - grip <= deep + 1e-6).unwrap_or(LONG[0]);
            self.screw = Some(Hold1 { screw: s, long, bite: r3(long - grip), deep: r3(deep), least: hole.1, grip: r3(grip) });
        }
    }

    /// The pillars leave a web beside the holes of the lid: thinner where that is enough. One without a screw may move a little
    /// or go, as the others hold the board too; one with a screw stays, and the checks tell about it.
    fn keep_clear(&mut self, b: &Board, c: &Set) {
        for i in 0..self.posts.len() {
            let Post { x, y, bore, over, .. } = self.posts[i];
            let left = self.beside(x, y);
            // none at all: a part of the board stands there
            if over.map_or(bore > 0.0, |r| r <= left + 1e-6) { continue; }
            if bore > 0.0 {
                let least = self.screw.as_ref().map_or(0.0, |s| s.screw.clear / 2.0) + 0.8;
                // for a screw a thinner web is better than a hole in the pillar
                if left + HOLE_WEB - 0.1 >= least - 1e-6 { self.posts[i].over = Some(r3(self.to_wall(x, y, left, c).max(least))); }
                continue;
            }
            // the nearest place in this corner of the board where both ends of the pillar have room
            let far = 0.3 * b.w.min(b.d);
            let n = (far / 0.25) as i32;
            let mut near: Vec<(i32, i32)> = (-n..=n).flat_map(|u| (-n..=n).map(move |v| (u, v))).filter(|(u, v)| u * u + v * v <= n * n).collect();
            near.sort_by_key(|(u, v)| (u * u + v * v, *u, *v));
            let found = near.into_iter().find_map(|(u, v)| {
                let (x, y) = (r3(x + f64::from(u) * 0.25), r3(y + f64::from(v) * 0.25));
                let edge = (b.w / 2.0 - (x - self.off[0]).abs()).min(b.d / 2.0 - (y - self.off[1]).abs());
                let room = |up: bool| b.things.iter().filter_map(|t| if up { t.above } else { t.below }).map(|q| -flat_of(q).hit(x, y, 0.0)).fold(f64::INFINITY, f64::min);
                let (r, over) = (self.to_wall(x, y, (room(false) - 0.3).min(2.5), c), self.to_wall(x, y, (room(true) - 0.2).min(1.5).min(self.beside(x, y)), c));
                (edge >= 1.0 && r >= 1.0 && over >= 0.8 && self.posts.iter().enumerate().all(|(k, p)| k == i || (p.x - x).hypot(p.y - y) > p.r + r + WEB)).then_some((x, y, r, over))
            });
            let p = &mut self.posts[i];
            match found { Some((x, y, r, over)) => (p.x, p.y, p.r, p.over) = (x, y, r3(r), Some(r3(over))), None => p.over = None }
        }
    }
    /// How thick a pillar may be beside the holes in the lid.
    fn beside(&self, x: f64, y: f64) -> f64 { self.lid.iter().map(|q| -q.at.hit(x, y, 0.0)).fold(f64::INFINITY, f64::min) - HOLE_WEB }
    /// A pillar stands free or melts into the wall, but never just touches it, and never comes out on the other side.
    fn to_wall(&self, x: f64, y: f64, r: f64, c: &Set) -> f64 { let wall = self.free(x, y); if r > wall - 0.15 && r < wall + 0.3 { wall - 0.15 } else { r.min(wall + c.wall - LINE) } }

    /// From the edge of the board to this wall.
    pub fn gap(&self, l: Look) -> f64 { Look::WALLS.iter().position(|w| *w == l).map_or(0.0, |i| self.gaps[i]) }
    /// How far a wall is flat to both sides of its middle.
    pub fn flat(&self, l: Look) -> f64 { let (o, i) = if matches!(l, Look::Front | Look::Back) { (self.xo - self.ro, self.xi - self.ri) } else { (self.yo - self.ro, self.yi - self.ri) }; o.min(i) }

    fn open(&mut self, t: &Thing, c: &Set) {
        let [x, y] = t.middle();
        match (t.kind, &t.mouth) {
            (Kind::Light, _) => self.lid.push(LidCut { no: t.no, over: Over::Light, at: Flat::at(x, y, [c.light, c.light, c.light / 2.0], 0.0) }),
            (Kind::Button, _) => {
                self.lid.push(LidCut { no: t.no, over: Over::Button, at: Flat::at(x, y, [BUTTON, BUTTON, BUTTON / 2.0], 0.0) });
                let low = r3(self.top + t.high() + 0.2);
                let from = low.max(self.rim - 1.6);
                let collar = (from < self.rim - 0.8).then(|| (r3(from), r3(self.rim - 0.3), BUTTON / 2.0 + 0.85));
                self.pins.push(Pin { no: t.no, x, y, r: BUTTON / 2.0 - 0.25, low, high: r3(self.out + 1.0), collar });
            }
            (_, Some(q)) if q.look == Look::Up => self.lid.push(LidCut { no: t.no, over: Over::Plug, at: Flat::at(q.at, q.up, q.nose, c.room_of(t.no)) }),
            (_, Some(q)) => self.wants.push(self.want(t.no, q, c)),
            _ => {}
        }
        if c.drive && !t.live && t.mouth.as_ref().is_some_and(|q| q.look != Look::Up) {
            // screws that stand close together share one slot
            let mut all: Vec<Flat> = vec![];
            for p in &t.turn {
                let q = Flat::at(p[0], p[1], [DRIVER, DRIVER, DRIVER / 2.0], 0.0);
                match all.iter_mut().find(|a| (a.x0 - q.x0).abs().min((a.y0 - q.y0).abs()) < 0.5 && q.x0 - a.x1 < WEB + 0.4 && a.x0 - q.x1 < WEB + 0.4 && q.y0 - a.y1 < WEB + 0.4 && a.y0 - q.y1 < WEB + 0.4) { Some(a) => *a = Flat { x0: a.x0.min(q.x0), x1: a.x1.max(q.x1), y0: a.y0.min(q.y0), y1: a.y1.max(q.y1), r: a.r }, None => all.push(q) }
            }
            for (i, at) in all.into_iter().enumerate() { self.lid.push(LidCut { no: t.no, over: Over::Driver(i as u32), at }); }
        }
    }

    /// As wide as the nose of the plug where a thin web can stay in front of the socket, as wide as its grip outside of that.
    fn want(&self, no: u32, q: &Mouth, c: &Set) -> Want {
        let room = c.room_of(no);
        let (u, _) = q.look.ways();
        // along the wall seen from outside, which runs the other way on two sides
        let (s, z) = (q.at * (u[0] + u[1]), self.top + q.up);
        let nose = Flat::at(s, z, q.nose, room);
        let deep = self.gap(q.look) + c.wall - q.over - q.reach;
        let plain = |big, plug: [f64; 3], grip| Want { no, look: q.look, big, nose: None, depth: 0.0, plug: [plug[0], plug[1]], grip };
        let Some(g) = q.grip.filter(|_| deep > 1e-6) else { return plain(nose, q.nose, false) };
        let big = Flat::at(s, z, g, room);
        if c.wall - deep < WEB - 1e-6 { plain(big, g, true) } else { Want { no, look: q.look, big, nose: Some(nose), depth: r3(deep), plug: [g[0], g[1]], grip: true } }
    }

    /// Openings of one wall that would leave next to nothing between them become one.
    fn join(&mut self, c: &Set) {
        for look in Look::WALLS {
            let lim = self.flat(look) - 0.5;
            let mut all: Vec<Cut> = self.wants.iter().filter(|w| w.look == look).map(|w| Cut { nos: vec![w.no], look, big: w.big, nose: w.nose, depth: w.depth }).collect();
            all.sort_by(|a, b| a.big.mid()[0].total_cmp(&b.big.mid()[0]));
            let mut i = 0;
            while i + 1 < all.len() {
                let (a, b) = (&all[i], &all[i + 1]);
                if b.big.x0 - a.big.x1 >= JOIN { i += 1; continue; }
                let big = Flat { x0: a.big.x0.min(b.big.x0), x1: a.big.x1.max(b.big.x1), y0: a.big.y0.min(b.big.y0), y1: a.big.y1.max(b.big.y1), r: a.big.r.max(b.big.r).min(2.6) };
                let nos = a.nos.iter().chain(&b.nos).copied().collect();
                all.splice(i..i + 2, [Cut { nos, look, big, nose: None, depth: 0.0 }]);
            }
            let (low, high) = (c.floor + 0.2, self.rim - WEB);
            for mut q in all {
                let want = q.big;
                let Some(big) = want.trim(lim, if q.depth > 0.0 { 1.0 } else { low }, high) else { continue };
                q.big = big;
                q.nose = q.nose.and_then(|n| n.trim(lim, low, high)).filter(|n| n.inside(&q.big));
                if q.nose.is_none() { q.depth = 0.0; match want.trim(lim, low, high) { Some(b) => q.big = b, None => continue } }
                self.cuts.push(q);
            }
        }
    }

    /// Short walls under the lid, wherever nothing is in their way.
    fn rails(&mut self, b: &Board) {
        let (w, low) = (RAIL[0], self.rim - RAIL[1]);
        for look in Look::WALLS {
            let level = matches!(look, Look::Front | Look::Back);
            let (u, n) = look.ways();
            let (half, wall) = if level { (self.xi - self.ri, self.yi) } else { (self.yi - self.ri, self.xi) };
            let (inner, outer) = (wall - PLAY - w, wall - PLAY);
            // the strip it stands on, from one side to the other
            let sign = n[0] + n[1];
            let strip = |lo: f64, hi: f64| { let (a, b) = if sign > 0.0 { (inner, outer) } else { (-outer, -inner) }; if level { Flat { x0: lo, x1: hi, y0: a, y1: b, r: 0.0 } } else { Flat { x0: a, x1: b, y0: lo, y1: hi, r: 0.0 } } };
            let mut free = vec![(-half + 0.5, half - 0.5)];
            let mut block = |lo: f64, hi: f64| { free = free.iter().flat_map(|&(a, b)| [(a, b.min(lo)), (a.max(hi), b)]).filter(|(a, b)| b - a > 1e-9).collect(); };
            let all = strip(-half, half);
            let on = |f: &Flat, more: f64| (f.x0 - more < all.x1 && f.x1 + more > all.x0 && f.y0 - more < all.y1 && f.y1 + more > all.y0).then(|| if level { (f.x0 - more, f.x1 + more) } else { (f.y0 - more, f.y1 + more) });
            for p in &self.posts { let r = p.over.unwrap_or(0.0).max(3.0); if let Some((lo, hi)) = on(&Flat { x0: p.x - r, x1: p.x + r, y0: p.y - r, y1: p.y + r, r }, 0.6) { block(lo, hi); } }
            for q in &self.lid { if let Some((lo, hi)) = on(&q.at, 0.6) { block(lo, hi); } }
            for q in &self.pins { let r = q.collar.map_or(q.r, |c| c.2); if let Some((lo, hi)) = on(&Flat { x0: q.x - r, x1: q.x + r, y0: q.y - r, y1: q.y + r, r }, 0.4) { block(lo, hi); } }
            for a in b.things.iter().filter_map(|t| t.above) { if self.top + a[4] > low - 0.5 && let Some((lo, hi)) = on(&flat_of(a), 0.3) { block(lo, hi); } }
            for q in self.cuts.iter().filter(|q| q.look == look && q.big.y1 > low - 0.2) { let (a, b) = if u[0] + u[1] > 0.0 { (q.big.x0, q.big.x1) } else { (-q.big.x1, -q.big.x0) }; block(a - 0.4, b + 0.4); }
            self.rails.extend(free.into_iter().filter(|(a, b)| b - a >= 4.0).map(|(a, b)| { let f = strip(a, b); Flat { x0: r3(f.x0), x1: r3(f.x1), y0: r3(f.y0), y1: r3(f.y1), r: 0.0 } }));
        }
    }

    pub fn cut_of(&self, no: u32) -> Option<&Cut> { self.cuts.iter().find(|c| c.nos.contains(&no)) }
    /// Whether nothing speaks against printing it.
    pub fn good(&self) -> bool { self.checks.iter().all(|c| c.level != Level::Bad) }
    /// Outside: width, depth and height.
    pub fn size(&self) -> [f64; 3] { [2.0 * self.xo, 2.0 * self.yo, self.out].map(r3) }
    pub fn rail(&self) -> f64 { self.rim - RAIL[1] }
    pub fn air(&self) -> f64 { self.top + AIR }
}

/// The case somebody gets who asks for nothing: the usual numbers, changed until everything fits.
pub fn start(board: Board) -> Case {
    let mut c = Case { board: std::sync::Arc::new(board), ..Case::default() };
    // nothing opens above live parts unless somebody asks for it
    if c.board.live { (c.lights, c.drive) = (false, false); }
    for _ in 0..24 {
        let Ok(s) = Set::of(&c, &Values::default()) else { break };
        let m = Fit::of(&c.board, &s);
        let Some(f) = m.checks.iter().filter(|k| k.level != Level::Ok).find_map(|k| k.fix.as_ref().filter(|f| f.to.iter().all(|(k, _)| k.1 == 0))) else { break };
        let was = c.clone();
        for (k, v) in &f.to { put(&mut c, *k, *v); }
        if c == was { break; }
    }
    c
}
/// Writes one of the numbers.
pub fn put(c: &mut Case, k: Key, v: f64) {
    let v = app_doc::Num::from(r3(v));
    match k { Key("room", no) if no > 0 => { c.own_mut(no).room = Some(v); return; } Key("along", no) => { c.own_mut(no).along = Some(v); return; } Key("wide", _) => { c.wide = Some(v); return; } Key("deep", _) => { c.deep = Some(v); return; } Key("high", _) => { c.high = Some(v); return; } _ => {} }
    let n = match k.0 { "gap" => &mut c.gap, "wall" => &mut c.wall, "floor" => &mut c.floor, "lid" => &mut c.lid, "below" => &mut c.below, "above" => &mut c.above, "corner" => &mut c.corner, "room" => &mut c.room, "post" => &mut c.post, "light" => &mut c.light, "fan" => &mut c.fan_size, _ => return };
    *n = v;
}

#[cfg(test)]
mod tests;
