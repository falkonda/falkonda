//! What things are made of: the weight, strength and warmth of materials, what each looks like by itself, and which finishes really exist for
//! it. A material is written by its id. One of the user's own carries its numbers in the id, so that a file has all it needs with it.
use ecad_say::{Said, Word, code, plain, say, word};
use crate::pic::{Coat, Skin, Tint, Wear, hex, rgb};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Kinds of materials, for the list of them and for the finishes that go with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group { Aluminium, Steel, Stainless, Iron, Copper, Titanium, Other, Printed, Plastic, Glass, Wood, Board }
impl Group {
    pub const ALL: [Group; 12] = [Group::Aluminium, Group::Steel, Group::Stainless, Group::Iron, Group::Copper, Group::Titanium, Group::Other, Group::Printed, Group::Plastic, Group::Glass, Group::Wood, Group::Board];
    pub fn name(self) -> &'static str {
        match self { Group::Aluminium => word!("Aluminium"), Group::Steel => word!("Steel"), Group::Stainless => word!("Stainless steel"), Group::Iron => word!("Cast iron"), Group::Copper => word!("Copper, brass, bronze"), Group::Titanium => word!("Titanium"), Group::Other => word!("Other metals"), Group::Printed => word!("3D printed"), Group::Plastic => word!("Plastic and rubber"), Group::Glass => word!("Glass and carbon"), Group::Wood => word!("Wood"), Group::Board => word!("Circuit board") }
    }
    pub fn metal(self) -> bool { matches!(self, Group::Aluminium | Group::Steel | Group::Stainless | Group::Iron | Group::Copper | Group::Titanium | Group::Other) }
}

/// What the numbers of a material leave out where its strength is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care { None, /** Weaker between the layers. */ Prints, /** Breaks without bending first. */ Brittle, /** Stronger along its fibres than across. */ Grain, /** Bends so far that the numbers for small bends no longer fit. */ Soft }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub id: &'static str,
    pub name: &'static str,
    pub group: Group,
    /// Grams in a cubic centimetre.
    pub density: f64,
    /// Newtons on a square millimetre, for one times its length.
    pub stiffness: f64,
    /// How much thinner it gets when it is pulled longer.
    pub poisson: f64,
    /// Newtons on a square millimetre until it stays bent, or until it breaks where it doesn't bend first.
    pub yields: f64,
    /// How well it leads heat, W/(m K), and how much it grows, millionths of its length for one degree.
    pub leads: f64,
    pub grows: f64,
    /// Joules that make a gram one degree warmer.
    pub stores: f64,
    /// From this temperature on, °C, it is noticeably weaker than when it is cold.
    pub softens: f64,
    /// How much warmth its blank surface gives off by shining, against a black one.
    pub shines: f64,
    pub care: Care,
    /// What it looks like while nobody has said anything else.
    pub look: Wear,
    /// The material that lends it its strength and the numbers that the file it came from does not have.
    pub like: Option<&'static str>,
}

const fn coat(skin: Skin) -> Wear { Wear::Coat(Coat { skin, tint: Tint::Orange }) }
const fn dyed(skin: Skin, tint: Tint) -> Wear { Wear::Coat(Coat { skin, tint }) }
/// Name, density, stiffness, poisson, yields, leads, grows, stores, softens, shines.
type Row = (&'static str, &'static str, [f64; 9]);
const fn of(group: Group, care: Care, look: Wear, (id, name, n): Row) -> Material { Material { id, name, group, density: n[0], stiffness: n[1], poisson: n[2], yields: n[3], leads: n[4], grows: n[5], stores: n[6], softens: n[7], shines: n[8], care, look, like: None } }

