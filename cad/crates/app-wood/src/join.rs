//! What is cut and drilled where the edge of a board stands on the face of another.
use crate::{free, Meet, Op, Other, Plan, Tool, Use, num};
use ecad_say::say;
use kern_math::{Frame, Vec2, Vec3};

/// How two boards hold together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Bind {
    /// Round pegs, glued in. Nothing shows outside.
    #[default]
    Dowel,
    /// Long screws through the face of one into the edge of the other.
    Screw,
    /// Square tabs that go through: box joints, and tabs in slots.
    Finger,
    /// One sits in a groove of the other.
    Groove,
    /// Slanted tabs in a corner, or a slanted groove where one ends in the middle of the other.
    Dovetail,
    /// Only glued.
    Glue,
}
/// The numbers of a joint. 0 stands for what is usual for these boards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How {
    pub bind: Bind,
    /// How much wider a slot is than what goes in, both sides together.
    pub play: f64,
    /// The mill that cuts it. It leaves round corners, so a square tab needs room there. 0 for a saw or a laser.
    pub mill: f64,
    /// A dowel or a screw: how wide and how long.
    pub d: f64,
    pub long: f64,
    /// From the end to the first one, and at most so far from one to the next.
    pub end: f64,
    pub step: f64,
    /// How wide a finger or a tail is.
    pub wide: f64,
    /// How deep a groove is.
    pub deep: f64,
    /// A groove ends so far before the edge, so that one does not see it.
    pub stop: f64,
}
impl Default for How { fn default() -> Self { Self { bind: Bind::Dowel, play: 0.0, mill: 0.0, d: 0.0, long: 0.0, end: 0.0, step: 0.0, wide: 0.0, deep: 0.0, stop: 0.0 } } }

/// A cut goes so far beyond a face that is open anyway.
const PAST: f64 = 1.0;
/// Material that stays behind a blind hole.
const SKIN: f64 = 3.0;

/// The dowel for an edge as thick as that: its width and its length.
pub fn dowel(t: f64) -> (f64, f64) { if t < 10.0 { (4.0, 20.0) } else if t < 15.0 { (6.0, 30.0) } else if t < 22.0 { (8.0, 35.0) } else { (10.0, 40.0) } }
/// A screw for an edge as thick as that: its name, how wide the hole is where it goes through and where it bites, its head, and its length.
pub fn screw(t: f64) -> (bool, f64, f64, f64, f64) { if t >= 15.0 { (true, 7.0, 5.0, 10.0, 50.0) } else if t >= 11.0 { (false, 4.5, 2.5, 8.0, 40.0) } else { (false, 3.5, 2.0, 6.0, 25.0) } }

/// What a joint takes where no number of its own is given: an edge as thick as `edge` on a face as thick as `face`.
pub fn usual(bind: Bind, edge: f64, face: f64) -> How {
    let h = How { bind, ..How::default() };
    match bind {
        Bind::Dowel => { let q = dowel(edge); How { d: q.0, long: q.1, end: 37.0, step: 160.0, ..h } }
        Bind::Screw => { let q = screw(edge); How { d: if edge >= 15.0 { q.1 } else { q.1 - 0.5 }, long: q.4, end: 37.0, step: 200.0, ..h } }
        Bind::Finger => How { wide: (3.0 * edge).clamp(6.0, 60.0), ..h },
        Bind::Dovetail => How { wide: (2.0 * edge).clamp(8.0, 50.0), ..h },
        Bind::Groove => How { deep: (face / 3.0).round().max(1.0), ..h },
        Bind::Glue => h,
    }
}

/// Places along a line, the first and the last as far from its ends as that, no two further apart than `step`.
pub(crate) fn along(len: f64, end: f64, step: f64) -> Vec<f64> {
    let end = end.min(len / 4.0);
    let n = ((len - 2.0 * end) / step.max(1.0) - 1e-9).ceil().max(1.0) as usize;
    (0..=n).map(|i| end + (len - 2.0 * end) * i as f64 / n as f64).collect()
}
fn pick(given: f64, usual: f64) -> f64 { if given > 1e-9 { given } else { usual } }

