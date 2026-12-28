//! What is chosen for a picture of a part: light, surfaces, ground, lens and size. Kept in the project, so that the same
//! picture can be made again after the part has changed.
use crate::names::{Body, Face};
use crate::{choice, record};
use std::collections::BTreeMap;
use std::sync::Arc;

choice! {
    /// Where the light comes from.
    #[derive(Copy, Eq)]
    pub enum Light { /** A large soft lamp above. */ Box = "box", Window = "window", /** Low and warm, from the side. */ Evening = "evening", /** Strips from behind and a wide lamp above, for a dark ground. */ Studio = "studio", /** One lamp, put by hand. */ Own = "own", /** A photo around the part. */ Photo = "photo" }
}
choice! {
    #[derive(Copy, Eq)]
    pub enum Ground { White = "white", Grey = "grey", Dark = "dark", /** Nothing but the shadow. */ None = "none" }
}
choice! {
    /// How a surface was finished.
    #[derive(Copy, Eq, Hash, PartialOrd, Ord)]
    pub enum Skin {
        Raw = "raw", Blasted = "blasted", Brushed = "brushed", Polished = "polished",
        Black = "black", Blue = "blue", Orange = "orange", Natural = "natural",
        Steel = "steel", Oxide = "oxide", Brass = "brass", Copper = "copper",
        Bronze = "bronze", Titanium = "titanium", Gold = "gold", Chrome = "chrome", Zinc = "zinc", Iron = "iron",
        Rubber = "rubber", Glass = "glass", Frosted = "frosted", Oak = "oak", Walnut = "walnut",
        Matte = "matte", Glossy = "glossy", Printed = "printed", Clear = "clear", /** Under clear lacquer. */ Paint = "paint", Powder = "powder",
    }
}
choice! {
    /// The colour of plastic and paint.
    #[derive(Copy, Eq, Hash, PartialOrd, Ord)]
    pub enum Tint { White = "white", Grey = "grey", Black = "black", Red = "red", Orange = "orange", Yellow = "yellow", Green = "green", Blue = "blue" }
}
choice! {
    #[derive(Copy, Eq)]
    pub enum Size { Screen = "screen", Square = "square", A4 = "a4", Own = "own" }
}

impl Skin {
    pub const ALL: [Skin; 29] = [Skin::Raw, Skin::Blasted, Skin::Brushed, Skin::Polished, Skin::Black, Skin::Blue, Skin::Orange, Skin::Natural, Skin::Steel, Skin::Oxide, Skin::Brass, Skin::Copper, Skin::Bronze, Skin::Titanium, Skin::Gold, Skin::Chrome, Skin::Zinc, Skin::Iron, Skin::Rubber, Skin::Glass, Skin::Frosted, Skin::Oak, Skin::Walnut, Skin::Matte, Skin::Glossy, Skin::Printed, Skin::Clear, Skin::Paint, Skin::Powder];
    /// The first so many of [`Skin::ALL`] have a colour of their own, all others take one.
    pub const OWN: usize = 23;
    /// In a sentence, and for a script.
    pub fn says(self) -> &'static str {
        match self {
            Skin::Raw => "raw aluminium", Skin::Blasted => "blasted aluminium", Skin::Brushed => "brushed aluminium", Skin::Polished => "polished aluminium",
            Skin::Black => "black anodised", Skin::Blue => "blue anodised", Skin::Orange => "orange anodised", Skin::Natural => "natural anodised",
            Skin::Steel => "steel", Skin::Oxide => "blackened steel", Skin::Brass => "brass", Skin::Copper => "copper",
            Skin::Bronze => "bronze", Skin::Titanium => "titanium", Skin::Gold => "gold", Skin::Chrome => "chrome", Skin::Zinc => "zinc-plated steel", Skin::Iron => "cast iron",
            Skin::Rubber => "rubber", Skin::Glass => "glass", Skin::Frosted => "frosted glass", Skin::Oak => "oak", Skin::Walnut => "walnut",
            Skin::Paint => "glossy paint", Skin::Powder => "powder coat",
            Skin::Matte => "matte plastic", Skin::Glossy => "glossy plastic", Skin::Printed => "printed plastic", Skin::Clear => "clear plastic",
        }
    }
    pub fn plastic(self) -> bool { matches!(self, Skin::Matte | Skin::Glossy | Skin::Printed | Skin::Clear) }
    /// It comes in colours.
    pub fn tinted(self) -> bool { self.plastic() || matches!(self, Skin::Paint | Skin::Powder) }
    /// Not in the files of the first versions.
    pub fn newer(self) -> bool { matches!(self, Skin::Bronze | Skin::Titanium | Skin::Gold | Skin::Chrome | Skin::Zinc | Skin::Iron | Skin::Rubber | Skin::Glass | Skin::Frosted | Skin::Oak | Skin::Walnut | Skin::Paint | Skin::Powder) }
    /// It comes out of a bath after milling, and a workshop can keep places out of it.
    pub fn bath(self) -> bool { matches!(self, Skin::Black | Skin::Blue | Skin::Orange | Skin::Natural | Skin::Oxide) }
}
impl Tint {
    pub const ALL: [Tint; 8] = [Tint::White, Tint::Grey, Tint::Black, Tint::Red, Tint::Orange, Tint::Yellow, Tint::Green, Tint::Blue];
    pub fn called(self) -> &'static str { match self { Tint::White => "white", Tint::Grey => "grey", Tint::Black => "black", Tint::Red => "red", Tint::Orange => "orange", Tint::Yellow => "yellow", Tint::Green => "green", Tint::Blue => "blue" } }
}