/// Looked up on 28 and 30 December 2026: MakeItFrom, EN 1993-1-2 and EN 1563, the data sheets of Swiss Steel (1.4301), Nolte and Direct
/// Plastics (PETG), Xometry and Formlabs (PA12, resin), Polymaker, BASF and UltiMaker (other prints), Ensinger (plastics to machine),
/// Special Metals (Inconel), the Wood Handbook (wood). Plastics yield where their sheet says so, else it is their strength at the end.
/// Not from a sheet but the usual values: the thinning, and the warmth of prints, wood and carbon. `softens` and `shines` are careful choices
/// of ours. Metals are in the state that their name says, copper and bronze soft, titanium and 316L annealed.
#[rustfmt::skip]
pub const MATERIALS: [Material; 53] = {
    use Group::*;
    const ALU: Wear = coat(Skin::Blasted);
    const STEEL: Wear = coat(Skin::Steel);
    const WHITE: Wear = dyed(Skin::Printed, Tint::White);
    const PLAIN: Wear = dyed(Skin::Matte, Tint::White);
    const N: Care = Care::None;
    [
    of(Aluminium, N, ALU, ("al6061", word!("Aluminium 6061-T6"),      [2.70, 69e3, 0.33, 276.0, 167.0, 23.6, 0.896, 100.0, 0.1])),
    of(Aluminium, N, ALU, ("al7075", word!("Aluminium 7075-T6"),      [2.81, 71.7e3, 0.33, 503.0, 130.0, 23.4, 0.96, 100.0, 0.1])),
    of(Aluminium, N, ALU, ("al6082", word!("Aluminium 6082-T6"),      [2.70, 69e3, 0.33, 270.0, 160.0, 23.0, 0.90, 100.0, 0.1])),
    of(Aluminium, N, ALU, ("al5083", word!("Aluminium 5083-H111"),    [2.66, 68e3, 0.33, 150.0, 120.0, 24.0, 0.90, 65.0, 0.1])),
    of(Aluminium, N, ALU, ("al2024", word!("Aluminium 2024-T3"),      [2.78, 71e3, 0.33, 320.0, 120.0, 23.0, 0.88, 100.0, 0.1])),
    of(Aluminium, N, ALU, ("a380", word!("Aluminium A380, die cast"), [2.68, 73e3, 0.33, 160.0, 96.0, 22.0, 0.87, 100.0, 0.1])),
    of(Steel, N, STEEL, ("steel", word!("Steel S355"),                [7.85, 210e3, 0.3, 355.0, 53.0, 12.0, 0.44, 200.0, 0.3])),
    of(Steel, N, STEEL, ("s235", word!("Steel S235"),                 [7.85, 210e3, 0.3, 235.0, 49.0, 12.0, 0.47, 200.0, 0.3])),
    of(Steel, N, STEEL, ("c45", word!("Steel C45"),                   [7.85, 210e3, 0.3, 310.0, 48.0, 12.0, 0.47, 200.0, 0.3])),
    of(Steel, N, STEEL, ("42crmo4", word!("Steel 42CrMo4, hardened"), [7.85, 210e3, 0.29, 760.0, 46.0, 13.0, 0.47, 200.0, 0.3])),
    of(Stainless, N, STEEL, ("inox", word!("Stainless 304"),          [8.0, 193e3, 0.29, 215.0, 15.0, 16.0, 0.5, 60.0, 0.3])),
    of(Stainless, N, STEEL, ("316l", word!("Stainless 316L"),         [8.0, 200e3, 0.28, 190.0, 15.0, 16.0, 0.47, 60.0, 0.3])),
    of(Stainless, N, STEEL, ("430", word!("Stainless 430"),           [7.70, 200e3, 0.28, 260.0, 25.0, 10.0, 0.48, 200.0, 0.3])),
    of(Stainless, N, STEEL, ("17-4", word!("Stainless 17-4 PH, H900"), [7.75, 190e3, 0.28, 1250.0, 17.0, 11.0, 0.48, 250.0, 0.3])),
    of(Iron, Care::Brittle, coat(Skin::Iron), ("iron", word!("Cast iron GJL-250"), [7.2, 110e3, 0.26, 250.0, 46.0, 11.0, 0.49, 200.0, 0.6])),
    of(Iron, N, coat(Skin::Iron), ("gjs400", word!("Ductile iron GJS-400"), [7.1, 169e3, 0.275, 250.0, 36.0, 12.5, 0.515, 200.0, 0.6])),
    of(Copper, N, coat(Skin::Brass), ("brass", word!("Brass CW603N"),  [8.49, 100e3, 0.31, 140.0, 120.0, 21.0, 0.38, 100.0, 0.1])),
    of(Copper, N, coat(Skin::Copper), ("copper", word!("Copper"),      [8.94, 120e3, 0.34, 69.0, 390.0, 17.0, 0.39, 100.0, 0.1])),
    of(Copper, N, coat(Skin::Bronze), ("bronze", word!("Bronze CW451K"), [8.86, 110e3, 0.34, 130.0, 77.0, 18.0, 0.38, 100.0, 0.1])),
    of(Titanium, N, coat(Skin::Titanium), ("ti2", word!("Titanium grade 2"), [4.51, 110e3, 0.32, 360.0, 22.0, 9.0, 0.54, 100.0, 0.2])),
    of(Titanium, N, coat(Skin::Titanium), ("ti64", word!("Titanium Ti-6Al-4V"), [4.43, 110e3, 0.32, 910.0, 6.8, 8.9, 0.56, 200.0, 0.2])),
    of(Other, N, coat(Skin::Zinc), ("zamak", word!("Zinc Zamak 3, die cast"), [6.7, 86e3, 0.25, 210.0, 110.0, 27.0, 0.41, 50.0, 0.1])),
    of(Other, N, ALU, ("az31", word!("Magnesium AZ31B"),              [1.77, 45e3, 0.29, 150.0, 100.0, 26.0, 0.99, 100.0, 0.1])),
    of(Other, N, STEEL, ("in718", word!("Inconel 718, aged"),         [8.19, 200e3, 0.29, 1100.0, 11.4, 13.0, 0.435, 500.0, 0.3])),
    of(Printed, Care::Prints, WHITE, ("petg", word!("PETG, printed"), [1.27, 2100.0, 0.38, 47.0, 0.2, 68.0, 1.2, 60.0, 0.9])),
    of(Printed, Care::Prints, WHITE, ("pla", word!("PLA, printed"),   [1.24, 2852.0, 0.35, 38.1, 0.13, 68.0, 1.8, 50.0, 0.9])),
    of(Printed, Care::Prints, WHITE, ("abs", word!("ABS, printed"),   [1.04, 2030.0, 0.37, 29.3, 0.17, 90.0, 1.4, 70.0, 0.9])),
    of(Printed, Care::Prints, WHITE, ("asa", word!("ASA, printed"),   [1.13, 2379.0, 0.37, 43.8, 0.17, 95.0, 1.3, 75.0, 0.9])),
    of(Printed, Care::Prints, dyed(Skin::Matte, Tint::Grey), ("pa12", word!("Nylon PA12, printed"), [1.01, 1700.0, 0.39, 48.0, 0.2, 111.0, 1.6, 50.0, 0.9])),
    of(Printed, Care::Prints, WHITE, ("pc", word!("Polycarbonate, printed"), [1.19, 2200.0, 0.38, 53.0, 0.2, 68.0, 1.2, 90.0, 0.9])),
    of(Printed, Care::Soft, dyed(Skin::Printed, Tint::Black), ("tpu", word!("TPU 95A, printed"), [1.22, 67.0, 0.45, 8.6, 0.2, 150.0, 1.6, 60.0, 0.9])),
    of(Printed, Care::Brittle, dyed(Skin::Clear, Tint::White), ("resin", word!("Clear resin, printed"), [1.18, 2800.0, 0.38, 65.0, 0.2, 80.0, 1.4, 45.0, 0.9])),
    of(Plastic, N, PLAIN, ("pom", word!("POM-C (acetal)"),            [1.41, 2800.0, 0.38, 67.0, 0.39, 130.0, 1.4, 80.0, 0.9])),
    of(Plastic, N, PLAIN, ("pa6", word!("Nylon PA6"),                 [1.14, 3300.0, 0.39, 78.0, 0.37, 120.0, 1.6, 70.0, 0.9])),
    of(Plastic, N, dyed(Skin::Matte, Tint::White), ("absm", word!("ABS"),  [1.04, 1700.0, 0.37, 37.0, 0.17, 90.0, 1.4, 70.0, 0.9])),
    of(Plastic, N, dyed(Skin::Clear, Tint::White), ("pcm", word!("Polycarbonate"), [1.19, 2200.0, 0.38, 66.0, 0.2, 68.0, 1.2, 100.0, 0.9])),
    of(Plastic, Care::Brittle, dyed(Skin::Clear, Tint::White), ("pmma", word!("Acrylic (PMMA)"), [1.2, 3200.0, 0.38, 71.0, 0.19, 76.0, 1.26, 65.0, 0.9])),
    of(Plastic, N, Wear::Paint([0xb4, 0x9c, 0x7c]), ("peek", word!("PEEK"), [1.31, 4200.0, 0.38, 116.0, 0.27, 50.0, 1.1, 140.0, 0.9])),
    of(Plastic, N, PLAIN, ("pp", word!("Polypropylene (PP)"),         [0.91, 1600.0, 0.42, 30.0, 0.22, 170.0, 1.7, 60.0, 0.9])),
    of(Plastic, N, PLAIN, ("hdpe", word!("Polyethylene (HDPE)"),      [0.96, 1000.0, 0.42, 24.0, 0.4, 170.0, 1.9, 50.0, 0.9])),
    of(Plastic, N, PLAIN, ("ptfe", word!("PTFE"),                     [2.15, 700.0, 0.42, 22.0, 0.20, 130.0, 1.0, 100.0, 0.9])),
    of(Plastic, N, dyed(Skin::Matte, Tint::Grey), ("pvc", word!("PVC, rigid"), [1.4, 3700.0, 0.4, 47.0, 0.17, 70.0, 1.0, 50.0, 0.9])),
    of(Plastic, Care::Soft, PLAIN, ("silicone", word!("Silicone rubber"), [1.15, 5.0, 0.47, 5.0, 0.2, 270.0, 1.2, 180.0, 0.9])),
    of(Glass, Care::Brittle, coat(Skin::Glass), ("glass", word!("Glass"), [2.5, 70e3, 0.23, 41.0, 1.0, 9.0, 0.8, 300.0, 0.9])),
    of(Glass, Care::Grain, coat(Skin::Carbon), ("cfrp", word!("Carbon fibre, woven"), [1.6, 70e3, 0.1, 600.0, 1.0, 2.1, 1.0, 80.0, 0.9])),
    of(Wood, Care::Grain, coat(Skin::Oak), ("oak", word!("Oak"),      [0.75, 12.3e3, 0.35, 105.0, 0.19, 5.0, 1.6, 100.0, 0.9])),
    of(Wood, Care::Grain, coat(Skin::Walnut), ("walnut", word!("Walnut"), [0.55, 11.6e3, 0.35, 101.0, 0.15, 5.0, 1.6, 100.0, 0.9])),
    of(Wood, Care::Grain, Wear::Paint([0xd3, 0xb8, 0x8c]), ("plywood", word!("Plywood"), [0.6, 8.5e3, 0.3, 34.0, 0.13, 6.0, 1.4, 80.0, 0.9])),
    of(Wood, N, Wear::Paint([0xa8, 0x86, 0x5f]), ("mdf", word!("MDF"), [0.75, 3.6e3, 0.25, 36.0, 0.13, 10.0, 1.4, 80.0, 0.9])),
    of(Wood, N, Wear::Paint([0xc9, 0xad, 0x7f]), ("chipboard", word!("Chipboard, P2"), [0.65, 1.6e3, 0.25, 11.0, 0.13, 10.0, 1.7, 80.0, 0.9])),
    of(Wood, Care::Grain, Wear::Paint([0xd9, 0xb4, 0x8c]), ("beech", word!("Beech"), [0.71, 14.3e3, 0.35, 110.0, 0.17, 5.0, 1.6, 100.0, 0.9])),
    of(Wood, Care::Grain, Wear::Paint([0xe3, 0xc5, 0x8f]), ("pine", word!("Pine"), [0.55, 10.1e3, 0.35, 83.0, 0.13, 5.0, 1.6, 100.0, 0.9])),
    of(Board, N, Wear::Paint([0x59, 0x9d, 0x84]), ("fr4", word!("Circuit board, FR4"), [1.9, 22e3, 0.17, 300.0, 0.4, 14.0, 1.1, 130.0, 0.9])),
    ]
};
/// Chips, sockets and all else on a board, taken together. Nobody chooses it for a part.
const ELECTRONICS: Material = of(Group::Board, Care::None, dyed(Skin::Matte, Tint::Grey), ("electronics", word!("Electronics"), [1.8, 15e3, 0.3, 60.0, 1.0, 10.0, 0.9, 85.0, 0.9]));
/// A file came without a material, and nobody has chosen one yet. It weighs nothing, for a made-up weight would look like a real one.
pub const UNKNOWN: Material = of(Group::Other, Care::None, coat(Skin::Blasted), ("unknown", word!("Not chosen yet"), [0.0; 9]));
/// The ones that programs before version 13 of the file know.
const FIRST: [&str; 8] = ["al6061", "al7075", "steel", "inox", "petg", "pa12", "fr4", "electronics"];
/// Whether it says from where some of its numbers are, which programs before version 40 of the file can't read.
pub fn lent(id: &str) -> bool { id.starts_with(OWN) && id.split('|').count() > 13 }
/// Whether it came with version 80 of the file.
pub fn sawn(id: &str) -> bool { matches!(id, "chipboard" | "beech" | "pine") }
/// Whether a program from before knows this material.
pub fn long_known(id: &str) -> bool { id.is_empty() || FIRST.contains(&id) }

