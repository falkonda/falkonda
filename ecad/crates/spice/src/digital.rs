//! Digital parts of the SPICE programs: U, N and O of PSpice, A of LTspice and of XSPICE.
//!
//! Wherever a pin of one is on a node with other parts, an interface of its family is put between:
//! that is known only when all else is, so a circuit with digital parts is expanded twice.

use crate::circuit::{Element, Kind, Setting, Settings};
use crate::flatten::{Flattener, Words};
use crate::logic::{
    Band, Clock, Delays, Does, Drive, Gate, Level, Part, Pick, PinDelay, PinDelays, Reader,
    Sense, Takes, Term, plays,
};
use crate::netlist::{Card, Netlist};
use crate::expr::Expr;
use crate::{Dialect, number};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Interfaces for those who have no library of PSpice.
pub(crate) static USUAL: LazyLock<Netlist> = LazyLock::new(|| {
    Netlist::parse(include_str!("usual_logic.cir"), Dialect::PSPICE).unwrap_or_default()
});

const POWER: &str = "$g_dpwr";
const GROUND: &str = "$g_dgnd";
/// What a far higher or lower voltage than any circuit has stands for.
const FAR: f64 = 1e30;

/// What stands between digital parts and all others.
#[derive(Default)]
pub(crate) struct Bridges {
    pub cards: Vec<Card>,
    /// The digital node that a pin of an element is on instead of its own.
    moved: HashMap<(String, usize), String>,
}

/// How many numbers in brackets follow the name of a digital part.
fn sizes(name: &str) -> Option<usize> {
    Some(match name {
        "buf" | "inv" | "xor" | "nxor" | "buf3" | "inv3" | "xor3" | "nxor3" | "dlyline" => 0,
        "and" | "nand" | "or" | "nor" | "and3" | "nand3" | "or3" | "nor3" | "bufa" | "inva"
        | "xora" | "nxora" | "buf3a" | "inv3a" | "xor3a" | "nxor3a" | "dff" | "jkff" | "dffde"
        | "jkffde" | "srff" | "dltch" | "pullup" | "pulldn" | "constraint" => 1,
        "anda" | "nanda" | "ora" | "nora" | "and3a" | "nand3a" | "or3a" | "nor3a" | "ao" | "oa"
        | "aoi" | "oai" | "logicexp" | "stim" | "rule" => 2,
        "pindly" => 3,
        _ => return None,
    })
}

/// Digital parts of PSpice that are not there yet, in plain words.
fn unknown(name: &str) -> String {
    let what = match name {
        "ram" | "rom" => "memories",
        "adc" | "dac" => "converters between voltages and numbers",
        "nbtg" | "pbtg" => "transfer gates",
        "pland" | "plor" | "plxor" | "plnand" | "plnor" | "plnxor" | "plandc" | "plorc"
        | "plxorc" | "plnandc" | "plnorc" | "plnxorc" => "programmable logic arrays",
        "fstim" => "stimuli from a file",
        _ => return format!("the digital part `{name}` is not known"),
    };
    format!("{what} of PSpice (`{name}`) are not supported yet")
}

/// Terms for gates in a row: how many inputs each has.
fn gate_steps(name: &str, each: usize, count: usize) -> Vec<Term> {
    let one = |at: usize| {
        let inputs: Vec<Term> = (at * each..(at + 1) * each).map(Term::Value).collect();
        let base = name.trim_end_matches('a').trim_end_matches('3');
        match base {
            "buf" => Term::Value(at),
            "inv" => Term::Value(at).not(),
            "and" | "" => Term::And(inputs),
            "nand" => Term::And(inputs).not(),
            "or" => Term::Or(inputs),
            "nor" => Term::Or(inputs).not(),
            "xor" => Term::Xor(inputs),
            _ => Term::Xor(inputs).not(),
        }
    };
    (0..count).map(one).collect()
}

impl Part {
    /// The terminals that are digital.
    pub fn digital(&self) -> std::ops::Range<usize> {
        match self {
            Part::Sense(_) | Part::Drive(_) => 3..4,
            Part::Gate(gate) => 0..gate.inputs + gate.outputs,
        }
    }
}

fn gate(does: Does, inputs: usize, outputs: usize) -> Gate {
    Gate {
        does,
        inputs,
        outputs,
        inverted: vec![false; inputs + outputs],
        delays: [Delays::default(); 2],
        swallows: true,
        ohms: [1.0; 2],
        load: [0.0; 2],
        has_supply: false,
        interface: 1,
    }
}

impl<'a> Flattener<'a> {
    fn option(&self, name: &str, usual: f64) -> f64 {
        let options = &self.netlist.options;
        let found = options.iter().rev().find(|option| option.name.as_deref() == Some(name));
        found.and_then(|option| self.number(0, &option.value).ok()).unwrap_or(usual)
    }

    fn named_number(&self, frame: usize, words: &Words, name: &str) -> Result<f64, String> {
        words.named(name).map_or(Ok(0.0), |value| self.number(frame, value))
    }

    fn pick(&self, frame: usize, words: &Words) -> Result<Pick, String> {
        let mut which = self.named_number(frame, words, "mntymxdly")?;
        if which == 0.0 {
            which = self.option("digmntymx", 2.0);
        }
        Ok(match which as i64 {
            1 => Pick::Least,
            3 => Pick::Most,
            _ => Pick::Usual,
        })
    }

