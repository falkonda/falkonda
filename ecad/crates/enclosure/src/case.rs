//! The case as its bodies, with triangles that rays find.

use ecad_say::{Said, code, plain, say};
use crate::matter::{Matter, PLASTIC};
use crate::tree::{NOWHERE, P, Room, Tree, Triangle, both, cross, dot, size};
use ecad_solid::{Error, Fineness, Solid};
use std::path::Path;

/// One body of the case: a lid, a button, a lens.
#[derive(Clone, Debug)]
pub struct Piece {
    /// What the file calls it, or its number if it has no name that tells something.
    pub name: String,
    pub solid: Solid,
    pub room: Room,
    /// In cubic millimetres.
    pub volume: f64,
    pub matter: Matter,
    /// Neither the file nor a person says what it is made of.
    pub is_guess: bool,
    /// One sees through it.
    pub is_clear: bool,
    /// It is no case, but belongs to this board, by its number in the product.
    pub guest: Option<usize>,
}

impl Piece {
    /// Its name as people see it.
    pub fn title(&self) -> Said {
        match self.name.strip_prefix("piece ").and_then(|n| n.parse::<u32>().ok()) {
            Some(n) => say!("piece {}", n.to_string()),
            None => Said::name(self.name.clone()),
        }
    }
}

/// A case, in the coordinates of its file, in millimetres.
#[derive(Clone, Debug)]
pub struct Case {
    pub pieces: Vec<Piece>,
    /// What could not be read.
    pub warnings: Vec<String>,
    /// All of it. [`Triangle::of`] is the number of a piece.
    pub tree: Tree,
    pub room: Room,
}

/// Openings are measured to a twentieth of a millimetre, so round ones have to be round.
const FINE: Fineness = Fineness { distance: 0.02, angle: 0.35 };
/// Smaller pieces, in cubic millimetres, are nothing.
const LEAST: f64 = 1e-3;

impl Case {
    pub fn open(path: &Path) -> Result<Case, String> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Case::read(&name, &bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn read(name: &str, bytes: &[u8]) -> Result<Case, Error> {
        let (all, warnings) = ecad_solid::read_apart(name, bytes, FINE)?;
        let mut pieces: Vec<Piece> = Vec::new();
        for b in all {
            let (room, volume) = about(&b.solid);
            if volume.abs() < LEAST {
                continue;
            }
            let name = [&b.name, &b.product].into_iter().find(|n| !is_number(n)).cloned();
            let known = Matter::named(&b.name).or_else(|| Matter::named(&b.product));
            let count = pieces.iter().filter(|p| name.as_ref().is_some_and(|n| p.name == *n || p.name.starts_with(&format!("{n} (")))).count();
            let name = match name {
                Some(n) if count > 0 => format!("{n} ({})", count + 1),
                Some(n) => n,
                None => plain!("piece {}", pieces.len() + 1),
            };
            let is_clear = b.solid.pieces.iter().all(|p| p.material.opacity < 0.95);
            pieces.push(Piece { name, room, volume: volume.abs(), matter: known.unwrap_or(PLASTIC), is_guess: known.is_none(), is_clear, guest: None, solid: b.solid });
        }
        if pieces.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Case::of(pieces, warnings))
    }

    fn of(pieces: Vec<Piece>, warnings: Vec<String>) -> Case {
        let mut all = Vec::new();
        for (i, p) in pieces.iter().enumerate() {
            all.extend(triangles(&p.solid, i as u32));
        }
        let room = pieces.iter().fold(NOWHERE, |r, p| both(r, p.room));
        Case { pieces, warnings, tree: Tree::new(all), room }
    }

    /// The same without some pieces, such as a board that was drawn into the case.
    pub fn without(self, out: &[usize]) -> Case {
        let own = self.pieces.into_iter().enumerate();
        let pieces = own.filter(|(i, _)| !out.contains(i)).map(|(_, p)| p).collect();
        Case::of(pieces, self.warnings)
    }

    /// The same with things that stand in it.
    pub(crate) fn with(self, guests: impl IntoIterator<Item = Piece>) -> Case {
        let mut pieces = self.pieces;
        pieces.extend(guests);
        Case::of(pieces, self.warnings)
    }

    /// Says what the case is made of: all of it, or the pieces with a word in their name.
    pub fn made_of(&mut self, piece: Option<&str>, matter: Matter) -> bool {
        let is_own = |p: &Piece| piece.is_none_or(|w| p.name.to_lowercase().contains(&w.to_lowercase()));
        // One word for all doesn't turn a lens or a gasket into metal.
        let mut any = false;
        for p in self.pieces.iter_mut().filter(|p| is_own(p) && (piece.is_some() || p.is_guess && !p.is_clear)) {
            (p.matter, p.is_guess, any) = (matter, false, true);
        }
        any
    }

    /// The pieces that a point is in.
    pub fn at(&self, p: P) -> impl Iterator<Item = usize> {
        // Not along an axis, where it would run in the faces themselves.
        const WAY: P = [0.267_261_241_9, 0.534_522_483_8, 0.801_783_725_7];
        let mut count: Vec<(u32, usize)> = Vec::new();
        for h in self.tree.all(p, WAY, f64::INFINITY) {
            match count.iter_mut().find(|c| c.0 == h.of) {
                Some(c) => c.1 += 1,
                None => count.push((h.of, 1)),
            }
        }
        count.into_iter().filter(|c| c.1 % 2 == 1).map(|c| c.0 as usize)
    }

    pub fn is_in(&self, p: P) -> bool {
        self.at(p).next().is_some()
    }
}

/// `Body1`, `Solid 3`, `Extrude2` and the like, which programs give by themselves.
fn is_number(name: &str) -> bool {
    let own = name.trim_end_matches(|c: char| c.is_ascii_digit() || " _-.()".contains(c)).to_lowercase();
    ["", "body", "solid", "shell", "part", "component", "brep", "solidbody", "manifold", "extrude", "boss-extrude", code("open cascade step translator")].contains(&own.as_str())
}

pub(crate) fn triangles(solid: &Solid, of: u32) -> impl Iterator<Item = Triangle> {
    solid.pieces.iter().flat_map(move |p| {
        p.triangles.iter().map(move |t| Triangle { corners: t.map(|i| p.points[i as usize].map(f64::from)), of })
    })
}

/// The box around a body, and its volume.
pub(crate) fn about(solid: &Solid) -> (Room, f64) {
    let mut room = NOWHERE;
    let all: Vec<Triangle> = triangles(solid, 0).collect();
    room = all.iter().fold(room, |r, t| both(r, t.room()));
    if size(room).iter().any(|v| !v.is_finite()) {
        return (room, 0.0);
    }
    // From a corner of the box, so that large coordinates cost nothing.
    let o = room[0];
    let from = |p: P| [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
    let volume = all.iter().map(|t| dot(from(t.corners[0]), cross(from(t.corners[1]), from(t.corners[2]))) / 6.0).sum();
    (room, volume)
}
