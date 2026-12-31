//! Reads the 3D models of parts as triangles with colours, in millimetres.
//!
//! STEP files hold exact surfaces. The kernel of PartScript, a port of Open CASCADE to Rust, cuts
//! them into triangles. VRML files hold triangles already.

mod exact;
mod material;
mod step;
mod unpack;
mod vrml;
#[cfg(any(target_env = "msvc", target_os = "macos"))]
mod sincos;

pub use exact::Exact;
pub use material::Material;

use std::fmt;

/// The model of a part.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Solid {
    pub pieces: Vec<Piece>,
    /// What could not be read, for people to see.
    pub warnings: Vec<String>,
}

/// The triangles that share a material.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Piece {
    pub material: Material,
    pub points: Vec<[f32; 3]>,
    /// One per point, of length 1.
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    /// The name does not end like that of a format we read.
    Format(String),
    Damaged(String),
    /// Nothing in the file can be shown.
    Empty,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Format(name) => write!(f, "{name} is not a STEP or VRML file"),
            Error::Damaged(why) => write!(f, "the file is damaged: {why}"),
            Error::Empty => write!(f, "there is no solid or surface in the file"),
        }
    }
}

impl std::error::Error for Error {}

/// How finely curved surfaces are cut into triangles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fineness {
    /// How far a triangle may be from the true surface, in millimetres.
    pub distance: f64,
    /// How much the surface may turn from one triangle to the next, in radians.
    pub angle: f64,
}

impl Default for Fineness {
    fn default() -> Fineness {
        Fineness { distance: 0.03, angle: 0.45 }
    }
}

/// Reads a model. The end of `name` tells the format, and packed files are unpacked.
pub fn read(name: &str, bytes: &[u8], fineness: Fineness) -> Result<Solid, Error> {
    let unpacked = unpack::unpack(bytes)?;
    let bytes = unpacked.as_deref().unwrap_or(bytes);
    let end = name.trim_end_matches(".gz").rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mut solid = match end.as_str() {
        "step" | "stp" | "stpz" => step::read(bytes, fineness)?,
        "wrl" | "wrz" => vrml::read(bytes)?,
        _ => return Err(Error::Format(name.to_owned())),
    };
    solid.join();
    if solid.pieces.is_empty() { Err(Error::Empty) } else { Ok(solid) }
}

/// One body of a file that holds several.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Named {
    /// What the program that drew it calls the body. Empty if the file doesn't tell.
    pub name: String,
    /// The name of the product that it belongs to.
    pub product: String,
    pub solid: Solid,
}

/// Reads the bodies of a STEP file one by one, as those of a case. What could not be read comes as a second list. A
/// VRML file doesn't tell its bodies apart, so all of it is one.
pub fn read_apart(name: &str, bytes: &[u8], fineness: Fineness) -> Result<(Vec<Named>, Vec<String>), Error> {
    let unpacked = unpack::unpack(bytes)?;
    let own = unpacked.as_deref().unwrap_or(bytes);
    let end = name.trim_end_matches(".gz").rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if !matches!(end.as_str(), "step" | "stp" | "stpz") {
        let solid = read(name, bytes, fineness)?;
        return Ok((vec![Named { name: String::new(), product: String::new(), solid }], Vec::new()));
    }
    let (mut all, warnings) = step::read_apart(own, fineness)?;
    all.iter_mut().for_each(|b| b.solid.join());
    all.retain(|b| !b.solid.pieces.is_empty());
    if all.is_empty() { Err(Error::Empty) } else { Ok((all, warnings)) }
}

impl Solid {
    pub fn triangle_count(&self) -> usize {
        self.pieces.iter().map(|p| p.triangles.len()).sum()
    }

    /// The smallest and the largest corner of a box around it.
    pub fn bounds(&self) -> Option<[[f32; 3]; 2]> {
        let mut all = self.pieces.iter().flat_map(|p| &p.points);
        let first = *all.next()?;
        Some(all.fold([first, first], |[min, max], p| {
            [std::array::from_fn(|i| min[i].min(p[i])), std::array::from_fn(|i| max[i].max(p[i]))]
        }))
    }

    /// Makes one piece of all with the same material.
    fn join(&mut self) {
        let mut out: Vec<Piece> = Vec::new();
        for p in self.pieces.drain(..).filter(|p| !p.triangles.is_empty()) {
            match out.iter_mut().find(|o| o.material == p.material) {
                Some(o) => o.append(p),
                None => out.push(p),
            }
        }
        self.pieces = out;
    }
}

impl Piece {
    fn append(&mut self, other: Piece) {
        let first = self.points.len() as u32;
        self.points.extend(other.points);
        self.normals.extend(other.normals);
        self.triangles.extend(other.triangles.iter().map(|t| t.map(|i| i + first)));
    }
}