    /// A model of a digital part, or a usual one if nobody has it.
    fn digital_model(&mut self, frame: usize, name: &str, usual: &str) -> Result<usize, String> {
        if self.scopes.model(frame, name).is_none() {
            let family = name.trim_start_matches("io_");
            let is_ttl = ["std", "ls", "als", "s", "as", "f", "h", "l"]
                .iter()
                .any(|f| family.split('_').next().unwrap_or("").trim_end_matches("00") == *f);
            let kind = if family.starts_with("hct") || family.starts_with("act") {
                "io_hct".to_owned()
            } else {
                let end = ["_oc", "_st"].into_iter().find(|end| family.ends_with(end));
                format!("{}{}", if is_ttl { "io_std" } else { "io_cmos" }, end.unwrap_or(""))
            };
            let usual = if usual.is_empty() { kind.as_str() } else { usual };
            if !self.missing.contains(name) {
                self.missing.insert(name.to_owned());
                let message = if usual.starts_with("io_") {
                    format!("there is no model `{name}`: usual levels are taken")
                } else {
                    format!("there is no model `{name}`: the parts that need it have no delay")
                };
                self.warn(frame, message);
            }
            return self.model(frame, usual);
        }
        self.model(frame, name)
    }

    /// A digital part of PSpice.
    pub(crate) fn digital(
        &mut self,
        frame: usize,
        card: &'a Card,
        words: &Words,
    ) -> Result<Element, String> {
        let name = words.text(0).to_owned();
        let count = sizes(&name).ok_or_else(|| unknown(&name))?;
        let mut size = [1; 3];
        for (at, size) in size.iter_mut().enumerate().take(count) {
            let word = words.words.get(1 + at).ok_or("its size is missing")?;
            *size = self.number(frame, word)? as usize;
        }
        // The format of a stimulus says nothing about its nodes.
        let pick = self.pick(frame, words)?;
        let from = 1 + count + 2;
        let [first, second, third] = size;
        let mut timings = 1;
        let is_tristate = name.trim_end_matches('a').ends_with('3');
        let does_logic = |steps: Vec<Term>, inputs: usize, outputs: usize| {
            let enable = is_tristate.then_some(inputs);
            let shift = inputs + usize::from(is_tristate);
            let gives = (0..outputs).map(|at| shift + at).collect();
            gate(Does::Logic { steps, gives, enable }, shift, outputs)
        };
        let flop = |takes, clock, data: usize| {
            let does = Does::Flop { takes, clock, bits: first, starts: Level::Unknown };
            let mut gate = gate(does, 3 + data * first, 2 * first);
            // Set and clear work when they are low.
            gate.inverted[..2].fill(true);
            gate
        };
        let mut part = match name.as_str() {
            "buf" | "inv" | "buf3" | "inv3" => does_logic(gate_steps(&name, 1, 1), 1, 1),
            "xor" | "nxor" | "xor3" | "nxor3" => does_logic(gate_steps(&name, 2, 1), 2, 1),
            "and" | "nand" | "or" | "nor" | "and3" | "nand3" | "or3" | "nor3" => {
                does_logic(gate_steps(&name, first, 1), first, 1)
            }
            "bufa" | "inva" | "buf3a" | "inv3a" => {
                does_logic(gate_steps(&name, 1, first), first, first)
            }
            "xora" | "nxora" | "xor3a" | "nxor3a" => {
                does_logic(gate_steps(&name, 2, first), 2 * first, first)
            }
            "anda" | "nanda" | "ora" | "nora" | "and3a" | "nand3a" | "or3a" | "nor3a" => {
                does_logic(gate_steps(&name, first, second), first * second, second)
            }
            "ao" | "aoi" | "oa" | "oai" => {
                let is_and = name.starts_with('a');
                let inner = gate_steps(if is_and { "and" } else { "or" }, first, second);
                let term = if is_and { Term::Or(inner) } else { Term::And(inner) };
                let term = if name.ends_with('i') { term.not() } else { term };
                does_logic(vec![term], first * second, 1)
            }
            "dff" => flop(Takes::D, Clock::Rising, 1),
            "dffde" => flop(Takes::D, Clock::Both, 1),
            "jkff" => flop(Takes::Jk, Clock::Falling, 2),
            "jkffde" => flop(Takes::Jk, Clock::Both, 2),
            "srff" => flop(Takes::Sr, Clock::High, 2),
            "dltch" => flop(Takes::D, Clock::High, 1),
            "pullup" | "pulldn" => {
                timings = 0;
                gate(Does::Pull(Level::from_bool(name == "pullup")), 0, first)
            }
            "dlyline" => {
                let mut line = does_logic(vec![Term::Value(0)], 1, 1);
                line.swallows = false;
                line
            }
            "logicexp" => {
                let nodes = words.nodes(from + first + second)?;
                let names: Vec<String> = nodes[from..].iter().map(|n| n.to_string()).collect();
                let (_, text) =
                    card.text.split_once("logic:").ok_or("the part `LOGIC:` is missing")?;
                let mut reader = Reader::new(text, names[..first].to_vec(), pick);
                let mut steps = Vec::new();
                while !reader.is_done() {
                    steps.push(reader.assignment()?);
                }
                let gives = names[first..].iter().map(|name| {
                    let found = reader.names.iter().rposition(|other| other == name);
                    found.ok_or_else(|| format!("`{name}` is never calculated"))
                });
                let gives = gives.collect::<Result<_, _>>()?;
                gate(Does::Logic { steps, gives, enable: None }, first, second)
            }
            "rule" => {
                let (_, text) = card.text.split_once("rule:").ok_or("the part `RULE:` is missing")?;
                let (rule, inputs, outputs) =
                    crate::rule::Rule::read(text.split_whitespace()).ok_or("its rule can't be read")?;
                if [inputs.len(), outputs.len()] != [first, second] {
                    return Err(format!("its rule has {} inputs and {} outputs", inputs.len(), outputs.len()));
                }
                gate(Does::Rule(Box::new(rule)), first, second)
            }
            "pindly" => {
                timings = 0;
                self.pin_delays(card, words, from, size, pick)?
            }
            "constraint" => {
                timings = 0;
                self.warn(frame, "its rules for the timing are not checked".to_owned());
                let steps = Vec::new();
                gate(Does::Logic { steps, gives: Vec::new(), enable: None }, first, 0)
            }
            "stim" => {
                timings = 0;
                let nodes = from + first;
                let digits = words.text(2);
                let tick = self.named_number(frame, words, "timestep")?;
                let text = self.stimulus(frame, card, words.text(nodes))?;
                gate(Does::Plays(plays(&text, first, digits, tick)?), 0, first)
            }
            _ => return Err(unknown(&name)),
        };
        let count = part.inputs + part.outputs;
        let names = words.nodes(from + count)?;
        let mut nodes: Vec<&str> = names[from..].to_vec();
        if name == "constraint" {
            nodes.truncate(third.max(first));
        }
        nodes.extend([names[from - 2], names[from - 1]]);
        part.has_supply = true;
        let last = from + count;
        // `starts` is ours: the usual counters begin at zero.
        let mut begins = None;
        if timings == 1 {
            let model = self.digital_model(frame, words.text(last), "d0_gate")?;
            self.timing(&mut part, model, pick);
            begins = self.models[model].settings.get("starts");
        }
        let model = self.digital_model(frame, words.text(last + timings), "")?;
        if self.models[model].kind != "uio" {
            return Err(format!("`{}` is no model of an interface", words.text(last + timings)));
        }
        let io = &self.models[model].settings;
        part.ohms = [io.or("drvl", 0.0), io.or("drvh", 0.0)];
        part.load = [io.or("inld", 0.0), io.or("outld", 0.0)];
        let mut interface = self.named_number(frame, words, "io_level")?;
        if interface == 0.0 {
            interface = self.option("digiolvl", 1.0);
        }
        part.interface = interface.clamp(1.0, 4.0) as usize;
        if let Does::Flop { starts, .. } = &mut part.does {
            *starts = match begins.unwrap_or_else(|| self.option("diginitstate", 2.0)) as i64 {
                0 => Level::Low,
                1 => Level::High,
                _ => Level::Unknown,
            };
        }
        let mut element = self.logic(frame, card, Part::Gate(Box::new(part)), &nodes)?;
        element.model = Some(model);
        Ok(element)
    }

