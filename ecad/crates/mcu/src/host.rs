//! A computer at the other end of the USB port of a chip. It asks the device who it is, opens its serial port, and
//! moves the bytes. Time is counted in whatever steps the chip has.

use std::collections::VecDeque;

/// What came of one try.
pub(crate) enum Came {
    Bytes(Vec<u8>),
    /// Not now.
    Later,
    Refused,
}

/// The side of the device, as its program has set it up.
pub(crate) trait Device {
    /// The computer holds both lines low, and then has found it.
    fn reset(&mut self);
    /// The eight bytes that begin a request.
    fn ask(&mut self, bytes: [u8; 8]);
    /// The bytes that wait at an end, if there are any.
    fn get(&mut self, end: u8) -> Came;
    /// Brings bytes to an end. If they were taken, none come back.
    fn give(&mut self, end: u8, bytes: &[u8]) -> Came;
}

/// What the computer does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    Nothing,
    Plugged,
    Resets,
    /// Between two requests, before the one with this number.
    Rests(usize),
    /// The request with this number: it has asked, gets or gives data, or ends it.
    Asks(usize),
    Gets(usize),
    Gives(usize),
    Ends(usize),
    /// It has opened the port, or has found none.
    Open,
}

#[derive(Clone, Debug)]
pub(crate) struct Host {
    /// Steps of time in a microsecond.
    us: u64,
    does: Does,
    at: u64,
    answer: Vec<u8>,
    /// The most bytes that its first end takes at once. That is the eighth byte of what it says about itself.
    packet: usize,
    /// How long the description of all its ports is.
    long: [u8; 2],
    /// The port: the number of its interface, and the ends in and out.
    port: Option<[u8; 3]>,
    out: VecDeque<u8>,
    pub said: Vec<u8>,
    /// The beginning of the time since when frames are counted.
    begun: u64,
    pub frame: u64,
}

impl Host {
    /// `us` is how many steps of time are a microsecond.
    pub fn new(us: u64) -> Host {
        Host {
            us,
            does: Does::Nothing,
            at: u64::MAX,
            answer: Vec::new(),
            packet: 8,
            long: [9, 0],
            port: None,
            out: VecDeque::new(),
            said: Vec::new(),
            begun: 0,
            frame: 0,
        }
    }

    /// Whether a program is at work with a serial port here.
    pub fn is_open(&self) -> bool {
        self.does == Does::Open && self.port.is_some()
    }

