//! What is chosen for a picture of a part: light, surfaces, ground, lens and size. Kept in the project, so that the same
//! picture can be made again after the part has changed.
use ecad_say::{code, say, word};
use crate::names::{Body, Face};
use crate::tree::{Node, Read, Save, bad};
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
    pub enum Ground { White = "white", Grey = "grey", Dark = "dark", /** The one in `Pic::paint`. */ Color = "color", /** Nothing but the shadow. */ None = "none" }
}
choice! {
    /// How a surface was finished.
    #[derive(Copy, Eq, Hash, PartialOrd, Ord)]
    pub enum Skin {
        Raw = "raw", Blasted = "blasted", Brushed = "brushed", Polished = "polished",
        Black = "black", Blue = "blue", Orange = "orange", Natural = "natural",
        Steel = "steel", Oxide = "oxide", Brass = "brass", Copper = "copper",
        Bronze = "bronze", Titanium = "titanium", Gold = "gold", Chrome = "chrome", Zinc = "zinc", Iron = "iron",
        Rubber = "rubber", Glass = "glass", Frosted = "frosted", Oak = "oak", Walnut = "walnut", /** Woven, under clear lacquer. */ Carbon = "carbon", Leather = "leather", Fabric = "fabric",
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
    pub const ALL: [Skin; 32] = [Skin::Raw, Skin::Blasted, Skin::Brushed, Skin::Polished, Skin::Black, Skin::Blue, Skin::Orange, Skin::Natural, Skin::Steel, Skin::Oxide, Skin::Brass, Skin::Copper, Skin::Bronze, Skin::Titanium, Skin::Gold, Skin::Chrome, Skin::Zinc, Skin::Iron, Skin::Rubber, Skin::Glass, Skin::Frosted, Skin::Oak, Skin::Walnut, Skin::Carbon, Skin::Matte, Skin::Glossy, Skin::Printed, Skin::Clear, Skin::Paint, Skin::Powder, Skin::Leather, Skin::Fabric];
    /// The first so many of [`Skin::ALL`] have a colour of their own, all others take one.
    pub const OWN: usize = 24;
    /// In a sentence, and for a script.
    pub fn says(self) -> &'static str {
        match self {
            Skin::Raw => word!("raw aluminium"), Skin::Blasted => word!("blasted aluminium"), Skin::Brushed => word!("brushed aluminium"), Skin::Polished => word!("polished aluminium"),
            Skin::Black => word!("black anodised"), Skin::Blue => word!("blue anodised"), Skin::Orange => word!("orange anodised"), Skin::Natural => word!("natural anodised"),
            Skin::Steel => word!("steel"), Skin::Oxide => word!("blackened steel"), Skin::Brass => word!("brass"), Skin::Copper => word!("copper"),
            Skin::Bronze => word!("bronze"), Skin::Titanium => word!("titanium"), Skin::Gold => word!("gold"), Skin::Chrome => word!("chrome"), Skin::Zinc => word!("zinc-plated steel"), Skin::Iron => word!("cast iron"),
            Skin::Rubber => word!("rubber"), Skin::Glass => word!("glass"), Skin::Frosted => word!("frosted glass"), Skin::Oak => word!("oak"), Skin::Walnut => word!("walnut"),
            Skin::Carbon => word!("carbon fibre"), Skin::Leather => word!("leather"), Skin::Fabric => word!("fabric"),
            Skin::Paint => word!("glossy paint"), Skin::Powder => word!("powder coat"),
            Skin::Matte => word!("matte plastic"), Skin::Glossy => word!("glossy plastic"), Skin::Printed => word!("printed plastic"), Skin::Clear => word!("clear plastic"),
        }
    }
    pub fn plastic(self) -> bool { matches!(self, Skin::Matte | Skin::Glossy | Skin::Printed | Skin::Clear) }
    /// It comes in colours.
    pub fn tinted(self) -> bool { self.plastic() || matches!(self, Skin::Paint | Skin::Powder | Skin::Leather | Skin::Fabric) }
    /// Not in the files of the first versions.
    pub fn newer(self) -> bool { matches!(self, Skin::Bronze | Skin::Titanium | Skin::Gold | Skin::Chrome | Skin::Zinc | Skin::Iron | Skin::Rubber | Skin::Glass | Skin::Frosted | Skin::Oak | Skin::Walnut | Skin::Paint | Skin::Powder | Skin::Carbon | Skin::Leather | Skin::Fabric) }
    /// It comes out of a bath after milling, and a workshop can keep places out of it.
    pub fn bath(self) -> bool { matches!(self, Skin::Black | Skin::Blue | Skin::Orange | Skin::Natural | Skin::Oxide) }
}
impl Tint {
    pub const ALL: [Tint; 8] = [Tint::White, Tint::Grey, Tint::Black, Tint::Red, Tint::Orange, Tint::Yellow, Tint::Green, Tint::Blue];
    pub fn called(self) -> &'static str { match self { Tint::White => word!("white"), Tint::Grey => word!("grey"), Tint::Black => word!("black"), Tint::Red => word!("red"), Tint::Orange => word!("orange"), Tint::Yellow => word!("yellow"), Tint::Green => word!("green"), Tint::Blue => word!("blue") } }
}