    /// What a stimulus plays, with its expressions worked out. It begins behind the interface.
    fn stimulus(&self, frame: usize, card: &Card, model: &str) -> Result<String, String> {
        let is_edge = |c: Option<char>| c.is_none_or(char::is_whitespace);
        let start = card.text.match_indices(model).find(|(at, _)| {
            let (before, after) = (&card.text[..*at], &card.text[at + model.len()..]);
            is_edge(before.chars().next_back()) && is_edge(after.chars().next())
        });
        let mut rest = start.map_or("", |(at, _)| &card.text[at + model.len()..]);
        let mut text = String::new();
        while let Some(from) = rest.find('{') {
            let to = rest[from..].find('}').ok_or("`}` is missing")? + from;
            let value = self.scopes.number(frame, &Expr::parse(&rest[from..=to])?)?;
            // Something such as `io_level={…}` goes away below.
            text += &rest[..from];
            text += &format!("{value:e}s");
            rest = &rest[to + 1..];
        }
        text += rest;
        let is_play = |word: &&str| {
            !["io_level=", "timestep=", "mntymxdly="].iter().any(|name| word.starts_with(name))
        };
        Ok(text.split_whitespace().filter(is_play).collect::<Vec<_>>().join(" "))
    }

    /// `PINDLY(paths, enables, references) power ground paths enables references outputs model …`
    fn pin_delays(
        &mut self,
        card: &Card,
        words: &Words,
        from: usize,
        [paths, enables, others]: [usize; 3],
        pick: Pick,
    ) -> Result<Gate, String> {
        let inputs = paths + enables + others;
        let nodes = words.nodes(from + inputs + paths)?;
        let names: Vec<String> =
            nodes[from..from + inputs].iter().map(|name| name.to_string()).collect();
        let outputs = &nodes[from + inputs..];
        let start = ["boolean:", "pindly:", "tristate:"].iter().filter_map(|s| card.text.find(s));
        let text = start.min().map_or("", |start| &card.text[start..]);
        let mut reader = Reader::new(text, names, pick);
        let mut found =
            PinDelays { steps: Vec::new(), pins: vec![PinDelay::default(); paths] };
        let mut section = "";
        let mut enable: Option<Term> = None;
        while !reader.is_done() {
            let ahead = reader.ahead();
            if ahead.ends_with(':') {
                section = reader.word();
                enable = None;
                continue;
            }
            match section {
                "boolean:" => found.steps.push(reader.assignment()?),
                "pindly:" => {}
                "tristate:" if ahead == "enable" => {
                    reader.word();
                    let is_low = reader.word() == "lo";
                    reader.skip();
                    let name = reader.word();
                    let at = reader.names.iter().rposition(|other| other == name);
                    let at = at.ok_or_else(|| format!("there is no `{name}` to enable it"))?;
                    let term = Term::Value(at);
                    enable = Some(if is_low { term.not() } else { term });
                    continue;
                }
                "tristate:" => {}
                // Rules for the timing.
                _ => {
                    reader.skip();
                    continue;
                }
            }
            if section != "boolean:" {
                let (names, delay) = reader.delays()?;
                for name in names {
                    let at = outputs.iter().position(|other| *other == name);
                    let at = at.ok_or_else(|| format!("`{name}` is no output"))?;
                    found.pins[at] = PinDelay { delay: delay.clone(), enable: enable.clone() };
                }
            }
        }
        Ok(gate(Does::PinDelays(Box::new(found)), inputs, paths))
    }

