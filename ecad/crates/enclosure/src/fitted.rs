//! The board with its parts as triangles, in its own space: millimetres, x to the right, y up and z out of the front.

use crate::case::triangles;
use crate::tree::{NOWHERE, P, Room, Tree, Triangle, both, meet, with};
use ecad_board::{Board, Footprint, Layer};
use ecad_geom::{MM, Pt, pt};
use ecad_roles::{Kind, Roles};
use ecad_compute::Compute;
use ecad_space::{Finder, Place, Shelf, Space};
use std::path::PathBuf;

/// The body of a part.
#[derive(Clone, Debug)]
pub struct PartBody {
    /// Its number among the footprints of the board.
    pub footprint: usize,
    pub name: String,
    pub kind: Kind,
    pub tree: Tree,
    pub room: Room,
    /// Nothing says how tall it is.
    pub is_guess: bool,
}

pub struct Fitted<'a> {
    pub board: &'a Board,
    pub roles: &'a Roles,
    pub space: &'a Space,
    pub parts: Vec<PartBody>,
    /// Half as thick as the board.
    pub half: f64,
    /// Around the board without its parts.
    pub plate: Room,
}

/// A hole that a screw goes through.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScrewHole {
    pub middle: [f64; 2],
    pub radius: f64,
}

/// Holes are for screws from this radius on, in millimetres.
const SCREW: f64 = 0.95;

impl<'a> Fitted<'a> {
    /// `shelf` has to be done with fetching the models of `space`. Parts that are not fitted are left out.
    pub fn new(board: &'a Board, roles: &'a Roles, space: &'a Space, shelf: &Shelf) -> Fitted<'a> {
        let mut all: Vec<(Vec<Triangle>, bool)> = vec![(Vec::new(), false); board.footprints.len()];
        for p in space.parts.iter().filter(|p| !p.is_left_out) {
            let own = &mut all[p.footprint as usize];
            let put = |place: &Place, q: P| place.point(q.map(|v| v as f32)).map(f64::from);
            own.1 |= p.is_guess || p.source.is_none();
            match p.source.as_ref().and_then(|s| shelf.get(s)).flatten() {
                Some(solid) => own.0.extend(triangles(solid, p.footprint).map(|t| Triangle { corners: t.corners.map(|c| put(&p.place, c)), of: t.of })),
                None => {
                    let r = [p.room.min.map(f64::from), p.room.max.map(f64::from)];
                    own.0.extend(cube(r, p.footprint).into_iter().map(|t| Triangle { corners: t.corners.map(|c| put(&p.room.place, c)), of: t.of }));
                }
            }
        }
        let mut parts = Vec::new();
        for (footprint, (triangles, is_guess)) in all.into_iter().enumerate() {
            if triangles.is_empty() {
                continue;
            }
            let room = triangles.iter().fold(NOWHERE, |r, t| both(r, t.room()));
            let name = board.footprints[footprint].reference().to_owned();
            let kind = roles.parts.get(footprint).map_or(Kind::Chip, |p| p.kind);
            parts.push(PartBody { footprint, name, kind, tree: Tree::new(triangles), room, is_guess });
        }
        let half = f64::from(space.body.thickness) / 2.0;
        let [a, b] = space.body.bounds.map(|p| p.map(f64::from));
        Fitted { board, roles, space, parts, half, plate: [[a[0], a[1], -half], [b[0], b[1], half]] }
    }

    pub fn part(&self, footprint: usize) -> Option<&PartBody> {
        self.parts.iter().find(|p| p.footprint == footprint)
    }

    /// The point of the file at a place of the space.
    pub fn file(&self, [x, y]: [f64; 2]) -> Pt {
        let o = self.space.origin;
        let nm = |mm: f64| (mm * f64::from(MM)).round() as i32;
        pt(o.x + nm(x), o.y - nm(y))
    }

    /// Whether there is board, or a hole in it, at a place.
    pub fn is_board(&self, at: [f64; 2]) -> bool {
        self.space.body.area.contains(self.file(at))
    }

    /// Whether a hole that something can go through is at a place.
    pub fn is_hole(&self, [x, y]: [f64; 2]) -> bool {
        self.space.body.holes.iter().any(|h| {
            let [mx, my] = h.middle.map(f64::from);
            let [ax, ay] = h.along.map(f64::from);
            let (radius, long) = (f64::from(h.radius), ax.hypot(ay));
            let (dx, dy) = (x - mx, y - my);
            let arm = (long - radius).max(0.0);
            let on = if long > 1e-6 { ((dx * ax + dy * ay) / long).clamp(-arm, arm) / long } else { 0.0 };
            (dx - ax * on).hypot(dy - ay * on) <= radius + 0.02
        })
    }

    /// Where screws go through: the holes of parts that are made for that, and all others that are large, round and
    /// belong to nothing.
    pub fn screws(&self) -> Vec<ScrewHole> {
        let mut out: Vec<ScrewHole> = Vec::new();
        for h in &self.space.body.holes {
            let radius = f64::from(h.radius);
            let is_round = f64::from(h.along[0]).hypot(f64::from(h.along[1])) < radius + 0.05;
            if h.is_via || !is_round || radius < SCREW {
                continue;
            }
            let middle = h.middle.map(f64::from);
            let at = self.file(middle);
            let near = |p: Pt| p.distance(at) < 0.05 * f64::from(MM);
            let owner = self.board.footprints.iter().position(|f| f.pads.iter().any(|p| p.drill.is_some() && near(p.position)));
            let is_free = owner.is_none_or(|i| self.roles.parts.get(i).is_some_and(|p| p.kind == Kind::MountingHole));
            if is_free {
                out.push(ScrewHole { middle, radius });
            }
        }
        out
    }

    /// Around the board and all its parts.
    pub fn room(&self) -> Room {
        self.parts.iter().fold(self.plate, |r, p| both(r, p.room))
    }

    pub fn is_behind(f: &Footprint) -> bool {
        f.side == Layer::B_CU
    }

    /// The parts that come near a box.
    pub fn near(&self, room: Room) -> impl Iterator<Item = &PartBody> {
        self.parts.iter().filter(move |p| meet(p.room, room))
    }
}

/// The triangles of a box.
pub(crate) fn cube(r: Room, of: u32) -> Vec<Triangle> {
    let corner = |i: usize| -> P { std::array::from_fn(|k| r[i >> k & 1][k]) };
    let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let cut = |[a, b, c, d]: [usize; 4]| [[a, b, c], [a, c, d]].map(|t| Triangle { corners: t.map(corner), of });
    faces.into_iter().flat_map(cut).collect()
}

/// From the space of the board into the case.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seat {
    /// Where the three axes and the zero point of the board end up.
    pub axes: [P; 3],
    pub origin: P,
}

