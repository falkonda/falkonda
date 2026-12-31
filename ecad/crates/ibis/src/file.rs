//! What stands in an IBIS file.

use crate::curve::Curve;

/// Which of the three columns of a file. Makers give them for a usual chip, a slow and weak one, and a fast and
/// strong one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Corner {
    #[default]
    Typical,
    Slow,
    Fast,
}

/// A value for each corner.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Three {
    pub typ: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl Three {
    pub fn one(value: f64) -> Three {
        Three { typ: value, min: None, max: None }
    }

    /// The usual value stands in where a maker gave none.
    pub fn at(&self, corner: Corner) -> f64 {
        match corner {
            Corner::Typical => self.typ,
            Corner::Slow => self.min.unwrap_or(self.typ),
            Corner::Fast => self.max.unwrap_or(self.typ),
        }
    }
}

/// Rows of `x` with a value for each corner, `NaN` where there is `NA`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Table(pub Vec<[f64; 4]>);

impl Table {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn column(corner: Corner) -> usize {
        match corner {
            Corner::Typical => 1,
            Corner::Slow => 2,
            Corner::Fast => 3,
        }
    }

    /// Whether it has values of its own for a corner.
    pub fn has(&self, corner: Corner) -> bool {
        let c = Table::column(corner);
        self.0.iter().filter(|r| r[c].is_finite()).count() > 1
    }

    /// The typical curve stands in for a corner without any values.
    pub fn at(&self, corner: Corner) -> Curve {
        let column = if self.has(corner) { Table::column(corner) } else { 1 };
        Curve::new(self.0.iter().map(|r| [r[0], r[column]]).collect())
    }
}

/// Resistance, inductance and capacitance of the way from the pin to the silicon.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Way {
    pub ohms: f64,
    pub henries: f64,
    pub farads: f64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct File {
    /// Where it was read from, without folders.
    pub name: String,
    pub version: String,
    pub revision: String,
    pub date: String,
    pub source: String,
    pub notes: String,
    pub copyright: String,
    pub components: Vec<Component>,
    pub selectors: Vec<Selector>,
    pub models: Vec<Model>,
    /// Additions to models, which switch on by themselves.
    pub submodels: Vec<Model>,
    pub packages: Vec<PackageModel>,
    pub problems: Vec<Problem>,
}

/// What could not be read, or is there and not used.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

/// A chip in its case.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Component {
    pub name: String,
    pub manufacturer: String,
    /// Of all pins that have no values of their own.
    pub ohms: Three,
    pub henries: Three,
    pub farads: Three,
    /// The name of a [`PackageModel`].
    pub package_model: String,
    pub pins: Vec<Pin>,
    pub pairs: Vec<Pair>,
    /// Parts inside of the chip from pin to pin.
    pub series: Vec<Series>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pin {
    /// As on the footprint: `12` or `AB3`.
    pub name: String,
    pub signal: String,
    /// A model or a selector, or one of `POWER`, `GND` and `NC`.
    pub model: String,
    pub ohms: Option<f64>,
    pub henries: Option<f64>,
    pub farads: Option<f64>,
}

impl Pin {
    pub fn is_signal(&self) -> bool {
        !["POWER", "GND", "NC", "NA", "CIRCUITCALL"].iter().any(|w| self.model.eq_ignore_ascii_case(w)) && !self.model.is_empty()
    }
}

/// Two pins that send one signal.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pair {
    pub pin: String,
    pub inverted: String,
    /// How many volts between them a receiver wants to see, if it is said.
    pub volts: Option<f64>,
    /// How much later the inverted one is.
    pub late: Three,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Series {
    pub pins: [String; 2],
    pub model: String,
}

/// One name for several settings of a pin. The first is what the maker takes if nobody chooses.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Selector {
    pub name: String,
    pub choices: Vec<Choice>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Choice {
    pub model: String,
    pub says: String,
}

/// Values of a case for each pin, more exact than those of the component.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PackageModel {
    pub name: String,
    pub pins: Vec<(String, Way)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Input,
    Output,
    Both,
    /// Can let go of its line.
    ThreeState,
    /// Pulls down only.
    OpenDrain,
    BothOpenDrain,
    /// Pulls up only.
    OpenSource,
    BothOpenSource,
    /// Something at a line that sends and hears nothing.
    Terminator,
    Series,
    SeriesSwitch,
}

impl Kind {
    pub fn sends(self) -> bool {
        use Kind::*;
        matches!(self, Output | Both | ThreeState | OpenDrain | BothOpenDrain | OpenSource | BothOpenSource)
    }

    pub fn hears(self) -> bool {
        matches!(self, Kind::Input | Kind::Both | Kind::BothOpenDrain | Kind::BothOpenSource)
    }

    /// Whether it can be at a line without sending.
    pub fn lets_go(self) -> bool {
        self != Kind::Output
    }
}