record! {
    /// A surface: how it is finished and, for plastic, its colour.
    #[derive(Copy, Eq, Hash, PartialOrd, Ord)]
    pub struct Coat { pub skin: Skin = Skin::Raw, pub tint: Tint = Tint::Orange }
}
impl From<Skin> for Coat { fn from(skin: Skin) -> Self { Self { skin, ..Self::default() } } }
impl Coat {
    /// This surface in the one of its colours that comes closest.
    pub fn close(skin: Skin, c: [u8; 3]) -> Self {
        let far = |t: &Tint| Coat { skin, tint: *t }.seen().0.iter().zip(&c).map(|(a, b)| u32::from(a.abs_diff(*b)).pow(2)).sum::<u32>();
        Coat { skin, tint: Tint::ALL.into_iter().min_by_key(far).unwrap_or(Tint::Grey) }
    }
    /// Its colour on a screen, how much of a metal it is, and how rough: what the renderer makes of it, for the stage, for files and for the
    /// dot beside its name. A test of `app-picture` holds both together.
    pub fn seen(self) -> ([u8; 3], f32, f32) {
        let of = |l: [u32; 8]| { let n = l[Tint::ALL.iter().position(|t| *t == self.tint).unwrap_or(0)]; [(n >> 16) as u8, (n >> 8) as u8, n as u8] };
        let paint = || of([0xe7e7e5, 0x86898b, 0x242427, 0xbf2924, 0xea731d, 0xe7bc21, 0x2f8e59, 0x2452b1]);
        match self.skin {
            Skin::Raw | Skin::Brushed => ([0xed, 0xee, 0xef], 1.0, 0.27), Skin::Blasted => ([0xdd, 0xdd, 0xdf], 1.0, 0.42), Skin::Polished => ([0xed, 0xee, 0xef], 1.0, 0.04),
            Skin::Black => ([0x22, 0x22, 0x24], 1.0, 0.38), Skin::Blue => ([0x1f, 0x52, 0xad], 1.0, 0.38), Skin::Orange => ([0xe7, 0x73, 0x1d], 1.0, 0.38), Skin::Natural => ([0xd4, 0xd5, 0xd6], 1.0, 0.38),
            Skin::Steel => ([0xc5, 0xc7, 0xc8], 1.0, 0.28), Skin::Oxide => ([0x2f, 0x30, 0x32], 0.6, 0.36), Skin::Brass => ([0xf2, 0xd6, 0x97], 1.0, 0.20), Skin::Copper => ([0xf7, 0xc0, 0xa6], 1.0, 0.20),
            Skin::Bronze => ([0xdb, 0xb8, 0x8e], 1.0, 0.30), Skin::Titanium => ([0xc2, 0xbc, 0xb5], 1.0, 0.33), Skin::Gold => ([0xff, 0xe3, 0x9e], 1.0, 0.12), Skin::Chrome => ([0xd3, 0xd8, 0xda], 1.0, 0.03),
            Skin::Zinc => ([0xce, 0xd1, 0xd6], 1.0, 0.34), Skin::Iron => ([0x73, 0x73, 0x74], 0.85, 0.55), Skin::Rubber => ([0x28, 0x28, 0x29], 0.0, 0.62), Skin::Glass => ([0xfd, 0xfe, 0xfe], 0.0, 0.0), Skin::Frosted => ([0xfd, 0xfe, 0xfe], 0.0, 0.32),
            Skin::Oak => ([0xb1, 0x8e, 0x65], 0.0, 0.42), Skin::Walnut => ([0x5f, 0x45, 0x31], 0.0, 0.38), Skin::Carbon => ([0x3a, 0x3a, 0x3d], 0.85, 0.30),
            Skin::Leather => (of([0xcec8bc, 0x6a6c6e, 0x1b1b1d, 0x981e1b, 0x7c4a2b, 0xb89518, 0x237045, 0x1b408c]), 0.0, 0.46), Skin::Fabric => (of([0xc5c5c3, 0x727476, 0x1d1d1f, 0xa3211d, 0xc76117, 0xc5a01a, 0x26784b, 0x1d4597]), 0.0, 0.90),
            Skin::Clear => (of([0xfcfdfd, 0xcbcdce, 0x6f6f73, 0xef6159, 0xf9ad4b, 0xfae765, 0x76dfa6, 0x69a6f1]), 0.0, 0.0),
            Skin::Matte => (paint(), 0.0, 0.45), Skin::Glossy => (paint(), 0.0, 0.08), Skin::Printed => (paint(), 0.0, 0.38), Skin::Paint => (paint(), 0.0, 0.40), Skin::Powder => (paint(), 0.0, 0.42),
        }
    }
}

