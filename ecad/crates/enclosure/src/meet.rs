//! Whether plugs, buttons, lamps and screens meet their openings.
//!
//! Rays run through the case along the way that a plug goes, from outside, and tell where there is material. So
//! nothing has to be known about how the case was drawn: any opening counts, whatever its shape and its slopes.

use ecad_say::{Said, say};
use crate::case::Case;
use crate::fitted::Seat;
use crate::tree::{P, add, dot, mul, size};
use crate::want::{Outline, Want, What, mm};
use rayon::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    /// It fits.
    Good,
    /// Worth knowing, and often meant so.
    Note,
    /// Look at it: it may fit badly.
    Doubt,
    /// It can't work.
    Wrong,
}

/// How a part and the case meet.
#[derive(Clone, PartialEq, Debug)]
pub struct Meeting {
    /// Its number among the footprints of the board.
    pub footprint: usize,
    pub name: String,
    /// `USB-C`, `button`.
    pub what: Said,
    pub level: Level,
    /// One line that says it all.
    pub title: Said,
    /// What to do about it. Empty if there is nothing to do.
    pub help: Said,
    /// The room between it and the edges of its opening: left, right, below and above, as one sees it who looks at the
    /// case from outside. Endless where there is no edge near.
    pub gaps: Option<[f64; 4]>,
    /// How far the opening is from where it should be, to the right and up.
    pub off: Option<[f64; 2]>,
    /// How far the front of the part lies behind the outside of the case. Below zero if it sticks out.
    pub behind: Option<f64>,
    /// The front of the part in the coordinates of the case, and the way out.
    pub at: P,
    pub out: P,
    /// To the right and up.
    pub across: P,
    pub up: P,
}

/// Openings with more room than this at a side, in millimetres, are not made for the part alone.
const LOOSE: f64 = 3.0;
/// No edge is looked for further away.
const FAR: f64 = 6.5;
/// Less room than this is not enough: cases come out that much smaller or larger.
const TIGHT: f64 = 0.2;
/// An opening is moved if its middle is this far from where it should be.
const OFF: f64 = 0.3;
/// Less than this is only touching.
const TOUCH: f64 = 0.02;
/// How round the end of a finger is, and how far its flesh gives way.
const FINGER: f64 = 8.0;
const FLESH: f64 = 1.0;

/// What one sees who looks at a part from outside, along the way that a plug goes.
struct Sight<'a> {
    case: &'a Case,
    /// Pieces that are no case.
    own: &'a [usize],
    at: P,
    out: P,
    across: P,
    up: P,
    /// Where the rays begin, before the case.
    far: f64,
    /// Light goes through.
    sees: bool,
}

/// Material on a ray: which piece, and from where to where before the front of the part.
type Matter = (usize, f64, f64);

impl<'a> Sight<'a> {
    fn new(case: &'a Case, seat: &Seat, want: &Want, own: &'a [usize]) -> Sight<'a> {
        let (at, out) = (seat.point(want.at), seat.direction(want.out));
        let corner: P = std::array::from_fn(|k| if out[k] > 0.0 { case.room[1][k] } else { case.room[0][k] });
        let far = (dot(corner, out) - dot(at, out)).max(0.0) + 1.0;
        let sees = matches!(want.what, What::Lamp | What::Screen);
        Sight { case, own, at, out, across: seat.direction(want.across), up: seat.direction(want.up), far, sees }
    }

    /// The material at a place beside the middle, the outermost last.
    fn matter(&self, u: f64, v: f64) -> Vec<Matter> {
        let on = add(self.at, add(mul(self.across, u), mul(self.up, v)));
        let all = self.case.tree.inside(add(on, mul(self.out, self.far)), mul(self.out, -1.0), f64::INFINITY);
        let is_seen = |of: usize| !self.own.contains(&of) && !(self.sees && self.case.pieces[of].is_clear);
        let mut out: Vec<Matter> = all.into_iter().map(|(of, a, b)| (of as usize, self.far - b, self.far - a)).filter(|m| is_seen(m.0)).collect();
        out.reverse();
        out
    }

    /// Whether nothing is there from so far before the front on, or behind it if below zero.
    fn is_free(&self, u: f64, v: f64, from: f64) -> bool {
        self.matter(u, v).iter().all(|m| m.2 <= from + TOUCH)
    }

    /// Whether nothing is beside the part itself, so far behind its front.
    fn is_free_beside(&self, u: f64, v: f64, deep: f64) -> bool {
        self.matter(u, v).iter().all(|m| m.2 <= -deep || m.1 >= -TOUCH)
    }
}

