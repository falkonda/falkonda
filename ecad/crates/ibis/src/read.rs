//! Reads IBIS files, from version 1.1 to 7.2, and the package files (`.pkg`) beside them.
//!
//! Real files keep the rules only roughly, so nothing stops it: what can't be read is told with its line, and all
//! else is used.

use crate::file::*;
use crate::number::number;

/// More problems than this say nothing new.
const PROBLEMS: usize = 100;

/// What the lines after a keyword belong to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    /// Nothing that is used.
    Nothing,
    Text(Text),
    Package,
    Pins,
    Pairs,
    SeriesPins,
    Choices,
    /// The lines of a model before its first table.
    Model,
    ModelSpec,
    Adds,
    Table(What),
    Ramp,
    Wave { rises: bool },
    /// Of a package model: its pins, and which of its three matrices.
    Stubs,
    Matrix(usize),
    /// Up to the keyword that ends it.
    Foreign(&'static str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Text {
    Source,
    Notes,
    Copyright,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Pullup,
    Pulldown,
    PowerClamp,
    GroundClamp,
}

struct Reader {
    file: File,
    at: At,
    line: usize,
    comment: char,
    /// Whether the last model is one of the submodels.
    in_submodel: bool,
    /// The row of a matrix, by its place among the pins.
    row: Option<usize>,
    /// Whether the diagonal of that row was seen.
    is_diagonal: bool,
    is_sparse: bool,
    /// Pieces of the way of a pin that belong to a branch of it.
    fork: usize,
    has_columns: [bool; 3],
}

