//! What logic chips do with their inputs. The pins of each are in `logic.txt`.

pub use super::ports::Drive;
use super::rule::{self, Rule};
pub use ecad_spice::DIGITS;
use ecad_spice::LETTERS;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Where an input or output of a unit is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Pin {
    Number(u32),
    /// Nothing there: an input that is always high or low, or an output that isn't led out.
    Always(bool),
}

/// What comes out of a unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Out {
    Pin(Pin),
    /// A way between two pins that is opened and closed.
    Way(Pin, Pin),
}

/// Part of a chip that works by itself.
#[derive(Clone, PartialEq, Debug)]
pub struct Unit {
    pub does: Does,
    pub inputs: Vec<Pin>,
    pub outputs: Vec<Out>,
    /// Whether its inputs have hysteresis, and whether its outputs only pull down.
    pub is_steady: bool,
    pub is_open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    /// All, any or an odd number of the inputs.
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Xnor,
    /// Lets the second input through while the others are low, or high.
    Pass {
        is_turned: bool,
        when: bool,
    },
    /// Output enable, direction, A, B. Gives A, B.
    Both,
    /// D, clock, set, reset. Gives Q and its opposite. Set and reset work while they are `when`.
    Flip {
        when: bool,
    },
    /// Output enable, clock, D. Follows D while its clock is high, or takes it as it rises.
    Keep {
        follows: bool,
    },
    /// One input that has to be high, two that have to be low, and the number of an output.
    Decode,
    /// One that has to be low, the number of an input, and the inputs. Gives it and its opposite.
    Choose,
    /// Clear, clock, load, two enables, four bits. Gives four bits and the carry.
    Count {
        to: u8,
        clears_at_once: bool,
    },
    /// Two inputs, clock, clear.
    Shift,
    /// Load, clock, inhibit, serial input, eight bits. Gives the last one and its opposite.
    Load,
    /// Serial input, clock, clear, clock of the outputs, output enable. Gives eight bits, and the
    /// last one of the inner row. Or with a clear of its own for the outputs instead of the enable.
    Store {
        clears: bool,
    },
    /// Clock, reset. Counts as the clock falls.
    Ripple,
    /// The same with an inverter in front, which gives the first two outputs, to swing with.
    Swing,
    /// Clock, inhibit, reset. One output after the other, and the carry.
    Ring,
    /// Enable, then pairs. Low if all pairs are the same.
    Same,
    /// Four bits, lamp test, blank, latch. Gives the seven segments.
    Seven {
        is_turned: bool,
    },
    /// Inhibit, and the number of a way.
    Way,
    /// Two inputs, one for the speed, and one that wakes it. Gives both sides of a motor.
    Bridge,
    /// The same with two inputs only, and one that wakes it. Both high is a brake, both low lets go.
    Pair,
    /// Two inputs. Both low is a brake, both high lets go.
    Low,
    /// Direction, on, and one that wakes it.
    Phase,
    /// Input, one for the speed, enable. High while its input is, else low as the second one says.
    Chop,
    /// Light, and whether there is a voltage the one way and the other. Once lit, it conducts until its
    /// current ends. Two more tell that the voltage is too high to begin.
    Triac,
    /// Enable and both sides. Connects them while one of them is low.
    Meet,
    /// Enable and both sides, each of which follows the one that changed last.
    Follow,
    /// Whether the other side has power, and its input. High if it has none.
    Across,
    /// What a formula says, and how it is written.
    Rule(&'static (Rule, String)),
}

impl Does {
    /// Whether it can work with this many inputs.
    #[cfg(test)]
    pub(super) fn takes(self, count: usize) -> bool {
        match self {
            Does::Flip { .. } | Does::Both | Does::Shift | Does::Bridge => count == 4,
            Does::Phase | Does::Chop | Does::Keep { .. } | Does::Meet | Does::Follow => count == 3,
            Does::Pass { .. } | Does::Pair => count >= 2,
            Does::Low => count == 2,
            _ => count >= 1,
        }
    }

