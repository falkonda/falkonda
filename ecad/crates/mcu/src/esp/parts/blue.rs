//! Bluetooth of the ESP32-C6: the part that sends and hears by itself.
//!
//! Espressif doesn't describe it. What is here was found by watching how its library uses it. A program puts plans in
//! memory, one after the other: when, on which channel, and for which link. The link says who and what, with one chain
//! of messages to send and one of buffers for what comes. When a plan is done, the program looks what became of it.

use super::super::model::Model;
use super::{HZ, Parts, Space, due, source};
use crate::central::{self, Central, GAP};
use crate::neighbour::{Neighbours, answered};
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
/// The ESP32-H2 asks for the clock with bit 27 here, and waits until that is gone.
const ASKS_CLOCK: u32 = LIST + 0x928;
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
/// In a link that looks for somebody: it has asked that one to be joined.
const ASKED: u32 = 1 << 20;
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
    /// It looks for others, and one of them shows itself, or tells more.
    Finds(Vec<u8>),
    /// It asks that one for more, or to be joined.
    Asks(Vec<u8>),
    /// It speaks to one that it has joined, and that one answers.
    Speaks(Vec<u8>),
    IsAnswered(Vec<u8>),
    Ends,
}

#[derive(Clone, Debug, Default)]
pub struct Blue {
    does: Does,
    /// When that ends, in microseconds.
    at: u64,
    plan: u32,
    /// When the message that it sends begins, until it does.
    begins: Option<u64>,
    /// It has been turned on since the program began.
    pub is_used: bool,
    /// It has looked for others since then.
    pub has_looked: bool,
    pub central: Central,
    pub(in crate::esp) neighbours: Neighbours,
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
        self.is_used = false;
        self.has_looked = false;
    }

    /// Whether it sends now, or None if its radio is off.
    pub(super) fn sends(&self) -> Option<bool> {
        match self.does {
            Does::Nothing | Does::Waits => None,
            Does::Shows(_) | Does::Answers(_) | Does::Asks(_) | Does::Speaks(_) => Some(self.begins.is_none()),
            Does::IsAsked(_) | Does::Hears(_) | Does::Finds(_) | Does::IsAnswered(_) | Does::Ends => Some(false),
        }
    }
}

impl Parts {
    pub(super) fn is_blue(&self, at: u32) -> bool {
        let is_other = (0x600A_9800..0x600A_A000).contains(&at) || (0x600A_8000..0x600A_8800).contains(&at);
        matches!(self.model(), Model::C6 | Model::H2) && !is_other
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
            ASKS_CLOCK => self.set(at, value & !(1 << 27)),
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
        let next = self.blue.begins.unwrap_or(u64::MAX).min(self.blue.at);
        let at = if matches!(self.blue.does, Does::Nothing) { u64::MAX } else { next * US };
        self.set_due(due::BLUE, at);
    }

    fn begin_plans(&mut self, now: u64, space: &mut Space) {
        self.blue.is_used = true;
        let first = self.get(FIRST) & PLACE;
        if first != 0 && matches!(self.blue.does, Does::Nothing) {
            self.take_plan(first, now / US, space);
        }
        self.plan_blue();
    }

