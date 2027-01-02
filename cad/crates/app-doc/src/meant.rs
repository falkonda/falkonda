//! Which material a file of another program means. The name and the numbers of the file stay as they are; what it does not say comes from
//! the material here that is closest, and that one is named (`Material::like`). A colour never decides what something is made of.
use ecad_say::plain;
use crate::materials::{Amount, Material, UNKNOWN, material};
use crate::pic::Wear;

/// What a file says a body is made of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stuff {
    pub name: String,
    /// Grams in a cubic centimetre.
    pub density: Option<f64>,
    /// Other numbers that the file has.
    pub more: Vec<(Amount, f64)>,
    /// Whether it is a metal, if that is said.
    pub metal: Option<bool>,
    /// What it looks like by itself.
    pub look: Option<Wear>,
}

/// What programs write when nobody chose a material.
const NOTHING: [&str; 26] = ["", "generic", "generisch", "generico", "genérico", "générique", "default", "standard", "none", "keine", "ohne", "no material", "unknown", "unbekannt", "undefined", "unspecified", "not specified", "material not specified", "nicht festgelegt",
    "material nicht festgelegt", "non spécifié", "sin especificar", "não especificado", "material", "n a", "other"];

/// Words of a name, and what they mean: the first line that fits counts, so grades stand before kinds. A star stands for the rest of a word.
/// The numbers are those of EN, AISI, SAE, UNS and DIN; the kinds in the languages in which such files come.
#[rustfmt::skip]
const WORDS: &[(&str, &str)] = &[
    // aluminium
    ("6061", "al6061"), ("6061a", "al6061"), ("7075", "al7075"), ("6082", "al6082"), ("3 2315", "al6082"), ("5083", "al5083"), ("3 3547", "al5083"), ("5754", "al5083"), ("5052", "al5083"), ("2024", "al2024"), ("2014", "al2024"), ("6060", "al6061"), ("6063", "al6061"),
    ("a380", "a380"), ("adc12", "a380"), ("adc10", "a380"), ("alsi*", "a380"), ("a356", "a380"),
    // stainless before other steels
    ("316l", "316l"), ("316", "316l"), ("1 4404", "316l"), ("1 4401", "316l"), ("1 4571", "316l"), ("304*", "inox"), ("302", "inox"), ("303", "inox"), ("1 4301", "inox"), ("1 4305", "inox"), ("a2 70", "inox"), ("v2a", "inox"), ("v4a", "316l"), ("430", "430"), ("410", "430"), ("420", "430"), ("1 4016", "430"),
    ("17 4*", "17-4"), ("630", "17-4"), ("1 4542", "17-4"), ("stainless", "inox"), ("edelstahl", "inox"), ("inox*", "inox"),
    // cast iron
    ("ductile", "gjs400"), ("nodular", "gjs400"), ("gjs*", "gjs400"), ("ggg*", "gjs400"), ("cast iron", "iron"), ("gray iron", "iron"), ("grey iron", "iron"), ("iron gray", "iron"), ("iron cast", "iron"), ("gusseisen", "iron"), ("grauguss", "iron"), ("fonte", "iron"), ("ghisa", "iron"), ("gjl*", "iron"), ("gg25", "iron"), ("gg20", "iron"), ("ferro fundido", "iron"), ("hierro fundido", "iron"),
    // steel
    ("s355*", "steel"), ("1 0577", "steel"), ("st52*", "steel"), ("s235*", "s235"), ("1 0038", "s235"), ("st37*", "s235"), ("a36", "s235"), ("1020", "s235"), ("1018", "s235"), ("1015", "s235"), ("1010", "s235"), ("dc01", "s235"), ("c45*", "c45"), ("1045", "c45"), ("1 0503", "c45"), ("42crmo4*", "42crmo4"), ("4140", "42crmo4"), ("4340", "42crmo4"), ("1 7225", "42crmo4"),
    ("mild", "s235"), ("alloy steel", "42crmo4"), ("steel alloy", "42crmo4"), ("carbon steel", "s235"), ("steel carbon", "s235"), ("steel*", "steel"), ("stahl*", "steel"), ("baustahl", "steel"), ("acier*", "steel"), ("acero*", "steel"), ("acciaio*", "steel"), ("aço", "steel"), ("aco", "steel"), ("staal", "steel"), ("сталь", "steel"), ("钢", "steel"),
    // other metals
    ("grade 5", "ti64"), ("ti 6al 4v", "ti64"), ("ti6al4v", "ti64"), ("tial6v4", "ti64"), ("titan*", "ti2"), ("inconel*", "in718"), ("718", "in718"),
    ("bronze*", "bronze"), ("bronce", "bronze"), ("bronzo", "bronze"), ("brass*", "brass"), ("messing", "brass"), ("laiton", "brass"), ("latón", "brass"), ("laton", "brass"), ("latão", "brass"), ("latao", "brass"), ("ottone", "brass"), ("copper", "copper"), ("kupfer", "copper"), ("cuivre", "copper"), ("cobre", "copper"), ("rame", "copper"),
    ("zamak*", "zamak"), ("zamac*", "zamak"), ("zinc*", "zamak"), ("zink", "zamak"), ("magnesium*", "az31"), ("az91*", "az31"), ("az31*", "az31"),
    ("aluminium*", "al6061"), ("aluminum*", "al6061"), ("alu", "al6061"), ("aluminio", "al6061"), ("alumínio", "al6061"), ("alluminio", "al6061"), ("iron*", "iron"),
    // plastics
    ("petg", "petg"), ("pla", "pla"), ("asa", "asa"), ("tpu*", "tpu"), ("pa12*", "pa12"), ("pa 12", "pa12"), ("nylon 12", "pa12"), ("resin", "resin"), ("sla", "resin"),
    ("ptfe", "ptfe"), ("teflon", "ptfe"), ("pom*", "pom"), ("acetal", "pom"), ("delrin", "pom"), ("peek", "peek"), ("pmma", "pmma"), ("acrylic", "pmma"), ("plexiglas*", "pmma"), ("acryl*", "pmma"), ("polycarbonate*", "pcm"), ("polycarbonat", "pcm"), ("pc", "pcm"), ("lexan", "pcm"),
    ("nylon*", "pa6"), ("pa6*", "pa6"), ("pa 6*", "pa6"), ("polyamid*", "pa6"), ("abs*", "absm"), ("hdpe", "hdpe"), ("ldpe", "hdpe"), ("polyethylen*", "hdpe"), ("pe", "hdpe"), ("pe hd", "hdpe"), ("polypropylen*", "pp"), ("pp", "pp"), ("pvc*", "pvc"),
    ("rubber*", "silicone"), ("silicon*", "silicone"), ("silikon*", "silicone"), ("gummi", "silicone"), ("caoutchouc", "silicone"), ("borracha", "silicone"), ("goma", "silicone"), ("epdm", "silicone"), ("nbr", "silicone"), ("fkm", "silicone"), ("neoprene", "silicone"), ("viton", "silicone"),
    // the rest
    ("carbon fiber*", "cfrp"), ("carbon fibre*", "cfrp"), ("cfrp", "cfrp"), ("cfk", "cfrp"), ("glass fiber*", "fr4"), ("fr4", "fr4"), ("fr 4", "fr4"), ("glass*", "glass"), ("glas", "glass"), ("verre", "glass"), ("vidrio", "glass"), ("vidro", "glass"),
    ("oak", "oak"), ("eiche", "oak"), ("walnut", "walnut"), ("plywood", "plywood"), ("sperrholz", "plywood"), ("mdf", "mdf"), ("wood*", "oak"), ("holz", "oak"), ("plastic*", "absm"), ("kunststoff", "absm"),
];

