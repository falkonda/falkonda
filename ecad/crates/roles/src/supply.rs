//! Which supply a regulator makes, and which one a chip can run from. Names say the first; the second is from
//! data sheets of the makers, for the families that are used most. What is not known here is `None`, and
//! nobody may guess it.

use ecad_say::{Said, say, word};
use ecad_schematic::{Design, Item, Nets, Node, PinKind, Power, stacked_numbers};
use ecad_sexpr::markup::level;
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

/// What a chip may be supplied with, in volts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub least: f64,
    pub most: f64,
    /// Said behind the numbers, such as `with its 16 MHz crystal`.
    pub when: &'static str,
}

impl Range {
    pub fn fits(&self, volts: f64) -> bool {
        (self.least..=self.most).contains(&volts)
    }

    /// `3 to 3.6 V`.
    pub fn words(&self) -> Said {
        let volts = say!("{least} to {most} V", least = self.least, most = self.most);
        volts.then(Said::known(self.when), " ")
    }
}

/// The output of a regulator with a fixed voltage.
#[derive(Clone, PartialEq, Debug)]
pub struct Rail {
    /// A place in `Design::parts`.
    pub part: usize,
    pub reference: String,
    /// The number of its pin.
    pub pin: String,
    pub volts: f64,
}

impl Rail {
    /// What people call such a supply: `+3V3`, `+5V`.
    pub fn name(&self) -> String {
        let whole = self.volts.trunc();
        match ((self.volts - whole) * 100.0).round() as i32 {
            0 => format!("+{whole}V"),
            part if part % 10 == 0 => format!("+{whole}V{}", part / 10),
            part => format!("+{whole}V{part:02}"),
        }
    }
}

/// Where a chip can get a supply from.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// From this one, and others that fit too.
    From(Rail, Vec<Rail>),
    /// There are regulators, but none makes what it needs.
    Unfit(Range, Vec<Rail>),
    /// Nobody here knows what the chip needs.
    Unknown(Vec<Rail>),
    /// There is no regulator, or it is not a pin for the usual supply of a chip.
    None,
}

impl Source {
    /// The supply that is missing, as the voltage that is there and the usual one that the chip can run from. Only
    /// if it can be made by stepping down.
    pub fn missing(&self) -> Option<(f64, f64)> {
        let Source::Unfit(range, rails) = self else { return None };
        let volts = [3.3, 5.0, 2.5, 1.8, 1.2, 12.0].into_iter().find(|v| range.fits(*v))?;
        let above = rails.iter().map(|r| r.volts).filter(|v| *v > volts + 0.5);
        above.min_by(f64::total_cmp).map(|from| (from, volts))
    }

    /// Why a chip does not run from the regulators that are there, without a full stop. Nothing if it can, or if
    /// there is none.
    pub fn why_not(&self, reference: &str) -> Option<Said> {
        let one = |r: &Rail| say!("{regulator} makes {volts} V", regulator = r.reference.clone(), volts = r.volts);
        let list = |all: &[Rail]| all.iter().map(one).reduce(|a, b| say!("{a} and {b}")).unwrap_or_default();
        match self {
            Source::Unfit(range, all) => Some(say!("{reference} needs {volts}, but {others}", volts = range.words(), others = list(all))),
            Source::Unknown(all) => {
                Some(say!("{}. The datasheet of {reference} says whether it can run from that", list(all)))
            }
            Source::From(..) | Source::None => None,
        }
    }
}