    pub(super) fn read(name: &str) -> Option<(Does, bool, bool)> {
        let whole = |name: &str| {
            Some(match name {
                "and" => Does::And,
                "or" => Does::Or,
                "xor" => Does::Xor,
                "nand" | "not" => Does::Nand,
                "nor" => Does::Nor,
                "xnor" => Does::Xnor,
                "pass" => Does::Pass { is_turned: false, when: false },
                "passnot" => Does::Pass { is_turned: true, when: false },
                "passhigh" => Does::Pass { is_turned: false, when: true },
                "both" => Does::Both,
                "flip" => Does::Flip { when: false },
                "fliphigh" => Does::Flip { when: true },
                "latch" => Does::Keep { follows: true },
                "keep" => Does::Keep { follows: false },
                "decode" => Does::Decode,
                "choose" => Does::Choose,
                "count10" => Does::Count { to: 10, clears_at_once: true },
                "count16" => Does::Count { to: 16, clears_at_once: true },
                "count10s" => Does::Count { to: 10, clears_at_once: false },
                "count16s" => Does::Count { to: 16, clears_at_once: false },
                "shift" => Does::Shift,
                "load" => Does::Load,
                "store" => Does::Store { clears: false },
                "stored" => Does::Store { clears: true },
                "ripple" => Does::Ripple,
                "swing" => Does::Swing,
                "ring" => Does::Ring,
                "same" => Does::Same,
                "seven" => Does::Seven { is_turned: false },
                "oseven" => Does::Seven { is_turned: true },
                "way" => Does::Way,
                "bridge" => Does::Bridge,
                "pair" => Does::Pair,
                "low" => Does::Low,
                "phase" => Does::Phase,
                "chop" => Does::Chop,
                "triac" => Does::Triac,
                "meet" => Does::Meet,
                "follow" => Does::Follow,
                _ => return None,
            })
        };
        if name == "oseven" {
            return Some((whole(name)?, false, true));
        }
        let own = whole(name).map(|does| (does, false, false));
        own.or_else(|| Some((whole(name.strip_prefix('s')?)?, true, false)))
            .or_else(|| Some((whole(name.strip_prefix('o')?)?, false, true)))
    }
}

/// What a unit remembers.
#[derive(Clone, Default, Debug)]
pub struct Memory {
    inner: u32,
    outer: u32,
    /// The inputs as they were.
    last: Vec<bool>,
    letters: [u32; LETTERS],
}

fn number(bits: &[bool]) -> usize {
    bits.iter().enumerate().map(|(i, &b)| usize::from(b) << i).sum()
}

impl Unit {
    /// What comes out for these inputs. Has to be called after each change of one.
    pub fn react(&self, now: &[bool], memory: &mut Memory) -> Vec<Drive> {
        let is_new = memory.last.len() != now.len();
        let last = std::mem::replace(&mut memory.last, now.to_vec());
        let rises = |i: usize| !is_new && now[i] && !last[i];
        let falls = |i: usize| !is_new && !now[i] && last[i];
        let one = |b: bool| vec![Drive::of(b)];
        let two = |b: bool| vec![Drive::of(b), Drive::of(!b)];
        let bits = |v: u32| -> Vec<Drive> {
            (0..self.outputs.len()).map(|i| Drive::of(v >> i & 1 == 1)).collect()
        };
        let m = memory;
        match self.does {
            Does::And => one(now.iter().all(|b| *b)),
            Does::Nand => one(!now.iter().all(|b| *b)),
            Does::Or => one(now.iter().any(|b| *b)),
            Does::Nor => one(!now.iter().any(|b| *b)),
            Does::Xor => one(now.iter().filter(|b| **b).count() % 2 == 1),
            Does::Xnor => one(now.iter().filter(|b| **b).count() % 2 == 0),
            Does::Pass { is_turned, when } => {
                let is_on = now.iter().enumerate().all(|(i, b)| i == 1 || *b == when);
                if is_on { one(now[1] != is_turned) } else { vec![Drive::Off] }
            }
            Does::Both => match (now[0], now[1]) {
                (true, _) => vec![Drive::Off; 2],
                (_, true) => vec![Drive::Off, Drive::of(now[2])],
                (_, false) => vec![Drive::of(now[3]), Drive::Off],
            },
            Does::Flip { when } => {
                let (is_set, is_reset) = (now[2] == when, now[3] == when);
                if is_set || is_reset {
                    m.inner = u32::from(is_set);
                } else if rises(1) {
                    m.inner = u32::from(last[0]);
                }
                match is_set && is_reset {
                    true => vec![Drive::High; 2],
                    false => two(m.inner == 1),
                }
            }
            Does::Keep { follows } => {
                if follows && now[1] {
                    m.inner = u32::from(now[2]);
                } else if !follows && rises(1) {
                    m.inner = u32::from(last[2]);
                }
                if now[0] { vec![Drive::Off] } else { one(m.inner == 1) }
            }
            Does::Decode => {
                let is_on = now[0] && !now[1] && !now[2];
                let at = number(&now[3..]);
                (0..self.outputs.len()).map(|i| Drive::of(!is_on || i != at)).collect()
            }
            Does::Choose => {
                // As many bits as it takes for the number of inputs.
                let choice = (1..now.len()).find(|n| now.len() == 1 + n + (1 << n)).unwrap_or(1);
                let value = !now[0] && now[1 + choice + number(&now[1..=choice])];
                two(value)
            }
            Does::Count { to, clears_at_once } => {
                let to = u32::from(to);
                if !now[0] && (clears_at_once || rises(1)) {
                    m.inner = 0;
                } else if rises(1) && now[0] {
                    if !now[2] {
                        m.inner = number(&now[5..9]) as u32;
                    } else if now[3] && now[4] {
                        m.inner = (m.inner + 1) % to;
                    }
                }
                bits(m.inner & 0xf | u32::from(m.inner == to - 1 && now[4]) << 4)
            }
            Does::Shift => {
                if !now[3] {
                    m.inner = 0;
                } else if rises(2) {
                    m.inner = m.inner << 1 | u32::from(last[0] && last[1]);
                }
                bits(m.inner)
            }
            Does::Load => {
                if !now[0] {
                    m.inner = number(&now[4..12]) as u32;
                } else if rises(1) && !now[2] || rises(2) && !now[1] {
                    m.inner = m.inner << 1 | u32::from(last[3]);
                }
                two(m.inner >> 7 & 1 == 1)
            }
            Does::Store { clears } => {
                let before = m.inner;
                if !now[2] {
                    m.inner = 0;
                } else if rises(1) {
                    m.inner = m.inner << 1 | u32::from(last[0]);
                }
                if rises(3) {
                    m.outer = before & 0xff;
                }
                if clears && !now[4] {
                    m.outer = 0;
                }
                let mut out = bits(m.outer);
                if !clears && now[4] {
                    out[..8].fill(Drive::Off);
                }
                out[8] = Drive::of(m.inner >> 7 & 1 == 1);
                out
            }
            Does::Ripple | Does::Swing => {
                if now[1] {
                    m.inner = 0;
                } else if falls(0) {
                    m.inner = m.inner.wrapping_add(1);
                }
                if self.does == Does::Ripple {
                    return bits(m.inner);
                }
                // While it is reset, it stands still.
                let is_high = now[0] && !now[1];
                bits(m.inner << 2 | u32::from(is_high) << 1 | u32::from(!is_high))
            }
            Does::Ring => {
                if now[2] {
                    m.inner = 0;
                } else if rises(0) && !now[1] || falls(1) && now[0] {
                    m.inner = (m.inner + 1) % 10;
                }
                bits(1 << m.inner | u32::from(m.inner < 5) << 10)
            }
            Does::Same => {
                let is_same = now[1..].chunks(2).all(|pair| pair[0] == pair[1]);
                one(now[0] || !is_same)
            }
            Does::Seven { is_turned } => {
                if !now[6] {
                    m.inner = number(&now[..4]) as u32;
                }
                let shown = match (now[4], now[5]) {
                    (false, _) => 0x7f,
                    (_, false) => 0,
                    _ => DIGITS.get(m.inner as usize).copied().unwrap_or(0),
                };
                bits(u32::from(if is_turned { !shown } else { shown }))
            }
            Does::Bridge => match (now[0], now[1]) {
                _ if !now[3] => vec![Drive::Off; 2],
                (false, false) => vec![Drive::Off; 2],
                (a, b) if a == b || !now[2] => vec![Drive::Low; 2],
                (a, b) => vec![Drive::of(a), Drive::of(b)],
            },
            Does::Pair => match (now[0], now[1]) {
                _ if now.get(2) == Some(&false) => vec![Drive::Off; 2],
                (false, false) => vec![Drive::Off; 2],
                (true, true) => vec![Drive::Low; 2],
                (a, b) => vec![Drive::of(a), Drive::of(b)],
            },
            Does::Low => match (now[0], now[1]) {
                (true, true) => vec![Drive::Off; 2],
                (a, b) => vec![Drive::of(a), Drive::of(b)],
            },
            Does::Phase => match (now[1], now[2]) {
                (_, false) => vec![Drive::Off; 2],
                (false, _) => vec![Drive::Low; 2],
                _ => two(now[0]),
            },
            Does::Chop => vec![match (now[0], now[1]) {
                _ if !now[2] => Drive::Off,
                (true, _) => Drive::High,
                (false, true) => Drive::Low,
                (false, false) => Drive::Off,
            }],
            Does::Triac => {
                let is_far = now[3..].iter().any(|b| *b);
                let holds = m.inner == 1 && (now[1] || now[2]);
                m.inner = u32::from(now[0] && !is_far || holds);
                one(m.inner == 1)
            }
            Does::Meet => one(now[0] && !(now[1] && now[2])),
            Does::Follow => {
                if is_new {
                    m.inner = u32::from(now[1] || now[2]);
                } else if let Some(k) = [1, 2].into_iter().find(|&k| now[k] != last[k]) {
                    m.inner = u32::from(now[k]);
                }
                match now[0] {
                    true => vec![Drive::of(m.inner == 1); 2],
                    false => vec![Drive::Off; 2],
                }
            }
            Does::Rule((rule, _)) => {
                let out = rule.react(now, (!is_new).then_some(&last), &mut m.letters);
                out.into_iter().map(|o| o.map_or(Drive::Off, Drive::of)).collect()
            }
            Does::Across => one(!now[0] || now[1]),
            Does::Way => {
                let at = number(&now[1..]);
                (0..self.outputs.len()).map(|i| Drive::of(!now[0] && i == at)).collect()
            }
        }
    }
}

static CHIPS: LazyLock<HashMap<&'static str, Vec<Unit>>> = LazyLock::new(|| {
    let lines = include_str!("logic.txt").lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(read).collect()
});