    fn stop_plans(&mut self) {
        self.set(NOW, 0);
        self.set(NEXT, 0);
        self.hunger.is_new = true;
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
        // The plan has a number for whom it is, by which the program finds its own notes.
        let number = word(space, self.blue.plan + 32) & 0xFFFF;
        space.store(buffer + 24, 4, megahertz << 16 | number);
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
        if self.blue.begins.take_if(|b| *b * US <= now).is_some() {
            self.hunger.is_new = true;
        }
        while !matches!(self.blue.does, Does::Nothing) && self.blue.at * US <= now {
            let at = self.blue.at;
            let plan = self.blue.plan;
            self.hunger.is_new = true;
            self.blue.begins = None;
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
                        self.blue.begins = Some(at + READY);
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
                    } else if matches!(role, 5 | 7 | 8 | 12) {
                        self.blue.has_looked = true;
                        // It listens as long as the link says.
                        let until = at + u64::from(word(space, link + 44) & 0x3FFF_FFFF);
                        match self.blue.neighbours.next(channel, at + READY, until) {
                            Some((began, message)) => {
                                self.blue.at = began + central::duration(&message);
                                self.blue.does = Does::Finds(message);
                            }
                            None => (self.blue.does, self.blue.at) = (Does::Ends, until),
                        }
                    } else if role == 1 {
                        self.speaks(at + READY, link, space);
                    } else {
                        self.see_other_bluetooth();
                        let ahead = word(space, plan + 12).wrapping_sub(at as u32) as i32;
                        (self.blue.does, self.blue.at) = (Does::Ends, at + ahead.max(0) as u64);
                    }
                }
                Does::Shows(message) => {
                    match self.blue.central.hear(&message, at) {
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
                        self.blue.begins = Some(at + GAP);
                        self.blue.does = Does::Shows(message);
                    } else {
                        self.blue.does = Does::Ends;
                    }
                }
                Does::Hears(message) => {
                    self.takes(&message, at, link, space);
                    let answer = self.answer(link, space);
                    self.blue.at = at + GAP + central::duration(&answer);
                    self.blue.begins = Some(at + GAP);
                    self.blue.does = Does::Answers(answer);
                }
                Does::Answers(answer) => match self.blue.central.go_on(&answer, at) {
                    Some(message) => {
                        self.blue.at = at + GAP + central::duration(&message);
                        self.blue.does = Does::Hears(message);
                    }
                    None => self.blue.does = Does::Ends,
                },
                Does::Finds(message) => {
                    self.keep(&message, at - central::duration(&message), space);
                    let question = self.asks(&message, link, space);
                    self.blue.does = Does::Ends;
                    if let Some(question) = question {
                        self.blue.at = at + GAP + central::duration(&question);
                        self.blue.begins = Some(at + GAP);
                        self.blue.does = Does::Asks(question);
                    }
                }
                Does::Asks(question) => {
                    self.blue.does = Does::Ends;
                    if question[0] & 15 == 5 {
                        self.blue.neighbours.join(&question, at);
                        // The program looks here whether it went out, and there how much later the first talk may begin.
                        let says = word(space, link + 24) | ASKED;
                        space.store(link + 24, 4, says);
                        let chain = RAM | word(space, link) & PLACE;
                        let buffer = RAM | word(space, chain + 4) & PLACE;
                        let later = space.load(buffer + 26, 2).unwrap_or(0);
                        space.store(buffer + 14, 2, later);
                    } else if let Some(who) = question.get(8..14).and_then(|w| w.first_chunk())
                        && let Some(more) = self.blue.neighbours.more(*who)
                    {
                        self.blue.at = answered(at, &more);
                        self.blue.does = Does::Finds(more);
                    }
                }
                Does::Speaks(message) => match self.blue.neighbours.hear(word(space, link + 48), &message, at) {
                    Some(answer) => {
                        space.store(plan + 36, 4, (at + GAP + NOTICE) as u32);
                        space.store(plan + 40, 4, 1 << 11);
                        self.blue.at = answered(at, &answer);
                        self.blue.does = Does::IsAnswered(answer);
                    }
                    None => (self.blue.does, self.blue.at) = (Does::Ends, at + GAP + 40),
                },
                Does::IsAnswered(answer) => {
                    self.takes(&answer, at, link, space);
                    // It goes on while one of them has more to say, and while its time lasts.
                    let last = RAM | word(space, link) & PLACE;
                    let has_more = answer[0] >> 4 & 1 != 0 || word(space, last) & PLACE != 0;
                    let left = word(space, plan + 12).wrapping_sub(at as u32) as i32;
                    self.blue.does = Does::Ends;
                    if has_more && left > 2 * (GAP + central::duration(&[0; 253])) as i32 {
                        self.speaks(at + GAP, link, space);
                    }
                }
                Does::Ends => self.end_plan(now / US, space),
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