/// What is done to both boards where they meet. `other` says what is on the far side, `done` what the joints before this one did.
pub fn join(m: &Meet, how: &How, other: &Other, done: &[Op]) -> Plan {
    let mut p = Plan::default();
    let twin = other.twin;
    // with something on each side both have to fit into the thickness
    let both = twin || !other.cross.is_empty();
    match how.bind {
        Bind::Dowel => dowels(&mut p, m, how, both, done),
        Bind::Screw => screws(&mut p, m, how, other, done),
        Bind::Finger => fingers(&mut p, m, how, other),
        Bind::Groove => groove(&mut p, m, how, both, 0.0),
        Bind::Dovetail => if m.corner() { tails(&mut p, m, how) } else { groove(&mut p, m, how, both, 1.0) },
        Bind::Glue => {}
    }
    p
}

fn dowels(p: &mut Plan, m: &Meet, h: &How, twin: bool, done: &[Op]) {
    let like = usual(Bind::Dowel, m.ta, m.tb);
    let (d, long) = (pick(h.d, like.d), pick(h.long, like.long));
    // with one on each side both have to fit into the thickness
    let room = if twin { (m.tb - SKIN) / 2.0 } else { m.tb - SKIN };
    let deep = room.min(long * 0.4).min(12.0_f64.max(long / 3.0));
    if d > m.ta * 0.6 { let q = dowel(m.ta).0; p.note(if q < d && q <= m.ta * 0.6 { say!("A dowel of {} mm is too thick for an edge of {} mm. Take {} mm", num(d), num(m.ta), num(q)) } else { say!("An edge of {} mm is too thin for dowels, so none are drilled. Take fingers or a groove", num(m.ta)) }); return; }
    if deep < 4.0 { p.note(say!("A board of {} mm is too thin for dowels, so none are drilled. Take fingers or a groove", num(m.tb))); return; }
    let at = along(m.len, pick(h.end, like.end), pick(h.step, like.step));
    let at = settle(p, m, at, |s| { let q = m.p(s, m.ta / 2.0, 0.0); free(done, m.b, q, m.n, d, deep) && free(done, m.a, q, -m.n, d, long - deep + 2.0) });
    for s in &at {
        let q = m.p(*s, m.ta / 2.0, 0.0);
        p.drill(m.b, q, m.n, d, deep, Use::Dowel);
        // a little deeper, so that the glue has room and both close
        p.drill(m.a, q, -m.n, d, long - deep + 2.0, Use::Dowel);
    }
    p.fit(say!("Dowel {} × {}", num(d), num(long)), at.len());
}

/// Moves those that would run into a hole that is there already. At the corners of three boards that happens easily.
fn settle(p: &mut Plan, m: &Meet, at: Vec<f64>, ok: impl Fn(f64) -> bool) -> Vec<f64> {
    let n = at.len();
    let out: Vec<f64> = at.into_iter().filter_map(|s| {
        // towards the middle first, and not nearer to the end than it was
        let way = if s < m.len / 2.0 { 1.0 } else { -1.0 };
        (0..=32).flat_map(|i| [s + way * 2.0 * f64::from(i), s - way * 2.0 * f64::from(i)]).find(|q| *q >= s.min(m.len - s).min(15.0) - 1e-9 && *q <= m.len - s.min(m.len - s).min(15.0) + 1e-9 && ok(*q))
    }).collect();
    if out.len() < n { p.note(say!("At a corner where three boards meet there is no room for all dowels or screws. One is left out")); }
    out
}

