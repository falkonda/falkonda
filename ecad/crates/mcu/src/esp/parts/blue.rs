//! Bluetooth of the ESP32-C6: the part that sends and hears by itself.
//!
//! Espressif doesn't describe it. What is here was found by watching how its library uses it. A program puts plans in
//! memory, one after the other: when, on which channel, and for which link. The link says who and what, with one chain
//! of messages to send and one of buffers for what comes. When a plan is done, the program looks what became of it.

use super::{HZ, Parts, Space, due, source};
use crate::central::{self, Central, GAP};
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};

const LIST: u32 = 0x600A_1000;
const STOP: u32 = LIST + 0x2C;
const START: u32 = LIST + 0x28;
const ENABLED: u32 = LIST + 0x304;
const CLEARS: u32 = LIST + 0x308;
const EVENTS: u32 = LIST + 0x30C;
const MORE_ENABLED: u32 = LIST + 0x314;
const MORE_CLEARS: u32 = LIST + 0x318;
const MORE_EVENTS: u32 = LIST + 0x31C;
const FIRST: u32 = LIST + 0x8FC;
/// The plan at which it is. Bit 31 as long as there is one, bit 29 as soon as it has begun.
const NOW: u32 = LIST + 0x900;
const NEXT: u32 = LIST + 0x904;
/// The program keeps the next plan from beginning.
const LOCK: u32 = LIST + 0x90C;
const CLOCK: u32 = LIST + 0x924;
const SENDS: u32 = LIST + 0x960;
const HEARS: u32 = LIST + 0x964;
const SECRET: u32 = 0x600A_9400;

/// Microseconds until the radio works after it has been turned on, and from the beginning of a message to the moment
/// that the chip writes down for it: when it knows for whom it is.
const READY: u64 = 40;
const NOTICE: u64 = 44;
const DONE: u32 = 1 << 28;
const US: u64 = HZ / 1_000_000;
const RAM: u32 = 0x4080_0000;
/// Addresses in plans have so many bits.
const PLACE: u32 = 0xF_FFFF;
/// In a link: the message to send isn't there yet, and the buffer is still free.
const UNSENT: u32 = 1 << 26;
const FREE: u32 = 1 << 27;
/// In a link, where the program leaves room: the numbers of what it sends and waits for, and whether something
/// without content is on its way.
const SENT_ODD: u32 = 1 << 24;
const WAITS_ODD: u32 = 1 << 25;
const EMPTY: u32 = 1 << 23;

#[derive(Clone, Debug, Default)]
enum Does {
    #[default]
    Nothing,
    /// For the beginning of the plan.
    Waits,
    /// It shows itself, or answers one who asked for more.
    Shows(Vec<u8>),
    /// Somebody asks it something there.
    IsAsked(Vec<u8>),
    /// The one it is joined with speaks.
    Hears(Vec<u8>),
    Answers(Vec<u8>),
    Ends,
}

#[derive(Clone, Debug, Default)]
pub struct Blue {
    does: Does,
    /// When that ends, in microseconds.
    at: u64,
    plan: u32,
    pub central: Central,
}

/// A message to send, by the place that a chain has for it.
fn message_at(at: u32, space: &mut Space) -> Vec<u8> {
    let buffer = RAM | word(space, (RAM | at & PLACE) + 4) & PLACE;
    let size = space.load(buffer + 17, 1).unwrap_or(0) as usize;
    space.read(buffer + 16, size + 2)
}

fn word(space: &mut Space, at: u32) -> u32 {
    space.load(at, 4).unwrap_or(0)
}

impl Blue {
    /// The chip begins anew. Those around it notice only that it went silent.
    pub(super) fn stop(&mut self) {
        self.does = Does::Nothing;
    }
}

impl Parts {
    pub(super) fn is_blue(&self, at: u32) -> bool {
        !(0x600A_9800..0x600A_A000).contains(&at) && !(0x600A_8000..0x600A_8800).contains(&at)
    }

