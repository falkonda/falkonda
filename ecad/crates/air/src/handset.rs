//! A phone with an app that shows what is near over Bluetooth. It finds a board, joins it, looks what it offers,
//! and reads, writes and listens, as every such app does.

use ecad_mcu::{Address, Ask, Shown, Told};
use ecad_say::{Said, say, word};
use std::collections::VecDeque;

/// Seconds after which somebody who doesn't show itself any more is gone.
const GONE: f64 = 5.0;
/// Seconds until it gives up a question.
const PATIENCE: f64 = 5.0;
/// The longest message that it takes: what fits in one piece on the air.
const LONGEST: u16 = 247;
/// The longest value that there may be.
const MOST: usize = 512;
/// The channels in one link: questions and answers, the link itself, and secrets.
const QUESTIONS: u16 = 4;
const LINK: u16 = 5;
const SECRETS: u16 = 6;

/// The number of a kind of service or value: a short one that everybody knows, or a long one.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Known(u16),
    Own([u8; 16]),
}

impl Kind {
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Kind::Known(number) => number.to_le_bytes().to_vec(),
            Kind::Own(bytes) => bytes.to_vec(),
        }
    }

    pub fn new(bytes: &[u8]) -> Option<Kind> {
        /// Long ones that end so are short ones.
        const REST: [u8; 12] = [0xFB, 0x34, 0x9B, 0x5F, 0x80, 0, 0, 0x80, 0, 0x10, 0, 0];
        match bytes {
            [a, b] => Some(Kind::Known(u16::from_le_bytes([*a, *b]))),
            [rest @ .., a, b, 0, 0] if rest == REST => Some(Kind::Known(u16::from_le_bytes([*a, *b]))),
            _ => Some(Kind::Own(bytes.try_into().ok()?)),
        }
    }

    /// By its number, short or long, or by the name of a known one.
    pub fn read(text: &str) -> Option<Kind> {
        let text = text.trim();
        let digits = text.trim_start_matches("0x").replace('-', "");
        match digits.len() {
            4 if u16::from_str_radix(&digits, 16).is_ok() => u16::from_str_radix(&digits, 16).ok().map(Kind::Known),
            32 => Kind::new(&u128::from_str_radix(&digits, 16).ok()?.to_le_bytes()),
            _ => KNOWN.iter().find(|k| k.1.eq_ignore_ascii_case(text)).map(|k| Kind::Known(k.0)),
        }
    }

    /// The bytes of a number that somebody writes, for the kinds that everybody writes alike.
    pub fn of_words(&self, text: &str) -> Option<Vec<u8>> {
        let end = text.trim().find(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+')).unwrap_or(text.trim().len());
        let number: f64 = text.trim()[..end].parse().ok()?;
        match self {
            Kind::Known(0x2A19) => Some(vec![number.clamp(0.0, 100.0).round() as u8]),
            Kind::Known(0x2A6E) => Some(((number * 100.0).round() as i16).to_le_bytes().to_vec()),
            Kind::Known(0x2A6F) => Some(((number * 100.0).round() as u16).to_le_bytes().to_vec()),
            Kind::Known(0x2A6D) => Some(((number * 1000.0).round() as u32).to_le_bytes().to_vec()),
            Kind::Known(0x2A37) => Some(vec![0, number.round() as u8]),
            _ => None,
        }
    }

    /// Its name, or else its number.
    pub fn called(&self) -> String {
        self.name().map_or_else(|| self.to_string(), str::to_owned)
    }

    /// The same for the window.
    pub fn title(&self) -> Said {
        self.name().map_or_else(|| Said::name(self.to_string()), Said::known)
    }

    /// Its name, if it is one of those that the Bluetooth SIG or many programs use.
    pub fn name(&self) -> Option<&'static str> {
        /// The long ones by their first four bytes, as they are written.
        const OWN: [(u32, &str); 3] =
            [(0x6E40_0001, word!("Serial port")), (0x6E40_0002, word!("Text to the board")), (0x6E40_0003, word!("Text from the board"))];
        match self {
            Kind::Known(number) => KNOWN.iter().find(|k| k.0 == *number).map(|k| k.1),
            Kind::Own(b) => {
                let first = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
                /// As all of them go on.
                const REST: [u8; 12] = [0x9E, 0xCA, 0xDC, 0x24, 0x0E, 0xE5, 0xA9, 0xE0, 0x93, 0xF3, 0xA3, 0xB5];
                OWN.iter().find(|k| k.0 == first && b[..12] == REST).map(|k| k.1)
            }
        }
    }
}

