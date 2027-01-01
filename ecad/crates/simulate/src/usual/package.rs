//! Diodes and transistors, one or several in a package, joined as the names of their pins say.

use super::fitted::Bipolar;
use super::{About, StandIn, made};
use ecad_roles::names::{light, N_FIELD, NPN, P_FIELD, PNP, ZENER, has, is_schottky, zener_volts};
use ecad_schematic::{LibPin, LibSymbol, PinKind};
use std::collections::BTreeMap;
use std::fmt::Write;

/// What a pin is of which part in the package: `S1/D2` is two of these.
#[derive(Clone, PartialEq, Debug)]
struct Role {
    letter: char,
    part: String,
}

/// Reads the name of a pin as the letters of a diode (A, K) or a transistor. Empty if it is something else.
fn roles(name: &str, letters: &str) -> Vec<Role> {
    let mut out: Vec<Role> = Vec::new();
    let name = name.to_uppercase();
    let name = match name.as_str() {
        "ANODE" => "A",
        "CATHODE" | "KATHODE" => "K",
        // The source of a high transistor has a pin of its own for its driver.
        "SS" | "KS" | "SK" | "DS" | "PS" | "SENSE" if letters.contains('S') => "S",
        "C" if letters == "AK" => "K",
        name => name,
    };
    for c in name.chars().filter(|c| !matches!(c, '/' | '_' | ' ' | '-')) {
        match out.last_mut() {
            Some(last) if c.is_ascii_digit() => last.part.push(c),
            // `GN` and `SP`: the N and the P one.
            Some(last) if matches!(c, 'N' | 'P') && last.part.is_empty() => last.part.push(c),
            _ if letters.contains(c) => out.push(Role { letter: c, part: String::new() }),
            _ => return Vec::new(),
        }
    }
    out
}

/// The pins of one part in a package by their letters.
type One<'a> = BTreeMap<char, Vec<&'a str>>;

/// The parts in a package. The first word says whose they are: `1`, `2`, `N`, or the unit.
fn parts<'a>(pins: &[&'a LibPin], letters: &str) -> Option<Vec<(String, One<'a>)>> {
    let mut all: BTreeMap<(u32, String), One> = BTreeMap::new();
    for pin in pins {
        let name = pin.name.trim_matches('~');
        if matches!(pin.kind, PinKind::NoConnect) || matches!(name, "NC" | "CASE" | "N/C") {
            continue;
        }
        let roles = roles(name, letters);
        if roles.is_empty() {
            return None;
        }
        for role in roles {
            let part = all.entry((pin.unit, role.part)).or_default();
            part.entry(role.letter).or_default().push(&pin.number);
        }
    }
    // Pins that stand on each unit belong to all.
    let of_all: Vec<((u32, String), One)> = all.iter().filter(|(k, _)| k.0 == 0).map(|(k, v)| (k.clone(), v.clone())).collect();
    let count = pins.iter().map(|p| p.unit).max().unwrap_or(0);
    if count > 0 && !of_all.is_empty() {
        all.retain(|k, _| k.0 != 0);
        for ((_, part), pins) in of_all {
            for unit in 1..=count {
                let one = all.entry((unit, part.clone())).or_default();
                pins.iter().for_each(|(letter, numbers)| one.entry(*letter).or_default().extend(numbers));
            }
        }
    }
    let is_whole = |one: &One| letters.chars().all(|l| one.contains_key(&l));
    // A pin without a number belongs to all that have one: two transistors with one source.
    let bare: Vec<u32> = all.iter().filter(|(k, one)| k.1.is_empty() && !is_whole(one)).map(|(k, _)| k.0).collect();
    for unit in bare {
        let numbered: Vec<_> = all.keys().filter(|k| k.0 == unit && !k.1.is_empty()).cloned().collect();
        if numbered.is_empty() {
            continue;
        }
        let shared = all.remove(&(unit, String::new())).unwrap_or_default();
        for key in numbered {
            let one = all.entry(key).or_default();
            shared.iter().for_each(|(letter, numbers)| one.entry(*letter).or_default().extend(numbers));
        }
    }
    // The pins of a part can stand on several units.
    if !all.values().all(is_whole) && all.keys().all(|k| !k.1.is_empty()) {
        let mut joined: BTreeMap<(u32, String), One> = BTreeMap::new();
        for ((_, part), one) in &all {
            let new = joined.entry((0, part.clone())).or_default();
            one.iter().for_each(|(letter, numbers)| new.entry(*letter).or_default().extend(numbers));
        }
        if joined.values().all(is_whole) {
            all = joined;
        }
    }
    // `C2` beside B, C and E is only another pin of the collector.
    if all.values().filter(|one| is_whole(one)).count() == 1 && !all.values().all(is_whole) {
        let (whole, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, one)| is_whole(one));
        let (key, mut one) = whole.into_iter().next()?;
        rest.into_iter().flat_map(|(_, r)| r).for_each(|(l, n)| one.entry(l).or_default().extend(n));
        return Some(vec![(key.1, one)]);
    }
    Some(all.into_iter().map(|((unit, part), one)| (if part.is_empty() { unit.to_string() } else { part }, one)).collect())
}

