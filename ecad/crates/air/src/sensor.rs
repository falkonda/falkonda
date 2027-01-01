//! Something near a board that it can find and join over Bluetooth, such as a thermometer: it shows itself, and offers
//! values that a program reads, writes, or is told about.

use crate::handset::{Kind, words};
use ecad_say::Said;
use ecad_mcu::{Address, Ask, Did, Shown};

/// So long it shows itself with one service before it tries another that the program may look for, in seconds.
const TRIES: f64 = 6.0;
/// The most values that it offers by itself.
const MANY: usize = 8;

/// The longest message that it takes: what fits in one piece on the air.
const LONGEST: u16 = 247;
/// The channels in one link: questions and answers, the link itself, and secrets.
const QUESTIONS: u16 = 4;
const LINK: u16 = 5;
const SECRETS: u16 = 6;
const SERVICE: Kind = Kind::Known(0x2800);
const VALUE: Kind = Kind::Known(0x2803);
const SWITCH: Kind = Kind::Known(0x2902);

/// A value that it offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub kind: Kind,
    pub now: Vec<u8>,
    pub can_write: bool,
    /// The board has asked to be told when it changes.
    pub is_told: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sensor {
    pub who: Address,
    pub name: String,
    pub service: Kind,
    pub offers: Vec<Offer>,
    /// A board has joined it.
    pub is_joined: bool,
    size: usize,
}

/// What stands under a number.
#[derive(Clone, Debug)]
struct Row {
    kind: Kind,
    bytes: Vec<u8>,
    /// Which value it is, or its switch.
    offer: Option<usize>,
}

