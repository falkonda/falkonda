//! Furniture and boxes: cabinets and boxes out of a few numbers, joints between boards that are there, and the bands on their edges.
use crate::names::{Body, Face};
use crate::steps::{Num, On};
use crate::{choice, record};

choice! {
    /// How two boards hold together.
    pub enum Bind {
        /// Round pegs, glued in.
        Dowel = "dowel",
        /// Screws through one into the edge of the other.
        Screw = "screw",
        /// Square tabs that go through: box joints.
        Finger = "finger",
        /// One sits in a groove of the other.
        Groove = "groove",
        Dovetail = "dovetail",
        /// Only glued.
        Glue = "glue",
    }
}
record! {
    /// The joint and its numbers. Without a number it is what is usual for these boards.
    pub struct Bond {
        pub how: Bind = Bind::Dowel,
        /// How much wider a slot is than what goes in.
        pub play: Num = Num::from(0.2),
        /// The mill that cuts it leaves round corners. 0 for a saw or a laser.
        pub mill: Num = Num::from(0.0),
        /// A dowel or a screw: how wide and how long.
        pub d: Option<Num> = None,
        pub long: Option<Num> = None,
        /// From the end to the first one, and between two at most.
        pub end: Option<Num> = None,
        pub step: Option<Num> = None,
        /// How wide a finger or a tail is.
        pub wide: Option<Num> = None,
        /// How deep a groove is, and how far before the edge it ends.
        pub deep: Option<Num> = None,
        pub stop: Num = Num::from(0.0),
    }
}
choice! { pub enum Doors { /** One or two, by how wide the cabinet is. */ Auto = "auto", None = "none", One = "one", Two = "two" } }
choice! { pub enum Rear { None = "none", /** In grooves all around. */ Groove = "groove", /** Screwed on from behind. */ On = "on" } }
record! {
    /// A cabinet. Its front looks along -Y of its plane, its left lower corner lies at `x`, `y`.
    pub struct Cabinet {
        pub on: On = On::Top,
        /// What it is made of, the back as well.
        pub stuff: String = String::from("plywood"),
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        /// Outside, without doors.
        pub w: Num = Num::from(800.0),
        pub h: Num = Num::from(900.0),
        pub l: Num = Num::from(400.0),
        /// The sheet, the thin one of the back, and the one for the sides of drawers.
        pub t: Num = Num::from(18.0),
        pub thin: Num = Num::from(8.0),
        pub side: Num = Num::from(12.0),
        pub bond: Bond = Bond::default(),
        pub rear: Rear = Rear::Groove,
        /// How high it stands over the ground.
        pub base: Num = Num::from(80.0),
        pub cols: Num = Num::from(1.0),
        pub shelves: Num = Num::from(2.0),
        /// The shelves are glued in, and not laid onto pins.
        pub fixed: bool = false,
        /// Rows of holes from top to bottom.
        pub rows: bool = false,
        pub doors: Doors = Doors::Auto,
        pub drawers: Num = Num::from(0.0),
        /// How high the front of a drawer is over doors.
        pub front: Num = Num::from(160.0),
        /// Between the screws of a handle; 0 for none.
        pub grip: Num = Num::from(128.0),
        /// How thick the band on the edges is; 0 for none.
        pub band: Num = Num::from(1.0),
    }
}
choice! { pub enum Floor { None = "none", Same = "same", /** Thinner, in a groove. */ Groove = "groove" } }
choice! { pub enum Lid { None = "none", /** Shut for good. */ Shut = "shut", /** It is laid on top. */ Loose = "loose" } }
record! {
    /// A box or a drawer.
    pub struct Chest {
        pub on: On = On::Top,
        pub stuff: String = String::from("plywood"),
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub w: Num = Num::from(300.0),
        pub l: Num = Num::from(200.0),
        pub h: Num = Num::from(120.0),
        /// The sizes are those of the room inside.
        pub inside: bool = false,
        pub t: Num = Num::from(6.0),
        pub thin: Num = Num::from(6.0),
        pub bond: Bond = Bond { how: Bind::Finger, ..Bond::default() },
        pub floor: Floor = Floor::Same,
        pub lid: Lid = Lid::None,
        /// Compartments from left to right, and from front to back.
        pub nx: Num = Num::from(1.0),
        pub ny: Num = Num::from(1.0),
    }
}
record! {
    /// A joint that is not like the others: where the first body stands on the second one.
    pub struct Odd { pub a: Body = Body { step: 0, piece: 0 }, pub b: Body = Body { step: 0, piece: 0 }, pub how: Bind = Bind::Glue }
}
record! {
    /// Joints wherever two of these boards meet.
    pub struct Joinery { pub bodies: Vec<Body> = vec![], pub bond: Bond = Bond::default(), pub odd: Vec<Odd> = vec![] }
}
record! {
    /// A band on edges of boards. The finished size stays, the piece is cut smaller by it.
    pub struct Banding { pub faces: Vec<Face> = vec![], pub t: Num = Num::from(1.0) }
}
choice! {
    /// Which way the grain of a board goes.
    pub enum Grain { /** As the program thinks: along a board of a cabinet, or along its longer side. */ Auto = "auto", Long = "long", Wide = "wide", /** Any way, as in MDF. */ None = "none" }
}
impl Bond {
    /// Whether a number of it says something for this way of joining.
    pub fn has(&self, k: &str) -> bool {
        match k { "d" | "long" | "end" | "step" => matches!(self.how, Bind::Dowel | Bind::Screw), "wide" => matches!(self.how, Bind::Finger | Bind::Dovetail), "deep" | "stop" => matches!(self.how, Bind::Groove | Bind::Dovetail), "mill" => matches!(self.how, Bind::Finger | Bind::Groove), "play" => !matches!(self.how, Bind::Glue | Bind::Dowel | Bind::Screw), _ => false }
    }
}