/// Two numbers in the order in which a part has them, joined for the name of a model.
fn joined(one: &One, letters: &str) -> Option<String> {
    let all: Option<Vec<&str>> = letters.chars().map(|l| one.get(&l)?.first().copied()).collect();
    all.map(|all| all.join("-"))
}

/// A model that is told in its name: the parts, and pins that are the same inside.
fn package(parts: &[String], same: &[Vec<&str>], says: String) -> StandIn {
    let mut words = parts.to_vec();
    words.extend(same.iter().filter(|s| s.len() > 1).map(|s| format!("same:{}", s.join("-"))));
    let mut pins: Vec<String> = Vec::new();
    for number in words.iter().filter_map(|w| w.split_once(':')).flat_map(|(_, n)| n.split('-')) {
        if !pins.iter().any(|p| p == number) {
            pins.push(number.to_owned());
        }
    }
    let told: Vec<String> = pins.iter().map(|n| format!("{n}=p{n}")).collect();
    made(&format!("package/{}", words.join("+")), told.join(" "), says)
}

fn count(count: usize) -> String {
    match count {
        2 => "two".to_owned(),
        3 => "three".to_owned(),
        4 => "four".to_owned(),
        n => n.to_string(),
    }
}

/// Several diodes in one package.
/// Rectifiers of four diodes, or of six for three phases.
fn bridge(about: &About, lib: &LibSymbol) -> Option<StandIn> {
    let pins: Vec<&LibPin> = lib.pins.iter().filter(|p| p.body <= 1 && p.kind != PinKind::NoConnect).collect();
    if !about.all.contains("BRIDGE") || !matches!(pins.len(), 4 | 5) || !has(&about.all, &["DIODE", "RECTIFIER"]) {
        return None;
    }
    let one = |name: &str| pins.iter().find(|p| p.name == name).map(|p| p.number.as_str());
    let (plus, minus) = (one("+")?, one("-")?);
    let mut words = Vec::new();
    for pin in pins.iter().filter(|p| p.name != "+" && p.name != "-") {
        words.push(format!("silicon:{}-{plus}", pin.number));
        words.push(format!("silicon:{minus}-{}", pin.number));
    }
    let says = format!("a rectifier of {} common silicon diodes", count(words.len()));
    Some(package(&words, &[], says))
}

/// Lights of several colours, or several of one.
fn lights(about: &About, lib: &LibSymbol) -> Option<StandIn> {
    let is_pin = |p: &&LibPin| p.body <= 1 && p.kind != PinKind::NoConnect && !matches!(&*p.name, "NC" | "PAD" | "EP");
    let pins: Vec<&LibPin> = lib.pins.iter().filter(is_pin).collect();
    if !about.is_called(&["LED", "LEDS"]) || pins.len() < 3 {
        return None;
    }
    // Which light, whether this is its anode, and its pin. Without a name of its own a pin belongs to all.
    let mut ends: Vec<((u32, String), bool, &str)> = Vec::new();
    let has_common = |c: char| pins.iter().any(|p| p.name.eq_ignore_ascii_case(&c.to_string()));
    for pin in &pins {
        let name = pin.name.to_uppercase().replace(['_', '-', '+'], "");
        let (own, side): (String, String) = name.chars().partition(|c| !matches!(c, 'A' | 'K'));
        let is_anode = match side.as_str() {
            "A" => true,
            "K" => false,
            "" if has_common('A') => false,
            "" if has_common('K') => true,
            _ => return None,
        };
        let is_light = own.chars().all(|c| matches!(c, 'R' | 'G' | 'B' | 'W' | 'Y') || c.is_ascii_digit());
        if own.len() > 2 || !is_light {
            return None;
        }
        ends.push(((pin.unit, own), is_anode, &pin.number));
    }
    let mut words = Vec::new();
    let mut names: Vec<&(u32, String)> = ends.iter().map(|e| &e.0).filter(|k| !k.1.is_empty() || lib.units > 1).collect();
    names.sort();
    names.dedup();
    for name in names {
        let of = |is_anode: bool| {
            let own = ends.iter().find(|e| &e.0 == name && e.1 == is_anode);
            own.or_else(|| ends.iter().find(|e| e.0.1.is_empty() && e.1 == is_anode)).map(|e| e.2)
        };
        let color = match name.1.chars().next() {
            Some('R') => "RED LED".to_owned(),
            Some('G') => "GREEN LED".to_owned(),
            Some('B') => "BLUE LED".to_owned(),
            Some('W') => "WHITE LED".to_owned(),
            Some('Y') => "YELLOW LED".to_owned(),
            _ => about.all.clone(),
        };
        words.push(format!("light,{}:{}-{}", light(&color).0, of(true)?, of(false)?));
    }
    if words.is_empty() {
        return None;
    }
    let says = format!("{} common LEDs in one package", count(words.len()));
    Some(package(&words, &[], says))
}

