//! Reads what other programs draw, as a start for a sketch: DXF and SVG files, and the outlines in a picture.
//!
//! A [`Drawing`] is what was in the file: exact lines, circles, arcs, ellipses and splines, each on its layer, in the numbers of the file.
//! Nothing becomes a row of short lines on the way. [`Drawing::put`] brings it into a sketch: to scale, with ends that meet joined,
//! without doubles, and held by the rules it plainly follows. The crate knows nothing of screens or files.
//!
//! What cannot be taken over is said in [`Drawing::notes`], never left out silently.

mod dxf;
mod fit;
mod put;
mod shape;
mod svg;
mod trace;

pub use fit::fit;
pub use put::{Corner, Put, Way};
pub use shape::Shape;
pub use trace::{Dark, Grey, outlines};

use ecad_say::{Said, say};
use kern_math::Point2;

/// A line of the file, and on which layer it lies.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub shape: Shape, pub layer: usize, /** Dashed or a centre line: it only guides others. */ pub help: bool, /** How thick it is on paper in mm, if the file says so. */ pub width: Option<f64> }

/// Words on a frame, see [`sheet`]. Up is up.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub text: String,
    /// The name of the field, where it is one that somebody fills in. `text` is then what stands in it so far.
    pub tag: Option<String>,
    /// On the line the letters stand on: their left end for a `side` of 0, their middle for 0.5, their right end for 1.
    pub at: Point2, pub side: f64,
    /// How high a capital letter is, and how far the line is turned to the left.
    pub h: f64, pub turn: f64,
    /// How wide they may get. 0 if the file does not say so.
    pub room: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer { pub name: Said, /** How many lines lie on it. */ pub count: usize, /** The file itself shows it. */ pub shown: bool }

/// What was in a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub lines: Vec<Line>,
    pub layers: Vec<Layer>,
    /// Only of a frame, see [`sheet`].
    pub words: Vec<Words>,
    /// How many mm one unit of the file is, if it says so.
    pub unit: Option<f64>,
    /// It does not, but was probably drawn in inches.
    pub inches: bool,
    /// What was left out, in words.
    pub notes: Vec<Said>,
    left: Vec<(&'static str, usize)>,
}

/// The most lines that are taken from one file. A sketch with more could not be worked with.
pub const MOST: usize = 20_000;

/// What a file is, by its first bytes and its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Dxf, Svg }
impl Kind {
    pub const ENDS: [&'static str; 2] = ["dxf", "svg"];
    pub fn of(end: &str) -> Option<Self> { match end.to_ascii_lowercase().as_str() { "dxf" => Some(Self::Dxf), "svg" => Some(Self::Svg), _ => None } }
}

/// Reads a file. The error is a sentence for the user.
pub fn read(kind: Kind, bytes: &[u8]) -> Result<Drawing, Said> { take(kind, bytes, false) }

/// Reads a sheet of paper with a frame: with its words, and at its place on the paper. What a program keeps on its paper goes before what
/// is drawn beside it.
pub fn sheet(kind: Kind, bytes: &[u8]) -> Result<Drawing, Said> { take(kind, bytes, true) }

fn take(kind: Kind, bytes: &[u8], paper: bool) -> Result<Drawing, Said> {
    let mut d = match kind { Kind::Dxf => dxf::read(bytes, paper)?, Kind::Svg => svg::read(bytes, paper)? };
    for (what, n) in std::mem::take(&mut d.left) { d.notes.push(left_out(what, n)); }
    if d.lines.is_empty() { return Err(match d.notes.first() { Some(n) => say!("There is nothing in it that a sketch can take.").then(n.clone(), " "), None => say!("There is nothing drawn in it") }); }
    if d.lines.len() > MOST { return Err(say!("It has {} lines, and a sketch takes at most {MOST}. Save only the part that you need", d.lines.len())); }
    for l in &d.lines { d.layers[l.layer].count += 1; }
    // a layer that has nothing for a sketch is no choice; the others keep their order
    let mut to = vec![0; d.layers.len()];
    let mut n = 0;
    for (i, l) in d.layers.iter().enumerate() { to[i] = n; n += usize::from(l.count > 0); }
    for l in &mut d.lines { l.layer = to[l.layer]; }
    d.layers.retain(|l| l.count > 0);
    Ok(d)
}

/// The sentence of [`Drawing::notes`] about things that were left out.
fn left_out(what: &str, n: usize) -> Said {
    match what {
        "text" => say!("One text was left out.|{n} texts were left out."),
        "hatch" => say!("One hatch was left out.|{n} hatches were left out."),
        "size" => say!("One size was left out.|{n} sizes were left out."),
        "note" => say!("One note with an arrow was left out.|{n} notes with an arrow were left out."),
        "picture" => say!("One picture was left out.|{n} pictures were left out."),
        "mesh" => say!("One mesh was left out.|{n} meshes were left out."),
        "solid" => say!("One solid was left out.|{n} solids were left out."),
        "endless" => say!("One endless line was left out.|{n} endless lines were left out."),
        "double" => say!("One double line was left out.|{n} double lines were left out."),
        "table" => say!("One table was left out.|{n} tables were left out."),
        "empty-block" => say!("One block without its content was left out.|{n} blocks without their content were left out."),
        "deep-block" => say!("One block inside too many others was left out.|{n} blocks inside too many others were left out."),
        "curve" => say!("One damaged curve was left out.|{n} damaged curves were left out."),
        "path" => say!("One damaged path was left out.|{n} damaged paths were left out."),
        "empty-copy" => say!("One copy of something that is not in the file was left out.|{n} copies of something that is not in the file were left out."),
        "deep-copy" => say!("One copy inside too many others was left out.|{n} copies inside too many others were left out."),
        "foreign" => say!("One thing of another program was left out.|{n} things of another program were left out."),
        _ => say!("One thing of an unknown kind was left out.|{n} things of an unknown kind were left out."),
    }
}

impl Drawing {
    /// Corners of a box around the layers with `true`, in units of the file.
    pub fn bounds(&self, on: &[bool]) -> Option<(Point2, Point2)> {
        self.lines.iter().filter(|l| on.get(l.layer).copied().unwrap_or(true)).map(|l| l.shape.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }
    fn skip(&mut self, what: &'static str) { match self.left.iter_mut().find(|l| l.0 == what) { Some(l) => l.1 += 1, None => self.left.push((what, 1)) } }
    fn layer(&mut self, name: Said) -> usize {
        if let Some(i) = self.layers.iter().position(|l| l.name == name) { return i; }
        self.layers.push(Layer { name, count: 0, shown: true });
        self.layers.len() - 1
    }
}