/// How a pin was measured while it switched.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wave {
    pub ohms: f64,
    pub volts: Three,
    pub farads: f64,
    pub henries: f64,
    /// Seconds and volts.
    pub table: Table,
}

/// Volts for a number of seconds, from 20 % to 80 %.
pub type Slope = [f64; 2];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Model {
    pub name: String,
    pub kind: Kind,
    /// Of the kind ECL: both halves pull against the upper supply.
    pub is_ecl: bool,
    pub is_inverting: bool,
    /// What an input takes for a zero and a one.
    pub low: Option<Three>,
    pub high: Option<Three>,
    /// Where time is measured, and with what at the pin.
    pub measured_at: Option<f64>,
    pub test_farads: Option<f64>,
    pub test_ohms: Option<f64>,
    pub test_volts: Option<f64>,
    /// What the silicon holds.
    pub farads: Three,
    /// The same in parts, each at one of the supplies. Only where a file has no value for all of it.
    pub(crate) split: Option<Three>,
    pub supply: Option<Three>,
    /// Where the four tables count from, if not from the supply and ground.
    pub pullup_from: Option<Three>,
    pub pulldown_from: Option<Three>,
    pub power_clamp_from: Option<Three>,
    pub ground_clamp_from: Option<Three>,
    /// Amperes into the pin by volts. Those of pullup and power clamp count volts from the supply down.
    pub pullup: Table,
    pub pulldown: Table,
    pub power_clamp: Table,
    pub ground_clamp: Table,
    /// Resistors in the chip from the pin to ground and to the supply.
    pub ground_ohms: Option<Three>,
    pub power_ohms: Option<Three>,
    /// A resistor and a capacitor in a row to ground.
    pub ac: Option<(Three, Three)>,
    /// How steep it rises and falls, by corner, and into how many ohms.
    pub rises: Option<[Option<Slope>; 3]>,
    pub falls: Option<[Option<Slope>; 3]>,
    pub ramp_ohms: f64,
    pub rising: Vec<Wave>,
    pub falling: Vec<Wave>,
    /// Between two pins.
    pub series_ohms: Option<Three>,
    /// Names of submodels, and whether they count while it sends, listens or always.
    pub adds: Vec<(String, String)>,
    /// Has a program of its maker for quick serial lines (AMI), which is never run.
    pub has_program: bool,
    /// Is described in another language, so that the tables here are missing or not all.
    pub is_external: bool,
}

impl File {
    /// A model by its name. Names count with large and small letters, but not all makers keep to it.
    pub fn model(&self, name: &str) -> Option<&Model> {
        let is = |m: &&Model| m.name == name;
        self.models.iter().find(is).or_else(|| self.models.iter().find(|m| m.name.eq_ignore_ascii_case(name)))
    }

    pub fn selector(&self, name: &str) -> Option<&Selector> {
        let all = &self.selectors;
        all.iter().find(|s| s.name == name).or_else(|| all.iter().find(|s| s.name.eq_ignore_ascii_case(name)))
    }

    /// All settings of a pin with what the maker says about each. One without words for a pin with just one.
    pub fn choices(&self, pin: &Pin) -> Vec<(&Model, &str)> {
        if let Some(s) = self.selector(&pin.model) {
            return s.choices.iter().filter_map(|c| Some((self.model(&c.model)?, &*c.says))).collect();
        }
        self.model(&pin.model).map(|m| (m, "")).into_iter().collect()
    }

    /// The case around a pin: the most exact of what the file has.
    pub fn way(&self, component: &Component, pin: &Pin, corner: Corner) -> Way {
        let exact = self.packages.iter().find(|p| p.name.eq_ignore_ascii_case(&component.package_model));
        if let Some((_, way)) = exact.and_then(|p| p.pins.iter().find(|q| q.0.eq_ignore_ascii_case(&pin.name))) {
            return *way;
        }
        // A slow chip is one in a case that slows it down, whose values are the large ones.
        let of = |own: Option<f64>, all: &Three| {
            own.unwrap_or(match corner {
                Corner::Typical => all.typ,
                Corner::Slow => all.max.unwrap_or(all.typ),
                Corner::Fast => all.min.unwrap_or(all.typ),
            })
        };
        Way {
            ohms: of(pin.ohms, &component.ohms),
            henries: of(pin.henries, &component.henries),
            farads: of(pin.farads, &component.farads),
        }
    }
}

impl Component {
    pub fn pin(&self, name: &str) -> Option<&Pin> {
        self.pins.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// The pair that a pin belongs to, and whether it is the inverted half.
    pub fn pair(&self, pin: &str) -> Option<(&Pair, bool)> {
        self.pairs.iter().find_map(|p| {
            let is = |n: &str| n.eq_ignore_ascii_case(pin);
            (is(&p.pin) || is(&p.inverted)).then(|| (p, is(&p.inverted)))
        })
    }
}