/// Several resistors in one package, each by itself or all to one pin.
pub(super) fn resistors(about: &About, lib: &LibSymbol) -> Option<StandIn> {
    if !about.reference.starts_with('R') || !has(&about.all, &["RESISTOR NETWORK", "RESISTOR ARRAY", "RESISTOR PACK"]) {
        return None;
    }
    let ohms = ecad_roles::value::number(&about.value).filter(|v| *v > 0.0)?;
    let pins: Vec<&LibPin> = lib.pins.iter().filter(|p| p.body <= 1 && p.kind != PinKind::NoConnect).collect();
    let common = pins.iter().find(|p| p.name.eq_ignore_ascii_case("common")).map(|p| p.number.as_str());
    let mut words = Vec::new();
    for pin in &pins {
        if let Some(name) = pin.name.strip_suffix(".1") {
            let other = pins.iter().find(|p| p.name.strip_suffix(".2") == Some(name))?;
            words.push(format!("r,{ohms}:{}-{}", pin.number, other.number));
        } else if let Some(common) = common.filter(|c| *c != pin.number) {
            words.push(format!("r,{ohms}:{common}-{}", pin.number));
        } else if common.is_none() && !pin.name.ends_with(".2") {
            return None;
        }
    }
    let says = format!("{} resistors of {}Ω in one package", count(words.len()), told_ohms(ohms));
    (!words.is_empty()).then(|| package(&words, &[], says))
}

pub(super) fn diodes(about: &About, lib: &LibSymbol) -> Option<StandIn> {
    if let Some(bridge) = bridge(about, lib).or_else(|| lights(about, lib)) {
        return Some(bridge);
    }
    if about.is_called(&["TVS", "SURGE", "ESD", "LED", "LEDS", "TRANSIENT", "THYRISTOR", "SCR", "TRIAC", "DIAC"]) {
        return None;
    }
    let is_diode = about.reference.starts_with('D') || has(&about.all, &["DIODE", "SCHOTTKY", "ZENER", "RECTIFIER"]);
    let pins: Vec<&LibPin> = lib.pins.iter().filter(|p| p.body <= 1 && p.kind != PinKind::NoConnect && p.name != "NC").collect();
    if !is_diode || pins.len() < 3 {
        return None;
    }
    let mut same: Vec<Vec<&str>> = Vec::new();
    // Anode and cathode of each.
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    let is_middle = |p: &&LibPin| matches!(&*p.name.to_uppercase(), "COM" | "COMMON");
    let is_bare = pins.iter().all(|p| matches!(&*p.name, "" | "~"));
    if pins.len() == 3 && (is_bare || pins.iter().any(is_middle)) {
        let mut numbers: Vec<&str> = pins.iter().map(|p| p.number.as_str()).collect();
        numbers.sort_unstable();
        let [a, b, middle] = numbers[..] else { return None };
        // The third pin is the common one, and the family or its last letter tells how.
        let value = about.value.trim_end_matches(['W', 'T']);
        let is = |words: &[&str], ends: &[&str]| has(&about.all, words) || ends.iter().any(|e| value.ends_with(e));
        pairs = if is(&["COMMON ANODE", "COM A"], &["-06"]) {
            vec![(middle, a), (middle, b)]
        } else if is(&["COMMON CATHODE", "COM C"], &["-05"]) || pins.iter().any(|p| p.name == "A2") {
            vec![(a, middle), (b, middle)]
        } else if is(&["SERIES"], &["-04", "S"]) {
            vec![(a, middle), (middle, b)]
        } else if value.ends_with('A') {
            vec![(middle, a), (middle, b)]
        } else if value.ends_with('C') {
            vec![(a, middle), (b, middle)]
        } else {
            return None;
        };
    } else {
        let are_two = has(&about.all, &["DUAL", "DOUBLE", "COMMON", "ARRAY", "TWIN", "PAIR", "DIODES"]) || about.value.ends_with("CT");
        let common = |name: &str| pins.iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| p.number.as_str());
        let (all_anodes, all_cathodes) = (common("CA"), common("CK").or(common("CC")));
        let own: Vec<&LibPin> = pins.iter().copied().filter(|p| !matches!(&*p.name.to_uppercase(), "CA" | "CK" | "CC")).collect();
        for (_, one) in parts(&own, "AK")? {
            let of = |l| one.get(&l).map_or(&[][..], Vec::as_slice);
            let (anodes, cathodes) = (of('A'), of('K'));
            match (anodes, cathodes) {
                (all, []) => pairs.extend(all.iter().filter_map(|a| Some((*a, all_cathodes.or_else(|| only(&own, 'K'))?)))),
                ([], all) => pairs.extend(all.iter().filter_map(|k| Some((all_anodes.or_else(|| only(&own, 'A'))?, *k)))),
                ([a], [k]) => pairs.push((a, k)),
                // Two anodes at one cathode are two diodes, or one with a second pin.
                ([a, b], [k]) if are_two => pairs.extend([(*a, *k), (*b, *k)]),
                ([a], [k, l]) if are_two => pairs.extend([(*a, *k), (*a, *l)]),
                (all, cathodes) => {
                    pairs.push((all[0], cathodes[0]));
                    same.extend([all.to_vec(), cathodes.to_vec()]);
                }
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    if pairs.is_empty() || pairs.iter().any(|(a, k)| a == k) {
        return None;
    }
    let (kind, says) = if has(&about.name, &ZENER) || about.all.contains("ZENER") {
        let volts = zener_volts(&about.value).or_else(|| zener_volts(&about.all))?;
        (format!("zener,{volts}"), format!("common diodes that hold {volts} V"))
    } else if is_schottky(&about.name) || about.all.contains("SCHOTTKY") {
        ("schottky".to_owned(), "common Schottky diodes".to_owned())
    } else {
        ("silicon".to_owned(), "common silicon diodes".to_owned())
    };
    let words: Vec<String> = pairs.iter().map(|(a, k)| format!("{kind}:{a}-{k}")).collect();
    let says = match pairs.len() {
        1 => says.replace("diodes", "diode").replacen("common", "a common", 1).replace(" hold ", " holds "),
        n => format!("{} {says} in one package", count(n)),
    };
    Some(package(&words, &same, says))
}

/// The only pin with this letter, whatever its number.
fn only<'a>(pins: &[&'a LibPin], letter: char) -> Option<&'a str> {
    let mut found = pins.iter().filter(|p| roles(&p.name, "AK").iter().any(|r| r.letter == letter));
    let first = found.next()?;
    found.next().is_none().then_some(first.number.as_str())
}