/// The voltage that the name of a fixed regulator ends with: `AMS1117-3.3`, `7805`, `TLV1117LV33`,
/// `XC6206P332`.
pub fn volts_of_name(name: &str) -> Option<f64> {
    let name = name.to_uppercase();
    let digits = |c: char| c.is_ascii_digit();
    let word = name.split(|c: char| c.is_whitespace() || c == '_').find(|w| w.contains(digits))?;
    if let Some(own) = by_family(word) {
        return own;
    }
    // `7805`, `LM78L05ACZ`, `L7912CV`.
    for (series, sign) in [("78", 1.0), ("79", -1.0)] {
        let Some(at) = word.find(series).filter(|&at| at <= 3) else { continue };
        let rest = word[at + 2..].trim_start_matches(|c: char| c.is_ascii_alphabetic());
        // `R-78E5.0-0.5`.
        let number: String = rest.chars().take_while(|c| digits(*c) || *c == '.').collect();
        if number.contains('.') {
            return number.parse::<f64>().ok().map(|v| v * sign);
        }
        let volts: String = rest.chars().take(2).collect();
        let is_known =
            matches!(&*volts, "05" | "06" | "08" | "09" | "10" | "12" | "15" | "18" | "24");
        if is_known && !word[..at].contains(digits) {
            return volts.parse::<f64>().ok().map(|v| v * sign);
        }
    }
    // `-3.3`, `-5.0V`, `-3V3`.
    for part in name.split(['-', '_', ' ']).skip(1) {
        let part = part.trim_end_matches('V').replace('V', ".");
        let number: String = part.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        if number.contains('.')
            && let Ok(volts) = number.parse::<f64>()
            && (0.5..=30.0).contains(&volts)
        {
            return Some(volts);
        }
    }
    // `MCP1700-3302E` has tenths of a volt first.
    if word.starts_with("MCP1")
        && let Some(code) = word.split('-').nth(1).and_then(|rest| rest.get(..3))
        && code.chars().all(digits)
    {
        return code[..2].parse::<f64>().ok().map(|v| v / 10.0);
    }
    // `SPX3819M5-L-3-3`.
    let ends: Vec<&str> = word.rsplit('-').take(3).collect();
    if let [tenths, whole, _] = ends[..]
        && tenths.len() == 1
        && let Ok(volts) = format!("{whole}.{tenths}").parse::<f64>()
        && (0.5..10.0).contains(&volts)
        && whole.len() == 1
    {
        return Some(volts);
    }
    // `LV33`, `C33`, `-33GB`: the last two digits that stand alone behind the number of the type.
    // Only voltages that are usual, as other digits mean anything.
    let runs: Vec<&str> =
        word.split(|c: char| !c.is_ascii_digit()).filter(|run| !run.is_empty()).collect();
    match runs.iter().skip(1).rfind(|run| run.len() == 2).copied()? {
        "12" => Some(1.2),
        "15" => Some(1.5),
        "18" => Some(1.8),
        "25" => Some(2.5),
        "28" => Some(2.8),
        "30" => Some(3.0),
        "33" => Some(3.3),
        "50" => Some(5.0),
        _ => None,
    }
}

static FAMILIES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let lines = include_str!("volts.txt").lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(|l| l.split_once(' ')).collect()
});