    /// Takes the delays from a model of PSpice.
    fn timing(&self, part: &mut Gate, model: usize, pick: Pick) {
        let model = &self.models[model].settings;
        let time = |stem: &str| {
            let given = ["mn", "ty", "mx"].map(|end| model.get(&format!("{stem}{end}")));
            given.iter().any(Option::is_some).then(|| pick.of(given))
        };
        let of = |stems: &[&str]| stems.iter().find_map(|stem| time(stem)).unwrap_or(0.0);
        if let Some(delay) = time("dly") {
            part.delays[0] = Delays::new(delay, delay);
            return;
        }
        part.delays = [
            Delays {
                low_open: of(&["tplz"]),
                high_open: of(&["tphz"]),
                open_low: of(&["tpzl"]),
                open_high: of(&["tpzh"]),
                // Behind a clock, behind the gate of a latch, or behind any input.
                ..Delays::new(
                    of(&["tplh", "tpclkqlh", "tpgqlh", "tpdqlh"]),
                    of(&["tphl", "tpclkqhl", "tpgqhl", "tpdqhl"]),
                )
            },
            Delays::new(of(&["tppcqlh"]), of(&["tppcqhl"])),
        ];
    }

    /// `N1 node low high model DGTLNET=net` makes a voltage, `O1 node low model DGTLNET=net` reads one.
    pub(crate) fn interface(
        &mut self,
        frame: usize,
        card: &Card,
        words: &Words,
        is_drive: bool,
    ) -> Result<Element, String> {
        let count = if is_drive { 3 } else { 2 };
        let mut nodes = words.nodes(count)?;
        let model = self.model(frame, words.text(count))?;
        let net = words.named("dgtlnet").ok_or("`DGTLNET=` is missing")?;
        if !is_drive {
            nodes.push(words.named("supply").map_or(nodes[1], |node| &node.text));
        }
        nodes.push(&net.text);
        let settings = self.models[model].settings.clone();
        let states = (0..20).filter_map(|at| {
            let name = match settings.0.get(&format!("s{at}name"))? {
                Setting::Text(name) => name.to_ascii_lowercase(),
                Setting::Number(number) => format!("{number}"),
                _ => return None,
            };
            Some((at, name))
        });
        let value = |at: usize, name: &str| settings.or(&format!("s{at}{name}"), 0.0);
        let part = if is_drive {
            let states = states.filter_map(|(at, name)| {
                let ohms = ["rlo", "rhi"].map(|name| value(at, name).max(1e-3));
                Some((Level::named(&name)?, value(at, "tsw"), ohms))
            });
            Part::Drive(Drive::Divider(states.collect()))
        } else {
            let bands = states.map(|(at, name)| Band {
                level: Level::named(&name),
                from: value(at, "vlo"),
                to: value(at, "vhi"),
            });
            Part::Sense(Sense { bands: bands.collect(), is_part: settings.flag("part") })
        };
        let farads = if is_drive { ["clo", "chi"] } else { ["cload", ""] };
        for (at, name) in farads.iter().enumerate() {
            let farads = settings.or(name, 0.0);
            if farads > 0.0 {
                self.further(frame, card, name, farad(farads), &[nodes[0], nodes[1 + at]])?;
            }
        }
        if let Some(ohms) = settings.get("rload").filter(|_| !is_drive) {
            self.further(frame, card, "rload", ohm(ohms), &[nodes[0], nodes[1]])?;
        }
        self.logic(frame, card, part, &nodes)
    }

    fn logic(
        &mut self,
        frame: usize,
        card: &Card,
        part: Part,
        nodes: &[&str],
    ) -> Result<Element, String> {
        let words = Words { words: Vec::new(), named: Vec::new() };
        let digital = part.digital();
        let mut element = self.finish(frame, card, &words, Kind::Logic(part), nodes, None)?;
        for terminal in digital {
            if let Some(net) = self.bridges.moved.get(&(element.name.clone(), terminal)) {
                element.nodes[terminal] = self.names.node(0, net);
            }
        }
        Ok(element)
    }

