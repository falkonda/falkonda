//! Text with lines that stand further in, and what all languages say about a pin.

use crate::known::{Display, Part, Step};
use crate::plan::{Device, Plan, Use};

#[derive(Default)]
pub struct Pen {
    pub text: String,
    deep: usize,
}

impl Pen {
    pub fn line(&mut self, text: impl AsRef<str>) {
        let text = text.as_ref();
        if !text.is_empty() {
            self.text.push_str(&"    ".repeat(self.deep));
            self.text.push_str(text);
        }
        self.text.push('\n');
    }

    pub fn into(&mut self, f: impl FnOnce(&mut Pen)) {
        self.deep += 1;
        f(self);
        self.deep -= 1;
    }

    /// Some lines with braces around them.
    pub fn block(&mut self, head: impl AsRef<str>, f: impl FnOnce(&mut Pen)) {
        self.line(format!("{} {{", head.as_ref()));
        self.into(f);
        self.line("}");
    }
}

/// `sht31_u2` for functions and variables of a part.
pub fn small(d: &Device) -> String {
    crate::plan::plain(&d.reference).to_lowercase()
}

/// A pin with its comment: `D1, which shines while the pin is low, pad 3`.
pub fn about(plan: &Plan, u: &Use) -> String {
    let pad = if u.number.is_empty() { String::new() } else { format!(", pad {}", u.number) };
    format!("{}{pad}: {}", plan.brain.call(u.pin), u.to)
}

/// Bytes as `0x24, 0x00`.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("0x{b:02X}")).collect::<Vec<_>>().join(", ")
}

/// The values that a part shows: name, unit and digits.
pub fn values(part: &Part) -> Vec<(&str, &str, usize)> {
    part.steps
        .iter()
        .filter_map(|s| match s {
            Step::Show { name, unit, digits, .. } => Some((name.as_str(), unit.as_str(), *digits)),
            _ => None,
        })
        .collect()
}

/// `temperature in °C and humidity in %`
pub fn list(part: &Part) -> String {
    let all: Vec<String> = values(part).iter().map(|(n, u, _)| format!("{} in {u}", n.to_lowercase())).collect();
    all.join(", ")
}

/// Whether the program can read something from a part, the way that it is connected.
pub fn can_read(plan: &Plan, d: &Device) -> bool {
    let Some(part) = d.part.filter(|p| p.display.is_none()) else { return false };
    let is_swap = part.steps.iter().any(|s| matches!(s, Step::Swap { .. }));
    match plan.bus(d).kind {
        ecad_helper::join::Bus::I2c => !is_swap && d.address.is_some(),
        ecad_helper::join::Bus::Spi => (is_swap || part.over_spi.is_some()) && d.select.is_some(),
        _ => false,
    }
}

/// The display that a part is, if the program can draw on it as it is connected.
pub fn screen<'a>(plan: &Plan, d: &'a Device) -> Option<(&'a Display, [usize; 2])> {
    let display = d.part?.display.as_ref()?;
    let is_i2c = plan.bus(d).kind == ecad_helper::join::Bus::I2c;
    let is_right = if is_i2c { d.address.is_some() && matches!(display, Display::Mono { .. }) } else { d.which.is_some() };
    is_right.then(|| (display, d.screen.unwrap_or(match display { Display::Mono { .. } => [128, 64], Display::Colour { size, .. } => *size })))
}

/// How a display with this many rows of dots that are on or off starts.
pub fn start(start: &[u8], rows: usize) -> Vec<u8> {
    let mut out = vec![0xAE, 0xA8, rows as u8 - 1, 0xDA, if rows == 32 { 0x02 } else { 0x12 }];
    out.extend(start);
    out
}

/// Eight colours in stripes, as two bytes for each dot.
pub const COLOURS: [u16; 8] = [0xFFFF, 0xFFE0, 0x07FF, 0x07E0, 0xF81F, 0xF800, 0x001F, 0x0000];

/// The bytes of a dot in one of these colours.
pub fn dot(colour: u16, bytes: usize) -> Vec<u8> {
    match bytes {
        3 => vec![(colour >> 8 & 0xF8) as u8, (colour >> 3 & 0xFC) as u8, (colour << 3 & 0xF8) as u8],
        _ => colour.to_be_bytes().to_vec(),
    }
}

pub const NOTE: [&str; 2] = [
    "Made by Falkonda from the schematic. It is made anew when the schematic changes, so write nothing here.",
    "Your own program belongs into",
];