const KNOWN: [(u16, &str); 41] = [
    (0x1800, word!("About the device")),
    (0x1801, word!("Changes of the services")),
    (0x1802, word!("Alarm at once")),
    (0x1805, word!("Time")),
    (0x1809, word!("Thermometer")),
    (0x180A, word!("Maker and model")),
    (0x180D, word!("Heart rate")),
    (0x180F, word!("Battery")),
    (0x1812, word!("Keyboard, mouse or gamepad")),
    (0x1815, word!("Inputs and outputs")),
    (0x1816, word!("Bicycle")),
    (0x181A, word!("Weather and air")),
    (0x2A00, word!("Name")),
    (0x2A01, word!("What it looks like")),
    (0x2A04, word!("Wished times")),
    (0x2A05, word!("Services changed")),
    (0x2A06, word!("Alarm")),
    (0x2A19, word!("Charge of the battery")),
    (0x2A1C, word!("Temperature of a body")),
    (0x2A23, word!("Number of the system")),
    (0x2A24, word!("Model")),
    (0x2A25, word!("Serial number")),
    (0x2A26, word!("Version of the firmware")),
    (0x2A27, word!("Version of the hardware")),
    (0x2A28, word!("Version of the software")),
    (0x2A29, word!("Maker")),
    (0x2A2B, word!("Time now")),
    (0x2A37, word!("Beats")),
    (0x2A38, word!("Where it is worn")),
    (0x2A39, word!("Orders for the heart rate")),
    (0x2A56, word!("Digital")),
    (0x2A58, word!("Analog")),
    (0x2A5B, word!("Wheel and crank")),
    (0x2A6D, word!("Air pressure")),
    (0x2A6E, word!("Temperature")),
    (0x2A6F, word!("Humidity")),
    (0x2A76, word!("Ultraviolet light")),
    (0x2A77, word!("Brightness of the sun")),
    (0x2AA6, word!("Can hide its address")),
    (0x2B29, word!("What the phone can")),
    (0x2B3A, word!("What the board can")),
];

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Kind::Known(number) => write!(f, "{number:04X}"),
            Kind::Own(bytes) => {
                for (k, byte) in bytes.iter().rev().enumerate() {
                    if matches!(k, 4 | 6 | 8 | 10) {
                        write!(f, "-")?;
                    }
                    write!(f, "{byte:02X}")?;
                }
                Ok(())
            }
        }
    }
}

/// Somebody who shows itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Nearby {
    pub who: Address,
    pub name: Option<String>,
    /// Others can join it.
    pub is_open: bool,
    pub offers: Vec<Kind>,
    /// What its maker says in a form of its own, after the number of the maker.
    pub own: Option<(u16, Vec<u8>)>,
    heard: f64,
}

/// A value that a board offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub kind: Kind,
    /// What its program says that it is.
    pub says: Option<String>,
    pub can_read: bool,
    pub can_write: bool,
    /// It tells by itself when it changes.
    pub can_tell: bool,
    /// The phone has asked it to tell.
    pub is_told: bool,
    pub now: Option<Vec<u8>>,
    /// How often it came, so that one sees that the same came again.
    pub times: u32,
    /// Why the last try to read or write didn't work.
    pub trouble: Option<&'static str>,
    number: u16,
    /// The last number that belongs to it.
    last: u16,
    /// Where it is told to tell.
    switch: Option<u16>,
    writes_silently: bool,
    asks_back: bool,
}

impl Value {
    /// What to call it: as its program does, or as everybody does, or by its number.
    pub fn name(&self) -> String {
        self.says.clone().or(self.kind.name().map(str::to_owned)).unwrap_or_else(|| self.kind.to_string())
    }

    /// The same for the window.
    pub fn title(&self) -> Said {
        self.says.clone().map_or_else(|| self.kind.title(), Said::name)
    }

    /// What it is now, in words.
    pub fn words(&self) -> Option<Said> {
        self.now.as_ref().map(|now| words(&self.kind, now))
    }
}

