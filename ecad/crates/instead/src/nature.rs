//! What a part does and bears, as far as its description and data sheet tell.

use crate::legs::Leg;
use crate::note::{Limits, Note, Reason, Refused, Topic};
use crate::words::{self, Figure, Unit, figures, jobs, written};
use ecad_library::{Facts, SymbolInfo};
use std::collections::BTreeMap;

/// `74HC595` and `SN74LVC595A` are 595, `CD4011B` is 4011. Also gives the family, such as `HC`.
pub fn logic(name: &str) -> Option<(String, String)> {
    let name = name.to_uppercase();
    let digits = |s: &str| -> String { s.chars().take_while(char::is_ascii_digit).collect() };
    for start in ["74", "54"] {
        // `TPS54302` is none.
        let is_maker = |at: &usize| ["", "SN", "SNJ", "MC", "MM", "M", "DM", "CD", "HD", "TC", "IDT", "N", "NLV", "NC", "QS", "PI"].contains(&&name[..*at]);
        let Some(at) = name.find(start).filter(is_maker) else { continue };
        let rest = &name[at + 2..];
        let family = rest.chars().take_while(char::is_ascii_uppercase).count();
        // Some have the number of gates in the middle: `74LVC1G04`.
        let number = digits(&rest[family..]);
        let after = &rest[family + number.len()..];
        // `74LVC8T245` moves signals between two supplies.
        if number.len() == 1 && after.starts_with(['G', 'T']) && !digits(&after[1..]).is_empty() {
            return Some((format!("{number}{}{}", &after[..1], digits(&after[1..])), rest[..family].to_owned()));
        }
        if number.len() >= 2 {
            return Some((number, rest[..family].to_owned()));
        }
    }
    let at = name.find(|c: char| c.is_ascii_digit())?;
    let known = ["", "CD", "HEF", "HCF", "MC1", "TC"].contains(&&name[..at]);
    let number = digits(&name[at..]);
    (known && number.len() == 4 && number.starts_with('4')).then_some((number, "4000".to_owned()))
}

/// What decides whether two parts do the same.
#[derive(Clone, Default)]
pub struct Nature {
    pub jobs: Vec<&'static str>,
    /// The number of its function and its family.
    pub logic: Option<(String, String)>,
    is_low_voltage: bool,
    figures: Vec<Figure>,
    /// The only voltage that a regulator or reference gives.
    pub gives: Option<f64>,
    /// The voltages that it is sold with, each with its order number.
    pub orders: Vec<(f64, String)>,
    /// Something says that no resistors set its voltage.
    is_fixed: bool,
    /// The order number of its version that resistors set.
    pub adjustable: Option<String>,
    comes_adjustable: bool,
    /// Its name without what comes after it.
    family: String,
    /// A drawing for the versions with a fixed voltage only.
    is_drawn_fixed: bool,
}

/// What is special about a part that gives a supply, beside how it makes it. What else its
/// description says, such as "for audio", is praise.
const SUPPLIES: &[&str] = &["linear regulator", "step down", "step up", "charge pump"];
const SPECIAL: &[&str] =
    &["negative", "isolated", "charger", "LED", "gate driver", "processor", "motor", "reference", "adjustable"];

/// The voltage in `SGM2036S-3.3XN5G/TR`, `TLV73333PDBV` and `NCP1117-3.3_SOT223`, where `family` is
/// what stands before it.
fn volts_in(name: &str, family: &str) -> Option<f64> {
    let rest = name.strip_prefix(family)?;
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let volts: f64 = number.parse().ok()?;
    // `-33` is 3.3 V for some, so only what is usual counts without a dot.
    let is_usual = [5.0, 6.0, 8.0, 9.0, 10.0, 12.0, 15.0, 24.0].contains(&volts);
    ((number.contains('.') || is_usual) && (0.4..60.0).contains(&volts)).then_some(volts)
}

