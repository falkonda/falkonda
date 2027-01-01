//! How far off our numbers usually are, by what others measured on real boards.
//!
//! `measured.tsv` holds each measured value beside ours. `ecad-compare --measured FOLDER` works ours out anew.

use std::sync::LazyLock;

/// What is compared.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    /// Current while the board sleeps, and while it works.
    Asleep,
    Awake,
    /// How much warmer than the air something gets.
    Warmth,
    /// Of converters, at their inputs and outputs.
    RippleIn,
    RippleOut,
    /// The highest voltage as a live cable is plugged in.
    Jump,
    /// Until a supply is up.
    Start,
    /// What a board sends out, through the air and through its supply cable.
    Radiated,
    Conducted,
    /// Where an antenna is tuned to.
    Antenna,
    Coil,
    /// What fast lines lose.
    Loss,
    /// What a spark takes to break a chip.
    Spark,
    /// Currents of what sounds and of what turns.
    Sound,
    Motor,
    /// What the copper takes away.
    Lost,
}

/// All, with the word for each in `measured.tsv`, and what it is in a sentence.
const KINDS: [(Kind, &str, &str); 16] = [
    (Kind::Asleep, "asleep", "Currents asleep"),
    (Kind::Awake, "awake", "Currents awake"),
    (Kind::Warmth, "warmth", "Warmth above the air"),
    (Kind::RippleIn, "ripple-in", "Ripple at the input of converters"),
    (Kind::RippleOut, "ripple-out", "Ripple at the output of converters"),
    (Kind::Jump, "jump", "The jump of a live cable"),
    (Kind::Start, "start", "Times until supplies are up"),
    (Kind::Radiated, "radiated", "Noise through the air"),
    (Kind::Conducted, "conducted", "Noise on the supply cable"),
    (Kind::Antenna, "antenna", "Frequencies of antennas"),
    (Kind::Coil, "coil", "Coils drawn in copper"),
    (Kind::Loss, "loss", "Losses of fast lines"),
    (Kind::Spark, "spark", "Sparks that break a chip"),
    (Kind::Sound, "sound", "Currents of buzzers"),
    (Kind::Motor, "motor", "Currents of motors"),
    (Kind::Lost, "lost", "Voltage lost in the copper"),
];

/// How sure a measured value is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sure {
    /// The board, what it did and how it was measured are told.
    Good,
    /// Something had to be taken for granted, which the remark says.
    Fair,
    /// Rounded, or read off a picture.
    Rough,
}

/// Something that was measured.
#[derive(Clone, PartialEq, Debug)]
pub struct Measured {
    pub kind: Kind,
    /// The key of its board.
    pub board: &'static str,
    /// Under which conditions, in words that `ecad-compare` reads. Behind `by ` stands who works it out else.
    pub how: &'static str,
    pub was: f64,
    /// `None` until it was worked out for the first time.
    pub ours: Option<f64>,
    pub unit: &'static str,
    pub sure: Sure,
    pub source: &'static str,
    pub remark: &'static str,
}

/// A board on which something was measured.
#[derive(Clone, PartialEq, Debug)]
pub struct Tested {
    pub key: &'static str,
    pub maker: &'static str,
    pub name: &'static str,
    /// Where its files are, or nothing if there are none.
    pub link: &'static str,
    /// The board in them.
    pub file: &'static str,
}

/// How loud a noise is (`dBuV`, `dBuV/m`) is told in decibels, all else in parts of what was measured.
fn is_level(unit: &str) -> bool {
    unit.starts_with("dBu")
}

impl Measured {
    /// How often one of the two has the other in it, 1 or more, or the decibels between them.
    pub fn error(&self) -> Option<f64> {
        let ours = self.ours?;
        if is_level(self.unit) {
            return Some((ours - self.was).abs());
        }
        let times = ours.max(1e-12) / self.was;
        Some(times.max(1.0 / times))
    }

    pub fn is_low(&self) -> bool {
        self.ours.is_some_and(|o| o < self.was)
    }
}

pub struct Table {
    pub boards: Vec<Tested>,
    pub values: Vec<Measured>,
}

pub static TABLE: LazyLock<Table> = LazyLock::new(|| read(include_str!("measured.tsv")).unwrap_or_else(|line| panic!("measured.tsv: {line}")));

/// Reads the table, or tells the line that can't be read.
pub fn read(text: &'static str) -> Result<Table, &'static str> {
    let mut out = Table { boards: Vec::new(), values: Vec::new() };
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let words: Vec<&str> = line.split('\t').map(str::trim).collect();
        match words[..] {
            ["board", key, maker, name, link, file] => out.boards.push(Tested { key, maker, name, link, file }),
            [kind, board, how, was, ours, unit, sure, source, remark] => out.values.push(Measured {
                kind: KINDS.iter().find(|k| k.1 == kind).ok_or(line)?.0,
                board: out.boards.iter().find(|b| b.key == board).ok_or(line)?.key,
                how,
                was: was.parse().ok().filter(|w| *w != 0.0).ok_or(line)?,
                ours: if ours == "-" { None } else { Some(ours.parse().map_err(|_| line)?) },
                unit,
                sure: match sure {
                    "good" => Sure::Good,
                    "fair" => Sure::Fair,
                    "rough" => Sure::Rough,
                    _ => return Err(line),
                },
                source,
                remark,
            }),
            _ => return Err(line),
        }
    }
    Ok(out)
}

/// How far off numbers of one kind are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Usual {
    pub kind: Kind,
    pub values: usize,
    pub boards: usize,
    /// In the middle of all, and the worst: times, or decibels.
    pub middle: f64,
    pub worst: f64,
    pub is_decibel: bool,
    /// The part of them where ours is lower than what was measured.
    pub low: f64,
}

