//! How warmth gets from a board through its case: the walls as lumps, their faces, the openings that air goes through,
//! screws and pads. The sums themselves are in [`ecad_heat::shell`].

use crate::case::Case;
use crate::fitted::{Fitted, ScrewHole, Seat};
use crate::grid::{Air, Grid};
use crate::tree::{P, Room, Tree, Triangle, add, along, cross, dot, length, mul, size, sub, unit};
use ecad_geom::{MM, Pt};
use ecad_heat::shell::{Enclose, Face, NONE, Shell, Skin, Vent};
use ecad_heat::Body;
use rayon::prelude::*;

/// What a file doesn't tell about how a case is used.
#[derive(Clone, PartialEq, Debug)]
pub struct Use {
    /// Which way is up, in the coordinates of the case.
    pub up: P,
    /// It lies on something that takes no warmth.
    pub on_table: bool,
    /// Cubic metres an hour of a fan that blows air through the case.
    pub fan: f64,
    /// Screws of steel hold the board.
    pub screws: bool,
    /// Parts with a pad that passes their warmth to the case, by their number among the footprints.
    pub pads: Vec<usize>,
}

impl Default for Use {
    fn default() -> Use {
        Use { up: [0.0, 0.0, 1.0], on_table: true, fan: 0.0, screws: true, pads: Vec::new() }
    }
}

/// A part with a pad, and what the pad reaches.
#[derive(Clone, Debug)]
struct Pad {
    footprint: usize,
    /// How thick it has to be, in millimetres.
    pub thick: f64,
    to: Vec<(u32, f64)>,
}

/// A case around a board, ready for the sums of warmth.
#[derive(Clone, Debug)]
pub struct Inside {
    pub case: Case,
    /// The board and its parts, in the coordinates of the case.
    things: Tree,
    pub seat: Seat,
    pub used: Use,
    pub grid: Grid,
    lumps: Lumps,
    links: Vec<(u32, u32, f64)>,
    inner: Vec<Skin>,
    outer: Vec<Skin>,
    pub vents: Vec<Vent>,
    /// The openings one by one: the middle of each, the way out, and how large it is in square millimetres.
    pub openings: Vec<(P, P, f64)>,
    pads: Vec<Pad>,
    screws: Vec<ScrewHole>,
    /// The point of the file that is zero in the space of the board.
    zero: Pt,
    half: f64,
    /// Watts that other boards in the case make, by the lump.
    heats: Vec<(u32, f64)>,
    /// Pins of plugs that go from a place of the board into another board.
    pins: Vec<(Pt, u32, f64)>,
    /// How much air is inside, in cubic millimetres.
    pub volume: f64,
}

/// The material of a case in cubes that pass warmth on.
#[derive(Clone, Debug)]
struct Lumps {
    from: P,
    step: f64,
    count: [usize; 3],
    /// The number of each cube, or [`NONE`] without material.
    number: Vec<u32>,
    /// For each numbered one: its middle, how much of it is full, how well it passes warmth on, how much it glows.
    middle: Vec<P>,
    full: Vec<f64>,
    passes: Vec<f64>,
    glows: Vec<f64>,
}

/// Which way the slanted rays go. The same everywhere, so that neighbours see neighbours: that keeps the sums quick.
const TURN: f64 = 0.4;
/// About so many lumps are made.
const LUMPS: f64 = 14_000.0;
/// Steel, in watts for each millimetre and degree, and the plastic that chips are moulded in.
const STEEL: f64 = 0.05;
const MOULD: f64 = 0.8e-3;
/// Pads that pass warmth on, the same way.
const PAD: f64 = 3e-3;
/// No pad is thicker than this, in millimetres.
const THICKEST: f64 = 12.0;