/// How far the edge of a free place is beside a point in it, in one of the directions left, right, down and up.
fn edge(free: &impl Fn(f64, f64) -> bool, [u, v]: [f64; 2], side: usize, most: f64) -> f64 {
    const STEP: f64 = 0.1;
    let at = |far: f64| match side {
        0 => free(u - far, v),
        1 => free(u + far, v),
        2 => free(u, v - far),
        _ => free(u, v + far),
    };
    let mut far = 0.0;
    while far < most {
        let next = far + STEP;
        if !at(next) {
            let (mut a, mut b) = (far, next);
            while b - a > 0.002 {
                let half = (a + b) / 2.0;
                if at(half) { a = half } else { b = half }
            }
            return (a + b) / 2.0;
        }
        far = next;
    }
    f64::INFINITY
}

/// The room around an outline whose middle is in a free place: left, right, below and above. Below zero where
/// material is in the way.
fn gaps(free: &(impl Fn(f64, f64) -> bool + Sync), o: &Outline) -> [f64; 4] {
    let mut out = [f64::INFINITY; 4];
    let all: Vec<(usize, f64)> = (0..4).flat_map(|s| [-0.6, -0.3, 0.0, 0.3, 0.6].map(|k| (s, k))).collect();
    let found: Vec<(usize, f64)> = all
        .into_par_iter()
        .filter_map(|(side, k)| {
            let is_up = side >= 2;
            let off = k * if is_up { o.wide } else { o.high } / 2.0;
            let from = if is_up { [off, 0.0] } else { [0.0, off] };
            let own = o.reach(off, is_up);
            free(from[0], from[1]).then(|| (side, edge(free, from, side, own + FAR) - own))
        })
        .collect();
    for (side, gap) in found {
        out[side] = out[side].min(gap);
    }
    out
}

/// How far the middle of an opening is to the right and up of where it should be. Only where both edges are near.
fn off(g: &[f64; 4]) -> [f64; 2] {
    let one = |a: f64, b: f64| if a < LOOSE && b < LOOSE { (b - a) / 2.0 } else { 0.0 };
    [one(g[0], g[1]), one(g[2], g[3])]
}

/// Whether the case is open before a part, from 0 to 1.
pub(crate) fn is_open(case: &Case, seat: &Seat, want: &Want, own: &[usize]) -> f64 {
    let sight = Sight::new(case, seat, want, own);
    let o = match want.what {
        What::Plug(p) => p.nose.unwrap_or(want.front),
        _ => want.front,
    };
    let at = [[0.0, 0.0], [0.35, 0.0], [-0.35, 0.0], [0.0, 0.35], [0.0, -0.35]];
    let is_free = |[x, y]: &[f64; 2]| {
        let all = sight.matter(x * o.wide, y * o.high);
        // The cap of a button is a piece of its own, and as good as an opening.
        let is_cap = |m: &Matter| matches!(want.what, What::Button) && !is_shell(case, m.0);
        all.iter().all(|m| m.2 <= TOUCH || is_cap(m))
    };
    at.iter().filter(|a| is_free(a)).count() as f64 / at.len() as f64
}