record! {
    /// A surface: how it is finished and, for plastic, its colour.
    #[derive(Copy, Eq, Hash, PartialOrd, Ord)]
    pub struct Coat { pub skin: Skin = Skin::Raw, pub tint: Tint = Tint::Orange }
}
impl From<Skin> for Coat { fn from(skin: Skin) -> Self { Self { skin, ..Self::default() } } }

record! {
    /// From where the picture is taken: turned and tilted in radians, half the height of what is seen, and what is in the middle.
    #[derive(Copy)]
    pub struct Spot { pub yaw: f64 = 0.0, pub pitch: f64 = 0.0, pub h: f64 = 100.0, pub t: [f64; 3] = [0.0; 3] }
}

record! {
    /// A photo that lights the part. It is in the project, so that it is there on every computer: small, for light needs no more.
    /// `light` is packed; `app_picture::photo` knows how.
    #[derive(Eq)]
    pub struct Photo { /** Of the file it came from. */ pub name: String = String::new(), pub light: String = String::new() }
}

record! {
    pub struct Pic {
        pub light: Light = Light::Box,
        /** Brightness in percent. */ pub power: f64 = 100.0,
        /** The lamp put by hand: turned around the part and up, in degrees, how wide against the part, and its warmth in kelvin. */
        pub turn: f64 = -140.0, pub up: f64 = 48.0, pub wide: f64 = 1.0, pub warm: f64 = 5600.0,
        /** Stays when another light is chosen. `turn` turns it, too. */ pub photo: Option<Arc<Photo>> = None,
        /** The surface of everything. Nothing: each body as its material says. */ pub coat: Option<Coat> = None,
        pub bodies: BTreeMap<Body, Coat> = BTreeMap::new(), pub faces: BTreeMap<Face, Coat> = BTreeMap::new(),
        /** Bores stay as they were milled when the part is anodised. */ pub bare: bool = true,
        pub ground: Ground = Ground::White,
        /** Focal length in mm, on film of the usual size. */ pub lens: f64 = 50.0,
        /** How much stays sharp in front and behind, in mm. 0: everything. */ pub deep: f64 = 0.0,
        pub sharp: Option<[f64; 3]> = None,
        pub size: Size = Size::Screen, pub upright: bool = false, pub w: u32 = 1600, pub h: u32 = 1200,
        /** Paths of light for each point. */ pub samples: u32 = 256,
        /** What is saved: a film of the part turning once in so many seconds. 0: a picture. */ pub film: u32 = 0,
        /** The scenes of the film. Without any, and without a style, the part turns once. */ pub reel: crate::reel::Reel = crate::reel::Reel::default(),
        pub clean: bool = true, /** Nothing behind the part, also not white. */ pub clear: bool = false,
        pub view: Option<Spot> = None, /** Views kept by hand. */ pub kept: Vec<Spot> = vec![],
    }
}

impl Pic {
    /// Whether a surface is in it that the first versions do not know.
    pub fn newer(&self) -> bool { self.coat.iter().chain(self.bodies.values()).chain(self.faces.values()).any(|c| c.skin.newer()) }
    /// Width and height in points.
    pub fn points(&self) -> (u32, u32) {
        let (w, h) = match self.size { Size::Screen => (1920, 1080), Size::Square => (1080, 1080), Size::A4 => (3508, 2480), Size::Own => return (self.w.clamp(16, 8192), self.h.clamp(16, 8192)) };
        if self.upright { (h, w) } else { (w, h) }
    }
    /// What is behind the part is left out of the file.
    pub fn see_through(&self) -> bool { self.clear || self.ground == Ground::None }
    /// The part and its shadow lie on white paper. In the evening white is a floor that catches the light.
    pub fn paper(&self) -> bool { self.ground == Ground::White && self.light != Light::Evening && !self.clear }
}
