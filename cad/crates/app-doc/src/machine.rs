//! Machine parts that are asked for by what they have to do: shafts and springs, which are steps of their own, and what was asked of them and of
//! bearings and bolts in an assembly. What the numbers mean is in `app-bear`.
use ecad_say::{Said, say, word};
use crate::choice;
use crate::names::Body;
use crate::part::Part;
use crate::record;
use crate::steps::{Does, Num, On};

record! {
    /// A piece of a shaft: how long, how thick, and the radius in the corner to the next one.
    pub struct Stage { pub long: f64 = 20.0, pub d: f64 = 20.0, pub round: f64 = 0.0 }
}
record! {
    /// A groove for a key: its middle from the left end, and where around the shaft it is, in degrees.
    pub struct Slot { pub at: f64 = 10.0, pub long: f64 = 16.0, pub wide: f64 = 6.0, pub deep: f64 = 3.5, pub turn: f64 = 0.0 }
}
record! {
    /// A groove for a retaining ring: its left side, and how wide and deep it is.
    pub struct Groove { pub at: f64 = 5.0, pub wide: f64 = 1.3, pub deep: f64 = 0.5 }
}
record! {
    /// A turned shaft. It lies along the axis of its place and begins there.
    pub struct Bar {
        pub on: On = On::Top,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub flip: bool = false,
        pub stages: Vec<Stage> = vec![Stage { long: 20.0, d: 17.0, round: 0.3 }, Stage { long: 40.0, d: 20.0, round: 0.0 }, Stage { long: 20.0, d: 17.0, round: 0.0 }],
        pub slots: Vec<Slot> = vec![],
        pub grooves: Vec<Groove> = vec![],
        /// A hole all along. 0: none.
        pub bore: Num = Num::from(0.0),
        /// The bevel at both ends.
        pub bevel: f64 = 1.0,
    }
}
impl Bar {
    pub fn long(&self) -> f64 { self.stages.iter().map(|s| s.long).sum() }
    pub fn thick(&self) -> f64 { self.stages.iter().map(|s| s.d).fold(0.0, f64::max) }
    /// The piece at a place from the left end.
    pub fn at(&self, x: f64) -> Option<&Stage> { let mut z = 0.0; self.stages.iter().find(|s| { z += s.long; x < z - 1e-9 }).or(self.stages.last()) }
    /// What is wrong with its numbers, in words.
    pub fn fault(&self, bore: f64) -> Option<Said> {
        let n = crate::sums::number;
        if self.stages.is_empty() { return Some(say!("A shaft needs at least one piece")); }
        for (i, s) in self.stages.iter().enumerate() {
            if !(s.long > 0.0 && s.d > 0.0 && s.long < 20_000.0 && s.d < 2_000.0) { return Some(say!("Piece {} has no size", i + 1)); }
            if bore >= s.d { return Some(say!("The hole of {} mm leaves nothing of piece {}", n(bore), i + 1)); }
        }
        let l = self.long();
        for s in &self.slots {
            let Some(p) = self.at(s.at) else { continue };
            if s.long < s.wide || s.at - s.long / 2.0 < -1e-9 || s.at + s.long / 2.0 > l + 1e-9 { return Some(say!("A groove for a key reaches past the end of the shaft")); }
            if s.wide >= p.d || s.deep >= (p.d - bore) / 2.0 { return Some(say!("A groove for a key is too large for a piece of {} mm", n(p.d))); }
        }
        for g in &self.grooves { let Some(p) = self.at(g.at + g.wide / 2.0) else { continue }; if g.at < 0.0 || g.at + g.wide > l || g.wide <= 0.0 || g.deep * 2.0 >= p.d - bore { return Some(say!("A groove for a ring does not fit there")); } }
        None
    }
    pub fn says(&self) -> Said { say!("Shaft ⌀{} × {}", crate::sums::number(self.thick()), crate::sums::number(self.long())) }
}

