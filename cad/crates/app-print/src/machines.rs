//! Printers and filaments, with the numbers their makers and the usual slicers print with. All with a nozzle of 0.4 mm.
use crate::motion::Corner;
use crate::settings::{Settings, Speed};
use ecad_say::word;

/// What a printer understands, and how it wants to be started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaks {
    /// Marlin with a probe.
    Marlin,
    /// The boards of Prusa with a model check and a mesh of the plate. `whole` = the mesh is taken in one command.
    Prusa { model: &'static str, whole: bool },
    /// Klipper, which has its own start and end as macros. `warm` = the start takes the temperatures.
    Klipper { warm: bool },
    /// Takes its jobs from its own program only.
    Bambu,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Printer {
    /// How it is called in a file. Never changes.
    pub id: &'static str, pub name: &'static str, pub short: &'static str,
    pub plate: [f64; 3], /** A corner at the front left where nothing may lie. */ pub keep: [f64; 2],
    pub accel: f64, pub speed: Speed, pub corner: Corner,
    /// How much too small an upright hole comes out on it, across.
    pub hole: f64,
    pub pull: f64, pub pull_speed: f64,
    /// The hottest nozzle and plate, °C.
    pub hot: [f64; 2], /** Has a closed chamber. */ pub closed: bool,
    pub speaks: Speaks,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filament {
    pub id: &'static str, pub name: &'static str, pub say: &'static str,
    /// g/cm³, and mm³/s the nozzle melts well.
    pub rho: f64, pub flow: f64, pub nozzle: f64, pub bed: f64,
    /// How well one layer holds on the next, against the strength along the strands.
    pub z: f64,
    /// The fan in percent: usually, and for bridges and layers that have to cool.
    pub fan: [f64; 2], /** Seconds a layer takes at least. */ pub least: f64,
    /// Prints badly in a draught.
    pub warm: bool, /** Cuts a soft nozzle. */ pub hard: bool,
    /// Pressure in the nozzle, as M572 of Prusa counts it.
    pub press: f64,
    /// ₹, €, $ and £ for a kilogram.
    pub price: [f64; 4],
    pub ink: [f32; 3],
}

const QUICK: Speed = Speed { outer: 160.0, inner: 240.0, infill: 250.0, solid: 220.0, support: 150.0, brim: 50.0, bridge: 40.0, travel: 500.0, first: 50.0 };
const EVEN: Speed = Speed { outer: 110.0, inner: 160.0, infill: 190.0, solid: 160.0, support: 130.0, brim: 45.0, bridge: 35.0, travel: 300.0, first: 40.0 };
const SLOW: Speed = Speed { outer: 80.0, inner: 130.0, infill: 150.0, solid: 120.0, support: 110.0, brim: 40.0, bridge: 30.0, travel: 220.0, first: 30.0 };
const DIRECT: Printer = Printer { id: "", name: "", short: "", plate: [0.0; 3], keep: [0.0; 2], accel: 8000.0, speed: QUICK, corner: Corner::Jump(9.0), hole: 0.2, pull: 0.8, pull_speed: 35.0, hot: [300.0, 100.0], closed: false, speaks: Speaks::Bambu };
pub const PRINTERS: [Printer; 8] = [
    Printer { id: "a1mini", name: "Bambu Lab A1 mini", short: "A1 mini", plate: [180.0, 180.0, 180.0], accel: 7000.0, hot: [300.0, 80.0], ..DIRECT },
    Printer { id: "p1s", name: "Bambu Lab P1S", short: "P1S", plate: [256.0, 256.0, 256.0], keep: [18.0, 28.0], closed: true, ..DIRECT },
    Printer { id: "mini", name: "Prusa MINI+", short: "MINI+", plate: [180.0, 180.0, 180.0], accel: 2500.0, speed: EVEN, corner: Corner::Jump(8.0), hole: 0.15, pull: 3.2, pull_speed: 70.0, hot: [280.0, 100.0], speaks: Speaks::Prusa { model: "MINI", whole: true }, ..DIRECT },
    Printer { id: "mk4s", name: "Prusa MK4S", short: "MK4S", plate: [250.0, 210.0, 220.0], accel: 4000.0, speed: EVEN, corner: Corner::Jump(8.0), hole: 0.15, pull: 0.7, hot: [290.0, 120.0], speaks: Speaks::Prusa { model: "MK4S", whole: false }, ..DIRECT },
    Printer { id: "core", name: "Prusa CORE One", short: "CORE One", plate: [250.0, 220.0, 270.0], accel: 6000.0, corner: Corner::Jump(8.0), hole: 0.15, pull: 0.7, hot: [290.0, 120.0], closed: true, speaks: Speaks::Prusa { model: "COREONE", whole: false }, ..DIRECT },
    Printer { id: "v3se", name: "Creality Ender-3 V3 SE", short: "Ender-3", plate: [220.0, 220.0, 250.0], accel: 2500.0, speed: SLOW, corner: Corner::Jump(8.0), hole: 0.3, pull: 1.2, pull_speed: 40.0, hot: [260.0, 100.0], speaks: Speaks::Marlin, ..DIRECT },
    Printer { id: "k1max", name: "Creality K1 Max", short: "K1 Max", plate: [300.0, 300.0, 300.0], corner: Corner::Square(9.0), hole: 0.25, pull: 0.8, pull_speed: 40.0, hot: [300.0, 120.0], closed: true, speaks: Speaks::Klipper { warm: true }, ..DIRECT },
    Printer { id: "sv08", name: "Sovol SV08", short: "SV08", plate: [350.0, 350.0, 345.0], corner: Corner::Square(9.0), hole: 0.25, pull: 0.5, pull_speed: 30.0, hot: [300.0, 100.0], speaks: Speaks::Klipper { warm: false }, ..DIRECT },
];
pub const FILAMENTS: [Filament; 5] = [
    Filament { id: "pla", name: "PLA", say: word!("Stiff and easy, soft above 55 °C"), rho: 1.24, flow: 20.0, nozzle: 215.0, bed: 60.0, z: 0.6, fan: [100.0, 100.0], least: 6.0, warm: false, hard: false, press: 0.038, price: [900.0, 20.0, 20.0, 17.0], ink: [0.788, 0.800, 0.816] },
    Filament { id: "petg", name: "PETG", say: word!("Tough, for most mechanical parts"), rho: 1.27, flow: 14.0, nozzle: 245.0, bed: 75.0, z: 0.7, fan: [30.0, 60.0], least: 8.0, warm: false, hard: false, press: 0.055, price: [950.0, 22.0, 22.0, 19.0], ink: [0.910, 0.902, 0.878] },
    Filament { id: "asa", name: "ASA", say: word!("Heat and sun, needs a closed printer"), rho: 1.07, flow: 16.0, nozzle: 255.0, bed: 100.0, z: 0.55, fan: [10.0, 40.0], least: 8.0, warm: true, hard: false, press: 0.02, price: [1500.0, 27.0, 27.0, 24.0], ink: [0.247, 0.263, 0.282] },
    Filament { id: "tpu", name: "TPU 95A", say: word!("Bends like rubber"), rho: 1.21, flow: 4.0, nozzle: 228.0, bed: 40.0, z: 0.8, fan: [60.0, 100.0], least: 10.0, warm: false, hard: false, press: 0.0, price: [1900.0, 32.0, 32.0, 28.0], ink: [0.435, 0.463, 0.490] },
    Filament { id: "cf", name: word!("Nylon with carbon"), say: word!("Stiffest, needs a hard nozzle and dry filament"), rho: 1.17, flow: 8.0, nozzle: 280.0, bed: 90.0, z: 0.45, fan: [0.0, 30.0], least: 8.0, warm: true, hard: true, press: 0.0, price: [3900.0, 60.0, 60.0, 52.0], ink: [0.145, 0.153, 0.165] },
];

/// The printer with this name in a file, or the usual one.
pub fn printer(id: &str) -> &'static Printer { PRINTERS.iter().find(|p| p.id == id).unwrap_or(&PRINTERS[1]) }
pub fn filament(id: &str) -> &'static Filament { FILAMENTS.iter().find(|f| f.id == id).unwrap_or(&FILAMENTS[1]) }

impl Settings {
    /// The same on this printer with this filament.
    pub fn on(mut self, p: &Printer, f: &Filament) -> Self {
        (self.accel, self.corner, self.speed, self.pull, self.pull_speed, self.plate, self.keep) = (p.accel, p.corner, p.speed, p.pull, p.pull_speed, p.plate, p.keep);
        (self.flow, self.least, self.rho) = (f.flow, f.least, f.rho);
        self
    }
}
/// Whether this printer can print this filament at all, and what stands in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hurdle { /** °C it needs and °C the nozzle reaches. */ Nozzle(f64, f64), /** The same for the plate. */ Bed(f64, f64), /** It needs a closed chamber. */ Draught }
pub fn hurdle(p: &Printer, f: &Filament) -> Option<Hurdle> {
    if f.nozzle > p.hot[0] { Some(Hurdle::Nozzle(f.nozzle, p.hot[0])) } else if f.bed > p.hot[1] { Some(Hurdle::Bed(f.bed, p.hot[1])) } else if f.warm && !p.closed { Some(Hurdle::Draught) } else { None }
}
