//! Standard parts: screws, nuts, bearings, profiles and so on, by their norms and sizes.
//!
//! Looked up on 30 December 2026, each value in at least two places or checked against the weight in a catalogue, see the tests:
//! screws ISO 4762, 7380-1, 10642, 4017 and 4026, nuts ISO 4032 and 4035, DIN 985 and 562, washers ISO 7089 and 7093, pins ISO 8734,
//! rings DIN 471 and 472, keys DIN 6885 A, inserts of the series that CNC Kitchen and Ruthex share, ball bearings ISO 15, linear bearings
//! of the LM series, beams EN 10365, angles EN 10056; in inches on 31 December 2026: screws ASME B18.3, nuts B18.2.2 and B18.6.3, washers B18.21.1 type A narrow. The insides of a bearing and of a slot profile differ from maker to maker: they are
//! drawn as they usually are, only what other parts touch is exact.
use app_bear::bearing::{Kind, Rolling};
use ecad_say::{Said, code, say, word};
use crate::names::Body;
use crate::part::Part;
use crate::record;
use crate::steps::{Does, Num, On};
use crate::tables::{INCH, INCHES, SCREWS, Screw, screw};

record! {
    /// One standard part. Its place is where it touches: under the head of a screw, below a nut. Its axis is upright there, a head looks up
    /// and a shank goes down.
    pub struct Norm {
        pub on: On = On::Top,
        pub x: Num = Num::from(0.0),
        pub y: Num = Num::from(0.0),
        pub flip: bool = false,
        /// Which family, by its id, and which of its sizes.
        pub of: String = "iso4762".into(),
        pub size: String = "M5".into(),
        /// Only for what has one, see [`Family::long`].
        pub len: Num = Num::from(20.0),
        /// Its thread is cut for real and not only drawn.
        pub real: bool = false,
        /// A bearing without its shields, so that its balls are seen.
        pub open: bool = false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group { Screws, Nuts, Washers, Pins, Bearings, Profiles }
impl Group {
    pub const ALL: [Group; 6] = [Group::Screws, Group::Nuts, Group::Washers, Group::Pins, Group::Bearings, Group::Profiles];
    pub fn name(self) -> &'static str { match self { Group::Screws => word!("Screws"), Group::Nuts => word!("Nuts and inserts"), Group::Washers => word!("Washers and rings"), Group::Pins => word!("Pins, keys and spacers"), Group::Bearings => word!("Bearings"), Group::Profiles => word!("Profiles and tubes") } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Family {
    pub id: &'static str,
    pub name: &'static str,
    /// The norm it is ordered by. Empty where there is none.
    pub norm: &'static str,
    pub group: Group,
    /// Other words that people look for.
    pub words: &'static str,
    pub material: &'static str,
    /// What to start with.
    pub usual: &'static str,
    kin: Kin,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kin { Cap, Button, Sunk, Hex, Set, Nut, Thin, Lock, Square, Insert, Washer, Wide, OnShaft, InBore, Pin, Key, Spacer, Rod, CapIn, SunkIn, NutIn, WasherIn, Ball, Angular, Roller, Taper, Thrust, Linear, Slots, Box, Tube, Round, Flat, Angle, Ipe, Hea }

const fn fam(kin: Kin, group: Group, (id, name, norm): (&'static str, &'static str, &'static str), (material, usual): (&'static str, &'static str), words: &'static str) -> Family { Family { id, name, norm, group, words, material, usual, kin } }
#[rustfmt::skip]
pub const FAMILIES: [Family; 36] = [
    fam(Kin::Cap, Group::Screws, ("iso4762", word!("Cap screw"), "ISO 4762"), ("steel", "M5"), code("bolt socket head hex allen din 912 shcs machine")),
    fam(Kin::Button, Group::Screws, ("iso7380", word!("Button head screw"), "ISO 7380-1"), ("steel", "M5"), code("bolt round dome pan low bhcs allen machine")),
    fam(Kin::Sunk, Group::Screws, ("iso10642", word!("Flat head screw"), "ISO 10642"), ("steel", "M5"), code("bolt countersunk sunk flush din 7991 fhcs allen machine")),
    fam(Kin::Hex, Group::Screws, ("iso4017", word!("Hex bolt"), "ISO 4017"), ("steel", "M8"), code("screw hexagon head din 933 wrench spanner machine")),
    fam(Kin::Set, Group::Screws, ("iso4026", word!("Set screw"), "ISO 4026"), ("steel", "M4"), code("grub headless din 913 allen")),
    fam(Kin::Rod, Group::Screws, ("din976", word!("Threaded rod"), "DIN 976"), ("steel", "M8"), code("stud all thread bar screw")),
    fam(Kin::CapIn, Group::Screws, ("b18.3", word!("Inch cap screw"), "ASME B18.3"), ("steel", "1/4-20 UNC"), code("bolt socket head hex allen shcs machine unc unf imperial us")),
    fam(Kin::SunkIn, Group::Screws, ("b18.3f", word!("Inch flat head screw"), "ASME B18.3"), ("steel", "1/4-20 UNC"), code("bolt countersunk sunk flush fhcs allen machine 82 unc unf imperial us")),
    fam(Kin::Nut, Group::Nuts, ("iso4032", word!("Hex nut"), "ISO 4032"), ("steel", "M5"), code("hexagon din 934")),
    fam(Kin::Lock, Group::Nuts, ("din985", word!("Lock nut"), "DIN 985"), ("steel", "M5"), code("nylon insert nyloc nylock stop self locking")),
    fam(Kin::Thin, Group::Nuts, ("iso4035", word!("Thin nut"), "ISO 4035"), ("steel", "M5"), code("jam low din 439")),
    fam(Kin::Square, Group::Nuts, ("din562", word!("Square nut"), "DIN 562"), ("steel", "M3"), code("thin printed pocket")),
    fam(Kin::Insert, Group::Nuts, ("insert", word!("Melt-in insert"), ""), ("brass", "M3"), code("heat set threaded brass ruthex cnc kitchen knurled nut")),
    fam(Kin::NutIn, Group::Nuts, ("b18.2.2", word!("Inch hex nut"), "ASME B18.2.2"), ("steel", "1/4-20 UNC"), code("hexagon unc unf imperial us machine")),
    fam(Kin::Washer, Group::Washers, ("iso7089", word!("Washer"), "ISO 7089"), ("steel", "M5"), code("plain flat din 125 disc")),
    fam(Kin::Wide, Group::Washers, ("iso7093", word!("Large washer"), "ISO 7093"), ("steel", "M5"), code("fender wide din 9021 disc")),
    fam(Kin::WasherIn, Group::Washers, ("b18.21.1", word!("Inch washer"), "ASME B18.21.1 type A"), ("steel", "1/4"), code("plain flat sae disc narrow imperial us")),
    fam(Kin::OnShaft, Group::Washers, ("din471", word!("Ring for a shaft"), "DIN 471"), ("steel", "10"), code("retaining circlip snap external seeger")),
    fam(Kin::InBore, Group::Washers, ("din472", word!("Ring for a bore"), "DIN 472"), ("steel", "22"), code("retaining circlip snap internal seeger hole")),
    fam(Kin::Pin, Group::Pins, ("iso8734", word!("Dowel pin"), "ISO 8734"), ("steel", "4"), code("parallel cylindrical din 6325 locating")),
    fam(Kin::Key, Group::Pins, ("din6885", word!("Shaft key"), "DIN 6885 A"), ("c45", "5 × 5"), code("parallel feather keyway")),
    fam(Kin::Spacer, Group::Pins, ("spacer", word!("Hex spacer"), ""), ("brass", "M3"), code("standoff stand-off distance bolt board pcb")),
    fam(Kin::Ball, Group::Bearings, ("ball", word!("Ball bearing"), "ISO 15"), ("steel", "608"), code("deep groove 2rs zz 2z radial roller skate")),
    fam(Kin::Angular, Group::Bearings, ("angular", word!("Angular contact bearing"), "ISO 15, 40°"), ("steel", "7204B"), code("ball slanted thrust axial spindle")),
    fam(Kin::Roller, Group::Bearings, ("roller", word!("Cylindrical roller bearing"), "ISO 15, NU"), ("steel", "NU205E"), code("needle radial heavy nu")),
    fam(Kin::Taper, Group::Bearings, ("taper", word!("Tapered roller bearing"), "ISO 355"), ("steel", "30205"), code("cone cup wheel axial timken conical")),
    fam(Kin::Thrust, Group::Bearings, ("thrust", word!("Thrust ball bearing"), "ISO 104"), ("steel", "51105"), code("axial flat washer turntable")),
    fam(Kin::Linear, Group::Bearings, ("linear", word!("Linear bearing"), ""), ("steel", "LM8UU"), code("ball bushing slide rod lm8uu")),
    fam(Kin::Slots, Group::Profiles, ("slots", word!("Slot profile"), ""), ("al6061", "20 × 20"), code("aluminium aluminum extrusion t-slot tslot v-slot 2020 2040 3030 4040 4080 80/20 item bosch frame")),
    fam(Kin::Box, Group::Profiles, ("box", word!("Square tube"), ""), ("s235", "40 × 40 × 3"), code("rectangular hollow section shs rhs box pipe")),
    fam(Kin::Tube, Group::Profiles, ("tube", word!("Round tube"), ""), ("s235", "30 × 2"), code("pipe hollow section chs")),
    fam(Kin::Round, Group::Profiles, ("round", word!("Round bar"), ""), ("c45", "8"), code("rod shaft smooth cylinder")),
    fam(Kin::Flat, Group::Profiles, ("flat", word!("Flat bar"), ""), ("s235", "30 × 5"), code("strip plate")),
    fam(Kin::Angle, Group::Profiles, ("angle", word!("Angle"), "EN 10056"), ("s235", "40 × 4"), code("l profile section corner equal")),
    fam(Kin::Ipe, Group::Profiles, ("ipe", word!("I beam"), "EN 10365 IPE"), ("s235", "IPE 100"), code("h girder steel section")),
    fam(Kin::Hea, Group::Profiles, ("hea", word!("Wide I beam"), "EN 10365 HEA"), ("s235", "HEA 100"), code("h girder steel section")),
];
pub fn family(id: &str) -> Option<&'static Family> { FAMILIES.iter().find(|f| f.id == id) }

/// The numbers of one size, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Make {
    /// Head: width, height; the hexagon in it: across its flats, how deep.
    Cap { q: &'static Screw, t: f64 },
    /// `flat` is how wide the flat top is, `r` the radius of the dome.
    Button { q: &'static Screw, w: f64, k: f64, flat: f64, r: f64, s: f64, t: f64 },
    /// `sharp` is how wide the cone would be if it had no rim.
    Sunk { q: &'static Screw, sharp: f64, w: f64, s: f64, t: f64 },
    Hex { q: &'static Screw, s: f64, k: f64 },
    Set { q: &'static Screw, s: f64, t: f64 },
    Rod { q: &'static Screw },
    Nut { q: &'static Screw, s: f64, h: f64 },
    Lock { q: &'static Screw, s: f64, h: f64 },
    Square { q: &'static Screw, s: f64, h: f64 },
    Insert { q: &'static Screw, w: f64, h: f64 },
    Spacer { q: &'static Screw, s: f64 },
    Washer { d: f64, w: f64, h: f64 },
    /// As it sits in its groove: `g` is the floor of the groove, `h` how thick it is, `a` how far its ears reach and `b` its widest place.
    Ring { inner: bool, g: f64, h: f64, a: f64, b: f64, eye: f64 },
    Pin { d: f64, c: f64 },
    Key { b: f64, h: f64 },
    Ball { d: f64, w: f64, b: f64 },
    Angular { d: f64, w: f64, b: f64 },
    Roller { d: f64, w: f64, b: f64 },
    Taper { d: f64, w: f64, b: f64 },
    Thrust { d: f64, w: f64, b: f64 },
    Linear { d: f64, w: f64, l: f64 },
    /// `n` squares of `m` next to each other. A slot is open by `slot`, `inner` wide behind its lips, and `deep`. `cell` is the hollow in each corner.
    Slots { m: f64, n: u32, slot: f64, lip: f64, inner: f64, deep: f64, bore: f64, cell: f64 },
    Box { w: f64, h: f64, t: f64 },
    /// Without a wall it is a bar.
    Round { d: f64, t: f64 },
    Flat { w: f64, t: f64 },
    Angle { a: f64, t: f64, r: f64 },
    Beam { h: f64, b: f64, web: f64, t: f64, r: f64 },
}
impl Make {
    /// The thread it has: its screw, and whether it is a nut.
    pub fn thread(&self) -> Option<(&'static Screw, bool)> {
        match *self {
            Make::Cap { q, .. } | Make::Button { q, .. } | Make::Sunk { q, .. } | Make::Hex { q, .. } | Make::Set { q, .. } | Make::Rod { q } => Some((q, false)),
            Make::Nut { q, .. } | Make::Lock { q, .. } | Make::Square { q, .. } | Make::Insert { q, .. } | Make::Spacer { q, .. } => Some((q, true)),
            _ => None,
        }
    }
}

const NAMES: [&str; 12] = ["M1.6", "M2", "M2.5", "M3", "M4", "M5", "M6", "M8", "M10", "M12", "M16", "M20"];
type Row<const N: usize> = (&'static str, [f64; N]);
const BUTTON: [Row<6>; 8] = [("M3", [5.7, 1.65, 2.6, 3.7, 2.0, 1.04]), ("M4", [7.6, 2.2, 3.8, 4.6, 2.5, 1.3]), ("M5", [9.5, 2.75, 5.0, 5.75, 3.0, 1.56]), ("M6", [10.5, 3.3, 6.0, 6.15, 4.0, 2.08]), ("M8", [14.0, 4.4, 7.7, 7.95, 5.0, 2.6]), ("M10", [17.5, 5.5, 10.0, 9.8, 6.0, 3.12]), ("M12", [21.0, 6.6, 12.0, 11.2, 8.0, 4.16]), ("M16", [28.0, 8.8, 16.0, 15.3, 10.0, 5.2])];
const SUNK: [Row<4>; 9] = [("M3", [6.72, 6.0, 2.0, 1.1]), ("M4", [8.96, 8.0, 2.5, 1.5]), ("M5", [11.2, 10.0, 3.0, 1.9]), ("M6", [13.44, 12.0, 4.0, 2.2]), ("M8", [17.92, 16.0, 5.0, 3.0]), ("M10", [22.4, 20.0, 6.0, 3.6]), ("M12", [26.88, 24.0, 8.0, 4.3]), ("M16", [33.6, 30.0, 10.0, 4.8]), ("M20", [40.32, 36.0, 12.0, 5.6])];
const HEX: [Row<2>; 10] = [("M2.5", [5.0, 1.7]), ("M3", [5.5, 2.0]), ("M4", [7.0, 2.8]), ("M5", [8.0, 3.5]), ("M6", [10.0, 4.0]), ("M8", [13.0, 5.3]), ("M10", [16.0, 6.4]), ("M12", [18.0, 7.5]), ("M16", [24.0, 10.0]), ("M20", [30.0, 12.5])];
const SET: [Row<2>; 11] = [("M2", [0.9, 1.7]), ("M2.5", [1.3, 2.0]), ("M3", [1.5, 2.0]), ("M4", [2.0, 2.5]), ("M5", [2.5, 3.0]), ("M6", [3.0, 3.5]), ("M8", [4.0, 5.0]), ("M10", [5.0, 6.0]), ("M12", [6.0, 8.0]), ("M16", [8.0, 10.0]), ("M20", [10.0, 12.0])];
const THIN: [Row<2>; 12] = [("M1.6", [3.2, 1.0]), ("M2", [4.0, 1.2]), ("M2.5", [5.0, 1.6]), ("M3", [5.5, 1.8]), ("M4", [7.0, 2.2]), ("M5", [8.0, 2.7]), ("M6", [10.0, 3.2]), ("M8", [13.0, 4.0]), ("M10", [16.0, 5.0]), ("M12", [18.0, 6.0]), ("M16", [24.0, 8.0]), ("M20", [30.0, 10.0])];
const LOCK: [Row<2>; 9] = [("M3", [5.5, 4.0]), ("M4", [7.0, 5.0]), ("M5", [8.0, 5.0]), ("M6", [10.0, 6.0]), ("M8", [13.0, 8.0]), ("M10", [17.0, 10.0]), ("M12", [19.0, 12.0]), ("M16", [24.0, 16.0]), ("M20", [30.0, 20.0])];
const SQUARE: [Row<2>; 8] = [("M2", [4.0, 1.2]), ("M2.5", [5.0, 1.6]), ("M3", [5.5, 1.8]), ("M4", [7.0, 2.2]), ("M5", [8.0, 2.7]), ("M6", [10.0, 3.2]), ("M8", [13.0, 4.0]), ("M10", [16.0, 5.0])];
const INSERT: [Row<2>; 7] = [("M2", [3.6, 3.0]), ("M2.5", [4.6, 4.0]), ("M3", [4.6, 5.7]), ("M4", [6.3, 8.1]), ("M5", [7.1, 9.5]), ("M6", [8.7, 12.7]), ("M8", [10.1, 12.7])];
const SPACER: [Row<1>; 5] = [("M2.5", [5.0]), ("M3", [5.5]), ("M4", [7.0]), ("M5", [8.0]), ("M6", [10.0])];
const WASHER: [Row<3>; 12] = [("M1.6", [1.7, 4.0, 0.3]), ("M2", [2.2, 5.0, 0.3]), ("M2.5", [2.7, 6.0, 0.5]), ("M3", [3.2, 7.0, 0.5]), ("M4", [4.3, 9.0, 0.8]), ("M5", [5.3, 10.0, 1.0]), ("M6", [6.4, 12.0, 1.6]), ("M8", [8.4, 16.0, 1.6]), ("M10", [10.5, 20.0, 2.0]), ("M12", [13.0, 24.0, 2.5]), ("M16", [17.0, 30.0, 3.0]), ("M20", [21.0, 37.0, 3.0])];
const WIDE: [Row<3>; 9] = [("M3", [3.2, 9.0, 0.8]), ("M4", [4.3, 12.0, 1.0]), ("M5", [5.3, 15.0, 1.2]), ("M6", [6.4, 18.0, 1.6]), ("M8", [8.4, 24.0, 2.0]), ("M10", [10.5, 30.0, 2.5]), ("M12", [13.0, 37.0, 3.0]), ("M16", [17.0, 50.0, 3.0]), ("M20", [22.0, 60.0, 4.0])];
// the floor of the groove, the thickness, the ear, the widest place, the eye
const ON_SHAFT: [Row<5>; 20] = [("4", [3.8, 0.4, 2.2, 0.9, 1.0]), ("5", [4.8, 0.6, 2.5, 1.1, 1.0]), ("6", [5.7, 0.7, 2.7, 1.3, 1.2]), ("7", [6.7, 0.8, 3.1, 1.4, 1.2]), ("8", [7.6, 0.8, 3.2, 1.5, 1.2]), ("9", [8.6, 1.0, 3.3, 1.7, 1.2]), ("10", [9.6, 1.0, 3.3, 1.8, 1.5]), ("12", [11.5, 1.0, 3.3, 1.8, 1.7]), ("14", [13.4, 1.0, 3.5, 2.1, 1.7]), ("15", [14.3, 1.0, 3.6, 2.2, 1.7]), ("16", [15.2, 1.0, 3.7, 2.2, 1.7]), ("17", [16.2, 1.0, 3.8, 2.3, 1.7]), ("18", [17.0, 1.2, 3.9, 2.4, 2.0]), ("20", [19.0, 1.2, 4.0, 2.6, 2.0]), ("22", [21.0, 1.2, 4.2, 2.8, 2.0]), ("25", [23.9, 1.2, 4.4, 3.0, 2.0]), ("30", [28.6, 1.5, 5.0, 3.5, 2.0]), ("35", [33.0, 1.5, 5.6, 3.9, 2.5]), ("40", [37.5, 1.75, 6.0, 4.4, 2.5]), ("50", [47.0, 2.0, 6.9, 5.1, 2.5])];
const IN_BORE: [Row<5>; 17] = [("10", [10.4, 1.0, 3.2, 1.4, 1.2]), ("12", [12.5, 1.0, 3.4, 1.7, 1.5]), ("13", [13.6, 1.0, 3.6, 1.8, 1.5]), ("14", [14.6, 1.0, 3.7, 1.9, 1.7]), ("15", [15.7, 1.0, 3.7, 2.0, 1.7]), ("16", [16.8, 1.0, 3.8, 2.0, 1.7]), ("18", [19.0, 1.0, 4.1, 2.2, 2.0]), ("19", [20.0, 1.0, 4.1, 2.2, 2.0]), ("20", [21.0, 1.0, 4.2, 2.3, 2.0]), ("22", [23.0, 1.0, 4.2, 2.5, 2.0]), ("24", [25.2, 1.2, 4.4, 2.6, 2.0]), ("26", [27.2, 1.2, 4.7, 2.8, 2.0]), ("28", [29.4, 1.2, 4.8, 2.9, 2.0]), ("30", [31.4, 1.2, 4.8, 3.0, 2.0]), ("32", [33.7, 1.2, 5.4, 3.2, 2.5]), ("35", [37.0, 1.5, 5.4, 3.4, 2.5]), ("42", [44.5, 1.75, 5.9, 4.1, 2.5])];
const PIN: [Row<2>; 13] = [("1", [1.0, 0.2]), ("1.5", [1.5, 0.3]), ("2", [2.0, 0.35]), ("2.5", [2.5, 0.4]), ("3", [3.0, 0.5]), ("4", [4.0, 0.63]), ("5", [5.0, 0.8]), ("6", [6.0, 1.2]), ("8", [8.0, 1.6]), ("10", [10.0, 2.0]), ("12", [12.0, 2.5]), ("16", [16.0, 3.0]), ("20", [20.0, 3.5])];
const KEY: [Row<2>; 9] = [("2 × 2", [2.0, 2.0]), ("3 × 3", [3.0, 3.0]), ("4 × 4", [4.0, 4.0]), ("5 × 5", [5.0, 5.0]), ("6 × 6", [6.0, 6.0]), ("8 × 7", [8.0, 7.0]), ("10 × 8", [10.0, 8.0]), ("12 × 8", [12.0, 8.0]), ("14 × 9", [14.0, 9.0])];
const BALL: [Row<3>; 49] = [
    ("623", [3.0, 10.0, 4.0]), ("604", [4.0, 12.0, 4.0]), ("624", [4.0, 13.0, 5.0]), ("MR105", [5.0, 10.0, 4.0]), ("MR115", [5.0, 11.0, 4.0]), ("625", [5.0, 16.0, 5.0]), ("635", [5.0, 19.0, 6.0]), ("626", [6.0, 19.0, 6.0]), ("607", [7.0, 19.0, 6.0]), ("688", [8.0, 16.0, 5.0]), ("608", [8.0, 22.0, 7.0]), ("609", [9.0, 24.0, 7.0]),
    ("6000", [10.0, 26.0, 8.0]), ("6001", [12.0, 28.0, 8.0]), ("6002", [15.0, 32.0, 9.0]), ("6003", [17.0, 35.0, 10.0]), ("6004", [20.0, 42.0, 12.0]), ("6005", [25.0, 47.0, 12.0]), ("6006", [30.0, 55.0, 13.0]), ("6007", [35.0, 62.0, 14.0]), ("6008", [40.0, 68.0, 15.0]),
    ("6200", [10.0, 30.0, 9.0]), ("6201", [12.0, 32.0, 10.0]), ("6202", [15.0, 35.0, 11.0]), ("6203", [17.0, 40.0, 12.0]), ("6204", [20.0, 47.0, 14.0]), ("6205", [25.0, 52.0, 15.0]), ("6206", [30.0, 62.0, 16.0]), ("6207", [35.0, 72.0, 17.0]), ("6208", [40.0, 80.0, 18.0]),
    ("6300", [10.0, 35.0, 11.0]), ("6301", [12.0, 37.0, 12.0]), ("6302", [15.0, 42.0, 13.0]), ("6304", [20.0, 52.0, 15.0]), ("6305", [25.0, 62.0, 17.0]),
    ("6800", [10.0, 19.0, 5.0]), ("6801", [12.0, 21.0, 5.0]), ("6802", [15.0, 24.0, 5.0]), ("6803", [17.0, 26.0, 5.0]), ("6804", [20.0, 32.0, 7.0]), ("6805", [25.0, 37.0, 7.0]), ("6806", [30.0, 42.0, 7.0]),
    ("6900", [10.0, 22.0, 6.0]), ("6901", [12.0, 24.0, 6.0]), ("6902", [15.0, 28.0, 7.0]), ("6903", [17.0, 30.0, 7.0]), ("6904", [20.0, 37.0, 9.0]), ("6905", [25.0, 42.0, 9.0]), ("6906", [30.0, 47.0, 9.0]),
];
const LINEAR: [Row<3>; 10] = [("LM5UU", [5.0, 10.0, 15.0]), ("LM6UU", [6.0, 12.0, 19.0]), ("LM8UU", [8.0, 15.0, 24.0]), ("LM10UU", [10.0, 19.0, 29.0]), ("LM12UU", [12.0, 21.0, 30.0]), ("LM13UU", [13.0, 23.0, 32.0]), ("LM16UU", [16.0, 28.0, 37.0]), ("LM20UU", [20.0, 32.0, 42.0]), ("LM25UU", [25.0, 40.0, 59.0]), ("LM30UU", [30.0, 45.0, 64.0])];
// the square, how many, the slot, its lips, behind them, how deep, the bore, the hollows
const SLOTS: [Row<8>; 7] = [
    ("20 × 20", [20.0, 1.0, 6.2, 1.8, 11.0, 6.1, 4.2, 0.0]), ("20 × 40", [20.0, 2.0, 6.2, 1.8, 11.0, 6.1, 4.2, 0.0]), ("20 × 60", [20.0, 3.0, 6.2, 1.8, 11.0, 6.1, 4.2, 0.0]),
    ("30 × 30", [30.0, 1.0, 8.2, 2.2, 16.5, 9.3, 6.8, 3.9]), ("30 × 60", [30.0, 2.0, 8.2, 2.2, 16.5, 9.3, 6.8, 3.9]), ("40 × 40", [40.0, 1.0, 10.2, 4.3, 20.0, 12.3, 8.5, 7.0]), ("40 × 80", [40.0, 2.0, 10.2, 4.3, 20.0, 12.3, 8.5, 7.0]),
];
const BOX: [Row<3>; 24] = [
    ("10 × 10 × 1", [10.0, 10.0, 1.0]), ("15 × 15 × 1.5", [15.0, 15.0, 1.5]), ("20 × 20 × 1.5", [20.0, 20.0, 1.5]), ("20 × 20 × 2", [20.0, 20.0, 2.0]), ("25 × 25 × 2", [25.0, 25.0, 2.0]), ("30 × 30 × 2", [30.0, 30.0, 2.0]), ("30 × 30 × 3", [30.0, 30.0, 3.0]), ("40 × 40 × 2", [40.0, 40.0, 2.0]), ("40 × 40 × 3", [40.0, 40.0, 3.0]), ("50 × 50 × 3", [50.0, 50.0, 3.0]), ("50 × 50 × 4", [50.0, 50.0, 4.0]), ("60 × 60 × 3", [60.0, 60.0, 3.0]), ("60 × 60 × 4", [60.0, 60.0, 4.0]), ("80 × 80 × 4", [80.0, 80.0, 4.0]), ("100 × 100 × 5", [100.0, 100.0, 5.0]),
    ("30 × 20 × 2", [30.0, 20.0, 2.0]), ("40 × 20 × 2", [40.0, 20.0, 2.0]), ("50 × 30 × 3", [50.0, 30.0, 3.0]), ("60 × 30 × 3", [60.0, 30.0, 3.0]), ("60 × 40 × 3", [60.0, 40.0, 3.0]), ("80 × 40 × 3", [80.0, 40.0, 3.0]), ("80 × 40 × 4", [80.0, 40.0, 4.0]), ("100 × 50 × 4", [100.0, 50.0, 4.0]), ("120 × 60 × 4", [120.0, 60.0, 4.0]),
];
const TUBE: [Row<2>; 17] = [("6 × 1", [6.0, 1.0]), ("8 × 1", [8.0, 1.0]), ("10 × 1", [10.0, 1.0]), ("12 × 1", [12.0, 1.0]), ("15 × 1.5", [15.0, 1.5]), ("16 × 2", [16.0, 2.0]), ("20 × 2", [20.0, 2.0]), ("25 × 2", [25.0, 2.0]), ("30 × 2", [30.0, 2.0]), ("35 × 2", [35.0, 2.0]), ("40 × 2", [40.0, 2.0]), ("40 × 3", [40.0, 3.0]), ("50 × 3", [50.0, 3.0]), ("60 × 3", [60.0, 3.0]), ("80 × 4", [80.0, 4.0]), ("100 × 4", [100.0, 4.0]), ("100 × 5", [100.0, 5.0])];
const ROUND: [Row<1>; 17] = [("3", [3.0]), ("4", [4.0]), ("5", [5.0]), ("6", [6.0]), ("8", [8.0]), ("10", [10.0]), ("12", [12.0]), ("14", [14.0]), ("15", [15.0]), ("16", [16.0]), ("18", [18.0]), ("20", [20.0]), ("25", [25.0]), ("30", [30.0]), ("35", [35.0]), ("40", [40.0]), ("50", [50.0])];
const FLAT: [Row<2>; 16] = [("15 × 3", [15.0, 3.0]), ("20 × 3", [20.0, 3.0]), ("20 × 5", [20.0, 5.0]), ("25 × 3", [25.0, 3.0]), ("25 × 5", [25.0, 5.0]), ("30 × 3", [30.0, 3.0]), ("30 × 5", [30.0, 5.0]), ("30 × 8", [30.0, 8.0]), ("40 × 5", [40.0, 5.0]), ("40 × 8", [40.0, 8.0]), ("40 × 10", [40.0, 10.0]), ("50 × 5", [50.0, 5.0]), ("50 × 10", [50.0, 10.0]), ("60 × 8", [60.0, 8.0]), ("80 × 10", [80.0, 10.0]), ("100 × 10", [100.0, 10.0])];
const ANGLE: [Row<3>; 9] = [("20 × 3", [20.0, 3.0, 3.5]), ("25 × 3", [25.0, 3.0, 3.5]), ("30 × 3", [30.0, 3.0, 5.0]), ("40 × 4", [40.0, 4.0, 6.0]), ("50 × 5", [50.0, 5.0, 7.0]), ("60 × 6", [60.0, 6.0, 8.0]), ("70 × 7", [70.0, 7.0, 9.0]), ("80 × 8", [80.0, 8.0, 10.0]), ("100 × 10", [100.0, 10.0, 12.0])];
const IPE: [Row<5>; 11] = [("IPE 80", [80.0, 46.0, 3.8, 5.2, 5.0]), ("IPE 100", [100.0, 55.0, 4.1, 5.7, 7.0]), ("IPE 120", [120.0, 64.0, 4.4, 6.3, 7.0]), ("IPE 140", [140.0, 73.0, 4.7, 6.9, 7.0]), ("IPE 160", [160.0, 82.0, 5.0, 7.4, 9.0]), ("IPE 180", [180.0, 91.0, 5.3, 8.0, 9.0]), ("IPE 200", [200.0, 100.0, 5.6, 8.5, 12.0]), ("IPE 220", [220.0, 110.0, 5.9, 9.2, 12.0]), ("IPE 240", [240.0, 120.0, 6.2, 9.8, 15.0]), ("IPE 270", [270.0, 135.0, 6.6, 10.2, 15.0]), ("IPE 300", [300.0, 150.0, 7.1, 10.7, 15.0])];
const HEA: [Row<5>; 11] = [("HEA 100", [96.0, 100.0, 5.0, 8.0, 12.0]), ("HEA 120", [114.0, 120.0, 5.0, 8.0, 12.0]), ("HEA 140", [133.0, 140.0, 5.5, 8.5, 12.0]), ("HEA 160", [152.0, 160.0, 6.0, 9.0, 15.0]), ("HEA 180", [171.0, 180.0, 6.0, 9.5, 15.0]), ("HEA 200", [190.0, 200.0, 6.5, 10.0, 18.0]), ("HEA 220", [210.0, 220.0, 7.0, 11.0, 18.0]), ("HEA 240", [230.0, 240.0, 7.5, 12.0, 21.0]), ("HEA 260", [250.0, 260.0, 7.5, 12.5, 24.0]), ("HEA 280", [270.0, 280.0, 8.0, 13.0, 24.0]), ("HEA 300", [290.0, 300.0, 8.5, 14.0, 27.0])];
// in inches: how deep the key goes into a cap screw; the flat head: how wide it really is, its key and how deep that goes; the washer
const CAP_IN: [f64; 14] = [0.038, 0.051, 0.064, 0.077, 0.090, 0.120, 0.151, 0.182, 0.213, 0.245, 0.307, 0.370, 0.432, 0.495];
const SUNK_IN: [[f64; 3]; 13] = [[0.168, 0.050, 0.038], [0.218, 0.0625, 0.055], [0.263, 0.078125, 0.066], [0.311, 0.09375, 0.076], [0.359, 0.125, 0.087], [0.480, 0.15625, 0.111], [0.600, 0.1875, 0.135], [0.720, 0.21875, 0.159], [0.781, 0.25, 0.159], [0.872, 0.3125, 0.172], [1.112, 0.375, 0.220], [1.355, 0.5, 0.220], [1.604, 0.5625, 0.248]];
const WASHER_IN: [Row<3>; 14] = [("#2", [0.094, 0.250, 0.020]), ("#4", [0.125, 0.312, 0.032]), ("#6", [0.156, 0.375, 0.049]), ("#8", [0.188, 0.438, 0.049]), ("#10", [0.219, 0.500, 0.049]), ("1/4", [0.281, 0.625, 0.065]), ("5/16", [0.344, 0.688, 0.065]), ("3/8", [0.406, 0.812, 0.065]), ("7/16", [0.469, 0.922, 0.065]), ("1/2", [0.531, 1.062, 0.095]), ("5/8", [0.656, 1.312, 0.095]), ("3/4", [0.812, 1.469, 0.134]), ("7/8", [0.938, 1.750, 0.134]), ("1", [1.062, 2.000, 0.134])];
/// Coarse and fine have the same head, so there is one for two of the table of screws.
fn inches(size: &str) -> Option<(&'static Screw, usize)> { INCHES.iter().position(|s| s.name == size).map(|i| (&INCHES[i], i / 2)) }
/// How deep the hexagon of a cap screw is, in the order of the table of screws.
const CAP: [f64; 12] = [0.7, 1.0, 1.1, 1.3, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];

/// The lengths that screws and pins are sold in.
pub const LENGTHS: [f64; 34] = [2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 170.0, 180.0, 190.0, 200.0];

/// The same in inches.
pub const LENGTHS_IN: [f64; 29] = [0.125, 0.1875, 0.25, 0.3125, 0.375, 0.4375, 0.5, 0.625, 0.75, 0.875, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0, 3.25, 3.5, 3.75, 4.0, 4.5, 5.0, 5.5, 6.0, 7.0, 8.0];
/// A length as it is written in inches: `1 1/4 in`. None where it is no whole number of sixteenths.
pub fn in_inches(mm: f64) -> Option<String> {
    let n = mm / INCH * 16.0;
    if n < 0.5 || (n - n.round()).abs() > 1e-3 { return None; }
    let (n, mut a, mut b) = (n.round() as u32, n.round() as u32 % 16, 16);
    while a > 0 && a % 2 == 0 { a /= 2; b /= 2; }
    Some(match (n / 16, a) { (w, 0) => format!("{w} in"), (0, _) => format!("{a}/{b} in"), (w, _) => format!("{w} {a}/{b} in") })
}

/// What a length is of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Long {
    /// It has none that could be chosen.
    None,
    /// It is sold in steps.
    Steps,
    /// It is cut to any length.
    Cut,
}

fn rolling(k: Kind) -> impl Iterator<Item = &'static Rolling> { app_bear::catalog::ALL.iter().filter(move |b| b.kind == k) }
impl Family {
    pub fn sizes(&self) -> Vec<&'static str> {
        fn of<const N: usize>(l: &[Row<N>]) -> Vec<&'static str> { l.iter().map(|r| r.0).collect() }
        match self.kin {
            Kin::Cap | Kin::Nut => NAMES.to_vec(), Kin::CapIn | Kin::NutIn => INCHES.iter().map(|s| s.name).collect(), Kin::SunkIn => INCHES[..2 * SUNK_IN.len()].iter().map(|s| s.name).collect(), Kin::WasherIn => of(&WASHER_IN), Kin::Rod => NAMES[1..].to_vec(),
            Kin::Button => of(&BUTTON), Kin::Sunk => of(&SUNK), Kin::Hex => of(&HEX), Kin::Set => of(&SET), Kin::Thin => of(&THIN), Kin::Lock => of(&LOCK), Kin::Square => of(&SQUARE), Kin::Insert => of(&INSERT), Kin::Spacer => of(&SPACER),
            Kin::Washer => of(&WASHER), Kin::Wide => of(&WIDE), Kin::OnShaft => of(&ON_SHAFT), Kin::InBore => of(&IN_BORE), Kin::Pin => of(&PIN), Kin::Key => of(&KEY), Kin::Ball => BALL.iter().map(|r| r.0).chain(rolling(Kind::Deep).filter(|b| !BALL.iter().any(|r| r.0 == b.name)).map(|b| b.name)).collect(), Kin::Angular | Kin::Roller | Kin::Taper | Kin::Thrust => self.rolls().into_iter().flat_map(rolling).map(|b| b.name).collect(), Kin::Linear => of(&LINEAR),
            Kin::Slots => of(&SLOTS), Kin::Box => of(&BOX), Kin::Tube => of(&TUBE), Kin::Round => of(&ROUND), Kin::Flat => of(&FLAT), Kin::Angle => of(&ANGLE), Kin::Ipe => of(&IPE), Kin::Hea => of(&HEA),
        }
    }
    pub fn make(&self, size: &str) -> Option<Make> {
        fn at<const N: usize>(l: &[Row<N>], size: &str) -> Option<[f64; N]> { l.iter().find(|r| r.0 == size).map(|r| r.1) }
        let q = screw(size);
        Some(match self.kin {
            Kin::Cap => Make::Cap { q: q?, t: CAP[SCREWS.iter().position(|s| s.name == size)?] },
            Kin::CapIn => { let (q, i) = inches(size)?; Make::Cap { q, t: CAP_IN[i] * INCH } }
            Kin::SunkIn => { let (q, i) = inches(size)?; let [w, s, t] = SUNK_IN.get(i)?.map(|v| v * INCH); Make::Sunk { q, sharp: q.cone, w, s, t } }
            Kin::NutIn => { let (q, _) = inches(size)?; Make::Nut { q, s: q.nut.0, h: q.nut.1 } }
            Kin::WasherIn => { let [d, w, h] = at(&WASHER_IN, size)?.map(|v| v * INCH); Make::Washer { d, w, h } }
            Kin::Button => { let [w, k, flat, r, s, t] = at(&BUTTON, size)?; Make::Button { q: q?, w, k, flat, r, s, t } }
            Kin::Sunk => { let [sharp, w, s, t] = at(&SUNK, size)?; Make::Sunk { q: q?, sharp, w, s, t } }
            Kin::Hex => { let [s, k] = at(&HEX, size)?; Make::Hex { q: q?, s, k } }
            Kin::Set => { let [s, t] = at(&SET, size)?; Make::Set { q: q?, s, t } }
            Kin::Rod => Make::Rod { q: q.filter(|q| q.d >= 2.0)? },
            Kin::Nut => { let q = q?; Make::Nut { q, s: q.nut.0, h: q.nut.1 } }
            Kin::Thin => { let [s, h] = at(&THIN, size)?; Make::Nut { q: q?, s, h } }
            Kin::Lock => { let [s, h] = at(&LOCK, size)?; Make::Lock { q: q?, s, h } }
            Kin::Square => { let [s, h] = at(&SQUARE, size)?; Make::Square { q: q?, s, h } }
            Kin::Insert => { let [w, h] = at(&INSERT, size)?; Make::Insert { q: q?, w, h } }
            Kin::Spacer => { let [s] = at(&SPACER, size)?; Make::Spacer { q: q?, s } }
            Kin::Washer => { let [d, w, h] = at(&WASHER, size)?; Make::Washer { d, w, h } }
            Kin::Wide => { let [d, w, h] = at(&WIDE, size)?; Make::Washer { d, w, h } }
            Kin::OnShaft => { let [g, h, a, b, eye] = at(&ON_SHAFT, size)?; Make::Ring { inner: false, g, h, a, b, eye } }
            Kin::InBore => { let [g, h, a, b, eye] = at(&IN_BORE, size)?; Make::Ring { inner: true, g, h, a, b, eye } }
            Kin::Pin => { let [d, c] = at(&PIN, size)?; Make::Pin { d, c } }
            Kin::Key => { let [b, h] = at(&KEY, size)?; Make::Key { b, h } }
            Kin::Ball => { let [d, w, b] = at(&BALL, size).or_else(|| rolling(Kind::Deep).find(|b| b.name == size).map(|b| [b.bore, b.outer, b.wide]))?; Make::Ball { d, w, b } }
            Kin::Angular | Kin::Roller | Kin::Taper | Kin::Thrust => {
                let r = rolling(self.rolls()?).find(|b| b.name == size)?;
                let (d, w, b) = (r.bore, r.outer, r.wide);
                match self.kin { Kin::Angular => Make::Angular { d, w, b }, Kin::Roller => Make::Roller { d, w, b }, Kin::Taper => Make::Taper { d, w, b }, _ => Make::Thrust { d, w, b } }
            }
            Kin::Linear => { let [d, w, l] = at(&LINEAR, size)?; Make::Linear { d, w, l } }
            Kin::Slots => { let [m, n, slot, lip, inner, deep, bore, cell] = at(&SLOTS, size)?; Make::Slots { m, n: n as u32, slot, lip, inner, deep, bore, cell } }
            Kin::Box => { let [w, h, t] = at(&BOX, size)?; Make::Box { w, h, t } }
            Kin::Tube => { let [d, t] = at(&TUBE, size)?; Make::Round { d, t } }
            Kin::Round => { let [d] = at(&ROUND, size)?; Make::Round { d, t: 0.0 } }
            Kin::Flat => { let [w, t] = at(&FLAT, size)?; Make::Flat { w, t } }
            Kin::Angle => { let [a, t, r] = at(&ANGLE, size)?; Make::Angle { a, t, r } }
            Kin::Ipe => { let [h, b, web, t, r] = at(&IPE, size)?; Make::Beam { h, b, web, t, r } }
            Kin::Hea => { let [h, b, web, t, r] = at(&HEA, size)?; Make::Beam { h, b, web, t, r } }
        })
    }
    pub fn long(&self) -> Long {
        match self.kin {
            Kin::Cap | Kin::CapIn | Kin::Button | Kin::Sunk | Kin::SunkIn | Kin::Hex | Kin::Set | Kin::Pin | Kin::Key | Kin::Spacer => Long::Steps,
            Kin::Rod => Long::Cut,
            _ => if self.group == Group::Profiles { Long::Cut } else { Long::None },
        }
    }
    /// Whether it is measured in inches.
    pub fn is_inch(&self) -> bool { matches!(self.kin, Kin::CapIn | Kin::SunkIn | Kin::NutIn | Kin::WasherIn) }
    /// The family that does the same with inches instead of millimetres, or the other way round.
    pub fn twin(&self) -> Option<&'static Family> {
        family(match self.kin { Kin::Cap | Kin::Button | Kin::Hex => "b18.3", Kin::Sunk => "b18.3f", Kin::Nut | Kin::Lock | Kin::Thin | Kin::Square => "b18.2.2", Kin::Washer | Kin::Wide => "b18.21.1", Kin::CapIn => "iso4762", Kin::SunkIn => "iso10642", Kin::NutIn => "iso4032", Kin::WasherIn => "iso7089", _ => return None })
    }
    /// Its own name for a size of the table of screws: a washer in inches does not mind how fine the thread is.
    pub fn size_of(&self, q: &Screw) -> Option<&'static str> { let n = if self.kin == Kin::WasherIn && q.is_inch() { q.short() } else { q.name }; self.make(n).map(|_| n) }
    fn sold(&self) -> Vec<f64> { if self.is_inch() { LENGTHS_IN.map(|l| l * INCH).to_vec() } else { LENGTHS.to_vec() } }
    /// A length as it is written on the box.
    pub fn says(&self, len: f64) -> String { if self.is_inch() { in_inches(len).unwrap_or_else(|| format!("{} mm", crate::sums::number(len))) } else { crate::sums::number(len) } }
    /// The lengths a size is sold in.
    pub fn lengths(&self, size: &str) -> Vec<f64> {
        let Some(m) = self.make(size) else { return vec![] };
        let (lo, hi) = match m {
            // shorter ones have no room for the head's cone, or for the key
            Make::Cap { q, .. } | Make::Button { q, .. } | Make::Hex { q, .. } => (1.5 * q.d, (10.0 * q.d).max(16.0)),
            Make::Sunk { q, sharp, .. } => (q.cone_deep(sharp, q.d) + 1.2 * q.d, 10.0 * q.d),
            Make::Set { q, .. } => (q.d, (5.0 * q.d).clamp(10.0, 60.0)),
            Make::Spacer { q, .. } => (5.0, 15.0 * q.d),
            Make::Pin { d, c } => ((2.0 * d).max(4.0 * c), (10.0 * d).max(10.0)),
            Make::Key { b, .. } => ((2.0 * b).max(6.0), 10.0 * b),
            _ => return vec![],
        };
        self.sold().into_iter().filter(|l| (lo - 1e-9..=hi + 1e-9).contains(l)).collect()
    }
    /// The length a size begins with.
    pub fn usual_length(&self, size: &str) -> f64 {
        let l = self.lengths(size);
        if l.is_empty() { return if self.kin == Kin::Rod { 100.0 } else { 200.0 }; }
        let want = match self.make(size) { Some(Make::Cap { q, .. } | Make::Button { q, .. } | Make::Sunk { q, .. } | Make::Hex { q, .. }) => 4.0 * q.d, Some(Make::Set { q, .. }) => 1.5 * q.d, Some(Make::Pin { d, .. }) => 4.0 * d, Some(Make::Key { b, .. }) => 4.0 * b, _ => 10.0 };
        l.into_iter().min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs())).unwrap_or(want)
    }
    /// The shortest one that is at least this long.
    pub fn length_from(&self, size: &str, need: f64) -> Option<f64> {
        let first = self.lengths(size).first().copied()?;
        self.sold().into_iter().find(|l| *l >= first - 1e-9 && *l >= need - 1e-6)
    }
    /// Whether its thread can be cut for real.
    pub fn winds(&self) -> bool { self.make(self.usual).is_some_and(|m| m.thread().is_some()) }
    pub fn is_ball(&self) -> bool { self.kin == Kin::Ball }
    /// Which kind of rolling bearing it is.
    pub fn rolls(&self) -> Option<Kind> { match self.kin { Kin::Ball => Some(Kind::Deep), Kin::Angular => Some(Kind::Slanted), Kin::Roller => Some(Kind::Roller), Kin::Taper => Some(Kind::Taper), Kin::Thrust => Some(Kind::Thrust), _ => None } }
}

impl Norm {
    /// The usual size of a family.
    pub fn new(f: &Family) -> Self { Self { of: f.id.into(), size: f.usual.into(), len: Num::from(f.usual_length(f.usual)), ..Self::default() } }
    pub fn family(&self) -> Option<&'static Family> { family(&self.of) }
    pub fn make(&self) -> Option<Make> { self.family()?.make(&self.size) }
    /// What the catalogue says about it, if it is a rolling bearing.
    pub fn rolling(&self) -> Option<&'static Rolling> { let k = self.family()?.rolls()?; app_bear::bearing::find(&self.size).filter(|b| b.kind == k) }
    /// A bearing that programs before file version 76 did not have.
    pub(crate) fn rolls_new(&self) -> bool { self.family().and_then(Family::rolls).is_some_and(|k| k != Kind::Deep || !BALL.iter().any(|r| r.0 == self.size)) }
    /// What it is without its norm: `Cap screw M5 × 20`.
    pub fn short(&self, len: Option<f64>) -> Said {
        let Some(f) = self.family() else { return say!("Standard part") };
        let first = match f.kin { Kin::Ipe | Kin::Hea => Said::name(self.size.clone()), Kin::OnShaft | Kin::InBore | Kin::Pin | Kin::Round | Kin::Tube => Said::known(f.name).then(Said::name(format!("⌀{}", self.size)), " "), _ => Said::known(f.name).then(Said::name(self.size.clone()), " ") };
        match len { Some(l) if f.long() != Long::None => first.then(Said::name(f.says(l)), " × "), _ => first }
    }
    /// As it is ordered: `Cap screw M5 × 20, ISO 4762`.
    pub fn full(&self, len: Option<f64>) -> Said { let f = self.family().map_or("", |f| f.norm); self.short(len).then(Said::same(f), ", ") }
    /// Its pieces that are not its main one: what they are called, and of what they are.
    fn piece(&self, piece: u32) -> Option<(&'static str, &'static str)> {
        if piece == 0 { return None; }
        match self.make()? { Make::Lock { .. } => Some((word!("Nylon ring"), "pa6")), Make::Linear { .. } => Some((word!("Cage"), "pom")), Make::Ball { .. } | Make::Angular { .. } => Some((if piece == 1 { word!("Inner ring") } else { word!("Ball") }, "steel")), Make::Roller { .. } | Make::Taper { .. } => Some((if piece == 1 { word!("Inner ring") } else { word!("Roller") }, "steel")), Make::Thrust { .. } => Some((if piece == 1 { word!("Washer of the housing") } else { word!("Ball") }, "steel")), _ => None }
    }
    /// What a body of it is called.
    pub fn name(&self, piece: u32, len: Option<f64>) -> Said { match self.piece(piece) { Some(p) => Said::known(p.0), None => self.short(len) } }
}
impl Part {
    /// The standard part a body belongs to, if it is one.
    pub fn norm(&self, b: Body) -> Option<&Norm> { self.step(b.step).and_then(|s| if let Does::Norm(n) = &s.does { Some(n) } else { None }) }
    /// The standard part that this part is, if it is nothing else.
    pub fn is_norm(&self) -> Option<(u32, &Norm)> { if let [s] = &self.steps[..] && let Does::Norm(n) = &s.does { Some((s.id, n)) } else { None } }
    /// What the body of a standard part is called.
    pub fn norm_name(&self, b: Body) -> Option<Said> { let n = self.norm(b)?; Some(n.name(b.piece, self.values().num(&n.len).ok())) }
    /// Its material, unless it was given another one.
    pub(crate) fn norm_material(&self, b: Body) -> Option<&str> {
        let n = self.norm(b)?;
        if let Some(p) = n.piece(b.piece) && p.1 != "steel" { return Some(p.1); }
        if self.is_norm().is_some() && !self.material.is_empty() { return Some(&self.material); }
        n.family().map(|f| f.material)
    }
    /// A part of its own for a standard part.
    pub fn of_norm(n: Norm) -> Self {
        let mut p = Part::new("");
        p.material = n.family().map_or("steel", |f| f.material).into();
        p.add(Does::Norm(n));
        p.name_norm("");
        p
    }
    /// Its name goes with its size as long as nobody gave it another one. `was` is the name it had by itself.
    pub fn name_norm(&mut self, was: &str) { let v = self.values(); if self.name == was && let Some((_, n)) = self.is_norm() { self.name = n.full(v.num(&n.len).ok()).into(); } }
    /// The name it would have by itself.
    pub fn own_norm_name(&self) -> Option<String> { let (_, n) = self.is_norm()?; Some(n.full(self.values().num(&n.len).ok()).into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_has_its_numbers() {
        for f in FAMILIES {
            assert_eq!(FAMILIES.iter().filter(|g| g.id == f.id).count(), 1);
            assert!(f.sizes().contains(&f.usual), "{}", f.id);
            assert!(known(f.material), "{}", f.material);
            for s in f.sizes() {
                assert!(f.make(s).is_some(), "{} {s}", f.id);
                assert_eq!(f.lengths(s).is_empty(), f.long() != Long::Steps, "{} {s}", f.id);
                if f.long() == Long::Steps { assert!(f.lengths(s).len() > 1 && f.lengths(s).contains(&f.usual_length(s)), "{} {s} {:?}", f.id, f.lengths(s)); }
            }
            assert_eq!(f.make("M7"), None);
        }
    }
    fn known(id: &str) -> bool { crate::materials::material(id).id == id }

    /// The head of a screw has to go into the hole that the program drills for it.
    #[test]
    fn heads_go_into_their_seats() {
        for f in FAMILIES {
            for s in f.sizes() {
                match f.make(s).unwrap() {
                    Make::Sunk { q, sharp, w, s, t } => assert!(sharp <= q.cone && w < sharp && s < w && t < q.cone_deep(sharp, q.d) + 0.5 * q.d, "{}", q.name),
                    Make::Button { q, w, k, flat, r, s, t } => assert!(w <= q.sunk.0 * 1.2 && k < q.d && flat < w && r > k && s < flat && t < k, "{}", q.name),
                    Make::Hex { q, s, k } => assert!(s == q.nut.0 && (0.6..0.75).contains(&(k / q.d)), "{}", q.name),
                    Make::Nut { q, s, h } => assert!(s == q.nut.0 && h <= q.nut.1, "{}", q.name),
                    Make::Washer { d, w, h } => { let q = screw(s).or_else(|| INCHES.iter().find(|q| q.short() == s)).unwrap(); assert!(d > q.d && d <= q.clear + 0.02 && w >= q.washer.0 - 0.01 && h >= q.washer.1 - 0.01, "{}", q.name); }
                    Make::Insert { q, w, h } => { let (hole, deep) = q.insert.unwrap(); assert!(w > hole && w < hole + 1.0 && h < deep, "{}", q.name); }
                    Make::Ring { inner, g, .. } => { let d: f64 = s.parse().unwrap(); assert!(if inner { g > d } else { g < d } && (g - d).abs() < 0.08 * d, "{s}"); }
                    _ => {}
                }
            }
        }
    }

    /// The last two digits of a bearing say how wide its bore is.
    #[test]
    fn a_bearing_is_called_after_its_bore() {
        for (n, [d, w, b]) in BALL {
            assert!(w > d && b < w - d + 1.0, "{n}");
            if n.len() == 4 { let k: f64 = n[2..].parse().unwrap(); assert_eq!(d, [10.0, 12.0, 15.0, 17.0].get(k as usize).copied().unwrap_or(5.0 * k), "{n}"); } else if n.len() == 3 { assert_eq!(d, n[2..].parse::<f64>().unwrap(), "{n}"); }
        }
    }

    /// The areas follow from the weights in the tables of the steel works, which tells whether the radii are right too.
    #[test]
    fn profiles_weigh_what_the_catalogue_says() {
        const PI: f64 = std::f64::consts::PI;
        let beam = |[h, b, s, t, r]: [f64; 5]| (2.0 * b * t + (h - 2.0 * t) * s + (4.0 - PI) * r * r) * 7.85e-3;
        for (l, kg) in [(&IPE, [6.0, 8.1, 10.4, 12.9, 15.8, 18.8, 22.4, 26.2, 30.7, 36.1, 42.2]), (&HEA, [16.7, 19.9, 24.7, 30.4, 35.5, 42.3, 50.5, 60.3, 68.2, 76.4, 88.3])] { for (r, kg) in l.iter().zip(kg) { assert!((beam(r.1) / kg - 1.0).abs() < 0.007, "{} {} {kg}", r.0, beam(r.1)); } }
        for (r, kg) in ANGLE.iter().zip([0.882, 1.12, 1.36, 2.42, 3.77, 5.42, 7.38, 9.63, 15.0]) { let [a, t, r1] = r.1; let is = (t * (2.0 * a - t) + (1.0 - PI / 4.0) * (r1 * r1 - r1 * r1 / 2.0)) * 7.85e-3; assert!((is / kg - 1.0).abs() < 0.007, "{} {is} {kg}", r.0); }
    }

    #[test]
    fn it_is_called_as_it_is_ordered() {
        let n = Norm::new(family("iso4762").unwrap());
        assert_eq!(Part::of_norm(n.clone()).name, "Cap screw M5 × 20, ISO 4762");
        let mut p = Part::of_norm(n);
        let was = p.name.clone();
        if let Does::Norm(n) = &mut p.step_mut(1).unwrap().does { n.size = "M6".into(); n.len = "25".into(); }
        p.name_norm(&was);
        assert_eq!(p.name, "Cap screw M6 × 25, ISO 4762");
        let b = |id: &str| Part::of_norm(Norm::new(family(id).unwrap()));
        assert_eq!([b("ball").name, b("iso4032").name, b("slots").name, b("ipe").name, b("iso8734").name], ["Ball bearing 608, ISO 15", "Hex nut M5, ISO 4032", "Slot profile 20 × 20 × 200", "IPE 100 × 200, EN 10365 IPE", "Dowel pin ⌀4 × 16, ISO 8734"]);
        let lock = b("din985");
        assert_eq!([0, 1].map(|piece| lock.material_of(Body { step: 1, piece }).to_string()), ["steel", "pa6"]);
        assert_eq!(lock.norm_name(Body { step: 1, piece: 1 }), Some("Nylon ring".into()));
    }

    #[test]
    fn inches_are_written_as_on_the_box() {
        assert_eq!([3.175, 19.05, 31.75, 50.8].map(in_inches).map(Option::unwrap), ["1/8 in", "3/4 in", "1 1/4 in", "2 in"]);
        assert_eq!(in_inches(20.0), None);
        let b = |id: &str| Part::of_norm(Norm::new(family(id).unwrap())).name;
        assert_eq!([b("b18.3"), b("b18.3f"), b("b18.2.2"), b("b18.21.1")], ["Inch cap screw 1/4-20 UNC × 1 in, ASME B18.3", "Inch flat head screw 1/4-20 UNC × 1 in, ASME B18.3", "Inch hex nut 1/4-20 UNC, ASME B18.2.2", "Inch washer 1/4, ASME B18.21.1 type A"]);
        for f in FAMILIES { if let Some(t) = f.twin() { assert!(t.group == f.group && t.is_inch() != f.is_inch(), "{}", f.id); } }
        let q = screw("1/4-28 UNF").unwrap();
        assert_eq!(["b18.3", "b18.21.1", "iso4762"].map(|f| family(f).unwrap().size_of(q)), [Some("1/4-28 UNF"), Some("1/4"), None]);
    }

    #[test]
    fn lengths_are_those_of_the_shop() {
        let f = family("iso4762").unwrap();
        assert_eq!(f.lengths("M3").first(), Some(&5.0));
        assert_eq!(f.lengths("M3").last(), Some(&30.0));
        assert_eq!(f.length_from("M5", 17.2), Some(20.0));
        assert_eq!(f.length_from("M5", 1.0), Some(8.0));
        assert_eq!(f.length_from("M5", 900.0), None);
    }
}