fn pair(b: &[u8], k: usize) -> u16 {
    b.get(k..k + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn whole(channel: u16, message: &[u8]) -> Vec<u8> {
    [&(message.len() as u16).to_le_bytes()[..], &channel.to_le_bytes(), message].concat()
}

impl Offer {
    pub fn words(&self) -> Said {
        words(&self.kind, &self.now)
    }
}

impl Sensor {
    pub fn new(who: Address, name: &str, service: Kind) -> Sensor {
        Sensor { who, name: name.to_owned(), service, offers: Vec::new(), is_joined: false, size: 23 }
    }

    pub fn offer(mut self, kind: Kind, now: &[u8], can_write: bool) -> Sensor {
        self.offers.push(Offer { kind, now: now.to_vec(), can_write, is_told: false });
        self
    }

    /// How it shows itself: first that one can join it and what it is, then its name for who asks.
    pub fn shown(&self) -> Shown {
        let service = self.service.bytes();
        let kind = if service.len() == 2 { 3 } else { 7 };
        let name: Vec<u8> = self.name.bytes().take(29).collect();
        Shown {
            who: self.who,
            is_random: true,
            is_open: true,
            says: [&[2, 1, 6, service.len() as u8 + 1, kind][..], &service].concat(),
            adds: [&[name.len() as u8 + 1, 9][..], &name].concat(),
        }
    }

    pub fn joined(&mut self, is_joined: bool) {
        self.is_joined = is_joined;
        self.size = 23;
        self.offers.iter_mut().for_each(|o| o.is_told = false);
    }

    /// Gives a value something new, and what it tells the board if that wants to know.
    pub fn set(&mut self, offer: usize, now: Vec<u8>) -> Option<Vec<u8>> {
        let o = self.offers.get_mut(offer).filter(|o| o.now != now)?;
        o.now = now;
        let o = &self.offers[offer];
        let bytes = &o.now[..o.now.len().min(self.size - 3)];
        let message = [&[0x1B][..], &self.number(offer)?.to_le_bytes(), bytes].concat();
        (o.is_told && self.is_joined).then(|| whole(QUESTIONS, &message))
    }

    /// All that stands under numbers, from 1 on.
    fn rows(&self) -> Vec<Row> {
        /// That it can be read, that it tells by itself, and that it can be written with an answer or without.
        const READ: u8 = 0x02;
        const TELL: u8 = 0x10;
        const WRITE: u8 = 0x0C;
        fn value(rows: &mut Vec<Row>, kind: &Kind, can: u8, bytes: &[u8], offer: Option<usize>) {
            let at = rows.len() as u16 + 2;
            let says = [&[can][..], &at.to_le_bytes(), &kind.bytes()].concat();
            rows.push(Row { kind: VALUE, bytes: says, offer: None });
            rows.push(Row { kind: kind.clone(), bytes: bytes.to_vec(), offer });
        }
        // Every device says what it is called.
        let mut rows = vec![Row { kind: SERVICE, bytes: vec![0, 0x18], offer: None }];
        value(&mut rows, &Kind::Known(0x2A00), READ, self.name.as_bytes(), None);
        rows.push(Row { kind: SERVICE, bytes: self.service.bytes(), offer: None });
        for (k, o) in self.offers.iter().enumerate() {
            let can = READ | TELL | if o.can_write { WRITE } else { 0 };
            value(&mut rows, &o.kind, can, &o.now, Some(k));
            rows.push(Row { kind: SWITCH, bytes: vec![u8::from(o.is_told), 0], offer: Some(k) });
        }
        rows
    }

    /// The number under which a value stands.
    fn number(&self, offer: usize) -> Option<u16> {
        let is_it = |r: &Row| r.offer == Some(offer) && r.kind != SWITCH;
        self.rows().iter().position(is_it).map(|k| k as u16 + 1)
    }

    /// Takes a message of the board that has joined it, and gives what it says to that.
    pub fn hear(&mut self, message: &[u8]) -> Option<Vec<u8>> {
        let (channel, body) = (pair(message, 2), message.get(4..)?);
        let first = *body.first()?;
        let answer = match channel {
            QUESTIONS => self.answer(body)?,
            // Other times between the talks are fine. It knows nothing else.
            LINK if first == 0x12 => vec![0x13, *body.get(1)?, 2, 0, 0, 0],
            LINK if !matches!(first, 0x01 | 0x13) => vec![0x01, *body.get(1)?, 2, 0, 0, 0],
            // It keeps no secrets.
            SECRETS if first != 0x05 => vec![0x05, 0x05],
            _ => return None,
        };
        Some(whole(channel, &answer))
    }

    fn answer(&mut self, q: &[u8]) -> Option<Vec<u8>> {
        let rows = self.rows();
        let no = |number: u16, why: u8| {
            let [a, b] = number.to_le_bytes();
            Some(vec![0x01, q[0], a, b, why])
        };
        const NOT_THERE: u8 = 0x0A;
        const NOT_KNOWN: u8 = 0x06;
        let from = pair(q, 1);
        // The places of a question that names a first and a last number.
        let range = usize::from(from).saturating_sub(1)..usize::from(pair(q, 3)).min(rows.len());
        let at = |number: u16| usize::from(number).checked_sub(1).and_then(|k| rows.get(k));
        let number = |k: usize| (k as u16 + 1).to_le_bytes();
        let end = |k: usize| match rows[k + 1..].iter().position(|r| r.kind == SERVICE) {
            Some(n) => number(k + n),
            None => [0xFF; 2],
        };
        /// Puts rows of one length together until a message is full.
        fn list(head: u8, rows: impl Iterator<Item = Vec<u8>>, size: usize) -> Option<Vec<u8>> {
            let mut out = Vec::new();
            for row in rows {
                if out.is_empty() {
                    out = vec![head, row.len() as u8];
                } else if row.len() != usize::from(out[1]) || out.len() + row.len() > size {
                    break;
                }
                out.extend(row);
            }
            (!out.is_empty()).then_some(out)
        }
        match q[0] {
            0x02 => {
                self.size = pair(q, 1).clamp(23, LONGEST).into();
                Some([&[0x03][..], &LONGEST.to_le_bytes()].concat())
            }
            // What stands under each number.
            0x04 => {
                let own = range.map(|k| [&number(k)[..], &rows[k].kind.bytes()].concat());
                let mut out = list(0x05, own, self.size).or_else(|| no(from, NOT_THERE))?;
                if out[0] == 0x05 {
                    // Not how long, but which of two lengths.
                    out[1] = if out[1] == 4 { 1 } else { 2 };
                }
                Some(out)
            }
            // Services of one kind, and services or values with what they are.
            0x06 => {
                let is_it = |k: &usize| rows[*k].kind == SERVICE && pair(q, 5) == 0x2800 && rows[*k].bytes == q[7..];
                let own = range.filter(is_it).map(|k| [number(k), end(k)].concat());
                let all: Vec<u8> = own.flatten().take((self.size - 1) / 4 * 4).collect();
                if all.is_empty() { no(from, NOT_THERE) } else { Some([&[0x07][..], &all].concat()) }
            }
            0x08 | 0x10 => {
                let kind = Kind::new(q.get(5..)?)?;
                let own = range.filter(|k| rows[*k].kind == kind).map(|k| {
                    let end = if q[0] == 0x10 { end(k).to_vec() } else { Vec::new() };
                    let most = (self.size - 4).min(rows[k].bytes.len());
                    [&number(k)[..], &end, &rows[k].bytes[..most]].concat()
                });
                list(q[0] + 1, own, self.size).or_else(|| no(from, NOT_THERE))
            }
            0x0A | 0x0C => {
                let Some(row) = at(from) else { return no(from, 0x01) };
                let skip = if q[0] == 0x0C { usize::from(pair(q, 3)) } else { 0 };
                let Some(rest) = row.bytes.get(skip..) else { return no(from, 0x07) };
                Some([&[q[0] + 1][..], &rest[..rest.len().min(self.size - 1)]].concat())
            }
            0x12 | 0x52 => {
                let (offer, is_switch) = at(from).map_or((None, false), |r| (r.offer, r.kind == SWITCH));
                match offer.map(|k| &mut self.offers[k]) {
                    Some(o) if is_switch => o.is_told = q.get(3).is_some_and(|b| b & 3 != 0),
                    Some(o) if o.can_write => o.now = q[3..].to_vec(),
                    _ if q[0] == 0x52 => {}
                    _ => return no(from, 0x03),
                }
                (q[0] == 0x12).then(|| vec![0x13])
            }
            0x1E => None,
            _ => no(from, NOT_KNOWN),
        }
    }
}

/// A sensor that fits a program by itself: its services and values are those whose numbers the program names, and if it
/// names none, it is a thermometer as everybody knows them.
#[derive(Clone, Debug, PartialEq)]
pub struct Gadget {
    pub sensor: Sensor,
    /// It is near. If nobody has said so, it is as long as no other board shows itself.
    pub is_near: Option<bool>,
    /// Which service it has and which values nobody has said, so it may try others.
    is_guess: bool,
    since: f64,
}

/// What somebody changes on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adjust {
    Near(bool),
    Name(String),
    Service(Kind),
    /// Another value, or what a value is, or its content.
    Add(Kind),
    Kind(usize, Kind),
    Now(usize, Vec<u8>),
}

impl Gadget {
    /// With a number of its own and the numbers that the program names.
    pub fn new(number: u8, names: &[Kind], now: f64) -> Gadget {
        let who = [number, 0x5E, 0x4E, 0x50, 0x12, 0xC4];
        let sensor = match names {
            [] => Sensor::new(who, "Thermometer", Kind::Known(0x181A))
                .offer(Kind::Known(0x2A6E), &2150i16.to_le_bytes(), false)
                .offer(Kind::Known(0x2A6F), &4500u16.to_le_bytes(), false),
            [service, values @ ..] => {
                let sensor = Sensor::new(who, "Sensor", service.clone());
                values.iter().take(MANY).fold(sensor, |s, kind| s.offer(kind.clone(), b"21.5", true))
            }
        };
        Gadget { sensor, is_near: None, is_guess: names.len() > 1, since: now }
    }

    /// Another of its numbers becomes the service. The values stay as they are.
    fn turn(&mut self) {
        let s = &mut self.sensor;
        if let Some(first) = s.offers.first_mut() {
            std::mem::swap(&mut s.service, &mut first.kind);
            s.offers.rotate_left(1);
        }
    }

    /// Tries another service if nobody joins it with this one.
    pub fn go_on(&mut self, now: f64) {
        if self.sensor.is_joined {
            self.since = now;
        } else if self.is_guess && now - self.since > TRIES {
            self.since = now;
            self.turn();
        }
    }

    /// The chip did something with it. Gives what it says to that.
    pub fn hear(&mut self, did: &Did) -> Option<Ask> {
        match did {
            Did::Joined => self.sensor.joined(true),
            Did::Left(_) => self.sensor.joined(false),
            Did::Said(message) => {
                let answer = self.sensor.hear(message)?;
                return Some(Ask::Answer(self.sensor.who, answer));
            }
        }
        None
    }

    /// Changes it. If the board has joined it and has to look again what it offers, it leaves.
    pub fn change(&mut self, change: Adjust) -> Option<Ask> {
        let who = self.sensor.who;
        let s = &mut self.sensor;
        match change {
            Adjust::Now(k, now) => return s.set(k, now).map(|says| Ask::Answer(who, says)),
            Adjust::Near(is_near) => {
                self.is_near = Some(is_near);
                if is_near {
                    return None;
                }
            }
            Adjust::Name(name) => s.name = name,
            Adjust::Service(kind) => (s.service, self.is_guess) = (kind, false),
            Adjust::Add(kind) => {
                let now = kind.of_words("20").unwrap_or_else(|| b"20".to_vec());
                s.offers.push(Offer { kind, now, can_write: true, is_told: false });
                self.is_guess = false;
            }
            Adjust::Kind(k, kind) => {
                if let Some(o) = s.offers.get_mut(k) {
                    o.now = kind.of_words("20").unwrap_or_else(|| std::mem::take(&mut o.now));
                    o.kind = kind;
                }
                self.is_guess = false;
            }
        }
        s.is_joined.then_some(Ask::Drop(who))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handset::{Handset, Stage};
    use ecad_mcu::Told;

    /// A phone joins it and asks until it knows all.
    fn joined(sensor: &mut Sensor) -> Handset {
        let mut phone = Handset::default();
        phone.look();
        phone.hear(Told::Shows(sensor.shown()), 0.0);
        phone.join(sensor.who);
        phone.go_on(0.1);
        phone.hear(Told::Joined(sensor.who), 0.2);
        sensor.joined(true);
        talk(&mut phone, sensor);
        assert_eq!(phone.stage(), Some(Stage::Ready(sensor.who)));
        phone
    }

    fn talk(phone: &mut Handset, sensor: &mut Sensor) {
        for _ in 0..100 {
            let asks = phone.go_on(1.0);
            for ask in &asks {
                if let Ask::Say(message) = ask
                    && let Some(answer) = sensor.hear(message)
                {
                    phone.hear(Told::Says(answer), 1.0);
                }
            }
            if asks.is_empty() {
                return;
            }
        }
        panic!("It asks without end.");
    }

    #[test]
    fn a_thermometer_is_understood_by_every_app() {
        let mut g = Gadget::new(1, &[], 0.0);
        let mut phone = joined(&mut g.sensor);
        assert_eq!(phone.near[0].name.as_deref(), Some("Thermometer"));
        let air = phone.services.iter().find(|s| s.name() == "Weather and air").unwrap();
        let words: Vec<String> = air.values.iter().map(|v| v.words().unwrap().into()).collect();
        assert_eq!(words, ["21.50 °C", "45.00 %"]);
        // It tells what changes only to one who has asked for it.
        let new = |t: &str| Adjust::Now(0, Kind::Known(0x2A6E).of_words(t).unwrap());
        assert_eq!(g.change(new("-3.5 °C")), None);
        let at = phone.services.iter().position(|s| s.kind == g.sensor.service).unwrap();
        phone.listen(at, 0, true);
        talk(&mut phone, &mut g.sensor);
        let Some(Ask::Answer(_, says)) = g.change(new("-4")) else { panic!() };
        phone.hear(Told::Says(says), 2.0);
        assert_eq!(phone.services[at].values[0].words().unwrap(), "-4.00 °C");
    }

    #[test]
    fn it_has_what_the_program_names() {
        let names = ["4fafc201-1fb5-459e-8fcc-c5c9c331914b", "beb5483e-36e1-4688-b7f5-ea07361b26a8"];
        let names = names.map(|n| Kind::read(n).unwrap());
        let mut g = Gadget::new(1, &names, 0.0);
        assert_eq!((&g.sensor.service, &g.sensor.offers[0].kind), (&names[0], &names[1]));
        // If nobody joins it, it may be the other way round.
        g.go_on(3.0);
        assert_eq!(g.sensor.service, names[0]);
        g.go_on(7.0);
        assert_eq!((&g.sensor.service, &g.sensor.offers[0].kind), (&names[1], &names[0]));
        let mut phone = joined(&mut g.sensor);
        g.go_on(20.0);
        assert_eq!(g.sensor.service, names[1]);
        let at = phone.services.iter().position(|s| s.kind == names[1]).unwrap();
        phone.write(at, 0, b"on".to_vec());
        talk(&mut phone, &mut g.sensor);
        assert_eq!(g.sensor.offers[0].now, b"on");
        assert_eq!(g.change(Adjust::Service(names[0].clone())), Some(Ask::Drop(g.sensor.who)));
    }

    #[test]
    fn kinds_are_read_as_people_write_them() {
        assert_eq!(Kind::read("0x181A"), Some(Kind::Known(0x181A)));
        assert_eq!(Kind::read("temperature"), Some(Kind::Known(0x2A6E)));
        assert_eq!(Kind::read("0000180d-0000-1000-8000-00805f9b34fb"), Some(Kind::Known(0x180D)));
        assert_eq!(Kind::read("shed"), None);
        assert_eq!(Kind::read("beb5483e-36e1-4688-b7f5-ea07361b26a8").unwrap().to_string().len(), 36);
    }
}