choice! {
    /// What a spring does when somebody lets go of it: it pushes, it pulls or it turns back.
    pub enum Winds { Push = "push", Pull = "pull", Twist = "twist" }
}
choice! {
    /// The ends of one that is pushed.
    pub enum Ends { Ground = "ground", Closed = "closed", Open = "open" }
}
record! {
    /// A spring wound of round wire. It stands on its place, its axis upright.
    pub struct Coil {
        pub on: On = On::Top,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub flip: bool = false,
        pub winds: Winds = Winds::Push,
        pub d: Num = Num::from(1.0),
        /// Its width from the middle of the wire to the middle of the wire.
        pub middle: Num = Num::from(10.0),
        /// The turns that work. The flat ones at the ends come on top.
        pub turns: Num = Num::from(6.0),
        /// As long as it is when nothing acts on it. The others are as long as their turns make them.
        pub free: Num = Num::from(30.0),
        /// How it is drawn: this much shorter, longer or turned (degrees) than when nothing acts on it.
        pub moved: Num = Num::from(0.0),
        pub ends: Ends = Ends::Ground,
        /// Wound like a left-hand thread.
        pub left: bool = false,
        /// How long the legs of one that is twisted are.
        pub legs: [f64; 2] = [20.0, 20.0],
        /// The force with which one that is pulled is wound shut, in N, and how round its hooks leave the body, as a share of its width.
        pub start: f64 = 0.0,
        pub hook: f64 = 0.25,
    }
}
/// A spring with its numbers worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wound { pub d: f64, pub middle: f64, pub turns: f64, pub free: f64, pub moved: f64 }
impl Winds {
    pub fn name(&self) -> &'static str { match self { Winds::Push => word!("Compression spring"), Winds::Pull => word!("Extension spring"), Winds::Twist => word!("Torsion spring") } }
}
impl Coil {
    pub fn sizes(&self, num: &mut dyn FnMut(&Num) -> Result<f64, Said>) -> Result<Wound, Said> { Ok(Wound { d: num(&self.d)?, middle: num(&self.middle)?, turns: num(&self.turns)?, free: num(&self.free)?, moved: num(&self.moved)? }) }
    pub fn says(&self, w: &Wound) -> Said { let n = crate::sums::number; say!("{}, wire {}, ⌀{}, {} turns", Said::known(self.winds.name()), n(w.d), n(w.middle + w.d), n(w.turns)) }
    pub fn push(&self, w: &Wound) -> app_bear::spring::Push { app_bear::spring::Push { d: w.d, middle: w.middle, turns: w.turns, free: w.free, ends: match self.ends { Ends::Ground => app_bear::spring::Ends::Ground, Ends::Closed => app_bear::spring::Ends::Closed, Ends::Open => app_bear::spring::Ends::Open } } }
    pub fn pull(&self, w: &Wound) -> app_bear::spring::Pull { app_bear::spring::Pull { d: w.d, middle: w.middle, turns: w.turns, start: self.start, hook: self.hook * w.middle } }
    pub fn twist(&self, w: &Wound) -> app_bear::spring::Twist { app_bear::spring::Twist { d: w.d, middle: w.middle, turns: w.turns, legs: (self.legs[0], self.legs[1]) } }
}

