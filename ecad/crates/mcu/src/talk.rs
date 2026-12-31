//! How two talk over Bluetooth once one has joined the other: what is on its way, what came, and what is said again.

use std::collections::VecDeque;

/// The longest message that is taken in one piece.
pub(crate) const LONGEST: usize = 251;
/// The kinds of a message: more of one, the first piece of one, and one about the way to talk.
const MORE: u8 = 1;
const FIRST: u8 = 2;
const CONTROL: u8 = 3;

/// One end of a talk.
#[derive(Clone, Debug)]
pub(crate) struct Talk {
    /// The numbers of what it sends and of what it waits for.
    sends: bool,
    waits: bool,
    /// What is on its way until the other one says that it came.
    going: Option<(u8, Vec<u8>)>,
    queue: VecDeque<(u8, Vec<u8>)>,
    /// The longest piece that the other one takes.
    longest: usize,
    /// The message that is coming in pieces.
    came: Vec<u8>,
}

/// What a message of the other one brought.
#[derive(Default)]
pub(crate) struct Took {
    /// Something about the way to talk that it has confirmed.
    pub went: Option<Vec<u8>>,
    pub control: Option<Vec<u8>>,
    pub whole: Option<Vec<u8>>,
    /// It has more to say.
    pub has_more: bool,
}

fn word(b: &[u8], k: usize) -> u16 {
    b.get(k..k + 2).map_or(0, |w| u16::from_le_bytes([w[0], w[1]]))
}

impl Talk {
    pub fn new() -> Talk {
        Talk { sends: false, waits: false, going: None, queue: VecDeque::new(), longest: 27, came: Vec::new() }
    }

    pub fn say(&mut self, message: &[u8]) {
        for (k, piece) in message.chunks(self.longest).enumerate() {
            self.queue.push_back((if k == 0 { FIRST } else { MORE }, piece.to_vec()));
        }
    }

    pub fn control(&mut self, bytes: Vec<u8>) {
        self.queue.push_back((CONTROL, bytes));
    }

    /// What it says now.
    pub fn speak(&mut self) -> Vec<u8> {
        if self.going.is_none() {
            self.going = self.queue.pop_front();
        }
        let (kind, bytes) = self.going.as_ref().map_or((MORE, &[][..]), |(k, b)| (*k, &b[..]));
        let numbers = u8::from(self.waits) << 2 | u8::from(self.sends) << 3;
        let head = kind | numbers | u8::from(!self.queue.is_empty()) << 4;
        [&[head, bytes.len() as u8], bytes].concat()
    }

    /// Whether something waits to be said.
    pub fn is_busy(&self) -> bool {
        self.going.is_some() || !self.queue.is_empty()
    }

    pub fn take(&mut self, message: &[u8]) -> Took {
        let mut took = Took::default();
        let [head, size, body @ ..] = message else { return took };
        took.has_more = head >> 4 & 1 != 0;
        if (head >> 2 & 1 != 0) != self.sends {
            self.sends = !self.sends;
            took.went = self.going.take().filter(|w| w.0 == CONTROL).map(|w| w.1);
        }
        if (head >> 3 & 1 != 0) != self.waits {
            return took;
        }
        self.waits = !self.waits;
        if *size == 0 {
            return took;
        }
        let kind = head & 3;
        if kind == CONTROL {
            took.control = Some(body.to_vec());
            return took;
        }
        if kind == FIRST {
            self.came.clear();
        }
        self.came.extend(body);
        if self.came.len() >= 4 && self.came.len() >= usize::from(word(&self.came, 0)) + 4 {
            took.whole = Some(std::mem::take(&mut self.came));
        }
        took
    }

    /// Answers something about the way to talk, if both ends answer it alike.
    pub fn answer(&mut self, b: &[u8]) -> bool {
        /// It can: other times, longer messages, and say no to one thing alone.
        const CAN: [u8; 9] = [0x09, 0b0010_1110, 0, 0, 0, 0, 0, 0, 0];
        let answer = match b[0] {
            // Who made it: nobody.
            0x0C => vec![0x0C, 9, 0xFF, 0xFF, 0, 0],
            0x08 | 0x0E => CAN.to_vec(),
            0x14 => {
                self.hear_length(b);
                Self::length(0x15).to_vec()
            }
            0x12 => vec![0x13],
            // It has no key for a talk with secrets.
            0x03 => vec![0x0D, 0x06],
            _ => return false,
        };
        self.control(answer);
        true
    }

    /// The other one says how long messages may be.
    pub fn hear_length(&mut self, b: &[u8]) {
        self.longest = usize::from(word(b, 1)).clamp(27, LONGEST);
    }

    /// How long messages may be, and how long they may take, each way.
    pub fn length(code: u8) -> [u8; 9] {
        let [a, b] = ((LONGEST as u16 + 14) * 8).to_le_bytes();
        [code, LONGEST as u8, 0, a, b, LONGEST as u8, 0, a, b]
    }
}
