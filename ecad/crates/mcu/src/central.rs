//! Somebody near a chip who talks to it over Bluetooth, as a phone does. This is the quick half: who sends when, on
//! which channel, and what is said again. What the messages mean is up to those who use it.
//!
//! Times are microseconds of the chip. One bit takes one of them.

use std::collections::VecDeque;

pub type Address = [u8; 6];

/// Where everybody hears who is there, and what a message begins with there.
pub(crate) const OPEN_ACCESS: u32 = 0x8E89_BED6;
/// Between the end of a message and its answer.
pub(crate) const GAP: u64 = 150;
/// The longest message that it takes.
const LONGEST: usize = 251;
/// Who it is. It drew this address, as phones do.
const OWN: Address = [0x5E, 0x31, 0x07, 0xA2, 0x44, 0xC9];
/// Between two talks: 30 ms, in steps of 1.25 ms.
const INTERVAL: u16 = 24;
/// It gives up after four seconds without an answer, in steps of 10 ms.
const PATIENCE: u16 = 400;

/// How long a message is on its way, with all that is around it.
pub(crate) fn duration(message: &[u8]) -> u64 {
    // What begins it, for whom it is, and a sum at its end.
    (1 + 4 + message.len() as u64 + 3) * 8
}

/// The channel at so many megahertz above the first one, 2402 MHz.
pub(crate) fn channel(megahertz: u8) -> u8 {
    match megahertz {
        0 => 37,
        24 => 38,
        78 => 39,
        m if m < 24 => m / 2 - 1,
        m => m / 2 - 2,
    }
}

/// Somebody who shows itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub who: Address,
    /// It drew its address instead of having it from its maker.
    pub is_random: bool,
    /// Others can join it.
    pub is_open: bool,
    /// What it says about itself, and what it adds when it is asked.
    pub says: Vec<u8>,
    pub adds: Vec<u8>,
}

/// What comes from the chip.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Shows(Shown),
    Joined(Address),
    /// It isn't joined any more, and why, by the number of the standard.
    Gone(u8),
    /// A whole message: how long, for which channel, and what.
    Says(Vec<u8>),
}

/// What it is asked to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// To look around, or to stop it.
    Look(bool),
    Join(Address),
    Leave,
    Say(Vec<u8>),
}

#[derive(Clone, Debug)]
struct Link {
    who: Address,
    access: u32,
    /// The next moment at which it speaks, with its number.
    anchor: u64,
    count: u16,
    /// The channel of that moment.
    channel: u8,
    interval: u16,
    patience: u16,
    /// Another interval from a moment on: its number, when it begins after it, how long, and the patience.
    change: Option<(u16, u16, u16, u16)>,
    /// The numbers of what it sends and of what it waits for.
    sends: bool,
    waits: bool,
    /// What is on its way until the chip says that it came.
    going: Option<(u8, Vec<u8>)>,
    queue: VecDeque<(u8, Vec<u8>)>,
    /// What it still asks about the way to talk. It waits for the answer to each.
    questions: VecDeque<Vec<u8>>,
    is_waiting: bool,
    /// The longest piece that the chip takes.
    longest: usize,
    /// The message that is coming in pieces.
    came: Vec<u8>,
    heard: u64,
    is_leaving: bool,
}

/// How it hops from channel to channel.
const HOP: u8 = 7;

impl Link {
    fn next(&mut self) {
        self.anchor += u64::from(self.interval) * 1250;
        self.count = self.count.wrapping_add(1);
        self.channel = (self.channel + HOP) % 37;
        if let Some((_, offset, interval, patience)) = self.change.take_if(|c| c.0 == self.count) {
            self.anchor += u64::from(offset) * 1250 + 400;
            (self.interval, self.patience) = (interval, patience);
        }
    }

    fn ask_next(&mut self) {
        if !self.is_waiting
            && let Some(question) = self.questions.pop_front()
        {
            self.is_waiting = true;
            self.queue.push_back((3, question));
        }
    }

    /// What it says now.
    fn speak(&mut self) -> Vec<u8> {
        if self.going.is_none() {
            self.going = self.queue.pop_front();
        }
        let (kind, bytes) = self.going.as_ref().map_or((1, &[][..]), |(k, b)| (*k, &b[..]));
        let head = kind | u8::from(self.waits) << 2 | u8::from(self.sends) << 3 | u8::from(!self.queue.is_empty()) << 4;
        [&[head, bytes.len() as u8], bytes].concat()
    }

