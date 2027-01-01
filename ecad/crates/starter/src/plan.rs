//! What a program has to know about a board: what each pin of the processor does, what hangs on its buses and where.

use crate::address::{self, Known};
use crate::brain::{Brain, Pin, Taken, is_supply};
use crate::known::{self, Part};
use crate::circuit::{Circuit, Hangs, is_plug, letters};
use ecad_helper::join::{Bus as Kind, Line, Role, roles};
use ecad_helper::view::Chip;
use ecad_roles::NetKind;
use ecad_schematic::{Design, Nets, PinKind};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pull {
    /// The board holds it, or nothing has to.
    None,
    Up,
    Down,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    /// A lamp. Some shine while the pin is low.
    Light { is_low: bool },
    /// A button or a switch, with the level that it gives while it is pressed.
    Button { is_low: bool, pull: Pull },
    /// Switches something, and leaves it off while it is so.
    Output { is_high: bool },
    Input { pull: Pull },
    /// Measures a voltage, which was this many times as large before the resistors on its way.
    Voltage { unit: u8, channel: u8, times: f64 },
    /// Colour lamps with chips of their own in a row, as WS2812.
    Pixels { count: usize, is_red_first: bool },
    /// A line of a bus, or of a chip on one.
    Line,
    /// Goes out to a plug, and nothing says what for.
    Free,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Use {
    /// As a program calls it: `LED_RED`.
    pub name: String,
    pub pin: Pin,
    /// The number of its pad.
    pub number: String,
    pub job: Job,
    /// What hangs there, as the end of a sentence.
    pub to: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Bus {
    pub kind: Kind,
    /// The one of the chip: `I2C1`. Empty if the chip can lead any of them there.
    pub which: String,
    /// The places of its lines in [`Plan::uses`].
    pub lines: BTreeMap<Line, usize>,
}

/// A chip that the program talks to.
#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub reference: String,
    /// What it is, in capitals.
    pub names: String,
    /// As it is called on the board.
    pub value: String,
    /// The place of its bus in [`Plan::buses`].
    pub bus: usize,
    /// On I²C.
    pub address: Option<u8>,
    /// The lines that only it has, as places in [`Plan::uses`].
    pub select: Option<usize>,
    pub which: Option<usize>,
    pub reset: Option<usize>,
    pub light: Option<usize>,
    /// Columns and rows of a display that is known here.
    pub screen: Option<[usize; 2]>,
    pub part: Option<&'static Part>,
}

/// A pin that can't do what its net asks for, or something else that is wrong.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Trouble {
    /// The net or the part.
    pub at: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub brain: Brain,
    /// Cycles per second of its crystal, if it has one.
    pub quartz: Option<f64>,
    /// It has a watch crystal of 32,768 Hz as well.
    pub has_watch: bool,
    pub uses: Vec<Use>,
    pub buses: Vec<Bus>,
    pub devices: Vec<Device>,
    /// The voltage that its pins give, from the name of its supply.
    pub volts: f64,
    /// Its USB leads to a socket.
    pub has_usb: bool,
    pub troubles: Vec<Trouble>,
}

/// The processors of a design for which a program can be written, the largest first.
pub fn brains(design: &Design, nets: &Nets) -> Vec<String> {
    let c = Circuit::new(design, nets);
    let mut all: Vec<&Chip> = c.view.chips.iter().filter(|x| Brain::of(design, x).is_some()).collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.pins.len()));
    all.into_iter().map(|x| x.reference.clone()).collect()
}

/// `LED_RED` of `LED red`, which every language takes as a name.
pub fn plain(net: &str) -> String {
    let words = net.replace("~{", "N_").replace('}', "").replace('+', "_P").to_uppercase();
    let mut out: String = words.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if out.ends_with('_') && net.ends_with('-') {
        out.push('N');
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_owned();
    if out.starts_with(|c: char| c.is_ascii_digit()) { format!("NET_{out}") } else { out }
}

/// Whether one of the words of a name is in a list. `VBAT_SENSE2` has `VBAT` and `SENSE`.
fn has_word(name: &str, words: &[&str]) -> bool {
    let name = name.to_uppercase();
    name.split(|c: char| !c.is_ascii_alphabetic()).any(|w| words.contains(&w))
}

const ANALOG: &[&str] = &[
    "ADC", "AIN", "AN", "ANALOG", "SENSE", "ISENSE", "VSENSE", "VBAT", "BATT", "NTC", "POT", "VOUT", "AOUT", "AO", "IMON", "VMON",
    "IPROPI",
];

struct Reader<'a> {
    c: Circuit<'a>,
    own: Chip,
    plan: Plan,
    /// The first pin of the processor at each net, and where it is in the plan.
    pins: BTreeMap<usize, (Pin, String)>,
    placed: BTreeMap<usize, usize>,
    names: HashSet<String>,
}