    /// A part that belongs to a line which makes several.
    fn further(
        &mut self,
        frame: usize,
        card: &Card,
        name: &str,
        (kind, settings): (Kind, Settings),
        nodes: &[&str],
    ) -> Result<(), String> {
        let digital = if let Kind::Logic(part) = &kind { part.digital() } else { 0..0 };
        let mut places: Vec<usize> = Vec::new();
        for (terminal, node) in nodes.iter().enumerate() {
            if let Some(port) = self.names.port(frame, node) {
                let at = self.cards.len() + self.extra.len();
                self.names.ports[port].terminals.push((at, terminal));
            }
            places.push(self.names.node(frame, node));
        }
        let name = format!("{}{}#{name}", self.scopes.frames[frame].prefix, card.name);
        for terminal in digital {
            if let Some(net) = self.bridges.moved.get(&(name.clone(), terminal)) {
                places[terminal] = self.names.node(0, net);
            }
        }
        let place = card.place.clone();
        self.extra.push(Element { name, kind, nodes: places, model: None, settings, place });
        Ok(())
    }

    /// A part of LTspice: five inputs, the output the other way round, the output, the ground, then
    /// what it is.
    pub(crate) fn part_of_ltspice(
        &mut self,
        frame: usize,
        card: &Card,
        words: &Words,
    ) -> Result<Element, String> {
        let nodes = words.nodes(8)?;
        let what = words.text(8);
        let mut settings = self.settings(frame, &words.named)?;
        settings.0.remove("m");
        let common = nodes[7];
        let is_used = |at: usize| nodes[at] != common;
        let get = |name: &str, usual: f64| settings.or(name, usual);
        let (high, low) = (get("vhigh", 1.0), get("vlow", 0.0));
        let middle = settings.any(&["vt", "ref"]);
        let is_schmitt = matches!(what, "schmitt" | "schmtbuf" | "schmtinv" | "diffschmitt");
        let bands = if is_schmitt {
            let (at, reach) = (middle.unwrap_or(0.5), get("vh", 0.1).abs());
            [(Level::Low, -FAR, at + reach), (Level::High, at - reach, FAR)]
        } else {
            let at = middle.unwrap_or(0.5 * (high + low));
            [(Level::Low, -FAR, at), (Level::High, at, FAR)]
        };
        let bands = bands.map(|(level, from, to)| Band { level: Some(level), from, to }).to_vec();
        let sense = Part::Sense(Sense { bands, is_part: false });
        let inner = |at: usize| format!("{}#{at}", card.name);
        // Which inputs it takes.
        let mut inputs: Vec<String> = Vec::new();
        let mut used = Vec::new();
        let constant = |level: bool| if level { "$d_hi" } else { "$d_lo" }.to_owned();
        let gate_inputs = (0..5).filter(|&at| is_used(at)).collect::<Vec<_>>();
        let starts = Level::from_bool(get("ic", 0.0) > 0.5 * (high + low));
        let does = match what {
            "buf" | "inv" | "schmitt" | "schmtbuf" | "schmtinv" | "diffschmitt" => {
                used.push(0);
                inputs.push(inner(0));
                let steps = vec![Term::Value(0)];
                Does::Logic { steps, gives: vec![1, 1], enable: None }
            }
            "and" | "or" | "xor" => {
                used.extend(&gate_inputs);
                inputs.extend(gate_inputs.iter().map(|&at| inner(at)));
                let steps = gate_steps(what, inputs.len(), 1);
                let gives = vec![inputs.len(); 2];
                Does::Logic { steps, gives, enable: None }
            }
            "dflop" | "srflop" => {
                let is_d = what == "dflop";
                let order = if is_d { [3, 4, 2, 0, 0] } else { [9, 9, 9, 0, 1] };
                let count = if is_d { 4 } else { 5 };
                for at in &order[..count] {
                    if *at < 5 && is_used(*at) {
                        used.push(*at);
                        inputs.push(inner(*at));
                    } else {
                        inputs.push(constant(false));
                    }
                }
                let (takes, clock) =
                    if is_d { (Takes::D, Clock::Rising) } else { (Takes::Sr, Clock::Always) };
                Does::Flop { takes, clock, bits: 1, starts }
            }
            "" => return Err("it is not said what kind of part it is".to_owned()),
            _ => return Err(format!("the part `{what}` of LTspice is not supported yet")),
        };
        for at in used {
            // A trigger looks at the difference of two inputs.
            let below = if is_schmitt && is_used(1) { nodes[1] } else { common };
            let to = inner(at);
            let nodes = [nodes[at], below, below, &to];
            let part = (Kind::Logic(sense.clone()), Settings::default());
            self.further(frame, card, &format!("in{}", at + 1), part, &nodes)?;
        }
        let rise = get("trise", 0.0);
        let ohms = get("rout", 1.0).max(1e-3);
        let drive = Part::Drive(Drive::Source {
            volts: [low, high, 0.5 * (low + high)],
            times: [rise, get("tfall", rise)],
            ohms: [get("rlow", ohms), get("rhigh", ohms)],
        });
        let farads = settings.get("cout").or(settings.get("tau").map(|tau| tau / ohms));
        for (at, name) in [(5, "outn"), (6, "out")] {
            if !is_used(at) {
                continue;
            }
            let from = inner(at);
            let part = (Kind::Logic(drive.clone()), Settings::default());
            self.further(frame, card, name, part, &[nodes[at], common, common, &from])?;
            if let Some(farads) = farads.filter(|farads| *farads > 0.0) {
                self.further(frame, card, &format!("c{name}"), farad(farads), &[nodes[at], common])?;
            }
        }
        let is_flop = matches!(does, Does::Flop { .. });
        let mut gate = gate(does, inputs.len(), 2);
        let delay = get("td", 0.0);
        gate.delays = [Delays::new(delay, delay); 2];
        let (plain, inverted) = (inner(6), inner(5));
        let outputs = if is_flop { [plain, inverted] } else { [inverted, plain] };
        if !is_flop {
            gate.inverted[inputs.len()] = true;
        }
        if what == "inv" || what == "schmtinv" {
            // They have only one output, wherever it is drawn.
            gate.inverted[inputs.len()..].fill(true);
        }
        let pins: Vec<&str> = inputs.iter().chain(&outputs).map(String::as_str).collect();
        self.logic(frame, card, Part::Gate(Box::new(gate)), &pins)
    }