impl Lumps {
    /// The cubes, and what goes between two of them, in watts for each degree.
    fn new(case: &Case) -> (Lumps, Vec<(u32, u32, f64)>) {
        let area: f64 = case.tree.triangles.iter().map(|t| length(t.normal()) / 2.0).sum();
        let volume: f64 = case.pieces.iter().map(|p| p.volume).sum();
        // Walls have two sides. Solid blocks count by their volume.
        let step = (area / 2.0 / LUMPS).sqrt().max((volume / (4.0 * LUMPS)).cbrt()).clamp(0.8, 25.0);
        let from = case.room[0].map(|v| v - 0.013 * step);
        let count = size(case.room).map(|w| ((w / step) + 0.05).ceil() as usize + 1);
        let strides = [1, count[0], count[0] * count[1]];
        const RAYS: usize = 9;
        // Rays go through each column along all three axes, and lie anywhere in it, so that walls come out as thick as
        // they are on the whole. What a ray finds on both sides of a border is what passes warmth over it.
        struct Seen {
            fills: Vec<(usize, u32, f64)>,
            joins: Vec<(usize, usize, f64)>,
        }
        let look = |k: usize, n: usize| {
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            let (i, j) = (n % count[a], n / count[a]);
            let first = i * strides[a] + j * strides[b];
            let mut out = Seen { fills: Vec::new(), joins: Vec::new() };
            for r in 0..RAYS {
                let turn = (n * RAYS + r) as f64;
                let on = |cell: usize, part: usize, t: f64| (cell as f64 + (part as f64 + (turn * t).fract()) / 3.0) * step;
                let mut p = [0.0; 3];
                p[a] = from[a] + on(i, r % 3, 0.754_877_666);
                p[b] = from[b] + on(j, r / 3, 0.569_840_291);
                p[k] = from[k] - 1.0;
                let way = std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 });
                // Of the cell before: which, up to where it is full, how much of it, and what it passes on.
                let mut last: Option<(usize, f64, f64, f64)> = None;
                for (of, start, end) in case.tree.inside(p, way, f64::INFINITY) {
                    let (start, end) = (start - 1.0, end - 1.0);
                    let passes = case.pieces[of as usize].matter.passes * 1e-3;
                    for z in (start / step).max(0.0) as usize..count[k] {
                        let (low, high) = (start.max(z as f64 * step), end.min((z + 1) as f64 * step));
                        if high <= low {
                            break;
                        }
                        let cell = first + z * strides[k];
                        out.fills.push((cell, of, (high - low) * step * step));
                        // Pieces that nearly touch are screwed or glued together somewhere.
                        if let Some((before, until, long, g)) = last.filter(|l| low - l.1 < 0.15) {
                            if before != cell {
                                let air = (low - until).max(if g == passes { 0.0 } else { 0.05 }) / 2.7e-5;
                                let through = long / 2.0 / g + (high - low) / 2.0 / passes + air;
                                out.joins.push((before, cell, step * step / through));
                            }
                        }
                        last = Some((cell, high, high - low, passes));
                    }
                }
            }
            out
        };
        let mut out = Lumps { from, step, count, number: vec![NONE; count.iter().product()], middle: Vec::new(), full: Vec::new(), passes: Vec::new(), glows: Vec::new() };
        let mut links = std::collections::BTreeMap::new();
        for k in 0..3 {
            let columns = count[(k + 1) % 3] * count[(k + 2) % 3];
            let seen: Vec<Seen> = (0..columns).into_par_iter().map(|n| look(k, n)).collect();
            for own in seen {
                for (i, of, volume) in own.fills {
                    let volume = volume / (3 * RAYS) as f64;
                    if out.number[i] == NONE {
                        out.number[i] = out.full.len() as u32;
                        let at = [i % count[0], i / count[0] % count[1], i / strides[2]];
                        out.middle.push(std::array::from_fn(|k| from[k] + (at[k] as f64 + 0.5) * step));
                        [&mut out.full, &mut out.passes, &mut out.glows].into_iter().for_each(|l| l.push(0.0));
                    }
                    let l = out.number[i] as usize;
                    let m = &case.pieces[of as usize].matter;
                    out.full[l] += volume;
                    out.passes[l] += volume * m.passes * 1e-3;
                    out.glows[l] += volume * m.glows;
                }
                for (a, b, g) in own.joins {
                    *links.entry((out.number[a], out.number[b])).or_insert(0.0) += g / RAYS as f64;
                }
            }
        }
        for i in 0..out.full.len() {
            out.passes[i] /= out.full[i];
            out.glows[i] /= out.full[i];
        }
        (out, links.into_iter().map(|((a, b), g)| (a, b, g)).collect())
    }

    fn len(&self) -> usize {
        self.full.len()
    }

    /// The lump at a place, or the fullest one beside it.
    fn at(&self, p: P) -> Option<u32> {
        let cell = |p: P| {
            let mut n = [0; 3];
            for k in 0..3 {
                let v = (p[k] - self.from[k]) / self.step;
                if v < 0.0 || v >= self.count[k] as f64 {
                    return None;
                }
                n[k] = v as usize;
            }
            Some(self.number[(n[2] * self.count[1] + n[1]) * self.count[0] + n[0]]).filter(|l| *l != NONE)
        };
        cell(p).or_else(|| {
            let near = (0..27).map(|i| [i % 3, i / 3 % 3, i / 9]);
            let beside = near.filter_map(|d| cell(std::array::from_fn(|k| p[k] + (d[k] as f64 - 1.0) * 0.7 * self.step)));
            beside.max_by(|a, b| self.full[*a as usize].total_cmp(&self.full[*b as usize]))
        })
    }
}

