//! What plastic parts need: bosses for screws, hooks that snap, lips, hinges of a thin film, vents and feet. Every size follows from the
//! wall, the material and the way the part is made, by the usual rules and the formulas of the textbook. Only what somebody has typed is kept
//! in the file; all other sizes follow when the part changes.
//!
//! From where: hooks, strains and friction from "Snap-Fit Joints for Plastics" (Bayer, English and German edition); bosses from TR Fastenings
//! (Plas-Tech) and the usual rules of moulders; inserts from the table of screws. For prints the strain is halved, as layers part sooner than
//! they stretch (Formlabs): a rule of thumb and no measured value.
use ecad_say::{Said, say, word};
use crate::materials::{Care, Group, Material, material};
use crate::names::{Body, Edge, Face, Side};
use crate::steps::{Kind, Num, On, Spot};
use crate::tables::{SCREWS, Screw, screw};
use crate::{choice, record};

const NO_FACE: Face = Face { comp: 0, step: 0, copy: 0, side: Side::Piece(0), near: [0.0; 3] };
const NOWHERE: Edge = Edge { a: NO_FACE, b: NO_FACE, near: [0.0; 3] };

choice! { pub enum What { Boss = "boss", Snap = "snap", Lip = "lip", Hinge = "hinge", Vent = "vent", Foot = "foot" } }
choice! { /** How the part is made. */ pub enum Way { Printed = "printed", Moulded = "moulded" } }
choice! { /** What holds the screw: a brass insert that is melted in, or the plastic itself. */ pub enum Hold { Insert = "insert", Direct = "direct" } }
choice! { /** Where a hook takes hold: in a pocket, or in a hole right through the wall. */ pub enum Catch { Auto = "auto", Pocket = "pocket", Window = "window" } }
choice! { pub enum Holes { Slot = "slot", Round = "round", Hex = "hex" } }

record! { /** An edge, and how far from its middle. */ pub struct Seat { pub edge: Edge = NOWHERE, pub along: Num = Num::from(0.0) } }
record! { /** A size that somebody has typed. */ pub struct Own { pub of: String = String::new(), pub to: Num = Num::from(0.0) } }
record! {
    pub struct Plastic {
        pub what: What = What::Boss,
        pub way: Way = Way::Printed,
        /// The face it stands on.
        pub on: On = On::Top,
        pub spots: Vec<Spot> = vec![],
        /// The edges with a hook.
        pub seats: Vec<Seat> = vec![],
        /// The other half. None: the body that lies against it is found.
        pub with: Option<Body> = None,
        pub sizes: Vec<Own> = vec![],
        pub screw: String = "M3".into(),
        pub hold: Hold = Hold::Insert,
        /// The fitting shape is made in the other half too.
        pub mate: bool = true,
        /// The hook lets go again when it is pulled.
        pub opens: bool = false,
        pub catch: Catch = Catch::Auto,
        /// The hooks stand on the other half; the lip is the outer part of the wall.
        pub flip: bool = false,
        pub holes: Holes = Holes::Slot,
        /// Seats for feet that are stuck on, in place of feet.
        pub pit: bool = false,
    }
}

/// Every size there is.
const KEYS: [&str; 26] = ["d", "bore", "deep", "h", "n", "rib", "reach", "lean", "gap", "clamp", "w", "l", "t", "y", "lead", "back", "off", "shadow", "film", "land", "dip", "angle", "turn", "s", "bar", "edge"];
/// The name of a size as the program knows it. Nothing for one that a newer program has written.
pub fn key(k: &str) -> &'static str { KEYS.into_iter().find(|q| *q == k).unwrap_or("") }