/// What a name tells in the way of its family. `Some(None)`: the family is known, and this one has no
/// fixed voltage.
fn by_family(word: &str) -> Option<Option<f64>> {
    let ends = (3..=word.len()).rev().filter(|&end| word.is_char_boundary(end));
    let mut is_known = false;
    for (start, way) in ends.filter_map(|end| FAMILIES.get_key_value(&word[..end])) {
        if let Some(volts) = way.strip_prefix('=') {
            return Some(volts.parse().ok());
        }
        let rest = &word[start.len()..];
        // `-3.3` tells it as it is.
        if rest.contains('.') {
            return None;
        }
        let digits = |text: &str| -> String { text.chars().take_while(char::is_ascii_digit).collect() };
        let mut runs = rest.split(|c: char| !c.is_ascii_digit()).filter(|run| run.len() > 1);
        let next = runs.next().unwrap_or_default();
        let part = |count: usize, unit: f64| next.get(..count)?.parse::<f64>().ok().map(|v| v / unit);
        let volts = match (*way, next.len()) {
            ("tenths", 3) if next.ends_with(['0', '5']) => part(3, 100.0),
            ("tenths", 2 | 4..) | ("code", 2..) => part(2, 10.0),
            ("whole", _) => match rest.split_once('-').map(|r| digits(r.1)).as_deref() {
                Some("33") => Some(3.3),
                Some(whole @ ("3" | "5" | "05" | "6" | "8" | "9" | "10" | "12" | "15" | "18" | "24")) => whole.parse().ok(),
                _ => return None,
            },
            ("last", _) => {
                let runs = rest.split(|c: char| !c.is_ascii_digit()).filter(|r| r.len() == 2);
                let last = runs.last().and_then(|r| r.parse::<f64>().ok());
                last.map(|v| if matches!(v as u32, 5..=15 | 24) { v } else { v / 10.0 })
            }
            _ => None,
        };
        // `01` stands for one that is set by resistors.
        if let Some(volts) = volts.filter(|v| *v >= 0.5) {
            return Some(Some(volts));
        }
        is_known = true;
    }
    is_known.then_some(None)
}

/// Starts of names, and the least and most volts at the main supply pins. The narrower range where a family
/// has several. Only what was read in a data sheet of the maker belongs here. The first that fits counts.
const TAKES: [(&str, f64, f64, &str); 39] = [
    // Modules and processors with radio.
    ("ESP32", 3.0, 3.6, ""),
    ("ESP8266", 3.0, 3.6, ""),
    ("ESP-", 3.0, 3.6, ""),
    ("NRF24L01", 1.9, 3.6, ""),
    ("RP2040", 3.14, 3.46, ""),
    // Up to 10 MHz at 2.7 V and 20 MHz at 4.5 V, evenly between them, and the usual crystal has 16 MHz.
    ("ATMEGA48", 3.8, 5.5, word!("with a 16 MHz crystal")),
    ("ATMEGA88", 3.8, 5.5, word!("with a 16 MHz crystal")),
    ("ATMEGA168", 3.8, 5.5, word!("with a 16 MHz crystal")),
    ("ATMEGA328", 3.8, 5.5, word!("with a 16 MHz crystal")),
    ("ATMEGA32U4", 4.5, 5.5, word!("with a 16 MHz crystal")),
    ("ATMEGA2560", 4.5, 5.5, word!("with a 16 MHz crystal")),
    ("ATTINY25", 2.7, 5.5, ""),
    ("ATTINY45", 2.7, 5.5, ""),
    ("ATTINY85", 2.7, 5.5, ""),
    ("ATSAMD21", 1.62, 3.63, ""),
    // Memories.
    ("24LC", 2.5, 5.5, ""),
    ("24AA", 1.8, 5.5, ""),
    ("AT24C", 2.7, 5.5, ""),
    // Sensors and clocks.
    ("BME280", 1.71, 3.6, ""),
    ("BMP280", 1.71, 3.6, ""),
    ("DS1307", 4.5, 5.5, ""),
    ("DS18B20", 3.0, 5.5, ""),
    // Between chips and cables.
    ("MAX485", 4.75, 5.25, ""),
    ("MAX3232", 3.0, 5.5, ""),
    ("MAX232", 4.5, 5.5, ""),
    ("MCP2551", 4.5, 5.5, ""),
    ("MCP2515", 2.7, 5.5, ""),
    ("SN65HVD230", 3.0, 3.6, ""),
    ("MCP23017", 1.8, 5.5, ""),
    ("MCP23S17", 1.8, 5.5, ""),
    ("MCP3008", 2.7, 5.5, ""),
    ("PCF8574", 2.5, 6.0, ""),
    // Timers and amplifiers.
    ("NE555", 4.5, 16.0, ""),
    ("LM555", 4.5, 16.0, ""),
    ("TLC555", 2.0, 15.0, ""),
    ("LM358", 3.0, 26.0, ""),
    ("LM324", 3.0, 26.0, ""),
    ("LM393", 2.0, 30.0, ""),
    ("MCP6002", 1.8, 6.0, ""),
];