/// A name as single words, without what stands between them. "Ti-6Al-4V" has three, and so has "TI 6AL 4V".
fn cut(s: &str) -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect() }
/// Whether the words of a line stand in the name, one behind the other.
fn holds(name: &[String], line: &str) -> bool {
    let l: Vec<&str> = line.split(' ').collect();
    name.windows(l.len()).any(|w| w.iter().zip(&l).all(|(w, l)| l.strip_suffix('*').map_or(w == l, |l| w.starts_with(l))))
}
/// The usual ones to choose from by weight. Many alloys weigh the same, so only one stands for each kind.
const USUAL: [&str; 18] = ["al6061", "steel", "inox", "brass", "copper", "ti64", "zamak", "az31", "iron", "absm", "pa6", "pom", "pcm", "pp", "ptfe", "pmma", "silicone", "glass"];
/// The one that is about as heavy, among the metals or the others where that is known.
fn heavy(d: f64, metal: Option<bool>) -> &'static Material {
    USUAL.iter().map(|m| material(m)).filter(|m| metal.is_none_or(|k| m.group.metal() == k)).min_by(|a, b| (a.density / d).ln().abs().total_cmp(&(b.density / d).ln().abs())).unwrap_or(material("al6061"))
}

impl Stuff {
    /// The file only says that nobody chose anything.
    /// SolidWorks says "Material <not specified>" in the language of whoever saved the file, and counts it as water.
    pub fn nothing(&self) -> bool {
        let water = self.density.is_none_or(|d| (d - 1.0).abs() < 1e-6);
        NOTHING.contains(&cut(&self.name).join(" ").as_str()) || water && self.more.is_empty() && self.name.trim().ends_with('>') && self.name.contains('<')
    }
    /// The material with the name and the numbers of the file. [`UNKNOWN`] if it says nothing.
    pub fn material(&self) -> &'static Material {
        // a weight without a name comes from somebody who chose something, but "Generic" weighs as much as water in some programs
        if self.nothing() && (self.density.is_none() || !self.name.trim().is_empty()) { return &UNKNOWN; }
        let name = cut(&self.name);
        let by_name = WORDS.iter().find(|w| holds(&name, w.0)).map(|w| material(w.1)).filter(|m| self.metal.is_none_or(|k| m.group.metal() == k));
        // one that weighs quite another amount is something else, whatever it is called
        let fits = |m: &&'static Material| self.density.is_none_or(|d| (0.6..1.67).contains(&(d / m.density)));
        let Some(base) = by_name.filter(fits).or_else(|| self.density.map(|d| heavy(d, self.metal))) else { return by_name.unwrap_or(&UNKNOWN) };
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-3 * b.abs();
        if name == cut(base.name) && self.density.is_none_or(|d| same(d, base.density)) && self.more.iter().all(|(k, v)| same(*v, k.of(base))) && self.look.is_none_or(|l| l == base.look) { return base; }
        let shown = if self.name.trim().is_empty() { plain!("Material of {} g/cm³", crate::sums::number((self.density.unwrap_or(base.density) * 100.0).round() / 100.0)) } else { self.name.trim().to_string() };
        let mut m = *base;
        for (k, v) in self.density.iter().map(|d| (Amount::Density, *d)).chain(self.more.iter().copied()) { let (lo, hi) = k.range(); if (lo..=hi).contains(&v) { *k.at(&mut m) = v; } }
        if let Some(l) = self.look { m.look = l; }
        // what a test of its strength needs has to be there, or the one it was taken from is named
        let all = [Amount::Yields, Amount::Stiffness].iter().all(|k| self.more.iter().any(|q| q.0 == *k));
        m.like = if all { None } else { Some(base.name) };
        m.called(&shown).unwrap_or(base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(name: &str, density: Option<f64>) -> &'static Material { Stuff { name: name.into(), density, ..Stuff::default() }.material() }

    #[test]
    fn the_name_and_the_weight_of_the_file_stay() {
        let m = of("SAE 1020", Some(7.87));
        assert_eq!((m.name, m.density, m.yields, m.like), ("SAE 1020", 7.87, 235.0, Some("Steel S235")));
        assert_eq!(m.look, material("steel").look);
        // and it is still the same after it was written down
        assert_eq!(*material(&m.written()), *m);
        let r = of("Rubber", Some(0.93));
        assert_eq!((r.name, r.density, r.group), ("Rubber", 0.93, material("silicone").group));
        // the same as here, so it is that one
        assert_eq!(of("Copper", Some(8.94)).id, "copper");
        assert_eq!(of("Copper", None).id, "copper");
    }
    #[test]
    fn names_of_other_programs() {
        for (n, like) in [("Steel, Mild", "s235"), ("Brass, Soft Yellow", "brass"), ("Steel", "steel"), ("Aluminum 6061", "al6061"), ("Stainless Steel AISI 304", "inox"), ("Edelstahl 1.4404", "316l"), ("Ti-6Al-4V", "ti64"), ("Titanium Grade 5", "ti64"), ("42CrMo4+QT", "42crmo4"), ("ABS Plastic", "absm"),
            ("Iron, Gray", "iron"), ("Gusseisen EN-GJL-250", "iron"), ("AÇO SAE 1045", "c45"), ("Nylon 6/6", "pa6"), ("Plain Carbon Steel", "s235"), ("Alloy Steel (SS)", "42crmo4"), ("Acrylic (Medium-high impact)", "pmma"), ("1060 Alloy Aluminium", "al6061"), ("Bronze, Soft Tin", "bronze"), ("Glass", "glass")] {
            let m = of(n, None);
            assert_eq!(m.like.unwrap_or(m.name), material(like).name, "{n}");
        }
    }
    #[test]
    fn nothing_is_said_when_nothing_is_known() {
        for n in ["", "Generic", " GENERIC ", "Material <not specified>", "Default", "N/A"] { assert!(!of(n, None).known(), "{n}"); }
        // some programs count water until something is chosen
        assert!(!of("Generic", Some(1.0)).known());
        assert!(!of("Unobtainium", None).known());
        // a weight alone is something, and one that has nothing to do with the name counts more
        assert_eq!(of("", Some(7.85)).density, 7.85);
        assert_eq!((of("Unobtainium", Some(2.7)).like, of("Steel blue plastic", Some(1.05)).group.metal()), (Some("Aluminium 6061-T6"), false));
    }
}