impl Plastic {
    pub fn new(what: What) -> Self { Self { what, ..Self::default() } }
    /// Its sizes, those that matter most first. The second list is for who wants to know everything.
    pub fn keys(&self) -> (&'static [&'static str], &'static [&'static str]) {
        match self.what {
            What::Boss => (&["h", "d", "n"], &["bore", "deep", "rib", "reach", "lean", "clamp", "gap"]),
            What::Snap => (&["y", "w", "l", "t"], &["gap", "off", "lead", "back"]),
            What::Lip => (&["h", "t", "gap"], &["lean", "shadow"]),
            What::Hinge => (&["film", "land"], &["angle", "turn", "dip"]),
            What::Vent => (&["w", "l", "s", "bar"], &["edge", "turn"]),
            What::Foot => if self.pit { (&["n", "d", "deep"], &["edge"]) } else { (&["n", "d", "h"], &["edge"]) },
        }
    }
    pub fn has(&self, k: &str) -> bool { let (a, b) = self.keys(); a.contains(&k) || b.contains(&k) }
    pub fn own(&self, k: &str) -> Option<&Num> { self.sizes.iter().find(|s| s.of == k).map(|s| &s.to) }
    pub fn free(&mut self, k: &str) { self.sizes.retain(|s| s.of != k); }
    pub fn name(&self) -> &'static str { match self.what { What::Boss => word!("Screw boss"), What::Snap => word!("Snap hooks"), What::Lip => word!("Lip and groove"), What::Hinge => word!("Living hinge"), What::Vent => word!("Vent"), What::Foot => word!("Feet") } }
    pub fn icon(&self) -> &'static str { match self.what { What::Boss => "boss", What::Snap => "snapfit", What::Lip => "lip", What::Hinge => "livinghinge", What::Vent => "vent", What::Foot => "feet" } }
    /// What it works on: a face, or edges.
    pub fn on_edges(&self) -> bool { self.what == What::Snap }
    pub fn at_spots(&self) -> bool { matches!(self.what, What::Boss | What::Hinge | What::Vent) }
    pub fn about(&self, k: &str) -> (Said, &'static str, Kind) {
        use Kind::*;
        let foot = self.what == What::Foot;
        match (k, &self.what) {
            ("d", _) => (if foot { say!("Width") } else { say!("Outside") }, "⌀", Length),
            ("bore", _) => (say!("Hole"), "⌀", Length),
            ("deep", _) => (if foot { say!("Depth") } else { say!("Hole depth") }, "", Length),
            ("n", _) => (if foot { say!("How many") } else { say!("Ribs") }, "", Count),
            ("rib", _) => (say!("Rib thickness"), "", Length),
            ("reach", _) => (say!("Rib length"), "", Length),
            ("lean", _) => (say!("Draft"), "", Angle),
            ("clamp", _) => (say!("Plastic under the screw head"), "", Length),
            ("gap", _) => (say!("Gap"), "", Length),
            ("w", What::Vent) | ("w", What::Snap) => (say!("Width"), "", Length),
            ("l", What::Snap) => (say!("Arm length"), "", Length),
            ("t", What::Snap) => (say!("Arm thickness"), "", Length),
            ("t", _) => (say!("Lip thickness"), "", Length),
            ("y", _) => (say!("Hook depth"), "", Length),
            ("lead", _) => (say!("Slope to push in"), "", Angle),
            ("back", _) => (say!("Slope to pull out"), "", Angle),
            ("off", _) => (say!("Away from the wall"), "", Length),
            ("shadow", _) => (say!("Shadow gap outside"), "", Length),
            ("film", _) => (say!("Film thickness"), "", Length),
            ("land", _) => (say!("Film width"), "", Length),
            ("dip", _) => (say!("Recess on the other side"), "", Length),
            ("angle", _) => (say!("Folds by"), "", Angle),
            ("turn", _) => (say!("Direction"), "", Angle),
            ("s", _) => (if self.holes == Holes::Slot { say!("Slot width") } else { say!("Hole width") }, "", Length),
            ("bar", _) => (say!("Bar between"), "", Length),
            ("edge", _) => (say!("From the edge"), "", Length),
            ("l", _) => (say!("Height"), "", Length),
            ("x", _) => (Said::same("X"), "", Length),
            ("along", _) => (say!("From the middle"), "", Length),
            ("h", _) => (say!("Height"), "", Length),
            _ => (Said::same("Y"), "", Length),
        }
    }
}

