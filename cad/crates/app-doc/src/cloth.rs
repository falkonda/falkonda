//! How faces of a part are laid flat, to be cut out of fabric, leather or veneer. Kept in the part, so that a pattern comes out the same again.
use crate::names::{Body, Edge, Face, Pos};
use crate::{choice, record};

record! {
    /// A seam that was drawn across faces: the plane it runs in, and its ends. Without ends it runs on to the next seam or the border.
    pub struct Cut { pub at: Pos = [0.0; 3], pub up: Pos = [0.0, 0.0, 1.0], pub from: Option<Pos> = None, pub to: Option<Pos> = None, /** Only there for others to end at. */ pub shut: bool = false }
}
choice! {
    /// Which way the thread or the grain runs on the shape.
    #[derive(Copy, Eq, Default)]
    pub enum Thread { #[default] Long = "long", X = "x", Y = "y", Z = "z" }
}
record! {
    pub struct Cloth {
        /** Nothing: all faces of the body. */ pub faces: Vec<Face> = vec![], /** Of several bodies the one that is covered. */ pub body: Option<Body> = None,
        /** Seams are those of the two lists. Else the program looks for them, and the edges here are seams in any case. */ pub own: bool = false,
        pub edges: Vec<Edge> = vec![], pub cuts: Vec<Cut> = vec![],
        /** Every sharp edge becomes a seam, none is folded. */ pub sharp: bool = false,
        pub stuff: String = "leather".into(),
        /** mm. Less than 0: as is usual for the stuff, here and below. */ pub thick: f64 = -1.0, /** It lines the inside of the faces. */ pub inside: bool = false,
        /** Percent that it may stretch. */ pub give: f64 = -1.0, /** Degrees that its threads may lean. */ pub lean: f64 = -1.0,
        pub thread: Thread = Thread::Long, /** The thread is turned by so many degrees from there. */ pub turn: f64 = 0.0,
        pub allow: f64 = -1.0, pub hem: f64 = -1.0, /** mm from one mark to the next. 0: none. */ pub marks: f64 = 60.0,
        pub paper: String = "A4".into(),
    }
}