/// The first one for a name that is not known.
pub fn material(id: &str) -> &'static Material {
    if id == ELECTRONICS.id { return &ELECTRONICS; }
    if id == UNKNOWN.id { return &UNKNOWN; }
    if id.starts_with(OWN) { if let Some(m) = own(id) { return m; } }
    MATERIALS.iter().find(|m| m.id == id).unwrap_or(&MATERIALS[0])
}

// ---- the user's own ----

const OWN: char = '~';
/// Own ones that were met, by their ids. They stay until the program ends, like those that are built in.
fn own(id: &str) -> Option<&'static Material> {
    static MET: OnceLock<Mutex<HashMap<String, Option<&'static Material>>>> = OnceLock::new();
    let mut met = MET.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = met.get(id) { return *m; }
    let m = parse(id).map(|m| &*Box::leak(Box::new(m)));
    met.insert(id.to_string(), m);
    m
}
fn parse(id: &str) -> Option<Material> {
    let l: Vec<&str> = id.strip_prefix(OWN)?.split('|').collect();
    let [name, group, care, look, ref n @ ..] = l[..] else { return None };
    let (n, like) = match n { [n @ .., like] if n.len() == 9 => (n, Some(*like).filter(|l| !l.is_empty())), n => (n, None) };
    let n: [f64; 9] = n.iter().map(|v| v.parse().ok().filter(|v: &f64| v.is_finite())).collect::<Option<Vec<f64>>>()?.try_into().ok()?;
    let group = *Group::ALL.get(group.parse::<usize>().ok()?)?;
    let care = *CARES.get(care.parse::<usize>().ok()?)?;
    let look = match rgb(look) {
        Some(c) => Wear::Paint(c),
        None => { let (s, t) = look.split_once(' ')?; Wear::Coat(Coat { skin: *Skin::ALL.get(s.parse::<usize>().ok()?)?, tint: *Tint::ALL.get(t.parse::<usize>().ok()?)? }) }
    };
    let keep = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    let m = Material { like: like.map(keep), ..of(group, care, look, (keep(id), keep(name), n)) };
    (!name.is_empty() && Amount::ALL.iter().all(|a| { let (lo, hi) = a.range(); (lo..=hi).contains(&a.of(&m)) })).then_some(m)
}
const CARES: [Care; 5] = [Care::None, Care::Prints, Care::Brittle, Care::Grain, Care::Soft];