/// Two directions across one.
fn across(n: P) -> [P; 2] {
    let k = (0..3).min_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs())).unwrap_or(0);
    let u = unit(cross(n, std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 })));
    [u, cross(n, u)]
}

/// Four ways out of a face, each for a quarter of what it glows.
fn rays(n: P, turn: f64) -> [P; 4] {
    let [u, v] = across(n);
    // A quarter of the glow leaves within 30° of straight up; the others lie around that at 53°.
    let (sin, cos) = (0.79, 0.612);
    let side = |k: f64| {
        let a = turn + k * std::f64::consts::TAU / 3.0;
        unit(add(mul(n, cos), add(mul(u, sin * a.cos()), mul(v, sin * a.sin()))))
    };
    [n, side(0.0), side(1.0), side(2.0)]
}

/// Cuts a triangle until no side is longer than this, and gives the middle and the area of each piece.
fn pieces(t: &Triangle, most: f64, out: &mut Vec<(P, f64)>) {
    let [a, b, c] = t.corners;
    let sides = [length(sub(b, a)), length(sub(c, b)), length(sub(a, c))];
    let k = (0..3).max_by(|&i, &j| sides[i].total_cmp(&sides[j])).unwrap_or(0);
    if sides[k] <= most || out.len() > 400_000 {
        out.push((mul(add(add(a, b), c), 1.0 / 3.0), length(t.normal()) / 2.0));
        return;
    }
    let (p, q, r) = (t.corners[k], t.corners[(k + 1) % 3], t.corners[(k + 2) % 3]);
    let half = mul(add(p, q), 0.5);
    pieces(&Triangle { corners: [p, half, r], of: t.of }, most, out);
    pieces(&Triangle { corners: [half, q, r], of: t.of }, most, out);
}

