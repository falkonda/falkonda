//! What a board measures: a voltage, a current, or what a sensor turns into ohms.

use super::path::Changes;
use crate::view::View;
use ecad_roles::value::number;

/// Something that turns what people want to know into something electrical.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sensor {
    Volts,
    Amps,
    Ohms,
    /// Resists less when it gets warm: ohms at 25 °C, its B value, and how far both may be off, as parts of them.
    Ntc { ohms: f64, b: f64, off: f64, off_b: f64 },
    /// Of platinum, with so many ohms at 0 °C, and how far it may be off there, in °C.
    Platinum { ohms: f64, off: f64 },
    /// Four resistors whose bridge gives so many millivolts for each volt at its full load, and that in its unit.
    Bridge { ohms: f64, millivolts: f64, full: Option<(f64, Unit)> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Volts,
    Amps,
    Ohms,
    Celsius,
    Kilogram,
    Newton,
    /// Millivolts out of a bridge for each volt at it.
    PerVolt,
    /// What a chip feels, as its table says.
    Own(&'static str),
}

impl Unit {
    pub fn says(self) -> &'static str {
        match self {
            Unit::Volts => "V",
            Unit::Amps => "A",
            Unit::Ohms => "Ω",
            Unit::Celsius => "°C",
            Unit::Kilogram => "kg",
            Unit::Newton => "N",
            Unit::PerVolt => "mV/V",
            Unit::Own(own) => own,
        }
    }

    /// A number with its unit, with three digits that count. Volts, amperes and the like get small units.
    pub fn text(self, value: f64) -> String {
        let digits = |v: f64| {
            let places = if v == 0.0 { 0 } else { (2 - v.abs().log10().floor() as i32).clamp(0, 9) };
            let text = format!("{v:.*}", places as usize);
            if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
        };
        let has_small = matches!(self, Unit::Volts | Unit::Amps | Unit::Ohms | Unit::Kilogram | Unit::Newton);
        let size = value.abs();
        if !has_small || size == 0.0 {
            return format!("{} {}", digits(value), self.says());
        }
        if self == Unit::Kilogram && size < 1.0 {
            return if size < 1e-3 { format!("{} mg", digits(value * 1e6)) } else { format!("{} g", digits(value * 1e3)) };
        }
        let steps = [(1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n"), (1e-12, "p"), (1e-15, "f")];
        // Rounding may bring it up to the next one.
        let fits = steps.iter().find(|s| size >= 0.9995 * s.0).unwrap_or(&steps[7]);
        format!("{} {}{}", digits(value / fits.0), fits.1, self.says())
    }
}

const WARM: f64 = 25.0;
const ZERO: f64 = 273.15;
/// The curve of platinum by IEC 60751.
const PLATINUM: [f64; 3] = [3.9083e-3, -5.775e-7, -4.183e-12];

/// What most of these resistors have, if nothing tells it.
const USUAL_B: f64 = 3950.0;

impl Sensor {
    /// Reads what a person says hangs at a connector: `ntc 10k 3950 1%`, `pt1000`, `bridge 2mV/V 5kg`, `volts`.
    pub fn read(text: &str) -> Option<Sensor> {
        let lower = text.to_lowercase().replace(',', " ");
        let mut words = lower.split_whitespace();
        let kind = words.next()?;
        let (mut parts, mut plain, mut millivolts, mut full, mut class) = (Vec::new(), Vec::new(), None, None, None);
        // A word that says nothing here is a mistake. To leave it out silently would give a wrong number.
        for w in words {
            let size = |text: &str| text.parse::<f64>().ok().filter(|v| (1e-6..1e9).contains(v));
            if let Some(own) = w.strip_suffix('%') {
                parts.push(own.trim_start_matches(['±', '+', '-']).parse::<f64>().ok().filter(|p| (0.0..=50.0).contains(p))? / 100.0);
            } else if let Some(own) = w.strip_suffix("mv/v") {
                millivolts = Some(size(own)?);
            } else if let Some(own) = w.strip_suffix("kg") {
                full = Some((size(own)?, Unit::Kilogram));
            } else if let Some(own) = w.strip_suffix('n') {
                full = Some((size(own)?, Unit::Newton));
            } else if let Some(own) = w.strip_suffix('g') {
                full = Some((size(own)? / 1e3, Unit::Kilogram));
            } else if let Some(off) = [("aa", 0.1), ("a", 0.15), ("b", 0.3)].iter().find(|c| c.0 == w) {
                class = Some(off.1);
            } else {
                plain.push(number(w.trim_start_matches("b=").trim_start_matches('b')).filter(|v| (1.0..1e9).contains(v))?);
            }
        }
        let is_bridge = millivolts.is_some() || full.is_some();
        match kind {
            _ if parts.len() > 2 || plain.len() > 2 => None,
            "ntc" | "thermistor" if !is_bridge && class.is_none() => {
                let b = match plain.get(1) {
                    // Some write it with a K for Kelvin, which looks like a thousand.
                    Some(&b) => Some([b, b / 1e3].into_iter().find(|b| (1500.0..6000.0).contains(b))?),
                    None => None,
                };
                let ohms = plain.first().copied().unwrap_or(1e4);
                let off = parts.first().copied().unwrap_or(0.01);
                Some(Sensor::Ntc { ohms, b: b.unwrap_or(USUAL_B), off, off_b: parts.get(1).copied().unwrap_or(0.01) })
            }
            "pt100" | "pt500" | "pt1000" | "rtd" if !is_bridge && parts.is_empty() => {
                let ohms = match kind.strip_prefix("pt") {
                    Some(own) => own.parse().ok().filter(|_| plain.is_empty())?,
                    None => plain.first().copied().unwrap_or(100.0),
                };
                Some(Sensor::Platinum { ohms, off: class.unwrap_or(0.3) })
            }
            "bridge" | "loadcell" | "scale" if parts.is_empty() && class.is_none() && plain.len() < 2 => {
                Some(Sensor::Bridge { ohms: plain.first().copied().unwrap_or(1000.0), millivolts: millivolts.unwrap_or(2.0), full })
            }
            _ if is_bridge || class.is_some() || !parts.is_empty() || !plain.is_empty() => None,
            "volts" | "volt" | "v" => Some(Sensor::Volts),
            "amps" | "amperes" | "current" | "a" => Some(Sensor::Amps),
            "ohms" | "ohm" | "resistance" => Some(Sensor::Ohms),
            _ => None,
        }
    }

    /// The one that a part of the board is.
    pub(crate) fn of(view: &View, part: u32, changes: Changes, ohms: f64) -> Sensor {
        let about = view.about(part);
        let words = || about.split(|c: char| c.is_whitespace() || matches!(c, '_' | ',' | '/' | '='));
        match changes {
            Changes::Platinum(ohms) => Sensor::Platinum { ohms, off: 0.3 },
            Changes::Light => Sensor::Ohms,
            Changes::Warmth => {
                let b = words().filter_map(|w| w.trim_start_matches('B').trim_end_matches('K').parse::<f64>().ok()).find(|b| (2000.0..5500.0).contains(b));
                // Murata writes it into the name: NCP18XH103F03RB is 3380.
                let own = [("XH103", 3380.0), ("XV103", 3900.0), ("WF104", 4250.0), ("WB473", 4050.0), ("XW223", 3950.0), ("WL104", 4485.0), ("NCU15XH", 3380.0)];
                let b = b.or_else(|| own.iter().find(|o| about.contains(o.0)).map(|o| o.1));
                let off = crate::spread::told(view, part).unwrap_or(0.01);
                Sensor::Ntc { ohms, b: b.unwrap_or(USUAL_B), off, off_b: 0.01 }
            }
        }
    }

    pub fn unit(self) -> Unit {
        match self {
            Sensor::Volts => Unit::Volts,
            Sensor::Amps => Unit::Amps,
            Sensor::Ohms => Unit::Ohms,
            Sensor::Ntc { .. } | Sensor::Platinum { .. } => Unit::Celsius,
            Sensor::Bridge { full, .. } => full.map_or(Unit::PerVolt, |f| f.1),
        }
    }

    /// What it resists, for those that do.
    pub(crate) fn ohms(self, x: f64) -> f64 {
        match self {
            Sensor::Ntc { ohms, b, .. } => ohms * (b * (1.0 / (x + ZERO) - 1.0 / (WARM + ZERO))).exp(),
            Sensor::Platinum { ohms, .. } => {
                let [a, b, c] = PLATINUM;
                let cold = if x < 0.0 { c * (x - 100.0) * x.powi(3) } else { 0.0 };
                ohms * (1.0 + a * x + b * x * x + cold)
            }
            _ => x.max(1e-3),
        }
    }

    /// How far it may be off by itself at a value, in its unit, with what that is from.
    pub(crate) fn own(self, x: f64) -> Vec<(String, f64)> {
        let percent = |p: f64| format!("{} %", (p * 1e4).round() / 1e2);
        match self {
            Sensor::Ntc { b, off, off_b, .. } => {
                let warm = x + ZERO;
                let by_b = (b * off_b * (1.0 / warm - 1.0 / (WARM + ZERO))).abs();
                let degree = warm * warm / b;
                vec![
                    (format!("its resistance at 25 °C, ±{}", percent(off)), off * degree),
                    (format!("its B value, ±{}", percent(off_b)), by_b * degree),
                ]
            }
            Sensor::Platinum { off, .. } => {
                // The classes AA, A and B of IEC 60751.
                let (slope, class) = if off < 0.12 { (0.0017, "AA") } else if off < 0.2 { (0.002, "A") } else { (0.005, "B") };
                vec![(format!("class {class}"), off + slope * x.abs())]
            }
            _ => Vec::new(),
        }
    }

    /// From where to where it is used at most.
    pub(crate) fn span(self) -> (f64, f64) {
        match self {
            Sensor::Ntc { .. } => (-40.0, 125.0),
            Sensor::Platinum { .. } => (-200.0, 600.0),
            Sensor::Ohms => (0.0, 1e7),
            Sensor::Volts => (-1e4, 1e4),
            Sensor::Amps => (-1e4, 1e4),
            Sensor::Bridge { millivolts, full, .. } => full.map_or((-millivolts, millivolts), |f| (-f.0, f.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensors_are_read() {
        assert_eq!(Sensor::read("ntc 10k 3950 1%"), Some(Sensor::Ntc { ohms: 1e4, b: 3950.0, off: 0.01, off_b: 0.01 }));
        assert_eq!(Sensor::read("PT1000 A"), Some(Sensor::Platinum { ohms: 1000.0, off: 0.15 }));
        assert_eq!(Sensor::read("bridge 2mV/V 5kg"), Some(Sensor::Bridge { ohms: 1000.0, millivolts: 2.0, full: Some((5.0, Unit::Kilogram)) }));
        assert_eq!(Sensor::read("banana"), None);
        assert_eq!(Sensor::read("NTC 10k 0.5% B3950"), Some(Sensor::Ntc { ohms: 1e4, b: 3950.0, off: 0.005, off_b: 0.01 }));
        assert_eq!(Sensor::read("ntc 47k B=4150K"), Some(Sensor::Ntc { ohms: 4.7e4, b: 4150.0, off: 0.01, off_b: 0.01 }));
        for wrong in ["ntc 0k", "ntc 10k nan", "ntc -5k 3950", "ntc 10k 12", "ntc 10k 3950 900%", "ntc 10k 3950 1% 1% 1%", "ntc 10k 5kg", "pt1000 500%", "pt1000 banana", "bridge 2mV/V -5kg", "bridge infmV/V", "amps 5", "volts 1%"] {
            assert_eq!(Sensor::read(wrong), None, "{wrong}");
        }
        let pt = Sensor::read("pt100").unwrap();
        // From the table of IEC 60751.
        assert!((pt.ohms(100.0) - 138.51).abs() < 0.01 && (pt.ohms(-100.0) - 60.26).abs() < 0.01);
    }

    #[test]
    fn numbers_get_units_that_fit() {
        assert_eq!(Unit::Volts.text(0.0123), "12.3 mV");
        assert_eq!(Unit::Celsius.text(0.4), "0.4 °C");
        assert_eq!(Unit::Amps.text(4.5e-13), "450 fA");
        assert_eq!(Unit::Kilogram.text(0.0021), "2.1 g");
        assert_eq!(Unit::Ohms.text(120.0), "120 Ω");
    }
}