impl Seat {
    pub fn direction(&self, d: P) -> P {
        std::array::from_fn(|i| self.axes[0][i] * d[0] + self.axes[1][i] * d[1] + self.axes[2][i] * d[2])
    }

    pub fn point(&self, p: P) -> P {
        crate::tree::add(self.direction(p), self.origin)
    }

    /// From the case back to the board. Seats only turn and shift.
    pub fn back(&self, p: P) -> P {
        self.back_direction(crate::tree::sub(p, self.origin))
    }

    pub fn back_direction(&self, d: P) -> P {
        self.axes.map(|a| crate::tree::dot(a, d))
    }

    pub fn room(&self, r: Room) -> Room {
        (0..8).fold(NOWHERE, |out, i| with(out, self.point(std::array::from_fn(|k| r[i >> k & 1][k]))))
    }

    pub fn back_room(&self, r: Room) -> Room {
        (0..8).fold(NOWHERE, |out, i| with(out, self.back(std::array::from_fn(|k| r[i >> k & 1][k]))))
    }

    /// First `inner`, then this one.
    pub fn after(&self, inner: &Seat) -> Seat {
        Seat { axes: inner.axes.map(|a| self.direction(a)), origin: self.point(inner.origin) }
    }

    /// The other way round.
    pub fn inverse(&self) -> Seat {
        let axes = std::array::from_fn(|k| std::array::from_fn(|i| self.axes[i][k]));
        Seat { axes, origin: crate::tree::mul(self.back_direction(self.origin), -1.0) }
    }

    pub fn of_place(place: &Place) -> Seat {
        Seat { axes: place.axes.map(|a| a.map(f64::from)), origin: place.origin.map(f64::from) }
    }

    /// Nearly the same place, as somebody would see it.
    pub fn is_like(&self, other: &Seat) -> bool {
        crate::tree::length(crate::tree::sub(self.origin, other.origin)) < 0.3 && (0..3).all(|i| crate::tree::dot(self.axes[i], other.axes[i]) > 0.999)
    }

    /// For what draws in single precision.
    pub fn place(&self) -> Place {
        Place { axes: self.axes.map(|a| a.map(|v| v as f32)), origin: self.origin.map(|v| v as f32) }
    }

    pub fn moved(&self, by: P) -> Seat {
        Seat { origin: crate::tree::add(self.origin, by), ..*self }
    }
}

/// The models of the parts of a board, which [`Fitted`] borrows.
pub struct Solids {
    pub space: Space,
    pub shelf: Shelf,
}

impl Solids {
    /// Waits until all models are read. They are kept in `models`, if there is such a folder.
    pub fn new(board: &Board, finder: &mut Finder, models: Option<PathBuf>, compute: Compute) -> Solids {
        let space = Space::new(board, finder);
        let mut shelf = Shelf::new(models, compute, || {});
        shelf.fetch(board, &space);
        shelf.finish();
        Solids { space, shelf }
    }

    pub fn fitted<'a>(&'a self, board: &'a Board, roles: &'a Roles) -> Fitted<'a> {
        Fitted::new(board, roles, &self.space, &self.shelf)
    }
}
