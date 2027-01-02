//! What a part or an assembly has to stand: what holds it, what pushes, pulls and warms it. Kept in the project, so that the same question is
//! asked again after the part has changed. Knows no answers.
use ecad_say::{plain, word};
use crate::names::{Body, Face};
use crate::{choice, record};

choice! {
    /// What is asked.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Asks { /** Does it hold, and how far does it bend? */ #[default] Strength = "strength", /** How does it swing by itself? */ Swing = "swing", /** How warm does it get? */ Heat = "heat", /** What do air or water do around it and through it? */ Flow = "flow" }
}
choice! {
    #[derive(Copy, Eq, Hash)]
    pub enum Grip { /** Cannot move at all. */ Fixed = "fixed", /** Slides along the face but not into it. */ Slides = "slides", /** Turns around the axis of the bore and nothing else. */ Turns = "turns" }
}
choice! {
    #[derive(Copy, Eq, Hash)]
    pub enum Push { /** N */ Force = "force", /** N/mm² */ Pressure = "pressure", /** N m */ Twist = "twist" }
}
choice! {
    /// Where a force goes, or what a twist turns around.
    #[derive(Copy)]
    pub enum Way { /** Straight into the face. */ Into = "into", /** Straight out of it. */ Out = "out", /** Turned around and tilted up, in degrees. 0, 0 is to the right. */ To([f64; 2]) = "to" }
}
choice! {
    #[derive(Copy, Eq, Hash)]
    pub enum Warmth { /** W that go in there. */ Heats = "heats", /** °C, kept there. */ Kept = "kept", /** No air gets there: something lies on it. */ Covered = "covered" }
}
choice! {
    /// How small the cubes are.
    #[derive(Copy, Eq, Hash)]
    pub enum Finely { Quick = "quick", Good = "good", Best = "best" }
}