/// Whether a piece is a wall or a lid, and nothing small in it.
fn is_shell(case: &Case, piece: usize) -> bool {
    if case.pieces[piece].guest.is_some() {
        return true;
    }
    let (own, all) = (size(case.pieces[piece].room), size(case.room));
    (0..3).filter(|&k| own[k] > 0.55 * all[k]).count() >= 2
}

/// `0.5 mm to the right and 0.3 mm up`, as seen from outside.
fn toward([u, v]: [f64; 2], least: f64) -> Said {
    let is_far = |d: f64| d.abs() >= least;
    let across = is_far(u).then(|| if u < 0.0 { say!("{:.1} mm to the left", -u) } else { say!("{:.1} mm to the right", u) });
    let along = is_far(v).then(|| if v < 0.0 { say!("{:.1} mm down", -v) } else { say!("{:.1} mm up", v) });
    match (across, along) {
        (Some(a), Some(b)) => say!("{a} and {b}"),
        (a, b) => a.or(b).unwrap_or_default(),
    }
}

/// Of the sides in the order of [`Meeting::gaps`].
fn at_side(side: usize) -> Said {
    match side {
        0 => say!("at the left"),
        1 => say!("at the right"),
        2 => say!("below"),
        _ => say!("above"),
    }
}

fn gap_at(side: usize, gap: f64) -> Said {
    match side {
        0 => say!("{gap:.1} mm at the left"),
        1 => say!("{gap:.1} mm at the right"),
        2 => say!("{gap:.1} mm below"),
        _ => say!("{gap:.1} mm above"),
    }
}

fn narrowest(g: &[f64; 4]) -> (usize, f64) {
    g.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, f64::INFINITY))
}

/// `0.1 mm at the left, 1.1 mm at the right`.
fn around(g: &[f64; 4]) -> Said {
    let near = g.iter().enumerate().filter(|(_, g)| **g < LOOSE);
    Said::join(near.map(|(side, g)| gap_at(side, tenths(*g))), ", ")
}

/// An opening that is somewhere else than it should be.
struct Beside {
    /// Its middle, to the right and up of the part.
    off: [f64; 2],
}

/// The nearest opening that no other part has. `least` is how large it has to be.
fn beside(sight: &Sight, least: [f64; 2], others: &[[f64; 2]]) -> Option<Beside> {
    const STEP: f64 = 0.4;
    const ROUND: i32 = 25;
    let free = |u: f64, v: f64| sight.is_free(u, v, 0.0);
    let mut at: Vec<[f64; 2]> = (-ROUND..=ROUND).flat_map(|i| (-ROUND..=ROUND).map(move |j| [f64::from(i) * STEP, f64::from(j) * STEP])).collect();
    let far = |p: &[f64; 2]| p[0].hypot(p[1]);
    at.retain(|p| far(p) <= STEP * f64::from(ROUND));
    at.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let open: Vec<bool> = at.par_iter().map(|p| free(p[0], p[1])).collect();
    // The first ones are all in the same opening, so a few are enough.
    for p in at.iter().zip(open).filter(|p| p.1).map(|p| *p.0).step_by(7).take(12) {
        let mut middle = p;
        let mut g = [0.0; 4];
        for _ in 0..3 {
            g = [0, 1, 2, 3].map(|s| edge(&free, middle, s, 2.0 * FAR + 8.0));
            if g.iter().any(|v| !v.is_finite()) {
                break;
            }
            middle = [middle[0] + (g[1] - g[0]) / 2.0, middle[1] + (g[3] - g[2]) / 2.0];
        }
        let is_large = g[0] + g[1] >= least[0] && g[2] + g[3] >= least[1];
        let is_taken = others.iter().any(|o| {
            let d = [o[0] - middle[0], o[1] - middle[1]];
            d[0].abs() < (g[0] + g[1]) / 2.0 && d[1].abs() < (g[2] + g[3]) / 2.0
        });
        if g.iter().all(|v| v.is_finite()) && is_large && !is_taken {
            return Some(Beside { off: middle });
        }
    }
    None
}

