//! A picture or a drawing on a board: as print, as copper, as bare copper, or in the colours that the board itself has.
//!
//! [`Art::read`] takes an SVG file or a picture, [`Art::shapes`] makes areas of it, and [`footprint`] writes them as one
//! thing that can be moved, turned and brought to the other side.

mod color;
mod drawing;
mod label;
mod put;
mod rows;
mod spot;
mod trace;

pub use color::{Palette, Seen};
pub use label::{End, Label, code, least_width};
pub use put::{Code, add, footprint, middle_of};
pub use rows::{Row, rows};
pub use spot::{Needs, free_place};

use ecad_geom::{Nm, Pt, pt};
use ecad_poly::{Corners, PolySet, Ring, simplify_ring};
use ecad_project::Picture;

/// What the factory can still print or etch, as a width.
pub const FINEST: Nm = 120_000;
/// Outlines stay this close to those of the file.
const NEAR: Nm = 8_000;

/// What the dark places become.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum As {
    #[default]
    Print,
    /// Copper below the solder mask.
    Copper,
    /// Copper that lies open, so it shines.
    Bare,
    /// Only the solder mask is left away.
    Open,
    /// Each place gets what looks most like it: print, bare copper, mask with and without copper below, bare board.
    Colors,
}

impl As {
    pub const ALL: [As; 5] = [As::Print, As::Bare, As::Colors, As::Copper, As::Open];

    /// The word for it in a command.
    pub fn word(self) -> &'static str {
        match self {
            As::Print => "print",
            As::Copper => "copper",
            As::Bare => "bare",
            As::Open => "open",
            As::Colors => "colors",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct How {
    pub what: As,
    pub width: Nm,
    /// From where on something counts as dark: 0 for black alone, 1 for all but white. `None` looks for the best.
    pub dark: Option<f32>,
    /// Light places count instead of dark ones.
    pub inverted: bool,
    /// Grey becomes dots of different sizes, as in a newspaper.
    pub dots: bool,
    pub palette: Palette,
}

impl Default for How {
    fn default() -> How {
        How { what: As::Print, width: 20_000_000, dark: None, inverted: false, dots: false, palette: Palette::default() }
    }
}

/// Areas around zero, y down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shapes {
    pub print: PolySet,
    pub copper: PolySet,
    /// Where there is no solder mask.
    pub open: PolySet,
    /// The edge of the board, only from drawings that have a layer for it.
    pub edge: PolySet,
}

impl Shapes {
    pub fn all(&self) -> [&PolySet; 4] {
        [&self.print, &self.copper, &self.open, &self.edge]
    }

    fn all_mut(&mut self) -> [&mut PolySet; 4] {
        [&mut self.print, &mut self.copper, &mut self.open, &mut self.edge]
    }

    pub fn is_empty(&self) -> bool {
        self.all().iter().all(|s| s.is_empty())
    }

    /// Corners of all outlines, by which files grow.
    pub fn count(&self) -> usize {
        self.all().iter().flat_map(|s| s.rings()).map(Vec::len).sum()
    }

    /// How much of it is thinner than the factory can make, from 0 to 1.
    pub fn too_fine(&self) -> f64 {
        let (mut all, mut left) = (0.0, 0.0);
        for set in &self.all()[..3] {
            let mut core = (*set).clone();
            // What is gone after shrinking and growing again was too thin.
            core.inflate(-FINEST / 2, Corners::RoundAll, NEAR);
            core.inflate(FINEST / 2, Corners::RoundAll, NEAR);
            all += set.area();
            left += core.area();
        }
        if all > 0.0 { (1.0 - left / all).clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// Why a file is nothing that can be drawn on a board.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
    /// It is neither a drawing nor a picture that is known here.
    Unknown,
    /// An SVG file that is damaged, with the reason.
    Damaged(String),
    Empty,
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unread::Unknown => f.write_str("this is no picture: SVG, PNG, JPEG, GIF, BMP and WebP can be read"),
            Unread::Damaged(why) => write!(f, "the drawing is damaged: {why}"),
            Unread::Empty => f.write_str("there is nothing in it"),
        }
    }
}

impl std::error::Error for Unread {}

enum Kind {
    Drawing(drawing::Drawing),
    Picture(Picture),
}

/// A file with a drawing or a picture.
pub struct Art {
    kind: Kind,
}

impl Art {
    pub fn read(file: &[u8]) -> Result<Art, Unread> {
        let kind = match drawing::is_svg(file) {
            true => Kind::Drawing(drawing::Drawing::read(file)?),
            false => Kind::Picture(Picture::parse(file.to_vec()).filter(|p| !p.pixels().is_empty()).ok_or(Unread::Unknown)?),
        };
        Ok(Art { kind })
    }

    pub fn is_drawing(&self) -> bool {
        matches!(self.kind, Kind::Drawing(_))
    }

    /// Height for each width.
    pub fn shape(&self) -> f64 {
        let [w, h] = self.size();
        h / w
    }

    fn size(&self) -> [f64; 2] {
        match &self.kind {
            Kind::Drawing(d) => d.size,
            Kind::Picture(p) => [f64::from(p.width), f64::from(p.height)],
        }
    }

    /// The width that the file asks for, if it says one. Drawings do, pictures only guess.
    pub fn own_width(&self) -> Option<Nm> {
        match &self.kind {
            Kind::Drawing(d) => Some(ecad_geom::round(d.size[0] / 96.0 * 25.4e6)).filter(|w| *w > 0),
            Kind::Picture(_) => None,
        }
    }

    /// What is in the file and can't be taken over.
    pub fn left_out(&self) -> &[String] {
        match &self.kind {
            Kind::Drawing(d) => &d.left_out,
            Kind::Picture(_) => &[],
        }
    }

    pub fn shapes(&self, how: &How) -> Shapes {
        let how = How { width: how.width.clamp(200_000, 1_000_000_000), ..*how };
        let mut out = match &self.kind {
            Kind::Drawing(d) => d.shapes(&how),
            Kind::Picture(p) => trace::shapes(p, &how),
        };
        for set in out.all_mut() {
            tidy(set);
        }
        out
    }
}

/// Leaves out corners that nobody sees, and specks.
fn tidy(set: &mut PolySet) {
    let smallest = f64::from(FINEST).powi(2) / 4.0;
    set.polygons.retain(|p| ecad_poly::ring_area(&p.outline).abs() > smallest);
    for p in &mut set.polygons {
        p.holes.retain(|h| ecad_poly::ring_area(h).abs() > smallest);
        for ring in p.rings_mut() {
            let short: Ring = simplify_ring(ring, NEAR);
            if short.len() > 2 {
                *ring = short;
            }
        }
    }
    // With fewer corners, sides can cross that did not before.
    set.simplify();
}

/// From a place in the file to one on the board, with the middle at zero.
#[derive(Clone, Copy)]
struct Frame {
    half: [f64; 2],
    scale: f64,
}

impl Frame {
    fn new([w, h]: [f64; 2], width: Nm) -> Frame {
        Frame { half: [w / 2.0, h / 2.0], scale: f64::from(width) / w }
    }

    fn at(&self, x: f64, y: f64) -> Pt {
        pt(ecad_geom::round((x - self.half[0]) * self.scale), ecad_geom::round((y - self.half[1]) * self.scale))
    }
}