    /// Changes the interval a few talks from now, as the chip asked for it.
    fn change_to(&mut self, interval: u16, rest: u16, patience: u16) {
        if self.change.is_some() || !(6..=3200).contains(&interval) {
            return;
        }
        let at = self.count.wrapping_add(8);
        self.change = Some((at, 0, interval, patience));
        let words = [0, interval, rest, patience, at];
        let bytes = [0, 2].into_iter().chain(words.iter().flat_map(|w| w.to_le_bytes())).collect();
        self.queue.push_back((3, bytes));
    }

    /// Something about the way to talk.
    fn hear_control(&mut self, b: &[u8]) {
        let word = |k: usize| b.get(k..k + 2).map_or(0, |w| u16::from_le_bytes([w[0], w[1]]));
        /// Hidden talk, asking for other times, longer messages.
        const CAN: [u8; 8] = [0b0010_1110, 0, 0, 0, 0, 0, 0, 0];
        const LONG: [u8; 8] = [LONGEST as u8, 0, 0x48, 0x08, LONGEST as u8, 0, 0x48, 0x08];
        let answer = match b[0] {
            // The answers to what it asked: who made it, what it can, how long messages may be, and "I don't know that".
            0x0C | 0x09 | 0x15 | 0x07 | 0x0D | 0x11 if self.is_waiting => {
                if b[0] == 0x15 {
                    self.longest = usize::from(word(1)).clamp(27, LONGEST);
                }
                self.is_waiting = false;
                self.ask_next();
                return;
            }
            0x14 => {
                self.longest = usize::from(word(1)).clamp(27, LONGEST);
                [&[0x15][..], &LONG].concat()
            }
            0x0E => [&[0x09][..], &CAN].concat(),
            0x0C => vec![0x0C, 9, 0xFF, 0xFF, 0, 0],
            0x0F => return self.change_to(word(3), word(5), word(7)),
            0x12 => vec![0x13],
            // It stays with the usual speed.
            0x16 => vec![0x18, 0, 0, 0, 0],
            0x07 | 0x0D | 0x11 | 0x13 | 0x09 | 0x15 => return,
            other => vec![0x07, other],
        };
        self.queue.push_back((3, answer));
    }
}

/// The one who is near.
#[derive(Clone, Debug, Default)]
pub struct Central {
    is_looking: bool,
    wants: Option<Address>,
    link: Option<Link>,
    told: Vec<Told>,
    /// Those whom it asked for more, and when.
    asked: Vec<(Address, u64)>,
    /// How many times it joined somebody.
    count: u32,
}

impl Central {
    pub fn ask(&mut self, ask: Ask) {
        match ask {
            Ask::Look(is_looking) => {
                self.is_looking = is_looking;
                self.asked.clear();
            }
            Ask::Join(who) => self.wants = Some(who),
            Ask::Leave => {
                self.wants = None;
                if let Some(link) = &mut self.link {
                    link.is_leaving = true;
                    link.queue.push_back((3, vec![0x02, 0x13]));
                }
            }
            Ask::Say(message) => {
                let Some(link) = &mut self.link else { return };
                for (k, piece) in message.chunks(link.longest).enumerate() {
                    link.queue.push_back((if k == 0 { 2 } else { 1 }, piece.to_vec()));
                }
            }
        }
    }

    pub fn take_told(&mut self) -> Vec<Told> {
        std::mem::take(&mut self.told)
    }

    /// Whether anybody would notice what a chip says.
    pub fn is_there(&self) -> bool {
        self.is_looking || self.wants.is_some() || self.link.is_some()
    }

    fn end(&mut self, why: u8) {
        if self.link.take().is_some() {
            self.told.push(Told::Gone(why));
        }
    }

    /// Gives up a link that went silent.
    pub fn look(&mut self, now: u64) {
        if self.link.as_ref().is_some_and(|l| now > l.heard + u64::from(l.patience) * 10_000) {
            self.end(0x08);
        }
    }

    /// Hears a message where all hear, which ended just now, and may answer after the usual gap.
    pub(crate) fn hear(&mut self, message: &[u8], channel: u8, ends: u64) -> Option<Vec<u8>> {
        let [head, _, rest @ ..] = message else { return None };
        let who: Address = *rest.first_chunk()?;
        let is_random = head & 0x40 != 0;
        let body = &rest[6..];
        let kind = head & 15;
        if kind == 4 {
            if let Some(Told::Shows(shown)) = self.told.iter_mut().rev().find(|t| matches!(t, Told::Shows(s) if s.who == who)) {
                shown.adds = body.to_vec();
            }
            return None;
        }
        // One that others can join, one that is only there, one that gives more when it is asked.
        if !matches!(kind, 0 | 2 | 6) {
            return None;
        }
        if kind == 0 && self.link.is_none() && self.wants == Some(who) {
            self.wants = None;
            return Some(self.join(who, is_random, channel, ends));
        }
        if !self.is_looking {
            return None;
        }
        if !self.asked.iter().any(|a| a.0 == who && ends < a.1 + 500_000) {
            self.asked.retain(|a| a.0 != who);
            self.asked.push((who, ends));
            let shown = Shown { who, is_random, is_open: kind == 0, says: body.to_vec(), adds: Vec::new() };
            self.told.push(Told::Shows(shown));
            if kind != 2 {
                return Some([&[0x43 | u8::from(is_random) << 7, 12][..], &OWN, &who].concat());
            }
        }
        None
    }