/// The families of STM32 whose supply is 2 to 3.6 V. Those with an 8 at the end of their number, such as the
/// STM32F078, have a core that wants 1.8 V from outside.
fn stm32(name: &str) -> Option<Range> {
    let rest = name.strip_prefix("STM32")?;
    let family = rest.get(..2)?;
    let is_usual = ["F0", "F1", "F2", "F3", "F4", "F7", "G0", "G4", "H7", "L0", "L1", "L4"].contains(&family);
    let is_low = matches!(family, "F0" | "F3") && rest.as_bytes().get(3) == Some(&b'8');
    (is_usual && !is_low).then_some(Range { least: if family == "F0" { 2.4 } else { 2.0 }, most: 3.6, when: "" })
}

/// Logic with numbers from 74, by its family: `74HC595`, `SN74LVC1G08`.
fn logic(name: &str) -> Option<Range> {
    let rest = ["SN74", "CD74", "MC74", "74"].iter().find_map(|s| name.strip_prefix(s))?;
    let end = rest.find(|c: char| c.is_ascii_digit())?;
    let is_small = rest.get(end + 1..end + 2) == Some("G");
    let (least, most) = match &rest[..end] {
        "HC" => (2.0, 6.0),
        "HCT" | "AHCT" | "ACT" => (4.5, 5.5),
        "AHC" => (2.0, 5.5),
        "LS" => (4.75, 5.25),
        "LVC" if is_small => (1.65, 5.5),
        "LVC" => (1.65, 3.6),
        _ => return None,
    };
    Some(Range { least, most, when: "" })
}

/// Flash chips of Winbond, whose letter behind the number says the voltage: V is 3 V, W is 1.8 V.
fn flash(name: &str) -> Option<Range> {
    let rest = name.strip_prefix("W25Q")?.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.as_bytes().get(1) == Some(&b'V')).then_some(Range { least: 3.0, most: 3.6, when: "" })
}

/// What a chip with this name runs from, at its main supply pins.
pub fn takes(name: &str) -> Option<Range> {
    let name = name.to_uppercase();
    let listed = || {
        let (_, least, most, when) = *TAKES.iter().find(|t| name.starts_with(t.0))?;
        Some(Range { least, most, when })
    };
    stm32(&name).or_else(|| logic(&name)).or_else(|| flash(&name)).or_else(listed)
}

/// Whether a pin with this name is for the usual supply of a chip. What takes a battery, a motor or the input
/// of a converter has another name.
fn is_main(pin: &str) -> bool {
    const MAIN: [&str; 15] = [
        "VCC", "VDD", "AVCC", "AVDD", "VDDA", "DVCC", "DVDD", "IOVDD", "VDDIO", "VDD_IO", "VCCIO", "VLOGIC", "3V3",
        "VDD33", "V+",
    ];
    // `V_{DD}` is called the same.
    MAIN.contains(&&*level(pin).to_uppercase())
}

/// Whether a chip makes the voltage at this pin itself, so that it wants a capacitor there and nobody may feed it,
/// though its symbol says that it takes power.
pub fn makes_itself(pin: &str) -> bool {
    const OWN: [&str; 10] = ["VINT", "VCP", "CP1", "CP2", "INTVCC", "VCAP", "VCAP1", "VCAP2", "VCAP_1", "VCAP_2"];
    OWN.contains(&&*level(pin).to_uppercase())
}

/// Whether a library, or a symbol with its library, is of regulators and converters: those of KiCad, and those that
/// makers name like `SGMicro_DC-DC_Converters`.
pub fn is_regulator(id: &str) -> bool {
    let library = id.split(':').next().unwrap_or("");
    library.starts_with("Regulator_") || library.ends_with("_DC-DC_Converters") || library.ends_with("_Regulators")
}