/// The voltage in `TPS7A2018PDBV`, which a library calls `TPS7A20xxxDBV`.
fn volts_of_any(name: &str, pattern: &str) -> Option<f64> {
    let rest = name.get(pattern.find("xx")?..)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let steps = match digits.len() {
        2 => 10.0,
        3 => 100.0,
        _ => return None,
    };
    Some(digits.parse::<f64>().ok()? / steps).filter(|v| *v > 0.4)
}

/// What all versions of a part are called: `SGM2036S` for `SGM2036S_TDFN-4` and `SGM2205-FIX`.
fn base(name: &str) -> &str {
    let name = name.split('_').next().unwrap_or(name);
    ["-FIX", "-XX", "-ADJ"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name)
}

impl Nature {
    /// `value` is what the page calls it, which may be an order number.
    pub fn of(id: &str, info: &SymbolInfo, value: &str, facts: Option<&Facts>) -> Nature {
        let library = id.split_once(':').map_or("", |(l, _)| l);
        let text = format!("{} , {} , {library}", info.keywords, info.description);
        let mut jobs = jobs(&text);
        let figures = figures(&info.description);
        let way = facts.and_then(|f| f.way.as_deref());
        let told = match way {
            Some("linear") => Some("linear regulator"),
            Some("buck") => Some("step down"),
            Some("boost") => Some("step up"),
            _ => None,
        };
        // A linear regulator in the library of linear regulators often says only "regulator".
        let told = told.or_else(|| (library.contains("Linear_Regulator") || library == "Regulator_Linear").then_some("linear regulator"));
        if let Some(told) = told
            && !SUPPLIES.iter().any(|j| jobs.contains(j))
        {
            jobs.push(told);
        }
        if info.name.contains("ADJ") && !jobs.contains(&"adjustable") {
            jobs.push("adjustable");
        }
        // What the description says counts more than the words to search for.
        let told = words::plain(&info.description);
        if info.name.contains("-FIX") || told.contains(" fixed ") && !told.contains(" adjustable ") && !info.name.contains("ADJ") {
            jobs.retain(|j| *j != "adjustable");
        }
        let is_source = ["linear regulator", "step down", "step up", "charge pump", "reference"];
        let is_source = is_source.iter().any(|j| jobs.contains(j)) || library.contains("Regulator");
        let volts = |word: &str| {
            // `2.8V to 18.5` is a range, too.
            let of = figures.iter().filter(|f| f.unit == Unit::Volt && f.least.is_none() && !f.of.contains("| to "));
            of.filter(|f| f.of.contains(word) && !f.of.contains(" input ")).map(|f| f.most).next()
        };
        // `LM2596S-5` with 5 V somewhere in its description.
        let ending = info.name.rsplit_once('-').and_then(|(_, n)| n.parse::<f64>().ok());
        let gives = ending.and_then(|ending| figures.iter().find(|f| f.unit == Unit::Volt && f.most == ending)).map(|f| f.most);
        let gives = gives.or_else(|| [" output ", " fixed ", " reference ", " regulator ", " voltage "].iter().find_map(|w| volts(w)));
        let gives = gives.or_else(|| jobs.contains(&"reference").then(|| volts(" "))?);
        let family = base(&info.name);
        let mut orders: Vec<(f64, String)> = Vec::new();
        if is_source {
            for order in info.keywords.split_whitespace() {
                let Some(volts) = volts_in(order, family) else { continue };
                if !orders.iter().any(|o| o.0 == volts) {
                    orders.push((volts, order.to_owned()));
                }
            }
        }
        let adjustable = info.keywords.split_whitespace().find(|w| w.strip_prefix(family).is_some_and(|r| r.starts_with("-ADJ")));
        let adjustable = adjustable.map(str::to_owned);
        // One that names its voltage has its resistors inside, also if its pin is called FB.
        let is_told = gives.is_some() && !jobs.contains(&"adjustable");
        let gives = volts_in(value, family).or_else(|| volts_of_any(value, &info.name)).filter(|_| is_source).or(gives);
        // "Fixed and adjustable" with order numbers for each voltage is the fixed one.
        if !orders.is_empty() && !info.name.contains("ADJ") {
            jobs.retain(|j| *j != "adjustable");
        }
        // `200-mA Ultra-Low-Iq LDO, 1.8V`
        let only = || {
            let mut of = figures.iter().filter(|f| f.unit == Unit::Volt && f.least.is_none() && !f.of.contains(" input "));
            of.next().map(|f| f.most).filter(|_| of.next().is_none() && jobs.contains(&"linear regulator") && orders.is_empty())
        };
        let gives = gives.or_else(only);
        let is_inverter = jobs.contains(&"charge pump") && words::plain(&text).contains(" inverter ");
        if is_inverter && !jobs.contains(&"negative") {
            jobs.push("negative");
        }
        let gives = gives.filter(|_| is_source && !jobs.contains(&"adjustable"));
        if is_source && !is_inverter && gives.is_none() && !jobs.contains(&"adjustable") {
            jobs.push("unknown voltage");
        }
        let is_memory = ["flash", "EEPROM", "FRAM", "SRAM"].iter().any(|j| jobs.contains(j));
        if is_memory && !figures.iter().any(|f| f.unit == Unit::Bits) {
            jobs.push("unknown size");
        }
        let words = words::plain(&info.description);
        let is_fixed = is_told || words.contains(" fixed ") || !orders.is_empty() || volts_in(value, family).is_some();
        let family = family.to_owned();
        let is_drawn_fixed = info.name.contains("-FIX");
        let is_low_voltage = words.contains(" low voltage ") || info.name.starts_with("LMV");
        Nature { jobs, logic: logic(&info.name), is_low_voltage, figures, gives, orders, family, is_fixed, is_drawn_fixed, comes_adjustable: adjustable.is_some(), adjustable }
    }