/// Reads what the pins of a processor do.
pub fn plan(design: &Design, nets: &Nets, reference: &str) -> Result<Plan, String> {
    let c = Circuit::new(design, nets);
    let own = c.chip(reference).cloned().ok_or_else(|| format!("there is no part {reference} with named pins"))?;
    let brain = Brain::of(design, &own).ok_or_else(|| {
        let name = &own.name;
        format!("{reference} ({name}) is no processor for which programs can be written: STM32, RP2040, RP2350, ESP32, nRF52832, nRF52840 and ATmega328 are")
    })?;
    let plan = Plan {
        quartz: brain.made.map(|m| m.quartz()),
        has_watch: false,
        brain,
        uses: Vec::new(),
        buses: Vec::new(),
        devices: Vec::new(),
        volts: 3.3,
        has_usb: false,
        troubles: Vec::new(),
    };
    let mut r = Reader { c, own, plan, pins: BTreeMap::new(), placed: BTreeMap::new(), names: HashSet::new() };
    r.plan.volts = r.volts();
    r.find_pins();
    r.devices();
    r.serial();
    r.singles();
    r.on_board();
    let mut plan = r.plan;
    plan.sort();
    Ok(plan)
}

impl Plan {
    /// Lamps, buttons and the like first, then the lines of buses, each by its pin.
    fn sort(&mut self) {
        let mut order: Vec<usize> = (0..self.uses.len()).collect();
        order.sort_by_key(|&k| {
            let rank = match self.uses[k].job {
                Job::Light { .. } => 0,
                Job::Pixels { .. } => 1,
                Job::Button { .. } => 2,
                Job::Voltage { .. } => 3,
                Job::Input { .. } => 4,
                Job::Output { .. } => 5,
                Job::Line => 6,
                Job::Free => 7,
            };
            (rank, self.uses[k].pin)
        });
        let to: BTreeMap<usize, usize> = order.iter().enumerate().map(|(new, old)| (*old, new)).collect();
        self.uses = order.iter().map(|k| self.uses[*k].clone()).collect();
        self.buses.iter_mut().flat_map(|b| b.lines.values_mut()).for_each(|k| *k = to[k]);
        for d in &mut self.devices {
            [&mut d.select, &mut d.which, &mut d.reset, &mut d.light].into_iter().flatten().for_each(|k| *k = to[k]);
        }
    }

    pub fn bus(&self, device: &Device) -> &Bus {
        &self.buses[device.bus]
    }

    /// The pin of a line of a bus.
    pub fn line(&self, bus: &Bus, line: Line) -> Option<&Use> {
        bus.lines.get(&line).map(|k| &self.uses[*k])
    }

    /// Where the messages of the program go out if it has no USB.
    pub fn console(&self) -> Option<&Bus> {
        self.buses.iter().find(|b| b.kind == Kind::Uart && self.devices.iter().all(|d| self.bus(d) != *b))
    }
}