/// `#rrggbb` as red, green, blue. None if it cannot be read.
pub fn rgb(c: &str) -> Option<[u8; 3]> {
    let n = u32::from_str_radix(c.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
pub fn hex([r, g, b]: [u8; 3]) -> String { format!("#{r:02x}{g:02x}{b:02x}") }

/// The appearance of a face, a body or a component, whatever it is made of. The same on the stage, in a picture and in a file for others.
/// What is said of a face counts before what is said of its body, and that before what is said of the component.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Wear { /** Painted in a colour. */ Paint([u8; 3]), Coat(Coat) }
impl Wear {
    /// Its colour on a screen.
    pub fn rgb(self) -> [u8; 3] { match self { Wear::Paint(c) => c, Wear::Coat(c) => c.seen().0 } }
    /// Something clear in a colour: glass if it has none, or else clear plastic in the closest one.
    pub fn clear_in(c: [u8; 3], rough: f64) -> Self {
        if c.iter().all(|v| *v > 235) { return Wear::Coat(if rough > 0.15 { Skin::Frosted } else { Skin::Glass }.into()); }
        Wear::Coat(Coat::close(Skin::Clear, c))
    }
    /// One looks through it.
    pub fn clear(self) -> bool { matches!(self, Wear::Coat(Coat { skin: Skin::Glass | Skin::Frosted | Skin::Clear, .. })) }
    /// What stands in two fields: a surface, or else a colour.
    pub(crate) fn of(coat: Option<Coat>, color: &str) -> Option<Self> { coat.map(Wear::Coat).or_else(|| rgb(color).map(Wear::Paint)) }
    pub(crate) fn split(w: Option<Self>) -> (Option<Coat>, String) { match w { Some(Wear::Coat(c)) => (Some(c), String::new()), Some(Wear::Paint(c)) => (None, hex(c)), None => (None, String::new()) } }
}
impl Save for Wear {
    fn save(&self) -> Node { match self { Wear::Paint(c) => Node::Text(hex(*c)), Wear::Coat(c) => c.save() } }
    fn load(n: &Node) -> Read<Self> { if let Ok(s) = n.str() { return rgb(s).map_or_else(|| bad(say!("{s} is not a colour")), |c| Ok(Wear::Paint(c))); } Coat::load(n).map(Wear::Coat) }
}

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
    /// A lamp put by hand, always turned to the middle of the part.
    #[derive(Copy)]
    pub struct Lamp {
        /** Around the part and up, in degrees. */ pub turn: f64 = -140.0, pub up: f64 = 48.0,
        /** How wide against the part. */ pub wide: f64 = 1.0, /** So many times as high as wide, with the same area. */ pub tall: f64 = 1.0,
        /** In kelvin. */ pub warm: f64 = 5600.0, /** A colour of the screen, 0 to 1, instead of its warmth. */ pub tone: Option<[f64; 3]> = None,
        /** In percent of the first lamp. */ pub power: f64 = 100.0,
    }
}

record! {
    /// The picture of a logo or a label. It is in the project, so that it is there on every computer. `px` is packed; `app_picture::label` knows how.
    #[derive(Eq)]
    pub struct Art { /** Of the file it came from. */ pub name: String = String::new(), pub w: u32 = 0, pub h: u32 = 0, pub px: String = String::new() }
}
record! {
    /// Music for a film. It is in the project, so that it is there on every computer; `app_picture::sound` knows how it is packed.
    #[derive(Eq)]
    pub struct Sound { /** Of the file it came from. */ pub name: String = String::new(), /** In thousandths of a second. */ pub ms: u32 = 0, pub px: String = String::new() }
}
choice! {
    /// What a label is made of.
    #[derive(Copy, Eq)]
    pub enum Ink { Print = "print", Gloss = "gloss", Foil = "foil" }
}
record! {
    /// A picture that lies on a body and moves with it.
    pub struct Label {
        pub art: Arc<Art> = Arc::new(Art::default()), pub body: Body = Body { step: 0, piece: 0 },
        /** Its middle. Nothing: in the middle of the side that it looks from. */ pub at: Option<[f64; 3]> = None,
        /** The way it looks. */ pub front: [f64; 3] = [0.0, 0.0, 1.0], /** Against the clock, in degrees. */ pub turn: f64 = 0.0,
        /** In mm. 0: as large as it fits well. */ pub wide: f64 = 0.0, pub ink: Ink = Ink::Print,
    }
}

record! {
    pub struct Pic {
        pub light: Light = Light::Box,
        /** Brightness in percent. */ pub power: f64 = 100.0,
        /** The first lamp put by hand, see [`Lamp`]. */
        pub turn: f64 = -140.0, pub up: f64 = 48.0, pub wide: f64 = 1.0, pub warm: f64 = 5600.0, pub tone: Option<[f64; 3]> = None, pub tall: f64 = 1.0,
        /** The others. */ pub lamps: Vec<Lamp> = vec![], /** Light from everywhere beside them, in percent. */ pub fill: f64 = 20.0,
        /** Stays when another light is chosen. `turn` turns it, too. */ pub photo: Option<Arc<Photo>> = None,
        /** The surface of everything. Nothing: each body as its material says. */ pub coat: Option<Coat> = None,
        /** Bodies with a colour or a material of their own keep it, and `coat` is for the others. Without it `coat` covers them too, as in files from before. */ pub keep: bool = false,
        pub bodies: BTreeMap<Body, Coat> = BTreeMap::new(), pub faces: BTreeMap<Face, Coat> = BTreeMap::new(),
        /** Logos and labels. */ pub labels: Vec<Label> = vec![],
        /** Under a film, and how loud it is, in percent. */ pub music: Option<Arc<Sound>> = None, pub loud: f64 = 80.0,
        /** Bores stay as they were milled when the part is anodised. */ pub bare: bool = true,
        pub ground: Ground = Ground::White, /** For [`Ground::Color`], as on the screen, 0 to 1. */ pub paint: [f64; 3] = [0.557, 0.71, 0.82],
        /** How much the ground mirrors, in percent. Nothing: as is usual for it. */ pub shine: Option<f64> = None,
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
    /// More lamps than this only cost time.
    pub const LAMPS: usize = 8;
    /// Lamps to begin with, as a script calls them.
    pub const SETUPS: [&str; 4] = [code("one lamp"), code("three lamps"), "edges", "above"];
    pub fn lamp(&self, i: usize) -> Lamp {
        i.checked_sub(1).and_then(|k| self.lamps.get(k).copied()).unwrap_or(Lamp { turn: self.turn, up: self.up, wide: self.wide, tall: self.tall, warm: self.warm, tone: self.tone, power: 100.0 })
    }
    pub fn lamp_count(&self) -> usize { self.lamps.len() + 1 }
    pub fn alter_lamp(&mut self, i: usize, f: impl FnOnce(&mut Lamp)) {
        let mut l = self.lamp(i);
        f(&mut l);
        match i.checked_sub(1).and_then(|k| self.lamps.get_mut(k)) { Some(k) => *k = l, None => (self.turn, self.up, self.wide, self.tall, self.warm, self.tone) = (l.turn, l.up, l.wide, l.tall, l.warm, l.tone) }
    }
    /// The lamps of [`Pic::SETUPS`].
    pub fn set_up(&mut self, i: usize) {
        let lamp = |turn: f64, up: f64, wide: f64, tall: f64, warm: f64, power: f64| Lamp { turn, up, wide, tall, warm, tone: None, power };
        let (first, more, fill) = match i {
            1 => (Lamp::default(), vec![lamp(-20.0, 25.0, 1.6, 1.0, 5600.0, 35.0), lamp(75.0, 40.0, 0.8, 1.0, 5600.0, 110.0)], 8.0),
            2 => (lamp(-140.0, 62.0, 1.3, 1.0, 5600.0, 100.0), vec![lamp(28.0, 24.0, 0.8, 4.8, 6800.0, 125.0), lamp(164.0, 30.0, 0.8, 4.8, 4300.0, 150.0)], 4.0),
            3 => (lamp(-90.0, 85.0, 2.2, 1.0, 5600.0, 100.0), vec![lamp(180.0, 25.0, 1.4, 1.0, 5600.0, 40.0), lamp(0.0, 25.0, 1.4, 1.0, 5600.0, 40.0)], 10.0),
            _ => (Lamp::default(), vec![], 20.0),
        };
        self.light = Light::Own;
        self.alter_lamp(0, |l| *l = first);
        (self.lamps, self.fill) = (more, fill);
    }
    /// Whether the lamps are still those of one of [`Pic::SETUPS`].
    pub fn setup(&self) -> Option<usize> { (0..Self::SETUPS.len()).find(|i| { let mut p = Self::default(); p.set_up(*i); self.light == Light::Own && (&p.lamps, p.fill, p.lamp(0)) == (&self.lamps, self.fill, self.lamp(0)) }) }

    /// Whether something is in it that the first versions do not know: a surface, or more than the one lamp.
    pub fn newer(&self) -> bool { self.coats().any(|c| c.skin.newer()) }
    /// It holds something that came after the first videos: lamps, logos, music, colours of the ground, woven surfaces.
    pub fn newest(&self) -> bool {
        self.music.is_some() || !self.labels.is_empty() || !self.lamps.is_empty() || self.tall != 1.0 || self.fill != 20.0 || self.tone.is_some() || self.shine.is_some() || self.keep || self.ground == Ground::Color
            || self.coats().any(|c| matches!(c.skin, Skin::Carbon | Skin::Leather | Skin::Fabric))
    }
    /// What is chosen for a body. Nothing: it looks as it is. `own` says that it has a colour or a material of its own.
    pub fn on(&self, b: &Body, own: bool) -> Option<Coat> { self.bodies.get(b).copied().or(self.coat.filter(|_| !(own && self.keep))) }
    /// The surface of everything lies over what each thing looks like by itself.
    pub fn covers(&self) -> bool { self.coat.is_some() && !self.keep }
    fn coats(&self) -> impl Iterator<Item = &Coat> { self.coat.iter().chain(self.bodies.values()).chain(self.faces.values()) }
    /// Width and height in points.
    pub fn points(&self) -> (u32, u32) {
        let (w, h) = match self.size { Size::Screen => (1920, 1080), Size::Square => (1080, 1080), Size::A4 => (3508, 2480), Size::Own => return (self.w.clamp(16, 8192), self.h.clamp(16, 8192)) };
        if self.upright { (h, w) } else { (w, h) }
    }
    /// What is behind the part is left out of the file.
    pub fn see_through(&self) -> bool { self.clear || self.ground == Ground::None }
    /// Whether light words are read best on its ground.
    pub fn dark(&self) -> bool { match self.ground { Ground::Dark => true, Ground::Color => self.paint_light() < 0.52, _ => false } }
    /// How bright the ground of its own colour is, 0 to 1.
    pub fn paint_light(&self) -> f64 { 0.2126 * self.paint[0] + 0.7152 * self.paint[1] + 0.0722 * self.paint[2] }
    /// The part and its shadow lie on white paper. In the evening white is a floor that catches the light.
    pub fn paper(&self) -> bool { self.ground == Ground::White && self.light != Light::Evening && !self.clear }
}