/// Whether it lowers a voltage by turning the rest into heat.
fn is_linear(library: &str) -> bool {
    library == "Regulator_Linear" || library.ends_with("_Linear_Regulators")
}

/// Regulators that make a voltage below ground, though their names don't say so.
const BELOW: [&str; 8] = ["ADP718", "LT1964", "LT3015", "LT3090", "LT3091", "TPS723", "TPS7A30", "TPS7A33"];

/// The regulators of a design whose voltage is known. What is not fitted counts too, as it is only a variant.
pub fn rails(design: &Design) -> Vec<Rail> {
    regulators(design).filter_map(|(part, pin, volts)| Some((part, pin, volts?))).map(|(part, pin, volts)| {
        Rail { part, reference: design.parts[part].reference.clone(), pin, volts }
    }).collect()
}

/// Each regulator with the pin that gives, and the voltage if it is known.
fn regulators(design: &Design) -> impl Iterator<Item = (usize, String, Option<f64>)> + '_ {
    design.parts.iter().enumerate().filter_map(|(i, p)| {
        let symbol = design.symbol(p);
        let (library, name) = symbol.lib_id.split_once(':')?;
        let is_part = design.page(p.sheet).lib(symbol).is_some_and(|l| l.power == Power::No);
        let is_below = BELOW.iter().any(|b| name.to_uppercase().starts_with(b));
        if !is_regulator(library) || !is_part || is_below {
            return None;
        }
        let pin = design.pins(p).find(|q| q.kind == PinKind::PowerOut)?.pin.number.clone();
        // The value says more, as people change only that.
        let volts = volts_of_name(&p.value).or_else(|| volts_of_name(name));
        volts.is_none_or(|v| v > 0.0).then_some((i, pin, volts))
    })
}

/// The voltage in the name of a supply, as symbols have it: `+3V3`, `+5V`, `+3.3V`.
pub fn volts_of_symbol(name: &str) -> Option<f64> {
    let digits = name.strip_prefix('+')?;
    let is_plain = |t: &str| t.chars().all(|c| c.is_ascii_digit());
    let (whole, part) = digits.split_once('V')?;
    let number = match (whole.split_once('.'), part.is_empty()) {
        (None, _) if is_plain(whole) && is_plain(part) => format!("{whole}.{part}"),
        (Some((w, p)), true) if is_plain(w) && is_plain(p) => whole.to_owned(),
        _ => return None,
    };
    number.trim_end_matches('.').parse().ok().filter(|v| *v > 0.0)
}

