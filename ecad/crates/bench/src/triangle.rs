//! Operational amplifiers and comparators by the pins of their symbols, which are called `+` and `-`
//! at all of them. So those work whose names are in no table as well.

use crate::known::{self, ChipKind};
use crate::view::View;
use ecad_roles::{PadRef, amps};
use ecad_schematic::PinKind;
use std::collections::BTreeMap;

/// Comparators, by the starts of their names, and how long they take, in nanoseconds.
const COMPARATORS: &str = "LM393 1300 LM2903 1300 LM339 1300 LM2901 1300 LMV393 300 LMV339 300 LMV331 300 TL331 1300 \
    LM311 200 LM211 200 LM111 200 LM319 80 LM397 900 LMV7219 7 LMV7235 45 LMV7239 45 LMV7271 800 LMV7272 800 LMV7275 800 \
    LMV761 200 LMV762 200 TLV3011 6000 TLV3012 6000 TLV3201 40 TLV3202 40 TLV3401 80000 TLV3402 80000 TLV3404 80000 \
    TLV3491 6000 TLV3492 6000 TLV3501 5 TLV3502 5 TLV3601 3 TLV3603 3 TLV3605 1 TLV1701 560 TLV1702 560 TLV1704 560 \
    TLV1805 250 TLV7011 260 TLV7021 260 TLV7031 3000 TLV7041 3000 TLV7211 4000 TLC3702 2700 TLC3704 2700 TLC393 2500 \
    TLC339 2500 TLC372 200 TLC374 200 TS331 210 TS391 1300 TS393 1300 TS3011 8 TS3021 40 TS3022 40 TS861 500 \
    MCP6541 4000 MCP6542 4000 MCP6543 4000 MCP6544 4000 MCP6546 4000 MCP6547 4000 MCP6548 4000 MCP6549 4000 \
    MCP6561 56 MCP6562 56 MCP6564 56 MCP6566 56 MCP6567 56 MCP6569 56 MCP6567 56 LT1011 150 LT1716 3000 LT1719 5 \
    LT1720 5 LT1721 5 LT1711 5 LT1713 5 LTC1440 8000 LTC1540 50000 LTC6702 500 LTC6752 3 LTC6754 2 MAX941 80 MAX942 80 \
    MAX944 80 MAX961 5 MAX962 5 MAX985 450 MAX986 450 MAX987 220 MAX988 220 MAX9021 3000 MAX9022 3000 MAX9024 3000 \
    MAX40 900 ADCMP600 4 ADCMP601 4 ADCMP602 4 ADCMP603 4 ADCMP608 40 ADCMP609 40 AD8561 7 AD8564 7 AD8611 4 AD8612 4 \
    AD790 45 NCS2200 1000 NCS2250 50 NCS3402 40000 NCV2903 1300 NCV2200 1000 KA319 80 KA393 1300 BA10393 1300 CA3290 1300 \
    MIC845 20000 MIC833 20000 ADCMP391 5000 ADCMP392 5000 ADCMP393 5000";

/// Those whose pins look the same and that do something else: they give a current, or have a
/// resistor for their gain inside or beside them.
const OTHERS: [&str; 34] = [
    "CA3080", "LM13600", "LM13700", "AS13704", "OPA660", "OPA860", "OPA861", "INA", "MAX408", "MAX407", "MAX417", "MAX419",
    "AD820", "AD821", "AD841", "AD62", "AD822", "AD842", "AD827", "AD830", "LT610", "LTC610", "LT199", "LTC199", "LT611",
    "LMP860", "LMP864", "TSC", "ZXCT", "NCS21", "MCP6C", "LTC2053", "MAX441", "TPA",
];

/// How long a comparator takes, in seconds. None if it isn't one by its name.
pub(crate) fn delay(names: &str) -> Option<f64> {
    let words = || names.split(|c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ')' | ','));
    let mut table = COMPARATORS.split_whitespace();
    let pairs = std::iter::from_fn(|| Some((table.next()?, table.next()?)));
    let fits = pairs.filter(|(name, _)| words().any(|w| w.starts_with(name)));
    let (_, time) = fits.max_by_key(|p| p.0.len())?;
    Some(time.parse::<f64>().ok()? * 1e-9)
}

/// A pin as its symbol has it, with its name in capitals.
#[derive(Clone, Debug)]
pub(crate) struct Pin {
    pub number: String,
    pub name: String,
    pub kind: Option<PinKind>,
    /// Whether it leads anywhere.
    pub is_used: bool,
}