    pub(super) fn read_blue(&mut self, at: u32, now: u64) -> u32 {
        match at {
            CLOCK => (now / US) as u32,
            _ => self.get(at),
        }
    }

    pub(super) fn write_blue(&mut self, at: u32, value: u32, now: u64, space: &mut Space) {
        self.set(at, value);
        match at {
            CLEARS => self.set(EVENTS, self.get(EVENTS) & !value),
            MORE_CLEARS => self.set(MORE_EVENTS, self.get(MORE_EVENTS) & !value),
            START if value & 1 != 0 => self.begin_plans(now, space),
            STOP if value & 1 != 0 => self.stop_plans(),
            // One block is hidden: the key, where it comes from, and where it goes to.
            _ if at == SECRET + 4 && value & 1 != 0 => {
                let key: Vec<u8> = (0..4).flat_map(|k| self.get(SECRET + 0x10 + k * 4).to_le_bytes()).collect();
                let mut block = GenericArray::clone_from_slice(&space.read(self.get(SECRET + 0x20), 16));
                aes::Aes128::new(GenericArray::from_slice(&key)).encrypt_block(&mut block);
                space.write(self.get(SECRET + 0x24), &block);
                self.set(SECRET + 0xC4, 1);
            }
            _ => {}
        }
        if matches!(at, CLEARS | MORE_CLEARS | ENABLED | MORE_ENABLED) {
            self.tell_blue();
        }
    }

    fn tell_blue(&mut self) {
        let is_told = self.get(EVENTS) & self.get(ENABLED) | self.get(MORE_EVENTS) & self.get(MORE_ENABLED) != 0;
        self.raise(source::BLUE, is_told);
    }

    fn plan_blue(&mut self) {
        let at = if matches!(self.blue.does, Does::Nothing) { u64::MAX } else { self.blue.at * US };
        self.set_due(due::BLUE, at);
    }

    fn begin_plans(&mut self, now: u64, space: &mut Space) {
        let first = self.get(FIRST) & PLACE;
        if first != 0 && matches!(self.blue.does, Does::Nothing) {
            self.take_plan(first, now / US, space);
        }
        self.plan_blue();
    }

    fn stop_plans(&mut self) {
        self.set(NOW, 0);
        self.set(NEXT, 0);
        self.blue.does = Does::Nothing;
        self.plan_blue();
    }

    /// Goes to a plan, and waits for its beginning.
    fn take_plan(&mut self, plan: u32, now: u64, space: &mut Space) {
        self.set(NOW, 1 << 31 | plan);
        self.set(NEXT, plan);
        self.blue.plan = RAM | plan;
        // The clock of the program has only 32 bits.
        let ahead = word(space, self.blue.plan + 8).wrapping_sub(now as u32) as i32;
        self.blue.does = Does::Waits;
        self.blue.at = now.saturating_add_signed(ahead.into());
    }

    fn link(&self, space: &mut Space) -> u32 {
        RAM | word(space, self.blue.plan + 4) & PLACE
    }

    /// Whether a bit of a link is on, and how it is changed.
    fn mark(link: u32, bit: u32, is_on: bool, space: &mut Space) {
        let old = word(space, link + 20);
        space.store(link + 20, 4, if is_on { old | bit } else { old & !bit });
    }

    /// The next of a chain, of which a link keeps the place in one of its words.
    fn go_along(place: u32, space: &mut Space) -> bool {
        let old = word(space, place);
        let next = word(space, RAM | old & PLACE) & PLACE;
        if next != 0 {
            space.store(place, 4, old & !PLACE | next);
        }
        next != 0
    }

