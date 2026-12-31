//! Something near a board that it can find and join over Bluetooth, such as a thermometer: it shows itself, and offers
//! values that a program reads, writes, or is told about.

use crate::handset::Kind;
use ecad_mcu::{Address, Shown};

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
