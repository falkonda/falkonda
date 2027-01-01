//! How a part is milled: on what, held how, with which tools. Kept in the part, so that it comes out the same next time.
use crate::names::Body;
use crate::{choice, record};

choice! {
    /// What holds it. As long as nobody chooses, the page does.
    #[derive(Copy, Eq, Default)]
    pub enum Held { #[default] Best = "best", Vise = "vise", Plate = "plate" }
}
choice! {
    #[derive(Copy, Eq, Default)]
    pub enum Sides { #[default] Best = "best", One = "one", Both = "both" }
}
choice! {
    /// Where the machine counts from.
    #[derive(Copy, Eq, Default)]
    pub enum Zero { #[default] Corner = "corner", Middle = "middle" }
}
record! {
    /// A tool with values of one's own. Where they are 0 the proposed ones are taken.
    pub struct Cutter { /** Kind, across, length of its edges, flutes: `flat 6 20 3`. */ pub tool: String = String::new(), /** Turns a minute. */ pub turns: f64 = 0.0, /** mm/min */ pub feed: f64 = 0.0, /** mm */ pub deep: f64 = 0.0 }
}
record! {
    pub struct Mill {
        /** Empty: the one that was used last. */ pub machine: String = String::new(),
        /** What it is milled from. Empty: what the part is made of. */ pub stuff: String = String::new(),
        pub held: Held = Held::Best, pub sides: Sides = Sides::Best,
        /** Of the block beyond the part, mm. Less than 0: as much as it needs, here and below. */ pub around: f64 = -1.0, pub above: f64 = -1.0, pub below: f64 = -1.0, /** How deep the jaws hold it. */ pub grip: f64 = -1.0,
        pub tabs: bool = true,
        pub tools: Vec<Cutter> = vec![], /** No others than these. */ pub only: bool = false,
        /** Left on the walls before the last pass. */ pub leave: f64 = -1.0, /** How high the ridges on curved faces may be. */ pub ridge: f64 = 0.01,
        pub zero: Zero = Zero::Corner, /** The height 0 is the table and not the top of the block. */ pub table: bool = false,
        /** Percent of the proposed feeds. */ pub hurry: f64 = 100.0, /** The fastest that the spindle turns, 0: as the machine says. */ pub spindle: f64 = 0.0,
        /** Steps that are left out. */ pub off: Vec<String> = vec![],
        /** Three rows of a matrix that brings the chosen side up. Empty: the best side. */ pub lay: Vec<f64> = vec![],
        /** Of several bodies the one that is milled. */ pub body: Option<Body> = None,
    }
}
impl Mill {
    /// The way of turning it that was chosen, if it can be one.
    pub fn laid(&self) -> Option<[f64; 9]> { crate::print::turn(&self.lay) }
}