/// The amplifiers or comparators in one chip, by the places of their pins.
#[derive(Clone, Debug)]
pub(crate) struct Triangles {
    /// Plus, minus and output of each.
    pub places: Vec<[usize; 3]>,
    pub high: usize,
    pub low: usize,
    pub is_comparator: bool,
    /// Whether outputs only pull down.
    pub is_open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Leg {
    Plus,
    Minus,
    Out,
}

/// Which pins, by number and what they are, belong together: three neighbours do, in almost all
/// packages. In the usual one with four comparators the outputs are at the corners.
fn groups(legs: &[(u32, Leg)]) -> Option<Vec<[usize; 3]>> {
    let find = |own: &[usize]| {
        let one = |leg| own.iter().copied().find(|&i| legs[i].1 == leg);
        Some([one(Leg::Plus)?, one(Leg::Minus)?, one(Leg::Out)?])
    };
    let mut order: Vec<usize> = (0..legs.len()).collect();
    order.sort_by_key(|&i| legs[i].0);
    let near: Option<Vec<_>> =
        if legs.len().is_multiple_of(3) { order.chunks(3).map(find).collect() } else { None };
    near.or_else(|| {
        let at = |n: u32| legs.iter().position(|l| l.0 == n);
        let four = [[2, 4, 5], [1, 6, 7], [14, 8, 9], [13, 10, 11]];
        let all = four.map(|own| find(&[at(own[0])?, at(own[1])?, at(own[2])?]));
        (legs.len() == 12).then(|| all.into_iter().collect())?
    })
}

/// The same for a part of a board.
pub(crate) fn of(v: &View, part: u32) -> Option<Triangles> {
    let pin = |r: PadRef| {
        let pad = v.roles.pad(r);
        let is_used = v.on(v.net(r)).len() > 1;
        Pin { number: pad.number.clone(), name: v.pin(r), kind: pad.pin, is_used }
    };
    let pins: Vec<Pin> = v.by_number(part).into_iter().map(pin).collect();
    find(&v.names(part), &pins)
}

/// The amplifiers or comparators of a chip, if its pins tell of nothing else.
pub(crate) fn find(names: &str, pins: &[Pin]) -> Option<Triangles> {
    let mut words = names.split(|c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ')' | ','));
    if words.any(|w| OTHERS.iter().any(|o| w.starts_with(o))) {
        return None;
    }
    // Something else belongs to these.
    if pins.iter().any(|p| matches!(&*p.name, "RG" | "REF" | "REF1" | "REF2" | "Q")) {
        return None;
    }
    let supply = |names: &[&str]| {
        let is_one = |k: &usize| pins[*k].name.replace(['_', '{', '}', '~'], "").split('/').any(|n| names.contains(&n));
        let own = || (0..pins.len()).filter(is_one);
        own().find(|&k| pins[k].is_used).or_else(|| own().next())
    };
    let high = supply(&["V+", "VS+", "+VS", "VCC", "VDD", "VS", "VCC+", "+VCC", "VDD+", "+V", "VPOS", "VP"])?;
    let low = supply(&["V-", "VS-", "-VS", "VEE", "VSS", "GND", "VCC-", "-VCC", "VDD-", "-V", "VNEG", "VN"])?;
    let places = places(pins, false).or_else(|| is_named(names).then(|| numbered(pins)).flatten())?;
    let is_open = pins[places[0][2]].kind == Some(PinKind::OpenCollector) || pulls_down(names);
    let is_comparator = is_open || delay(names).is_some();
    Some(Triangles { places, high, low, is_comparator, is_open })
}

/// Whether a name is that of an amplifier or comparator, whatever its pins are called.
fn is_named(names: &str) -> bool {
    let is_kind = |k: ChipKind| matches!(k, ChipKind::Amplifiers(_) | ChipKind::Comparators(_));
    known::chip(names).is_some_and(|c| is_kind(c.kind)) || amps::find(names).is_some() || delay(names).is_some()
}

/// Whether a comparator only pulls down, if the symbol doesn't say so.
fn pulls_down(names: &str) -> bool {
    matches!(known::chip(names).map(|c| c.kind), Some(ChipKind::Comparators(_)))
}