fn screws(p: &mut Plan, m: &Meet, h: &How, other: &Other, done: &[Op]) {
    let (twin, second) = (other.twin, other.second);
    let (confirmat, mut pass, mut bite, mut head, _) = screw(m.ta);
    let like = usual(Bind::Screw, m.ta, m.tb);
    if h.d > 1e-9 { let k = h.d / if confirmat { 7.0 } else { pass - 0.5 }; (pass, bite, head) = (pass * k, bite * k, head * k); }
    let long = pick(h.long, like.long);
    let called = if confirmat { say!("Confirmat screw {} × {}", num(pass), num(long)) } else { say!("Chipboard screw {} × {}", num(pass - 0.5), num(long)) };
    if m.ta < 9.0 { p.note(say!("Screws split an edge of {} mm, so none are drilled. Take fingers or a groove", num(m.ta))); return; }
    if long < m.tb + 2.0 * bite { p.note(say!("A screw of {} mm hardly reaches through a board of {} mm. Take a longer one", num(long), num(m.tb))); }
    if twin { p.note(say!("Two boards stand back to back. Their screws go in beside each other, so screw on one of them first")); }
    let mut at = along(m.len, pick(h.end, like.end), pick(h.step, like.step));
    // beside those of the one behind
    if second { let by = (2.0 * head).min(m.len / 8.0); for s in &mut at { *s += if *s < m.len / 2.0 { by } else { -by }; } at.dedup_by(|a, b| (*a - *b).abs() < head); }
    // nobody gets at a screw with a board in front of it
    let bites = (long - m.tb + 2.0).max(5.0);
    let covered = |s: f64| other.cross.iter().any(|(a, b, _)| s > a - head / 2.0 - 1.0 && s < b + head / 2.0 + 1.0);
    let at = settle(p, m, at, |s| !covered(s) && free(done, m.b, m.p(s, m.ta / 2.0, m.tb), -m.n, pass.max(head), m.tb) && free(done, m.a, m.p(s, m.ta / 2.0, 0.0), -m.n, bite, bites));
    for s in &at {
        let out = m.p(*s, m.ta / 2.0, m.tb);
        p.ops.push(Op { board: m.b, add: false, tool: Tool::Drill { at: out, dir: -m.n, d: pass, deep: m.tb, sink: Some(head), what: Use::Screw } });
        p.drill(m.a, m.p(*s, m.ta / 2.0, 0.0), -m.n, bite, bites, Use::Pilot);
    }
    p.fit(called, at.len());
}

/// A block between places of a joint: along, across, and into the other board.
fn block(m: &Meet, (u0, u1): (f64, f64), (w0, w1): (f64, f64), (n0, n1): (f64, f64)) -> Tool {
    // seen along w, so that fingers and tails are drawn in the plane of the board that has them
    shape(m, &[(u0, n0), (u1, n0), (u1, n1), (u0, n1)], (w0, w1))
}
/// Corners given along and into the other board, from one place across to another.
fn shape(m: &Meet, at: &[(f64, f64)], (w0, w1): (f64, f64)) -> Tool { flat(m.p(0.0, w0, 0.0), m.w, m.u, m.n, at, w1 - w0) }
/// Corners given across and into the other board, all along.
fn rail(m: &Meet, at: &[(f64, f64)], (u0, u1): (f64, f64)) -> Tool { flat(m.p(u0, 0.0, 0.0), m.u, m.w, m.n, at, u1 - u0) }
fn flat(o: Vec3, z: Vec3, x: Vec3, y: Vec3, at: &[(f64, f64)], h: f64) -> Tool {
    let f = Frame::new(o, z, x).unwrap_or(Frame::WORLD);
    let mut at: Vec<Vec2> = at.iter().map(|(a, b)| { let q = f.to_local(o + x * *a + y * *b); Vec2::new(q.x, q.y) }).collect();
    if (0..at.len()).map(|i| at[i].cross(at[(i + 1) % at.len()])).sum::<f64>() < 0.0 { at.reverse(); }
    Tool::Prism { frame: f, at, h }
}
/// How far across a slot goes: with its play, and out where the board ends.
fn across(m: &Meet, g: f64) -> (f64, f64) { (if m.flush[0] { -PAST } else { -g }, if m.flush[1] { m.ta + PAST } else { m.ta + g }) }

/// Cuts a line into an odd number of pieces, near to a wanted width. The first and the last stay with the board that is stood on.
pub(crate) fn pieces(len: f64, want: f64) -> usize { let n = (len / want).round().max(3.0) as usize; if n % 2 == 1 { n } else if (len / n as f64) > want { n + 1 } else { n - 1 } }

