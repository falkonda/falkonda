//! Reads what a person writes to ask for a coil.

use crate::Task;

/// What the coil is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Purpose {
    /// An inductance for a circuit.
    Inductor,
    /// The coil of an NFC tag, with what its chip has across it, in farads.
    Tag(f64),
    /// Two coils that carry power through the air.
    Charge { watts: f64, volts: f64, away: f64 },
    /// It feels metal near it.
    Metal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Round,
    Square,
    /// Along the edge of the board.
    Edge,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub purpose: Purpose,
    pub henries: Option<f64>,
    pub amps: f64,
    pub hertz: f64,
    /// At most this wide and high.
    pub size: Option<[f64; 2]>,
    pub kind: Option<Kind>,
    pub layers: Option<usize>,
    pub ambient: f64,
    /// Take as little room as warmth allows, also if there is more.
    pub small: bool,
}

/// Across the pins of most NFC tags.
pub const TAG: f64 = 50e-12;
pub const NFC: f64 = 13.56e6;
/// Most pads for charging phones.
const QI: f64 = 127.7e3;
/// Of a usual small converter.
const CONVERTER: f64 = 500e3;
/// Where chips that feel metal like to work.
const FEELS: f64 = 2e6;

/// What to write to get an answer.
pub const HINT: &str = "Type what the coil must do, such as 10 µH 1 A at most 20 mm wide, nfc tag 50 x 30 mm, charging 5 W over 5 mm, metal sensor 20 mm, or transformer 24 V to 5 V 3 A 300 kHz";

const NAMES: [(&[&str], Purpose); 3] = [
    (&["nfc", "rfid", "tag"], Purpose::Tag(TAG)),
    (&["wireless", "charging", "charger", "charge"], Purpose::Charge { watts: 5.0, volts: 5.0, away: 5.0 }),
    (&["metal"], Purpose::Metal),
];

/// `None` if the words are about something else, an error if something is missing or can't be.
pub fn read(typed: &str) -> Option<Result<Ask, String>> {
    let plain = typed.to_lowercase().replace(['µ', 'μ'], "u").replace(['×', '*'], "x").replace(',', " ").replace('ω', " ohm ");
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric() && c != '.' && c != '-').filter(|w| !w.is_empty()).collect();
    let has = |names: &[&str]| words.iter().any(|w| names.contains(w));
    let named = NAMES.iter().find(|(names, _)| has(names)).map(|(_, p)| *p);
    let coil = has(&["coil", "coils", "inductor", "inductance", "choke", "spiral"]);
    let numbers = numbers(&plain)?;
    let henries = numbers.iter().find_map(|n| n.unit("h", "henr"));
    if named.is_none() && !coil && henries.is_none() {
        return None;
    }
    let mut purpose = named.unwrap_or(Purpose::Inductor);
    let mut size = None;
    for l in lengths(&numbers) {
        match (l, &mut purpose) {
            // "5 mm apart", "over 5 mm" is no size of the coil.
            (Length { wide, high: None, apart: true }, Purpose::Charge { away, .. }) => *away = wide,
            (Length { wide, high, .. }, _) => size = Some([wide, high.unwrap_or(wide)]),
        }
    }
    let amps = numbers.iter().find_map(|n| n.unit("a", "amp"));
    if let Some(farads) = numbers.iter().find_map(|n| n.unit("f", "farad")) {
        match &mut purpose {
            Purpose::Tag(f) => *f = farads,
            _ => return Some(Err("A capacitance only belongs to an NFC tag. Write nfc too, or leave it out.".into())),
        }
    }
    if let Purpose::Charge { watts, volts, .. } = &mut purpose {
        *volts = numbers.iter().find_map(|n| n.unit("v", "volt")).unwrap_or(*volts);
        *watts = numbers.iter().find_map(|n| n.unit("w", "watt")).or(amps.map(|a| a * *volts)).unwrap_or(*watts);
    }
    if purpose == Purpose::Inductor && henries.is_none() {
        return Some(Err(HINT.into()));
    }
    let hertz = numbers.iter().find_map(|n| n.unit("hz", "hertz")).unwrap_or(match purpose {
        Purpose::Inductor => CONVERTER,
        Purpose::Tag(_) => NFC,
        Purpose::Charge { .. } => QI,
        Purpose::Metal => FEELS,
    });
    let kind = if has(&["round", "circle", "circular"]) {
        Some(Kind::Round)
    } else if has(&["edge", "border", "outline", "rim"]) {
        Some(Kind::Edge)
    } else if has(&["square", "rectangular", "rectangle"]) || size.is_some_and(|[a, b]| a != b) {
        Some(Kind::Square)
    } else {
        None
    };
    let layers = layers(typed);
    let ambient = numbers.iter().find(|n| n.word == "c" || n.word == "°c" || n.word == "°").map_or(25.0, |n| n.value);
    let ask = Ask { purpose, henries, amps: amps.unwrap_or(0.0), hertz, size, kind, layers, ambient, small: has(&["small", "smallest", "tiny"]) };
    let odd = ask.henries.is_some_and(|h| !(1e-9..=0.1).contains(&h)) || ask.hertz <= 0.0 || ask.size.is_some_and(|s| s.iter().any(|v| !(1.0..=2000.0).contains(v)));
    Some(if odd { Err("That is no size for a coil of tracks: 1 nH to 100 mH, and 1 mm to 2 m.".into()) } else { Ok(ask) })
}