impl Material {
    /// Grams of a volume in cubic millimetres.
    pub fn grams(&self, volume: f64) -> f64 { volume * self.density / 1000.0 }
    /// Printed, moulded or cut from plastic, so thinner walls hold.
    pub fn plastic(&self) -> bool { matches!(self.group, Group::Printed | Group::Plastic | Group::Board) }
    /// Made by the user, or brought along by a file.
    pub fn own(&self) -> bool { self.id.starts_with(OWN) }
    /// Whether anybody has said what it is.
    pub fn known(&self) -> bool { self.id != UNKNOWN.id }
    /// The id that says all of this. A name can't have what divides the numbers.
    pub fn written(&self) -> String {
        let place = |s: Option<usize>| s.unwrap_or(0);
        let look = match self.look { Wear::Paint(c) => hex(c), Wear::Coat(c) => format!("{} {}", place(Skin::ALL.iter().position(|s| *s == c.skin)), place(Tint::ALL.iter().position(|t| *t == c.tint))) };
        let clean = |s: &str| s.chars().filter(|c| *c != '|' && !c.is_control()).collect::<String>();
        let name = clean(self.name);
        let like = self.like.map_or(String::new(), |l| format!("|{}", clean(l)));
        let n = [self.density, self.stiffness, self.poisson, self.yields, self.leads, self.grows, self.stores, self.softens, self.shines].map(|v| v.to_string()).join("|");
        format!("{OWN}{}|{}|{}|{look}|{n}{like}", name.trim(), place(Group::ALL.iter().position(|g| *g == self.group)), place(CARES.iter().position(|c| *c == self.care)))
    }
    /// The same with another name, as one of the user's own.
    pub fn called(&self, name: &str) -> Option<&'static Material> { own(&Material { name: Box::leak(name.trim().to_string().into_boxed_str()), ..*self }.written()) }
    pub fn looking(&self, look: Wear) -> Option<&'static Material> { own(&Material { look, ..*self }.written()) }
    pub fn with(&self, a: Amount, v: f64) -> Option<&'static Material> { let mut m = *self; *a.at(&mut m) = v; if a == Amount::Yields { m.like = None; } own(&m.written()) }