/// Files are in ASCII by the rules, but names and remarks of makers are not always.
pub(crate) fn words_of(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// `[Model Selector]`, `[model_selector]` and `[MODEL  SELECTOR]` are the same.
fn plain(keyword: &str) -> String {
    let words = keyword.split(|c: char| c == '_' || c.is_whitespace()).filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join(" ").to_ascii_lowercase()
}

impl File {
    /// Reads all that can be read. `None` if it is no IBIS file at all.
    pub fn read(name: &str, bytes: &[u8]) -> Option<File> {
        let text = words_of(bytes);
        let mut r = Reader {
            file: File { name: name.to_owned(), ..File::default() },
            at: At::Nothing,
            line: 0,
            comment: '|',
            in_submodel: false,
            row: None,
            is_diagonal: false,
            is_sparse: false,
            fork: 0,
            has_columns: [false; 3],
        };
        for line in text.split('\n') {
            r.line += 1;
            if !r.take(line.trim_end_matches('\r')) {
                break;
            }
        }
        r.end();
        let f = r.file;
        let has_content = !f.models.is_empty() || !f.components.is_empty() || !f.packages.is_empty();
        (!f.version.is_empty() || has_content).then_some(f)
    }
}

impl Reader {
    fn problem(&mut self, what: impl Into<String>) {
        if self.file.problems.len() < PROBLEMS {
            self.file.problems.push(Problem { line: self.line, what: what.into() });
        }
    }

    fn component(&mut self) -> Option<&mut Component> {
        self.file.components.last_mut()
    }

    fn model(&mut self) -> Option<&mut Model> {
        if self.in_submodel { self.file.submodels.last_mut() } else { self.file.models.last_mut() }
    }

    /// Gives whether the file goes on.
    fn take(&mut self, line: &str) -> bool {
        // Files that choose another sign for remarks still use the usual one in places.
        let ends = |(_, c): &(usize, char)| *c == self.comment || (*c == '|' && self.comment != '|');
        let line = line.char_indices().find(ends).map_or(line, |(at, _)| &line[..at]);
        let line = line.trim();
        if line.is_empty() {
            return true;
        }
        if let Some(rest) = line.strip_prefix('[') {
            // `[Pin] signal_name` has words behind it, and a name such as `[Component] A[1]` can have brackets.
            if let Some((keyword, rest)) = rest.split_once(']') {
                let keyword = plain(keyword);
                return self.keyword(&keyword, rest.trim());
            }
        }
        self.inside(line);
        true
    }

    fn keyword(&mut self, keyword: &str, rest: &str) -> bool {
        if let At::Foreign(end) = self.at {
            if keyword == end {
                self.at = At::Model;
            }
            return true;
        }
        let first = || rest.split_whitespace().next().unwrap_or("").to_owned();
        let f = &mut self.file;
        match keyword {
            "end" => return false,
            "ibis ver" => f.version = first(),
            "comment char" => {
                if let Some(c) = rest.chars().next().filter(|_| rest.contains("_char") || rest.len() == 1) {
                    self.comment = c;
                }
            }
            "file name" => {}
            "file rev" => f.revision = rest.to_owned(),
            "date" => f.date = rest.to_owned(),
            "source" => return self.text(Text::Source, rest),
            "notes" => return self.text(Text::Notes, rest),
            "copyright" => return self.text(Text::Copyright, rest),
            "disclaimer" => self.at = At::Nothing,
            "component" => {
                f.components.push(Component { name: rest.to_owned(), ..Component::default() });
                self.at = At::Nothing;
            }
            "manufacturer" => {
                // Package models have one, too.
                if let Some(c) = self.component().filter(|c| c.manufacturer.is_empty()) {
                    c.manufacturer = rest.to_owned();
                }
            }
            "package" => self.at = At::Package,
            "package model" => {
                if let Some(c) = self.component() {
                    c.package_model = rest.to_owned();
                }
            }
            "pin" => {
                self.at = At::Pins;
                let words = plain(rest);
                self.has_columns = ["r pin", "l pin", "c pin"].map(|w| words.contains(w));
            }
            "diff pin" => self.at = At::Pairs,
            "series pin mapping" => self.at = At::SeriesPins,
            "model selector" => {
                f.selectors.push(Selector { name: first(), choices: Vec::new() });
                self.at = At::Choices;
            }
            "model" | "submodel" => {
                self.in_submodel = keyword == "submodel";
                let new = Model { name: first(), ramp_ohms: 50.0, ..Model::default() };
                if self.in_submodel { f.submodels.push(new) } else { f.models.push(new) }
                self.at = At::Model;
            }
            "model spec" | "submodel spec" => self.at = At::ModelSpec,
            "add submodel" => self.at = At::Adds,
            "pullup" => self.at = At::Table(What::Pullup),
            "pulldown" => self.at = At::Table(What::Pulldown),
            "power clamp" => self.at = At::Table(What::PowerClamp),
            "gnd clamp" => self.at = At::Table(What::GroundClamp),
            "ramp" => self.at = At::Ramp,
            "rising waveform" | "falling waveform" => {
                let rises = keyword.starts_with("rising");
                if let Some(m) = self.model() {
                    if rises { m.rising.push(Wave::default()) } else { m.falling.push(Wave::default()) }
                }
                self.at = At::Wave { rises };
            }
            "voltage range" | "pullup reference" | "pulldown reference" | "power clamp reference" | "gnd clamp reference" => {
                let Some(value) = three(rest) else {
                    self.problem(format!("[{keyword}] has no value"));
                    return true;
                };
                if let Some(m) = self.model() {
                    let to = match keyword {
                        "voltage range" => &mut m.supply,
                        "pullup reference" => &mut m.pullup_from,
                        "pulldown reference" => &mut m.pulldown_from,
                        "power clamp reference" => &mut m.power_clamp_from,
                        _ => &mut m.ground_clamp_from,
                    };
                    *to = Some(value);
                }
                self.at = At::Model;
            }
            "rgnd" | "rpower" | "rac" | "cac" | "r series" => {
                let value = three(rest);
                if let (Some(m), Some(value)) = (self.model(), value) {
                    match keyword {
                        "rgnd" => m.ground_ohms = Some(value),
                        "rpower" => m.power_ohms = Some(value),
                        "rac" => m.ac = Some((value, m.ac.map_or(Three::default(), |a| a.1))),
                        "cac" => m.ac = Some((m.ac.map_or(Three::default(), |a| a.0), value)),
                        _ => m.series_ohms = Some(value),
                    }
                }
                self.at = At::Model;
            }
            "algorithmic model" => {
                if let Some(m) = self.model() {
                    m.has_program = true;
                }
                self.at = At::Foreign("end algorithmic model");
            }
            "external model" => {
                if let Some(m) = self.model() {
                    m.is_external = true;
                }
                self.at = At::Foreign("end external model");
            }
            "external circuit" => self.at = At::Foreign("end external circuit"),
            "define package model" => {
                f.packages.push(PackageModel { name: rest.to_owned(), pins: Vec::new() });
                self.at = At::Nothing;
            }
            "pin numbers" => (self.at, self.fork) = (At::Stubs, 0),
            "resistance matrix" | "inductance matrix" | "capacitance matrix" => {
                self.is_sparse = plain(rest).contains("sparse");
                self.row = None;
                self.at = At::Matrix(match keyword.as_bytes()[0] {
                    b'r' => 0,
                    b'i' => 1,
                    _ => 2,
                });
            }
            "row" => {
                let (name, pins) = (first(), self.file.packages.last());
                self.row = pins.and_then(|p| p.pins.iter().position(|q| q.0.eq_ignore_ascii_case(&name)));
                self.is_diagonal = false;
            }
            "bandwidth" | "model data" | "end model data" | "number of pins" | "number of sections" | "oem" | "description" => {}
            "begin interconnect model set" | "interconnect model set" => {
                self.problem("the package is described by an interconnect model here; its simple values are used");
                self.at = At::Nothing;
            }
            _ => self.at = At::Nothing,
        }
        true
    }

    fn text(&mut self, text: Text, rest: &str) -> bool {
        self.at = At::Text(text);
        if !rest.is_empty() {
            self.inside(rest);
        }
        true
    }

    fn inside(&mut self, line: &str) {
        match self.at {
            At::Nothing | At::Foreign(_) => {}
            At::Text(t) => {
                let to = match t {
                    Text::Source => &mut self.file.source,
                    Text::Notes => &mut self.file.notes,
                    Text::Copyright => &mut self.file.copyright,
                };
                if !to.is_empty() {
                    to.push('\n');
                }
                to.push_str(line);
            }
            At::Package => {
                let Some((name, value)) = named(line) else { return };
                let Some(c) = self.component() else { return };
                match (name.as_str(), three(value)) {
                    ("r_pkg", Some(v)) => c.ohms = v,
                    ("l_pkg", Some(v)) => c.henries = v,
                    ("c_pkg", Some(v)) => c.farads = v,
                    _ => {}
                }
            }
            At::Pins => self.pin(line),
            At::Pairs => {
                let words: Vec<&str> = line.split_whitespace().collect();
                if let ([pin, inverted, rest @ ..], Some(c)) = (words.as_slice(), self.component()) {
                    let at = |i: usize| rest.get(i).and_then(|w| number(w));
                    let late = Three { typ: at(1).unwrap_or(0.0), min: at(2), max: at(3) };
                    c.pairs.push(Pair { pin: (*pin).to_owned(), inverted: (*inverted).to_owned(), volts: at(0), late });
                }
            }
            At::SeriesPins => {
                let words: Vec<&str> = line.split_whitespace().collect();
                if let ([a, b, model, ..], Some(c)) = (words.as_slice(), self.component()) {
                    c.series.push(Series { pins: [a, b].map(|s| (*s).to_owned()), model: (*model).to_owned() });
                }
            }
            At::Choices => {
                let (model, says) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                if let Some(s) = self.file.selectors.last_mut() {
                    s.choices.push(Choice { model: model.to_owned(), says: says.trim().to_owned() });
                }
            }
            At::Model | At::ModelSpec => self.of_model(line),
            At::Adds => {
                let mut words = line.split_whitespace().map(str::to_owned);
                if let (Some(name), Some(m)) = (words.next(), self.model()) {
                    m.adds.push((name, words.next().unwrap_or_else(|| "All".to_owned())));
                }
            }
            At::Table(what) => self.row_of_table(what, line),
            At::Ramp => self.ramp(line),
            At::Wave { rises } => self.wave(rises, line),
            At::Stubs => self.stub(line),
            At::Matrix(which) => self.matrix(which, line),
        }
    }

    fn pin(&mut self, line: &str) {
        let has = self.has_columns;
        let mut words = line.split_whitespace();
        let (Some(name), Some(signal)) = (words.next(), words.next()) else {
            return self.problem("a pin needs a number, a name and a model");
        };
        let mut pin = Pin { name: name.to_owned(), signal: signal.to_owned(), ..Pin::default() };
        pin.model = words.next().unwrap_or("NC").to_owned();
        let to = [&mut pin.ohms, &mut pin.henries, &mut pin.farads];
        // Columns can stand in any order, but in all files that exist they are in this one.
        for (to, _) in to.into_iter().zip(has).filter(|t| t.1 || has == [false; 3]) {
            *to = words.next().and_then(number);
        }
        if let Some(c) = self.component() {
            c.pins.push(pin);
        }
    }

    fn of_model(&mut self, line: &str) {
        let Some((name, value)) = named(line) else { return };
        if name == "model_type" {
            let Some((kind, is_ecl)) = kind_of(value) else {
                return self.problem(format!("the kind of model `{value}` is not known"));
            };
            if let Some(m) = self.model() {
                (m.kind, m.is_ecl) = (kind, is_ecl);
            }
            return;
        }
        let three = three(value);
        let Some(m) = self.model() else { return };
        match name.as_str() {
            "polarity" => m.is_inverting = value.to_ascii_lowercase().starts_with("inv"),
            "vinl" => m.low = three.or(m.low),
            "vinh" => m.high = three.or(m.high),
            "vmeas" => m.measured_at = three.map(|v| v.typ).or(m.measured_at),
            "cref" => m.test_farads = three.map(|v| v.typ).or(m.test_farads),
            "rref" => m.test_ohms = three.map(|v| v.typ).or(m.test_ohms),
            "vref" => m.test_volts = three.map(|v| v.typ).or(m.test_volts),
            "c_comp" => m.farads = three.unwrap_or(m.farads),
            // Parts of it that hang on the supplies. For a signal they are all the same.
            "c_comp_pullup" | "c_comp_pulldown" | "c_comp_power_clamp" | "c_comp_gnd_clamp" => {
                // Only counted where the whole is not given.
                if let Some(v) = three {
                    let sum = |a: Option<f64>, b: Option<f64>| Some(a.unwrap_or(0.0) + b?);
                    let own = m.split.get_or_insert_default();
                    *own = Three { typ: own.typ + v.typ, min: sum(own.min, v.min), max: sum(own.max, v.max) };
                }
            }
            _ => {}
        }
    }

    fn row_of_table(&mut self, what: What, line: &str) {
        let Some(row) = row(line) else {
            // Tables can end with values of the model again.
            if line.starts_with(|c: char| c.is_ascii_alphabetic()) {
                self.of_model(line);
            } else {
                self.problem("this row of a table has no numbers");
            }
            return;
        };
        if let Some(m) = self.model() {
            let table = match what {
                What::Pullup => &mut m.pullup,
                What::Pulldown => &mut m.pulldown,
                What::PowerClamp => &mut m.power_clamp,
                What::GroundClamp => &mut m.ground_clamp,
            };
            table.0.push(row);
        }
    }

    fn ramp(&mut self, line: &str) {
        let Some((name, value)) = named(line) else { return };
        if name == "r_load" {
            if let (Some(m), Some(v)) = (self.model(), number(value)) {
                m.ramp_ohms = v;
            }
            return;
        }
        // `1.2/0.8n`, with or without spaces around the line.
        let joined = value.split('/').map(str::trim).collect::<Vec<_>>().join("/");
        let all: Vec<Option<Slope>> = joined
            .split_whitespace()
            .map(|w| {
                let (volts, seconds) = w.split_once('/')?;
                Some([number(volts)?, number(seconds)?]).filter(|s| s[1] > 0.0 && s[0] != 0.0)
            })
            .collect();
        let all = std::array::from_fn(|i| all.get(i).copied().flatten());
        let Some(m) = self.model() else { return };
        match name.as_str() {
            "dv/dt_r" => m.rises = Some(all),
            "dv/dt_f" => m.falls = Some(all),
            _ => {}
        }
    }

    fn wave(&mut self, rises: bool, line: &str) {
        let Some(m) = self.model() else { return };
        let Some(wave) = (if rises { m.rising.last_mut() } else { m.falling.last_mut() }) else { return };
        if let Some(row) = row(line) {
            wave.table.0.push(row);
            return;
        }
        let Some((name, value)) = named(line) else { return };
        let Some(value) = number(value) else { return };
        match name.as_str() {
            "r_fixture" => wave.ohms = value,
            "v_fixture" => wave.volts.typ = value,
            "v_fixture_min" => wave.volts.min = Some(value),
            "v_fixture_max" => wave.volts.max = Some(value),
            "c_fixture" => wave.farads = value,
            "l_fixture" => wave.henries = value,
            _ => {}
        }
    }

    /// `A1 Len=1.2 L=8.35n C=3.34p R=0.01 / Len=0 L=1n /`, or only the name of a pin.
    fn stub(&mut self, line: &str) {
        let Some(p) = self.file.packages.last_mut() else { return };
        let line = line.replace('/', " / ").replace('=', " = ");
        let mut words = line.split_whitespace().peekable();
        let goes_on = words.peek().is_some_and(|w| ["/", "len", "fork", "endfork"].contains(&w.to_ascii_lowercase().as_str()));
        if !goes_on {
            let Some(name) = words.next() else { return };
            p.pins.push((name.to_owned(), Way::default()));
            self.fork = 0;
        }
        let Some((_, way)) = p.pins.last_mut() else { return };
        // Of a piece: how long it is, and what it has per length. A length of zero means all of it.
        let (mut long, mut piece) = (0.0, Way::default());
        let mut add = |long: f64, piece: &mut Way, is_branch: bool| {
            let by = if long > 0.0 { long } else { 1.0 };
            way.farads += piece.farads * by;
            if !is_branch {
                way.ohms += piece.ohms * by;
                way.henries += piece.henries * by;
            }
            *piece = Way::default();
        };
        while let Some(word) = words.next() {
            let word = word.to_ascii_lowercase();
            if word == "/" {
                add(long, &mut piece, self.fork > 0);
                long = 0.0;
                continue;
            }
            if word == "fork" {
                self.fork += 1;
                continue;
            }
            if word == "endfork" {
                self.fork = self.fork.saturating_sub(1);
                continue;
            }
            if words.next_if_eq(&"=").is_none() {
                continue;
            }
            let value = words.next().and_then(number).unwrap_or(0.0);
            match word.as_str() {
                "len" => long = value,
                "l" => piece.henries = value,
                "c" => piece.farads = value,
                "r" => piece.ohms = value,
                _ => {}
            }
        }
        add(long, &mut piece, self.fork > 0);
    }

    /// Only what a pin has by itself: the first value of a row, or in a sparse one that with its own name.
    fn matrix(&mut self, which: usize, line: &str) {
        let Some(row) = self.row.filter(|_| !self.is_diagonal) else { return };
        let Some((name, way)) = self.file.packages.last_mut().and_then(|p| p.pins.get_mut(row)) else { return };
        let mut words = line.split_whitespace();
        let value = if self.is_sparse {
            words.next().filter(|w| w.eq_ignore_ascii_case(name)).and_then(|_| words.next())
        } else {
            words.next()
        };
        let Some(value) = value.and_then(number) else { return };
        self.is_diagonal = true;
        match which {
            0 => way.ohms = value,
            1 => way.henries = value,
            _ => way.farads = value,
        }
    }

    /// What can only be said once all is read.
    fn end(&mut self) {
        for m in self.file.models.iter_mut().chain(&mut self.file.submodels) {
            if let Some(split) = m.split.filter(|_| m.farads.typ == 0.0) {
                m.farads = split;
            }
        }
        // Package models with pins but no values would hide those of the component.
        for p in &mut self.file.packages {
            p.pins.retain(|p| p.1 != Way::default());
        }
        let mut missing: Vec<String> = Vec::new();
        let f = &self.file;
        for pin in f.components.iter().flat_map(|c| &c.pins).filter(|p| p.is_signal()) {
            if f.model(&pin.model).is_none() && f.selector(&pin.model).is_none() && !missing.contains(&pin.model) {
                missing.push(pin.model.clone());
            }
        }
        self.line = 0;
        for name in missing {
            self.problem(format!("pins use the model `{name}`, which the file does not have"));
        }
    }
}

/// A name with what stands behind it: `C_comp 5pF`, `Vinl = 0.8V`, `R_load=50`.
fn named(line: &str) -> Option<(String, &str)> {
    let end = line.find(|c: char| c == '=' || c.is_whitespace())?;
    let value = line[end..].trim_start_matches(|c: char| c == '=' || c.is_whitespace());
    (!value.is_empty()).then(|| (line[..end].to_ascii_lowercase(), value))
}

/// One to three values.
fn three(words: &str) -> Option<Three> {
    let mut words = words.split_whitespace();
    let typ = number(words.next()?)?;
    let mut next = || words.next().and_then(number);
    Some(Three { typ, min: next(), max: next() })
}

/// Two to four numbers. The last ones may be missing.
fn row(line: &str) -> Option<[f64; 4]> {
    let mut words = line.split_whitespace();
    let mut out = [f64::NAN; 4];
    out[0] = number(words.next()?)?;
    let second = words.next()?;
    if number(second).is_none() && !second.eq_ignore_ascii_case("na") {
        return None;
    }
    out[1] = number(second).unwrap_or(f64::NAN);
    for (to, word) in out[2..].iter_mut().zip(words) {
        *to = number(word).unwrap_or(f64::NAN);
    }
    Some(out)
}

fn kind_of(words: &str) -> Option<(Kind, bool)> {
    let word = words.split_whitespace().next()?.to_ascii_lowercase().replace('-', "_");
    let (word, is_ecl) = match word.strip_suffix("_ecl") {
        Some(w) => (w, true),
        None => (word.as_str(), false),
    };
    let word = word.strip_suffix("_diff").unwrap_or(word);
    Some((
        match word {
            "input" => Kind::Input,
            "output" => Kind::Output,
            "i/o" => Kind::Both,
            "3_state" => Kind::ThreeState,
            "open_drain" | "open_sink" => Kind::OpenDrain,
            "i/o_open_drain" | "i/o_open_sink" => Kind::BothOpenDrain,
            "open_source" => Kind::OpenSource,
            "i/o_open_source" => Kind::BothOpenSource,
            "terminator" => Kind::Terminator,
            "series" => Kind::Series,
            "series_switch" => Kind::SeriesSwitch,
            _ => return None,
        },
        is_ecl,
    ))
}