/// How many layers the words ask for.
pub fn layers(typed: &str) -> Option<usize> {
    let plain = typed.to_lowercase();
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let counts = [("one", 1), ("single", 1), ("two", 2), ("double", 2), ("four", 4), ("six", 6), ("eight", 8)];
    words.windows(2).find(|w| w[1].starts_with("layer")).and_then(|w| w[0].parse().ok().or_else(|| counts.iter().find(|c| c.0 == w[0]).map(|c| c.1)))
}

/// Reads what a transformer must do, such as `transformer 24 V to 5 V 3 A 300 kHz`. `None` if the words are about something else.
pub fn transformer(typed: &str) -> Option<Result<Task, String>> {
    let plain = typed.to_lowercase().replace(',', " ").replace("°c", " c");
    if !plain.split(|c: char| !c.is_alphabetic()).any(|w| ["transformer", "trafo", "transformers"].contains(&w)) {
        return None;
    }
    let numbers = numbers(&plain)?;
    let volts: Vec<f64> = numbers.iter().filter_map(|n| n.unit("v", "volt")).collect();
    let amps = numbers.iter().find_map(|n| n.unit("a", "amp"));
    let watts = numbers.iter().find_map(|n| n.unit("w", "watt"));
    let ([input, output, ..], true) = (&volts[..], amps.or(watts).is_some()) else {
        return Some(Err("Type what goes in and what comes out, such as transformer 24 V to 5 V 3 A 300 kHz".into()));
    };
    let hertz = numbers.iter().find_map(|n| n.unit("hz", "hertz")).unwrap_or(300e3);
    let ambient = numbers.iter().find(|n| n.word == "c").map_or(25.0, |n| n.value);
    let amps = amps.or(watts.map(|w| w / output)).unwrap_or(1.0);
    if *input <= 0.0 || *output <= 0.0 || amps <= 0.0 {
        return Some(Err("Voltages and currents are above zero.".into()));
    }
    Some(Ok(Task { input: *input, output: *output, amps, hertz, ambient }))
}

/// A number and the word behind it.
struct Number<'a> {
    value: f64,
    word: &'a str,
    /// The word after that one, and the word before the number.
    next: &'a str,
    before: &'a str,
}

impl Number<'_> {
    /// The value, if the word is this unit, with or without a factor in front.
    fn unit(&self, short: &str, long: &str) -> Option<f64> {
        if self.word.starts_with(long) {
            return Some(self.value);
        }
        let factor = match self.word.strip_suffix(short)? {
            "" => 1.0,
            "p" => 1e-12,
            "n" => 1e-9,
            "u" => 1e-6,
            "m" if short == "hz" => 1e6,
            "m" => 1e-3,
            "k" => 1e3,
            "meg" => 1e6,
            "g" => 1e9,
            _ => return None,
        };
        Some(self.value * factor)
    }
}