    // ---- finishes ----

    /// The finishes that this material really gets, those of its own surface first.
    pub fn fits(&self) -> &'static [Skin] {
        use Skin::*;
        match self.group {
            // what is die cast holds too much silicon to be anodised well
            Group::Aluminium if self.id == "a380" => &[Raw, Blasted, Polished, Powder, Paint, Chrome],
            Group::Aluminium => &[Raw, Blasted, Brushed, Polished, Natural, Black, Blue, Orange, Powder, Paint],
            Group::Steel => &[Steel, Oxide, Zinc, Chrome, Powder, Paint],
            Group::Stainless => &[Steel, Powder, Paint],
            Group::Iron => &[Iron, Powder, Paint],
            Group::Copper => match self.look { Wear::Coat(Coat { skin: Copper, .. }) => &[Copper, Gold, Chrome], Wear::Coat(Coat { skin: Bronze, .. }) => &[Bronze, Gold, Chrome], _ => &[Brass, Gold, Chrome] },
            Group::Titanium => &[Titanium],
            Group::Other => if self.id == "zamak" { &[Zinc, Chrome, Powder, Paint] } else if self.id == "az31" { &[Blasted, Powder, Paint] } else { &[Steel, Paint] },
            Group::Printed => if matches!(self.look, Wear::Coat(Coat { skin: Clear, .. })) { &[Clear, Matte, Paint] } else { &[Printed, Matte, Paint] },
            Group::Plastic => if self.care == Care::Soft { &[Rubber, Matte] } else if self.look.clear() { &[Clear, Glossy, Frosted] } else { &[Matte, Glossy, Paint] },
            Group::Glass => if self.care == Care::Grain { &[Carbon, Paint] } else { &[Glass, Frosted] },
            Group::Wood => match self.look { Wear::Coat(Coat { skin: Oak, .. }) => &[Oak, Paint], Wear::Coat(Coat { skin: Walnut, .. }) => &[Walnut, Paint], _ => &[Paint] },
            Group::Board => &[Matte],
        }
    }
    /// What a workshop has to do for this look, in words for a drawing or an order. Nothing where it only is a colour on the screen, where the
    /// material looks like that by itself, or where it can't have it.
    pub fn finish(&self, w: Option<Wear>) -> Option<Said> {
        let Some(Wear::Coat(c)) = w else { return None };
        if !self.fits().contains(&c.skin) || self.look == Wear::Coat(c) && self.group != Group::Aluminium { return None; }
        let t = Word(c.tint.called());
        Some(match c.skin {
            Skin::Blasted => say!("blasted"), Skin::Brushed => say!("brushed"), Skin::Polished => say!("polished"),
            Skin::Black => say!("black anodised"), Skin::Blue => say!("blue anodised"), Skin::Orange => say!("orange anodised"), Skin::Natural => say!("natural anodised"),
            Skin::Oxide => say!("blackened"), Skin::Zinc if self.group == Group::Steel => say!("zinc-plated"), Skin::Chrome => say!("chrome-plated"), Skin::Gold => say!("gold-plated"),
            Skin::Paint => say!("painted {t}"), Skin::Powder => say!("powder-coated {t}"), Skin::Frosted => say!("frosted"),
            Skin::Matte | Skin::Glossy | Skin::Printed if self.plastic() => Said::known(t.0),
            Skin::Clear => say!("clear, {t}"),
            _ => return None,
        })
    }
    /// The name with the finish, as it stands on a drawing: "Aluminium 6061-T6, black anodised".
    pub fn finished(&self, w: Option<Wear>) -> String { self.finish(w).map_or_else(|| self.name.into(), |f| plain!("{}, {}", self.name, f.english())) }
}