fn fingers(p: &mut Plan, m: &Meet, h: &How, other: &Other) {
    let (twin, second) = (other.twin, other.second);
    let want = pick(h.wide, usual(Bind::Finger, m.ta, m.tb).wide);
    let n = pieces(m.len, want);
    let c = m.len / n as f64;
    if c < 1.0_f64.max(h.mill * 1.05) { p.note(if h.mill > 0.0 { say!("Between the fingers stay {} mm, too little for a mill of {} mm", num(c), num(h.mill)) } else { say!("These fingers are very narrow") }); }
    if twin && second { p.note(say!("Two boards stand back to back, so each of their slots goes only halfway through the board between them. A mill can do that, a laser can not")); }
    // back to back each goes in halfway
    let deep = if twin { m.tb / 2.0 } else { m.tb };
    let g = h.play / 2.0;
    let r = h.mill / 2.0;
    for i in (1..n).step_by(2) {
        let (s, e) = (c * i as f64, c * (i + 1) as f64);
        // two that go through at one place would meet, so one of them leaves it to the other
        if other.cross.iter().any(|(a, b, away)| *away && *a < e + g + 1.0 && *b > s - g - 1.0) { continue; }
        p.ops.push(Op { board: m.a, add: true, tool: block(m, (s, e), (0.0, m.ta), (0.0, deep)) });
        let (w0, w1) = across(m, g);
        p.ops.push(Op { board: m.b, add: false, tool: block(m, (s - g, e + g), (w0, w1), (-PAST, if twin { deep } else { m.tb + PAST })) });
        if r > 0.0 {
            let k = r * std::f64::consts::FRAC_1_SQRT_2;
            // in the corners of the slot that are not open
            for (u, su) in [(s - g, k), (e + g, -k)] { for (w, sw, open) in [(w0, k, m.flush[0]), (w1, -k, m.flush[1])] {
                if open { continue; }
                p.ops.push(Op { board: m.b, add: false, tool: Tool::Drill { at: m.p(u + su, w + sw, if twin { 0.0 } else { -PAST }), dir: m.n, d: h.mill, deep: if twin { deep } else { m.tb + 2.0 * PAST }, sink: None, what: Use::Corner } });
            } }
            // beside the foot of each finger
            for u in [s - k, e + k] { p.ops.push(Op { board: m.a, add: false, tool: Tool::Drill { at: m.p(u, -PAST, k), dir: m.w, d: h.mill, deep: m.ta + 2.0 * PAST, sink: None, what: Use::Corner } }); }
        }
    }
}

/// How much a tail widens: 1 in 7.
const LEAN: f64 = 1.0 / 7.0;
fn tails(p: &mut Plan, m: &Meet, h: &How) {
    let want = pick(h.wide, usual(Bind::Dovetail, m.ta, m.tb).wide);
    // a tail and a pin together
    let n = (m.len / (want * 1.6)).round().max(1.0) as usize;
    let c = m.len / n as f64;
    let g = h.play / 2.0;
    let half = c * 0.3;
    let (foot, tip) = (half - m.tb * LEAN / 2.0, half + m.tb * LEAN / 2.0);
    if foot < 1.0 || c / 2.0 - tip < 1.0 { p.note(say!("There is no room for a tail here. Take fingers")); return; }
    for i in 0..n {
        let mid = c * (i as f64 + 0.5);
        let at = |w: f64, n0: f64, n1: f64| { let k = |n: f64| foot + n * LEAN + w; [(mid - k(n0), n0), (mid + k(n0), n0), (mid + k(n1), n1), (mid - k(n1), n1)] };
        p.ops.push(Op { board: m.a, add: true, tool: shape(m, &at(0.0, 0.0, m.tb), (0.0, m.ta)) });
        p.ops.push(Op { board: m.b, add: false, tool: shape(m, &at(g, -PAST, m.tb + PAST), across(m, g)) });
    }
}