choice! {
    /// What sits on a shaft.
    pub enum Sits { Bearing = "bearing", Keyed = "key", Pressed = "press", End = "end" }
}
impl Sits {
    pub fn to(&self) -> app_bear::shaft::Sits { use app_bear::shaft::Sits as S; match self { Sits::Bearing => S::Bearing, Sits::Keyed => S::Keyed, Sits::Pressed => S::Pressed, Sits::End => S::End } }
}
record! {
    /// A place on a shaft: what sits there, how wide it is, and what acts there. A force across in N and its direction in degrees, a push along to
    /// the right, a twist in Nm, and a mass that hangs there in kg.
    pub struct Seat {
        pub sits: Sits = Sits::Keyed,
        pub at: f64 = 50.0,
        pub wide: f64 = 20.0,
        pub across: f64 = 0.0,
        pub toward: f64 = 0.0,
        pub along: f64 = 0.0,
        pub twist: f64 = 0.0,
        pub mass: f64 = 0.0,
        /// It takes what pushes along the shaft.
        pub fixed: bool = false,
        /// Exactly that thick; 0: proposed.
        pub d: f64 = 0.0,
    }
}
record! {
    pub struct AskShaft {
        pub steel: String = "C45".into(),
        pub seats: Vec<Seat> = vec![Seat { sits: Sits::Bearing, at: 10.0, wide: 12.0, fixed: true, ..Seat::default() }, Seat { at: 50.0, wide: 24.0, across: 500.0, twist: 20.0, ..Seat::default() }, Seat { sits: Sits::Bearing, at: 90.0, wide: 12.0, ..Seat::default() }, Seat { sits: Sits::End, at: 120.0, wide: 30.0, twist: -20.0, ..Seat::default() }],
        pub speed: f64 = 1500.0,
        /// It turns while its loads stand still. Otherwise the loads only come and go.
        pub turns: bool = true,
        /// How much of the twist swings: 0 steady, 0.5 on and off, 1 to and fro.
        pub swings: f64 = 0.5,
        pub shock: f64 = 1.25,
        pub peak: f64 = 1.5,
        pub rough: f64 = 6.3,
        pub safe: f64 = 1.5,
        /// As far as it may sag: a part of the distance between its bearings.
        pub sag: f64 = 3000.0,
    }
}
choice! { pub enum Rolls { Deep = "deep", Slanted = "slanted", Roller = "roller", Taper = "taper", Thrust = "thrust" } }
impl Default for Rolls { fn default() -> Self { Rolls::Deep } }
impl Rolls {
    pub const ALL: [Rolls; 5] = [Rolls::Deep, Rolls::Slanted, Rolls::Roller, Rolls::Taper, Rolls::Thrust];
    pub fn to(&self) -> app_bear::bearing::Kind { use app_bear::bearing::Kind as K; match self { Rolls::Deep => K::Deep, Rolls::Slanted => K::Slanted, Rolls::Roller => K::Roller, Rolls::Taper => K::Taper, Rolls::Thrust => K::Thrust } }
    /// The family of standard parts it is.
    pub fn family(&self) -> &'static str { match self { Rolls::Deep => "ball", Rolls::Slanted => "angular", Rolls::Roller => "roller", Rolls::Taper => "taper", Rolls::Thrust => "thrust" } }
    pub fn of(family: &str) -> Option<Rolls> { Self::ALL.iter().find(|r| r.family() == family).cloned() }
}
choice! { pub enum Clean { Very = "very", Usual = "usual", Some = "some", Bad = "bad" } }
impl Clean { pub fn to(&self) -> app_bear::bearing::Clean { use app_bear::bearing::Clean as C; match self { Clean::Very => C::Very, Clean::Usual => C::Usual, Clean::Some => C::Some, Clean::Bad => C::Bad } } }
record! {
    /// One stretch of what a bearing does: how much of the time, how fast, what pushes across and along.
    pub struct Stretch { pub share: f64 = 1.0, pub speed: f64 = 1500.0, pub across: f64 = 500.0, pub along: f64 = 0.0 }
}
record! {
    pub struct AskBearing {
        pub rolls: Rolls = Rolls::Deep,
        pub stretches: Vec<Stretch> = vec![Stretch::default()],
        /// The most while it hardly turns.
        pub worst: [f64; 2] = [0.0, 0.0],
        pub hours: f64 = 10_000.0,
        pub sure: f64 = 90.0,
        pub shock: f64 = 1.2,
        /// The shaft it sits on; 0: no matter. The widest it may be outside; 0: no matter.
        pub bore: f64 = 0.0,
        pub outer: f64 = 0.0,
        pub oil: f64 = 100.0,
        pub warm: f64 = 60.0,
        pub grease: bool = true,
        pub clean: Clean = Clean::Usual,
        pub believes: bool = false,
        /// It sits on a shaft: the number of that duty, and which of its bearings it is, from the left. Its loads come from there. 0: on none.
        pub shaft: u32 = 0,
        pub nth: u32 = 0,
    }
}
impl AskBearing {
    pub fn duty(&self) -> app_bear::bearing::Duty {
        use app_bear::bearing as b;
        b::Duty { stretches: self.stretches.iter().map(|s| b::Stretch { share: s.share, speed: s.speed, across: s.across, along: s.along }).collect(), hours: self.hours, sure: self.sure, worst: (self.worst[0], self.worst[1]), shock: self.shock, oil: b::Oil { grade: self.oil, warm: self.warm, grease: self.grease, clean: self.clean.to() }, believes: self.believes }
    }
}
record! {
    /// A part that is clamped: how thick, how wide around the bolt, what it is made of (see `app_bear::bolt::PARTS`).
    pub struct Clamped { pub thick: f64 = 10.0, pub outer: f64 = 40.0, pub of: String = "S235".into() }
}
record! {
    pub struct AskBolt {
        /// A hexagon instead of a cap with a socket.
        pub hex: bool = false,
        pub grade: String = "8.8".into(),
        /// 0: proposed.
        pub size: String = String::new(),
        pub layers: Vec<Clamped> = vec![Clamped::default(), Clamped::default()],
        pub nut: bool = true,
        /// Without a nut: how deep it goes into the last part, 0 for twice its own width.
        pub deep: f64 = 0.0,
        pub into: String = "S235".into(),
        /// How many share the load, and the circle they stand on.
        pub count: u32 = 4,
        pub circle: f64 = 80.0,
        /// What acts on all together: the most and the least pull in N, a shove across, a twist around their middle and a moment that tilts, in Nm.
        pub pull: [f64; 2] = [5000.0, 0.0],
        pub shove: f64 = 0.0,
        pub twist: f64 = 0.0,
        pub tilt: f64 = 0.0,
        /// Force that has to stay in each joint, as for a seal.
        pub keep: f64 = 0.0,
        pub scatter: f64 = 1.6,
        pub rubs: f64 = 0.12,
        pub parts_rub: f64 = 0.12,
        pub rough: f64 = 16.0,
        pub enters: f64 = 0.5,
        /// °C that bolts and parts get warmer.
        pub hotter: [f64; 2] = [0.0, 0.0],
    }
}
record! {
    pub struct AskSpring {
        pub winds: Winds = Winds::Push,
        pub wire: String = "SH".into(),
        /// Forces in N, or twists in Nmm, and the way between them in mm or degrees.
        pub low: f64 = 10.0,
        pub high: f64 = 50.0,
        pub travel: f64 = 10.0,
        pub often: f64 = 100_000.0,
        /// In a tube of that width, over a rod of that one; 0: no matter. Its length under the high force; 0: no matter.
        pub tube: f64 = 0.0,
        pub rod: f64 = 0.0,
        pub length: f64 = 0.0,
        pub ends: Ends = Ends::Ground,
        /// Both ends flat (0.5), one of them on a pivot (0.7), both on pivots (1), or led by a tube or a rod (0).
        pub stands: f64 = 0.5,
        pub peened: bool = false,
        pub legs: [f64; 2] = [20.0, 20.0],
    }
}
impl AskSpring {
    pub fn work(&self) -> app_bear::spring::Work {
        use app_bear::spring::Stands as S;
        app_bear::spring::Work { low: self.low, high: self.high, often: self.often, stands: if self.stands <= 0.0 { S::Led } else if self.stands < 0.6 { S::Flat } else if self.stands < 0.85 { S::Half } else { S::Pivots }, peened: self.peened }
    }
    pub fn want(&self) -> app_bear::spring::Want {
        app_bear::spring::Want { work: self.work(), travel: self.travel, tube: self.tube, rod: self.rod, length: self.length, ends: match self.ends { Ends::Ground => app_bear::spring::Ends::Ground, Ends::Closed => app_bear::spring::Ends::Closed, Ends::Open => app_bear::spring::Ends::Open } }
    }
}
choice! { pub enum Asks { Shaft(AskShaft) = "shaft", Bearing(AskBearing) = "bearing", Bolt(AskBolt) = "bolt", Spring(AskSpring) = "spring" } }
record! {
    /// What was asked of some components of an assembly.
    pub struct Duty { pub on: Vec<u32> = vec![], /** How often its part was changed from here, so that one step back takes both along. */ pub made: u32 = 0, pub asks: Asks = Asks::Shaft(AskShaft::default()) }
}

impl Part {
    /// The shaft or the spring that this part is, if it is nothing else.
    pub fn is_bar(&self) -> Option<(u32, &Bar)> { if let [s] = &self.steps[..] && let Does::Shaft(g) = &s.does { Some((s.id, g)) } else { None } }
    pub fn is_coil(&self) -> Option<(u32, &Coil)> { if let [s] = &self.steps[..] && let Does::Spring(g) = &s.does { Some((s.id, g)) } else { None } }
    pub fn of_bar(name: &str, material: &str, b: Bar) -> Self { let mut p = Part::new(name); p.material = material.into(); p.add(Does::Shaft(b)); p }
    pub fn of_coil(name: &str, material: &str, c: Coil) -> Self { let mut p = Part::new(name); p.material = material.into(); p.add(Does::Spring(c)); p }
    pub fn coil(&self, b: Body) -> Option<&Coil> { self.steps.iter().find(|s| s.id == b.step).and_then(|s| if let Does::Spring(g) = &s.does { Some(g) } else { None }) }
}
