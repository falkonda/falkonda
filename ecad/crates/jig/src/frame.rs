//! The frame: what is printed, and where the needles stand.

use crate::bumps::{self, Body, Bump, View, between, nm};
use crate::stack::{ERROR, Printed, Slab};
use ecad_board::{Board, Layer, NetId};
use ecad_geom::{Nm, Pt, pt};
use ecad_poly::{Corners, Fit, PolySet, circle};
use ecad_probes::{Plan, Sides, Wish};
use ecad_shape::closed::board_outline;
use ecad_solid::Solid;
use ecad_space::{Shelf, Space};

const MM: f64 = 1e6;

fn mm(v: f64) -> Nm {
    (v * MM).round() as Nm
}

/// A needle and the sleeve that it stands in, in millimetres and newtons. Where the numbers are from: see the note `test-frames`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Needle {
    /// What to order, with the sleeve.
    pub name: &'static str,
    pub sleeve: &'static str,
    /// The sleeve needs this hole.
    pub hole: f64,
    /// How far it goes in, at the most and as it should.
    pub travel: f64,
    pub press: f64,
    pub force: f64,
    /// From the tip to the end of the sleeve, when nothing presses.
    pub long: f64,
}

/// Which needles are bought.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Needles {
    /// The cheap short ones that every shop has.
    #[default]
    Short,
    /// Those of test houses. They go in deeper, so a board that is bent does no harm.
    Long,
}