/// Looks at everything that wants something of the case. `own` are pieces of the file that are no case.
pub fn meetings(case: &Case, seat: &Seat, wants: &[Want], own: &[usize]) -> Vec<Meeting> {
    let mut out = in_order(case, seat, wants, own);
    by_weight(&mut out);
    out
}

/// The worst first.
pub(crate) fn by_weight(all: &mut [Meeting]) {
    all.sort_by(|a, b| b.level.cmp(&a.level).then_with(|| a.name.cmp(&b.name)));
}

/// The same, one for each want and in their order.
pub(crate) fn in_order(case: &Case, seat: &Seat, wants: &[Want], own: &[usize]) -> Vec<Meeting> {
    wants.par_iter().enumerate().map(|(i, w)| meeting(case, seat, wants, i, w, own)).collect()
}

fn meeting(case: &Case, seat: &Seat, all: &[Want], index: usize, want: &Want, own: &[usize]) -> Meeting {
    let sight = Sight::new(case, seat, want, own);
    let others: Vec<[f64; 2]> = all
        .iter()
        .enumerate()
        .filter(|(i, w)| *i != index && dot(w.out, want.out) > 0.9)
        .map(|(_, w)| {
            let d = crate::tree::sub(w.at, want.at);
            [dot(d, want.across), dot(d, want.up)]
        })
        .collect();
    let look = Look { sight: &sight, want, others: &others };
    let what = match want.what {
        What::Plug(p) => Said::known(p.name),
        What::Button => say!("button"),
        What::Knob => say!("knob"),
        What::Lamp => say!("lamp"),
        What::Screen => say!("screen"),
        What::Hears => say!("sound or air"),
    };
    let mut out = Meeting {
        footprint: want.footprint,
        name: want.name.clone(),
        what,
        level: Level::Good,
        title: Said::default(),
        help: Said::default(),
        gaps: None,
        off: None,
        behind: None,
        at: sight.at,
        out: sight.out,
        across: sight.across,
        up: sight.up,
    };
    match want.what {
        What::Plug(p) => look.plug(&p, &mut out),
        What::Button => look.button(&mut out),
        What::Knob => look.knob(&mut out),
        What::Lamp => look.lamp(&mut out),
        What::Screen => look.screen(&mut out),
        What::Hears => look.hears(&mut out),
    }
    if want.is_guess && out.level > Level::Note {
        out.help = std::mem::take(&mut out.help).then(say!("There is no 3D model of this part, so its place is an estimate."), " ");
    }
    out
}

struct Look<'a> {
    sight: &'a Sight<'a>,
    want: &'a Want,
    others: &'a [[f64; 2]],
}

fn say(out: &mut Meeting, level: Level, title: Said, help: Said) {
    (out.level, out.title, out.help) = (level, title, help);
}

