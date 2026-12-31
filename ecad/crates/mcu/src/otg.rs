//! The USB port that STM32F4 (OTG_FS), ESP32-S2 and S3 have in common, as a device at full speed. The computer at
//! its other end is [`Host`].

use crate::host::{Came, Device, Host};
use std::collections::VecDeque;

/// From the lines held low until the speed is known, in microseconds.
const SPEED_KNOWN: u64 = 9_000;
const ENDS: usize = 7;

/// How the chips differ.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Make {
    /// The first STM32F4.
    Old,
    /// The later ones have another way to see whether the plug is in, and more ends.
    New,
    /// ESP32-S2 and S3, which take the plug to be in.
    Esp,
}

/// What the whole port tells.
mod tells {
    pub const OTG: u32 = 1 << 2;
    pub const FRAME: u32 = 1 << 3;
    pub const CAME: u32 = 1 << 4;
    pub const REFUSES_IN: u32 = 1 << 6;
    pub const REFUSES_OUT: u32 = 1 << 7;
    pub const EARLY_SUSPEND: u32 = 1 << 10;
    pub const SUSPEND: u32 = 1 << 11;
    pub const RESET: u32 = 1 << 12;
    pub const SPEED: u32 = 1 << 13;
    pub const FRAME_ENDS: u32 = 1 << 15;
    pub const IN: u32 = 1 << 18;
    pub const OUT: u32 = 1 << 19;
    pub const PLUG: u32 = 1 << 30;
}

/// Bits of the control of an end.
const LIVES: u32 = 1 << 15;
const REFUSES: u32 = 1 << 17;
const STALLS: u32 = 1 << 21;
const TAKES: u32 = 1 << 26;
const HOLDS: u32 = 1 << 27;
const STOPS: u32 = 1 << 30;
const GOES: u32 = 1 << 31;

/// What an end tells.
const DONE: u32 = 1;
const STOPPED: u32 = 1 << 1;
const ASKED: u32 = 1 << 3;
const ROOM: u32 = 1 << 7;

/// Kinds of what comes in.
const DATA: u32 = 2;
const DATA_ENDS: u32 = 3;
const REQUEST_ENDS: u32 = 4;
const REQUEST: u32 = 6;

#[derive(Clone, Default, Debug)]
struct End {
    control: u32,
    tells: u32,
    /// Bytes and packets that are left, as the program reads them.
    size: u32,
    /// Bytes that have not gone out yet.
    left: u32,
    queue: VecDeque<u32>,
}

impl End {
    fn packets(&self) -> u32 {
        self.size >> 19 & 0x3FF
    }

    fn longest(&self, k: usize) -> u32 {
        if k == 0 { 64 >> (self.control & 3) } else { (self.control & 0x7FF).max(1) }
    }

    fn write_control(&mut self, k: usize, value: u32) {
        let mut c = self.control;
        let kept = if k == 0 { 0x03C0_0003 } else { 0x03CC_87FF };
        c = c & !kept | value & kept;
        // The first one is always there. It gives up refusing for good by itself, with the next request.
        c = if k == 0 { c | LIVES | value & STALLS } else { c & !STALLS | value & STALLS };
        if value & TAKES != 0 {
            c &= !REFUSES;
        }
        if value & HOLDS != 0 {
            c |= REFUSES;
        }
        if value & GOES != 0 {
            c |= GOES;
        }
        if value & STOPS != 0 && c & GOES != 0 {
            c &= !GOES;
            self.tells |= STOPPED;
        }
        self.control = c;
    }

    fn is_ready(&self) -> bool {
        self.control & (GOES | REFUSES) == GOES
    }
}

#[derive(Clone, Copy, Debug)]
enum Word {
    /// What comes next: its end, its bytes and its kind.
    Head(u32),
    Data(u32),
}

