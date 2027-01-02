//! Gears: wheels, rings and worms with real teeth, and what carries them. In a part each one is a step; in an assembly several of them are a
//! set that was asked for by torque, speed and ratio, see `Set`. What its numbers mean is in `app-cog`.
use ecad_say::word;
use crate::record;
use crate::choice;
use crate::names::Body;
use crate::part::Part;
use crate::steps::{Does, Num, On};
use app_cog::tooth::{Rack, Wheel};
use app_cog::worm::Worm;

choice! {
    pub enum Form { Wheel = "wheel", /** Teeth inside. */ Ring = "ring", Worm = "worm", /** What a worm drives. */ Hollow = "hollow", /** A plate with a pin for each axle. */ Plate = "plate" }
}
impl Form {
    pub fn name(&self) -> &'static str { match self { Form::Wheel => word!("Gear"), Form::Ring => word!("Ring gear"), Form::Worm => word!("Worm"), Form::Hollow => word!("Worm wheel"), Form::Plate => word!("Plate with pins") } }
    pub fn toothed(&self) -> bool { *self != Form::Plate }
}
record! {
    /// A pin on a plate: where it begins, how thick and how long it is. Along z, or along x with a block under it.
    pub struct Peg { pub at: [f64; 3] = [0.0; 3], pub d: f64 = 5.0, pub l: f64 = 10.0, pub along: bool = false }
}
record! {
    pub struct Gear {
        pub on: On = On::Top,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub flip: bool = false,
        pub form: Form = Form::Wheel,
        /// The module, across the teeth; along the worm for a worm and its wheel.
        pub m: Num = Num::from(2.0),
        /// Teeth, or the threads of a worm.
        pub z: Num = Num::from(20.0),
        /// How wide it is; how long a worm is; how thick a plate is.
        pub wide: Num = Num::from(10.0),
        /// The hole in its middle. 0: none.
        pub bore: Num = Num::from(5.0),
        /// How far its teeth lean, in degrees. Above zero like a right-hand thread.
        pub lean: Num = Num::from(0.0),
        /// Profile shift, in modules. Above zero a tooth gets thicker, in a ring too.
        pub shift: Num = Num::from(0.0),
        /// How much thinner each tooth is than half a pitch, in mm: that is the play.
        pub thin: f64 = 0.05,
        /// How much lower its tips are, in mm.
        pub short: f64 = 0.0,
        pub alpha: f64 = 20.0,
        /// How thick a ring is outside of its teeth; how far the plate reaches past its pins.
        pub rim: Num = Num::from(6.0),
        /// A worm is this many modules thick, and its wheel goes by that.
        pub q: Num = Num::from(10.0),
        /// The teeth of the worm's wheel, or the threads of the wheel's worm.
        pub with: u32 = 40,
        pub pegs: Vec<Peg> = vec![],
    }
}
/// A gear with its numbers worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes { pub m: f64, pub z: f64, pub wide: f64, pub bore: f64, pub lean: f64, pub shift: f64, pub rim: f64, pub q: f64 }
impl Gear {
    pub fn sizes<E>(&self, num: &mut dyn FnMut(&Num) -> Result<f64, E>) -> Result<Sizes, E> { Ok(Sizes { m: num(&self.m)?, z: num(&self.z)?.round(), wide: num(&self.wide)?, bore: num(&self.bore)?, lean: num(&self.lean)?, shift: num(&self.shift)?, rim: num(&self.rim)?, q: num(&self.q)? }) }
    /// A wheel or a ring, as `app-cog` counts it.
    pub fn wheel(&self, s: &Sizes) -> Wheel {
        let ring = self.form == Form::Ring;
        // the norm turns the sign of a ring's shift round
        let mut w = Wheel::new(if ring { -s.z } else { s.z }, s.m, self.alpha, s.lean, if ring { -s.shift } else { s.shift }, s.wide);
        (w.thin, w.short) = (self.thin, self.short);
        w.rack = Rack::A;
        w
    }
    pub fn worm(&self, s: &Sizes) -> Worm {
        let hollow = self.form == Form::Hollow;
        let (z1, z2) = if hollow { (f64::from(self.with), s.z) } else { (s.z, f64::from(self.with)) };
        let w = Worm::new(s.m, z1, z2, s.q);
        Worm { alpha: self.alpha.to_radians(), width: if hollow { s.wide } else { w.width }, long: if hollow { w.long } else { s.wide }, x: if hollow { s.shift } else { 0.0 }, thin: if hollow { [0.0, self.thin] } else { [self.thin, 0.0] }, ..w }
    }
    /// What it is called in a list.
    pub fn says(&self, s: &Sizes) -> String {
        let n = crate::sums::number;
        use ecad_say::plain;
        // a name that is kept in the file, so it stays English
        match self.form { Form::Plate => plain!("Plate with pins"), Form::Worm if s.z == 1.0 => plain!("Worm, module {}, 1 thread", n(s.m)), Form::Worm => plain!("Worm, module {}, {} threads", n(s.m), n(s.z)), _ => plain!("{}, {} teeth, module {}", self.form.name(), n(s.z), n(s.m)) }
    }
}
impl Part {
    /// The gear that this part is, if it is nothing else.
    pub fn is_gear(&self) -> Option<(u32, &Gear)> { if let [s] = &self.steps[..] && let Does::Gear(g) = &s.does { Some((s.id, g)) } else { None } }
    pub fn of_gear(name: &str, material: &str, g: Gear) -> Self { let mut p = Part::new(name); p.material = material.into(); p.add(Does::Gear(g)); p }
    /// The gear a body came from.
    pub fn gear(&self, b: Body) -> Option<&Gear> { self.steps.iter().find(|s| s.id == b.step).and_then(|s| if let Does::Gear(g) = &s.does { Some(g) } else { None }) }
}
/// The material of a part for one of the materials that `app-cog` knows the teeth of.
pub fn material_for(key: &str) -> String {
    use crate::materials::{Amount, material};
    let own = |like: &str| {
        let Some(s) = app_cog::worm::find(key) else { return like.to_string() };
        let m = material(like).called(s.name).and_then(|m| m.with(Amount::Yields, s.yields)).and_then(|m| m.with(Amount::Density, s.dense));
        m.map_or_else(|| like.to_string(), |m| m.id.to_string())
    };
    match key { "C45" => "c45", "S235" => "s235", "42CrMo4" | "42CrMo4-nitrided" | "42CrMo4-hard" => "42crmo4", "GJL-250" => "iron", "POM" => "pom", "PA66" => "pa6", "PEEK" => "peek", "PLA" => "pla", "PETG" => "petg", "ABS" => "abs", "PA12" => "pa12", "Resin" => "resin", "PA6-CF" => return own("pa12"), "CuSn12" | "CuSn12Ni" => return own("bronze"), "GJS-600" => return own("gjs400"), _ => return own("steel") }.into()
}