    /// A supply with a pin for a divider is set by it, whatever else is told. Some symbols are drawn for
    /// both versions, with a pin such as `BP/FB`: then it becomes what is `wanted`, and the pin is
    /// named for that.
    pub fn set_by_pins(&mut self, legs: &mut BTreeMap<String, Leg>, wanted: Option<bool>) {
        if !self.is_supply() {
            return;
        }
        if !legs.values().any(Leg::is_feedback) {
            // Some makers call it VSENSE, which is also the end of a fixed one that looks at its load.
            let is_open = self.gives.is_none() && self.orders.is_empty() && !self.is_fixed && (self.does("step down") || self.does("step up"));
            let Some(leg) = legs.values_mut().find(|l| is_open && l.is_sense()) else { return };
            leg.name = "FB".to_owned();
        }
        let is_two = self.comes_adjustable && !self.orders.is_empty() || legs.values().any(|l| l.is_feedback() && l.name.contains('/'));
        let is_set = !self.is_drawn_fixed && match is_two {
            true => wanted.unwrap_or(self.does("adjustable")),
            false => !self.is_fixed,
        };
        let has_ground = legs.values().any(Leg::is_ground);
        if is_set {
            self.gives = None;
            self.jobs.retain(|j| *j != "unknown voltage");
            if !self.does("adjustable") {
                self.jobs.push("adjustable");
            }
        } else if self.does("adjustable") {
            self.jobs.retain(|j| *j != "adjustable");
            if self.gives.is_none() && self.orders.is_empty() {
                self.jobs.push("unknown voltage");
            }
        }
        for leg in legs.values_mut().filter(|l| l.is_feedback()) {
            let other = leg.name.split('/').find(|n| !matches!(n.trim(), "FB" | "ADJ" | "VFB")).map(str::to_owned);
            leg.name = match other {
                _ if is_set => "FB".to_owned(),
                Some(other) => other,
                // The 1117 and its like have ground there.
                None if !has_ground => "GND".to_owned(),
                None => continue,
            };
        }
    }