/// The names that are known, without their families.
pub fn names() -> impl Iterator<Item = &'static str> {
    CHIPS.keys().copied()
}

fn read(line: &'static str) -> Option<(&'static str, Vec<Unit>)> {
    let mut words = line.split(' ');
    let (name, does) = (words.next()?, words.next()?);
    if does == "rule" || does == "srule" {
        return Some((name, vec![rule::unit(words, does == "srule")?]));
    }
    let (does, is_steady, is_open) = Does::read(does)?;
    let pin = |text: &str| match text {
        "+" => Some(Pin::Always(true)),
        "-" => Some(Pin::Always(false)),
        _ => text.parse().ok().map(Pin::Number),
    };
    let out = |text: &str| match text.split_once('~') {
        Some((a, b)) => Some(Out::Way(pin(a)?, pin(b)?)),
        None => Some(Out::Pin(pin(text)?)),
    };
    let unit = |text: &str| {
        let (inputs, outputs) = text.split_once('>')?;
        let inputs = inputs.split(',').map(pin).collect::<Option<_>>()?;
        let outputs = outputs.split(',').map(out).collect::<Option<_>>()?;
        Some(Unit { does, inputs, outputs, is_steady, is_open })
    };
    Some((name, words.map(unit).collect::<Option<_>>()?))
}