impl Inside {
    /// `case` has no pieces any more that are the board itself.
    pub fn new(case: Case, fitted: &Fitted, seat: Seat, used: Use) -> Inside {
        let up = unit(used.up);
        let things = Tree::new(crate::risks::things(fitted, &seat));

        // Air right beside the board is inside, if it isn't outside.
        let ([a, b], mut seeds) = (fitted.plate, Vec::new());
        for n in 0..100 {
            let part = |k: usize| (k as f64 + 0.5) / 10.0;
            let at = [a[0] + part(n % 10) * (b[0] - a[0]), a[1] + part(n / 10) * (b[1] - a[1])];
            if fitted.is_board(at) {
                seeds.extend([fitted.half + 1.0, -fitted.half - 1.0].map(|z| seat.point([at[0], at[1], z])));
            }
        }
        let grid = Grid::new(&case.tree, &seeds);
        let volume = grid.air.iter().filter(|a| **a == Air::Inside).count() as f64 * grid.step.powi(3);
        let (lumps, links) = Lumps::new(&case);
        let (inner, outer) = skins(&case, &things, &grid, &lumps, up, used.on_table);
        let (vents, openings) = vents(&case, &things, &grid, up);
        let mut out = Inside {
            things,
            seat,
            grid,
            links,
            inner,
            outer,
            vents,
            openings,
            pads: Vec::new(),
            screws: if used.screws { fitted.screws() } else { Vec::new() },
            zero: fitted.space.origin,
            heats: Vec::new(),
            pins: Vec::new(),
            half: fitted.half,
            volume,
            used,
            case,
            lumps,
        };
        let pads = out.used.pads.iter().filter_map(|&f| out.pad(fitted, f)).collect();
        out.pads = pads;
        out
    }

    /// Whether the board is not in a closed case at all, but open to the air.
    pub fn is_open(&self) -> bool {
        self.volume < 1.0
    }

    /// How large all openings are together, in square millimetres.
    pub fn open_area(&self) -> f64 {
        self.openings.iter().map(|o| o.2).sum()
    }

    /// Another board in the case makes so many watts at these places. What was said before is forgotten.
    pub(crate) fn heat(&mut self, all: &[(P, f64)]) {
        self.heats = all.iter().filter_map(|(p, w)| Some((self.lumps.at(*p)?, *w))).collect();
        // Nothing gets lost where a corner of a board is in no lump.
        let sum = |all: &mut dyn Iterator<Item = f64>| all.sum::<f64>();
        let (is, was) = (sum(&mut self.heats.iter().map(|h| h.1)), sum(&mut all.iter().map(|h| h.1)));
        self.heats.iter_mut().for_each(|h| h.1 *= was / is.max(1e-12));
    }

    /// A pin goes from a place of the board, in its space, to one of another board, and passes so many watts on for each
    /// degree.
    pub(crate) fn pin(&mut self, from: [f64; 2], to: P, passes: f64) {
        if let Some(lump) = self.lumps.at(to) {
            self.pins.push((self.file(from), lump, passes));
        }
    }

    /// Where each lump is, for pictures.
    pub fn lump_at(&self, p: P) -> Option<u32> {
        self.lumps.at(p)
    }

    pub fn lump_middle(&self, lump: u32) -> P {
        self.lumps.middle[lump as usize]
    }

    /// How thick the pad of a part is, in millimetres. `None` if there is no case near it.
    pub fn pad_thick(&self, footprint: usize) -> Option<f64> {
        self.pads.iter().find(|p| p.footprint == footprint).map(|p| p.thick)
    }