/// The same for pins that have the number or letter of their amplifier in their names, as `1IN+`, `INA-`,
/// `IN2+`, `+IN1` and `OUTB`.
fn numbered(pins: &[Pin]) -> Option<Vec<[usize; 3]>> {
    let mut units: BTreeMap<char, [Option<usize>; 3]> = BTreeMap::new();
    for (k, pin) in pins.iter().enumerate() {
        let name = pin.name.replace(['_', '{', '}', '~', ' '], "");
        let is_unit = |c: char| matches!(c, '1'..='4' | 'A'..='D');
        // What is left without the number has to be a name by itself.
        let of = |at: usize| {
            let unit = name[at..].chars().next().filter(|c| is_unit(*c))?;
            let leg = match &*format!("{}{}", &name[..at], &name[at + 1..]) {
                "IN+" | "+IN" | "+" => 0,
                "IN-" | "-IN" | "-" => 1,
                "OUT" | "VOUT" | "VO" => 2,
                _ => return None,
            };
            Some((unit, leg))
        };
        let Some((unit, leg)) = (0..name.len()).filter(|&i| name.is_char_boundary(i)).find_map(of) else { continue };
        units.entry(unit).or_default()[leg] = Some(k);
    }
    let all: Option<Vec<[usize; 3]>> = units.values().map(|u| Some([u[0]?, u[1]?, u[2]?])).collect();
    all.filter(|a| !a.is_empty())
}

/// The places of plus, minus and output of every amplifier. `is_wide`: also with names that other chips
/// use as well.
pub(crate) fn places(pins: &[Pin], is_wide: bool) -> Option<Vec<[usize; 3]>> {
    let mut legs = Vec::new();
    for (k, pin) in pins.iter().enumerate() {
        let is_silent = matches!(pin.kind, Some(PinKind::NoConnect | PinKind::Passive | PinKind::Free));
        let leg = match &*pin.name {
            "VIN+" | "+VIN" | "RS+" if is_wide => Leg::Plus,
            "VIN-" | "-VIN" | "RS-" if is_wide => Leg::Minus,
            "VOUT" if is_wide => Leg::Out,
            "+" | "IN+" | "+IN" => Leg::Plus,
            "-" | "IN-" | "-IN" => Leg::Minus,
            "OUT" => Leg::Out,
            // Its symbol leaves the name of the output away.
            name if (name.is_empty() || name == pin.number) && !is_silent => Leg::Out,
            _ => continue,
        };
        legs.push((k, (pin.number.parse::<u32>().unwrap_or(k as u32 + 1), leg)));
    }
    let own: Vec<(u32, Leg)> = legs.iter().map(|l| l.1).collect();
    let places = groups(&own).filter(|g| !g.is_empty())?;
    Some(places.iter().map(|g| g.map(|i| legs[i].0)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_belong_together() {
        use Leg::{Minus, Out, Plus};
        // LM358, then LM339.
        let two = [(1, Out), (2, Minus), (3, Plus), (5, Plus), (6, Minus), (7, Out)];
        assert_eq!(groups(&two).unwrap(), [[2, 1, 0], [3, 4, 5]]);
        let four = [
            (1, Out), (2, Out), (4, Minus), (5, Plus), (6, Minus), (7, Plus),
            (8, Minus), (9, Plus), (10, Minus), (11, Plus), (13, Out), (14, Out),
        ];
        assert_eq!(groups(&four).unwrap()[0], [3, 2, 1]);
        assert_eq!(groups(&four[..5]), None);
    }

    /// OPA2192, LM339 and TLV2254 as the makers of parts for download draw them.
    #[test]
    fn numbers_in_the_names_tell_as_well() {
        let pins = |all: &str| -> Vec<Pin> {
            let one = |(i, name): (usize, &str)| Pin { number: (i + 1).to_string(), name: name.to_owned(), kind: None, is_used: true };
            all.split(' ').enumerate().map(one).collect()
        };
        let own = find("OPA2192IDGK", &pins("OUTA -INA +INA V- +INB -INB OUTB V+")).unwrap();
        assert_eq!((own.places, own.high, own.low, own.is_comparator), (vec![[2, 1, 0], [4, 5, 6]], 7, 3, false));
        let own = find("863-LM339DR2G", &pins("OUT2 OUT1 VCC IN1- IN1+ IN2- IN2+ IN3- IN3+ IN4- IN4+ GND OUT4 OUT3")).unwrap();
        assert_eq!((own.places[0], own.places[3], own.is_open), ([4, 3, 1], [10, 9, 12], true));
        let quad = "1OUT 1IN- 1IN+ VDD+ 2IN+ 2IN- 2OUT 3OUT 3IN- 3IN+ VDD-/GND 4IN+ 4IN- 4OUT";
        assert_eq!(find("TLV2254AIDR", &pins(quad)).unwrap().places.len(), 4);
        // Drivers of motors have pins of such names as well.
        assert!(find("DRV8833", &pins("OUTA -INA +INA V- +INB -INB OUTB V+")).is_none());
    }

    #[test]
    fn comparators_are_told_by_their_names() {
        assert_eq!(delay("TLV3501AIDBV"), Some(5e-9));
        assert_eq!(delay("LM358"), None);
    }
}