/// What is known of a plastic for this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    pub is: &'static Material,
    /// The part is made of something else or of nothing yet, so this is what it is counted as.
    pub guessed: bool,
    /// How far it may be stretched once, as a part of its length.
    pub most: f64,
    /// Friction on itself.
    pub rub: f64,
    /// A thin film of it bends thousands of times.
    pub hinges: bool,
}
pub fn stuff(id: &str, way: &Way) -> Stuff {
    let was = material(id);
    let plastic = |m: &Material| matches!(m.group, Group::Printed | Group::Plastic);
    let guessed = !plastic(was);
    let is = if guessed { material(if *way == Way::Printed { "petg" } else { "absm" }) } else { was };
    // moulded, once; the names of own materials are those they were made from
    let (most, rub) = match is.like.unwrap_or(is.id) {
        "hdpe" => (0.08, 0.5), "pp" => (0.06, 0.45), "pom" => (0.06, 0.4), "pa6" => (0.04, 0.5), "pa12" => (0.04, 0.5), "pcm" | "pc" => (0.04, 0.6),
        "absm" | "abs" | "asa" => (0.025, 0.65), "pvc" => (0.02, 0.6), "petg" => (0.03, 0.5), "pla" => (0.014, 0.5), "resin" => (0.03, 0.5), "peek" => (0.03, 0.4), "pmma" => (0.015, 0.65), "ptfe" => (0.06, 0.2),
        "tpu" => (0.2, 0.6), "silicone" => (0.4, 0.8),
        // about seven tenths of where it begins to stay bent
        _ => ((0.7 * is.yields / is.stiffness).clamp(0.005, 0.1), 0.5),
    };
    // printed standing up, its layers part before it has stretched as far
    let printed = is.group == Group::Printed || *way == Way::Printed;
    let hinges = matches!(is.id, "pp" | "hdpe" | "tpu" | "silicone");
    Stuff { is, guessed, most: if printed && is.care != Care::Soft { most / 2.0 } else { most }, rub, hinges }
}

// ---- the textbook ----

/// How far the end of an arm goes that gets thinner to one half, when its root is stretched by `e`.
pub fn bends(e: f64, l: f64, t: f64) -> f64 { 1.09 * e * l * l / t }
/// How far its root is stretched when the end goes by `y`.
pub fn strain(y: f64, l: f64, t: f64) -> f64 { y * t / (1.09 * l * l) }
/// The force across it that this takes, N.
pub fn across(w: f64, t: f64, l: f64, e: f64, stiff: f64) -> f64 { w * t * t / 6.0 * stiff * e / l }
/// How many times that force it takes to push it over a slope, both in the direction of the push. Nothing where it locks.
pub fn slope(rub: f64, degrees: f64) -> Option<f64> { let t = degrees.to_radians().tan(); (degrees < 89.0 && rub * t < 0.98).then(|| (rub + t) / (1.0 - rub * t)) }
/// The stiffness that counts when it is stretched this far: plastics give way more and more. Set by the 1815 N/mm² that Bayer names for
/// polycarbonate at 2 %, and never more stress than it stands.
pub fn secant(m: &Material, e: f64) -> f64 { if e <= 0.0 { m.stiffness } else { (m.stiffness / (1.0 + 10.6 * e)).min(m.yields / e) } }
/// How far the outside of a film is stretched that folds by an angle over its width.
pub fn folds(film: f64, land: f64, degrees: f64) -> f64 { film * degrees.to_radians() / (2.0 * land) }