/// The side of the chip.
#[derive(Clone, Debug)]
struct Wires {
    make: Make,
    setup: u32,
    config: u32,
    power: u32,
    /// How it is told that the plug is in.
    session: u32,
    session_tells: u32,
    tells: u32,
    listens: u32,
    device: u32,
    control: u32,
    listens_in: u32,
    listens_out: u32,
    listens_ends: u32,
    listens_room: u32,
    /// Words for what comes in, and where each queue out begins and how long it is.
    came_room: u32,
    rooms: [u32; ENDS],
    saves: u32,
    came: VecDeque<Word>,
    ins: [End; ENDS],
    outs: [End; ENDS],
    /// How many it has.
    count: usize,
    resets: bool,
}

impl Wires {
    fn new(make: Make) -> Wires {
        let mut wires = Wires {
            make,
            setup: 0,
            config: 0x1440,
            power: 0,
            session: 0,
            session_tells: 0,
            tells: 0,
            listens: 0,
            device: 0x0220_0000,
            control: 0,
            listens_in: 0,
            listens_out: 0,
            listens_ends: 0,
            listens_room: 0,
            came_room: 0x200,
            rooms: [0x0200_0200; ENDS],
            saves: 0,
            came: VecDeque::new(),
            ins: Default::default(),
            outs: Default::default(),
            count: match make {
                Make::Old => 4,
                Make::New => 6,
                Make::Esp => 7,
            },
            resets: false,
        };
        // A device is not on the lines before its program says so, but the first ones begin with it.
        wires.control = if make == Make::New { 2 } else { 0 };
        (wires.ins[0].control, wires.outs[0].control) = (LIVES, LIVES);
        wires
    }

    fn room(&self, queue: usize) -> usize {
        (self.rooms.get(queue).copied().unwrap_or(0) >> 16) as usize
    }

    /// The queue that an end puts its bytes into.
    fn queue(&self, k: usize) -> usize {
        if k == 0 { 0 } else { (self.ins[k].control >> 22 & 15) as usize }
    }

    fn space(&self, k: usize) -> usize {
        self.room(self.queue(k)).saturating_sub(self.ins[k].queue.len())
    }

    fn told_in(&self, k: usize) -> u32 {
        let end = &self.ins[k];
        let room = self.room(self.queue(k));
        let waits = end.queue.len();
        let has_room = if self.setup >> 7 & 1 != 0 { waits == 0 } else { waits * 2 <= room };
        end.tells | if has_room { ROOM } else { 0 }
    }

    /// The ends that have something to tell.
    fn ends(&self) -> u32 {
        (0..self.count).fold(0, |all, k| {
            let room = if self.listens_room >> k & 1 != 0 { ROOM } else { 0 };
            let is_in = self.told_in(k) & (self.listens_in & !ROOM | room) != 0;
            let is_out = self.outs[k].tells & self.listens_out != 0;
            all | u32::from(is_in) << k | u32::from(is_out) << (16 + k)
        })
    }

    fn told(&self) -> u32 {
        let ends = self.ends() & self.listens_ends;
        let bit = |is: bool, bit: u32| if is { bit } else { 0 };
        self.tells
            | bit(self.session_tells != 0, tells::OTG)
            | bit(self.came.iter().any(|w| matches!(w, Word::Head(_))), tells::CAME)
            | bit(self.control >> 2 & 1 != 0, tells::REFUSES_IN)
            | bit(self.control >> 3 & 1 != 0, tells::REFUSES_OUT)
            | bit(ends & 0xFFFF != 0, tells::IN)
            | bit(ends >> 16 != 0, tells::OUT)
    }

    /// Whether the voltage of the plug is there, for it.
    fn is_in(&self, pin: bool) -> bool {
        match self.make {
            Make::New if self.session >> 6 & 1 != 0 => self.session >> 7 & 1 != 0,
            Make::New => self.power >> 21 & 1 != 0 && pin,
            Make::Old => self.power >> 21 & 1 != 0 || self.power >> 19 & 1 != 0 && pin,
            Make::Esp => true,
        }
    }

