//! Sheet metal: a sheet, and what is bent out of it. All sizes are outside sizes, as they are on a workshop drawing.
use crate::names::Edge;
use crate::steps::{Num, On, Region};
use crate::{choice, record};

choice! {
    /// What is cut beside a bend that ends within the sheet, so that the metal does not tear there.
    pub enum Relief { Round = "round", Square = "square", /** Only a slit up to the bend. */ Tear = "tear" }
}
record! {
    /// What holds for all bends of a sheet.
    pub struct Rule {
        /// How thick the sheet is.
        pub t: Num = Num::from(2.0),
        /// The radius inside of a bend.
        pub r: Num = Num::from(2.0),
        /// Where the line lies that a bend neither stretches nor squeezes: 0 at the inside, 1 at the outside.
        pub k: Num = Num::from(0.44),
        pub relief: Relief = Relief::Round,
        /// How wide a relief is; none means as wide as the sheet is thick.
        pub slot: Option<Num> = None,
        /// How far two sides stay apart where they meet in a corner.
        pub gap: Num = Num::from(0.5),
    }
}
choice! {
    pub enum Form {
        /// A rectangle.
        Rect = "rect",
        /// The closed shapes of a sketch.
        Drawn = "drawn",
        /// An open line of a sketch, seen from the side: every corner becomes a bend.
        Path = "path",
    }
}
record! {
    /// The first sheet of a body.
    pub struct Plate {
        pub on: On = On::Top,
        pub form: Form = Form::Rect,
        pub of: u32 = 0,
        pub shapes: Vec<Region> = vec![],
        /// The lines of the sketch that a bent sheet follows; none means all.
        pub lines: Vec<u32> = vec![],
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub w: Num = Num::from(80.0),
        pub l: Num = Num::from(50.0),
        /// How wide a bent sheet is, square to its sketch.
        pub wide: Num = Num::from(50.0),
        /// The metal lies on the other side of what was drawn.
        pub flip: bool = false,
        pub rule: Rule = Rule::default(),
    }
}
choice! {
    /// Where a side stands on the edge it was pulled from.
    pub enum Seat {
        /// Flush: the part does not get longer.
        Inside = "inside",
        /// Its inner face is where the edge was.
        Outside = "outside",
        /// The bend begins at the edge, so nothing of the sheet is lost.
        Beyond = "beyond",
    }
}
choice! {
    /// What two sides do where they meet in a corner.
    pub enum Corner { /** The first one covers the end of the other. */ Over = "over", Mitre = "mitre", Open = "open" }
}
record! {
    /// Sides folded up from edges of the sheet.
    pub struct Flange {
        pub edges: Vec<Edge> = vec![],
        /// From the outside of the bend to the end.
        pub h: Num = Num::from(20.0),
        /// By how much it is bent: 90 stands upright, more leans inwards.
        pub angle: Num = Num::from(90.0),
        /// Another radius than the sheet has.
        pub r: Option<Num> = None,
        /// How far it stays away from both ends of the edge.
        pub from: Num = Num::from(0.0),
        pub upto: Num = Num::from(0.0),
        pub seat: Seat = Seat::Inside,
        pub corner: Corner = Corner::Over,
        /// To the other side of the sheet.
        pub flip: bool = false,
    }
}
choice! {
    pub enum Curl {
        /// Folded flat onto the sheet.
        Closed = "closed",
        /// Folded back with a gap.
        Open = "open",
        /// A drop: its end leans on the sheet.
        Drop = "drop",
        /// Rolled up.
        Rolled = "rolled",
    }
}
record! {
    /// Edges folded over, so that they are stiff and cut nobody.
    pub struct Hem {
        pub edges: Vec<Edge> = vec![],
        pub curl: Curl = Curl::Closed,
        /// How far it reaches back over the sheet.
        pub l: Num = Num::from(8.0),
        /// The gap of an open one, and the inner diameter of a drop or a roll.
        pub d: Num = Num::from(3.0),
        /// How far a roll goes round.
        pub angle: Num = Num::from(270.0),
        pub flip: bool = false,
    }
}
record! {
    /// A flat sheet bent along a line drawn on it. What it needs for the bend comes out of the sheet.
    pub struct Fold {
        pub of: u32 = 0,
        /// The lines of the sketch, none means all.
        pub lines: Vec<u32> = vec![],
        pub angle: Num = Num::from(90.0),
        pub r: Option<Num> = None,
        /// A step to a second level this much higher, by two bends that cancel each other.
        pub jog: Option<Num> = None,
        /// The other side of the line moves.
        pub flip: bool = false,
        /// Away from the drawing in place of towards it.
        pub down: bool = false,
    }
}
