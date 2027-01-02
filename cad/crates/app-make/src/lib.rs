//! Can it be made? See `Cargo.toml`.
//!
//! ```text
//! let look = Look::new(&body, &seen, &[], &stop)?;
//! let all = [mill(&look, Stuff::Metal), mould(&look, &RESINS[0], None), sheet(&body, &look, None), print(&look, &settings, &watch)];
//! ```
pub mod look;
mod mill;
mod mould;
mod print;
mod see;
mod sheet;

pub use look::Look;
pub use mill::{Stuff, mill};
pub use mould::{RESINS, Resin, mould, resin};
pub use print::{print, shape};
pub use see::{Reached, See, Shown, see};
pub use sheet::sheet;

use ecad_say::{Said, say, word};
use kern_math::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Way { Print, Mill, Sheet, Mould }
impl Way {
    pub const ALL: [Self; 4] = [Self::Print, Self::Mill, Self::Sheet, Self::Mould];
    pub fn name(self) -> &'static str { match self { Self::Print => word!("3D printing"), Self::Mill => word!("Milling"), Self::Sheet => word!("Sheet metal"), Self::Mould => word!("Injection moulding") } }
}

/// How bad it is. `Bad` cannot be made like this, `Warn` can, but it costs more or may look poor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade { Bad, Warn, Good }

/// What a point is about. A test can ask for it without reading the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum About { Undercut, Side, Corner, Deep, Hole, Wall, Thick, Draft, Setups, Bend, Edge, Kind, Print, Lathe }

/// What would mend a point, in terms of the body. Who holds the steps makes a step of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// Fillet these edges.
    Fillet { edges: Vec<usize>, r: f64 },
    /// Lean the first faces, so that it gets narrower along `pull`, and the second ones the other way. At the flat face `from` all stays as it is.
    Draft { faces: [Vec<usize>; 2], pull: Vec3, deg: f64, from: usize },
    /// Hollow it out, open at this face.
    Shell { open: usize, t: f64 },
    /// The wall between two faces gets this thick, if a number says how thick it is.
    Wall { faces: [usize; 2], t: f64 },
    /// The round faces get this radius.
    Radius { faces: Vec<usize>, r: f64 },
    Print(app_print::Fix),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub grade: Grade, pub about: About,
    /// What it is, and why that matters.
    pub say: Said, pub why: Said,
    pub faces: Vec<usize>, pub edges: Vec<usize>,
    /// Where to look.
    pub at: Option<Vec3>,
    pub fix: Option<Fix>,
}
impl Point {
    fn new(grade: Grade, about: About, say: Said, why: Said) -> Self { Self { grade, about, say, why, faces: vec![], edges: vec![], at: None, fix: None } }
    fn faces(mut self, l: Vec<usize>) -> Self { self.faces = l; self }
    fn edges(mut self, l: Vec<usize>) -> Self { self.edges = l; self }
    fn at(mut self, p: Vec3) -> Self { self.at = Some(p); self }
    fn fix(mut self, f: Option<Fix>) -> Self { self.fix = f; self }
}

/// What came out for one way of making it.
#[derive(Clone, Debug)]
pub struct Verdict {
    pub way: Way,
    /// Worst first.
    pub points: Vec<Point>,
    /// Numbers that were chosen or found, each with what it is.
    pub facts: Vec<(Said, Said)>,
    /// The triangles of the look that a point is about, 0 where nothing is.
    pub heat: Vec<Heat>,
    /// The directions it is made from: tools come from there, or a mould opens along the first.
    pub from: Vec<Vec3>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heat { #[default] Fine, Warn, Bad }

impl Verdict {
    fn new(way: Way, look: &Look) -> Self { Self { way, points: vec![], facts: vec![], heat: vec![Heat::Fine; look.mid.len()], from: vec![] } }
    pub fn grade(&self) -> Grade { self.points.iter().map(|p| p.grade).min().unwrap_or(Grade::Good) }
    /// Colours where the points are and sorts them. `on` = triangles that were marked one by one.
    fn close(mut self, look: &Look) -> Self {
        for p in &self.points {
            let h = match p.grade { Grade::Good => continue, Grade::Warn => Heat::Warn, Grade::Bad => Heat::Bad };
            // where single triangles are marked already the face as a whole is not
            if matches!(p.about, About::Undercut | About::Side | About::Thick) { continue; }
            for t in look.of(&p.faces) { self.heat[t] = self.heat[t].max(h); }
        }
        self.points.sort_by_key(|p| p.grade);
        self
    }
    /// One sentence for the whole.
    pub fn sum(&self) -> Said {
        let bad = self.points.iter().filter(|p| p.grade == Grade::Bad).count();
        let warn = self.points.iter().filter(|p| p.grade == Grade::Warn).count();
        match (bad, warn) { (0, 0) => say!("Can be made as it is"), (0, n) => say!("Can be made. {n} thing to look at|Can be made. {n} things to look at"), (n, _) => say!("Not like this. {n} thing stands in the way|Not like this. {n} things stand in the way") }
    }
}

/// A length as people write it.
pub fn mm(v: f64) -> String { let v = if v < 10.0 { (v * 100.0).round() / 100.0 } else { (v * 10.0).round() / 10.0 }; ecad_say::plain!("{v} mm") }
/// How a direction is called. None if it is slanted.
fn side(d: Vec3) -> Option<Said> {
    for (a, up, down) in [(Vec3::Z, say!("above", as "side"), say!("below", as "side")), (Vec3::X, say!("the right", as "side"), say!("the left", as "side")), (Vec3::Y, say!("the back", as "side"), say!("the front", as "side"))] { let k = d.dot(a); if k > 0.9999 { return Some(up); } if k < -0.9999 { return Some(down); } }
    None
}