    /// From the top of a part to the wall over it.
    fn pad(&self, fitted: &Fitted, footprint: usize) -> Option<Pad> {
        let part = fitted.part(footprint)?;
        let side = if Fitted::is_behind(&fitted.board.footprints[footprint]) { -1.0 } else { 1.0 };
        let way = self.seat.direction([0.0, 0.0, side]);
        let top = if side > 0.0 { part.room[1][2] } else { part.room[0][2] };
        const N: usize = 6;
        let wide = size(part.room);
        let each = wide[0] * wide[1] / (N * N) as f64;
        let mut to: Vec<(u32, f64)> = Vec::new();
        let mut thick: f64 = f64::INFINITY;
        let mut hits = Vec::new();
        for n in 0..N * N {
            let at = |k: usize, n: usize| part.room[0][k] + (n as f64 + 0.5) / N as f64 * wide[k];
            let p = self.seat.point([at(0, n % N), at(1, n / N), top]);
            if let Some(h) = self.case.tree.first(p, way, THICKEST) {
                thick = thick.min(h.far);
                hits.push((h.far, along(p, way, h.far + 0.2 * self.lumps.step)));
            }
        }
        for (far, p) in hits {
            // The pad is pressed to the narrowest place, so it is no thicker anywhere it touches.
            if let Some(l) = self.lumps.at(p).filter(|_| far < thick + 0.5) {
                let half = 0.5 * self.lumps.step.min(2.0);
                let way = 0.6 / MOULD + far.max(0.1) / PAD + half / self.lumps.passes[l as usize];
                to.push((l, each / way));
            }
        }
        (!to.is_empty()).then_some(Pad { footprint, thick, to })
    }

    fn space(&self, p: Pt) -> [f64; 2] {
        let mm = |a: i32, b: i32| (f64::from(a) - f64::from(b)) / f64::from(MM);
        [mm(p.x, self.zero.x), mm(self.zero.y, p.y)]
    }

    fn file(&self, [x, y]: [f64; 2]) -> Pt {
        let nm = |v: f64| (v * f64::from(MM)).round() as i32;
        ecad_geom::pt(self.zero.x + nm(x), self.zero.y - nm(y))
    }

    /// The lumps that a face glows at, and how much those glow.
    fn sees(&self, from: P, n: P, turn: f64, to: u32) -> ([u32; 4], f64) {
        sees(&self.case, &self.things, &self.lumps, from, n, turn, to)
    }
}

fn sees(case: &Case, things: &Tree, lumps: &Lumps, from: P, n: P, turn: f64, to: u32) -> ([u32; 4], f64) {
    let mut glows = 0.0;
    let out = rays(n, turn).map(|way| {
        let hit = case.tree.first(from, way, f64::INFINITY);
        let other = things.first(from, way, hit.map_or(f64::INFINITY, |h| h.far));
        let lump = match (hit, other) {
            // The board and its parts are about as warm as each other, so that way nothing goes.
            (_, Some(_)) => return to,
            (Some(h), None) => lumps.at(along(from, way, h.far + 0.1 * lumps.step)).unwrap_or(to),
            (None, None) => return NONE,
        };
        glows += if lump == NONE { 0.9 } else { lumps.glows[lump as usize] };
        lump
    });
    let count = out.iter().filter(|l| **l != NONE).count().max(1) as f64;
    (out, if glows > 0.0 { (glows / count).min(1.0) } else { 0.9 })
}