/// Bytes as people read them: by their kind if everybody knows it, or as text, or as they are.
pub fn words(kind: &Kind, bytes: &[u8]) -> Said {
    match (kind, bytes) {
        (_, []) => return say!("empty"),
        (Kind::Known(0x2A19), [percent]) => return Said::measure(format!("{percent} %")),
        (Kind::Known(0x2A6E), [a, b]) => return Said::measure(format!("{:.2} °C", f64::from(i16::from_le_bytes([*a, *b])) / 100.0)),
        (Kind::Known(0x2A6F), [a, b]) => return Said::measure(format!("{:.2} %", f64::from(u16::from_le_bytes([*a, *b])) / 100.0)),
        (Kind::Known(0x2A6D), [a, b, c, d]) => {
            return Said::measure(format!("{:.1} hPa", f64::from(u32::from_le_bytes([*a, *b, *c, *d])) / 1000.0));
        }
        // The first bit says whether the beats take one byte or two.
        (Kind::Known(0x2A37), [0 | 6 | 16 | 22, beats, ..]) => return say!("{beats} beats a minute"),
        _ => {}
    }
    // Many programs send the zero at the end of their texts, too.
    let text = std::str::from_utf8(bytes).ok().map(|t| t.trim_end_matches('\0'));
    let is_text = |t: &&str| !t.is_empty() && t.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'));
    if let Some(text) = text.filter(is_text) {
        return Said::name(format!("\"{}\"", text.trim_end()));
    }
    let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    let number = match bytes {
        [a] => u32::from(*a),
        [a, b] => u32::from(u16::from_le_bytes([*a, *b])),
        [a, b, c, d] => u32::from_le_bytes([*a, *b, *c, *d]),
        _ => return Said::name(hex.join(" ")),
    };
    Said::name(format!("{number} ({})", hex.join(" ")))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub kind: Kind,
    pub values: Vec<Value>,
    first: u16,
    last: u16,
}

impl Service {
    pub fn name(&self) -> String {
        self.kind.name().map_or_else(|| self.kind.to_string(), str::to_owned)
    }
}

/// How far it is with a board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Joins(Address),
    /// It is joined, and looks what is there.
    Looks(Address),
    Ready(Address),
}

/// One question to the board. Values are named by the places of their service and of themselves.
#[derive(Clone, Debug, PartialEq)]
enum Task {
    Size,
    Services(u16),
    Values(usize, u16),
    Marks(usize, usize, u16),
    Says(usize, usize, u16),
    Read(usize, usize),
    /// The rest of a long one, from here on.
    Rest(usize, usize),
    Write(usize, usize, Vec<u8>),
    Tell(usize, usize, bool),
}

/// The phone, for one board.
#[derive(Clone, Debug, Default)]
pub struct Handset {
    pub near: Vec<Nearby>,
    pub services: Vec<Service>,
    stage: Option<Stage>,
    tasks: VecDeque<Task>,
    /// The question that waits for an answer, and since when.
    now: Option<(Task, f64)>,
    asks: Vec<Ask>,
    is_looking: bool,
    /// How long a message may be.
    size: u16,
    /// Why it isn't joined any more.
    pub gone: Option<&'static str>,
    /// The board asked for a pairing, which it can't do.
    pub wants_pairing: bool,
}

fn pair(b: &[u8]) -> u16 {
    b.first_chunk().map_or(0, |b| u16::from_le_bytes(*b))
}

/// What the numbers for trouble mean.
fn trouble(number: u8) -> &'static str {
    match number {
        0x02 => word!("It can't be read."),
        0x03 => word!("It can't be written."),
        0x05 | 0x08 | 0x0C | 0x0F => word!("The board wants a pairing first, which isn't simulated."),
        0x07 | 0x0D => word!("It has another length."),
        _ => word!("The board refused."),
    }
}

impl Handset {
    pub fn stage(&self) -> Option<Stage> {
        self.stage
    }

    /// Whether it still waits for an answer, or has more to ask.
    pub fn is_busy(&self) -> bool {
        self.now.is_some() || !self.tasks.is_empty()
    }

    /// Looks around from now on.
    pub fn look(&mut self) {
        if !std::mem::replace(&mut self.is_looking, true) {
            self.asks.push(Ask::Look(true));
        }
    }

    pub fn join(&mut self, who: Address) {
        self.leave();
        self.gone = None;
        self.stage = Some(Stage::Joins(who));
        self.asks.push(Ask::Join(who));
    }