/// How a family of logic chips sees its inputs and drives its outputs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Family {
    /// From where on an input is high, and from where on it is low again, for plain inputs and for
    /// those with hysteresis: as parts of the supply, or in volts if `in_volts`.
    pub plain: (f64, f64),
    pub steady: (f64, f64),
    pub in_volts: bool,
    /// What its outputs resist, high and low, in ohms.
    pub ohms: (f64, f64),
    /// The same for ways that it opens and closes.
    pub way: f64,
    /// How far below the supply its outputs stay, in diodes.
    pub diodes: u8,
    /// Seconds from an input to an output.
    pub delay: f64,
    /// Below this supply it does nothing.
    pub least: f64,
    /// What pulls open inputs up, in ohms.
    pub pull: Option<f64>,
}

const CMOS: Family = Family {
    plain: (0.51, 0.49),
    // 74HC14 at 4.5 V: 2.5 and 1.6 V.
    steady: (0.555, 0.355),
    in_volts: false,
    ohms: (45.0, 40.0),
    way: 60.0,
    diodes: 0,
    delay: 1e-8,
    least: 1.4,
    pull: None,
};

/// The families, by the letters behind 74.
fn family(letters: &str) -> Family {
    let base = match letters {
        // It pulls up as a bipolar one does, and takes 32 and 64 mA.
        "ABT" => Family { ohms: (25.0, 7.0), diodes: 2, delay: 2.5e-9, least: 3.5, ..CMOS },
        "LVC" | "ALVC" | "AC" | "ACT" | "LVT" | "CBT" | "CBTLV" | "LVCH" | "LCX" | "AUC" => Family {
            // onsemi NL27WZ17/D Rev. 16, page 4: 2.5 and 0.38 V with 24 mA at 3 V, turns at 1.9 and 1 V.
            // onsemi NC7SZ14/D Rev. 7, page 3: at 1.75 and 1 V with 3 V, at 2.9 and 1.7 V with 5.5 V.
            steady: (0.6, 0.335),
            ohms: (20.0, 15.0),
            way: 6.0,
            delay: 4e-9,
            ..CMOS
        },
        // It works from 0.8 V, and weaker than the others.
        "AUP" => Family { ohms: (60.0, 60.0), delay: 6e-9, least: 0.75, ..CMOS },
        // onsemi MC74VHC1G14/D Rev. 30, page 4: turns at 2 and 1.5 V with 3 V, at 3.6 and 2.9 V with 5.5 V.
        "AHC" | "VHC" | "AHCT" | "VHCT" => {
            Family { steady: (0.66, 0.51), ohms: (30.0, 25.0), delay: 6e-9, ..CMOS }
        }
        // Those that make a higher level of a lower one: half of the supply is more than enough.
        "LV1T" => Family { plain: (0.33, 0.3), ohms: (30.0, 25.0), delay: 5e-9, ..CMOS },
        "LV" | "LVX" => Family { ohms: (30.0, 25.0), delay: 6e-9, ..CMOS },
        _ => CMOS,
    };
    match letters {
        // onsemi MC74VHC1G14/D Rev. 30, page 5, the VHC1GT14 at 4.5 V.
        "AHCT" | "VHCT" => {
            Family { plain: (1.45, 1.35), steady: (1.74, 1.01), in_volts: true, ..base }
        }
        "HCT" | "ACT" | "ABT" | "LVT" | "BCT" => {
            Family { plain: (1.45, 1.35), steady: (1.6, 0.9), in_volts: true, ..base }
        }
        "" | "LS" | "S" | "F" | "ALS" | "AS" | "L" => Family {
            plain: (1.35, 1.25),
            steady: (1.6, 0.8),
            in_volts: true,
            ohms: (120.0, 20.0),
            diodes: 2,
            least: 3.5,
            pull: Some(2e4),
            ..CMOS
        },
        _ => base,
    }
}