    /// A part of XSPICE: its connections, some in brackets, then its model.
    pub(crate) fn part_of_xspice(&mut self, frame: usize, card: &Card) -> Result<Element, String> {
        let mut ports = pins(&card.text)?;
        let name = ports.pop().and_then(|port| port.into_iter().next()).map(|pin| pin.name);
        let name = name.ok_or("the model is missing")?;
        let model = self.model(frame, &name)?;
        let (kind, settings) = (self.models[model].kind.clone(), self.models[model].settings.clone());
        let get = |name: &str, usual: f64| settings.or(name, usual);
        let need = |count: usize| {
            if ports.len() < count {
                return Err(format!("{count} connections are needed, but only {} given", ports.len()));
            }
            Ok(())
        };
        let (rise, fall) = (get("rise_delay", 1e-9), get("fall_delay", 1e-9));
        let mut delays = [Delays::new(rise, fall); 2];
        let starts = match get("ic", 0.0) as i64 {
            0 => Level::Low,
            1 => Level::High,
            _ => Level::Unknown,
        };
        let all = |from: usize, to: usize| -> Vec<Pin> {
            ports.get(from..to.min(ports.len())).unwrap_or_default().concat()
        };
        if kind == "potentiometer" {
            need(3)?;
            let all: f64 = get("r", 1e5);
            let place = get("position", 0.5).clamp(0.0, 1.0);
            let first = match settings.flag("log") {
                true => 10f64.powf(-place * get("log_multiplier", 1.0)),
                false => place,
            };
            let names: Vec<&str> = ports.iter().flatten().map(|p| p.name.as_str()).collect();
            // At an end of its way there is still a contact.
            let least = 1e-6;
            self.further(frame, card, "r1", ohm((all * (1.0 - first)).max(least)), &names[1..3])?;
            let (part, own) = ohm((all * first).max(least));
            let words = Words { words: Vec::new(), named: Vec::new() };
            let mut element = self.finish(frame, card, &words, part, &names[..2], None)?;
            element.settings = own;
            return Ok(element);
        }
        if matches!(kind.as_str(), "adc_bridge" | "dac_bridge") {
            need(2)?;
            return self.bridge(frame, card, &kind, &settings, &ports);
        }
        let logic = |steps: Vec<Term>, inputs: usize, enable: Option<usize>| {
            let gives = (0..steps.len()).map(|at| inputs + at).collect::<Vec<_>>();
            let gives = if let Some(at) = enable.filter(|at| *at > inputs) {
                gives.into_iter().filter(|give| *give != at).collect()
            } else {
                gives
            };
            Does::Logic { steps, gives, enable }
        };
        let (does, inputs, outputs) = match kind.as_str() {
            "d_buffer" | "d_inverter" | "d_and" | "d_nand" | "d_or" | "d_nor" | "d_xor" | "d_xnor" => {
                need(2)?;
                let inputs = all(0, 1);
                let base = match &kind[2..] {
                    "buffer" => "buf",
                    "inverter" => "inv",
                    "xnor" => "nxor",
                    other => other,
                };
                let count = inputs.len();
                (logic(gate_steps(base, count, 1), count, None), inputs, all(1, 2))
            }
            "d_tristate" => {
                need(3)?;
                let delay = get("delay", 1e-9);
                delays = [Delays::new(delay, delay); 2];
                (logic(vec![Term::Value(0)], 2, Some(1)), all(0, 2), all(2, 3))
            }
            "d_open_c" | "d_open_e" => {
                need(2)?;
                let is_low = kind == "d_open_c";
                delays[0] = Delays::new(get("open_delay", 1e-9), fall);
                let is_on = if is_low { Term::Value(0).not() } else { Term::Value(0) };
                let steps = vec![Term::Is(Level::from_bool(!is_low)), is_on];
                (logic(steps, 1, Some(2)), all(0, 1), all(1, 2))
            }
            "d_pullup" | "d_pulldown" => {
                need(1)?;
                (Does::Pull(Level::from_bool(kind == "d_pullup")), Vec::new(), all(0, 1))
            }
            "d_dff" | "d_tff" | "d_jkff" | "d_srff" | "d_dlatch" | "d_srlatch" => {
                let takes = match kind.as_str() {
                    "d_dff" | "d_dlatch" => Takes::D,
                    "d_tff" => Takes::T,
                    "d_jkff" => Takes::Jk,
                    _ => Takes::Sr,
                };
                let count = if matches!(takes, Takes::D | Takes::T) { 1 } else { 2 };
                need(count + 3)?;
                let is_latch = kind.ends_with("latch");
                let clock = if is_latch { Clock::High } else { Clock::Rising };
                let first = if is_latch { "enable_delay" } else { "clk_delay" };
                let first = get(first, 1e-9);
                delays[0] = Delays::new(first + rise, first + fall);
                let (set, reset) = (get("set_delay", 1e-9), get("reset_delay", 1e-9));
                delays[1] = Delays::new(set + rise, reset + fall);
                let mut inputs = all(count + 1, count + 3);
                inputs.extend(all(count, count + 1));
                inputs.extend(all(0, count));
                let mut outputs = all(count + 3, count + 5);
                outputs.resize(2, Pin { name: "$d_nc".to_owned(), is_inverted: false });
                (Does::Flop { takes, clock, bits: 1, starts }, inputs, outputs)
            }
            "d_lut" => {
                need(2)?;
                let inputs = all(0, 1);
                let table = match settings.0.get("table_values") {
                    Some(Setting::Text(text)) => text.clone(),
                    _ => return Err("the table of the model is missing".to_owned()),
                };
                let mut cases = Vec::new();
                for (row, _) in table.chars().enumerate().filter(|(_, sign)| *sign == '1') {
                    let bit = |at: usize| {
                        let value = Term::Value(at);
                        if row >> at & 1 == 1 { value } else { value.not() }
                    };
                    cases.push(Term::And((0..inputs.len()).map(bit).collect()));
                }
                (logic(vec![Term::Or(cases)], inputs.len(), None), inputs, all(1, 2))
            }
            _ => return Err(format!("the part `{kind}` of XSPICE is not supported yet")),
        };
        let mut gate = gate(does, inputs.len(), outputs.len());
        gate.delays = delays;
        gate.swallows = settings.flag("inertial_delay");
        gate.load = [get("input_load", 0.0), 0.0];
        if matches!(gate.does, Does::Pull(_)) {
            gate.ohms = [1e4; 2];
        }
        // Drives of XSPICE have no resistance, so their load counts for nothing.
        gate.load = [0.0; 2];
        let pins: Vec<Pin> = inputs.into_iter().chain(outputs).collect();
        gate.inverted = pins.iter().map(|pin| pin.is_inverted).collect();
        let names: Vec<&str> = pins.iter().map(|pin| pin.name.as_str()).collect();
        self.logic(frame, card, Part::Gate(Box::new(gate)), &names)
    }