/// Supplies whose symbol says the voltage and that something gives to: a converter behind its coil, a regulator
/// that is set by resistors, a plug. Those of `rails` are not among them.
pub fn named(design: &Design, nets: &Nets) -> Vec<Rail> {
    let known = rails(design);
    let part_of = |r: &str| design.parts.iter().position(|p| p.reference == r);
    let library = |i: usize| design.symbol(&design.parts[i]).lib_id.split(':').next().unwrap_or("");
    let is_maker = |i: usize| is_regulator(library(i)) || library(i).starts_with("Converter_");
    let stem = |r: &str, s: &str| r.strip_prefix(s).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let mut out: Vec<Rail> = Vec::new();
    for net in &nets.all {
        let volts = net.items.iter().find_map(|(_, item)| {
            let Item::Pin { part, .. } = *item else { return None };
            let part = &design.parts[part as usize];
            let is_symbol = design.page(part.sheet).lib(design.symbol(part)).is_some_and(|l| l.power != Power::No);
            volts_of_symbol(&part.value).filter(|_| is_symbol)
        });
        let Some(volts) = volts else { continue };
        let is_known = |n: &Node| known.iter().any(|r| r.reference == n.reference && is_pad(&r.pin, &n.pin));
        if net.nodes.iter().any(is_known) {
            continue;
        }
        let all = net.nodes.iter().filter_map(|n| {
            let part = part_of(&n.reference)?;
            if n.kind == PinKind::PowerOut && is_maker(part) || library(part).starts_with("Connector") {
                return Some((n, part, n.reference.clone()));
            }
            // From here back through a coil to a converter, or through a fuse or a small resistor to a plug.
            let far = nets.all.iter().find(|o| {
                !std::ptr::eq(*o, net) && o.nodes.iter().any(|m| m.reference == n.reference && m.pin != n.pin)
            })?;
            let is_coil = stem(&n.reference, "L");
            let is_small = || crate::value::number(design.parts[part].value.split(' ').next()?).filter(|v| *v <= 1.0);
            let goes_on = stem(&n.reference, "F") || stem(&n.reference, "FB") || stem(&n.reference, "R") && is_small().is_some();
            let source = far.nodes.iter().find(|m| {
                part_of(&m.reference).is_some_and(|p| is_coil && is_maker(p) || goes_on && library(p).starts_with("Connector"))
            })?;
            Some((n, part, source.reference.clone()))
        });
        // A plug beside a converter takes from it, as the one for the program does.
        let from = all.min_by_key(|(_, _, source)| part_of(source).is_some_and(|p| library(p).starts_with("Connector")));
        let Some((node, part, reference)) = from else { continue };
        let own = design.pins(&design.parts[part]).find(|p| is_pad(&p.pin.number, &node.pin));
        let pin = own.map_or(node.pin.clone(), |p| p.pin.number.clone());
        out.push(Rail { part, reference, pin, volts });
    }
    out
}

/// Whether a pin, which can stand for several pads that lie on each other, goes to this one.
fn is_pad(pin: &str, pad: &str) -> bool {
    pin == pad || stacked_numbers(pin).iter().any(|n| n == pad)
}

/// What a linear regulator runs from, if another one is there to feed it: enough above what it makes, and
/// little enough that it stays cool. Small ones break above 6 V.
fn before(volts: f64) -> Range {
    Range { least: volts + 1.3, most: (volts + 3.3).min(6.0), when: "" }
}

/// What a supply pin of a part has to get: that of a chip as its maker says, that of the input of a linear
/// regulator by what it makes.
pub fn needs(design: &Design, part: usize, pin: &str) -> Option<Range> {
    let own = design.parts.get(part)?;
    let (library, name) = design.symbol(own).lib_id.split_once(':').unwrap_or(("", &own.value));
    if is_regulator(library) {
        let is_input = matches!(&*level(pin).to_uppercase(), "VI" | "VIN" | "IN");
        let made = rails(design).into_iter().find(|r| r.reference == own.reference)?.volts;
        return (is_input && is_linear(library)).then(|| before(made));
    }
    takes(name).or_else(|| takes(&own.value)).filter(|_| is_main(pin))
}

/// Where a supply pin of a part can get its power from. Of several regulators that fit, the one that most
/// chips run from, as signals between them need the same voltage, and else the lowest: somebody put it there
/// for a chip.
pub fn source(design: &Design, nets: &Nets, part: usize, pin: &str) -> Source {
    let Some(own) = design.parts.get(part) else { return Source::None };
    let (library, _) = design.symbol(own).lib_id.split_once(':').unwrap_or(("", &own.value));
    let mut all = rails(design);
    all.extend(named(design, nets));
    let chained = is_regulator(library);
    if chained {
        if !is_linear(library) {
            return Source::None;
        }
        all.retain(|r| r.reference != own.reference);
    } else if !is_main(pin) || all.is_empty() {
        return Source::None;
    }
    let range = match needs(design, part, pin) {
        Some(range) => range,
        None if chained => return Source::None,
        None => return Source::Unknown(all),
    };
    let mut fit: Vec<Rail> = all.iter().filter(|r| range.fits(r.volts)).cloned().collect();
    if fit.is_empty() {
        // What a regulator runs from comes from outside then.
        return if chained { Source::None } else { Source::Unfit(range, all) };
    }
    fit.sort_by(|a, b| {
        let count = |r: &Rail| chips_on(design, nets, r, &own.reference);
        count(b).cmp(&count(a)).then(a.volts.total_cmp(&b.volts))
    });
    let first = fit.remove(0);
    Source::From(first, fit)
}