    pub fn does(&self, job: &str) -> bool {
        self.jobs.contains(&job)
    }

    /// Whether anything tells what it does.
    pub fn is_known(&self) -> bool {
        self.logic.is_some() || self.jobs.iter().any(|j| !j.starts_with("unknown"))
    }

    /// A transistor or diode, whose voltage and current are always its limits.
    pub fn is_single(&self) -> bool {
        ["MOSFET", "JFET", "IGBT", "NPN", "PNP", "Schottky", "rectifier", "switching diode", "Zener"].iter().any(|j| self.does(j))
    }
}

impl Nature {
    fn supply(&self) -> Option<&'static str> {
        let mut of = SUPPLIES.iter().copied().filter(|j| self.does(j));
        of.next().filter(|_| of.next().is_none())
    }

    /// Whether it makes a supply out of another one.
    pub fn is_supply(&self) -> bool {
        self.supply().is_some()
    }

    /// Refuses what no pin of another part could change any more.
    pub fn may_do_the_same(&self, other: &Nature) -> Result<(), Refused> {
        let plain = |n: &Nature| Nature { jobs: n.jobs.iter().copied().filter(|j| !matches!(*j, "adjustable" | "unknown voltage")).collect(), ..n.clone() };
        plain(self).same_job(&plain(other))?;
        match (self.gives, other.gives) {
            (Some(a), Some(b)) if (b / a - 1.0).abs() > 0.011 && other.orders.is_empty() => {
                Err(Refused::new(Reason::Value, format!("it gives {} instead of {}", written(b, Unit::Volt), written(a, Unit::Volt))))
            }
            _ => Ok(()),
        }
    }

    /// Whether another part does the same.
    pub fn same_job(&self, other: &Nature) -> Result<(), Refused> {
        let refuse = |text: String| Err(Refused::new(Reason::Job, text));
        if self.logic.is_some() || other.logic.is_some() {
            let number = |n: &Nature| n.logic.as_ref().map(|l| l.0.clone());
            return match (number(self), number(other)) {
                (a, b) if a == b => Ok(()),
                (Some(a), Some(b)) => refuse(format!("its function is that of a 74{b}, not of a 74{a}")),
                _ => refuse("one is a chip of a logic family, the other is not".to_owned()),
            };
        }
        let named = |n: &Nature| -> String {
            let all: Vec<&str> = n.jobs.iter().copied().filter(|j| !j.starts_with("unknown")).collect();
            if all.is_empty() { "nothing that is known".to_owned() } else { all.join(", ") }
        };
        let is_same = |j: &&str| self.does(j) == other.does(j);
        if let (Some(a), Some(b)) = (self.supply(), other.supply()) {
            if a != b {
                return refuse(format!("it is for {b}, not for {a}"));
            }
            return match SPECIAL.iter().find(|j| !is_same(j)) {
                None => Ok(()),
                Some(&"adjustable") if self.does("adjustable") => refuse("its voltage is fixed, and yours is set by two resistors".to_owned()),
                Some(&"adjustable") => refuse("its voltage is set by two resistors, which your circuit doesn't have".to_owned()),
                Some(j) if self.does(j) => refuse(format!("it lacks something that yours has: {j}")),
                Some(j) => refuse(format!("it is for something else: {j}")),
            };
        }
        let all = self.jobs.iter().chain(&other.jobs).filter(|j| !j.starts_with("unknown"));
        match all.copied().find(|j| !is_same(&j)) {
            None => Ok(()),
            Some(_) => refuse(format!("it does something else: {} instead of {}", named(other), named(self))),
        }
    }

    /// What it needs and bears.
    pub fn limits(&self, facts: Option<&Facts>) -> Limits {
        let mut out = Limits::default();
        if let Some(f) = facts {
            // The point with the highest current counts, where there are several.
            let worst = |key: &str| f.all(key).iter().filter_map(|p| p.least).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))));
            out.add(Topic::Supply, worst("vin"), f.most("vin"));
            let gives = f.get("iout").map(|i| i.least.or(i.usual).or(i.most)).flatten().map(f64::abs);
            // Some sheets name the least current that it needs at its output.
            let told = self.figures.iter().filter(|f| f.unit == Unit::Amp).map(|f| f.most).fold(0.0, f64::max);
            out.add(Topic::Gives, None, gives.filter(|g| *g > told * 0.05));
            let surely_on = |key: &str| f.get(key).and_then(|v| v.most.or(v.least).or(v.usual));
            let surely_off = |key: &str| f.get(key).and_then(|v| v.least.or(v.most).or(v.usual));
            out.add(Topic::Starts, surely_on("en_up"), None);
            out.add(Topic::Stops, None, surely_off("en_down"));
            out.add(Topic::High, surely_on("vih"), None);
            out.add(Topic::Low, None, surely_off("vil"));
            out.add(Topic::Feedback, f.usual("vfb"), f.usual("vfb"));
            let drop = f.all("drop").iter().max_by(|a, b| a.at("a").unwrap_or(0.0).total_cmp(&b.at("a").unwrap_or(0.0)));
            out.add(Topic::Drop, None, drop.and_then(|d| d.most.or(d.usual)));
            out.add(Topic::Resistance, None, f.get("ron").and_then(|r| r.most.or(r.usual)));
        }
        let first = |unit: Unit, names: &[&str]| {
            let of = || self.figures.iter().filter(|f| f.unit == unit);
            let named = of().find(|f| name_of(f).is_some_and(|n| names.contains(&n)));
            named.or_else(|| of().find(|f| name_of(f).is_none()))
        };
        if self.is_single() {
            out.add(Topic::Across, None, first(Unit::Volt, &["Vds", "Vce", "Vrrm"]).map(|f| f.most));
            out.add(Topic::Through, None, first(Unit::Amp, &["Id", "Ic", "If"]).map(|f| f.most));
            out.add(Topic::Resistance, None, first(Unit::Ohm, &["resistance when on"]).map(|f| f.most));
            return out;
        }
        let of_supply = self.figures.iter().filter(|f| f.unit == Unit::Volt && Some(f.most) != self.gives);
        let supply = of_supply.clone().find(|f| f.least.is_some() && matches!(name_of(f), Some("input" | "supply")));
        let supply = supply.or_else(|| of_supply.clone().find(|f| f.least.is_some() && !f.of.contains(" output ")));
        if let Some(s) = supply {
            out.add(Topic::Supply, s.least, Some(s.most));
        }
        // `40V, 500mA` and `15V Max Input` of one that makes 3.3 V.
        if self.is_supply() && (self.gives.is_some() || self.does("adjustable")) {
            // One that is set by resistors has no voltage of its own, but a low one can be what it compares with.
            let above = self.gives.map_or(5.0, |gives| gives.abs() * 1.2);
            let most = of_supply.filter(|f| f.least.is_none() && matches!(name_of(f), None | Some("input")) && !f.of.contains(" output ") && f.most > above);
            out.add(Topic::Supply, None, most.map(|f| f.most).next());
        }
        if self.does("adjustable") && let Some(volts) = compares_with(&self.family, self.does("linear regulator")) {
            out.add(Topic::Feedback, Some(volts), Some(volts));
        }
        if self.is_supply() || self.does("switch") {
            let amps = self.figures.iter().filter(|f| f.unit == Unit::Amp && f.most > 0.009 && !f.of.contains(" iq ") && !f.of.contains(" limit "));
            out.add(Topic::Gives, None, amps.map(|f| f.most).next());
        }
        if let Some(volts) = self.gives {
            out.add(Topic::Output, Some(volts), Some(volts));
        }
        out
    }
}

