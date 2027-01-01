//! What things cost: as a factory told on its page on a day, or as a person typed it in.

use ecad_finish::{Factory, extra_for_back};
use ecad_say::{Measure, Said, Word, say, word};
use std::io;
use std::path::{Path, PathBuf};

/// What a factory wants money for, each for one order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// Each kind of part that a machine has to be loaded with.
    PartKind,
    SecondSide,
    /// Soldering by hand, once.
    ByHand,
    /// Each joint that is soldered by hand.
    Joint,
    SmallHoles,
    FineCopper,
    ShortVias,
    Oversize,
    InnerLayers,
}

impl What {
    pub const ALL: [What; 9] = [
        What::PartKind,
        What::SecondSide,
        What::ByHand,
        What::Joint,
        What::SmallHoles,
        What::FineCopper,
        What::ShortVias,
        What::Oversize,
        What::InnerLayers,
    ];

    /// In a file and in a command.
    pub fn word(self) -> &'static str {
        match self {
            What::PartKind => "kind",
            What::SecondSide => "side",
            What::ByHand => "hand",
            What::Joint => "joint",
            What::SmallHoles => "holes",
            What::FineCopper => "fine",
            What::ShortVias => "vias",
            What::Oversize => "size",
            What::InnerLayers => "layers",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            What::PartKind => word!("Each kind of part"),
            What::SecondSide => word!("Parts on the second side"),
            What::ByHand => word!("Soldering by hand"),
            What::Joint => word!("Each joint by hand"),
            What::SmallHoles => word!("Small holes"),
            What::FineCopper => word!("Fine tracks and gaps"),
            What::ShortVias => word!("Vias that end inside"),
            What::Oversize => word!("Over the cheap size"),
            What::InnerLayers => word!("Two more layers"),
        }
    }
}

/// Amounts for one order. What nobody told is open.
#[derive(Clone, PartialEq, Debug)]
pub struct Prices {
    /// Such as `dollars`. Stands behind the amount.
    pub currency: String,
    amounts: [Option<f64>; What::ALL.len()],
    /// From where they are, for what the person did not type in.
    told: Option<(&'static str, &'static str)>,
    own: [bool; What::ALL.len()],
}

/// "PCB Assembly Price" of JLCPCB, last changed there on 22 October 2026: $1.53 to load a kind of part with its standard
/// service, $3.58 an order and $0.0164 a joint by hand. Its second side is in [`extra_for_back`].
const JLCPCB: [(What, f64); 3] = [(What::PartKind, 1.53), (What::ByHand, 3.58), (What::Joint, 0.0164)];
const PAGE: (&str, &str) = ("jlcpcb.com/help/article/pcb-assembly-price", "2026-12-31");

impl Default for Prices {
    /// Nothing is known.
    fn default() -> Prices {
        Prices { currency: word!("dollars").to_owned(), amounts: Default::default(), told: None, own: Default::default() }
    }
}

impl Prices {
    /// What the page of a factory says. Most tell no amounts.
    pub fn of(factory: &Factory) -> Prices {
        let mut out = Prices::default();
        if factory.name == "JLCPCB" {
            JLCPCB.iter().for_each(|(what, v)| out.amounts[*what as usize] = Some(*v));
            out.amounts[What::SecondSide as usize] = Some(extra_for_back());
            out.told = Some(PAGE);
        }
        out
    }

    pub fn get(&self, what: What) -> Option<f64> {
        self.amounts[what as usize]
    }

    pub fn is_own(&self, what: What) -> bool {
        self.own[what as usize]
    }

    /// The page with the amounts that nobody typed in, and the day on which it was read.
    pub fn told(&self) -> Option<(&'static str, &'static str)> {
        let is_used = What::ALL.iter().any(|w| self.get(*w).is_some() && !self.is_own(*w));
        self.told.filter(|_| is_used)
    }

    pub fn has_own(&self) -> bool {
        self.own.contains(&true)
    }

    pub fn set(&mut self, what: What, amount: f64) {
        self.amounts[what as usize] = Some(amount);
        self.own[what as usize] = true;
    }

    /// An amount with its currency, such as `about 1.50 dollars`.
    pub fn words(&self, amount: f64) -> Said {
        let digits = if amount >= 20.0 { 0 } else { 2 };
        // The currency is known if it is the one of the page.
        say!("{} {}", Measure(&format!("{amount:.digits$}")), Word(&self.currency))
    }

    /// Reads lines such as `side = 40` over what is there already. Says which line it doesn't understand.
    pub fn read(&mut self, text: &str) -> Result<(), Said> {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (name, value) = line.split_once('=').ok_or_else(|| say!("“{line}” is not like “side = 40”"))?;
            self.put(name.trim(), value.trim())?;
        }
        Ok(())
    }

    /// One amount by its word, or the currency.
    pub fn put(&mut self, name: &str, value: &str) -> Result<(), Said> {
        if name == "currency" {
            let currency: String = value.chars().filter(|c| !c.is_control()).take(12).collect();
            if currency.is_empty() {
                return Err(say!("The currency needs a name"));
            }
            // Amounts of the page are in dollars.
            if currency != self.currency {
                let is_own = self.own;
                self.amounts.iter_mut().zip(is_own).filter(|(_, own)| !own).for_each(|(a, _)| *a = None);
            }
            self.currency = currency;
            return Ok(());
        }
        let what = What::ALL.into_iter().find(|w| w.word() == name);
        let what = what.ok_or_else(|| {
            let all: Vec<&str> = What::ALL.iter().map(|w| w.word()).collect();
            say!("“{name}” has no price. There are: currency, {}", all.join(", "))
        })?;
        let amount = value.replace(',', ".").parse::<f64>().ok().filter(|v| (0.0..1e6).contains(v));
        self.set(what, amount.ok_or_else(|| say!("“{value}” is no amount"))?);
        Ok(())
    }

    /// What a person typed in, as [`Self::read`] reads it.
    pub fn write(&self) -> String {
        let mut out = format!("# Prices of one's own factory, each for one order\ncurrency = {}\n", self.currency);
        for what in What::ALL.into_iter().filter(|w| self.is_own(*w)) {
            out += &format!("{} = {}\n", what.word(), self.get(what).unwrap_or_default());
        }
        out
    }

    /// Where the prices of one's own factory are kept, for all boards.
    pub fn file() -> Option<PathBuf> {
        let dir = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let base = if cfg!(windows) {
            dir("APPDATA")?
        } else if cfg!(target_os = "macos") {
            dir("HOME")?.join("Library/Application Support")
        } else {
            dir("XDG_CONFIG_HOME").or_else(|| Some(dir("HOME")?.join(".config")))?
        };
        Some(base.join("ecad").join("prices"))
    }

    /// Those of a factory, with what stands in a file of one's own over them.
    pub fn with_own(factory: &Factory, file: &Path) -> Result<Prices, Said> {
        let mut out = Prices::of(factory);
        match std::fs::read_to_string(file) {
            Ok(text) => out.read(&text).map_err(|e| say!("{}: {e}", file.display()))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(say!("{}: {e}", file.display())),
        }
        Ok(out)
    }

    /// Keeps what was typed in. Without any the file goes.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if !self.has_own() {
            return match std::fs::remove_file(file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        ecad_save::write(file, self.write())
    }
}