choice! {
    /// Where something flows.
    #[derive(Copy, Eq, Hash, Default)]
    pub enum Place { /** Around it: it stands in the wind, or moves. */ #[default] Around = "around", /** Through it, from one opening to another. */ Through = "through", /** Inside of a case and out of its slits, by a fan or because warm air rises. */ Case = "case" }
}
choice! {
    #[derive(Copy, Eq, Hash)]
    pub enum Fluid { Air = "air", Water = "water" }
}
choice! {
    /// What is at an opening.
    #[derive(Copy, Eq, Hash)]
    pub enum Does { /** It comes in here. */ In = "in", /** It gets out here. */ Out = "out", /** A fan sits here. */ Fan = "fan" }
}
choice! {
    /// How often a load comes.
    #[derive(Copy, Eq, Hash)]
    pub enum Comes { /** It comes once and stays, or so seldom that nothing gets tired. */ Once = "once", /** On and off again. */ Pulses = "pulses", /** To one side and then just as hard to the other. */ Swings = "swings" }
}
choice! {
    /// What the surface is like where a crack would begin.
    #[derive(Copy, Eq, Hash)]
    pub enum Skin { /** Ground or polished. */ Smooth = "smooth", /** Milled, turned, drilled, or drawn cold. */ Machined = "machined", /** As it comes from the mill, or cut by a laser. */ Rolled = "rolled", /** Cast or forged and left so. */ Raw = "raw" }
}
choice! {
    /// What two bodies do where they lie on each other.
    #[derive(Copy)]
    pub enum How { /** As one piece: welded, glued, or not looked at closer. */ Glued = "glued", /** They press on each other, rub and can lift. */ Rubs = "rubs", /** The same with no friction at all. */ Slides = "slides", /** Pressed into each other: so many mm the inner one is too large. */ Fit(f64) = "fit", /** They do not touch. */ Apart = "apart" }
}
choice! {
    /// How strong a screw is.
    #[derive(Copy, Eq, Hash)]
    pub enum Class { C88 = "8.8", C109 = "10.9", C129 = "12.9", A70 = "a2-70" }
}
/// A body: its component, 0 in a part, and its name in its part.
pub type Who = (u32, Body);
record! { pub struct Touch { pub a: Who = (0, Body { step: 0, piece: 0 }), pub b: Who = (0, Body { step: 0, piece: 0 }), pub how: How = How::Glued } }

record! { pub struct Hold { pub id: u32 = 0, pub faces: Vec<Face> = vec![], pub grip: Grip = Grip::Fixed } }
record! {
    pub struct Load {
        pub id: u32 = 0, pub faces: Vec<Face> = vec![], pub push: Push = Push::Force, pub size: f64 = 100.0, pub way: Way = Way::Into,
        /** In a round hole it pulls all around instead of leaning on one side like a pin. */ pub even: bool = false,
    }
}
record! { pub struct Case { pub id: u32 = 0, pub name: String = String::new(), pub loads: Vec<Load> = vec![], /** Its own weight pulls down, too. */ pub weight: bool = false, /** How often. */ pub comes: Comes = Comes::Once, pub often: f64 = 1e6 } }
record! { pub struct Warm { pub id: u32 = 0, pub faces: Vec<Face> = vec![], pub kind: Warmth = Warmth::Heats, pub size: f64 = 5.0 } }

record! {
    pub struct Mouth {
        pub id: u32 = 0, /** Faces of the opening, or the face it is cut into. */ pub faces: Vec<Face> = vec![], pub does: Does = Does::In,
        /** How much: m³/h of air, l/min of water. A fan moves that much with nothing in its way. */ pub size: f64 = 10.0,
        /** The most a fan can push, Pa. 0: it always moves as much. */ pub push: f64 = 30.0,
        /** The fan blows into it instead of out of it. */ pub inward: bool = false,
    }
}
record! { /** A part of the board in the case that gets warm: the step of the case, its number on the board, W. */ pub struct Chip { pub id: u32 = 0, pub step: u32 = 0, pub no: u32 = 0, pub size: f64 = 1.0 } }
record! {
    /// Air or water around it, through it or in it.
    pub struct Flow {
        pub place: Place = Place::Around, pub fluid: Fluid = Fluid::Air,
        /** m/s, and where it goes to: turned around and tilted up, in degrees. */ pub speed: f64 = 10.0, pub way: [f64; 2] = [0.0; 2],
        pub mouths: Vec<Mouth> = vec![], pub chips: Vec<Chip> = vec![],
    }
}

record! {
    pub struct Trial {
        pub asks: Asks = Asks::Strength,
        pub holds: Vec<Hold> = vec![], pub cases: Vec<Case> = vec![], /** The case that shows. */ pub now: u32 = 0,
        pub warms: Vec<Warm> = vec![],
        /** °C of the air, and how fast it goes in m/s. 0: nobody moves it. */ pub air: f64 = 25.0, pub wind: f64 = 0.0,
        /** Painted or anodised surfaces radiate much more heat than blank metal. */ pub dull: bool = false,
        /** The warmth bends the part, too. */ pub both: bool = false,
        /** How many times stronger than needed it should be. */ pub want: f64 = 2.0,
        pub finely: Finely = Finely::Good,
        pub flow: Flow = Flow::default(),
        /** Pairs of bodies about which somebody has said what they do. All others go by themselves. */ pub touches: Vec<Touch> = vec![],
        /** How much friction holds, as a share of what presses. */ pub grip: f64 = 0.15,
        /** How tight the screws are, percent of what a workshop gives them, and how strong. None: by what they are made of. */ pub tight: f64 = 100.0, pub class: Option<Class> = None,
        pub skin: Skin = Skin::Machined,
        /** What shakes it, turns or strokes in a second. 0: nothing. */ pub shakes: f64 = 0.0, /** It swings with its load on it. */ pub loaded: bool = false,
        /** The last number that was given out. */ pub last: u32 = 0,
    }
}

impl Trial {
    /// Whether an older program would not understand it.
    pub(crate) fn newest(&self) -> bool {
        let d = Trial::default();
        self.asks == Asks::Swing || self.cases.iter().any(|c| c.comes != Comes::Once || c.often != 1e6) || (&self.touches, self.grip, self.tight, self.class, self.skin, self.shakes, self.loaded) != (&d.touches, d.grip, d.tight, d.class, d.skin, d.shakes, d.loaded)
    }
    /// Loads count: for strength, and where it swings with its load on it.
    pub fn pushed(&self) -> bool { self.asks == Asks::Strength || self.asks == Asks::Swing && self.loaded }
    /// What somebody has said about two bodies.
    pub fn touch(&self, a: Who, b: Who) -> Option<How> { self.touches.iter().find(|t| (t.a, t.b) == (a, b) || (t.a, t.b) == (b, a)).map(|t| t.how) }
    pub fn set_touch(&mut self, a: Who, b: Who, how: Option<How>) {
        self.touches.retain(|t| (t.a, t.b) != (a, b) && (t.a, t.b) != (b, a));
        if let Some(how) = how { self.touches.push(Touch { a, b, how }); }
    }
    pub fn id(&mut self) -> u32 { self.last += 1; self.last }
    pub fn case(&self) -> Option<&Case> { self.cases.iter().find(|c| c.id == self.now).or(self.cases.first()) }
    /// The case that shows. The first one is made when it is needed.
    pub fn case_mut(&mut self) -> &mut Case {
        if self.cases.is_empty() { let id = self.id(); self.cases.push(Case { id, name: word!("Load case 1").into(), ..Case::default() }); }
        let i = self.cases.iter().position(|c| c.id == self.now).unwrap_or(0);
        self.now = self.cases[i].id;
        &mut self.cases[i]
    }
    pub fn push(&self, id: u32) -> Option<&Load> { self.cases.iter().flat_map(|c| &c.loads).find(|l| l.id == id) }
    pub fn push_mut(&mut self, id: u32) -> Option<&mut Load> { self.cases.iter_mut().flat_map(|c| &mut c.loads).find(|l| l.id == id) }
    pub fn hold(&self, id: u32) -> Option<&Hold> { self.holds.iter().find(|h| h.id == id) }
    pub fn hold_mut(&mut self, id: u32) -> Option<&mut Hold> { self.holds.iter_mut().find(|h| h.id == id) }
    pub fn warm(&self, id: u32) -> Option<&Warm> { self.warms.iter().find(|h| h.id == id) }
    pub fn warm_mut(&mut self, id: u32) -> Option<&mut Warm> { self.warms.iter_mut().find(|h| h.id == id) }
    pub fn mouth(&self, id: u32) -> Option<&Mouth> { self.flow.mouths.iter().find(|h| h.id == id) }
    pub fn mouth_mut(&mut self, id: u32) -> Option<&mut Mouth> { self.flow.mouths.iter_mut().find(|h| h.id == id) }
    pub fn chip(&self, id: u32) -> Option<&Chip> { self.flow.chips.iter().find(|h| h.id == id) }
    pub fn chip_mut(&mut self, id: u32) -> Option<&mut Chip> { self.flow.chips.iter_mut().find(|h| h.id == id) }
    /// The faces of whatever has this number.
    pub fn faces_of(&self, id: u32) -> Option<&Vec<Face>> { self.hold(id).map(|h| &h.faces).or_else(|| self.push(id).map(|l| &l.faces)).or_else(|| self.warm(id).map(|w| &w.faces)).or_else(|| self.mouth(id).map(|w| &w.faces)) }
    pub fn faces_mut(&mut self, id: u32) -> Option<&mut Vec<Face>> {
        if self.hold(id).is_some() { return self.hold_mut(id).map(|h| &mut h.faces); }
        if self.push(id).is_some() { return self.push_mut(id).map(|h| &mut h.faces); }
        if self.mouth(id).is_some() { return self.mouth_mut(id).map(|h| &mut h.faces); }
        self.warm_mut(id).map(|h| &mut h.faces)
    }
    pub fn remove(&mut self, id: u32) {
        self.holds.retain(|h| h.id != id);
        self.warms.retain(|h| h.id != id);
        self.flow.mouths.retain(|h| h.id != id);
        self.flow.chips.retain(|h| h.id != id);
        for c in &mut self.cases { c.loads.retain(|l| l.id != id); }
    }
    /// Another case beside the others, with this name if it is free. The new one shows.
    pub fn add_case(&mut self, like: Option<u32>) -> u32 {
        let mut c = like.and_then(|id| self.cases.iter().find(|c| c.id == id).cloned()).unwrap_or_default();
        c.id = self.id();
        for i in 0..c.loads.len() { c.loads[i].id = self.id(); }
        c.name = if like.is_some() { plain!("{}, copy", c.name) } else { (self.cases.len() + 1..).map(|n| plain!("Load case {n}")).find(|n| self.cases.iter().all(|c| c.name != *n)).unwrap_or_default() };
        self.now = c.id;
        self.cases.push(c);
        self.now
    }
}
impl Way {
    /// Where it goes, if the face looks to `out`.
    pub fn dir(self, out: [f64; 3]) -> [f64; 3] {
        match self {
            Way::Into => out.map(|v| -v),
            Way::Out => out,
            Way::To([turn, tilt]) => { let (a, b) = (turn.to_radians(), tilt.to_radians()); [a.cos() * b.cos(), a.sin() * b.cos(), b.sin()].map(|v| if v.abs() < 1e-12 { 0.0 } else { v }) }
        }
    }
    /// The angles of a direction.
    pub fn of(d: [f64; 3]) -> Way {
        let r = |v: f64| (v * 100.0).round() / 100.0;
        let tilt = d[2].atan2(d[0].hypot(d[1])).to_degrees();
        Way::To([if d[0].hypot(d[1]) < 1e-9 { 0.0 } else { r(d[1].atan2(d[0]).to_degrees()) }, r(tilt)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Save;

    #[test]
    fn a_question_is_kept_and_read_again() {
        let mut t = Trial::default();
        let f = Face { step: 3, side: crate::names::Side::Bore, copy: 1, comp: 0, near: [1.0, 2.0, 3.0] };
        let id = t.id();
        t.holds.push(Hold { id, faces: vec![f], grip: Grip::Turns });
        let id = t.id();
        t.case_mut().loads.push(Load { id, faces: vec![f], push: Push::Twist, size: 12.0, way: Way::To([30.0, -90.0]), even: true });
        let id = t.id();
        t.flow = Flow { place: Place::Case, fluid: Fluid::Water, mouths: vec![Mouth { id, faces: vec![f], does: Does::Fan, inward: true, ..Mouth::default() }], chips: vec![Chip { step: 1, no: 4, size: 2.5, ..Chip::default() }], ..Flow::default() };
        assert_eq!(t.faces_of(id).unwrap().len(), 1);
        let copy = t.add_case(Some(t.now));
        assert_eq!((t.cases.len(), t.now, t.cases[1].name.as_str()), (2, copy, "Load case 1, copy"));
        assert_ne!(t.cases[0].loads[0].id, t.cases[1].loads[0].id);
        assert_eq!(Trial::load(&t.save()).unwrap(), t);
        let who = |c| (c, Body { step: 1, piece: 0 });
        assert!(!t.newest());
        t.set_touch(who(1), who(2), Some(How::Rubs));
        t.set_touch(who(2), who(1), Some(How::Fit(0.02)));
        t.case_mut().comes = Comes::Swings;
        t.class = Some(Class::A70);
        t.holds[0].faces[0].comp = 7;
        assert!(t.newest() && t.touches.len() == 1 && t.touch(who(1), who(2)) == Some(How::Fit(0.02)));
        let back = Trial::load(&t.save()).unwrap();
        assert_eq!(back, t);
        assert_eq!(back.holds[0].faces[0].comp, 7);
        t.remove(1);
        assert!(t.holds.is_empty());
        t.remove(id);
        assert!(t.flow.mouths.is_empty());
    }
    #[test]
    fn directions_come_back() {
        for d in [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.6, -0.8, 0.0]] { let q = Way::of(d).dir([0.0; 3]); for c in 0..3 { assert!((q[c] - d[c]).abs() < 1e-3, "{d:?} {q:?}"); } }
        assert_eq!(Way::Into.dir([0.0, 0.0, 1.0])[2], -1.0);
    }
}