    /// Puts a message that began at a moment in the next buffer. Gives false if there is none.
    fn keep(&mut self, message: &[u8], began: u64, space: &mut Space) -> bool {
        let link = self.link(space);
        if word(space, link + 20) & FREE == 0 {
            if !Self::go_along(link + 8, space) {
                return false;
            }
            Self::mark(link, FREE, true, space);
        }
        let place = RAM | word(space, link + 8) & PLACE;
        let buffer = RAM | word(space, place + 4) & PLACE;
        let megahertz = word(space, self.blue.plan + 20) >> 8 & 127;
        // How strong, with nothing wrong. The program knows how much later the chip notices the beginning.
        space.store(buffer + 12, 4, u32::from(-50i8 as u8) << 24);
        space.store(buffer + 16, 4, (began + NOTICE) as u32);
        space.store(buffer + 20, 4, PLACE);
        space.store(buffer + 24, 4, megahertz << 16);
        space.write(buffer + 28, message);
        if message.get(1).is_some_and(|size| *size > 0) {
            Self::mark(link, FREE, false, space);
        }
        true
    }

    fn end_plan(&mut self, now: u64, space: &mut Space) {
        self.set(EVENTS, self.get(EVENTS) | DONE);
        let next = word(space, self.blue.plan) & PLACE;
        if next == 0 {
            self.stop_plans();
        } else {
            self.take_plan(next, now, space);
        }
        self.tell_blue();
    }

    pub(super) fn blue_moves(&mut self, now: u64, space: &mut Space) {
        while !matches!(self.blue.does, Does::Nothing) && self.blue.at * US <= now {
            let at = self.blue.at;
            let plan = self.blue.plan;
            if std::env::var("DBG").is_ok() { eprintln!("{at} {plan:x} {:02x?}", self.blue.does); }
            let megahertz = (word(space, plan + 20) >> 8 & 127) as u8;
            let channel = central::channel(megahertz);
            let link = self.link(space);
            match std::mem::take(&mut self.blue.does) {
                Does::Nothing => {}
                Does::Waits if self.get(LOCK) >> 31 != 0 => {
                    self.blue.does = Does::Waits;
                    self.blue.at = now / US + 2;
                }
                Does::Waits => {
                    let late = (now / US).saturating_sub(at);
                    self.set(NOW, 5 << 29 | plan & PLACE);
                    let next = word(space, plan) & PLACE;
                    self.set(NEXT, next);
                    self.hunger.is_new = true;
                    space.store(plan + 40, 4, 0);
                    let role = word(space, plan + 4) >> 20 & 15;
                    if late > 60 {
                        // Too late for it.
                        space.store(plan + 40, 4, 1 << 30);
                        self.blue.does = Does::Ends;
                    } else if role == 6 {
                        let first = word(space, link);
                        let message = self.shows(first, link, space);
                        self.blue.at = at + READY + central::duration(&message);
                        self.blue.does = Does::Shows(message);
                    } else if role == 2 {
                        let wide = word(space, plan + 28);
                        let from = at + READY;
                        let until = from + u64::from((wide & 0xFFFF) * ((wide >> 16) + 1) / 16);
                        let access = word(space, link + 48);
                        match self.blue.central.speak(access, channel, from, until) {
                            Some((began, message)) => {
                                space.store(plan + 36, 4, (began + NOTICE) as u32);
                                space.store(plan + 40, 4, 1 << 11);
                                self.blue.at = began + central::duration(&message);
                                self.blue.does = Does::Hears(message);
                            }
                            None => (self.blue.does, self.blue.at) = (Does::Ends, until),
                        }
                    } else {
                        eprintln!("role {role} {:08x?}", space.read(plan, 64));
                        let ahead = word(space, plan + 12).wrapping_sub(at as u32) as i32;
                        (self.blue.does, self.blue.at) = (Does::Ends, at + ahead.max(0) as u64);
                    }
                }
                Does::Shows(message) => {
                    match self.blue.central.hear(&message, channel, at) {
                        Some(question) => {
                            self.blue.at = at + GAP + central::duration(&question);
                            self.blue.does = Does::IsAsked(question);
                        }
                        // It listens a moment whether somebody answers.
                        None => (self.blue.does, self.blue.at) = (Does::Ends, at + GAP + 40),
                    }
                }
                Does::IsAsked(question) => {
                    let is_kept = self.keep(&question, at - central::duration(&question), space);
                    if question[0] & 15 == 3 && is_kept {
                        let first = RAM | word(space, link) & PLACE;
                        let next = word(space, first);
                        let message = self.shows(next, link, space);
                        self.blue.at = at + GAP + central::duration(&message);
                        self.blue.does = Does::Shows(message);
                    } else {
                        self.blue.does = Does::Ends;
                    }
                }
                Does::Hears(message) => {
                    let head = message[0];
                    space.store(link + 24, 4, at as u32);
                    let marks = word(space, link + 20);
                    // What it sent has come.
                    if (head >> 2 & 1 != 0) != (marks & SENT_ODD != 0) {
                        Self::mark(link, SENT_ODD, marks & SENT_ODD == 0, space);
                        if marks & EMPTY != 0 {
                            Self::mark(link, EMPTY, false, space);
                        } else {
                            Self::mark(link, UNSENT, false, space);
                        }
                    }
                    let is_new = (head >> 3 & 1 != 0) == (marks & WAITS_ODD != 0);
                    let began = at - central::duration(&message);
                    if is_new && (self.keep(&message, began, space) || message[1] == 0) {
                        Self::mark(link, WAITS_ODD, marks & WAITS_ODD == 0, space);
                    }
                    let answer = self.answer(link, space);
                    self.blue.at = at + GAP + central::duration(&answer);
                    self.blue.does = Does::Answers(answer);
                }
                Does::Answers(answer) => match self.blue.central.go_on(&answer, at) {
                    Some(message) => {
                        self.blue.at = at + GAP + central::duration(&message);
                        self.blue.does = Does::Hears(message);
                    }
                    None => self.blue.does = Does::Ends,
                },
                Does::Ends => {
                    self.hunger.is_new = true;
                    self.end_plan(now / US, space);
                }
            }
        }
        // The program may look what is on its way, and where the next goes.
        if self.get(NOW) >> 29 & 1 != 0 {
            let link = self.link(space);
            let marks = word(space, link + 20);
            self.set(SENDS, word(space, link) & PLACE | (marks >> 26 & 1) << 20);
            self.set(HEARS, word(space, link + 8) & PLACE | (marks >> 27 & 1) << 20);
        }
        self.plan_blue();
    }