impl Needles {
    /// The thick one first.
    fn all(self) -> [Needle; 2] {
        match self {
            Needles::Short => [
                Needle { name: "P75-B1", sleeve: "R75-2W", hole: 1.32, travel: 2.65, press: 1.5, force: 1.0, long: 21.0 },
                Needle { name: "P50-B1", sleeve: "R50-2W", hole: 0.91, travel: 2.65, press: 1.5, force: 0.8, long: 21.0 },
            ],
            Needles::Long => [
                Needle { name: "ICT 75 mil, 6.35 mm of travel", sleeve: "solder cup, 75 mil", hole: 1.38, travel: 6.35, press: 4.2, force: 1.6, long: 42.0 },
                Needle { name: "ICT 50 mil, 6.35 mm of travel", sleeve: "solder cup, 50 mil", hole: 0.99, travel: 6.35, press: 4.2, force: 1.2, long: 42.0 },
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ask {
    pub needles: Needles,
    /// Holes get smaller when they are printed, so they are made wider by this much, in millimetres.
    pub wider: f64,
    /// The side that the needles touch.
    pub side: Layer,
}

impl Default for Ask {
    fn default() -> Ask {
        Ask { needles: Needles::Short, wider: 0.2, side: Layer::B_CU }
    }
}

/// Plastic between two holes, or it breaks out while it is printed.
const WALL: f64 = 0.8;
/// From the board to the plate, at least, so that short pins need no pocket.
const GAP: f64 = 3.0;
/// Around what stands out of the board.
const ROOM: f64 = 0.6;
/// Between the board and its frame.
const PLAY_HOLE: f64 = 0.1;
const PLAY_EDGE: f64 = 0.15;
/// Rods of M4 at the corners.
const ROD: f64 = 4.5;
/// How stiff printed PLA is, in N/mm², on the safe side.
const STIFF: f64 = 2000.0;
/// So far the lid may bend, in millimetres.
const BENDS: f64 = 0.3;

impl Ask {
    /// Where needles can stand that hold in printed plastic.
    pub fn wish(&self) -> Wish {
        let [_, thin] = self.needles.all();
        let mut wish = Wish::new(ecad_probes::Machine::Bed);
        wish.sides = if self.side == Layer::F_CU { Sides::Front } else { Sides::Back };
        wish.apart = mm(thin.hole + self.wider + WALL);
        wish.to_edge = mm(1.5);
        wish.add = None;
        wish
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Stands {
    pub net: NetId,
    /// On the board, and in the frame.
    pub on_board: Pt,
    pub at: Pt,
    pub needle: Needle,
    /// How wide what it touches is, in millimetres.
    pub wide: f64,
    /// How far what it touches stands out of the board.
    pub low: f64,
}

/// What keeps the board from moving sideways.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// Two pins in two of its holes.
    Holes,
    /// A rim around its edge.
    Edge,
}

pub struct Frame {
    pub needles: Vec<Stands>,
    pub base: Printed,
    pub plate: Printed,
    pub lid: Printed,
    /// Sets how high the needles stand, while their sleeves are glued in.
    pub gauge: Printed,
    pub held: Held,
    /// How many places press from above, and how many carry from below.
    pub fingers: usize,
    pub stops: usize,
    /// All needles together, in newtons.
    pub force: f64,
    /// How long the four rods have to be, in millimetres.
    pub rods: f64,
    pub cautions: Vec<String>,
    view: View,
    bodies: Vec<Body>,
    board: PolySet,
    thickness: f64,
}

fn disc(at: Pt, r: f64) -> PolySet {
    PolySet::from(circle(at, mm(r), ERROR / 2, Fit::Inside))
}

fn grown(area: &PolySet, by: f64) -> PolySet {
    let mut out = area.clone();
    out.inflate(mm(by), Corners::RoundAll, ERROR);
    out
}

fn minus(a: &PolySet, b: &PolySet) -> PolySet {
    let mut a = a.clone();
    a.subtract(b);
    a
}

fn sum<'a>(all: impl IntoIterator<Item = &'a PolySet>) -> PolySet {
    let mut out = PolySet::new();
    all.into_iter().for_each(|a| out.append(a.clone()));
    out.simplify();
    out
}

fn apart(a: Pt, b: Pt) -> f64 {
    f64::from(a.x - b.x).hypot(f64::from(a.y - b.y)) / MM
}

/// Points of a grid that lie in an area.
fn inside(area: &PolySet, step: f64) -> Vec<Pt> {
    // Nothing has no bounds.
    if area.is_empty() {
        return Vec::new();
    }
    let r = area.bounds();
    let count = |a: Nm, b: Nm| ((f64::from(b - a) / MM / step) as i32).max(0);
    let mut out = Vec::new();
    for i in 0..=count(r.min.x, r.max.x) {
        for k in 0..=count(r.min.y, r.max.y) {
            let p = pt(r.min.x + mm(f64::from(i) * step), r.min.y + mm(f64::from(k) * step));
            if area.contains(p) {
                out.push(p);
            }
        }
    }
    out
}

/// Places for the fingers of the lid: near to all needles, so that the board doesn't bend.
fn fingers(free: &[Pt], needles: &[Pt], most: usize, r: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    let mut near = vec![1e4_f64; needles.len()];
    while out.len() < most {
        let gain = |p: &Pt| -> f64 { needles.iter().zip(&near).map(|(n, d)| { let own = apart(*p, *n); (d * d - own * own).max(0.0) }).sum() };
        let open = free.iter().filter(|p| out.iter().all(|o| apart(**p, *o) >= 2.0 * r + 3.0));
        let Some((p, best)) = open.map(|p| (*p, gain(p))).max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        // One more that helps nothing is only one more to print.
        if out.len() >= 4 && best < 9.0 {
            break;
        }
        out.push(p);
        near.iter_mut().zip(needles).for_each(|(d, n)| *d = d.min(apart(p, *n)));
    }
    out
}

/// Far from each other: the corners first.
fn spread(free: &[Pt], most: usize, least: f64) -> Vec<Pt> {
    let n = free.len().max(1) as f64;
    let middle = free.iter().fold((0.0, 0.0), |m, p| (m.0 + f64::from(p.x) / n, m.1 + f64::from(p.y) / n));
    let middle = pt(middle.0 as Nm, middle.1 as Nm);
    let mut out: Vec<Pt> = Vec::new();
    while out.len() < most {
        let far = |p: &Pt| if out.is_empty() { apart(*p, middle) } else { out.iter().map(|o| apart(*p, *o)).fold(f64::MAX, f64::min) };
        let Some((p, d)) = free.iter().map(|p| (*p, far(p))).max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        if !out.is_empty() && d < least {
            break;
        }
        out.push(p);
    }
    out
}

/// Whether the middle of what the needles push lies between the fingers.
fn is_held_down(fingers: &[Pt], needles: &[Stands]) -> bool {
    let all: f64 = needles.iter().map(|n| n.needle.force).sum();
    let sum = |v: &dyn Fn(&Stands) -> f64| needles.iter().map(|n| v(n) * n.needle.force).sum::<f64>() / all;
    let middle = pt(sum(&|n| f64::from(n.at.x)) as Nm, sum(&|n| f64::from(n.at.y)) as Nm);
    PolySet::from(fingers.to_vec()).hull().contains(middle)
}

impl Frame {
    /// `shelf` has to be done with the models of `space`. `plan` is what [`ecad_probes::plan`] found for [`Ask::wish`].
    pub fn new(board: &Board, space: &Space, shelf: &Shelf, plan: &Plan, ask: &Ask) -> Result<Frame, String> {
        let view = View::new(space, ask.side);
        let thickness = f64::from(space.stack.thickness);
        let t = space.stack.thickness;
        let mut cautions = Vec::new();

        let closed = board_outline(board, ERROR);
        if closed.area.is_empty() {
            return Err("this board has no outline yet".into());
        }
        let mut outline = closed.area;
        outline.map(|p| view.flat(p));
        outline.simplify();
        let bodies = bumps::bodies(board, space, shelf, &view);
        let below: Vec<Bump> = bodies.iter().flat_map(|b| bumps::bumps(b, -1e3, -0.02, 0.0)).collect();
        let above: Vec<Bump> = bodies.iter().flat_map(|b| bumps::bumps(b, t + 0.02, 1e3, t)).collect();
        let around = |all: &[Bump]| sum(all.iter().map(|b| &b.area));
        let (under, over) = (around(&below), around(&above));

        // The needles, each as thick as its neighbours allow.
        let [thick, thin] = ask.needles.all();
        let mut needles: Vec<Stands> = plan.probes.iter().map(|p| {
            let at = view.flat(p.at);
            let low = below.iter().filter(|b| b.area.contains(at)).map(|b| b.tall).fold(0.0, f64::max);
            let wide = f64::from(p.wide) / MM;
            Stands { net: p.net, on_board: p.at, at, needle: if wide < 0.8 { thin } else { thick }, wide, low }
        }).collect();
        let touch = |a: &Stands, b: &Stands| apart(a.at, b.at) < (a.needle.hole + b.needle.hole) / 2.0 + ask.wider + WALL - 1e-3;
        for i in 0..needles.len() {
            for k in 0..i {
                if touch(&needles[i], &needles[k]) {
                    (needles[i].needle, needles[k].needle) = (thin, thin);
                }
            }
        }
        if needles.is_empty() {
            return Err("no needle reaches this board from this side. Try the other one, or make places first: `ecad probes BOARD --write`".into());
        }
        let hole = |n: &Stands| (n.needle.hole + ask.wider) / 2.0;
        let press = thick.press;
        let force: f64 = needles.iter().map(|n| n.needle.force).sum();

        // What holds the board: two of its holes, or its edge.
        let free_hole = |h: &&ecad_space::Hole| {
            let is_round = f32::hypot(h.along[0], h.along[1]) <= h.radius + 1e-3;
            let at = view.point([h.middle[0], h.middle[1], 0.0]);
            let around = disc(pt(nm(at[0]), nm(at[1])), f64::from(h.radius));
            let is_free = [&under, &over].iter().all(|o| { let mut a = around.clone(); a.intersect(o); a.area() < 1e9 });
            is_round && (1.0..=2.6).contains(&h.radius) && is_free
        };
        let holes: Vec<(Pt, f64)> = space.body.holes.iter().filter(free_hole).map(|h| {
            let at = view.point([h.middle[0], h.middle[1], 0.0]);
            (pt(nm(at[0]), nm(at[1])), f64::from(h.radius) - PLAY_HOLE)
        }).collect();
        let size = outline.bounds();
        let across = apart(size.min, size.max);
        let pairs = holes.iter().enumerate().flat_map(|(i, a)| holes[..i].iter().map(move |b| (*a, *b)));
        let best = pairs.max_by(|a, b| apart(a.0.0, a.1.0).total_cmp(&apart(b.0.0, b.1.0))).filter(|(a, b)| apart(a.0, b.0) > 0.4 * across);
        let held = if best.is_some() { Held::Holes } else { Held::Edge };
        let pins: Vec<(Pt, f64)> = best.map_or(Vec::new(), |(a, b)| vec![a, b]);
        let pins_wide = sum(&pins.iter().map(|(p, r)| disc(*p, r + 1.0)).collect::<Vec<_>>());

        // Places for what carries and what presses.
        let own: Vec<PolySet> = needles.iter().map(|n| disc(n.at, hole(n) + 0.8)).collect();
        let taken = [sum(&own), pins_wide.clone(), under.clone()];
        let clear = |r: f64, taken: &[PolySet], room: f64| {
            let mut free = grown(&outline, -(r + 0.3));
            taken.iter().for_each(|o| free.subtract(&grown(o, r + room)));
            inside(&free, 0.7)
        };
        let mut stop = 1.5;
        let mut stops = spread(&clear(stop, &taken, ROOM + 0.2), 8, 12.0);
        if stops.len() < 3 {
            stop = 1.0;
            stops = spread(&clear(stop, &taken, ROOM + 0.2), 8, 4.0);
        }
        if stops.len() < 3 {
            cautions.push("There is no free place for three stops under the board, so nothing ends the way of the needles but the lid. Tighten it with care.".into());
        }
        let at: Vec<Pt> = needles.iter().map(|n| n.at).collect();
        let most = (needles.len() / 3).clamp(4, 16);
        let taken = [pins_wide.clone(), over.clone()];
        let mut finger = 2.0;
        let mut press_at = Vec::new();
        for r in [2.0, 1.5, 1.0, 0.75] {
            finger = r;
            press_at = fingers(&clear(r, &taken, 0.8), &at, most, r);
            if press_at.len() >= 4 && is_held_down(&press_at, &needles) {
                break;
            }
        }
        if press_at.len() < 3 {
            return Err("there is no free place on the other side of the board where a lid could press".into());
        }
        if !is_held_down(&press_at, &needles) {
            cautions.push("The lid can only press beside the needles, so the board may tilt. Hold it down by hand while you tighten.".into());
        }
        let far = needles.iter().map(|n| press_at.iter().map(|p| apart(n.at, *p)).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
        if far > 25.0 {
            cautions.push(format!("One needle is {far:.0} mm from the next finger of the lid. A thin board bends there."));
        }

        // How large all is, and where the rods go.
        let whole = sum([&outline, &under, &over]).bounds();
        let half = |a: Nm, b: Nm, more: f64, least: f64| mm((f64::from(b - a) / MM / 2.0 + more).max(least));
        let middle = pt((whole.min.x + whole.max.x) / 2, (whole.min.y + whole.max.y) / 2);
        let (hx, hy) = (half(whole.min.x, whole.max.x, 15.0, 38.0), half(whole.min.y, whole.max.y, 4.0, 32.0));
        let sheet = |hx: Nm, hy: Nm, r: f64| PolySet::from(ecad_poly::round_rect(middle - pt(hx, hy), pt(2 * hx, 2 * hy), mm(r), ERROR / 2));
        let full = sheet(hx, hy, 6.0);
        let (rx, ry) = (hx - mm(7.0), hy - mm(7.0));
        let rods = [pt(-rx, -ry), pt(rx, -ry), pt(rx, ry), pt(-rx, ry)].map(|p| p + middle);
        let each = |r: f64| sum(&rods.map(|p| disc(p, r)));
        let (width, depth) = (f64::from(2 * hx) / MM, f64::from(2 * hy) / MM);
        // A beam between the rods, with the load spread over it.
        let (span, broad) = if width > depth { (width - 14.0, depth) } else { (depth - 14.0, width) };
        let bears = |f: f64| (5.0 * f * span.powi(3) * 12.0 / (384.0 * STIFF * broad * BENDS)).cbrt();
        let round = |v: f64| (v * 5.0).ceil() / 5.0;
        if width.max(depth) > 220.0 {
            cautions.push(format!("The frame is {width:.0} by {depth:.0} mm, which is more than many printers can do."));
        }

        // The plate with the needles.
        let on_pins = needles.iter().map(|n| n.low).fold(0.0, f64::max);
        let gap = round((on_pins + ROOM + 0.2).clamp(GAP, 6.0));
        let deepest = below.iter().map(|b| b.tall + ROOM).fold(0.0, f64::max);
        let least = bears(force).max(if ask.needles == Needles::Long { 14.0 } else { 8.0 });
        let longest = thick.long - press - gap - 4.0;
        let solid = round(least.max(deepest - gap + 3.0).min(longest.max(least)));
        let bottom = -gap - solid;
        // Each floor of a pocket is a height where a slab ends.
        let floor = |b: &Bump| { let z = -(b.tall + ROOM).ceil(); if z < bottom + 2.0 { bottom } else { z } };
        let mut levels: Vec<f64> = below.iter().filter(|b| b.tall + ROOM > gap).map(floor).chain([bottom, -gap]).collect();
        levels.sort_by(f64::total_cmp);
        levels.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let mut slabs = Vec::new();
        for w in levels.windows(2) {
            let deep: Vec<PolySet> = below.iter().filter(|b| b.tall + ROOM > gap && floor(b) <= w[0] + 1e-6).map(|b| grown(&b.area, ROOM)).collect();
            let mut pocket = sum(&deep);
            for n in &needles {
                let ring = disc(n.at, hole(n) + 0.45);
                if n.low + ROOM > gap { if pocket.contains(n.at) { pocket.union(&ring) } } else { pocket.subtract(&ring) }
            }
            pocket.intersect(&sheet(hx - mm(2.0), hy - mm(2.0), 4.0));
            slabs.push(Slab { z: [w[0], w[1]], area: minus(&full, &pocket) });
        }
        let top = slabs.last().map(|s| grown(&s.area, -0.2)).unwrap_or_default();
        let mut holds = sum(&pins.iter().map(|(p, r)| disc(*p, *r)).collect::<Vec<_>>());
        if held == Held::Edge {
            let mut rim = minus(&grown(&outline, PLAY_EDGE + 2.4), &grown(&outline, PLAY_EDGE));
            rim.subtract(&grown(&sum([&under, &over]), 1.0));
            rim.subtract(&grown(&each(5.0), 0.5));
            // A crumb of a rim only breaks off.
            rim.polygons.retain(|p| p.area() > 8e12);
            if let Some(open) = open_side(&outline, &rim) {
                cautions.push(format!("Nothing keeps the board from sliding to the {open}, as parts stand over its edge there. Push it against the other side."));
            }
            holds = rim;
        }
        holds.intersect(&top);
        let mut posts = sum(&stops.iter().map(|p| disc(*p, stop)).collect::<Vec<_>>());
        posts.union(&holds);
        posts.intersect(&top);
        let high = press + thickness + if held == Held::Edge { 0.0 } else { 1.0 };
        if !posts.is_empty() {
            slabs.push(Slab { z: [-gap, 0.0], area: posts });
        }
        if !holds.is_empty() {
            slabs.push(Slab { z: [0.0, high], area: holds });
        }
        let mut plate = Printed::new("plate", slabs, false);
        plate.cut(&sum(&needles.iter().map(|n| disc(n.at, hole(n))).chain([each(ROD / 2.0)]).collect::<Vec<_>>()));

        // The lid. What is very tall looks through it.
        let tallest = above.iter().map(|b| b.tall).fold(0.0, f64::max);
        let reach = round((tallest + 1.5).clamp((high - thickness + 1.0).max(6.0), 14.0));
        let mut sheet_above = full.clone();
        for b in above.iter().filter(|b| b.tall + 1.0 > reach) {
            sheet_above.subtract(&grown(&b.area, 1.5));
        }
        let strong = bears(force);
        if strong > 12.0 {
            cautions.push(format!("{force:.0} N bend a printed lid. Put a strip of aluminium over it, under the nuts."));
        }
        let strong = round(strong.clamp(4.0, 12.0));
        let legs = each(5.0);
        let mut reaches = sum(&press_at.iter().map(|p| disc(*p, finger)).collect::<Vec<_>>());
        sheet_above.union(&grown(&reaches, 1.0));
        reaches.union(&legs);
        let mut lid = Printed::new("lid", vec![
            Slab { z: [thickness + reach, thickness + reach + strong], area: sheet_above },
            Slab { z: [thickness, thickness + reach], area: reaches },
            // They end a little above the plate, so that the fingers touch first.
            Slab { z: [-gap + 0.3, thickness], area: legs },
        ], true);
        lid.cut(&each(ROD / 2.0));

        // The base: a wall around the wires, open below.
        let tall = (thick.long - press + bottom).max(0.0) + 28.0;
        let mut wall = minus(&full, &sheet(hx - mm(3.0), hy - mm(3.0), 3.5));
        wall.union(&each(6.0));
        wall.intersect(&full);
        let way = PolySet::from(rect_about(middle + pt(0, hy), 16.0, 10.0));
        let nuts = sum(&rods.map(|p| hexagon(p, 7.3)));
        let end = bottom - tall;
        let mut base = Printed::new("base", vec![
            Slab { z: [end + 10.0, bottom], area: wall.clone() },
            Slab { z: [end + 3.6, end + 10.0], area: minus(&wall, &way) },
            Slab { z: [end, end + 3.6], area: minus(&minus(&wall, &way), &grown(&nuts, 0.01)) },
        ], true);
        base.cut(&each(ROD / 2.0));

        // The gauge: it lies on the stops, and the needles are pushed up against it.
        let mut cover = match held {
            Held::Holes => minus(&grown(&outline.hull(), -0.2), &sum(&pins.iter().map(|(p, r)| disc(*p, r + 0.25)).collect::<Vec<_>>())),
            Held::Edge => grown(&outline, -0.2),
        };
        cover.subtract(&grown(&each(ROD / 2.0), 0.5));
        let feet: Vec<(f64, PolySet)> = stops.iter().map(|p| (0.0, disc(*p, stop)))
            .chain(needles.iter().filter(|n| n.low > 0.1).map(|n| (((press - n.low) * 5.0).round() / 5.0, disc(n.at, 0.85))))
            .collect();
        let mut ends: Vec<f64> = feet.iter().map(|f| f.0).chain([press]).collect();
        ends.sort_by(|a, b| b.total_cmp(a));
        ends.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let mut slabs = vec![Slab { z: [press, press + 3.0], area: cover }];
        for w in ends.windows(2) {
            let area = sum(feet.iter().filter(|f| f.0 <= w[1] + 1e-6).map(|f| &f.1));
            slabs.push(Slab { z: [w[1], w[0]], area });
        }
        let gauge = Printed::new("gauge", slabs, true);

        let rods = ((tall - 3.6) + solid + gap + thickness + reach + strong + 10.0) / 5.0;
        let (fingers, stops) = (press_at.len(), stops.len());
        Ok(Frame {
            needles, base, plate, lid, gauge, held, fingers, stops, force, rods: rods.ceil() * 5.0, cautions,
            view, bodies, board: outline, thickness,
        })
    }

    pub fn printed(&self) -> [&Printed; 4] {
        [&self.base, &self.plate, &self.lid, &self.gauge]
    }

    /// The board, as it lies in the frame.
    pub fn outline(&self) -> &PolySet {
        &self.board
    }

    /// Of the frame: where the lines between its rods cross.
    pub fn middle(&self) -> Pt {
        let r = self.plate.slabs[0].area.bounds();
        pt((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
    }

    /// Parts that are in the way of the frame, or nearer to it than this many millimetres, and where it touches
    /// the board though it should not.
    pub fn touches(&self, board: &Board, near: f64) -> Vec<String> {
        let mut out = Vec::new();
        for p in [&self.plate, &self.lid, &self.base] {
            for s in &p.slabs {
                // Above and below the slab too.
                let (low, high) = ((s.z[0] - near) as f32, (s.z[1] + near) as f32);
                let area = grown(&s.area, near);
                for b in &self.bodies {
                    if b.triangles.iter().any(|t| reaches(&between(t, low, high), &area)) {
                        out.push(format!("{} touches {}", p.name, board.footprints[b.part].reference()));
                    }
                }
                let mut through = s.area.clone();
                through.intersect(&self.board);
                let is_beside = s.z[1] <= 1e-6 || s.z[0] >= self.thickness - 1e-6;
                if !is_beside && !(self.held == Held::Holes && p.name == "plate") && through.area() > 1e9 {
                    out.push(format!("{} goes through the board", p.name));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// How far the middle of the hole for each needle is from the middle of its spot, as the files for the printer
    /// have it, and how much the needle may still move: its hole is wider than it, and the board has a little room.
    pub fn off(&self, wider: f64) -> (f64, f64) {
        let Some(slab) = self.plate.slabs.first() else { return (f64::MAX, 0.0) };
        let holes: Vec<Pt> = slab.area.polygons.iter().flat_map(|p| &p.holes).map(|h| PolySet::from(h.clone()).bounds())
            .map(|r| pt((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)).collect();
        let near = |p: Pt| holes.iter().map(|h| apart(*h, p)).fold(f64::MAX, f64::min);
        let worst = self.needles.iter().map(|n| near(n.at)).fold(0.0, f64::max);
        let play = match self.held { Held::Holes => PLAY_HOLE, Held::Edge => PLAY_EDGE };
        (worst, wider / 2.0 + play)
    }

    /// All parts where they belong, in the space of the board, for a picture or a STEP file.
    pub fn solids(&self) -> Vec<(String, Solid)> {
        let colors = [[0.22, 0.24, 0.28], [0.95, 0.55, 0.15], [0.35, 0.62, 0.85]];
        [&self.base, &self.plate, &self.lid].into_iter().zip(colors).map(|(p, c)| {
            let mut solid = p.solid(c);
            self.view.back(&mut solid);
            (format!("Test frame, {}", p.name), solid)
        }).collect()
    }
}

/// Whether a flat piece reaches into an area.
fn reaches(piece: &[[f32; 3]], area: &PolySet) -> bool {
    if piece.is_empty() {
        return false;
    }
    let flat: Vec<Pt> = piece.iter().map(|p| pt(nm(p[0]), nm(p[1]))).collect();
    let (own, all) = (PolySet::from(flat.clone()).bounds(), area.bounds());
    if !own.touches(&all) {
        return false;
    }
    let steps = |a: Pt, b: Pt| (apart(a, b) / 0.2).ceil().max(1.0) as i32;
    let along = flat.iter().enumerate().any(|(i, &a)| {
        let b = flat[(i + 1) % flat.len()];
        let n = steps(a, b);
        (0..n).any(|k| {
            let f = f64::from(k) / f64::from(n);
            area.contains(a + pt((f64::from(b.x - a.x) * f) as Nm, (f64::from(b.y - a.y) * f) as Nm))
        })
    });
    along || area.rings().flatten().any(|p| own.contains(*p) && ecad_poly::ring_contains(&flat, *p))
}

/// The direction in which nothing holds the edge of the board.
fn open_side(outline: &PolySet, rim: &PolySet) -> Option<&'static str> {
    let mut held = [0.0f64; 4];
    for ring in outline.polygons.iter().map(|p| &p.outline) {
        let is_left = ecad_poly::ring_area(ring) > 0.0;
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let long = apart(a, b);
            let n = long.ceil().max(1.0);
            let out = [f64::from(b.y - a.y), f64::from(a.x - b.x)].map(|v| v / MM / long.max(1e-9) * if is_left { 1.0 } else { -1.0 });
            for k in 0..n as i32 {
                let f = (f64::from(k) + 0.5) / n;
                let p = a + pt((f64::from(b.x - a.x) * f) as Nm, (f64::from(b.y - a.y) * f) as Nm);
                if rim.contains(p + pt(mm(out[0] * 1.0), mm(out[1] * 1.0))) {
                    for (h, v) in held.iter_mut().zip([out[0], -out[0], out[1], -out[1]]) {
                        *h += v.max(0.0) * long / n;
                    }
                }
            }
        }
    }
    ["right", "left", "back", "front"].into_iter().zip(held).find(|(_, h)| *h < 2.0).map(|(w, _)| w)
}

fn rect_about(at: Pt, w: f64, h: f64) -> Vec<Pt> {
    let (w, h) = (mm(w / 2.0), mm(h / 2.0));
    vec![at + pt(-w, -h), at + pt(w, -h), at + pt(w, h), at + pt(-w, h)]
}

/// For a nut: this far from one flat side to the other.
fn hexagon(at: Pt, flat: f64) -> PolySet {
    let r = flat / 3f64.sqrt();
    let corner = |i: i32| { let a = f64::from(i) * std::f64::consts::FRAC_PI_3; at + pt(mm(r * a.cos()), mm(r * a.sin())) };
    PolySet::from((0..6).map(corner).collect::<Vec<_>>())
}