    pub fn leave(&mut self) {
        if self.stage.is_some() {
            self.asks.push(Ask::Leave);
        }
        self.forget();
    }

    fn forget(&mut self) {
        self.stage = None;
        self.services.clear();
        self.tasks.clear();
        self.now = None;
        self.size = 23;
        self.wants_pairing = false;
    }

    fn value(&mut self, service: usize, value: usize) -> Option<&mut Value> {
        self.services.get_mut(service)?.values.get_mut(value)
    }

    pub fn read(&mut self, service: usize, value: usize) {
        self.tasks.push_back(Task::Read(service, value));
    }

    pub fn write(&mut self, service: usize, value: usize, bytes: Vec<u8>) {
        self.tasks.push_back(Task::Write(service, value, bytes));
    }

    /// Asks a value to tell when it changes, or not to do it any more.
    pub fn listen(&mut self, service: usize, value: usize, is_told: bool) {
        self.tasks.push_back(Task::Tell(service, value, is_told));
    }

    fn say(&mut self, channel: u16, message: &[u8]) {
        let size = (message.len() as u16).to_le_bytes();
        self.asks.push(Ask::Say([&size, &channel.to_le_bytes(), message].concat()));
    }

    /// What it wants to be done, after it has thought about what comes next.
    pub fn go_on(&mut self, now: f64) -> Vec<Ask> {
        // One that is joined doesn't show itself, and yet is there.
        let joined = self.stage.map(|s| match s {
            Stage::Joins(who) | Stage::Looks(who) | Stage::Ready(who) => who,
        });
        for near in self.near.iter_mut().filter(|n| Some(n.who) == joined) {
            near.heard = now;
        }
        self.near.retain(|n| now < n.heard + GONE);
        if self.now.as_ref().is_some_and(|t| now > t.1 + PATIENCE) {
            self.now = None;
        }
        while self.now.is_none() && matches!(self.stage, Some(Stage::Looks(_) | Stage::Ready(_))) {
            let Some(task) = self.tasks.pop_front() else {
                if let Some(Stage::Looks(who)) = self.stage {
                    self.stage = Some(Stage::Ready(who));
                }
                break;
            };
            if let Some((question, has_answer)) = self.question(&task) {
                self.say(QUESTIONS, &question);
                self.now = has_answer.then_some((task, now));
            }
        }
        std::mem::take(&mut self.asks)
    }

    /// How a question is asked, and whether an answer comes.
    fn question(&mut self, task: &Task) -> Option<(Vec<u8>, bool)> {
        let with = |code: u8, words: &[u16]| {
            [code].into_iter().chain(words.iter().flat_map(|w| w.to_le_bytes())).collect::<Vec<u8>>()
        };
        let size = usize::from(self.size) - 3;
        Some(match task {
            Task::Size => (with(0x02, &[LONGEST]), true),
            Task::Services(from) => (with(0x10, &[*from, 0xFFFF, 0x2800]), true),
            Task::Values(s, from) => (with(0x08, &[*from, self.services.get(*s)?.last, 0x2803]), true),
            Task::Marks(s, v, from) => {
                let last = self.value(*s, *v)?.last;
                if *from > last {
                    return None;
                }
                (with(0x04, &[*from, last]), true)
            }
            Task::Says(_, _, number) => (with(0x0A, &[*number]), true),
            Task::Read(s, v) => (with(0x0A, &[self.value(*s, *v)?.number]), true),
            Task::Rest(s, v) => {
                let value = self.value(*s, *v)?;
                (with(0x0C, &[value.number, value.now.as_ref()?.len() as u16]), true)
            }
            Task::Write(s, v, bytes) => {
                let value = self.value(*s, *v)?;
                if bytes.len() > size {
                    value.trouble = Some(word!("That is too long for one message."));
                    return None;
                }
                let code = if value.writes_silently { 0x52 } else { 0x12 };
                let is_silent = value.writes_silently;
                value.trouble = None;
                let mut out = with(code, &[value.number]);
                out.extend(bytes);
                (out, !is_silent)
            }
            Task::Tell(s, v, is_told) => {
                let value = self.value(*s, *v)?;
                let how = if !is_told { 0 } else if value.asks_back { 2 } else { 1 };
                (with(0x12, &[value.switch?, how]), true)
            }
        })
    }

