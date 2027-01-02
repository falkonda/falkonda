//! Frames: profiles that lie along lines, with the corners cut to fit, plates that close their ends, and plates that stiffen their corners.
use ecad_say::{Said, say};
use crate::names::{Edge, Face};
use crate::norms::{Family, Group, family};
use crate::steps::Num;
use crate::{choice, record};

choice! {
    /// How bars meet in a corner.
    pub enum Meet {
        /// Both are cut slanted, so that no open end shows.
        Mitre = "mitre",
        /// One runs through, the others end at it.
        Butt = "butt",
        /// Each is cut square where its line ends.
        Square = "square",
    }
}
record! {
    /// A corner that is not like the others. It is found by any bar that ends in it.
    pub struct Joint {
        pub bar: u32 = 0,
        /// The end of that bar where its line ends, and not where it begins.
        pub last: bool = false,
        pub how: Meet = Meet::Mitre,
        /// The bar that runs through, or among three slanted ones the one that is not. 0 lets the program choose.
        pub first: u32 = 0,
    }
}
record! {
    /// A bar that is not like the others.
    pub struct Unlike { pub bar: u32 = 0, /** Empty for the size of all. */ pub size: String = String::new(), pub turn: Num = Num::from(0.0) }
}
record! {
    /// Profiles along lines.
    pub struct Frame {
        /// Drawings and curves: each of their lines gets a bar.
        pub of: Vec<u32> = vec![],
        /// Lines of them that get none: the step and the number of the line.
        pub skip: Vec<(u32, u32)> = vec![],
        /// Straight edges of what is there.
        pub edges: Vec<Edge> = vec![],
        /// The family of the profile, and its size.
        pub kind: String = "box".into(),
        pub size: String = "40 × 40 × 3".into(),
        /// A drawing with the profile, in place of those.
        pub own: u32 = 0,
        pub turn: Num = Num::from(0.0),
        /// Which place of the profile lies on the line. 0 to 2 from its outer side to its inner one, and 3 or 6 more for the middle and the
        /// inner side of its height. 4 is the middle.
        pub spot: u32 = 4,
        pub meet: Meet = Meet::Mitre,
        /// Left open between two bars, for the weld.
        pub gap: Num = Num::from(0.0),
        /// A bar that ends at a round one is cut to its shape.
        pub cope: bool = true,
        /// Straight lines in a row are one bar.
        pub whole: bool = true,
        pub joints: Vec<Joint> = vec![],
        pub unlike: Vec<Unlike> = vec![],
    }
}
choice! {
    /// Where a cap sits.
    pub enum Seat {
        /// The bar gets shorter by its thickness, so that nothing becomes longer.
        Flush = "flush",
        /// On the end, which makes the bar longer.
        On = "on",
        /// Inside of the tube.
        In = "in",
    }
}
record! {
    /// Plates that close the ends of bars.
    pub struct Cap {
        pub ends: Vec<Face> = vec![],
        pub seat: Seat = Seat::Flush,
        pub t: Num = Num::from(3.0),
        /// How far inside it sits, or how much it stands back from the edge.
        pub back: Num = Num::from(0.0),
    }
}
record! {
    /// Plates in the corners between two flat faces.
    pub struct Gusset {
        /// Two faces for each plate.
        pub at: Vec<(Face, Face)> = vec![],
        /// How far it goes along the first face, and along the second.
        pub w: Num = Num::from(80.0),
        pub h: Num = Num::from(80.0),
        pub t: Num = Num::from(5.0),
        /// How wide its two points are, so that they are not sharp.
        pub tip: Num = Num::from(10.0),
        /// Cut off in the corner, so that the weld there has room.
        pub nick: Num = Num::from(10.0),
        /// From the middle of the bars to one side.
        pub off: Num = Num::from(0.0),
    }
}

/// The number of the bar along a line of a step. It stays the same whatever else is drawn or deleted.
pub fn bar(step: u32, line: u32) -> u32 {
    if line < 4096 && step < 1 << 18 { return step * 4096 + line; }
    mixed(step, line)
}
/// A number out of two others, that no line has.
pub fn mixed(a: u32, b: u32) -> u32 { (a.rotate_left(16) ^ b.wrapping_mul(0x9e37_79b1)).wrapping_mul(0x85eb_ca6b) >> 2 | 0x4000_0000 }

impl Frame {
    pub fn family(&self) -> Option<&'static Family> { if self.own != 0 { None } else { family(&self.kind).filter(|f| f.group == Group::Profiles) } }
    pub fn unlike(&self, bar: u32) -> Option<&Unlike> { self.unlike.iter().find(|u| u.bar == bar) }
    /// The size a bar has.
    pub fn size_of(&self, bar: u32) -> &str { self.unlike(bar).map(|u| u.size.as_str()).filter(|s| !s.is_empty()).unwrap_or(&self.size) }
    /// What a profile is called: `Square tube 40 × 40 × 3`.
    pub fn called(&self, bar: u32) -> Said { self.family().map_or_else(|| say!("Own profile"), |f| named(f, self.size_of(bar))) }
}
/// A profile without its length.
pub fn named(f: &Family, size: &str) -> Said { crate::norms::Norm { of: f.id.into(), size: size.into(), ..Default::default() }.short(None) }