impl Reader<'_> {
    fn trouble(&mut self, at: &str, text: String) {
        let new = Trouble { at: at.to_owned(), text };
        if !self.plan.troubles.contains(&new) {
            self.plan.troubles.push(new);
        }
    }

    fn call(&self, pin: Pin) -> String {
        self.plan.brain.call(pin)
    }

    /// The name of a net for messages and programs, or else one made of what hangs there.
    fn title(&self, net: usize, else_: &str) -> String {
        let name = plain(self.c.name(net));
        if name.is_empty() { plain(else_) } else { name }
    }

    /// The highest supply of the processor. A ready board makes its own.
    fn volts(&self) -> f64 {
        let own = if self.plan.brain.made.is_some() { None } else { Some(&self.own) };
        let pins = own.into_iter().flat_map(|o| &o.pins).filter(|p| p.kind == PinKind::PowerIn && !p.is_ground());
        let volts = pins.filter_map(|p| ecad_intent::volts(&self.c.nets.all.get(p.net?)?.name)).filter(|v| (1.6..5.6).contains(v));
        let usual = if self.plan.brain.family == crate::brain::Family::Atmega328 { 5.0 } else { 3.3 };
        volts.reduce(f64::max).unwrap_or(usual)
    }

    fn find_pins(&mut self) {
        let own = self.own.clone();
        for p in &own.pins {
            let Some(net) = p.net.filter(|n| *n < self.c.nets.all.len()) else { continue };
            if is_supply(p.kind) || p.crossed || self.c.kind(net) != NetKind::Signal {
                continue;
            }
            if self.c.has_crystal(net) {
                let hz = self.c.view.supports.iter().find(|s| s.kind == ecad_helper::view::Kind::Crystal && s.nets.contains(&net));
                let hz = hz.and_then(|s| s.value);
                self.plan.has_watch |= hz.is_some_and(|hz| hz < 1e6);
                let hz = hz.filter(|hz| *hz > 1e6);
                self.plan.quartz = self.plan.quartz.or(hz);
                continue;
            }
            let has_others = self.c.nets.all[net].nodes.iter().any(|n| n.reference != own.reference);
            let is_named = !self.c.name(net).is_empty() && self.c.nets.all[net].items.len() > 1;
            let Some(pin) = self.plan.brain.pin(&p.name, &p.number) else { continue };
            // On these it is the reset, unless somebody has set the chip up otherwise.
            if self.plan.brain.chip.starts_with("STM32G4") && self.call(pin) == "PG10" {
                continue;
            }
            if !has_others && !is_named || self.plan.brain.taken(pin) == Some(Taken::Own) {
                continue;
            }
            if let Some((first, _)) = self.pins.get(&net) {
                let (first, title) = (*first, self.title(net, "net"));
                if first != pin {
                    let text = format!("is at {} and at {} of the processor. The program uses only the first", self.call(first), self.call(pin));
                    self.trouble(&title, text);
                }
                continue;
            }
            self.pins.insert(net, (pin, p.number.clone()));
        }
    }

    /// Puts a pin into the plan, or gives the place where it is already.
    fn put(&mut self, net: usize, job: Job, else_: &str, to: String) -> Option<usize> {
        if let Some(k) = self.placed.get(&net) {
            return Some(*k);
        }
        let (pin, number) = self.pins.get(&net)?.clone();
        let base = self.title(net, else_);
        let base = if base.is_empty() { format!("PIN_{}", plain(&self.call(pin))) } else { base };
        let base = if is_word_of_others(&base) { format!("{base}_PIN") } else { base };
        let more = (2..).map(|k| format!("{base}_{k}"));
        let name = std::iter::once(base.clone()).chain(more).find(|n| !self.names.contains(n))?;
        self.names.insert(name.clone());
        self.placed.insert(net, self.plan.uses.len());
        // What somebody wrote into a symbol goes into texts of every language.
        let to = to.replace("~{", "").replace(['{', '}', '\\'], "").replace('"', "'");
        self.plan.uses.push(Use { name, pin, number, job, to });
        Some(self.plan.uses.len() - 1)
    }

    /// The net of the processor that a net of another chip is, also behind a resistor.
    fn own_net(&self, net: usize) -> Option<usize> {
        if self.c.kind(net) != NetKind::Signal {
            return None;
        }
        self.c.around(net).into_iter().map(|a| a.0).find(|n| self.pins.contains_key(n))
    }

    /// Finds or makes the bus with these lines, each with its net.
    fn bus(&mut self, kind: Kind, lines: &[(Line, usize)], at: &str) -> Option<usize> {
        let mut which: Option<BTreeSet<String>> = None;
        let mut is_wrong = false;
        for (line, net) in lines {
            let (pin, _) = self.pins[net];
            let title = self.title(*net, &format!("{at} {}", kind.word()));
            if self.plan.brain.taken(pin).is_some_and(|t| t == Taken::Memory) {
                self.trouble(&title, format!("is at {}, where the memory with the program is", self.call(pin)));
                is_wrong = true;
                continue;
            }
            let is_input = *line == Line::Miso || (*line == Line::Rx && kind == Kind::Uart);
            if self.plan.brain.taken(pin) == Some(Taken::ReadsOnly) && !is_input {
                self.trouble(&title, format!("is at {}, which can only read", self.call(pin)));
                is_wrong = true;
                continue;
            }
            // Selecting a chip needs nothing but a pin.
            if *line == Line::Select {
                continue;
            }
            let Some(can) = self.plan.brain.which(pin, kind, *line) else { continue };
            let can: BTreeSet<String> = can.into_iter().collect();
            if can.is_empty() {
                let (what, other) = (word(kind, *line), self.other_role(pin, kind));
                self.trouble(&title, format!("should be the {what} of {}, which {} can't be{other}", kind.word(), self.call(pin)));
                is_wrong = true;
                continue;
            }
            match &which {
                Some(before) => {
                    let both: BTreeSet<String> = before & &can;
                    if both.is_empty() {
                        let list = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(" or ");
                        self.trouble(&title, format!("is a line of {}, but the others of this bus are at pins of {}", list(&can), list(before)));
                        is_wrong = true;
                    }
                    which = Some(both);
                }
                None => which = Some(can),
            }
        }
        if is_wrong {
            // They are told, and no program drives them.
            lines.iter().for_each(|(_, net)| _ = self.placed.entry(*net).or_insert(usize::MAX));
            return None;
        }
        let which = which.and_then(|w| w.into_iter().next()).unwrap_or_default();
        let mut own = BTreeMap::new();
        for (line, net) in lines.iter().filter(|l| l.0 != Line::Select) {
            let to = format!("{} of {}", word(kind, *line), if which.is_empty() { kind.word() } else { &which });
            let k = self.put(*net, Job::Line, &format!("{} {}", kind.word(), short(*line)), to)?;
            own.insert(*line, k);
        }
        let is_it = |b: &Bus| b.kind == kind && own.iter().any(|(l, k)| b.lines.get(l) == Some(k));
        if let Some(k) = self.plan.buses.iter().position(is_it) {
            self.plan.buses[k].lines.extend(own);
            return Some(k);
        }
        self.plan.buses.push(Bus { kind, which, lines: own });
        Some(self.plan.buses.len() - 1)
    }

    /// What a pin can be instead, for a message.
    fn other_role(&self, pin: Pin, kind: Kind) -> String {
        let all = self.plan.brain.roles(pin);
        let other = all.iter().find(|r| r.bus == kind);
        other.map_or(String::new(), |r| format!(". It can be the {} of {}", word(kind, r.line), r.which))
    }

    /// Chips on I²C and SPI, each with its address or its own lines.
    fn devices(&mut self) {
        let own = self.own.reference.clone();
        for chip in self.c.references().filter(|r| *r != own).map(str::to_owned).collect::<Vec<_>>() {
            let is_near = self.c.of(&chip).iter().any(|(n, _)| self.own_net(*n).is_some());
            let known = address::known(&self.c, &chip);
            if !is_near || known.is_none() && (is_plug(&chip) || self.c.chip(&chip).is_none()) {
                continue;
            }
            if !self.on_i2c(&chip, known.as_ref()) {
                self.on_spi(&chip, known.as_ref());
            }
        }
        // Lines without a chip, as those to a plug for sensors.
        let mut found: BTreeMap<Line, usize> = BTreeMap::new();
        for net in self.pins.keys().copied().collect::<Vec<_>>() {
            let role = named(self.c.name(net)).into_iter().find(|r| r.bus == Kind::I2c);
            if let Some(role) = role.filter(|_| !self.placed.contains_key(&net)) {
                found.entry(role.line).or_insert(net);
            }
        }
        if found.len() == 2 {
            let lines: Vec<_> = found.into_iter().collect();
            self.bus(Kind::I2c, &lines, "plug");
        }
    }

    fn on_i2c(&mut self, chip: &str, known: Option<&Known>) -> bool {
        let pin = |line| {
            let is_it = |r: &Role| r.bus == Kind::I2c && r.line == line;
            self.c.of(chip).iter().find(|(_, p)| named(&p.name).iter().any(is_it)).map(|p| p.0)
        };
        let found = known.and_then(|k| k.on_i2c(&self.c, chip));
        let lines = match found {
            Some((data, clock, _)) => [Some(data), Some(clock)],
            None => [pin(Line::Data), pin(Line::Clock)],
        };
        let [Some(data), Some(clock)] = lines.map(|n| n.and_then(|n| self.own_net(n))) else { return false };
        // Some chips can do both, and the nets say which it is.
        let is_for = |net: usize, kind: Kind| named(self.c.name(net)).iter().any(|r| r.bus == kind);
        if [data, clock].iter().all(|n| is_for(*n, Kind::Spi) && !is_for(*n, Kind::I2c)) {
            return false;
        }
        let Some(bus) = self.bus(Kind::I2c, &[(Line::Data, data), (Line::Clock, clock)], chip) else { return true };
        let address = found.map(|f| f.2).or_else(|| address::told(&self.value(chip), &self.c.names(chip)));
        if address.is_none() {
            let text = format!("({}) is on I²C, but its address isn't known here. The program looks for it", self.value(chip));
            self.trouble(chip, text);
        }
        let twin = self.plan.devices.iter().find(|d| d.bus == bus && d.address.is_some() && d.address == address);
        if let Some(twin) = twin {
            let text = format!("has the same address as {}, 0x{:02X}. Only one of them can be there", twin.reference, address.unwrap_or(0));
            self.trouble(chip, text);
        }
        self.device(chip, known, bus, address, None);
        true
    }

    fn on_spi(&mut self, chip: &str, known: Option<&Known>) {
        let mut lines: BTreeMap<Line, usize> = BTreeMap::new();
        for (net, name) in self.called(chip, known) {
            let Some(net) = self.own_net(net) else { continue };
            if is_select(&name) {
                lines.entry(Line::Select).or_insert(net);
                continue;
            }
            for r in named(&name).iter().filter(|r| r.bus == Kind::Spi) {
                // As the processor sees them.
                let line = match r.line {
                    Line::In => Line::Mosi,
                    Line::Out => Line::Miso,
                    l => l,
                };
                lines.entry(line).or_insert(net);
            }
        }
        if !lines.contains_key(&Line::Clock) || !lines.contains_key(&Line::Mosi) && !lines.contains_key(&Line::Miso) {
            return;
        }
        let select = lines.remove(&Line::Select);
        let lines: Vec<_> = lines.into_iter().collect();
        if let Some(bus) = self.bus(Kind::Spi, &lines, chip) {
            self.device(chip, known, bus, None, select);
        }
    }

    /// The nets of a part with what its pins are called. Those of a plug for a small board are known by the board.
    fn called(&self, chip: &str, known: Option<&Known>) -> Vec<(usize, String)> {
        match known.filter(|_| is_plug(chip)) {
            Some(k) => k.nets.iter().zip(k.model.pins).filter_map(|(n, p)| Some(((*n)?, p.replace('|', " ")))).collect(),
            None => self.c.of(chip).iter().map(|(n, p)| (*n, p.name.clone())).collect(),
        }
    }

    fn value(&self, chip: &str) -> String {
        let value = self.c.value(chip);
        if value.is_empty() || value == "~" { self.c.names(chip) } else { value.to_owned() }
    }

    /// Adds a chip on a bus with the lines that only it has.
    fn device(&mut self, r: &str, known: Option<&Known>, bus: usize, address: Option<u8>, select: Option<usize>) {
        let pins = self.called(r, known);
        let mut own = |names: &[&str], what: &str| {
            let is_it = |p: &&(usize, String)| {
                let name = p.1.to_uppercase().replace("~{", "").replace('}', "");
                names.contains(&name.as_str()) || name.split(['/', '_', ' ']).any(|w| w.len() > 1 && names.contains(&w)) && !name.starts_with("SD_")
            };
            let net = pins.iter().find(is_it)?.0;
            let net = self.own_net(net).filter(|n| !self.placed.contains_key(n))?;
            let (pin, _) = self.pins[&net];
            if self.plan.brain.taken(pin).is_some() {
                let title = self.title(net, &format!("{r} {what}"));
                self.trouble(&title, format!("should switch {r}, which {} can't", self.call(pin)));
                self.placed.insert(net, usize::MAX);
                return None;
            }
            self.put(net, Job::Line, &format!("{r} {what}"), format!("{what} of {r}"))
        };
        let which = own(&["DC", "D/C", "RS", "D/CX", "DCX"], "data or command");
        let reset = own(&["RST", "RES", "RESET", "RESX", "NRESET", "RSTN"], "reset");
        let light = own(&["LED", "BL", "BLK", "LEDA", "BACKLIGHT"], "light");
        let select = select.and_then(|net| self.put(net, Job::Line, &format!("{r} CS"), format!("select of {r}")));
        let (names, value) = (self.c.names(r), self.value(r));
        let screen = known.and_then(|k| k.wake(&self.c, r).screen(0.0)).map(|s| [s.width, s.height]);
        let part = known::find(&names);
        self.plan.devices.push(Device { reference: r.to_owned(), names, value, bus, address, select, which, reset, light, screen, part });
    }

    /// Serial lines: to a chip, whose names of pins say what they are, or to a plug by the names of the nets.
    fn serial(&mut self) {
        let mut found: BTreeMap<String, BTreeMap<Line, usize>> = BTreeMap::new();
        for net in self.pins.keys().copied().collect::<Vec<_>>() {
            if self.placed.contains_key(&net) {
                continue;
            }
            let uart = |name: &str| named(name).into_iter().find(|r| r.bus == Kind::Uart && matches!(r.line, Line::Tx | Line::Rx));
            let hangs = self.c.hangs(net, &self.own.reference);
            if self.can(net, &hangs).is_some() {
                continue;
            }
            let to_chip = hangs.iter().find_map(|h| {
                let is_chip = !is_plug(&h.node.reference) && self.c.chip(&h.node.reference).is_some();
                let other = uart(&h.node.name).filter(|_| is_chip)?;
                // What one sends the other hears.
                Some((h.node.reference.clone(), if other.line == Line::Tx { Line::Rx } else { Line::Tx }))
            });
            let to_plug = || {
                let name = self.c.name(net);
                let role = uart(name)?;
                Some((format!("~{}", name.to_uppercase().replace("TX", "").replace("RX", "")), role.line))
            };
            if let Some((to, line)) = to_chip.or_else(to_plug) {
                found.entry(to).or_default().entry(line).or_insert(net);
            }
        }
        for (to, lines) in found {
            let is_chip = !to.starts_with('~');
            let lines: Vec<_> = lines.into_iter().collect();
            if let Some(bus) = self.bus(Kind::Uart, &lines, if is_chip { &to } else { "" })
                && is_chip
                && !is_usb_bridge(&self.c.names(&to))
            {
                self.device(&to, None, bus, None, None);
            }
        }
    }

    /// Everything that isn't a line of a bus.
    fn singles(&mut self) {
        for net in self.pins.keys().copied().collect::<Vec<_>>() {
            if self.placed.contains_key(&net) {
                continue;
            }
            let (pin, _) = self.pins[&net];
            let hangs = self.c.hangs(net, &self.own.reference);
            let is = |bus: Kind, name: &str| named(name).iter().any(|r| r.bus == bus);
            let names = || hangs.iter().map(|h| h.node.name.as_str()).chain([self.c.name(net)]);
            if self.plan.brain.usb().is_some_and(|u| u.contains(&pin)) && names().any(|n| is(Kind::Usb, n)) {
                self.plan.has_usb = true;
                continue;
            }
            if names().any(|n| is(Kind::Swd, n) || is(Kind::Jtag, n)) {
                continue;
            }
            let (job, name, to) = self.single(net, pin, &hangs);
            let title = self.title(net, &name);
            let why = match (self.plan.brain.taken(pin), &job) {
                (Some(Taken::Memory), _) => Some("where the memory with the program is"),
                (Some(Taken::ReadsOnly), Job::Light { .. } | Job::Output { .. } | Job::Pixels { .. }) => Some("which can only read"),
                (_, Job::Button { pull, .. } | Job::Input { pull }) if *pull != Pull::None && !self.plan.brain.has_pull(pin, *pull == Pull::Up) => {
                    let side = if *pull == Pull::Up { "to the supply" } else { "to ground" };
                    self.trouble(&title, format!("needs a resistor {side} on the board, as {} has none inside", self.call(pin)));
                    continue;
                }
                (_, Job::Voltage { unit: u8::MAX, .. }) => Some("which can't measure"),
                _ => None,
            };
            match why {
                Some(why) => self.trouble(&title, format!("{to}, but it is at {}, {why}", self.call(pin))),
                None => _ = self.put(net, job, &name, to),
            }
        }
    }

    /// The part at the other end of a line of CAN, which looks like a serial line by its names.
    fn can(&self, net: usize, hangs: &[Hangs]) -> Option<String> {
        let drives = |r: &str| self.c.of(r).iter().any(|p| p.1.name.to_uppercase().starts_with("CANH"));
        let is_line = |name: &str| named(name).iter().any(|r| r.bus == Kind::Uart);
        let chip = hangs.iter().find(|h| is_line(&h.node.name) && drives(&h.node.reference)).map(|h| &h.node.reference);
        let is_called = has_word(self.c.name(net), &["CAN", "FDCAN", "TWAI"]) && is_line(self.c.name(net));
        chip.or_else(|| hangs.first().map(|h| &h.node.reference).filter(|_| is_called)).cloned()
    }

    fn single(&self, net: usize, pin: Pin, hangs: &[Hangs]) -> (Job, String, String) {
        let c = &self.c;
        let around = c.around(net);
        if let Some(r) = self.can(net, hangs) {
            return (Job::Free, String::new(), format!("line of CAN to {r}. The program leaves it alone"));
        }
        // Lamps, also behind their resistor. One between two pins of the processor belongs to a matrix.
        // What another chip switches on only shows what that does.
        let gives = |h: &Hangs| matches!(h.node.kind, PinKind::Output | PinKind::OpenCollector | PinKind::OpenEmitter | PinKind::TriState);
        let is_told = hangs.iter().any(|h| gives(h) && letters(&h.node.reference) != "Q" && c.chip(&h.node.reference).is_some());
        for (n, _) in around.iter().filter(|_| !is_told) {
            for (lamp, other) in c.lamps(*n) {
                let ends = c.around(other).into_iter().map(|a| a.0).chain(c.resistors(other).map(|r| r.1)).chain([other]);
                let ends: Vec<_> = ends.map(|n| c.kind(n)).collect();
                let is_low = ends.contains(&NetKind::Supply);
                if is_low || ends.contains(&NetKind::Ground) {
                    let way = if is_low { "shines while the pin is low" } else { "shines while the pin is high" };
                    let r = &lamp.reference;
                    return (Job::Light { is_low }, format!("LIGHT_{r}"), format!("lamp {r}, which {way}"));
                }
            }
        }
        // Colour lamps with chips of their own.
        let is_pixel = |r: &str| ["WS2812", "WS2811", "WS2813", "WS2815", "SK6812", "SK6805", "APA106", "NEOPIXEL", "XL-5050", "XL-1615"].iter().any(|w| c.names(r).contains(w));
        if let Some(h) = hangs.iter().find(|h| is_pixel(&h.node.reference)) {
            let r = &h.node.reference;
            let is_red_first = ["APA106", "WS2811"].iter().any(|w| c.names(r).contains(w));
            let job = Job::Pixels { count: self.row(r), is_red_first };
            return (job, format!("PIXEL_{r}"), format!("colour lamp {r}"));
        }
        // Buttons, also behind a resistor.
        for h in hangs.iter().filter(|h| matches!(letters(&h.node.reference), "SW" | "S" | "BTN" | "KEY" | "K")) {
            let r = &h.node.reference;
            let other = c.of(r).iter().map(|p| p.0).filter(|n| *n != h.net).find(|n| c.kind(*n) != NetKind::Signal);
            let Some(other) = other else { continue };
            let is_low = c.kind(other) == NetKind::Ground;
            let is_held = around.iter().any(|(n, _)| c.resistors(*n).any(|(_, to)| to != other && c.kind(to) == if is_low { NetKind::Supply } else { NetKind::Ground }));
            let pull = match (is_held, is_low) {
                (true, _) => Pull::None,
                (_, true) => Pull::Up,
                (_, false) => Pull::Down,
            };
            let level = if is_low { "low" } else { "high" };
            return (Job::Button { is_low, pull }, format!("BUTTON_{r}"), format!("button {r}, {level} while it is pressed"));
        }
        let name = c.name(net);
        let analog = |times: f64, name: String, to: String| {
            let (unit, channel) = self.plan.brain.analog(pin).unwrap_or((u8::MAX, 0));
            (Job::Voltage { unit, channel, times }, name, to)
        };
        // Transistors that switch something.
        for h in hangs {
            let r = &h.node.reference;
            let is_gate = matches!(h.node.name.to_uppercase().as_str(), "G" | "B" | "GATE" | "BASE");
            if letters(r) == "Q" && is_gate {
                let source = c.of(r).iter().find(|p| matches!(p.1.name.to_uppercase().as_str(), "S" | "E" | "SOURCE" | "EMITTER"));
                let is_high = source.is_some_and(|s| c.kind(s.0) == NetKind::Supply);
                let what = self.behind(r, h.net);
                return (Job::Output { is_high }, format!("SWITCH_{r}"), format!("switches {what} with {r}, off while the pin is {}", if is_high { "high" } else { "low" }));
            }
        }
        // Something that one turns, or that changes with heat or light, between supply and ground.
        if let Some(h) = hangs.iter().find(|h| matches!(letters(&h.node.reference), "RV" | "POT" | "VR")) {
            let r = &h.node.reference;
            return analog(1.0, format!("KNOB_{r}"), format!("voltage from {r}"));
        }
        let ears = |r: &str| matches!(letters(r), "RT" | "TH" | "NTC" | "LDR" | "PR");
        if let Some(h) = hangs.iter().find(|h| ears(&h.node.reference)) {
            let r = &h.node.reference;
            return analog(1.0, format!("SENSOR_{r}"), format!("voltage from {r}"));
        }
        // What other chips have there.
        let chips: Vec<&Hangs> = hangs.iter().filter(|h| !is_plug(&h.node.reference) && c.chip(&h.node.reference).is_some()).collect();
        let can_measure = self.plan.brain.analog(pin).is_some();
        let from = |h: &Hangs| match h.node.name.as_str() {
            "" | "~" => format!("the output of {}", h.node.reference),
            p => format!("{p} of {}", h.node.reference),
        };
        let is_analog = |h: &Hangs| {
            has_word(&h.node.name, ANALOG) && h.node.kind != PinKind::Input
                || can_measure && gives(h) && (has_word(name, ANALOG) || h.node.name.is_empty() || h.node.name == "~")
        };
        if let Some(h) = chips.iter().find(|h| is_analog(h)) {
            return analog(1.0, format!("{}_{}", h.node.reference, h.node.name), format!("voltage from {}", from(h)));
        }
        // Some symbols don't say that a pin gives something, but its name does.
        let tells = |h: &Hangs| gives(h) || has_word(&h.node.name, TELLS) && !has_word(&h.node.name, &["EN"]);
        if let Some(h) = chips.iter().find(|h| tells(h)) {
            let (r, p) = (&h.node.reference, &h.node.name);
            let is_open = h.node.kind == PinKind::OpenCollector || has_word(p, TELLS);
            let pull = if is_open && c.level(net).is_none() { Pull::Up } else { Pull::None };
            return (Job::Input { pull }, format!("{r}_{p}"), format!("reads {}", from(h)));
        }
        if let Some(h) = chips.iter().find(|h| h.node.kind == PinKind::Input) {
            let (r, p) = (&h.node.reference, &h.node.name);
            // Resistors on the board say best how it rests, then a line above the name.
            let is_high = c.level(net).unwrap_or(is_select(p) || has_word(name, &["CS", "NCS", "NSS"]) || p.contains("~{") && !has_word(p, &["EN", "OE", "RESET", "RST"]) || p.contains("~{EN") || p.contains("~{OE"));
            return (Job::Output { is_high }, format!("{r}_{p}"), format!("switches {p} of {r}"));
        }
        if let Some((times, from)) = c.divider(net).filter(|_| can_measure || has_word(name, ANALOG)) {
            let from = c.name(from);
            let of = if from.is_empty() { String::new() } else { format!(" of {from}") };
            return analog(times, format!("VOLTAGE{}", of.replace(" of ", "_")), format!("measures the voltage{of}"));
        }
        if has_word(name, ANALOG) {
            return analog(1.0, String::new(), "measures a voltage".to_owned());
        }
        for h in hangs {
            let r = &h.node.reference;
            if matches!(letters(r), "BZ" | "LS" | "M" | "K" | "RL") {
                return (Job::Output { is_high: false }, format!("SWITCH_{r}"), format!("switches {r}"));
            }
        }
        let to = hangs.iter().map(|h| h.node.reference.as_str()).find(|r| letters(r) != "R");
        let to = to.map_or("leads nowhere yet".to_owned(), |r| format!("goes to {r}, and nothing says what for"));
        (Job::Free, String::new(), to)
    }

    /// How many colour lamps follow each other from this one on.
    fn row(&self, first: &str) -> usize {
        let mut seen: Vec<String> = vec![first.to_owned()];
        loop {
            let last = seen.last().map_or("", String::as_str);
            let out = self.c.of(last).iter().find(|p| p.1.name.to_uppercase().starts_with("DO"));
            let next = out.and_then(|(n, _)| {
                let into = |h: &&Hangs| h.node.name.to_uppercase().starts_with("DI") && letters(&h.node.reference) == letters(first);
                self.c.hangs(*n, last).iter().find(into).map(|h| h.node.reference.clone())
            });
            match next.filter(|n| !seen.contains(n)) {
                Some(n) => seen.push(n),
                None => return seen.len(),
            }
        }
    }

    /// What a transistor switches.
    fn behind(&self, transistor: &str, gate: usize) -> String {
        let out = self.c.of(transistor).iter().filter(|p| p.0 != gate && self.c.kind(p.0) == NetKind::Signal);
        let mut all: Vec<&str> = out.flat_map(|p| &self.c.nets.all[p.0].nodes).map(|n| n.reference.as_str()).collect();
        all.retain(|r| *r != transistor && !matches!(letters(r), "R" | "C" | "D"));
        all.first().map_or("something".to_owned(), |r| (*r).to_owned())
    }

    /// The lamps of a ready board, as long as their pins do nothing else.
    fn on_board(&mut self) {
        let Some(made) = self.plan.brain.made else { return };
        self.plan.has_usb |= made.talks();
        let is_free = |plan: &Plan, pin: Pin| plan.uses.iter().all(|u| u.pin != pin);
        for (k, (pin, is_low)) in made.lamps().enumerate() {
            let pin = Pin(pin as u16);
            let name = if k == 0 { "BOARD_LIGHT".to_owned() } else { format!("BOARD_LIGHT_{}", k + 1) };
            if is_free(&self.plan, pin) && !self.names.contains(&name) {
                let to = "lamp on the processor's own board".to_owned();
                self.plan.uses.push(Use { name, pin, number: String::new(), job: Job::Light { is_low }, to });
            }
        }
        if let Some((pin, is_red_first)) = made.glows().filter(|g| is_free(&self.plan, Pin(g.0 as u16))) {
            let job = Job::Pixels { count: 1, is_red_first };
            let to = "colour lamp on the processor's own board".to_owned();
            self.plan.uses.push(Use { name: "BOARD_PIXEL".to_owned(), pin: Pin(pin as u16), number: String::new(), job, to });
        }
    }
}