    pub fn hear(&mut self, told: Told, now: f64) {
        match told {
            Told::Shows(shown) => self.see(shown, now),
            Told::Joined(who) => {
                self.stage = Some(Stage::Looks(who));
                self.size = 23;
                self.tasks = [Task::Size, Task::Services(1)].into();
            }
            Told::Gone(why) => {
                let is_wanted = why == 0x16;
                self.forget();
                self.gone = (!is_wanted).then_some(match why {
                    0x08 => word!("The board doesn't answer any more."),
                    0x13 | 0x15 => word!("The board ended it."),
                    _ => word!("The board gave it up."),
                });
            }
            Told::Did(..) => {}
            Told::Says(message) => {
                let (channel, body) = (pair(message.get(2..).unwrap_or(&[])), message.get(4..).unwrap_or(&[]));
                match (channel, body) {
                    (_, []) => {}
                    (QUESTIONS, body) => self.hear_answer(body),
                    // It asks for other times between the talks, and gets them.
                    (LINK, [0x12, number, _, _, _, _, most @ ..]) if most.len() >= 6 => {
                        let answer = [0x13, *number, 2, 0, 0, 0];
                        self.say(LINK, &answer);
                        self.asks.push(Ask::Change(pair(most), pair(&most[2..]), pair(&most[4..])));
                    }
                    (LINK, [code, number, ..]) if !matches!(code, 0x01 | 0x13) => {
                        let answer = [0x01, *number, 2, 0, 0, 0];
                        self.say(LINK, &answer);
                    }
                    // It can't keep secrets, and says so.
                    (SECRETS, [code, ..]) if *code != 0x05 => {
                        self.wants_pairing = true;
                        self.say(SECRETS, &[0x05, 0x05]);
                    }
                    _ => {}
                }
            }
        }
    }

    fn see(&mut self, shown: Shown, now: f64) {
        let mut near = Nearby {
            who: shown.who,
            name: None,
            is_open: shown.is_open,
            offers: Vec::new(),
            own: None,
            heard: now,
        };
        for mut rest in [&shown.says[..], &shown.adds] {
            while let [size, kind, ..] = *rest {
                let end = usize::from(size) + 1;
                let body = rest.get(2..end).unwrap_or(&[]);
                match kind {
                    0x02 | 0x03 => near.offers.extend(body.chunks_exact(2).filter_map(Kind::new)),
                    0x06 | 0x07 => near.offers.extend(body.chunks_exact(16).filter_map(Kind::new)),
                    0x08 | 0x09 => near.name = Some(String::from_utf8_lossy(body).into_owned()),
                    0xFF if body.len() >= 2 => near.own = Some((pair(body), body[2..].to_vec())),
                    _ => {}
                }
                if size == 0 {
                    break;
                }
                rest = rest.get(end..).unwrap_or(&[]);
            }
        }
        match self.near.iter_mut().find(|n| n.who == near.who) {
            Some(old) => {
                // It doesn't always say more when it is asked.
                near.name = near.name.or(old.name.take());
                *old = near;
            }
            None => self.near.push(near),
        }
    }

    /// The board tells the value with a number.
    fn is_told(&mut self, number: u16, bytes: &[u8]) {
        let all = self.services.iter_mut().flat_map(|s| &mut s.values);
        if let Some(value) = all.into_iter().find(|v| v.number == number) {
            value.now = Some(bytes.to_vec());
            value.times = value.times.wrapping_add(1);
            value.trouble = None;
        }
    }