/// The numbers of a material that can be set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount { Density, Stiffness, Poisson, Yields, Leads, Grows, Stores, Softens }
impl Amount {
    pub const ALL: [Amount; 8] = [Amount::Density, Amount::Yields, Amount::Stiffness, Amount::Poisson, Amount::Leads, Amount::Grows, Amount::Stores, Amount::Softens];
    /// What it is called, its unit, and what it is for.
    pub fn says(self) -> (Said, &'static str, Said) {
        match self {
            Amount::Density => (say!("Density"), "g/cm³", say!("How heavy it is")), Amount::Yields => (say!("Strength"), code("MPa"), say!("The stress from which it stays bent, or breaks if it doesn't bend first")),
            Amount::Stiffness => (say!("Stiffness"), code("MPa"), say!("Young's modulus: how hard it is to bend")), Amount::Poisson => (say!("Thinning"), "", say!("Poisson's ratio: how much thinner it gets when it is pulled longer")),
            Amount::Leads => (say!("Leads heat"), "W/mK", say!("Thermal conductivity")), Amount::Grows => (say!("Grows"), "µm/mK", say!("How much longer it gets when it is warm")),
            Amount::Stores => (say!("Stores heat"), "J/gK", say!("Heat capacity: what it takes to warm it")), Amount::Softens => (say!("Softens at"), "°C", say!("From here on it is noticeably weaker")),
        }
    }
    pub fn range(self) -> (f64, f64) {
        match self { Amount::Density => (0.01, 25.0), Amount::Yields => (0.01, 10_000.0), Amount::Stiffness => (0.1, 1e6), Amount::Poisson => (0.0, 0.49), Amount::Leads => (0.001, 3000.0), Amount::Grows => (0.0, 1000.0), Amount::Stores => (0.01, 20.0), Amount::Softens => (0.0, 3000.0) }
    }
    pub(crate) fn at(self, m: &mut Material) -> &mut f64 {
        match self { Amount::Density => &mut m.density, Amount::Yields => &mut m.yields, Amount::Stiffness => &mut m.stiffness, Amount::Poisson => &mut m.poisson, Amount::Leads => &mut m.leads, Amount::Grows => &mut m.grows, Amount::Stores => &mut m.stores, Amount::Softens => &mut m.softens }
    }
    pub fn of(self, m: &Material) -> f64 { let mut m = *m; *self.at(&mut m) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_material_makes_sense() {
        for (i, m) in MATERIALS.iter().enumerate() {
            assert!(MATERIALS[..i].iter().all(|o| o.id != m.id && o.name != m.name), "{} is there twice", m.id);
            for a in Amount::ALL { let (lo, hi) = a.range(); assert!((lo..=hi).contains(&a.of(m)), "{}: {a:?}", m.id); }
            // metals are heavy, stiff and lead heat; it would not break before one thousandth, nor stretch by a third
            assert_eq!(m.group.metal(), m.stiffness > 4e4 && m.leads > 5.0, "{}", m.id);
            assert!(m.care == Care::Soft || (4e-4..0.05).contains(&(m.yields / m.stiffness)), "{}", m.id);
            assert!(!m.own() && material(m.id) == m, "{}", m.id);
            // nobody orders what it looks like anyway, except aluminium that is to be blasted
            assert!(m.finish(None).is_none() && (m.group == Group::Aluminium || m.finish(Some(m.look)).is_none()), "{}", m.id);
            assert!(m.name.chars().count() < 27, "{}", m.name);
        }
        for g in Group::ALL { assert!(MATERIALS.iter().any(|m| m.group == g), "{}", g.name()); }
        // the ones with the same group stand together
        assert!(MATERIALS.windows(2).all(|p| Group::ALL.iter().position(|g| *g == p[0].group) <= Group::ALL.iter().position(|g| *g == p[1].group)));
        assert!(FIRST.iter().all(|f| material(f).id == *f) && !long_known("brass"));
        // A litre of water would weigh a kilogram; a cube of steel of 10 cm nearly eight.
        assert!((material("steel").grams(1e6) - 7850.0).abs() < 1e-6);
        assert_eq!(material("?").id, "al6061");
    }

    #[test]
    fn an_own_material_brings_its_numbers_along() {
        for m in MATERIALS {
            let o = m.called("Ours, 50 % \"glass\" | x").unwrap();
            assert_eq!((o.name, o.own()), ("Ours, 50 % \"glass\"  x", true));
            assert_eq!(Material { id: m.id, name: m.name, ..*o }, m);
            assert!(std::ptr::eq(material(o.id), o));
        }
        let o = material("steel").called("Tool steel").unwrap().with(Amount::Yields, 1900.5).unwrap().looking(Wear::Paint([1, 2, 3])).unwrap();
        assert_eq!((o.name, o.yields, o.density, o.look), ("Tool steel", 1900.5, 7.85, Wear::Paint([1, 2, 3])));
        assert!(o.with(Amount::Density, 0.0).is_none() && o.with(Amount::Density, f64::NAN).is_none() && o.called(" ").is_none());
        for bad in ["~", "~x", "~x|0|0|#010203|1|2", "~x|99|0|#010203|1|1|0.3|1|1|1|1|1|0.5", "~x|0|0|no|1|1|0.3|1|1|1|1|1|0.5"] { assert_eq!(material(bad).id, "al6061", "{bad}"); }
    }

    #[test]
    fn only_a_finish_that_exists_is_ordered() {
        let w = |s: Skin| Some(Wear::Coat(Coat { skin: s, tint: Tint::Red }));
        let (al, st) = (material("al6061"), material("steel"));
        assert_eq!(al.finished(w(Skin::Black)), "Aluminium 6061-T6, black anodised");
        assert_eq!(st.finished(w(Skin::Black)), "Steel S355");
        assert_eq!(st.finished(w(Skin::Zinc)), "Steel S355, zinc-plated");
        assert_eq!(st.finished(w(Skin::Powder)), "Steel S355, powder-coated red");
        assert_eq!(al.finished(Some(Wear::Paint([200, 0, 0]))), al.name);
        assert_eq!(material("abs").finished(w(Skin::Printed)), "ABS, printed, red");
        assert!(!material("a380").fits().contains(&Skin::Black));
        for m in MATERIALS { for s in m.fits() { assert!(Some(Wear::Coat(Coat::from(*s))) == Some(m.look) || m.finish(w(*s)).is_some() || matches!(s, Skin::Raw) || matches!(m.look, Wear::Coat(c) if c.skin == *s) || m.care == Care::Soft, "{}: {s:?}", m.id); } }
    }
}