/// Pins that tell something.
/// Words that the header files of Arduino and of the chips have for themselves, so no pin may be called so.
fn is_word_of_others(name: &str) -> bool {
    const WORDS: &str = " CHANGE DEFAULT EOF EXTERNAL F FALLING FALSE HIGH INPUT INTERNAL LED_BUILTIN LOW NULL OUTPUT PI RISING TRUE ";
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let is_port = word.len() == 2 && word.starts_with('P');
    WORDS.contains(&format!(" {name} "))
        || word != name && (is_port || word == "A" || word == "D")
}

const TELLS: &[&str] = &["INT", "IRQ", "NIRQ", "ALERT", "DRDY", "BUSY", "FAULT", "NFAULT", "FLT", "PGOOD", "PG"];

/// Whether a pin selects a chip on SPI: `~{CS}`, `CSB_1`, `SCSn`.
fn is_select(name: &str) -> bool {
    has_word(&name.replace("~{", "").replace('}', ""), &["CS", "NCS", "CSN", "CSB", "SCS", "SCSN", "NSS", "SSN", "SS"])
}

/// The lines that a name stands for.
fn named(name: &str) -> Vec<Role> {
    roles(&name.to_uppercase().replace("~{", "").replace('}', ""))
}

fn is_usb_bridge(names: &str) -> bool {
    ["CP210", "CH340", "CH341", "CH343", "CH910", "FT232", "FT231", "FT230", "MCP2200", "MCP2221", "PL2303"].iter().any(|w| names.contains(w))
}

/// A line in words.
pub fn word(kind: Kind, line: Line) -> &'static str {
    match line {
        Line::Data => "data line",
        Line::Clock => "clock",
        Line::Mosi => "line for data out (MOSI)",
        Line::Miso => "line for data in (MISO)",
        Line::Select => "select line",
        Line::Tx if kind == Kind::Uart => "line that sends (TX)",
        Line::Rx if kind == Kind::Uart => "line that hears (RX)",
        _ => "line",
    }
}

fn short(line: Line) -> &'static str {
    match line {
        Line::Data => "SDA",
        Line::Clock => "SCK",
        Line::Mosi => "MOSI",
        Line::Miso => "MISO",
        Line::Tx => "TX",
        Line::Rx => "RX",
        _ => "",
    }
}