/// The faces of the case, inside and outside.
fn skins(case: &Case, things: &Tree, grid: &Grid, lumps: &Lumps, up: P, on_table: bool) -> (Vec<Skin>, Vec<Skin>) {
    let mut all: Vec<(P, f64, P, u32)> = Vec::new();
    for t in &case.tree.triangles {
        let mut own = Vec::new();
        pieces(t, 1.6 * lumps.step, &mut own);
        let n = unit(t.normal());
        all.extend(own.into_iter().map(|(p, area)| (p, area, n, t.of)));
    }
    let high = |p: P| dot(p, up);
    let corners = || case.tree.triangles.iter().filter(|t| case.pieces[t.of as usize].guest.is_none()).flat_map(|t| t.corners);
    let low = corners().map(high).fold(f64::INFINITY, f64::min);
    let top = corners().map(high).fold(f64::NEG_INFINITY, f64::max);
    let [u, v] = across(up);
    let wide = |w: P| {
        let (a, b) = corners().map(|p| dot(p, w)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
        (b - a).max(1.0)
    };
    let (w, d) = (wide(u), wide(v));
    let (flat, stands) = (2.0 * w * d / (w + d) * 1e-3, (top - low).max(1.0) * 1e-3);
    let skin = |(p, area, n, of): &(P, f64, P, u32)| {
        // Triangles may be turned the wrong way.
        let mut n = *n;
        if case.is_in(along(*p, n, 0.01)) {
            n = mul(n, -1.0);
            if case.is_in(along(*p, n, 0.01)) {
                return None;
            }
        }
        let from = along(*p, n, 0.01);
        let hit = case.tree.first(from, n, f64::INFINITY);
        let gap = hit.map_or(f64::INFINITY, |h| h.far + 0.01);
        // Two pieces that touch pass warmth on as one.
        if gap < 0.15 {
            return None;
        }
        let air = grid.air_near(along(*p, n, (0.5 * grid.step).min(0.5 * gap)));
        let lump = lumps.at(along(*p, n, -0.1 * lumps.step))?;
        let l = lump as usize;
        let upward = dot(n, up);
        let half = (lumps.full[l] / (lumps.step * lumps.step)).min(lumps.step) / 2.0;
        let mut out = Skin {
            lump,
            area: *area,
            up: upward,
            gap,
            glows: lumps.glows[l],
            passes: area * lumps.passes[l] / half.max(0.05),
            long: if upward.abs() > 0.7 { flat } else { stands },
            sees: [NONE; 4],
            is_shut: false,
            is_other: case.pieces[*of as usize].guest.is_some(),
            near: NONE,
        };
        match air {
            Air::None => None,
            Air::Outside => {
                out.is_shut = on_table && upward < -0.7 && high(*p) < low + 1.0;
                Some((false, out))
            }
            Air::Inside => {
                // The board is in the way as much as a wall.
                let own = things.first(from, n, gap);
                out.gap = own.map_or(gap, |h| h.far + 0.01);
                let is_guest = |i: u32| case.pieces[i as usize].guest.is_some();
                if let Some(h) = hit.filter(|h| own.is_none() && (out.is_other || is_guest(h.of))) {
                    out.near = lumps.at(along(from, n, h.far + 0.1 * lumps.step)).filter(|l| *l != lump).unwrap_or(NONE);
                }
                out.sees = sees(case, things, lumps, from, n, TURN, lump).0;
                Some((true, out))
            }
        }
    };
    let found: Vec<(bool, Skin)> = all.par_iter().filter_map(skin).collect();
    let of = |is_in: bool| found.iter().filter(|s| s.0 == is_in).map(|s| s.1).collect();
    (of(true), of(false))
}

type Openings = (Vec<Vent>, Vec<(P, P, f64)>);

/// Where one can look through the walls from outside, straight along the axes.
fn vents(case: &Case, things: &Tree, grid: &Grid, up: P) -> Openings {
    let room = case.room;
    let wide = size(room);
    let (mut vents, mut openings) = (Vec::new(), Vec::new());
    for face in 0..6 {
        let (k, is_low) = (face / 2, face % 2 == 0);
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        let way: P = std::array::from_fn(|i| if i != k { 0.0 } else if is_low { 1.0 } else { -1.0 });
        let step = (wide[a] * wide[b] / 4e5).sqrt().clamp(0.2, 1.0);
        let count = [a, b].map(|k| (wide[k] / step).ceil() as usize);
        let start = if is_low { room[0][k] - 1.0 } else { room[1][k] + 1.0 };
        let at = |n: usize| {
            let mut p = [0.0; 3];
            p[k] = start;
            p[a] = room[0][a] + ((n % count[0]) as f64 + 0.5) * step;
            p[b] = room[0][b] + ((n / count[0]) as f64 + 0.5) * step;
            p
        };
        let looks = |n: usize| -> Option<P> {
            let from = at(n);
            let wall = case.tree.first(from, way, f64::INFINITY).map_or(f64::INFINITY, |h| h.far);
            let mut far = 0.0;
            while far < wall.min(wide[k] + 2.0) {
                let p = along(from, way, far);
                if grid.air(p) == Air::Inside {
                    let is_free = wall > far + 0.6 && things.first(p, way, 3.0).is_none();
                    return is_free.then_some(p);
                }
                far += 0.5 * grid.step;
            }
            None
        };
        let seen: Vec<Option<P>> = (0..count[0] * count[1]).into_par_iter().map(looks).collect();
        let mut done = vec![false; seen.len()];
        for first in 0..seen.len() {
            if seen[first].is_none() || done[first] {
                continue;
            }
            let (mut open, mut own, mut edge) = (vec![first], Vec::new(), Vec::new());
            done[first] = true;
            while let Some(n) = open.pop() {
                own.push(n);
                let (i, j) = (n % count[0], n / count[0]);
                let next = [(i > 0).then(|| n - 1), (i + 1 < count[0]).then(|| n + 1), (j > 0).then(|| n - count[0]), (j + 1 < count[1]).then(|| n + count[0])];
                for m in next.into_iter().flatten() {
                    if seen[m].is_none() {
                        edge.push(m);
                    } else if !std::mem::replace(&mut done[m], true) {
                        open.push(m);
                    }
                }
            }
            let area = own.len() as f64 * step * step;
            // Slits between two pieces that are meant to be closed.
            if area < 0.4 || own.len() < 3 {
                continue;
            }
            // As water would see it: four times the area by the length of the edge. Steps make round edges longer.
            let hole = 4.0 * area / (edge.len() as f64 * step * 0.785).max(1e-6);
            if hole < 0.35 {
                continue;
            }
            let walls = edge.iter().step_by((edge.len() / 24).max(1)).filter_map(|&n| case.tree.inside(at(n), way, f64::INFINITY).first().map(|w| w.2 - w.1));
            let mut walls: Vec<f64> = walls.collect();
            walls.sort_by(f64::total_cmp);
            let thick = walls.get(walls.len() / 2).copied().unwrap_or(2.0).min(20.0);
            let radius = (1.5 * hole / step).max(3.0);
            let (i, j) = own.iter().fold((0.0, 0.0), |s, n| (s.0 + (n % count[0]) as f64, s.1 + (n / count[0]) as f64));
            let on = [i / own.len() as f64, j / own.len() as f64];
            let near = (0..seen.len()).filter(|n| ((n % count[0]) as f64 - on[0]).hypot((n / count[0]) as f64 - on[1]) < radius);
            let (all, free) = near.fold((0.0, 0.0), |s, n| (s.0 + 1.0, s.1 + f64::from(u8::from(seen[n].is_some()))));
            let open = free / f64::max(all, 1.0);
            let places: Vec<P> = own.iter().filter_map(|&n| seen[n]).collect();
            let mid = mul(places.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / places.len() as f64);
            openings.push((mid, mul(way, -1.0), area));
            // High ones let air in below and out above.
            let highs: Vec<f64> = places.iter().map(|p| dot(*p, up)).collect();
            let (low, high) = highs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| (a.min(*h), b.max(*h)));
            let slices = if high - low < 2.0 { 1 } else { 8 };
            let mut areas = vec![0usize; slices];
            highs.iter().for_each(|h| areas[(((h - low) / (high - low).max(1e-9) * slices as f64) as usize).min(slices - 1)] += 1);
            for (i, n) in areas.into_iter().enumerate().filter(|a| a.1 > 0) {
                let high = low + (i as f64 + 0.5) / slices as f64 * (high - low);
                vents.push(Vent { area: n as f64 * step * step, high, hole, thick, open });
            }
        }
    }
    openings.sort_by(|a, b| b.2.total_cmp(&a.2));
    (vents, openings)
}