    /// What joins voltages and digital nodes in XSPICE, for several at once.
    fn bridge(
        &mut self,
        frame: usize,
        card: &Card,
        kind: &str,
        settings: &Settings,
        ports: &[Vec<Pin>],
    ) -> Result<Element, String> {
        let get = |name: &str, usual: f64| settings.or(name, usual);
        let (from, to) = (&ports[0], &ports[1]);
        if from.len() != to.len() || from.is_empty() {
            return Err("it needs as many inputs as outputs".to_owned());
        }
        let reads = kind == "adc_bridge";
        let mut elements = Vec::new();
        for (at, (from, to)) in from.iter().zip(to).enumerate() {
            let inner = format!("{}#{at}", card.name);
            if reads {
                let (low, high) = (get("in_low", 1.0), get("in_high", 2.0));
                let band = |level, from, to| Band { level: Some(level), from, to };
                let bands = vec![
                    band(Level::Low, -FAR, low),
                    band(Level::Unknown, low, high),
                    band(Level::High, high, FAR),
                ];
                let sense = Part::Sense(Sense { bands, is_part: false });
                let nodes = [&from.name, "0", "0", &inner];
                let part = (Kind::Logic(sense), Settings::default());
                self.further(frame, card, &format!("in{at}"), part, &nodes)?;
                let steps = vec![Term::Value(0)];
                let mut buffer =
                    gate(Does::Logic { steps, gives: vec![1], enable: None }, 1, 1);
                buffer.delays[0] = Delays::new(get("rise_delay", 1e-9), get("fall_delay", 1e-9));
                buffer.swallows = false;
                let pins = [inner.as_str(), &to.name];
                elements.push((Part::Gate(Box::new(buffer)), pins.map(str::to_owned).to_vec()));
            } else {
                let (low, high) = (get("out_low", 0.0), get("out_high", 1.0));
                let drive = Part::Drive(Drive::Source {
                    volts: [low, high, get("out_undef", 0.5 * (low + high))],
                    times: [get("t_rise", 1e-9), get("t_fall", 1e-9)],
                    ohms: [1e-3; 2],
                });
                let nodes = [&to.name, "0", "0", &from.name];
                elements.push((drive, nodes.map(str::to_owned).to_vec()));
            }
        }
        let mut elements = elements.into_iter().enumerate();
        let (_, (first, nodes)) = elements.next().ok_or("it has no inputs")?;
        for (at, (part, nodes)) in elements {
            let nodes: Vec<&str> = nodes.iter().map(String::as_str).collect();
            let part = (Kind::Logic(part), Settings::default());
            self.further(frame, card, &format!("bit{at}"), part, &nodes)?;
        }
        let nodes: Vec<&str> = nodes.iter().map(String::as_str).collect();
        self.logic(frame, card, first, &nodes)
    }