fn numbers(text: &str) -> Option<Vec<Number<'_>>> {
    let mut all = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find(|c: char| c.is_ascii_digit()).map(|i| i + from) {
        // A name such as SGM61430 is no number.
        if text[..start].chars().next_back().is_some_and(|c| c.is_alphabetic() && c != 'x') {
            return None;
        }
        let end = text[start..].find(|c: char| !c.is_ascii_digit() && c != '.').map_or(text.len(), |i| i + start);
        let value = text[start..end].trim_end_matches('.').parse().ok()?;
        let mut after = text[end..].split_whitespace();
        // "20x30" has its x right behind the number.
        let word = after.next().unwrap_or("");
        let word = if word.starts_with('x') { "x" } else { word.trim_end_matches(['.', ';']) };
        all.push(Number { value, word, next: after.next().unwrap_or(""), before: text[..start].split_whitespace().next_back().unwrap_or("") });
        from = end;
    }
    Some(all)
}

struct Length {
    wide: f64,
    high: Option<f64>,
    /// It says how far two things are apart.
    apart: bool,
}

fn lengths(numbers: &[Number]) -> Vec<Length> {
    let factor = |word: &str| match word {
        "mm" => Some(1.0),
        "cm" => Some(10.0),
        "in" | "inch" | "inches" => Some(25.4),
        _ => None,
    };
    let mut all = Vec::new();
    let mut i = 0;
    while let Some(n) = numbers.get(i) {
        i += 1;
        let second = numbers.get(i).filter(|_| n.word == "x" || n.next == "x" || (factor(n.word).is_some() && n.next.starts_with('x')));
        if let Some(m) = second {
            let unit = factor(m.word).or(factor(n.word)).unwrap_or(1.0);
            all.push(Length { wide: n.value * factor(n.word).unwrap_or(unit), high: Some(m.value * unit), apart: false });
            i += 1;
        } else if let Some(unit) = factor(n.word) {
            let apart = ["over", "across"].contains(&n.before) || ["apart", "away", "gap", "distance", "between"].contains(&n.next);
            all.push(Length { wide: n.value * unit, high: None, apart });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_understood() {
        let ask = |s: &str| read(s).unwrap_or_else(|| panic!("{s}")).unwrap_or_else(|e| panic!("{s}: {e}"));
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-9, "{a} {b}");
        let a = ask("10 µH, 1 A, at most 20 mm wide");
        near(a.henries.unwrap(), 10e-6);
        assert_eq!((a.amps, a.size, a.kind, a.purpose), (1.0, Some([20.0; 2]), None, Purpose::Inductor));
        let a = ask("round coil 4.7uH 500mA 2MHz on 4 layers 60°C");
        near(a.henries.unwrap(), 4.7e-6);
        assert_eq!((a.amps, a.hertz, a.kind, a.layers, a.ambient), (0.5, 2e6, Some(Kind::Round), Some(4), 60.0));
        let a = ask("NFC tag 50 x 30 mm");
        assert_eq!((a.purpose, a.size, a.hertz), (Purpose::Tag(TAG), Some([50.0, 30.0]), NFC));
        let a = ask("nfc 28.5 pF 5x3cm along the edge");
        assert!(matches!(a.purpose, Purpose::Tag(f) if (f / 28.5e-12 - 1.0).abs() < 1e-9));
        assert_eq!((a.size, a.kind), (Some([50.0, 30.0]), Some(Kind::Edge)));
        let a = ask("wireless charging 5 W 9 V over 4 mm, 40 mm round");
        assert_eq!((a.purpose, a.size), (Purpose::Charge { watts: 5.0, volts: 9.0, away: 4.0 }, Some([40.0; 2])));
        let a = ask("charging coils 10 W 3 mm apart");
        assert_eq!((a.purpose, a.size), (Purpose::Charge { watts: 10.0, volts: 5.0, away: 3.0 }, None));
        assert_eq!(ask("metal sensor 18 mm").purpose, Purpose::Metal);
        assert_eq!(ask("100nH on two layers").layers, Some(2));
        for other in ["lm358", "10k", "5 V at 3 A", "usb", "", "SGM61430", "100nF"] {
            assert!(read(other).is_none(), "{other}");
        }
        let t = transformer("transformer 24 V to 5 V, 15 W, 250 kHz, 40 °C").unwrap().unwrap();
        assert_eq!((t.input, t.output, t.amps, t.hertz, t.ambient), (24.0, 5.0, 3.0, 250e3, 40.0));
        assert!(transformer("transformer 24 V").unwrap().is_err() && transformer("24 V to 5 V 3 A").is_none());
        for poor in ["coil", "inductor 2 A", "5 H", "10uH 100pF"] {
            assert!(read(poor).unwrap().is_err(), "{poor}");
        }
    }
}