/// What can take a fifth of the current is no stand-in for anybody.
const LEAST: f64 = 0.2;

/// What figures are of, by the words beside them.
const NAMED: &[(&str, &[&str])] = &[
    ("Id", &[" id "]),
    ("Vds", &[" vds "]),
    ("Ic", &[" ic "]),
    ("Vce", &[" vce ", " vceo "]),
    ("resistance when on", &[" rds ", " ron ", " rdson "]),
    ("If", &[" if "]),
    ("Vrrm", &[" vrrm ", " vr "]),
    ("input", &[" input "]),
    ("supply", &[" supply ", " vdd ", " vcc "]),
];

fn name_of(f: &Figure) -> Option<&'static str> {
    NAMED.iter().find(|(_, words)| words.iter().any(|w| f.of.contains(w))).map(|n| n.0)
}

/// Compares the figures in both descriptions.
pub fn compare(ours: &Nature, theirs: &Nature) -> Result<(Vec<Note>, f64), Refused> {
    let refuse = |text: String| Err(Refused::new(Reason::Value, text));
    let (mut notes, mut share) = (Vec::new(), 1.0f64);
    if theirs.is_low_voltage && !ours.is_low_voltage {
        notes.push(Note::less(Topic::Supply, "made for low voltages"));
    }
    if let (Some((_, a)), Some((_, b))) = (&ours.logic, &theirs.logic)
        && a != b
    {
        let own = |f: &str| if f.is_empty() { "the first family".to_owned() } else { format!("family {f}") };
        notes.push(Note::other(Topic::Other, format!("{} instead of {}: supply, levels and speed differ", own(b), own(a))));
    }
    if let Some(a) = ours.gives {
        // Another voltage would break what hangs on it.
        let is_same = |b: f64| (b / a - 1.0).abs() < 0.011;
        match theirs.gives {
            Some(b) if is_same(b) => {}
            Some(b) => return refuse(format!("it gives {} instead of {}", written(b, Unit::Volt), written(a, Unit::Volt))),
            None if theirs.orders.iter().any(|o| is_same(o.0)) => {}
            None if !theirs.orders.is_empty() => return refuse(format!("it is not made for {}", written(a, Unit::Volt))),
            None => return Err(Refused::new(Reason::Unknown, format!("no library says if it comes for {}", written(a, Unit::Volt)))),
        }
    }
    let is_exact = |n: &Nature| n.does("Zener") || n.does("protection");
    let has_memory = |f: &&Figure| f.unit == Unit::Bits;
    if let (Some(a), Some(b)) = (ours.figures.iter().find(has_memory), theirs.figures.iter().find(has_memory)) {
        if b.most < a.most * 0.999 {
            return refuse(format!("it holds {} instead of {}", written(b.most, b.unit), written(a.most, a.unit)));
        }
        if b.most > a.most * 1.001 {
            notes.push(Note::other(Topic::Other, format!("holds {} instead of {}", written(b.most, b.unit), written(a.most, a.unit))));
        }
    }
    if is_exact(ours) {
        let volts = |n: &Nature| n.figures.iter().find(|f| f.unit == Unit::Volt).map(|f| f.most);
        let (Some(a), Some(b)) = (volts(ours), volts(theirs)) else {
            return Err(Refused::new(Reason::Unknown, "no library says its voltage"));
        };
        if (a / b - 1.0).abs() > 0.011 {
            return refuse(format!("it is made for {} instead of {}", written(b, Unit::Volt), written(a, Unit::Volt)));
        }
    }
    for a in &ours.figures {
        // What it can make is no supply that it needs.
        let makes = |f: &Figure| f.unit == Unit::Volt && f.of.contains(" output ");
        if a.unit == Unit::Bits || makes(a) || Some(a.most) == ours.gives && a.unit == Unit::Volt {
            continue;
        }
        let name = name_of(a);
        let topic = match (a.unit, name) {
            (Unit::Volt, _) if ours.is_single() => Topic::Across,
            (Unit::Amp, _) if ours.is_single() => Topic::Through,
            (Unit::Ohm, _) => Topic::Resistance,
            (Unit::Volt, _) => Topic::Supply,
            (Unit::Amp, _) => Topic::Gives,
            _ => Topic::Other,
        };
        let same = |b: &&Figure| b.unit == a.unit && !makes(b) && name_of(b) == name && !(b.unit == Unit::Volt && Some(b.most) == theirs.gives);
        let only = |n: &Nature| n.figures.iter().filter(|f| f.unit == a.unit).count() == 1;
        // Chips for 5 V and for 3.3 V, where only one says that it is the supply.
        let is_supply = |f: &Figure| f.unit == Unit::Volt && f.least.is_none() && f.most < 6.0 && matches!(name_of(f), None | Some("supply"));
        let any = || theirs.figures.iter().find(|b| b.unit == a.unit).filter(|_| ours.is_single() && (only(ours) || only(theirs)));
        let is_chip = !ours.is_single() && ours.gives.is_none() && only(ours) && only(theirs) && is_supply(a);
        let supply = || theirs.figures.iter().find(|b| is_chip && is_supply(b));
        let Some(b) = theirs.figures.iter().find(same).or_else(any).or_else(supply) else {
            // The voltage that it bears must be known.
            if ours.is_single() && matches!(a.unit, Unit::Volt | Unit::Amp) {
                notes.push(Note::less(topic, format!("nobody says if it bears {}", written(a.most, a.unit))));
            }
            continue;
        };
        let of = name.map_or(String::new(), |n| format!("{n} "));
        let range = |f: &Figure| match f.least {
            Some(l) => format!("{} to {}", written(l, f.unit), written(f.most, f.unit)),
            None => written(f.most, f.unit),
        };
        let words = format!("{of}{} instead of {}", range(b), range(a));
        let is_less = b.most < a.most * 0.99;
        let is_more = b.most > a.most * 1.01;
        let note = match a.unit {
            Unit::Ohm if is_more => Note::less(topic, words),
            Unit::Ohm => continue,
            // A supply of 5 V alone is not better than one of 3.3 V.
            Unit::Volt if a.least.is_some() || b.least.is_some() => {
                let (from, to) = (b.least.unwrap_or(b.most), b.most);
                let is_within = from <= a.least.unwrap_or(a.most) * 1.01 && to >= a.most * 0.99;
                if is_within { continue } else { Note::less(topic, words) }
            }
            Unit::Volt if (name == Some("supply") || is_chip) && (is_less || is_more) => Note::less(topic, words),
            _ if is_less => {
                share = share.min(b.most / a.most);
                Note::less(topic, words)
            }
            _ => continue,
        };
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    if share < LEAST {
        let words = notes.iter().find(|n| n.is_less && matches!(n.topic, Topic::Through | Topic::Gives | Topic::Across | Topic::Other));
        return refuse(format!("it is far too weak: {}", words.map_or("its figures", Note::text)));
    }
    Ok((notes, share))
}

/// Compares what data sheets say.
pub fn compare_facts(ours: &Facts, theirs: &Facts) -> Result<Vec<Note>, Refused> {
    if let (Some(a), Some(b)) = (&ours.way, &theirs.way)
        && a != b
    {
        return Err(Refused::new(Reason::Job, format!("its data sheet calls it a {b}, yours is a {a}")));
    }
    let mut notes = Vec::new();
    // Whether more is better, how much may be lost before it is told, and what it is called.
    let all: [(&str, bool, f64, &str, Unit, Topic); 11] = [
        ("iout", true, 1.05, "gives", Unit::Amp, Topic::Gives),
        ("drop", false, 1.1, "loses", Unit::Volt, Topic::Drop),
        ("vos", false, 1.5, "offset", Unit::Volt, Topic::Other),
        ("gbw", true, 1.2, "bandwidth", Unit::Hertz, Topic::Other),
        ("ron", false, 1.2, "resistance when on", Unit::Ohm, Topic::Resistance),
        ("ron_high", false, 1.2, "resistance of the upper switch", Unit::Ohm, Topic::Resistance),
        ("ron_low", false, 1.2, "resistance of the lower switch", Unit::Ohm, Topic::Resistance),
        ("iq", false, 1.5, "needs", Unit::Amp, Topic::Other),
        ("iq_each", false, 1.5, "needs for each", Unit::Amp, Topic::Other),
        ("ioff", false, 3.0, "needs when off", Unit::Amp, Topic::Other),
        ("ilim", true, 1.1, "stops at", Unit::Amp, Topic::Gives),
    ];
    for (key, is_more_better, slack, name, unit, topic) in all {
        let value = |f: &Facts| {
            let limit = if is_more_better { f.get(key)?.usual } else { f.get(key)?.usual.or(f.get(key)?.most) };
            limit.or(f.get(key)?.most).or(f.get(key)?.least).map(f64::abs)
        };
        let (Some(a), Some(b)) = (value(ours), value(theirs)) else { continue };
        let is_worse = if is_more_better { b * slack < a } else { b > a * slack };
        if is_worse {
            notes.push(Note::less(topic, format!("{name} {} instead of {}", written(b, unit), written(a, unit))));
        }
    }
    let supply = |f: &Facts| (f.least("vin"), f.most("vin"));
    let ((a, z), (b, y)) = (supply(ours), supply(theirs));
    if let (Some(z), Some(y)) = (z, y)
        && y < z * 0.99
    {
        notes.push(Note::less(Topic::Supply, format!("input up to {} instead of {}", written(y, Unit::Volt), written(z, Unit::Volt))));
    }
    if let (Some(a), Some(b)) = (a, b)
        && b > a * 1.01
    {
        notes.push(Note::less(Topic::Supply, format!("input from {} instead of {}", written(b, Unit::Volt), written(a, Unit::Volt))));
    }
    if let (Some(a), Some(b)) = (ours.usual("vfb"), theirs.usual("vfb"))
        && (a / b - 1.0).abs() > 0.02
    {
        let words = format!("compares with {} instead of {}: its resistors change", written(b, Unit::Volt), written(a, Unit::Volt));
        notes.push(Note::less(Topic::Feedback, words));
    }
    let (a, b) = (Nature::default().limits(Some(ours)), Nature::default().limits(Some(theirs)));
    for (topic, words) in [(Topic::Starts, "starts at"), (Topic::High, "reads 1 from")] {
        if let (Some(a), Some(b)) = (a.least(topic), b.least(topic))
            && b > a * 1.05
        {
            notes.push(Note::less(topic, format!("{words} {} instead of {}", written(b, Unit::Volt), written(a, Unit::Volt))));
        }
    }
    for (topic, words) in [(Topic::Stops, "stops below"), (Topic::Low, "reads 0 up to")] {
        if let (Some(a), Some(b)) = (a.most(topic), b.most(topic))
            && b < a * 0.95
        {
            notes.push(Note::less(topic, format!("{words} {} instead of {}", written(b, Unit::Volt), written(a, Unit::Volt))));
        }
    }
    Ok(notes)
}
/// Only letters and digits, in capitals.
/// What a regulator of this name compares with. The LM317, the 1117 and their like hold 1.25 V between their output and
/// the pin for the resistors, whoever makes them.
fn compares_with(family: &str, is_linear: bool) -> Option<f64> {
    let mut read = include_str!("../data/compares.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(' '));
    if let Some((_, volts)) = read.find(|(name, _)| *name == family) {
        return volts.parse().ok();
    }
    let number: String = family.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    let is_usual = ["117", "217", "317", "338", "350", "1084", "1085", "1086", "1117", "1587"].contains(&&*number);
    (is_linear && is_usual).then_some(1.25)
}

pub fn letters(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect()
}