/// How many other chips a regulator feeds. Regulators behind it don't count.
fn chips_on(design: &Design, nets: &Nets, rail: &Rail, but: &str) -> usize {
    let is_out = |n: &Node| n.reference == design.parts[rail.part].reference && is_pad(&rail.pin, &n.pin);
    let Some(net) = nets.all.iter().find(|n| n.nodes.iter().any(is_out)) else { return 0 };
    let is_regulator = |n: &Node| {
        let part = design.parts.iter().find(|p| p.reference == n.reference);
        part.is_some_and(|p| is_regulator(&design.symbol(p).lib_id))
    };
    let takes = net.nodes.iter().filter(|n| n.kind == PinKind::PowerIn && n.reference != but && !is_regulator(n));
    takes.map(|n| n.reference.as_str()).collect::<BTreeSet<_>>().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_the_voltage() {
        let all = [
            ("AMS1117-3.3", Some(3.3)),
            ("LM7805_TO220", Some(5.0)),
            ("LM2596S-5", Some(5.0)),
            ("LM2596T-12", Some(12.0)),
            ("TLV1117-12", Some(1.2)),
            ("MCP1700-3302E_SOT23", Some(3.3)),
            ("MCP1700x-330xxTT", Some(3.3)),
            ("LM2596S-ADJ", None),
            ("LM317_TO-220", None),
        ];
        for (name, volts) in all {
            assert_eq!(volts_of_name(name), volts, "{name}");
        }
    }

    #[test]
    fn chips_take_what_their_makers_say() {
        let fits = |name: &str, volts| takes(name).map(|r| r.fits(volts));
        for name in ["ESP32-C3-WROOM-02", "STM32F103C8Tx", "RP2040", "ATtiny85-20S", "W25Q32JVSS", "BME280", "74HC595"] {
            assert_eq!(fits(name, 3.3), Some(true), "{name}");
        }
        for name in ["ESP32-WROOM-32E", "STM32F103C8Tx", "RP2040", "BME280", "W25Q32JVSS", "74LVC245"] {
            assert_eq!(fits(name, 5.0), Some(false), "{name}");
        }
        for name in ["ATmega328P-A", "MAX485E", "74HCT245", "NE555D", "MCP2551-I-SN"] {
            assert_eq!((fits(name, 3.3), fits(name, 5.0)), (Some(false), Some(true)), "{name}");
        }
        for name in ["STM32F078CBTx", "W25Q32JWSS", "CHIP9000", "ULN2803A", "74XYZ1"] {
            assert_eq!(takes(name), None, "{name}");
        }
        assert_eq!(takes("STM32F1").unwrap().words(), "2 to 3.6 V");
    }

    #[test]
    fn symbols_say_the_voltage() {
        let all = [("+3V3", Some(3.3)), ("+5V", Some(5.0)), ("+3.3V", Some(3.3)), ("+12V", Some(12.0)), ("+1V05", Some(1.05)), ("VCC", None), ("+BATT", None), ("+5VA", None), ("-12V", None)];
        for (name, volts) in all {
            assert_eq!(volts_of_symbol(name), volts, "{name}");
        }
    }

    #[test]
    fn rails_have_the_names_that_people_use() {
        let name = |volts| Rail { part: 0, reference: String::new(), pin: String::new(), volts }.name();
        let names = [3.3, 5.0, 12.0, 1.8, 0.95].map(name);
        assert_eq!(names, ["+3V3", "+5V", "+12V", "+1V8", "+0V95"]);
    }
}