/// One board in a groove of the other, `slant` 1 for a groove that is wider at its floor.
fn groove(p: &mut Plan, m: &Meet, h: &How, twin: bool, slant: f64) {
    let most = if twin { m.tb / 2.0 - 1.5 } else { m.tb - SKIN.min(m.tb / 2.0) };
    let deep = pick(h.deep, usual(Bind::Groove, m.ta, m.tb).deep).min(most);
    if h.deep > most + 1e-9 { p.note(say!("A groove of {} mm goes too deep into a board of {} mm. It is {} mm now", num(h.deep), num(m.tb), num(deep))); }
    let g = h.play / 2.0;
    let lean = slant * 0.2;
    if slant > 0.0 && !m.open[0] && !m.open[1] { p.note(say!("A slanted groove has to begin at an edge, or nothing can be pushed into it")); }
    // where the edge is open it may stop before
    let stop = [0, 1].map(|i| if m.open[i] { h.stop.min(m.len / 3.0) } else { 0.0 });
    let (s, e) = (stop[0], m.len - stop[1]);
    // a groove that ends inside of the board has round corners from the mill, so it goes on a little
    let end = |i: usize| if m.open[i] && stop[i] == 0.0 { PAST } else { g + h.mill / 2.0 };
    let foot = deep * lean;
    let at = |w: f64, n0: f64, n1: f64| { let k = |n: f64| foot - n * lean - w; [(k(n0), n0), (m.ta - k(n0), n0), (m.ta - k(n1), n1), (k(n1), n1)] };
    p.ops.push(Op { board: m.a, add: true, tool: rail(m, &at(0.0, 0.0, deep), (s, e)) });
    let mut cut = at(g, -PAST, deep + g);
    // at the end of the board nothing stays beside it
    if slant == 0.0 { let (w0, w1) = across(m, g); for c in &mut cut { c.0 = if c.0 < m.ta / 2.0 { w0 } else { w1 }; } }
    p.ops.push(Op { board: m.b, add: false, tool: rail(m, &cut, (s - end(0), e + end(1))) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Board, Fit, Stuff, meets};
    fn two(t: f64) -> Vec<Board> {
        // one lies, one stands on its end
        vec![Board::between("a", Stuff::Sheet, Vec3::new(0.0, 0.0, t), Vec3::new(t, 300.0, 400.0), Vec3::Z, -Vec3::X), Board::between("b", Stuff::Sheet, Vec3::ZERO, Vec3::new(500.0, 300.0, t), Vec3::X, Vec3::Z)]
    }
    #[test]
    fn an_edge_on_a_face_is_found_once() {
        let m = meets(&two(18.0));
        assert_eq!(m.len(), 1);
        let m = &m[0];
        assert_eq!((m.a, m.b, m.len, m.ta, m.tb), (0, 1, 300.0, 18.0, 18.0));
        assert_eq!(m.open, [true, true]);
        assert!(m.corner() && m.flush[0] != m.flush[1]);
        assert!(m.n.dist(-Vec3::Z) < 1e-12);
    }
    #[test]
    fn dowels_stand_evenly_and_on_both_sides() {
        assert_eq!(along(300.0, 37.0, 160.0), vec![37.0, 150.0, 263.0]);
        assert_eq!(along(100.0, 37.0, 160.0), vec![25.0, 75.0]);
        let m = meets(&two(18.0));
        let p = join(&m[0], &How::default(), &Other::default(), &[]);
        assert_eq!(p.ops.len(), 6);
        assert_eq!(p.fits, vec![Fit { name: "Dowel 8 × 35".into(), n: 3 }]);
        // together as deep as the dowel is long and 2 mm more
        let deep = |b: usize| p.ops.iter().find(|o| o.board == b).map(|o| if let Tool::Drill { deep, .. } = o.tool { deep } else { 0.0 }).unwrap();
        assert_eq!((deep(1), deep(0)), (12.0, 25.0));
    }
    #[test]
    fn fingers_leave_the_ends_to_the_other_board() { assert_eq!((pieces(300.0, 54.0), pieces(100.0, 9.0), pieces(10.0, 20.0), pieces(120.0, 20.0)), (5, 11, 3, 5)); }
}