    fn is_on(&self) -> bool {
        // An ESP32 begins with it on the lines, so what counts is that its program has set up a queue.
        if self.make == Make::Esp { self.setup & 1 != 0 } else { self.power >> 16 & 1 != 0 }
    }

    /// Whether it shows itself on the lines.
    fn shows(&self, pin: bool) -> bool {
        self.is_on() && self.control >> 1 & 1 == 0 && self.saves & 1 == 0 && self.is_in(pin)
    }

    fn put(&mut self, k: usize, kind: u32, bytes: &[u8]) {
        self.came.push_back(Word::Head(k as u32 | (bytes.len() as u32) << 4 | kind << 17));
        for four in bytes.chunks(4) {
            let mut word = [0; 4];
            word[..four.len()].copy_from_slice(four);
            self.came.push_back(Word::Data(u32::from_le_bytes(word)));
        }
    }

    fn take(&mut self) -> u32 {
        while let Some(word) = self.came.pop_front() {
            let Word::Head(head) = word else { continue };
            let k = (head & 15) as usize;
            match head >> 17 & 15 {
                DATA_ENDS => self.outs[k].tells |= DONE,
                REQUEST_ENDS => self.outs[k].tells |= ASKED,
                _ => {}
            }
            return head;
        }
        0
    }

    /// Bytes for what goes out.
    fn push(&mut self, k: usize, value: u32) {
        if k >= self.count || self.space(k) == 0 {
            return;
        }
        let end = &mut self.ins[k];
        end.queue.push_back(value);
        let left = end.size & 0x7_FFFF;
        end.size -= left.min(4);
    }

    fn flush(&mut self, which: u32) {
        for k in 0..self.count {
            if which == 16 || self.queue(k) == which as usize {
                self.ins[k].queue.clear();
            }
        }
    }
}

impl Device for Wires {
    fn reset(&mut self) {
        self.tells |= tells::RESET;
        self.tells &= !(tells::SUSPEND | tells::EARLY_SUSPEND);
        self.device &= !0x7F0;
        self.resets = true;
        self.came.clear();
        for end in self.ins.iter_mut().chain(&mut self.outs).skip(1) {
            end.control &= !(GOES | STALLS);
        }
        self.ins[0].control &= !(GOES | STALLS);
    }

    fn ask(&mut self, bytes: [u8; 8]) {
        self.put(0, REQUEST, &bytes);
        self.put(0, REQUEST_ENDS, &[]);
        for end in [&mut self.ins[0], &mut self.outs[0]] {
            end.control = end.control & !STALLS | REFUSES;
        }
        let out = &mut self.outs[0];
        // Before the program hears of it, so that it can let the next one in at once.
        out.control &= !GOES;
        let times = out.size >> 29 & 3;
        out.size = out.size & !(3 << 29) | times.saturating_sub(1) << 29;
    }

    fn get(&mut self, end: u8) -> Came {
        let k = usize::from(end);
        if k >= self.count {
            return Came::Refused;
        }
        let one = &mut self.ins[k];
        if one.control & STALLS != 0 {
            return Came::Refused;
        }
        let count = one.left.min(one.longest(k)) as usize;
        if !one.is_ready() || one.packets() == 0 || one.queue.len() * 4 < count || self.control >> 2 & 1 != 0 {
            return Came::Later;
        }
        let words = one.queue.drain(..count.div_ceil(4));
        let mut bytes: Vec<u8> = words.flat_map(u32::to_le_bytes).collect();
        bytes.truncate(count);
        one.left -= count as u32;
        one.size -= 1 << 19;
        if one.packets() == 0 {
            one.control &= !GOES;
            one.tells |= DONE;
        }
        Came::Bytes(bytes)
    }