impl Look<'_> {
    /// How far the outside of the wall around an opening is before the front of the part.
    fn wall(&self, o: &Outline, g: &[f64; 4], deep: f64) -> Option<f64> {
        let mut out: Option<f64> = None;
        for (side, gap) in g.iter().enumerate().filter(|(_, g)| g.is_finite()) {
            let far = o.reach(0.0, side >= 2) + gap + 0.15;
            let at = [[-far, 0.0], [far, 0.0], [0.0, -far], [0.0, far]][side];
            let own = self.sight.matter(at[0], at[1]).iter().filter(|m| m.2 > -deep).map(|m| m.2).fold(f64::NEG_INFINITY, f64::max);
            if own.is_finite() {
                out = Some(out.map_or(own, |o| o.max(own)));
            }
        }
        out
    }

    /// Tells that the opening is not in the middle, if so.
    fn moved(&self, out: &mut Meeting, g: &[f64; 4], what: &Said) -> bool {
        let d = off(g);
        out.off = Some(d);
        if d[0].abs().max(d[1].abs()) < OFF {
            return false;
        }
        let title = say!("The opening for {what} is {} too far {}", mm1(d), side_words(d));
        say(out, Level::Doubt, title, say!("Move the opening {}, or the part the other way. Room now: {}.", toward([-d[0], -d[1]], 0.1), around(g)));
        true
    }

    fn plug(&self, plug: &crate::want::Plug, out: &mut Meeting) {
        let (w, s) = (self.want, self.sight);
        let nose = plug.nose.unwrap_or(w.front);
        let what = say!("{} ({})", w.name, Said::known(plug.name));
        let ahead = |u: f64, v: f64| s.is_free(u, v, 0.0);
        if !ahead(0.0, 0.0) {
            let found = beside(s, [0.5 * nose.wide, 0.5 * nose.high], self.others);
            return match found {
                Some(b) => {
                    out.off = Some(b.off);
                    say(out, Level::Wrong, say!("The opening for {what} is {}, so no plug goes in", toward(b.off, 0.1)), say!("Move the opening {}, or the part.", toward(b.off.map(|v| -v), 0.1)));
                }
                None if plug.is_outer => say(out, Level::Wrong, say!("The case is closed in front of {what}"), say!("Make an opening of at least {} there.", nose.says())),
                None => say(out, Level::Note, say!("The case is closed in front of {what}"), say!("Fine if what goes there stays inside, or the cable leaves the case somewhere else.")),
            };
        }
        let mut g = gaps(&ahead, &nose);
        let mut outline = nose;
        let deep = w.deep.min(6.0);
        if g.iter().all(|g| *g > LOOSE) {
            // The socket reaches through the wall, or there is none.
            let beside = |u: f64, v: f64| s.is_free_beside(u, v, deep);
            let own = gaps(&beside, &w.front);
            if own.iter().any(|g| *g < LOOSE) {
                (g, outline) = (own, w.front);
            }
        }
        if g.iter().all(|g| *g > LOOSE) {
            return say(out, Level::Good, say!("Nothing is in the way of {what}"), Said::default());
        }
        out.gaps = Some(g);
        out.behind = self.wall(&outline, &g, deep);
        let (side, least) = narrowest(&g);
        if least < -TOUCH && outline == nose {
            return say(
                out,
                Level::Wrong,
                say!("The plug for {what} doesn't go in: {:.1} mm are missing {}", -least, at_side(side)),
                say!("The plug is {}. {}", nose.says(), widen(&ahead, &nose, &g)),
            );
        }
        let behind = out.behind.unwrap_or(0.0);
        // Openings are often made for the grip, also where the plug would go in without.
        let outside = |u: f64, v: f64| s.is_free(u, v, plug.reach.min(behind - 0.05).max(0.0));
        let around_grip = plug.grip.filter(|_| outline == nose).map(|grip| (grip, gaps(&outside, &grip)));
        let mut least = (side, least);
        if let Some((grip, own)) = around_grip.filter(|_| behind > plug.reach) {
            let (side, lack) = narrowest(&own);
            if lack < -TOUCH {
                let short = behind - plug.reach;
                let level = if short < 0.3 { Level::Doubt } else { Level::Wrong };
                out.gaps = Some(own);
                let cure = shifted(&outside, &grip, &own).map_or_else(|| say!("Make the opening at least {} there", Outline::new(grip.wide + 0.6, grip.high + 0.6, grip.round).says()), |by| say!("The opening is large enough: move it {by}"));
                return say(
                    out,
                    level,
                    say!("The plug for {what} stops {short:.1} mm before it is in: its grip is too large for the opening, by {:.1} mm {}", -lack, at_side(side)),
                    say!("The socket lies {behind:.1} mm behind the outside of the case. {cure}, or bring the socket closer. Grips differ from cable to cable."),
                );
            }
            if lack < least.1 {
                least = (side, lack);
                out.gaps = Some(own);
            }
        }
        for own in std::iter::once(g).chain(around_grip.map(|a| a.1)) {
            if self.moved(out, &own, &what) {
                out.gaps = Some(own);
                return;
            }
        }
        let (side, least) = least;
        if least < TIGHT {
            return say(out, Level::Doubt, say!("The opening for {what} is tight: {:.1} mm of room {}", least.max(0.0), at_side(side)), say!("Printed cases come out up to 0.2 mm smaller. Make it a little larger."));
        }
        say(out, Level::Good, say!("The plug for {what} goes in, with {} of room", mm((least * 10.0).round() / 10.0)), Said::default());
    }

    fn button(&self, out: &mut Meeting) {
        let (w, s) = (self.want, self.sight);
        let what = say!("{} (button)", w.name);
        let all = s.matter(0.0, 0.0);
        if let Some(first) = all.iter().find(|m| m.2 > TOUCH) {
            let last = all.last().unwrap_or(first);
            if !is_shell(s.case, first.0) && last.0 == first.0 {
                return self.cap(first, &what, out);
            }
            let found = beside(s, [1.0, 1.0], self.others).filter(|b| b.off[0].hypot(b.off[1]) < 8.0);
            if let Some(b) = found {
                out.off = Some(b.off);
                return say(out, Level::Wrong, say!("The opening for {what} is {}, so the case covers it", toward(b.off, 0.1)), say!("Move the opening {}, or the button.", toward(b.off.map(|v| -v), 0.1)));
            }
            let thick = first.2 - first.1.max(0.0);
            if first.1 < 1.0 && thick < 1.2 {
                return say(out, Level::Note, say!("{what} is pressed through a wall of {thick:.1} mm, {:.1} mm above it", first.1.max(0.0)), say!("Works if this place of the wall gives way, as a tongue with a slot around it does."));
            }
            return say(out, Level::Doubt, say!("The case is closed over {what}, so nobody can press it"), say!("Make an opening, or a button in the case. Fine if it is only for the workbench."));
        }
        let ahead = |u: f64, v: f64| s.is_free(u, v, 0.0);
        let mut g = gaps(&ahead, &w.front);
        let deep = w.deep.min(4.0);
        if g.iter().all(|g| *g > LOOSE) {
            let beside = |u: f64, v: f64| s.is_free_beside(u, v, deep);
            let own = gaps(&beside, &w.front);
            if own.iter().any(|g| *g < LOOSE) {
                g = own;
            }
        }
        if g.iter().all(|g| *g > FAR - 0.5) {
            return say(out, Level::Good, say!("Nothing is over {what}"), Said::default());
        }
        out.gaps = Some(g);
        out.behind = self.wall(&w.front, &g, deep);
        let behind = out.behind.unwrap_or(0.0);
        // How far the end of a finger gets into the opening.
        let half = ((w.front.wide + g[0] + g[1]).min(w.front.high + g[2] + g[3]) / 2.0).max(0.0);
        let dips = if half >= FINGER { f64::INFINITY } else { FINGER - (FINGER * FINGER - half * half).sqrt() + FLESH };
        if self.moved(out, &g, &what) {
            return;
        }
        let (side, least) = narrowest(&g);
        if least < 0.1 && behind > 0.0 {
            return say(out, Level::Doubt, say!("The opening for {what} is smaller than the button, by {:.1} mm {}", (-least).max(0.0), at_side(side)), say!("The button may rub on the case or get stuck. Give it 0.3 mm of room."));
        }
        if behind > dips {
            let only = if half < 1.5 { say!("Only a pin reaches it. Fine for a reset.") } else { say!("Make the opening wider, the button longer, or put a cap into the case.") };
            let level = if half < 1.5 { Level::Note } else { Level::Doubt };
            return say(out, level, say!("A finger doesn't reach {what}: it lies {behind:.1} mm deep in an opening of {:.1} mm", 2.0 * half), only);
        }
        say(out, Level::Good, say!("A finger reaches {what}"), Said::default());
    }

    /// A button in the case that presses the one on the board.
    fn cap(&self, first: &Matter, what: &Said, out: &mut Meeting) {
        let s = self.sight;
        let name = s.case.pieces[first.0].title();
        let gap = first.1;
        out.behind = Some(gap);
        if gap < -0.05 {
            return say(out, Level::Wrong, say!("The button of the case ({name}) always presses {what}: it reaches {:.1} mm too far", -gap), say!("Make it shorter, so that 0.2 mm of air stay between them."));
        }
        // How far its end reaches beside the middle of the button.
        let is_end = |u: f64, v: f64| s.matter(u, v).iter().any(|m| m.0 == first.0 && m.1 < gap + 0.4);
        let reach = [0, 1, 2, 3].map(|side| edge(&is_end, [0.0; 2], side, FAR));
        let d = off(&reach);
        out.off = Some(d);
        if d[0].abs().max(d[1].abs()) >= OFF {
            return say(out, Level::Doubt, say!("The button of the case ({name}) is {} too far {} for {what}", mm1(d), side_words(d)), say!("Move it {}.", toward(d.map(|v| -v), 0.1)));
        }
        if gap > 1.0 {
            return say(out, Level::Doubt, say!("The button of the case ({name}) has {gap:.1} mm of air before it reaches {what}"), say!("Buttons on boards move by about 0.3 mm. Make it longer, so that 0.2 mm stay."));
        }
        say(out, Level::Good, say!("The button of the case ({name}) presses {what}, with {gap:.1} mm of air between"), Said::default());
    }

    fn knob(&self, out: &mut Meeting) {
        let (w, s) = (self.want, self.sight);
        let what = say!("{} (knob)", w.name);
        if !s.is_free(0.0, 0.0, 0.0) {
            return say(out, Level::Doubt, say!("The case is closed over {what}"), say!("Make an opening for it. Fine if it is only for the workbench."));
        }
        let deep = w.deep.min(25.0);
        let beside = |u: f64, v: f64| s.is_free_beside(u, v, deep);
        let ahead = |u: f64, v: f64| s.is_free(u, v, 0.0);
        let mut g = gaps(&ahead, &w.front);
        if g.iter().all(|g| *g > LOOSE) {
            g = gaps(&beside, &w.front);
        }
        if g.iter().all(|g| *g > LOOSE) {
            return say(out, Level::Good, say!("Nothing is in the way of {what}"), Said::default());
        }
        out.gaps = Some(g);
        out.behind = self.wall(&w.front, &g, deep);
        if self.moved(out, &g, &what) {
            return;
        }
        match out.behind {
            Some(behind) if behind > 0.0 => say(out, Level::Doubt, say!("{what} ends {behind:.1} mm behind the outside of the case"), say!("Take one with a longer shaft, or a thinner wall there.")),
            _ => say(out, Level::Good, say!("{what} sticks out of its opening"), Said::default()),
        }
    }

    fn lamp(&self, out: &mut Meeting) {
        let (w, s) = (self.want, self.sight);
        let what = say!("{} (lamp)", w.name);
        let ahead = |u: f64, v: f64| s.is_free(u, v, 0.0);
        if !ahead(0.0, 0.0) {
            return match beside(s, [0.5, 0.5], self.others).filter(|b| b.off[0].hypot(b.off[1]) < 5.0) {
                Some(b) => {
                    out.off = Some(b.off);
                    say(out, Level::Doubt, say!("The opening for {what} is {}, so the case covers it", toward(b.off, 0.1)), say!("Move the opening {}, or the lamp.", toward(b.off.map(|v| -v), 0.1)));
                }
                None => say(out, Level::Note, say!("{what} can't be seen from outside"), say!("Fine if it is only for the workbench. White plastic of up to 1 mm lets some light through.")),
            };
        }
        let g = gaps(&ahead, &w.front);
        out.behind = self.wall(&w.front, &g, 4.0);
        if g.iter().any(|g| *g < LOOSE) {
            out.gaps = Some(g);
            if self.moved(out, &g, &what) {
                return;
            }
        }
        say(out, Level::Good, say!("{what} is seen from outside"), Said::default());
    }

    fn screen(&self, out: &mut Meeting) {
        let (w, s) = (self.want, self.sight);
        let what = say!("{} (screen)", w.name);
        let ahead = |u: f64, v: f64| s.is_free(u, v, 0.0);
        if !ahead(0.0, 0.0) {
            return say(out, Level::Doubt, say!("The case is closed in front of {what}"), say!("Make a window. The screen is {} with its edges.", w.front.says()));
        }
        let g = gaps(&ahead, &w.front);
        out.gaps = Some(g);
        out.behind = self.wall(&w.front, &g, 3.0);
        let d = off(&g);
        out.off = Some(d);
        if d[0].abs().max(d[1].abs()) >= OFF {
            return say(
                out,
                Level::Doubt,
                say!("The window for {what} is {} too far {}", mm1(d), side_words(d)),
                say!("Move it {}. This goes by the middle of the whole screen. If what lights up is not in its middle, compare with the drawing of its maker.", toward(d.map(|v| -v), 0.1)),
            );
        }
        say(out, Level::Good, say!("{what} is seen through its window"), Said::default());
    }

    fn hears(&self, out: &mut Meeting) {
        let (w, s) = (self.want, self.sight);
        let what = say!("{} (sound or air)", w.name);
        let is_open = |n: i32| {
            let part = |k: i32| f64::from(k) / 20.0;
            s.is_free(part(n % 21 - 10) * w.front.wide * 1.4, part(n / 21 - 10) * w.front.high * 1.4, 0.0)
        };
        if (0..441).into_par_iter().any(is_open) {
            return say(out, Level::Good, say!("{what} has an opening"), Said::default());
        }
        say(out, Level::Doubt, say!("The case is closed over {what}"), say!("Make holes of 1 mm or more over it."));
    }
}