/// The kinds of the parts, as text says them: `Dual NPN/PNP`, or the N and the P one by their names.
fn is_second(about: &About, whose: &[&str], words: [&[&str]; 2], lists: [&[&str]; 2]) -> Option<Vec<bool>> {
    if whose.iter().all(|w| matches!(*w, "N" | "P")) {
        return Some(whose.iter().map(|w| *w == "P").collect());
    }
    // `Dual N- and P-Channel`.
    let text = about.all.replace([' ', '-', '&'], "").replace("AND", "/").replace("CHANNEL", "");
    for (pair, second) in [("N/P", false), ("P/N", true)] {
        if whose.len() > 1 && words[0].contains(&"N-CH") && text.split([',', '.']).any(|w| w.contains(pair)) {
            return Some((0..whose.len()).map(|i| (i % 2 == 1) != second).collect());
        }
    }
    // Only where a word begins: a `SIPMOS` isn't a PMOS.
    let begins = |w: &str| about.all.match_indices(w).map(|m| m.0).find(|&at| !about.all[..at].ends_with(|c: char| c.is_ascii_alphanumeric()));
    let first = |words: &[&str]| words.iter().filter_map(|w| begins(w)).min();
    match (first(words[0]), first(words[1])) {
        // One of each: they come in the order in which they are told.
        (Some(a), Some(b)) if whose.len() > 1 => Some((0..whose.len()).map(|i| (i % 2 == 1) == (a < b)).collect()),
        (Some(_), None) => Some(vec![false; whose.len()]),
        (None, Some(_)) => Some(vec![true; whose.len()]),
        _ => about.is_first(words[1], words[0], [lists[1], lists[0]]).map(|second| vec![second; whose.len()]),
    }
}

/// A resistance such as `21mOhm Ron`, `0.058 ohms Rds(on)`, `73 mOhm`.
fn ohms_on(text: &str) -> Option<f64> {
    let ends = ["OHM", "Ω", "Ω"].into_iter().flat_map(|unit| text.match_indices(unit)).map(|(at, _)| at);
    ends.filter_map(|at| {
        let before = text[..at].trim_end();
        let (before, factor) = match before.strip_suffix('M') {
            Some(rest) => (rest.trim_end(), 1e-3),
            None => (before, 1.0),
        };
        let start = before.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |i| i + 1);
        before[start..].parse::<f64>().ok().map(|v| v * factor)
    })
    .find(|v| (5e-5..100.0).contains(v))
}