    fn give(&mut self, end: u8, bytes: &[u8]) -> Came {
        let k = usize::from(end);
        if k >= self.count {
            return Came::Refused;
        }
        if self.outs[k].control & STALLS != 0 {
            return Came::Refused;
        }
        let needs = self.came.len() + bytes.len().div_ceil(4) + 2;
        if !self.outs[k].is_ready() || needs > self.came_room as usize || self.control >> 3 & 1 != 0 {
            return Came::Later;
        }
        self.put(k, DATA, bytes);
        let one = &mut self.outs[k];
        // Some programs never say again how many packets may come, and one comes all the same.
        one.size -= (one.size & 0x7_FFFF).min(bytes.len() as u32) + (one.packets().min(1) << 19);
        if one.packets() == 0 || (bytes.len() as u32) < one.longest(k) {
            one.control = one.control & !GOES | REFUSES;
            self.put(k, DATA_ENDS, &[]);
        }
        Came::Bytes(Vec::new())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Usb {
    wires: Wires,
    host: Host,
    make: Make,
    /// Steps of time in a microsecond.
    us: u64,
    /// There is a computer at the other end.
    pub has_computer: bool,
    /// The voltage of the plug at its pin.
    pub level: bool,
    speed_at: u64,
    /// The frame that was told last.
    frame: u64,
    is_plugged: bool,
}

impl Usb {
    pub fn new(make: Make, us: u64) -> Usb {
        Usb {
            wires: Wires::new(make),
            host: Host::new(us),
            make,
            us,
            has_computer: true,
            level: false,
            speed_at: u64::MAX,
            frame: 0,
            is_plugged: false,
        }
    }

    /// Back to how it begins. What was said stays.
    pub fn renew(&mut self) {
        let mut new = Usb::new(self.make, self.us);
        (new.has_computer, new.level) = (self.has_computer, self.level);
        new.host.said = std::mem::take(&mut self.host.said);
        *self = new;
    }

    /// Whether a program is at work with a serial port here.
    pub fn is_open(&self) -> bool {
        self.host.is_open()
    }

    pub fn hear(&mut self, bytes: &[u8], now: u64) {
        self.host.hear(bytes, now);
    }

    pub fn said(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.host.said)
    }

    /// Whether it is switched on, for what it draws.
    pub fn is_used(&self) -> bool {
        self.is_plugged || self.wires.is_on()
    }

    pub fn next(&self) -> u64 {
        let beats = self.wires.listens & (tells::FRAME | tells::FRAME_ENDS) & !self.wires.tells != 0;
        self.host.next().min(self.speed_at).min(if beats { self.host.next_frame() } else { u64::MAX })
    }

    pub fn look(&mut self, now: u64) {
        self.host.look(now, &mut self.wires);
        if std::mem::take(&mut self.wires.resets) {
            self.speed_at = now + SPEED_KNOWN * self.us;
        }
        if self.speed_at <= now {
            self.speed_at = u64::MAX;
            self.wires.tells |= tells::SPEED;
        }
        self.see_frame();
    }

    fn see_frame(&mut self) {
        if self.host.has_frames() && self.host.frame != self.frame {
            self.frame = self.host.frame;
            self.wires.tells |= tells::FRAME | tells::FRAME_ENDS;
        }
    }

    pub fn asks(&self) -> bool {
        self.wires.setup & 1 != 0 && self.wires.told() & self.wires.listens != 0
    }

    /// Something may have changed that the computer sees. It needs its 48 MHz
    /// to show itself.
    pub fn stir(&mut self, has_clock: bool, now: u64) {
        self.is_plugged = self.has_computer && (has_clock || self.is_plugged) && self.wires.shows(self.level);
        if self.host.plug(self.is_plugged, now) {
            self.wires.tells |= tells::EARLY_SUSPEND | tells::SUSPEND;
            self.speed_at = u64::MAX;
        }
        self.host.stir(now);
    }

    pub fn read(&mut self, at: u32, now: u64) -> u32 {
        // The number of the frame goes on, even if nobody looked.
        if self.host.next() > now && matches!(at, 0x14 | 0x808) {
            self.host.look(now, &mut self.wires);
            self.see_frame();
        }
        let w = &mut self.wires;
        match at {
            0x000 => w.session | 1 << 16 | u32::from(w.is_in(self.level)) << 19,
            0x004 => w.session_tells,
            0x008 => w.setup,
            0x00C => w.config,
            0x010 => 1 << 31,
            0x014 => w.told(),
            0x018 => w.listens,
            0x01C => match w.came.iter().find_map(|w| if let Word::Head(h) = w { Some(*h) } else { None }) {
                Some(head) => head,
                None => 0,
            },
            0x020 => w.take(),
            0x024 => w.came_room,
            0x028 => w.rooms[0],
            0x02C => 8 << 16 | w.space(0) as u32,
            0x038 => w.power,
            0x03C => match w.make {
                Make::Old => 0x1200,
                Make::New => 0x2000,
                Make::Esp => 0,
            },
            // What it is and what it can do.
            0x040..=0x050 if w.make == Make::Esp => {
                [0x4F54_400A, 0, 0x224D_D930, 0x0100_04B5, 0xD3F0_A030][(at as usize - 0x40) / 4]
            }
            0x104..=0x114 => w.rooms[(at as usize - 0x100) / 4],
            0x800 => w.device,
            0x804 => w.control,
            0x808 => 3 << 1 | u32::from(!self.host.has_frames()) | (self.host.frame as u32 & 0x3FFF) << 8,
            0x810 => w.listens_in,
            0x814 => w.listens_out,
            0x818 => w.ends(),
            0x81C => w.listens_ends,
            0x834 => w.listens_room,
            0x900..=0x9BF | 0xB00..=0xBBF => {
                let (is_in, k) = (at < 0xA00, (at as usize & 0xFF) / 0x20);
                if k >= w.count {
                    return 0;
                }
                let end = if is_in { &w.ins[k] } else { &w.outs[k] };
                match at & 0x1F {
                    0x00 => end.control,
                    0x08 if is_in => w.told_in(k),
                    0x08 => end.tells,
                    0x10 => end.size,
                    0x18 if is_in => w.space(k) as u32,
                    _ => 0,
                }
            }
            0xE00 => w.saves,
            0x1000..=0x6FFF => match w.came.front() {
                Some(&Word::Data(word)) => {
                    w.came.pop_front();
                    word
                }
                _ => 0,
            },
            _ => 0,
        }
    }

    pub fn write(&mut self, at: u32, value: u32) {
        let w = &mut self.wires;
        match at {
            0x000 => w.session = value & 0xC0,
            0x004 => w.session_tells &= !value,
            0x008 => w.setup = value & 0x181,
            0x00C => w.config = value,
            0x010 => {
                if value & 1 != 0 {
                    // A new start of its core. How it is powered stays.
                    let new = Wires::new(self.make);
                    let (power, session, setup) = (w.power, w.session, w.setup);
                    *w = Wires { power, session, setup, ..new };
                }
                if value >> 4 & 1 != 0 {
                    w.came.clear();
                }
                if value >> 5 & 1 != 0 {
                    w.flush(value >> 6 & 31);
                }
            }
            0x014 => w.tells &= !(value & 0xF030_FC0A),
            0x018 => w.listens = value,
            0x024 => w.came_room = value & 0xFFFF,
            0x028 => w.rooms[0] = value,
            0x038 => {
                let was = w.is_in(self.level);
                w.power = value;
                if !was && w.is_in(self.level) {
                    w.tells |= tells::PLUG;
                }
            }
            0x104..=0x114 => w.rooms[(at as usize - 0x100) / 4] = value,
            0x800 => w.device = value,
            0x804 => {
                let mut c = w.control & 0xC | value & 0x873;
                for (sets, clears, bit) in [(7, 8, 2), (9, 10, 3)] {
                    if value >> sets & 1 != 0 {
                        c |= 1 << bit;
                    }
                    if value >> clears & 1 != 0 {
                        c &= !(1 << bit);
                    }
                }
                w.control = c;
            }
            0x810 => w.listens_in = value,
            0x814 => w.listens_out = value,
            0x81C => w.listens_ends = value,
            0x834 => w.listens_room = value,
            0x900..=0x9BF | 0xB00..=0xBBF => {
                let (is_in, k) = (at < 0xA00, (at as usize & 0xFF) / 0x20);
                if k >= w.count {
                    return;
                }
                let end = if is_in { &mut w.ins[k] } else { &mut w.outs[k] };
                match at & 0x1F {
                    0x00 => end.write_control(k, value),
                    0x08 => end.tells &= !value,
                    0x10 => {
                        end.size = value & 0x7FFF_FFFF;
                        end.left = value & 0x7_FFFF;
                    }
                    _ => {}
                }
            }
            0xE00 => w.saves = value & 3,
            0x1000..=0x6FFF => w.push((at as usize >> 12) - 1, value),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: u64 = 1000;

    /// As far as the first question of the computer.
    fn plugged() -> (Usb, u64) {
        let mut usb = Usb::new(Make::Old, US);
        usb.write(0x038, 1 << 16 | 1 << 21);
        usb.write(0x018, !0);
        usb.write(0x008, 1);
        usb.write(0x028, 0x40 << 16 | 0x80);
        usb.stir(true, 0);
        let mut now = 0;
        while usb.read(0x014, now) & tells::CAME == 0 {
            now = usb.next();
            assert_ne!(now, u64::MAX, "it asks some time");
            usb.look(now);
        }
        (usb, now)
    }

    #[test]
    fn the_computer_resets_it_and_asks_who_it_is() {
        let (mut usb, now) = plugged();
        let told = usb.read(0x014, now);
        assert_ne!(told & tells::RESET, 0);
        assert_ne!(told & tells::SPEED, 0);
        assert!(usb.asks());
        let head = usb.read(0x020, now);
        assert_eq!((head & 15, head >> 4 & 0x7FF, head >> 17 & 15), (0, 8, REQUEST));
        let words = [usb.read(0x1000, now), usb.read(0x1000, now)];
        assert_eq!(words, [0x0100_0680, 0x0040_0000]);
        assert_eq!(usb.read(0x020, now) >> 17 & 15, REQUEST_ENDS);
        assert_ne!(usb.read(0xB08, now) & ASKED, 0);
    }

    #[test]
    fn a_packet_goes_out_when_all_of_it_is_there() {
        let (mut usb, mut now) = plugged();
        (usb.read(0x020, now), usb.read(0x1000, now), usb.read(0x1000, now), usb.read(0x020, now));
        usb.write(0x910, 1 << 19 | 18);
        usb.write(0x900, GOES | TAKES);
        usb.write(0x1000, 0x0200_0112);
        usb.stir(true, now);
        for _ in 0..3 {
            now = usb.next().min(now + US * 100);
            usb.look(now);
        }
        assert_eq!(usb.read(0x908, now) & DONE, 0, "fourteen bytes are missing");
        assert_eq!(usb.read(0x910, now) & 0x7F, 14);
        (0..4).for_each(|_| usb.write(0x1000, 0));
        usb.stir(true, now);
        for _ in 0..3 {
            now = usb.next().min(now + US * 100);
            usb.look(now);
        }
        assert_ne!(usb.read(0x908, now) & DONE, 0);
        assert_eq!(usb.read(0x900, now) & GOES, 0);
    }

    #[test]
    fn without_the_voltage_of_the_plug_it_stays_away() {
        let mut usb = Usb::new(Make::Old, US);
        usb.write(0x038, 1 << 16 | 1 << 19);
        usb.stir(true, 0);
        assert_eq!(usb.next(), u64::MAX);
        usb.level = true;
        usb.stir(true, 0);
        assert_ne!(usb.next(), u64::MAX);
    }
}
