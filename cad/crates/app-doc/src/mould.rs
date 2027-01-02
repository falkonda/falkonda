//! A mould around a part. What is not chosen is worked out from the part: which way it opens, how thick it is, how much larger its cavity has to be.
use crate::names::Body;
use crate::steps::Num;
use crate::{choice, record};
use ecad_say::{Said, say};

choice! {
    /// What the mould is for.
    pub enum Cast {
        /// Hot plastic under pressure, in metal.
        Inject = "inject",
        /// Resin that is poured into silicone.
        Silicone = "silicone",
        /// Resin that is poured into printed halves.
        Print = "print",
    }
}
choice! {
    /// A side, as the part stands in the view. `Best` is worked out.
    pub enum Toward { Best = "best", Up = "up", Down = "down", Front = "front", Back = "back", Left = "left", Right = "right" }
}
impl Toward {
    pub fn way(&self) -> Option<[f64; 3]> { Some(match self { Self::Best => return None, Self::Up => [0.0, 0.0, 1.0], Self::Down => [0.0, 0.0, -1.0], Self::Front => [0.0, -1.0, 0.0], Self::Back => [0.0, 1.0, 0.0], Self::Left => [-1.0, 0.0, 0.0], Self::Right => [1.0, 0.0, 0.0] }) }
    pub fn name(&self) -> Said { match self { Self::Best => say!("Best"), Self::Up => say!("Up"), Self::Down => say!("Down"), Self::Front => say!("Front"), Self::Back => say!("Back"), Self::Left => say!("Left"), Self::Right => say!("Right") } }
    pub const SIDES: [Self; 6] = [Self::Up, Self::Down, Self::Front, Self::Back, Self::Left, Self::Right];
}
record! {
    pub struct Mould {
        /// The largest one if none is chosen. It stays.
        pub of: Option<Body> = None,
        pub cast: Cast = Cast::Inject,
        /// A plastic of [`PLASTICS`]. It decides how much the part shrinks, and how thin a vent has to be.
        pub resin: String = "abs".into(),
        /// Where the upper half goes when the mould opens.
        pub open: Toward = Toward::Best,
        /// The side from which it is filled.
        pub fill: Toward = Toward::Best,
        /// How much smaller the part gets when it cools or hardens, in percent; none means what is usual for the plastic.
        pub shrink: Option<Num> = None,
        /// Around the part at the sides, and above and below; none means what is usual for its size.
        pub wall: Option<Num> = None,
        pub over: Option<Num> = None,
        /// No more pieces from the side than this.
        pub slides: Num = Num::from(4.0),
        pub pins: bool = true,
        pub feed: bool = true,
        pub vents: bool = true,
        /// Also the trays in which halves of silicone are cast.
        pub trays: bool = true,
    }
}

/// A plastic: its id, by how many percent it usually shrinks, and how deep a vent may be before it gets in, in mm.
pub struct Plastic { pub id: &'static str, pub shrink: f64, pub vent: f64 }
const fn p(id: &'static str, shrink: f64, vent: f64) -> Plastic { Plastic { id, shrink, vent } }
/// Shrinkage: the middle of what the tables of moulders give, without glass in it (rjcmold.com, specialchem.com). Vents: thin plastics need thinner ones.
pub const PLASTICS: [Plastic; 10] = [p("abs", 0.6, 0.03), p("pp", 1.5, 0.02), p("pc", 0.7, 0.03), p("pa", 1.5, 0.015), p("pom", 2.0, 0.02), p("pe", 2.5, 0.02), p("ps", 0.5, 0.03), p("pbt", 1.7, 0.015), p("pmma", 0.5, 0.03), p("lcp", 0.3, 0.015)];
pub fn plastic(id: &str) -> &'static Plastic { PLASTICS.iter().find(|p| p.id == id).unwrap_or(&PLASTICS[0]) }
impl Mould {
    /// What is usual: resins that are poured hardly shrink.
    pub fn usual_shrink(&self) -> f64 { if self.cast == Cast::Inject { plastic(&self.resin).shrink } else { 0.3 } }
}
