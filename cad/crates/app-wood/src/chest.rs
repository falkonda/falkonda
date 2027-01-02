//! Boxes and drawers: four walls, a bottom, perhaps a lid and dividers.
use crate::cabinet::slot;
use crate::{Bind, Board, How, Op, Plan, Stuff, Tool, num};
use ecad_say::{Said, say};
use kern_math::{Frame, Vec2, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Floor { None, /** Of the same sheet, held like the walls. */ #[default] Same, /** Thinner, in a groove all around. */ Groove }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lid { #[default] None, /** Held like the bottom, so the box is shut. */ Shut, /** It lies on top, a smaller plate under it keeps it in place. */ Loose }

/// What a box should be. Its front looks along -Y, its left lower corner lies in the beginning.
#[derive(Clone, Debug, PartialEq)]
pub struct Chest {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    /// The three sizes are those inside.
    pub inside: bool,
    pub t: f64,
    /// The sheet of a bottom in a groove.
    pub thin: f64,
    pub how: How,
    pub floor: Floor,
    pub lid: Lid,
    /// So many compartments across and deep.
    pub cells: [usize; 2],
}
impl Default for Chest { fn default() -> Self { Self { w: 300.0, d: 200.0, h: 120.0, inside: false, t: 6.0, thin: 6.0, how: How::default(), floor: Floor::Same, lid: Lid::None, cells: [1, 1] } } }

pub(crate) const LEFT: usize = 0;
pub(crate) const RIGHT: usize = 1;
pub(crate) const FRONT: usize = 2;
const BACK: usize = 3;

/// From the lower edge to the groove of the bottom.
fn lift(h: f64) -> f64 { (h / 8.0).clamp(4.0, 10.0) }

pub fn chest(a: &Chest) -> Result<Plan, Said> {
    let t = a.t;
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let v = Vec3::new;
    let g = (t * 0.45).clamp(1.0, 8.0);
    // what lies under and over the room inside
    let under = match a.floor { Floor::None => 0.0, Floor::Same => t, Floor::Groove => lift(a.h) + a.thin };
    let over = if a.lid == Lid::Shut { t } else if a.lid == Lid::Loose && a.inside { t } else { 0.0 };
    let (w, d, h) = if a.inside { (a.w + 2.0 * t, a.d + 2.0 * t, a.h + under + over) } else { (a.w, a.d, a.h) };
    if w.min(d) < 2.0 * t + 5.0 || h < under + over + 5.0 { return Err(say!("With sheet of {} mm nothing is left inside. Make it larger", num(t))); }
    let mut p = Plan::default();
    // fingers and tails show in front, so the front goes over the whole width then. Everything else hides behind sides that run through
    let wide = matches!(a.how.bind, Bind::Finger | Bind::Dovetail);
    let (sy, fx) = if wide { ((t, d - t), (0.0, w)) } else { ((0.0, d), (t, w - t)) };
    let walls = [
        p.board(Board::between(say!("Left side"), Stuff::Sheet, v(0.0, sy.0, 0.0), v(t, sy.1, h), y, -x)),
        p.board(Board::between(say!("Right side"), Stuff::Sheet, v(w - t, sy.0, 0.0), v(w, sy.1, h), y, x)),
        p.board(Board::between(say!("Front"), Stuff::Sheet, v(fx.0, 0.0, 0.0), v(fx.1, t, h), x, -y)),
        p.board(Board::between(say!("Back"), Stuff::Sheet, v(fx.0, d - t, 0.0), v(fx.1, d, h), x, y)),
    ];
    debug_assert_eq!(walls, [LEFT, RIGHT, FRONT, BACK]);
    let mut held = walls.to_vec();
    if a.floor == Floor::Same { held.push(p.board(Board::between(say!("Bottom"), Stuff::Sheet, v(t, t, 0.0), v(w - t, d - t, t), if w < d { y } else { x }, -z))); }
    if a.lid == Lid::Shut { held.push(p.board(Board::between(say!("Lid"), Stuff::Sheet, v(t, t, h - t), v(w - t, d - t, h), if w < d { y } else { x }, z))); }
    p.hold(&held, &a.how);
    if a.floor == Floor::Groove {
        let z0 = lift(a.h);
        let r = g - 0.5;
        let b = p.board(Board::between(say!("Bottom"), Stuff::Thin, v(t - r, t - r, z0), v(w - t + r, d - t + r, z0 + a.thin), if w < d { y } else { x }, z));
        let play = a.how.play.max(0.2);
        for o in walls { slot(&mut p, b, o, play, play / 2.0 + a.how.mill / 2.0); }
    }
    // the room inside
    let play = a.how.play.max(0.2);
    let (lo, hi) = (v(t, t, under), v(w - t, d - t, h - if a.lid == Lid::None { 0.0 } else { t }));
    if a.lid == Lid::Loose {
        p.board(Board::between(say!("Lid"), Stuff::Sheet, v(0.0, 0.0, h), v(w, d, h + t), if w < d { y } else { x }, z));
        p.board(Board::between(say!("Under the lid"), Stuff::Sheet, v(t + play, t + play, h - t), v(w - t - play, d - t - play, h), if w < d { y } else { x }, -z));
        p.note(say!("Glue the smaller plate under the lid. It keeps the lid in its place"));
    }
    let [nx, ny] = a.cells.map(|n| n.max(1));
    let high = hi.z - lo.z;
    if (nx > 1 || ny > 1) && high < 5.0 { return Err(say!("There is no room for dividers")); }
    let gap = |n: usize, long: f64| (long - (n - 1) as f64 * t) / n as f64;
    let (gx, gy) = (gap(nx, hi.x - lo.x), gap(ny, hi.y - lo.y));
    if gx.min(gy) < 3.0 { return Err(say!("So many compartments do not fit. Take fewer or thinner sheet")); }
    let e = play / 2.0;
    let at = |i: usize, g: f64, o: f64| o + (g + t) * i as f64 + g;
    let name = |n: usize, deep: bool, i: usize| match (n == 2, deep) { (true, true) => say!("Divider front to back"), (true, false) => say!("Divider left to right"), (false, true) => say!("Divider front to back {}", i + 1), (false, false) => say!("Divider left to right {}", i + 1) };
    let deep: Vec<usize> = (0..nx - 1).map(|i| { let q = at(i, gx, lo.x); p.board(Board::between(name(nx, true, i), Stuff::Sheet, v(q, lo.y + e, lo.z), v(q + t, hi.y - e, hi.z), y, x)) }).collect();
    let long: Vec<usize> = (0..ny - 1).map(|i| { let q = at(i, gy, lo.y); p.board(Board::between(name(ny, false, i), Stuff::Sheet, v(lo.x + e, q, lo.z), v(hi.x - e, q + t, hi.z), x, -y)) }).collect();
    // where two cross each is cut halfway, one from above and one from below
    let g = a.how.play / 2.0;
    let mid = lo.z + high / 2.0;
    for (i, b) in deep.iter().enumerate() { for (j, c) in long.iter().enumerate() {
        let (qx, qy) = (at(i, gx, lo.x), at(j, gy, lo.y));
        p.ops.push(Op { board: *b, add: false, tool: upright(v(qx - 1.0, qy - g, mid - g), v(qx + t + 1.0, qy + t + g, hi.z + 1.0)) });
        p.ops.push(Op { board: *c, add: false, tool: upright(v(qx - g, qy - 1.0, lo.z - 1.0), v(qx + t + g, qy + t + 1.0, mid + g)) });
    } }
    Ok(p)
}
/// A block between two corners.
fn upright(a: Vec3, b: Vec3) -> Tool { let s = b - a; Tool::Prism { frame: Frame::WORLD.with_origin(a), at: vec![Vec2::new(0.0, 0.0), Vec2::new(s.x, 0.0), Vec2::new(s.x, s.y), Vec2::new(0.0, s.y)], h: s.z } }