/// `None` if nobody measured one that we found.
pub fn usual(kind: Kind) -> Option<Usual> {
    of(kind, &TABLE)
}

fn of(kind: Kind, table: &Table) -> Option<Usual> {
    let own: Vec<(&Measured, f64)> = table.values.iter().filter(|v| v.kind == kind).filter_map(|v| Some((v, v.error()?))).collect();
    let mut errors: Vec<f64> = own.iter().map(|o| o.1).collect();
    errors.sort_by(f64::total_cmp);
    let mut boards: Vec<&str> = own.iter().map(|o| o.0.board).collect();
    boards.sort_unstable();
    boards.dedup();
    let half = errors.len() / 2;
    let middle = if errors.len() % 2 == 1 { errors[half] } else { 0.5 * (errors.get(half.checked_sub(1)?)? + errors[half]) };
    Some(Usual {
        kind,
        values: errors.len(),
        boards: boards.len(),
        middle,
        worst: *errors.last()?,
        is_decibel: is_level(own[0].0.unit),
        low: own.iter().filter(|o| o.0.is_low()).count() as f64 / own.len() as f64,
    })
}

/// An error in the form one says it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Far {
    Percent(f64),
    Times(f64),
    Decibels(f64),
}

impl std::fmt::Display for Far {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Far::Percent(by) => write!(f, "{by} %"),
            Far::Times(by) => write!(f, "{by} times"),
            Far::Decibels(by) => write!(f, "{by} dB"),
        }
    }
}

impl Usual {
    /// An error, rounded as much as it deserves.
    pub fn far(&self, by: f64) -> Far {
        match by {
            by if self.is_decibel => Far::Decibels(by.round()),
            by if by < 1.095 => Far::Percent((100.0 * (by - 1.0)).round()),
            by if by < 1.95 => Far::Percent(10.0 * (10.0 * (by - 1.0)).round()),
            by if by < 9.5 => Far::Times((10.0 * by).round() / 10.0),
            by => Far::Times(by.round()),
        }
    }

    /// Whether ours are mostly lower than what was measured, or mostly higher, if it is one of both.
    pub fn is_mostly_low(&self) -> Option<bool> {
        match self.low {
            _ if self.values < 4 => None,
            low if low >= 0.75 => Some(true),
            low if low <= 0.25 => Some(false),
            _ => None,
        }
    }

    /// `usually 20 % off, at worst 2.3 times, mostly too low (31 measured values, 12 boards)`.
    pub fn says(&self) -> String {
        let side = match self.is_mostly_low() {
            Some(true) => ", mostly too low",
            Some(false) => ", mostly too high",
            None => "",
        };
        let s = |n: usize| if n == 1 { "" } else { "s" };
        format!(
            "usually {} off, at worst {}{side} ({} measured value{}, {} board{})",
            self.far(self.middle), self.far(self.worst), self.values, s(self.values), self.boards, s(self.boards)
        )
    }
}

/// The word for a kind in the table, and what it is called.
pub fn named(kind: Kind) -> (&'static str, &'static str) {
    let own = KINDS.iter().find(|k| k.0 == kind).map(|k| (k.1, k.2));
    own.unwrap_or(("", ""))
}

pub fn kinds() -> impl Iterator<Item = Kind> {
    KINDS.iter().map(|k| k.0)
}

/// One sentence for a page that shows numbers of this kind.
pub fn says(kind: Kind) -> String {
    let name = named(kind).1;
    match usual(kind) {
        Some(usual) => format!("{name}: {}.", usual.says()),
        None => format!("{name}: never compared with a real board."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_count_the_same_both_ways() {
        let text = "board\ta\tMaker\tOne\t\t\nboard\tb\tMaker\tTwo\t\t\n\
            asleep\ta\t\t10\t20\tuA\tgood\t\t\nasleep\tb\t\t10\t5\tuA\tgood\t\t\nasleep\tb\t\t10\t11\tuA\trough\t\t\n\
            asleep\tb\t\t10\t-\tuA\trough\t\t\nradiated\ta\t\t40\t43\tdBuV\tfair\t\t\n";
        let table = read(text).unwrap();
        let asleep = of(Kind::Asleep, &table).unwrap();
        assert_eq!((asleep.values, asleep.boards, asleep.middle, asleep.worst), (3, 2, 2.0, 2.0));
        assert_eq!(asleep.says(), "usually 2 times off, at worst 2 times (3 measured values, 2 boards)");
        assert_eq!(of(Kind::Radiated, &table).unwrap().says(), "usually 3 dB off, at worst 3 dB (1 measured value, 1 board)");
        assert_eq!(of(Kind::Motor, &table), None);
        assert_eq!(read("asleep\tnobody\t\t1\t1\tuA\tgood\t\t").err(), Some("asleep\tnobody\t\t1\t1\tuA\tgood\t\t"));
    }

    #[test]
    fn the_table_holds_twenty_boards_and_says_where_from() {
        assert!(TABLE.boards.len() >= 20);
        for b in &TABLE.boards {
            assert!(TABLE.values.iter().any(|v| v.board == b.key), "{}: nothing measured", b.key);
        }
        for v in &TABLE.values {
            assert!(v.source.starts_with("http") || v.how.starts_with("by "), "{v:?}");
            assert!(v.sure != Sure::Fair || !v.remark.is_empty(), "{v:?}: what was taken for granted?");
            assert!(v.ours.is_some(), "{v:?}: run `ecad-compare --measured`");
        }
    }
}