    /// Whether it has found the device and counts frames for it.
    pub fn has_frames(&self) -> bool {
        !matches!(self.does, Does::Nothing | Does::Plugged | Does::Resets)
    }

    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.out.extend(bytes);
        self.stir(now);
    }

    /// Something is another way at the device, so the computer finds it with its next question.
    pub fn stir(&mut self, now: u64) {
        if self.has_frames() && !matches!(self.does, Does::Rests(_)) {
            self.at = self.at.min(now + 5 * self.us);
        }
    }

    /// The device shows itself on the lines, or doesn't any more. A computer waits so long before it believes
    /// that something has been plugged in. Gives whether it went away.
    pub fn plug(&mut self, is_in: bool, now: u64) -> bool {
        if is_in && self.does == Does::Nothing {
            (self.does, self.at) = (Does::Plugged, now + 100_000 * self.us);
        } else if !is_in && self.does != Does::Nothing {
            (self.does, self.at) = (Does::Nothing, u64::MAX);
            return true;
        }
        false
    }

    /// When it does something next, and when the next frame begins, for a program that listens to those.
    pub fn next(&self) -> u64 {
        self.at
    }

    pub fn next_frame(&self) -> u64 {
        if self.has_frames() { self.begun + (self.frame + 1) * 1000 * self.us } else { u64::MAX }
    }

    /// What it asks, one after the other, until the port is open.
    fn request(&self, k: usize) -> Option<([u8; 8], &'static [u8])> {
        /// 115200 baud, as it makes no difference here.
        const LINE: [u8; 7] = [0x00, 0xC2, 0x01, 0x00, 0x00, 0x00, 0x08];
        let port = self.port.map_or(0, |p| p[0]);
        let has_port = self.port.is_some();
        Some(match k {
            0 => ([0x80, 6, 0, 1, 0, 0, 64, 0], &[]),
            1 => ([0x00, 5, 7, 0, 0, 0, 0, 0], &[]),
            2 => ([0x80, 6, 0, 1, 0, 0, 18, 0], &[]),
            3 => ([0x80, 6, 0, 2, 0, 0, 9, 0], &[]),
            4 => {
                let long = self.long;
                ([0x80, 6, 0, 2, 0, 0, long[0], long[1]], &[])
            }
            5 => ([0x00, 9, 1, 0, 0, 0, 0, 0], &[]),
            6 if has_port => ([0x21, 0x20, 0, 0, port, 0, 7, 0], &LINE),
            7 if has_port => ([0x21, 0x22, 3, 0, port, 0, 0, 0], &[]),
            _ => return None,
        })
    }

    /// Looks for a serial port in what the device tells about itself.
    fn find_port(&mut self) {
        let all = std::mem::take(&mut self.answer);
        let (mut at, mut control, mut is_data) = (0, None, false);
        let (mut from, mut to) = (None, None);
        while let Some(&[size, kind]) = all.get(at..at + 2) {
            let piece = all.get(at..at + usize::from(size)).unwrap_or(&[]);
            match (kind, piece) {
                (4, [_, _, number, _, _, class, sub, ..]) => {
                    is_data = *class == 10 && control.is_some() && from.is_none();
                    if *class == 2 && *sub == 2 && control.is_none() {
                        control = Some(*number);
                    }
                }
                (5, [_, _, end, how, ..]) if is_data && how & 3 == 2 => {
                    if end & 0x80 != 0 { from = Some(end & 15) } else { to = Some(*end) }
                }
                _ => {}
            }
            if size < 2 {
                break;
            }
            at += usize::from(size);
        }
        self.port = control.zip(from).zip(to).map(|((c, f), t)| [c, f, t]);
    }

    /// Time on the wire, with what surrounds the bytes.
    fn long(&self, bytes: usize) -> u64 {
        (bytes as u64 + 15) * 8 * self.us / 12
    }

    fn begin(&mut self, k: usize, now: u64, device: &mut impl Device) {
        let Some((ask, _)) = self.request(k) else {
            self.does = Does::Open;
            self.at = now;
            return;
        };
        device.ask(ask);
        // A new request ends what was before.
        self.does = Does::Asks(k);
        self.at = now + self.long(8);
    }

    /// Counts its frames up to now.
    pub fn count(&mut self, now: u64) {
        if self.has_frames() {
            self.frame = now.saturating_sub(self.begun) / (1000 * self.us);
        }
    }

    /// Does what is due.
    pub fn look(&mut self, now: u64, device: &mut impl Device) {
        let ms = 1000 * self.us;
        self.count(now);
        if self.at > now {
            return;
        }
        self.at = u64::MAX;
        match self.does {
            Does::Nothing => {}
            Does::Plugged => {
                device.reset();
                (self.does, self.at) = (Does::Resets, now + 10 * ms);
            }
            Does::Resets => {
                (self.begun, self.frame) = (now, 0);
                self.port = None;
                self.packet = 8;
                self.begin(0, now, device);
            }
            Does::Rests(k) => self.begin(k, now, device),
            Does::Asks(k) => {
                let Some((ask, _)) = self.request(k) else { return };
                let wants = u16::from_le_bytes([ask[6], ask[7]]);
                self.answer.clear();
                (self.does, self.at) = match (wants, ask[0] >> 7) {
                    (0, _) => (Does::Ends(k), now),
                    (_, 0) => (Does::Gives(k), now),
                    _ => (Does::Gets(k), now),
                };
            }
            Does::Gets(k) => match device.get(0) {
                Came::Later => {}
                Came::Refused => (self.does, self.at) = (Does::Rests(k + 1), now + ms),
                Came::Bytes(bytes) => {
                    let wants = self.request(k).map_or(0, |r| usize::from(u16::from_le_bytes([r.0[6], r.0[7]])));
                    self.answer.extend(&bytes);
                    if let (0, Some(&most)) = (k, self.answer.get(7)) {
                        self.packet = usize::from(most.max(8));
                    }
                    if bytes.len() < self.packet || self.answer.len() >= wants {
                        self.does = Does::Ends(k);
                    }
                    self.at = now + self.long(bytes.len());
                }
            },
            Does::Gives(k) => {
                let bytes = self.request(k).map_or(&[][..], |r| r.1);
                match device.give(0, bytes) {
                    Came::Later => {}
                    _ => (self.does, self.at) = (Does::Ends(k), now + self.long(bytes.len())),
                }
            }
            Does::Ends(k) => {
                // The end goes the other way than the data.
                let gets = self.request(k).is_none_or(|r| r.0[0] >> 7 == 0);
                let came = if gets { device.get(0) } else { device.give(0, &[]) };
                if matches!(came, Came::Later) {
                    return;
                }
                if k == 3 {
                    self.long = self.answer.get(2..4).map_or([9, 0], |b| [b[0], b[1]]);
                }
                if k == 4 {
                    self.find_port();
                }
                // A device may take two milliseconds until it has its new address. Libraries count on it: one in Rust
                // forgets that it is configured if the next request comes together with the end of this one.
                (self.does, self.at) = (Does::Rests(k + 1), now + if k == 1 { 2 * ms } else { 100 * self.us });
            }
            Does::Open => {
                let Some([_, from, to]) = self.port else { return };
                let mut used = 0;
                if let Came::Bytes(bytes) = device.get(from) {
                    used += bytes.len() + 1;
                    self.said.extend(bytes);
                }
                if !self.out.is_empty() {
                    let some: Vec<u8> = self.out.iter().take(64).copied().collect();
                    if let Came::Bytes(_) = device.give(to, &some) {
                        self.out.drain(..some.len());
                        used += some.len() + 1;
                    }
                }
                if used > 0 {
                    self.at = now + self.long(used);
                }
            }
        }
    }
}