/// The resistors in the base of a digital transistor, in ohms: before it, and from it to the emitter.
/// `4k7/47k`, `R1 = 10kohms, R2 = 10kohms`, `10k/NONE`.
fn base_resistors(text: &str) -> Option<(f64, f64)> {
    let number = |word: &str| -> Option<f64> {
        let word = word.trim().trim_end_matches("OHMS").trim_end_matches("OHM");
        if word.starts_with("NONE") || word.starts_with("OPEN") {
            return Some(0.0);
        }
        let end = word.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | 'K')).unwrap_or(word.len());
        let word = &word[..end];
        let (whole, part) = word.split_once('K')?;
        let part = if part.is_empty() { "0" } else { part };
        format!("{whole}.{part}").parse::<f64>().or_else(|_| whole.parse()).ok().map(|v| v * 1e3)
    };
    if let (Some(a), Some(b)) = (text.split("R1").nth(1), text.split("R2").nth(1)) {
        let value = |t: &str| {
            let text = t.trim_start_matches([' ', '=', ':']);
            // `220` has no unit.
            let plain = || text.split([' ', ',']).next()?.parse::<f64>().ok();
            number(&format!("{text} ")).or_else(plain)
        };
        return Some((value(a)?, value(b)?));
    }
    text.split([',', ' ']).filter_map(|word| word.split_once('/')).find_map(|(a, b)| {
        Some((number(&format!("{a} "))?, number(&format!("{b} "))?))
    })
}

/// One or several transistors in one package.
pub(super) fn transistors(about: &About, lib: &LibSymbol) -> Option<StandIn> {
    let pins: Vec<&LibPin> = lib.pins.iter().filter(|p| p.body <= 1).collect();
    bipolars(about, &pins).or_else(|| fields(about, &pins))
}

/// Pins of one part that have the same letter.
fn doubles<'a>(all: &[(String, One<'a>)]) -> Vec<Vec<&'a str>> {
    let mut out: Vec<Vec<&str>> = all.iter().flat_map(|(_, one)| one.values().cloned()).collect();
    out.iter_mut().for_each(|o| {
        o.sort_unstable();
        o.dedup();
    });
    out
}

fn bipolars(about: &About, pins: &[&LibPin]) -> Option<StandIn> {
    let is_igbt = about.all.contains("IGBT");
    let letters = if is_igbt { "CGE" } else { "CBE" };
    if about.all.contains("CURRENT MIRROR")
        && let [Some(c), Some(d), Some(e), Some(f)] = ["C1", "C2", "E1", "E2"].map(|n| pins.iter().find(|p| p.name == n).map(|p| &p.number))
    {
        let kind = if about.all.contains("PNP") { "pnp" } else { "npn" };
        let says = format!("two common {} transistors as a current mirror", kind.to_uppercase());
        return Some(package(&[format!("{kind}:{c}-{c}-{e}"), format!("{kind}:{d}-{c}-{f}")], &[], says));
    }
    let all = parts(pins, letters)?;
    let words: Option<Vec<String>> = all.iter().map(|(_, one)| joined(one, letters)).collect();
    let words = words.filter(|w| !w.is_empty())?;
    if is_igbt {
        let words: Vec<String> = words.iter().map(|w| format!("igbt:{w}")).collect();
        return Some(package(&words, &doubles(&all), "a common IGBT".to_owned()));
    }
    let whose: Vec<&str> = all.iter().map(|(w, _)| w.as_str()).collect();
    // Of `BD235` and `BD236`, the even ones are PNP.
    let by_number = || {
        let digits = about.value.strip_prefix("BD")?.get(..3)?.parse::<u32>().ok()?;
        Some(vec![digits % 2 == 0; whose.len()])
    };
    let is_pnp = is_second(about, &whose, [&["NPN"], &["PNP"]], [&NPN, &PNP]).or_else(by_number)?;
    let is_digital = has(&about.all, &["DIGITAL", "BIAS RESISTOR", "INPUT RESISTOR", "PREBIASED", "PRE-BIASED", "BIASED TRANS"]);
    let mut more = String::new();
    let mut tail = String::new();
    if is_digital {
        let known = base_resistors(&about.all);
        let has_one = has(&about.all, &["RESISTOR AT THE BASE"]);
        let (series, across) = known.unwrap_or((1e4, if has_one { 0.0 } else { 1e4 }));
        let _ = write!(more, ",{series},{across}");
        let side = if across > 0.0 { format!(" and {} kΩ to its emitter", across / 1e3) } else { String::new() };
        let guess = if known.is_none() { ", which is a guess" } else { "" };
        tail = format!(" with {} kΩ in its base{side}{guess}", series / 1e3);
    }
    let is_darlington = about.all.contains("DARLINGTON");
    let end = if is_darlington { "d" } else { "" };
    let kind = |pnp: bool| if pnp { "PNP" } else { "NPN" };
    // What the sheet says is of one transistor, without resistors.
    let way = if is_pnp[0] { "pnp" } else { "npn" };
    let facts = about.facts.as_deref().filter(|f| f.way.as_deref() == Some(way));
    let same = is_pnp.iter().all(|p| *p == is_pnp[0]) && !is_digital && !is_darlington;
    if let Some((facts, own)) = facts.filter(|_| same).and_then(|f| Some((f, Bipolar::of(f)?))) {
        let words: Vec<String> = words.iter().map(|w| format!("{way}f{}:{w}", own.told())).collect();
        let hertz = facts.get("ft").and_then(|f| f.usual.or(f.least)).unwrap_or_default();
        let hertz = if hertz < 1e9 { format!("{} MHz", hertz / 1e6) } else { format!("{} GHz", hertz / 1e9) };
        let what = match words.len() {
            1 => format!("an {} transistor", kind(is_pnp[0])),
            n => format!("{} {} transistors in one package", count(n), kind(is_pnp[0])),
        };
        let says = format!("{what} of {hertz}, fitted to the figures of its data sheet").replace("an PNP", "a PNP");
        return Some(package(&words, &doubles(&all), says));
    }
    let words: Vec<String> = words.iter().zip(&is_pnp)
        .map(|(w, &p)| format!("{}{end}{more}:{w}", kind(p).to_lowercase())).collect();
    let what = if is_darlington { "Darlington transistor" } else { "transistor" };
    let says = match &is_pnp[..] {
        [one] => format!("a common {} {what}{tail}", kind(*one)),
        [first, .., last] if first != last => format!("a common {} and a common {} {what}{tail}, in this order", kind(*first), kind(*last)),
        [first, ..] => format!("{} common {} {what}s in one package{}", count(is_pnp.len()), kind(*first), tail.replace("its", "each")),
        [] => return None,
    };
    Some(package(&words, &doubles(&all), says))
}