    /// It speaks from a moment on to one that it has joined.
    fn speaks(&mut self, begins: u64, link: u32, space: &mut Space) {
        let message = self.answer(link, space);
        self.blue.at = begins + central::duration(&message);
        self.blue.begins = Some(begins);
        self.blue.does = Does::Speaks(message);
    }

    /// A message of the one it is joined with has just ended.
    fn takes(&mut self, message: &[u8], at: u64, link: u32, space: &mut Space) {
        let head = message[0];
        space.store(link + 24, 4, at as u32);
        let marks = word(space, link + 20);
        // What it sent has come.
        if (head >> 2 & 1 != 0) != (marks & SENT_ODD != 0) {
            Self::mark(link, SENT_ODD, marks & SENT_ODD == 0, space);
            let went = if marks & EMPTY != 0 { EMPTY } else { UNSENT };
            Self::mark(link, went, false, space);
        }
        let is_new = (head >> 3 & 1 != 0) == (marks & WAITS_ODD != 0);
        let began = at - central::duration(message);
        if is_new && (self.keep(message, began, space) || message[1] == 0) {
            Self::mark(link, WAITS_ODD, marks & WAITS_ODD == 0, space);
        }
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

    /// What it asks one who shows itself. The program has prepared a message, and the chip puts both addresses in it.
    fn asks(&mut self, message: &[u8], link: u32, space: &mut Space) -> Option<Vec<u8>> {
        let place = word(space, link) & PLACE;
        if place == 0 {
            return None;
        }
        let mut question = message_at(place, space);
        let who = message.get(2..8)?;
        let is_fit = match question[0] & 15 {
            3 => matches!(message[0] & 15, 0 | 6),
            5 => message[0] & 15 == 0 && space.read(link + 52, 6) == who,
            _ => false,
        };
        if !is_fit || question.len() < 14 {
            return None;
        }
        let (own, is_random) = self.own_address(link, space);
        question[0] = question[0] & 0x3F | u8::from(is_random) << 6 | (message[0] >> 6 & 1) << 7;
        let rest = question.len() - 12;
        Some([&question[..2], &own, who, &question[2..rest]].concat())
    }

    /// Its own address, and whether it was drawn.
    fn own_address(&mut self, link: u32, space: &mut Space) -> ([u8; 6], bool) {
        let is_random = word(space, link + 36) >> 24 & 1 != 0;
        let from = if is_random { LIST + 0x814 } else { LIST + 0x80C };
        let own = u64::from(self.get(from)) | u64::from(self.get(from + 4)) << 32;
        let mut out = [0; 6];
        out.copy_from_slice(&own.to_le_bytes()[..6]);
        (out, is_random)
    }

    /// The chip itself puts its address in what it shows.
    fn shows(&mut self, place: u32, link: u32, space: &mut Space) -> Vec<u8> {
        let mut message = message_at(place, space);
        let size = message.len().saturating_sub(6).max(2);
        let (own, is_random) = self.own_address(link, space);
        message[0] = message[0] & !0x40 | u8::from(is_random) << 6;
        [&message[..2], &own, &message[2..size]].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::memory::Memory;
    use super::super::super::model;
    use super::*;
    use crate::central::{Ask, Shown, Told};
    use crate::neighbour::Did;
    use std::sync::Arc;

    const OWN: [u8; 6] = [1, 2, 3, 4, 5, 6];
    /// Where the test keeps things, below the places of the chip.
    const PLAN: u32 = 0x1000;
    const LINK: u32 = 0x1100;
    const PLACES: u32 = 0x1200;
    const TEXT: u32 = 0x2000;

    struct Bench {
        parts: Parts,
        space: Space,
        us: u64,
    }

    impl Bench {
        fn new() -> Bench {
            let mut parts = Parts::new(Arc::new([]), None);
            let mut space = Space::new(model::C6, Arc::new([]), Memory::new(0, 0));
            parts.set(LIST + 0x80C, u32::from_le_bytes([1, 2, 3, 4]));
            parts.set(LIST + 0x810, u32::from_le_bytes([5, 6, 0, 0]));
            parts.set(ENABLED, DONE);
            // Four buffers, one after the other.
            for k in 0..4 {
                let place = PLACES + 0x100 + k * 16;
                Self::put(&mut space, place, &[if k < 3 { place + 16 } else { 0 }, TEXT + 0x1000 + k * 0x200]);
            }
            Self::put(&mut space, LINK + 8, &[PLACES + 0x100]);
            Self::put(&mut space, LINK + 20, &[FREE]);
            Bench { parts, space, us: 0 }
        }

        fn put(space: &mut Space, at: u32, words: &[u32]) {
            for (k, w) in (0u32..).zip(words) {
                space.store(RAM | at + 4 * k, 4, *w);
            }
        }

        fn word(&mut self, at: u32) -> u32 {
            word(&mut self.space, RAM | at)
        }

        /// Something to send, at one of the places.
        fn text(&mut self, k: u32, next: u32, head: u8, size: u8, content: &[u8]) {
            Self::put(&mut self.space, PLACES + k * 16, &[next, TEXT + k * 0x200]);
            self.space.write(RAM | TEXT + k * 0x200 + 16, &[&[head, size][..], content].concat());
        }

        /// Carries out one plan.
        fn plan(&mut self, role: u32, megahertz: u32, start: u64, window: u32) {
            Self::put(&mut self.space, PLAN, &[0, role << 20 | LINK, start as u32, 0, 0, megahertz << 8, 0, window]);
            self.parts.write_blue(CLEARS, DONE, self.us * US, &mut self.space);
            self.parts.write_blue(FIRST, PLAN, self.us * US, &mut self.space);
            self.parts.write_blue(START, 1, self.us * US, &mut self.space);
            while !matches!(self.parts.blue.does, Does::Nothing) {
                self.us += 1;
                self.parts.blue_moves(self.us * US, &mut self.space);
                assert!(self.us < start + 100_000);
            }
            assert_eq!(self.parts.get(EVENTS), DONE);
        }

        fn kept(&mut self, k: u32) -> Vec<u8> {
            let at = RAM | TEXT + 0x1000 + k * 0x200 + 28;
            let size = self.space.load(at + 1, 1).unwrap() as usize;
            self.space.read(at, size + 2)
        }

        /// It shows itself, and is asked for more or to be joined.
        fn shows(&mut self, start: u64) {
            Self::put(&mut self.space, LINK, &[PLACES]);
            self.text(0, PLACES + 16, 0, 9, &[2, 1, 6]);
            self.text(1, 0, 4, 8, &[1, 9]);
            self.plan(6, 24, start, 0);
        }
    }

    #[test]
    fn it_shows_itself_and_tells_more_when_it_is_asked() {
        let mut b = Bench::new();
        b.parts.blue.central.ask(Ask::Look(true));
        b.shows(100);
        let told = b.parts.blue.central.take_told();
        let [Told::Shows(shown)] = &told[..] else { panic!("{told:?}") };
        assert_eq!((shown.who, shown.is_open, shown.is_random), (OWN, true, false));
        assert_eq!((&shown.says[..], &shown.adds[..]), (&[2, 1, 6][..], &[1, 9][..]));
        // The question lies in the first buffer, with its beginning: 40 µs until the radio is ready, 19 bytes, and the gap.
        assert_eq!(b.kept(0)[..2], [0x43, 12]);
        assert_eq!(b.word(TEXT + 0x1000 + 16), 100 + 40 + 19 * 8 + 150 + 44);
        // It went on for the question of 22 bytes, another gap and the answer.
        assert_eq!(b.us, 100 + 40 + 19 * 8 + 150 + 22 * 8 + 150 + 18 * 8 + 150 + 40);
    }

    #[test]
    fn it_is_joined_and_talks() {
        let mut b = Bench::new();
        b.parts.blue.central.ask(Ask::Join(OWN));
        b.shows(100);
        let wish = b.kept(0);
        assert_eq!((wish[0] & 15, wish[1]), (5, 34));
        assert_eq!(b.parts.blue.central.take_told(), [Told::Joined(OWN)]);
        // The first talk comes on the first channel that the wish names, in a window of 2.5 ms.
        let access = u32::from_le_bytes(wish[14..18].try_into().unwrap());
        Bench::put(&mut b.space, LINK + 48, &[access]);
        Bench::put(&mut b.space, LINK, &[PLACES + 0x40]);
        Bench::put(&mut b.space, PLACES + 0x40, &[PLACES + 0x20]);
        b.text(2, PLACES + 0x30, 3, 1, &[0x12]);
        b.text(3, 0, 2, 7, &[3, 0, 4, 0, 7, 8, 9]);
        let first = b.us + 1250 + 6 * 1250;
        let mhz = 2 * (u32::from(wish[35] & 31) + 1);
        b.parts.blue.central.ask(Ask::Say(vec![1, 0, 4, 0, 0x55]));
        b.plan(2, mhz, first, 2500 * 16);
        // It has sent both, in one talk, and heard two messages.
        assert_eq!(b.parts.blue.central.take_told(), [Told::Says(vec![3, 0, 4, 0, 7, 8, 9])]);
        assert_eq!(b.word(PLAN + 40), 1 << 11);
        let heard: Vec<Vec<u8>> = (1..3).map(|k| b.kept(k)).collect();
        assert_eq!((heard[0][0] & 3, heard[0][2]), (3, 0x0C));
        assert_eq!((heard[1][0] & 3, &heard[1][2..]), (2, &[1, 0, 4, 0, 0x55][..]));
        // Nothing comes on another channel.
        let next = first + 30_000;
        b.plan(2, 2, next, 2500 * 16);
        assert_eq!(b.word(PLAN + 40), 0);
    }

    #[test]
    fn it_finds_another_one_joins_it_and_speaks_first() {
        const WHO: [u8; 6] = [9, 8, 7, 6, 5, 0xC4];
        let mut b = Bench::new();
        let shown = Shown { who: WHO, is_random: true, is_open: true, says: vec![2, 1, 6], adds: vec![] };
        b.parts.blue.neighbours.shown = vec![shown];
        // What it asks lies there without the addresses. The access number is 0x55667788, and the first talk is 7 units
        // later than the message says.
        let wish = [0x88, 0x77, 0x66, 0x55, 1, 2, 3, 2, 6, 0, 24, 0, 0, 0, 200, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0x1F, 5];
        b.text(0, 0, 5, 34, &wish);
        b.space.store(RAM | TEXT + 26, 2, 7);
        Bench::put(&mut b.space, LINK, &[PLACES]);
        Bench::put(&mut b.space, LINK + 44, &[200_000]);
        b.space.write(RAM | LINK + 52, &WHO);
        b.plan(7, 24, 100, 0);
        assert_eq!(b.kept(0), [&[0x40, 9][..], &WHO, &[2, 1, 6]].concat());
        assert_eq!(b.parts.blue.neighbours.take_did(), [(WHO, Did::Joined)]);
        assert_eq!((b.word(LINK + 24) & ASKED, b.word(TEXT + 12) >> 16), (ASKED, 7));
        // It speaks 40 µs after the beginning, and the other one answers.
        b.parts.blue.neighbours.answer(WHO, &[1, 0, 4, 0, 0x55]);
        Bench::put(&mut b.space, LINK + 48, &[0x5566_7788]);
        Bench::put(&mut b.space, LINK, &[PLACES + 0x10]);
        Bench::put(&mut b.space, PLACES + 0x10, &[PLACES + 0x20]);
        b.text(2, 0, 2, 7, &[3, 0, 4, 0, 7, 8, 9]);
        let first = b.us + 1250;
        b.plan(1, 2, first, 0);
        assert_eq!(b.parts.blue.neighbours.take_did(), [(WHO, Did::Said(vec![3, 0, 4, 0, 7, 8, 9]))]);
        assert_eq!((b.kept(1)[0] & 3, &b.kept(1)[2..]), (2, &[1, 0, 4, 0, 0x55][..]));
        assert_eq!(b.us, first + 40 + 17 * 8 + 150 + 15 * 8);
        assert_eq!(b.word(PLAN + 40), 1 << 11);
    }
}