    /// Finds the pins of digital parts that are on a node with others, and what goes between.
    pub(crate) fn bridges(&self) -> Bridges {
        let mut bridges = Bridges::default();
        let mut touched = HashSet::new();
        let mut powered = HashSet::new();
        // The supplies of digital parts, the high one with the low one.
        let mut supplies: Vec<[usize; 2]> = Vec::new();
        let names = &self.names;
        for element in &self.elements {
            let (nodes, is_source) = match &element.kind {
                Kind::Logic(Part::Gate(gate)) => {
                    if let [power, ground] = element.nodes[gate.inputs + gate.outputs..]
                        && !supplies.contains(&[power, ground])
                    {
                        supplies.push([power, ground]);
                    }
                    continue;
                }
                Kind::Logic(_) => (&element.nodes[..3], false),
                kind => (&element.nodes[..], matches!(kind, Kind::VoltageSource(_))),
            };
            touched.extend(nodes);
            if is_source {
                powered.extend(nodes);
            }
        }
        touched.insert(&0);
        let mut card = |text: String| {
            let name = format!("x$d{}", bridges.cards.len());
            bridges.cards.push(Card::new(name, &text, Default::default()));
        };
        for [power, ground] in supplies {
            // `$g_dpwr_3v` wants 3 V, `$g_dpwr` the 5 V that all had once.
            let Some(volts) = names.nodes[power].strip_prefix(POWER) else { continue };
            if !powered.insert(power) {
                continue;
            }
            let volts = number::word(volts.trim_start_matches('_')).unwrap_or(5.0);
            let (power, spare) = (&names.nodes[power], format!("$d_ground{ground}"));
            let ground = if powered.insert(ground) { &names.nodes[ground] } else { &spare };
            card(format!("0 {power} {ground} digifpwr params: voltage={volts}"));
        }
        for element in &self.elements {
            let Kind::Logic(Part::Gate(gate)) = &element.kind else { continue };
            for terminal in 0..gate.inputs + gate.outputs {
                let node = element.nodes[terminal];
                let name = &names.nodes[node];
                if !touched.contains(&node) || name.starts_with("$d_") {
                    continue;
                }
                let is_input = terminal < gate.inputs;
                let io = element.model.map(|model| &self.models[model].settings);
                let key = format!("{}{}", if is_input { "atod" } else { "dtoa" }, gate.interface);
                let usual = if is_input { "atod_cmos" } else { "dtoa_cmos" };
                let sub = io.and_then(|io| io.text(&key)).map(str::to_ascii_lowercase);
                let sub = sub.unwrap_or_else(|| usual.to_owned());
                let supply = &element.nodes[gate.inputs + gate.outputs..];
                let (power, ground) = match supply {
                    [power, ground] => (names.nodes[*power].as_str(), names.nodes[*ground].as_str()),
                    _ => (POWER, GROUND),
                };
                let net = format!("{name}$d{}", bridges.moved.len());
                let farads = gate.load[usize::from(!is_input)];
                card(if is_input {
                    format!("{name} {net} {power} {ground} {sub} params: capacitance={farads:e}")
                } else {
                    let [low, high] = gate.ohms;
                    format!(
                        "{net} {name} {power} {ground} {sub} \
                         params: drvh={high:e} drvl={low:e} capacitance={farads:e}"
                    )
                });
                bridges.moved.insert((element.name.clone(), terminal), net);
            }
        }
        bridges
    }
}

fn farad(farads: f64) -> (Kind, Settings) {
    let mut settings = Settings::default();
    settings.set("c", farads);
    (Kind::Capacitor, settings)
}

fn ohm(ohms: f64) -> (Kind, Settings) {
    let mut settings = Settings::default();
    settings.set("r", ohms);
    (Kind::Resistor, settings)
}

#[derive(Clone, Debug)]
struct Pin {
    name: String,
    is_inverted: bool,
}

/// Reads `[a ~b] %d c null model`. What stands in brackets is one connection.
fn pins(text: &str) -> Result<Vec<Vec<Pin>>, String> {
    let mut ports = Vec::new();
    let mut group: Option<Vec<Pin>> = None;
    let mut is_inverted = false;
    let spaced = text.replace('[', " [ ").replace(']', " ] ").replace('~', " ~ ");
    for word in spaced.split([' ', '\t', ',']).filter(|word| !word.is_empty()) {
        match word {
            "[" => group = Some(Vec::new()),
            "]" => ports.push(group.take().ok_or("`]` has no `[`")?),
            "~" => is_inverted = true,
            _ if word.starts_with('%') => {
                if word.contains('(') || word.ends_with("vd") || word.ends_with("id") {
                    return Err(format!("the connection `{word}` is not supported yet"));
                }
            }
            _ => {
                let name = if word == "null" { "$d_lo" } else { word }.to_owned();
                let pin = Pin { name, is_inverted: std::mem::take(&mut is_inverted) };
                match &mut group {
                    Some(group) => group.push(pin),
                    None => ports.push(vec![pin]),
                }
            }
        }
    }
    Ok(ports)
}

/// Whether a line that begins with U is a digital part. It could also be a line of resistors and
/// capacitors.
pub(crate) fn is_digital(words: &Words) -> bool {
    let name = words.text(0);
    sizes(name).is_some()
        || !unknown(name).contains("is not known")
        || words.named("io_level").is_some()
        || number::word(name).is_none() && words.named("mntymxdly").is_some()
}