fn half(v: f64) -> f64 { (v * 2.0).ceil() / 2.0 }
fn tenth(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
/// What somebody has typed.
pub type Typed<'a> = &'a dyn Fn(&str) -> Option<f64>;

/// What a hook finds where it should stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// The wall it stands on, and the wall it takes hold in.
    pub wall: f64, pub other: f64,
    /// How high the other half is inside, and from what height on its wall is whole.
    pub up: f64, pub from: f64,
    /// How long the edge is.
    pub long: f64,
    /// It stands on a flat plate, not on a wall.
    pub plate: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Hook {
    pub w: f64, pub l: f64, pub t: f64, pub y: f64, pub lead: f64, pub back: f64, pub gap: f64, pub off: f64,
    /// The round at its root.
    pub r: f64,
    /// How high over the plane between the halves its hook begins, where it leaves the arm, and how high it ends.
    pub hold: f64, pub top: f64,
    /// A hole right through the wall.
    pub window: bool,
    /// Its root is stretched by this much, and may be stretched by this much.
    pub strain: f64, pub most: f64,
    /// What it takes to push it in and to pull it out, N. It breaks before it comes out where there is none.
    pub push: f64, pub pull: Option<f64>,
}
/// How much of a permissible strain is used where the size is chosen.
const USED: f64 = 0.8;
/// The flat piece at the tip of a hook.
pub const TIP: f64 = 0.4;
/// So much of a wall stays behind a pocket.
pub const BEHIND: f64 = 0.8;

/// The best hook for a place. `Err`: how high the other half would have to be.
pub fn hook(p: &Plastic, own: Typed, s: &Stuff, room: &Room) -> Result<Hook, f64> {
    let printed = p.way == Way::Printed;
    let gap = own("gap").unwrap_or(if printed { 0.2 } else { 0.1 });
    let most = s.most * if p.opens { 0.6 } else { 1.0 };
    let least = if printed { 1.2 } else { 0.8 };
    let thin = room.wall.min(6.0);
    let mut t = own("t").unwrap_or_else(|| tenth((0.6 * thin).clamp(least, 3.0)));
    let deep = tenth((0.4 * room.other).clamp(0.5, 2.0));
    let left = room.other - gap - BEHIND;
    // a pocket if there is wall enough for one that holds
    let window = match p.catch { Catch::Window => true, Catch::Pocket => false, Catch::Auto => own("y").unwrap_or(0.5) > left + 1e-9 };
    let mut y = own("y").unwrap_or(if window { deep } else { deep.min((left * 20.0).floor() / 20.0).max(0.3) });
    let lead = own("lead").unwrap_or(30.0);
    let back = own("back").unwrap_or(if p.opens { 45.0 } else { 90.0 });
    let slant = |x: f64| if back < 89.0 { x / back.to_radians().tan() } else { 0.0 };
    let land = (0.6 * room.other).max(1.0);
    let mut l = own("l").unwrap_or(0.0);
    let (mut off, mut r) = (0.0, 0.0);
    // the round at the root depends on how thick it is, and that on how long it may be
    for _ in 0..4 {
        off = own("off").unwrap_or(tenth(gap + 0.5 * t));
        r = (off - gap).max(0.0);
        let start = if room.plate { r } else { 0.0 };
        let nose = slant(off + y) + TIP + (off + y) / lead.to_radians().tan();
        let (lo, hi) = (room.from + land + gap - slant(off) - start, room.up - gap - nose - start);
        if own("l").is_none() {
            if hi < lo.min(3.0) || hi < lo - 1e-6 && hi < room.from + 0.6 + gap { return Err(lo + gap + nose + start); }
            let need = (y * t / (1.09 * most * USED)).sqrt();
            l = half(need.max(lo)).min((hi * 10.0).floor() / 10.0);
        }
        if own("t").is_none() && strain(y, l, t) > most * USED { t = tenth((bends(most * USED, l, 1.0) / y).max(least)).min(t); }
        if own("y").is_none() && strain(y, l, t) > most * USED { y = ((bends(most * USED, l, t) * 20.0).floor() / 20.0).clamp(0.3, y); }
    }
    let start = if room.plate { r } else { 0.0 };
    let hold = l + start;
    let w = own("w").unwrap_or_else(|| half((4.0 * t).max(5.0)).min((room.long - 1.0).max(2.0)));
    let e = strain(y, l, t);
    let force = across(w, t, l, e, secant(s.is, e));
    Ok(Hook { w, l, t, y, lead, back, gap, off, r, hold, top: hold + slant(off + y) + TIP + (off + y) / lead.to_radians().tan(), window, strain: e, most, push: force * slope(s.rub, lead).unwrap_or(f64::INFINITY), pull: slope(s.rub, back).map(|k| k * force) })
}

/// What holds a screw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boss { pub d: f64, pub bore: f64, pub deep: f64, pub h: f64, pub n: u32, pub rib: f64, pub reach: f64, pub lean: f64, pub gap: f64, pub clamp: f64, pub screw: &'static Screw, /** How deep the screw has to hold. */ pub grip: f64 }
/// `high`: how far it is to the plane between the halves, if there is another half. `Err` says what does not work.
pub fn boss(p: &Plastic, own: Typed, wall: f64, high: Option<f64>) -> Result<Boss, String> {
    let q = screw(&p.screw).ok_or_else(|| say!("There is no screw {} in the table, only {}", p.screw, SCREWS.map(|s| s.name).join(", ")))?;
    let printed = p.way == Way::Printed;
    let (bore, grip) = match p.hold {
        Hold::Insert => q.insert.ok_or_else(|| say!("There is no melt-in insert for {} in the table", q.name))?,
        Hold::Direct => (((if printed { 0.85 } else { 0.8 }) * q.d * 20.0).round() / 20.0, 2.0 * q.d),
    };
    let bore = own("bore").unwrap_or(bore);
    let skin = match p.hold { Hold::Insert => 1.6f64.max(0.3 * bore), Hold::Direct => (if printed { 1.6f64 } else { 1.0 }).max((2.0 * q.d - bore) / 2.0) };
    let d = own("d").unwrap_or_else(|| half(bore + 2.0 * skin));
    let gap = own("gap").unwrap_or(0.1);
    let h = own("h").unwrap_or_else(|| high.map_or(half((grip + 1.0).max(1.5 * d)), |h| h - gap));
    let deep = own("deep").unwrap_or(if printed { h.min(grip + 1.0) } else { h });
    let lean = own("lean").unwrap_or(if printed { 0.0 } else { 0.5 });
    Ok(Boss {
        d, bore, deep, h, lean, gap, screw: q, grip,
        n: own("n").unwrap_or(if h > 0.8 * d { 4.0 } else { 0.0 }).round().clamp(0.0, 12.0) as u32,
        rib: own("rib").unwrap_or(tenth(if printed { (0.6 * wall).max(1.2) } else { 0.6 * wall })),
        reach: own("reach").unwrap_or(half(0.4 * d)),
        clamp: own("clamp").unwrap_or(tenth(wall.max(0.8 * q.d))),
    })
}
/// The lengths that screws are sold in.
const LONG: [f64; 19] = [4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 70.0];
/// The shortest screw that holds by `least`, else the longest that does not touch the ground of its hole.
pub fn screw_for(clamp: f64, deep: f64, least: f64) -> Option<f64> {
    let fits = |l: &f64| *l <= clamp + deep - 0.3 && *l > clamp + 1.0;
    LONG.into_iter().find(|l| fits(l) && *l >= clamp + least).or_else(|| LONG.into_iter().rev().find(fits))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lip { pub t: f64, pub h: f64, pub gap: f64, pub lean: f64, pub shadow: f64 }
pub fn lip(p: &Plastic, own: Typed, wall: f64) -> Lip {
    let printed = p.way == Way::Printed;
    let gap = own("gap").unwrap_or(if printed { 0.2 } else { 0.1 });
    Lip { gap, t: own("t").unwrap_or((wall - gap) / 2.0), h: own("h").unwrap_or(half((0.75 * wall).clamp(1.5, 4.0))), lean: own("lean").unwrap_or(if printed { 0.0 } else { 1.0 }), shadow: own("shadow").unwrap_or(0.0) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hinge { pub film: f64, pub land: f64, pub dip: f64, pub angle: f64, pub strain: f64 }
pub fn hinge(p: &Plastic, own: Typed, s: &Stuff) -> Hinge {
    let printed = p.way == Way::Printed;
    let soft = s.is.care == Care::Soft;
    let film = own("film").unwrap_or(if soft { 0.8 } else if printed { 0.4 } else { 0.3 });
    let angle = own("angle").unwrap_or(180.0);
    // a film of PP is drawn out when it is folded first, and lasts because of that; all others must not be stretched too far
    let land = own("land").unwrap_or_else(|| if s.hinges && !soft { 1.5f64.max(5.0 * film) } else { half((film * angle.to_radians() / (2.0 * s.most)).clamp(1.5, 12.0)) });
    Hinge { film, land, angle, dip: own("dip").unwrap_or(0.0), strain: folds(film, land, angle) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vent { pub w: f64, pub l: f64, pub s: f64, pub bar: f64, pub edge: f64, pub turn: f64 }
/// `face`: how large the face is, `wall`: how thick.
pub fn vent(p: &Plastic, own: Typed, face: (f64, f64), wall: f64) -> Vent {
    let s = own("s").unwrap_or(match p.holes { Holes::Slot => 2.0, Holes::Round => 3.0, Holes::Hex => 5.0 });
    let edge = own("edge").unwrap_or(half((1.5 * wall).clamp(2.0, 6.0)));
    let part = |v: f64| half((0.6 * v).min(60.0).max(3.0 * s));
    Vent { s, edge, w: own("w").unwrap_or(part(face.0)), l: own("l").unwrap_or(part(face.1)), bar: own("bar").unwrap_or(half(wall.max(if p.holes == Holes::Slot { s } else { 1.2 }).min(4.0))), turn: own("turn").unwrap_or(0.0) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot { pub n: u32, pub d: f64, pub h: f64, pub deep: f64, pub edge: f64 }
pub fn foot(own: Typed, face: (f64, f64), wall: f64) -> Foot {
    let small = face.0.min(face.1);
    let d = own("d").unwrap_or(half((0.15 * small).clamp(4.0, 10.0)));
    Foot { d, n: own("n").unwrap_or(4.0).round().clamp(1.0, 12.0) as u32, h: own("h").unwrap_or(2.0), deep: own("deep").unwrap_or(tenth(0.8f64.min(0.4 * wall))), edge: own("edge").unwrap_or(half((0.05 * small).clamp(1.0, 5.0))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64, by: f64) { assert!((a - b).abs() <= by * b.abs(), "{a} instead of {b}"); }
    fn none(_: &str) -> Option<f64> { None }

    /// Calculation example I of the guide: polycarbonate, 19 long, 9.5 wide, 2.4 deep, 30 degrees, half of the permissible 4 %.
    #[test]
    fn a_hook_is_the_one_of_the_textbook() {
        let t = 1.09 * 0.02 * 19.0 * 19.0 / 2.4;
        near(t, 3.28, 0.002);
        near(strain(2.4, 19.0, 3.28), 0.02, 0.005);
        near(bends(0.02, 19.0, 3.28), 2.4, 0.005);
        near(secant(material("pcm"), 0.02), 1815.0, 0.001);
        let p = across(9.5, 3.28, 19.0, 0.02, 1815.0);
        near(p, 32.5, 0.005);
        near(slope(0.6, 30.0).unwrap(), 1.8, 0.005);
        near(p * slope(0.6, 30.0).unwrap(), 58.5, 0.01);
        assert_eq!(slope(0.6, 90.0), None);
        assert_eq!(slope(0.6, 65.0), None);
    }

    #[test]
    fn the_strain_that_is_allowed() {
        let m = |id, way| stuff(id, &way);
        assert_eq!([m("pcm", Way::Moulded).most, m("pp", Way::Moulded).most, m("absm", Way::Moulded).most, m("pom", Way::Moulded).most], [0.04, 0.06, 0.025, 0.06]);
        assert_eq!(m("abs", Way::Printed).most, 0.0125);
        // aluminium has no hooks, so it is counted as a plastic, and that is said
        let s = m("al6061", Way::Printed);
        assert!(s.guessed && s.is.id == "petg");
        assert!(!m("pla", Way::Printed).guessed);
    }

    #[test]
    fn hooks_stay_within_what_the_plastic_stands() {
        for id in ["petg", "pla", "abs", "asa", "pa12", "pc", "pp", "absm", "pcm", "pom"] {
            for wall in [1.5, 2.0, 2.5, 3.0, 4.0] { for up in [12.0, 18.0, 30.0] { for opens in [false, true] { for plate in [false, true] {
                let way = if material(id).group == Group::Printed { Way::Printed } else { Way::Moulded };
                let p = Plastic { what: What::Snap, opens, way, ..Default::default() };
                let s = stuff(id, &p.way);
                let r = Room { wall, other: wall, up, from: 0.75 * wall + 0.2, long: 40.0, plate };
                let Ok(h) = hook(&p, &none, &s, &r) else { assert!(up < 15.0, "{id} {wall} {up}"); continue };
                assert!(h.top <= up + 1e-9, "{id} {wall} {up}: {h:?}");
                assert!(h.y >= 0.3 && h.t >= 0.8 && h.off >= h.gap && h.w >= 5.0, "{h:?}");
                assert!(h.window || h.y + h.gap + BEHIND <= wall + 1e-9, "{h:?}");
                assert_eq!(h.pull.is_some(), opens);
                // it only asks for more than the plastic stands where nothing smaller can be made
                if h.strain > h.most { assert!(h.y <= 0.31, "{id} {wall} {up} {opens}: {h:?}"); }
            } } } }
        }
        // no room at all
        let p = Plastic { what: What::Snap, ..Default::default() };
        assert!(hook(&p, &none, &stuff("petg", &p.way), &Room { wall: 2.0, other: 2.0, up: 3.0, from: 1.7, long: 40.0, plate: false }).is_err());
        // what somebody typed stays
        let own = |k: &str| match k { "y" => Some(1.0), "t" => Some(1.5), "l" => Some(10.0), "w" => Some(7.0), _ => None };
        let h = hook(&p, &own, &stuff("petg", &p.way), &Room { wall: 2.0, other: 2.0, up: 20.0, from: 1.7, long: 40.0, plate: false }).unwrap();
        assert_eq!((h.y, h.t, h.l, h.w), (1.0, 1.5, 10.0, 7.0));
        near(h.strain, 1.0 * 1.5 / (1.09 * 100.0), 1e-9);
    }

    #[test]
    fn a_boss_follows_its_screw() {
        let p = Plastic { hold: Hold::Direct, way: Way::Moulded, ..Default::default() };
        let b = boss(&p, &none, 2.0, Some(12.0)).unwrap();
        assert_eq!((b.bore, b.d, b.h, b.grip, b.n), (2.4, 6.0, 11.9, 6.0, 4));
        let b = boss(&Plastic::default(), &none, 2.0, None).unwrap();
        assert_eq!((b.bore, b.d), (4.0, 7.5));
        assert!(b.h >= b.grip + 1.0);
        assert!(boss(&Plastic { screw: "M12".into(), ..Default::default() }, &none, 2.0, None).unwrap_err().contains("insert"));
        assert_eq!(screw_for(3.0, 7.7, 5.0), Some(8.0));
        assert_eq!(screw_for(3.0, 15.0, 6.0), Some(10.0));
        assert_eq!(screw_for(3.0, 5.0, 8.0), Some(6.0));
        assert_eq!(screw_for(1.0, 1.0, 1.0), None);
    }

    #[test]
    fn a_film_of_the_right_plastic_lasts() {
        let p = Plastic { what: What::Hinge, way: Way::Moulded, ..Default::default() };
        let h = hinge(&p, &none, &stuff("pp", &p.way));
        assert_eq!((h.film, h.land), (0.3, 1.5));
        near(folds(0.3, 1.5, 180.0), 0.314, 0.001);
        // of ABS it has to be much wider
        let s = stuff("absm", &p.way);
        let h = hinge(&p, &none, &s);
        assert!(!s.hinges && h.land > 11.0, "{h:?}");
    }

    #[test]
    fn every_size_has_a_name() {
        for what in [What::Boss, What::Snap, What::Lip, What::Hinge, What::Vent, What::Foot] {
            for pit in [false, true] {
                let p = Plastic { pit, ..Plastic::new(what.clone()) };
                let (a, b) = p.keys();
                let names: Vec<_> = a.iter().chain(b).map(|k| { assert_eq!(key(k), *k); p.about(k).0 }).collect();
                for (i, n) in names.iter().enumerate() { assert!(!names[..i].contains(n) && *n != "Y", "{} twice", n.english()); }
            }
        }
        assert_eq!(key("nonsense"), "");
    }
}