/// What makers write in front of the number of a family.
const MAKERS: [&str; 14] =
    ["", "SN", "MC", "MM", "CD", "NC", "DM", "TC", "PI", "M", "HD", "IDT", "U", "NLU"];

/// Other names of the same small chips, and how many gates each of them has.
const SMALL: [(&str, &str); 19] = [
    ("NC7SZT", "1G"),
    ("NC7SZ", "1G"),
    ("NC7SVU", "1G"),
    ("NC7SV", "1G"),
    ("NC7SP", "1G"),
    ("NC7ST", "1G"),
    ("NC7S", "1G"),
    ("NC7WZ", "2G"),
    ("NC7WV", "2G"),
    ("NC7NZ", "3G"),
    ("NL17SZ", "1G"),
    ("NL27WZ", "2G"),
    ("NL37WZ", "3G"),
    ("NLV17SZ", "1G"),
    ("NLV27WZ", "2G"),
    ("TC7SZ", "1G"),
    ("TC7SH", "1G"),
    ("TC7PZ", "2G"),
    ("TC7WZ", "2G"),
];

/// What a chip does, by its name.
pub fn chip(names: &str) -> Option<(&'static [Unit], Family)> {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let known = |name: &str| CHIPS.get(name).map(Vec::as_slice);
    let words = names.split(|c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ','));
    for word in words {
        for series in ["74", "54"] {
            let Some(at) = word.find(series) else { continue };
            if !MAKERS.contains(&&word[..at]) {
                continue;
            }
            let rest = &word[at + 2..];
            let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            let (letters, rest) = rest.split_at(letters);
            // `74LV1T34` has one gate as `74LVC1G34`, `74LV4T125` four as `74LVC125`.
            let count_of = |g: &str| rest.starts_with(g).then(|| &rest[2..]);
            let (gates, rest) = match rest.get(..2) {
                Some("1G" | "1T") => ("1G", &rest[2..]),
                Some("2G" | "2T") => ("2G", &rest[2..]),
                Some("3G" | "3T") => ("3G", &rest[2..]),
                _ => ("", count_of("4T").unwrap_or(rest)),
            };
            let is_shifter = letters == "LV" && word[at + 5..].starts_with('T');
            // `74CB3T3245` is a 74CBT3245.
            let (letters, rest) = match (letters, rest.get(..2)) {
                ("CB", Some("3T" | "3Q")) if gates.is_empty() => ("CBT", &rest[2..]),
                _ => (letters, rest),
            };
            // `MC74VHC1GT125` is the 74VHCT1G125 of onsemi.
            let (letters, rest) = match (letters, rest.strip_prefix('T')) {
                ("VHC", Some(rest)) if !gates.is_empty() => ("VHCT", rest),
                _ => (letters, rest),
            };
            // `U04` is an `04` that swings well.
            let rest = rest.strip_prefix('U').unwrap_or(rest);
            // `74HC4051` is a CD4051.
            // Some are laid out in a way of their own in one family: `LS51`.
            let number = &rest[..digits(rest)];
            let own = known(&format!("{letters}{gates}{number}"));
            if let Some(units) = own.or_else(|| known(&format!("{gates}{number}"))) {
                return Some((units, family(if is_shifter { "LV1T" } else { letters })));
            }
        }
        // `NC7SZ125` is a 74LVC1G125, `NL27WZ17` a 74LVC2G17.
        for (start, gates) in SMALL {
            let Some(rest) = word.strip_prefix(start) else { continue };
            let rest = rest.strip_prefix('U').unwrap_or(rest);
            if let Some(units) = known(&format!("{gates}{}", &rest[..digits(rest)])) {
                let is_low = start.ends_with("ST") || start.ends_with("SZT");
                return Some((units, family(if is_low { "AHCT" } else { "LVC" })));
            }
        }
        // `CD4017BE`, `HEF4017`, `MC14017`, `4017`.
        let bare = ["CD", "HEF", "HCF", "MC1", "TC", "NTE"].iter();
        let bare = bare.filter_map(|p| word.strip_prefix(p)).next().unwrap_or(word);
        let number = &bare[..digits(bare)];
        if number.len() >= 4
            && number.starts_with('4')
            && let Some(units) = known(number)
        {
            let old = Family { ohms: (450.0, 450.0), way: 250.0, delay: 6e-8, least: 2.5, ..CMOS };
            // CD40106 at 5 V: 2.9 and 1.9 V.
            return Some((units, Family { steady: (0.58, 0.38), ..old }));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str) -> (&'static Unit, Memory) {
        (&chip(name).unwrap().0[0], Memory::default())
    }

    fn value(drives: &[Drive]) -> u32 {
        drives.iter().enumerate().map(|(i, d)| u32::from(*d == Drive::High) << i).sum()
    }

    #[test]
    fn all_lines_are_read() {
        let lines = include_str!("logic.txt").lines().filter(|l| !l.starts_with('#')).count();
        let missing = include_str!("logic.txt").lines().filter(|l| !l.starts_with('#'));
        let missing = missing.filter(|l| !CHIPS.contains_key(l.split(' ').next().unwrap()));
        assert_eq!(missing.collect::<Vec<_>>(), [""; 0]);
        assert_eq!(CHIPS.len(), lines);
        for (name, units) in CHIPS.iter() {
            let last = units.iter().flat_map(|u| &u.inputs).filter_map(|p| match p {
                Pin::Number(n) => Some(*n),
                Pin::Always(_) => None,
            });
            assert!(last.max().unwrap() <= 56, "{name}");
            // Every unit takes as many inputs as it looks at.
            for u in units {
                let mut memory = Memory::default();
                for all in [false, true] {
                    let out = u.react(&vec![all; u.inputs.len()], &mut memory);
                    assert!(out.len() >= u.outputs.len(), "{name}");
                }
            }
        }
    }

    #[test]
    fn names_are_understood() {
        for name in ["74HC00", "SN74LVC1G14DBVR", "74AHC1G14", "74LS245", "CD4017BE", "MC14017B"] {
            assert!(chip(name).is_some(), "{name}");
        }
        for name in ["74CBTLV3257 TSSOP-16", "74HC4051", "HEF40106BT", "SOT-23 74HCT125", "NC7SZ125M5X"]
            .into_iter()
            .chain(["NL27WZ17DFT2G", "SN74LV1T34DBVR", "SN74LV4T125PWR", "74LVC1GU04DBV"])
        {
            assert!(chip(name).is_some(), "{name}");
        }
        for name in ["LM7805", "STM32F401", "1N4148", "TPS7433", "TPS54240", "ATMEGA4809"] {
            assert!(chip(name).is_none(), "{name}");
        }
        assert_eq!(chip("74LS00").unwrap().1.diodes, 2);
        // One at 5 V understands 3.3 V and less.
        assert!(chip("SN74LV4T125PWR").unwrap().1.plain.0 * 5.0 < 1.8);
        assert!(chip("74LV1G125").is_none_or(|c| c.1.plain.0 > 0.5));
        assert!(chip("74AUP2G14").unwrap().1.least < 0.8);
        assert!(chip("74HCT00").unwrap().1.in_volts);
        assert!(chip("MC74VHC1GT125DT").unwrap().1.in_volts && !chip("MC74VHC1G125DT").unwrap().1.in_volts);
    }

    #[test]
    fn counters_count() {
        let (u, mut m) = unit("CD4017");
        for turn in 0..23 {
            let out = u.react(&[false, false, false], &mut m);
            assert_eq!(value(&out) & 0x3ff, 1 << (turn % 10));
            assert_eq!(out[10] == Drive::High, turn % 10 < 5);
            u.react(&[true, false, false], &mut m);
        }
        let (u, mut m) = unit("CD4040");
        for turn in 0..5000 {
            let out = u.react(&[true, false], &mut m);
            assert_eq!(value(&out), turn & 0xfff);
            u.react(&[false, false], &mut m);
        }
        let (u, mut m) = unit("74HC161");
        let mut now = [true, false, true, true, true, false, true, false, true];
        u.react(&now, &mut m);
        now[2] = false;
        now[1] = true;
        assert_eq!(value(&u.react(&now, &mut m)), 0b1010);
        now[2] = true;
        for wanted in [11, 12, 13, 14, 15 | 16, 0] {
            now[1] = false;
            u.react(&now, &mut m);
            now[1] = true;
            assert_eq!(value(&u.react(&now, &mut m)), wanted);
        }
    }

    #[test]
    fn a_byte_is_shifted_out() {
        // Serial input, clock, clear, clock of the outputs, output enable.
        let (u, mut m) = unit("74HC595");
        let byte = 0b1011_0010_u32;
        u.react(&[false, false, true, false, false], &mut m);
        for i in (0..8).rev() {
            let bit = byte >> i & 1 == 1;
            u.react(&[bit, false, true, false, false], &mut m);
            u.react(&[bit, true, true, false, false], &mut m);
        }
        let out = u.react(&[false, false, true, true, false], &mut m);
        assert_eq!(value(&out[..8]), byte);
        assert_eq!(u.react(&[false, false, true, true, true], &mut m)[0], Drive::Off);
    }

    #[test]
    fn a_flip_flop_takes_what_was_there() {
        let (u, mut m) = unit("74HC74");
        u.react(&[true, false, true, true], &mut m);
        // Data and clock change at once: the old data counts.
        assert_eq!(value(&u.react(&[false, true, true, true], &mut m)), 1);
        assert_eq!(value(&u.react(&[false, true, true, false], &mut m)), 2);
        assert_eq!(value(&u.react(&[false, true, false, true], &mut m)), 1);
    }

    #[test]
    fn digits_light_up() {
        let (u, mut m) = unit("CD4511");
        let shown = u.react(&[true, true, false, false, true, true, false], &mut m);
        assert_eq!(value(&shown), 0x4f);
        let (u, mut m) = unit("74HC4051");
        let ways = u.react(&[false, true, false, true], &mut m);
        assert_eq!(value(&ways), 1 << 5);
    }

    /// A chip as its package stands there: levels by the numbers of its pins.
    fn stand(name: &str) -> impl FnMut(&[u32]) -> Vec<(u32, Drive)> {
        let unit = &chip(name).unwrap().0[0];
        let mut memory = Memory::default();
        move |high| {
            let now: Vec<_> = unit
                .inputs
                .iter()
                .map(|p| matches!(p, Pin::Number(n) if high.contains(n)))
                .collect();
            let out = unit.react(&now, &mut memory);
            let pins = unit.outputs.iter().zip(out);
            pins.filter_map(|(o, d)| match o {
                Out::Pin(Pin::Number(n)) => Some((*n, d)),
                _ => None,
            })
            .collect()
        }
    }

    /// The number that stands at some pins, the lowest bit first.
    fn at(out: &[(u32, Drive)], pins: &[u32]) -> u32 {
        let high = |pin: &u32| out.iter().any(|(p, d)| p == pin && *d == Drive::High);
        pins.iter().enumerate().map(|(i, p)| u32::from(high(p)) << i).sum()
    }

    #[test]
    fn formulas_do_as_the_chips() {
        // An adder: 9 + 7 + 1.
        let sum = stand("74HC283")(&[5, 12, 6, 2, 15, 7]);
        assert_eq!(at(&sum, &[4, 1, 13, 10, 9]), 17);
        // Ten counts, once with the halves of a 7490 tied together.
        let mut chip = stand("74LS90");
        let mut half = false;
        for n in 0..25 {
            let mut now = if half { vec![1] } else { vec![] };
            let out = chip(&[now.clone(), vec![14]].concat());
            assert_eq!(at(&out, &[12, 9, 8, 11]), n % 10);
            let out = chip(&now);
            half = at(&out, &[12]) == 1;
            now = if half { vec![1] } else { vec![] };
            chip(&now);
        }
        // Up and down, over the ends.
        for (name, last) in [("74HC190", 9), ("74HC191", 15)] {
            let mut chip = stand(name);
            chip(&[]);
            chip(&[11, 5]);
            let out = chip(&[11, 5, 14]);
            assert_eq!(at(&out, &[3, 2, 6, 7]), last, "{name}");
            chip(&[11]);
            let out = chip(&[11, 14]);
            assert_eq!(at(&out, &[3, 2, 6, 7]), 0, "{name}");
        }
        for (name, last) in [("CD4510", 9), ("CD4516", 15), ("CD4029", 9)] {
            let mut chip = stand(name);
            chip(&[1]);
            chip(&[]);
            assert_eq!(at(&chip(&[15]), &[6, 11, 14, 2]), last, "{name}");
        }
        // The highest of the inputs that are low, and nothing at all.
        let mut chip = stand("74HC148");
        assert_eq!(at(&chip(&[10, 11, 12, 13, 1, 3, 4]), &[9, 7, 6, 14, 15]), 0b10010);
        assert_eq!(at(&chip(&[10, 11, 12, 13, 1, 2, 3, 4]), &[9, 7, 6, 14, 15]), 0b01111);
        // One bit of eight, held.
        let mut chip = stand("74HC259");
        chip(&[14, 15]);
        chip(&[15, 13, 1, 3]);
        assert_eq!(at(&chip(&[14, 15]), &[4, 5, 6, 7, 9, 10, 11, 12]), 1 << 5);
        assert_eq!(at(&chip(&[14]), &[4, 5, 6, 7, 9, 10, 11, 12]), 0);
        // J and K high: it turns at each fall of its clock.
        let mut chip = stand("74HC112");
        for n in 0..5 {
            chip(&[2, 3, 4, 15, 1]);
            assert_eq!(at(&chip(&[2, 3, 4, 15]), &[5, 6]), if n % 2 == 0 { 1 } else { 2 });
        }
        // Four words of four bits.
        let mut chip = stand("74LS670");
        chip(&[14, 15, 2]);
        chip(&[12, 13, 1]);
        assert_eq!(at(&chip(&[12, 5]), &[10, 9, 7, 6]), 0b101);
        assert_eq!(chip(&[12, 11])[0].1, Drive::Off);
        // A digit for a display without current.
        let four = at(&stand("CD4543")(&[1, 3]), &[9, 10, 11, 12, 13, 15, 14]);
        assert_eq!(four, 0x5b);
        let four = at(&stand("CD4543")(&[1, 3, 6]), &[9, 10, 11, 12, 13, 15, 14]);
        assert_eq!(four, 0x7f & !0x5b);
        // The gate one can lay out as one likes.
        assert_eq!(at(&stand("74LVC1G97")(&[6, 3]), &[4]), 1);
        assert_eq!(at(&stand("74LVC1G57")(&[]), &[4]), 1);
        // Outputs that only pull down.
        let out = stand("74LS145")(&[15]);
        assert_eq!((out[0].1, out[1].1), (Drive::Off, Drive::Low));
        // The outputs clear by themselves.
        let mut chip = stand("74HC594");
        chip(&[14, 10, 13]);
        chip(&[14, 10, 13, 11]);
        assert_eq!(at(&chip(&[10, 13, 12]), &[15, 1]), 1);
        assert_eq!(at(&chip(&[10]), &[15, 1]), 0);
    }
}