    fn hear_answer(&mut self, body: &[u8]) {
        let (code, rest) = (body[0], &body[1..]);
        match code {
            0x1B if rest.len() >= 2 => return self.is_told(pair(rest), &rest[2..]),
            0x1D if rest.len() >= 2 => {
                self.is_told(pair(rest), &rest[2..]);
                return self.say(QUESTIONS, &[0x1E]);
            }
            0x02 => return self.say(QUESTIONS, &[&[0x03][..], &LONGEST.to_le_bytes()].concat()),
            // The board asks the phone for something. It has nothing to offer.
            0x04 | 0x06 | 0x08 | 0x0A | 0x0C | 0x0E | 0x10 | 0x12 | 0x16 | 0x18 | 0x20 => {
                return self.say(QUESTIONS, &[0x01, code, 0, 0, 0x0A]);
            }
            _ => {}
        }
        let Some((task, _)) = self.now.take() else { return };
        let is_refused = code == 0x01;
        let is_full = body.len() == usize::from(self.size);
        let why = trouble(rest.get(3).copied().unwrap_or(0));
        // What comes out of an answer is asked before everything else.
        let mut first = Vec::new();
        match task {
            Task::Size if code == 0x03 => self.size = pair(rest).clamp(23, LONGEST),
            Task::Services(_) if code == 0x11 && rest.first().is_some_and(|s| *s >= 6) => {
                let mut end = 0xFFFF;
                for piece in rest[1..].chunks_exact(rest[0].into()) {
                    let Some(kind) = Kind::new(&piece[4..]) else { continue };
                    end = pair(&piece[2..]);
                    self.services.push(Service { kind, values: Vec::new(), first: pair(piece), last: end });
                }
                if end < 0xFFFF {
                    first.push(Task::Services(end + 1));
                } else {
                    first.extend(self.look_into(0));
                }
            }
            // There are no more.
            Task::Services(_) => first.extend(self.look_into(0)),
            Task::Values(s, _) if code == 0x09 && rest.first().is_some_and(|s| *s >= 7) => {
                let last = self.services[s].last;
                let mut at = last;
                for piece in rest[1..].chunks_exact(rest[0].into()) {
                    let Some(kind) = Kind::new(&piece[5..]) else { continue };
                    at = pair(piece);
                    let can = piece[2];
                    let values = &mut self.services[s].values;
                    if let Some(before) = values.last_mut() {
                        before.last = at - 1;
                    }
                    values.push(Value {
                        kind,
                        says: None,
                        can_read: can & 2 != 0,
                        can_write: can & 0x0C != 0,
                        can_tell: can & 0x30 != 0,
                        is_told: false,
                        now: None,
                        times: 0,
                        trouble: None,
                        number: pair(&piece[3..]),
                        last,
                        switch: None,
                        writes_silently: can & 0x0C == 4,
                        asks_back: can & 0x30 == 0x20,
                    });
                }
                if at < last {
                    first.push(Task::Values(s, at + 1));
                } else {
                    first.extend(self.look_at_values(s));
                }
            }
            Task::Values(s, _) => first.extend(self.look_at_values(s)),
            Task::Marks(s, v, _) if code == 0x05 => {
                let size = if rest.first() == Some(&1) { 4 } else { 18 };
                let mut at = 0xFFFF;
                for piece in rest[1..].chunks_exact(size) {
                    at = pair(piece);
                    match Kind::new(&piece[2..]) {
                        Some(Kind::Known(0x2902)) => {
                            if let Some(value) = self.value(s, v) {
                                value.switch = Some(at);
                            }
                        }
                        Some(Kind::Known(0x2901)) => first.push(Task::Says(s, v, at)),
                        _ => {}
                    }
                }
                if at < 0xFFFF {
                    first.push(Task::Marks(s, v, at + 1));
                }
            }
            Task::Says(s, v, _) if code == 0x0B => {
                let says = String::from_utf8_lossy(rest).trim_end_matches('\0').to_string();
                if let Some(value) = self.value(s, v) {
                    value.says = (!says.is_empty()).then_some(says);
                }
            }
            Task::Read(s, v) => {
                if let Some(value) = self.value(s, v) {
                    value.trouble = is_refused.then_some(why);
                    if code == 0x0B {
                        value.now = Some(rest.to_vec());
                        value.times = value.times.wrapping_add(1);
                        if is_full {
                            first.push(Task::Rest(s, v));
                        }
                    }
                }
            }
            Task::Rest(s, v) if code == 0x0D => {
                if let Some(now) = self.value(s, v).and_then(|v| v.now.as_mut()) {
                    now.extend(rest);
                    if is_full && now.len() < MOST {
                        first.push(Task::Rest(s, v));
                    }
                }
            }
            Task::Write(s, v, bytes) => {
                if let Some(value) = self.value(s, v) {
                    value.trouble = is_refused.then_some(why);
                    if !is_refused && !value.can_read {
                        value.now = Some(bytes);
                    } else if !is_refused {
                        first.push(Task::Read(s, v));
                    }
                }
            }
            Task::Tell(s, v, is_told) => {
                if let Some(value) = self.value(s, v) {
                    value.trouble = is_refused.then_some(why);
                    value.is_told = is_told && !is_refused;
                }
            }
            _ => {}
        }
        for task in first.into_iter().rev() {
            self.tasks.push_front(task);
        }
    }