impl Enclose for Inside {
    fn shell(&self, body: &Body) -> Shell {
        let cells = body.numbered();
        let front = self.seat.direction([0.0, 0.0, 1.0]);
        let up = unit(self.used.up);
        let faces = [1.0, -1.0].map(|side| {
            let n = mul(front, side);
            cells
                .par_iter()
                .map(|(at, _)| {
                    let [x, y] = self.space(*at);
                    let bare = self.seat.point([x, y, side * (self.half + 0.01)]);
                    // From the top of what stands there.
                    let wall = self.case.tree.first(bare, n, f64::INFINITY);
                    let stands = self.things.all(bare, n, wall.map_or(f64::INFINITY, |h| h.far)).last().map_or(0.0, |h| h.far);
                    let from = along(bare, n, stands + 0.005);
                    let to = wall.and_then(|h| self.lumps.at(along(bare, n, h.far + 0.1 * self.lumps.step))).unwrap_or(NONE);
                    let gap = wall.map_or(f64::INFINITY, |h| h.far - stands);
                    let is_out = gap > 0.5 && self.grid.air_near(along(from, n, (0.5 * self.grid.step).min(gap / 2.0))) == Air::Outside;
                    if is_out {
                        return Face { gap: f64::INFINITY, to: NONE, sees: [NONE; 4], glows: 1.0, is_out };
                    }
                    let (sees, glows) = self.sees(from, n, TURN, to);
                    Face { gap, to, sees, glows, is_out }
                })
                .collect()
        });
        let wide = size(middle_room(&cells, self));
        let across = (self.volume.max(1.0) / wide[0].max(wide[1]).max(10.0)) * 1e-6;
        let fan = self.used.fan / 3600.0;
        Shell {
            count: self.lumps.len(),
            links: self.links.clone(),
            faces,
            inner: self.inner.clone(),
            outer: self.outer.clone(),
            vents: self.vents.clone(),
            fan,
            blows: if fan > 0.0 { fan / across.max(1e-6) } else { 0.0 },
            bridges: self.screws.iter().flat_map(|s| self.bridge(s)).chain(self.pins.iter().copied()).collect(),
            pads: self.pads.iter().flat_map(|p| p.to.iter().map(|(l, g)| (p.footprint as u32, *l, *g))).collect(),
            front: dot(front, up),
            stands: size(self.seat.room([[wide[0] * -0.5, wide[1] * -0.5, 0.0], [wide[0] * 0.5, wide[1] * 0.5, 0.0]])).iter().zip(up).map(|(s, u)| s * u.abs()).sum::<f64>() * 1e-3,
            heats: self.heats.clone(),
        }
    }
}