/// How far, along the longer way.
/// Tenths, without the sign of a nothing.
fn tenths(v: f64) -> f64 {
    (v * 10.0).round() / 10.0 + 0.0
}

fn mm1(d: [f64; 2]) -> Said {
    Said::measure(format!("{:.1} mm", if d[0].abs() >= d[1].abs() { d[0].abs() } else { d[1].abs() }))
}

fn side_words(d: [f64; 2]) -> Said {
    match (d[0].abs() >= d[1].abs(), d[0] > 0.0, d[1] > 0.0) {
        (true, true, _) => say!("to the right"),
        (true, false, _) => say!("to the left"),
        (_, _, true) => say!("up"),
        _ => say!("down"),
    }
}

/// Where an opening has to grow.
/// Where to move an opening that has room enough, but not where it is needed.
fn shifted(free: &(impl Fn(f64, f64) -> bool + Sync), o: &Outline, g: &[f64; 4]) -> Option<Said> {
    let d = off(g);
    let there = gaps(&|u, v| free(u + d[0], v + d[1]), o);
    let by = toward(d.map(|v| -v), 0.1);
    (!by.is_empty() && there.iter().all(|g| *g > TIGHT)).then_some(by)
}

/// What to do about an opening that is too small at a side. One that is large enough only stands in the wrong place.
fn widen(free: &(impl Fn(f64, f64) -> bool + Sync), o: &Outline, g: &[f64; 4]) -> Said {
    if let Some(by) = shifted(free, o, g) {
        return say!("The opening is large enough: move it {by}.");
    }
    let lack = g.iter().enumerate().filter(|(_, g)| **g < TIGHT);
    say!("Make the opening larger: {}.", Said::join(lack.map(|(side, g)| gap_at(side, 0.3 - g)), ", "))
}