fn fields(about: &About, pins: &[&LibPin]) -> Option<StandIn> {
    let mut all = parts(pins, "DGS")?;
    // One gate is one transistor, with a source for the driver.
    if let [(_, first), rest @ ..] = &all[..]
        && !rest.is_empty()
        && rest.iter().all(|(_, one)| one.get(&'G') == first.get(&'G'))
    {
        let mut one = One::new();
        all.iter().flat_map(|(_, one)| one).for_each(|(letter, numbers)| one.entry(*letter).or_default().extend(numbers));
        all = vec![(String::new(), one)];
    }
    let words: Option<Vec<String>> = all.iter().map(|(_, one)| joined(one, "DGS")).collect();
    let words = words.filter(|w| !w.is_empty())?;
    let whose: Vec<&str> = all.iter().map(|(w, _)| w.as_str()).collect();
    let (n, p) = (["N-CH", "NMOS", "N-MOS", "N CH", "N‑CH", "E-MODE", "GAN"], ["P-CH", "PMOS", "P-MOS", "P CH"]);
    let is_p = is_second(about, &whose, [&n, &p], [&N_FIELD, &P_FIELD])?;
    let letter = |p: bool| if p { "P" } else { "N" };
    if about.all.contains("JFET") {
        let words: Vec<String> = words.iter().zip(&is_p).map(|(w, &p)| format!("{}jf:{w}", letter(p).to_lowercase())).collect();
        let says = format!("a common {}-channel JFET that turns off at 2 V", letter(is_p[0]));
        return Some(package(&words, &doubles(&all), says));
    }
    let told = ohms_on(&about.all);
    let (starts, ohms) = match () {
        () if about.all.contains("DEPLETION") => (-2.0, 10.0),
        () if has(&about.all, &["GAN"]) => (1.4, 0.05),
        () if has(&about.name, &["2N700", "BSS138", "BS170", "BSS84", "BSS123"]) => (1.6, 2.0),
        () if has(&about.all, &["IRF", "TO-220", "TO-247", "IRLZ", "STP"]) => (3.0, 0.03),
        () => (1.2, 0.04),
    };
    let ohms = told.unwrap_or(ohms);
    let words: Vec<String> = words.iter().zip(&is_p).map(|(w, &p)| format!("{}mos,{starts},{ohms}:{w}", letter(p).to_lowercase())).collect();
    let of = if told.is_some() { format!(" of {}Ω", told_ohms(ohms)) } else { String::new() };
    let says = match &is_p[..] {
        [one] => format!("a common {}-channel transistor{of}", letter(*one)),
        [first, .., last] if first != last => format!("a common {}-channel and a common {}-channel transistor{of}, in this order", letter(*first), letter(*last)),
        [first, ..] => format!("{} common {}-channel transistors{of} in one package", count(is_p.len()), letter(*first)),
        [] => return None,
    };
    Some(package(&words, &doubles(&all), says))
}