/// Around the cells of a board, in its space.
fn middle_room(cells: &[(Pt, f64)], inside: &Inside) -> Room {
    cells.iter().fold(crate::tree::NOWHERE, |r, c| {
        let [x, y] = inside.space(c.0);
        crate::tree::with(r, [x, y, 0.0])
    })
}

impl Inside {
    /// A screw from the board into the post under it or over it.
    fn bridge(&self, s: &ScrewHole) -> Vec<(Pt, u32, f64)> {
        // How far into the post most of the warmth has left the screw.
        const DEEP: f64 = 4.0;
        let core = std::f64::consts::PI / 4.0 * (1.5 * s.radius).powi(2);
        let g = STEEL * core / DEEP;
        let mut out = Vec::new();
        for side in [1.0, -1.0] {
            for n in 0..8 {
                let a = f64::from(n) / 8.0 * std::f64::consts::TAU;
                let on = |r: f64| [s.middle[0] + r * a.cos(), s.middle[1] + r * a.sin()];
                let [x, y] = on(s.radius + 0.7);
                let from = self.seat.point([x, y, side * (self.half + 0.01)]);
                let way = self.seat.direction([0.0, 0.0, side]);
                let near = self.case.tree.first(from, way, 1.0);
                if let Some(l) = near.and_then(|h| self.lumps.at(along(from, way, h.far + 0.7 * DEEP))) {
                    let [x, y] = on(s.radius + 0.5);
                    out.push((self.file([x, y]), l, g / 8.0));
                }
            }
        }
        out
    }
}