    /// What it says to the one it is joined with.
    fn answer(&mut self, link: u32, space: &mut Space) -> Vec<u8> {
        let marks = word(space, link + 20);
        let has_more = marks & EMPTY == 0 && (marks & UNSENT != 0 || Self::go_along(link, space));
        let numbers = u8::from(marks & WAITS_ODD != 0) << 2 | u8::from(marks & SENT_ODD != 0) << 3;
        if !has_more {
            Self::mark(link, EMPTY, true, space);
            return vec![1 | numbers, 0];
        }
        Self::mark(link, UNSENT, true, space);
        let place = word(space, link);
        let mut message = message_at(place, space);
        let is_last = word(space, RAM | place & PLACE) & PLACE == 0;
        message[0] = message[0] & 3 | numbers | u8::from(!is_last) << 4;
        message
    }

    /// The chip itself puts its address in what it shows.
    fn shows(&mut self, place: u32, link: u32, space: &mut Space) -> Vec<u8> {
        let mut message = message_at(place, space);
        let size = message.len().saturating_sub(6).max(2);
        let is_random = word(space, link + 36) >> 24 & 1;
        let from = if is_random != 0 { LIST + 0x814 } else { LIST + 0x80C };
        let own = u64::from(self.get(from)) | u64::from(self.get(from + 4)) << 32;
        message[0] = message[0] & !0x40 | (is_random as u8) << 6;
        [&message[..2], &own.to_le_bytes()[..6], &message[2..size]].concat()
    }
}