/// Ohms as people write them.
fn told_ohms(ohms: f64) -> String {
    let milli = (ohms * 1e6).round() / 1e3;
    if ohms < 1.0 { format!("{milli} m") } else { format!("{ohms} ") }
}

/// Seven or eight Darlington transistors that pull down, with diodes to a common pin, as the ULN2003 has them,
/// or that pull up.
pub(super) fn drivers(about: &About, lib: &LibSymbol) -> Option<StandIn> {
    if !has(&about.all, &["DARLINGTON", "TRANSISTOR ARRAY", "SOURCE DRIVER", "DRIVERS THAT PULL"]) {
        return None;
    }
    let of = |names: &[&str]| lib.pins.iter().find(|p| names.contains(&&*p.name.to_uppercase())).map(|p| p.number.as_str());
    let ground = of(&["GND"])?;
    let supply = of(&["VCC", "+VS", "VS"]);
    let input = |i: usize| of(&[&format!("I{i}"), &format!("IN{i}")]);
    let output = |i: usize| of(&[&format!("O{i}"), &format!("OUT{i}")]);
    let pairs: Vec<(&str, &str)> = (1..=8).map_while(|i| Some((input(i)?, output(i)?))).collect();
    if pairs.len() < 4 {
        return None;
    }
    let clamp = of(&["COM"]);
    // The first resistor of each family, for the voltage it is made for.
    let ohms = match () {
        () if has(&about.name, &["2002", "2802"]) => 10500.0,
        () if has(&about.name, &["2004", "2804"]) => 10500.0,
        () => 2700.0,
    };
    let words: Vec<String> = match (supply, clamp) {
        (Some(supply), None) => pairs.iter().map(|(i, o)| format!("source,{ohms}:{i}-{o}-{supply}-{ground}")).collect(),
        (_, Some(clamp)) => pairs.iter().map(|(i, o)| format!("sink,{ohms}:{i}-{o}-{ground}-{clamp}")).collect(),
        (None, None) => return None,
    };
    let way = if clamp.is_some() { "down, with their diodes" } else { "up" };
    let what = if about.all.contains("DARLINGTON") { "Darlington transistors" } else { "drivers" };
    let says = format!("{} {what} that pull {way}, with {} kΩ at each input", pairs.len(), ohms / 1e3);
    Some(package(&words, &[], says))
}