    /// The questions about all services from one on.
    fn look_into(&self, from: usize) -> Vec<Task> {
        self.services.iter().enumerate().skip(from).map(|(s, service)| Task::Values(s, service.first)).collect()
    }

    fn look_at_values(&self, s: usize) -> Vec<Task> {
        let marks = |v: &Value| v.number.checked_add(1).filter(|from| *from <= v.last);
        let all = self.services[s].values.iter().enumerate();
        all.flat_map(|(v, value)| {
            let read = value.can_read.then_some(Task::Read(s, v));
            [marks(value).map(|from| Task::Marks(s, v, from)), read].into_iter().flatten()
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHO: Address = [1, 2, 3, 4, 5, 6];
    /// Things by their numbers from 1 on: a service, what a value can and where it is, the value, its marks.
    const BOARD: [(u16, &[u8]); 9] = [
        (0x2800, &[0x1A, 0x18]),
        (0x2803, &[0x12, 3, 0, 0x6E, 0x2A]),
        (0x2A6E, &[0x34, 0x08]),
        (0x2902, &[0, 0]),
        (0x2800, &[9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 1, 0, 9, 9]),
        (0x2803, &[0x0A, 7, 0, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 2, 0, 9, 9]),
        (0, b"off"),
        (0x2901, b"Lamp\0"),
        (0x2902, &[0, 0]),
    ];

    struct Board {
        has: Vec<(u16, Vec<u8>)>,
        size: usize,
    }

    impl Board {
        /// Its answer to a question, by the standard.
        fn answer(&mut self, q: &[u8]) -> Option<Vec<u8>> {
            let (from, to) = (pair(&q[1..]).max(1), q.get(3..5).map_or(0, pair).min(self.has.len() as u16));
            let no = |why: u8| Some(vec![0x01, q[0], from as u8, 0, why]);
            match q[0] {
                0x02 => {
                    self.size = 40;
                    Some(vec![0x03, 40, 0])
                }
                // Services with their ends, and values.
                0x10 | 0x08 => {
                    let kind = pair(&q[5..]);
                    let is_end = |n: &usize| *n > self.has.len() || self.has[*n - 1].0 == 0x2800;
                    let mut rows: Vec<Vec<u8>> = Vec::new();
                    for n in from..=to {
                        let (own, bytes) = &self.has[usize::from(n) - 1];
                        if *own != kind {
                            continue;
                        }
                        let end = (usize::from(n) + 1..).find(is_end).unwrap() - 1;
                        let end = if end == self.has.len() { 0xFFFF } else { end as u16 };
                        let end = if q[0] == 0x10 { end.to_le_bytes().to_vec() } else { Vec::new() };
                        let row = [&n.to_le_bytes()[..], &end, bytes].concat();
                        if rows.first().is_some_and(|r| r.len() != row.len()) {
                            break;
                        }
                        rows.push(row);
                    }
                    let Some(first) = rows.first() else { return no(0x0A) };
                    Some([&[q[0] + 1, first.len() as u8][..], &rows.concat()].concat())
                }
                0x04 => {
                    let rows = (from..=to).flat_map(|n| [n.to_le_bytes(), self.has[usize::from(n) - 1].0.to_le_bytes()].concat());
                    let rows: Vec<u8> = rows.collect();
                    if rows.is_empty() { no(0x0A) } else { Some([&[0x05, 1][..], &rows].concat()) }
                }
                0x0A | 0x0C => {
                    let from = if q[0] == 0x0C { usize::from(pair(&q[3..])) } else { 0 };
                    let all = &self.has[usize::from(pair(&q[1..])) - 1].1[from..];
                    Some([&[q[0] + 1][..], &all[..all.len().min(self.size - 1)]].concat())
                }
                0x12 => {
                    self.has[usize::from(from) - 1].1 = q[3..].to_vec();
                    Some(vec![0x13])
                }
                _ => None,
            }
        }
    }

    /// Lets both talk until the phone has no more questions.
    fn talk(phone: &mut Handset, board: &mut Board) {
        for _ in 0..100 {
            let asks = phone.go_on(1.0);
            for ask in &asks {
                if let Ask::Say(message) = ask
                    && let Some(answer) = board.answer(&message[4..])
                {
                    phone.hear(says(&answer), 1.0);
                }
            }
            if asks.is_empty() {
                return;
            }
        }
        panic!("It asks without end.");
    }

    fn says(message: &[u8]) -> Told {
        Told::Says([&(message.len() as u16).to_le_bytes(), &[4, 0][..], message].concat())
    }

    fn joined() -> (Handset, Board) {
        let mut phone = Handset::default();
        phone.look();
        let says = [&[2, 1, 6, 3, 3, 0x1A, 0x18, 5, 9][..], b"Shed"].concat();
        phone.hear(Told::Shows(Shown { who: WHO, is_random: false, is_open: true, says, adds: Vec::new() }), 0.0);
        phone.join(WHO);
        assert_eq!(phone.go_on(0.5), [Ask::Look(true), Ask::Join(WHO)]);
        phone.hear(Told::Joined(WHO), 0.6);
        let has = BOARD.iter().map(|(kind, bytes)| (*kind, bytes.to_vec())).collect();
        let mut board = Board { has, size: 23 };
        talk(&mut phone, &mut board);
        assert_eq!(phone.stage(), Some(Stage::Ready(WHO)));
        (phone, board)
    }

    #[test]
    fn it_finds_all_that_a_board_offers() {
        let (phone, _) = joined();
        assert_eq!(phone.near[0].name.as_deref(), Some("Shed"));
        assert_eq!(phone.near[0].offers, [Kind::Known(0x181A)]);
        let [air, own] = &phone.services[..] else { panic!("{:?}", phone.services) };
        assert_eq!(air.name(), "Weather and air");
        assert_eq!((air.values[0].name(), air.values[0].words()), ("Temperature".into(), Some("21.00 °C".into())));
        assert_eq!(own.name(), "09090001-0909-0909-0909-090909090909");
        let lamp = &own.values[0];
        assert_eq!((lamp.name(), lamp.words()), ("Lamp".into(), Some("\"off\"".into())));
        assert!(lamp.can_write && !lamp.can_tell && air.values[0].can_tell && !air.values[0].can_write);
    }

    #[test]
    fn it_reads_writes_and_listens() {
        let (mut phone, mut board) = joined();
        phone.write(1, 0, b"on".to_vec());
        phone.listen(0, 0, true);
        talk(&mut phone, &mut board);
        assert_eq!((&board.has[6].1[..], &board.has[3].1[..]), (&b"on"[..], &[1, 0][..]));
        assert_eq!(phone.services[1].values[0].words().unwrap(), "\"on\"");
        phone.hear(says(&[0x1B, 3, 0, 0x0C, 0xFE]), 2.0);
        assert_eq!(phone.services[0].values[0].words().unwrap(), "-5.00 °C");
        // One that takes several messages, and one that can't be sent in one.
        board.has[6].1 = b"0123456789".repeat(12);
        phone.read(1, 0);
        talk(&mut phone, &mut board);
        assert_eq!(phone.services[1].values[0].now.as_ref().unwrap().len(), 120);
        phone.write(1, 0, vec![b'a'; 60]);
        talk(&mut phone, &mut board);
        assert!(phone.services[1].values[0].trouble.is_some());
    }

    #[test]
    fn it_says_why_it_is_not_joined_any_more() {
        let (mut phone, _) = joined();
        phone.hear(Told::Says(vec![1, 0, 6, 0, 0x0B]), 2.0);
        assert!(phone.wants_pairing);
        phone.hear(Told::Gone(0x08), 9.0);
        assert_eq!((phone.stage(), phone.gone), (None, Some("The board doesn't answer any more.")));
    }

    #[test]
    fn values_are_told_in_words() {
        let words = |kind: u16, bytes: &[u8]| words(&Kind::Known(kind), bytes);
        assert_eq!(words(0x2A19, &[87]), "87 %");
        assert_eq!(words(0x2A37, &[0, 72]), "72 beats a minute");
        assert_eq!(words(0x2A6D, &[0xCD, 0x8B, 0x0F, 0]), "1018.8 hPa");
        assert_eq!(words(1, &[1, 2]), "513 (01 02)");
        assert_eq!(words(1, &[1, 2, 3]), "01 02 03");
    }
}