    /// Asks somebody to be joined with it.
    fn join(&mut self, who: Address, is_random: bool, _channel: u8, ends: u64) -> Vec<u8> {
        self.count += 1;
        let access = 0x5065_4B2A ^ self.count.wrapping_mul(0x0101_0204);
        let mut out = [&[0x45 | u8::from(is_random) << 7, 34][..], &OWN, &who, &access.to_le_bytes()].concat();
        let start = 0x0053_1C97_u32.to_le_bytes();
        const LATER: u16 = 6;
        out.extend(&start[..3]);
        out.push(2);
        for word in [LATER, INTERVAL, 0, PATIENCE] {
            out.extend(word.to_le_bytes());
        }
        out.extend([0xFF, 0xFF, 0xFF, 0xFF, 0x1F, HOP | 1 << 5]);
        let ends = ends + GAP + duration(&out);
        let questions = [&[0x0C, 9, 0xFF, 0xFF, 0, 0][..], &[0x08, 0b0010_1110, 0, 0, 0, 0, 0, 0, 0], &[0x14, LONGEST as u8, 0, 0x48, 0x08, LONGEST as u8, 0, 0x48, 0x08]];
        let mut link = Link {
            who,
            access,
            anchor: ends + 1250 + u64::from(LATER) * 1250 + 600,
            count: 0,
            channel: HOP,
            interval: INTERVAL,
            patience: PATIENCE,
            change: None,
            sends: false,
            waits: false,
            going: None,
            queue: VecDeque::new(),
            questions: questions.iter().map(|q| q.to_vec()).collect(),
            is_waiting: false,
            longest: 27,
            came: Vec::new(),
            heard: ends,
            is_leaving: false,
        };
        link.ask_next();
        self.link = Some(link);
        self.told.push(Told::Joined(who));
        out
    }

    /// The chip listens for it between two moments. Gives when it speaks and what it says.
    pub(crate) fn speak(&mut self, access: u32, channel: u8, from: u64, until: u64) -> Option<(u64, Vec<u8>)> {
        let link = self.link.as_mut().filter(|l| l.access == access)?;
        while link.anchor < from {
            link.next();
        }
        (link.anchor <= until && link.channel == channel).then(|| (link.anchor, link.speak()))
    }

    /// The answer of the chip to what it said last, which ended just now. If one of them has more to say, it goes on.
    pub(crate) fn go_on(&mut self, answer: &[u8], ends: u64) -> Option<Vec<u8>> {
        let link = self.link.as_mut()?;
        let [head, size, body @ ..] = answer else { return None };
        link.heard = ends;
        if (head >> 2 & 1 != 0) != link.sends {
            link.sends = !link.sends;
            let went = link.going.take();
            if link.is_leaving && went.is_some_and(|w| w.0 == 3 && w.1[0] == 2) {
                self.end(0x16);
                return None;
            }
        }
        let is_new = (head >> 3 & 1 != 0) == link.waits;
        if is_new {
            link.waits = !link.waits;
        }
        if is_new && *size > 0 {
            match head & 3 {
                3 if body[0] == 2 => {
                    // It says goodbye. The next talk would only say that this came.
                    let why = body.get(1).copied().unwrap_or(0x13);
                    self.end(why);
                    return None;
                }
                3 => link.hear_control(body),
                kind => {
                    if kind == 2 {
                        link.came.clear();
                    }
                    link.came.extend(body);
                    let size = link.came.first_chunk().map_or(usize::MAX, |b: &[u8; 2]| u16::from_le_bytes(*b).into());
                    if link.came.len() >= size.saturating_add(4) {
                        self.told.push(Told::Says(std::mem::take(&mut link.came)));
                    }
                }
            }
        }
        let goes_on = head >> 4 & 1 != 0 || link.going.is_some() || !link.queue.is_empty();
        goes_on.then(|| link.speak())
    }

    /// The channel and the number of the next talk, for those who want to know.
    pub fn joined(&self) -> Option<Address> {
        self.link.as_ref().map(|l| l.who)
    }

    /// Asks for other times between the talks.
    pub fn change(&mut self, interval: u16, rest: u16, patience: u16) {
        if let Some(link) = &mut self.link {
            link.change_to(interval, rest, patience);
        }
    }
}