/// The content of such a model, and its pins.
pub(super) fn body(words: &str) -> Option<(String, String)> {
    let (mut pins, mut out): (Vec<String>, String) = (Vec::new(), String::new());
    let mut models: Vec<(String, String)> = Vec::new();
    for (i, word) in words.split('+').enumerate() {
        let (kind, numbers) = word.split_once(':')?;
        let nodes: Vec<String> = numbers.split('-').map(|n| format!("p{n}")).collect();
        for node in &nodes {
            if !pins.contains(node) {
                pins.push(node.clone());
            }
        }
        let on = nodes.join(" ");
        let mut values = kind.split(',');
        let kind = values.next()?;
        let values: Vec<f64> = values.map(str::parse).collect::<Result<_, _>>().ok()?;
        let mut model = |text: String| match models.iter().find(|(_, t)| *t == text) {
            Some((name, _)) => name.clone(),
            None => {
                models.push((format!("m{}", models.len() + 1), text));
                format!("m{}", models.len())
            }
        };
        match (kind, &values[..], &nodes[..]) {
            ("silicon", [], [_, _]) => _ = writeln!(out, "D{i} {on} {}", model(format!("d({})", super::SILICON))),
            ("schottky", [], [_, _]) => _ = writeln!(out, "D{i} {on} {}", model(format!("d({})", super::SCHOTTKY))),
            ("zener", [volts], [_, _]) => _ = writeln!(out, "D{i} {on} {}", model(format!("d(is=4n n=1.8 rs=1 bv={volts} ibv=5m)"))),
            ("light", [volts], [_, _]) => {
                let start = 0.01 / ((volts - 0.05) / 0.0517).exp();
                _ = writeln!(out, "D{i} {on} {}", model(format!("d(is={start:e} n=2 rs=5)")));
            }
            ("r", [ohms], [_, _]) => _ = writeln!(out, "R{i} {on} {ohms}"),
            ("same", [], [first, rest @ ..]) => {
                for (k, other) in rest.iter().enumerate() {
                    let _ = writeln!(out, "R{i}_{k} {first} {other} 1m");
                }
            }
            ("npn" | "pnp" | "npnd" | "pnpd", resistors, [c, b, e]) => {
                let name = model(format!("{}({})", &kind[..3], super::BIPOLAR));
                let mut base = b.clone();
                if let [series, across] = resistors {
                    base = format!("b{i}");
                    let _ = writeln!(out, "R{i}a {b} {base} {}", series.max(1.0));
                    if *across > 0.0 {
                        let _ = writeln!(out, "R{i}b {base} {e} {across}");
                    }
                }
                if kind.len() == 4 {
                    let _ = writeln!(out, "Q{i}a {c} {base} x{i} {name}\nQ{i}b {c} x{i} {e} {name} 20\nR{i}x {base} x{i} 8k\nR{i}y x{i} {e} 120");
                } else {
                    let _ = writeln!(out, "Q{i} {c} {base} {e} {name}");
                }
            }
            ("npnf" | "pnpf", values, [c, b, e]) => {
                let _ = writeln!(out, "Q{i} {c} {b} {e} {}", model(format!("{}({})", &kind[..3], Bipolar::read(values)?.model())));
            }
            ("nmos" | "pmos", [starts, ohms], [_, _, _]) => {
                let sign = if kind == "pmos" { "-" } else { "" };
                let starts = format!("{sign}{starts}").replace("--", "");
                let way = if kind == "pmos" { "pchan " } else { "" };
                let name = model(format!("vdmos({way}vto={starts} kp={} rd={} is=1p)", 2.0 / ohms, ohms / 2.0));
                let _ = writeln!(out, "M{i} {on} {name}");
            }
            ("njf" | "pjf", [], [_, _, _]) => {
                _ = writeln!(out, "J{i} {on} {}", model(format!("{kind}(vto=-2 beta=2m lambda=10m rd=10 rs=10)")));
            }
            // A field transistor and a junction, and the diode the other way.
            ("igbt", [], [c, g, e]) => {
                let (m, d) = (model("vdmos(vto=4.5 kp=20 rd=10m is=1p)".to_owned()), model("d(is=1n n=1.2 rs=10m)".to_owned()));
                let _ = writeln!(out, "D{i}a {c} x{i} {d}\nM{i} x{i} {g} {e} {m}\nD{i}b {e} {c} {d}");
            }
            ("sink", [ohms], [input, output, ground, clamp]) => {
                let (q, d) = (model(format!("npn({})", super::BIPOLAR)), model(format!("d({})", super::SILICON)));
                let _ = writeln!(
                    out,
                    "R{i}a {input} b{i} {ohms}\nQ{i}a {output} b{i} x{i} {q}\nQ{i}b {output} x{i} {ground} {q} 20\n\
                     R{i}b b{i} x{i} 7.2k\nR{i}c x{i} {ground} 3k\nD{i} {output} {clamp} {d}"
                );
            }
            ("source", [ohms], [input, output, supply, ground]) => {
                let (n, q, d) = (model(format!("npn({})", super::BIPOLAR)), model(format!("pnp({})", super::BIPOLAR)), model(format!("d({})", super::SILICON)));
                let _ = writeln!(
                    out,
                    "R{i}a {input} b{i} {ohms}\nR{i}b b{i} {ground} 10k\nQ{i}a c{i} b{i} {ground} {n}\nR{i}c c{i} g{i} 5k\n\
                     R{i}d {supply} g{i} 20k\nQ{i}b h{i} g{i} {supply} {q}\nQ{i}c {supply} h{i} {output} {n} 20\nR{i}e h{i} {output} 7k\n\
                     D{i} {ground} {output} {d}"
                );
            }
            _ => return None,
        }
    }
    for (name, text) in models {
        let _ = writeln!(out, ".model {name} {text}");
    }
    Some((pins.join(" "), out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_names_of_pins() {
        let read = |name, letters| -> Vec<String> { roles(name, letters).iter().map(|r| format!("{}{}", r.letter, r.part)).collect() };
        assert_eq!(read("S1/D2", "DGS"), ["S1", "D2"]);
        assert_eq!(read("K1A2", "AK"), ["K1", "A2"]);
        assert_eq!(read("GN", "DGS"), ["GN"]);
        assert_eq!(read("C", "AK"), ["K"]);
        assert_eq!(read("GND", "DGS"), ["GN", "D"]);
        assert!(read("VCC", "CBE").is_empty());
    }

    #[test]
    fn reads_figures() {
        assert_eq!(ohms_on("7.7A ID, DUAL N-CHANNEL MOSFET, 21MOHM RON"), Some(0.021));
        assert_eq!(ohms_on("60V VDS, 0.058 OHMS RDS(ON)"), Some(0.058));
        assert_eq!(ohms_on("RDSON 73 MOHM, 1.7A"), Some(0.073));
        assert_eq!(base_resistors("DIGITAL NPN TRANSISTOR, 4K7/47K, SOT-23"), Some((4700.0, 47000.0)));
        assert_eq!(base_resistors("DIGITAL NPN TRANSISTOR, 10K/NONE, SOT-23"), Some((10000.0, 0.0)));
        assert_eq!(base_resistors("DUAL, R1 = 10KOHMS, R2 = 47KOHMS, SOT"), Some((10000.0, 47000.0)));
    }
}
