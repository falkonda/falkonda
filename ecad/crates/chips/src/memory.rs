//! Memories that keep what they hold without power: EEPROMs on I²C and flash on SPI.

use crate::slave::{Slave, on};
use crate::wide::{Wide, is_quad, is_wide};
use crate::{Act, Bus, Change, Drive, Model, PLAIN, Swaps, Talk, Talks, number_behind};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const MODELS: &[Model] = &[
    Model {
        names: &["24C##", "24LC", "24AA", "24FC", "24CS", "24CM", "24CW", "AT24C", "AT24M", "M24C", "M24512",
            "M24256", "M24128", "M24M", "CAT24", "BR24", "24XX", "MB85RC", "FM24", "47C", "47L", "M24"],
        pins: &["SDA|SDA/SCL", "SCL", "A0|E0", "A1|E1", "A2|E2", "WP|WC"],
        numbers: &[(8, &[5, 6, 1, 2, 3, 7]), (5, &[3, 1, 0, 0, 0, 5])],
        listens: &[1, 2, 3, 4, 5],
        least: 1.7,
        ..with(|name| on(Eeprom::new(name)))
    },
    Model {
        names: &["W25Q", "W25X", "GD25Q", "GD25LQ", "MX25L", "MX25R", "MX25U", "MX25V", "MX66L", "MX66U", "XM25QH", "AT25SF", "IS25L", "S25FL", "EN25", "ZD25", "XT25",
            "BY25Q", "P25Q", "MT25QL", "MT25QU", "N25Q", "SST26", "SST25", "IS25WP", "AT25DF", "AT25SL", "M25P", "GD25D"],
        pins: &["CS|S|CE|SS", "CLK|SCK|C|SCLK", "DI|SI|IO0|DQ0|D|SDI", "DO|SO|IO1|DQ1|Q|SDO", "WP|IO2|DQ2|W",
            "HOLD|RESET|IO3|DQ3"],
        numbers: &[(8, &[1, 6, 5, 2, 3, 7]), (9, &[1, 6, 5, 2, 3, 7]), (16, &[7, 16, 15, 8, 9, 1])],
        listens: &[0, 1],
        least: 1.65,
        ohms: 35.0,
        lacks: "writing over four lines at once is missing",
        ..with(|name| Box::new(Flash::new(name)))
    },
];

const fn with(make: fn(&str) -> Box<dyn Act>) -> Model {
    Model { make, ..PLAIN }
}

const PAGE: usize = 256;

/// Bytes that are all ones until somebody writes them. Copies share what is the same.
#[derive(Clone, Debug, Default)]
pub struct Cells(Arc<BTreeMap<u32, Arc<[u8; PAGE]>>>);

impl Cells {
    pub fn get(&self, at: u32) -> u8 {
        self.0.get(&(at / PAGE as u32)).map_or(0xFF, |p| p[at as usize % PAGE])
    }

    pub fn set(&mut self, at: u32, value: u8) {
        let pages = Arc::make_mut(&mut self.0);
        let page = pages.entry(at / PAGE as u32).or_insert_with(|| Arc::new([0xFF; PAGE]));
        Arc::make_mut(page)[at as usize % PAGE] = value;
    }

    fn erase(&mut self, from: u32, count: u32) {
        let pages = from / PAGE as u32..(from + count) / PAGE as u32;
        Arc::make_mut(&mut self.0).retain(|p, _| !pages.contains(p));
    }
}

/// How often each place was written, by its first byte.
#[derive(Clone, Debug, Default)]
struct Worn(BTreeMap<u32, u32>);

impl Worn {
    fn add(&mut self, place: u32) {
        *self.0.entry(place).or_default() += 1;
    }

    fn told(&self) -> Option<(u32, usize)> {
        Some((self.0.values().copied().max().unwrap_or(0), self.0.len()))
    }
}

/// How long an EEPROM is busy with a page, in seconds. Data sheets promise no more than this, so a
/// program that works here works with each of them.
const WRITES: f64 = 5e-3;

/// The number of its own that some have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Number {
    None,
    /// 16 bytes at an address of the chip of its own, from this place on.
    Beside(u32),
    /// An address for networks, in the upper half of its bytes, from this place on.
    Within(u32),
}

#[derive(Clone, Debug)]
struct Eeprom {
    cells: Cells,
    size: u32,
    page: u32,
    /// Its own number, which nobody can change, where it has one.
    number: Number,
    /// Whether this talk is about that number.
    is_number: bool,
    /// By how much the bits that belong to an address of a byte are shifted in that of the chip.
    high: u8,
    /// Bytes of an address, besides the bits in that of the chip.
    wide: u8,
    straps: u8,
    is_protected: bool,
    /// Seconds to write. FRAM and the like never wait.
    takes: f64,
    at: u32,
    told: u8,
    /// Written once the talk ends, by their places.
    new: Vec<(u32, u8)>,
    busy_until: f64,
    worn: Worn,
}

impl Eeprom {
    fn new(name: &str) -> Eeprom {
        let upper = name.to_uppercase();
        let is_large = ["24CM", "24M"].iter().any(|n| upper.contains(n));
        let kilo = match number_behind(name, &["85RC", "FM24V", "FM24", "24", "47"]) {
            Some(n @ (1 | 2)) if is_large => n * 1024,
            Some(25) => 2,
            Some(1025 | 1026) => 1024,
            Some(n @ (1 | 2 | 4 | 8 | 16 | 32 | 64 | 128 | 256 | 512 | 1024 | 2048)) => n,
            _ => 256,
        };
        let page = match kilo {
            ..=2 => 8,
            ..=16 => 16,
            ..=64 => 32,
            ..=256 => 64,
            512 => 128,
            _ => 256,
        };
        let number = match () {
            () if upper.contains("24CS") && kilo > 16 => Number::Beside(0x0800),
            () if upper.contains("24CS") => Number::Beside(0x80),
            () if upper.contains("E48") => Number::Within(0xFA),
            () if upper.contains("E64") => Number::Within(0xF8),
            () => Number::None,
        };
        let mut cells = Cells::default();
        if let Number::Within(from) = number {
            // The first three name Microchip.
            [0x00, 0x04, 0xA3, 0x12, 0x34, 0x56, 0x78, 0x9A].iter().zip(from..0x100).for_each(|(b, at)| cells.set(at, *b));
        }
        Eeprom {
            cells,
            size: kilo * 128,
            page,
            number,
            is_number: false,
            // This one has its bank at the place of A2.
            high: if upper.contains("1025") { 2 } else { 0 },
            wide: if kilo > 16 { 2 } else { 1 },
            straps: 0,
            is_protected: false,
            takes: if ["85RC", "FM24", "47C", "47L"].iter().any(|n| upper.contains(n)) { 0.0 } else { WRITES },
            at: 0,
            told: 0,
            new: Vec::new(),
            busy_until: 0.0,
            worn: Worn::default(),
        }
    }

    /// The bits of the chip's address that belong to that of the byte.
    fn blocks(&self) -> u8 {
        ((self.size >> (8 * self.wide)).max(1) as u8 - 1) << self.high
    }
}

impl Talks for Eeprom {
    fn answers(&self, now: f64, address: u8) -> bool {
        let fixed = !self.blocks() & 7;
        let is_own = address >> 3 == 0b1010 || address >> 3 == 0b1011 && matches!(self.number, Number::Beside(_));
        is_own && address & fixed == self.straps & fixed && now >= self.busy_until
    }

    fn begins(&mut self, _now: f64, address: u8, reads: bool) {
        self.told = if reads { self.wide } else { 0 };
        self.is_number = address >> 3 == 0b1011;
        let wide = 8 * u32::from(self.wide);
        self.at = self.at & ((1 << wide) - 1) | u32::from((address & self.blocks()) >> self.high) << wide;
        self.new.clear();
    }

    fn takes(&mut self, _now: f64, byte: u8) -> bool {
        if self.told < self.wide {
            let shift = 8 * u32::from(self.wide - 1 - self.told);
            self.at = (self.at & !(0xFF << shift) | u32::from(byte) << shift) % self.size;
            self.told += 1;
            return true;
        }
        let is_kept = self.is_number || matches!(self.number, Number::Within(_)) && self.at & 0x80 != 0;
        if is_kept {
            return false;
        }
        self.new.push((self.at, byte));
        // Past the end of a page it goes on at its start.
        self.at = self.at / self.page * self.page + (self.at + 1) % self.page;
        true
    }

    fn gives(&mut self, _now: f64) -> u8 {
        if let (true, Number::Beside(from)) = (self.is_number, self.number) {
            let k = self.at.wrapping_sub(from) as u8;
            self.at += 1;
            return if k < 16 { k.wrapping_mul(0x35) ^ 0x5C } else { 0xFF };
        }
        let byte = self.cells.get(self.at);
        self.at = (self.at + 1) % self.size;
        byte
    }

    fn ends(&mut self, now: f64) {
        if self.new.is_empty() || self.is_protected {
            return self.new.clear();
        }
        // A page is written as a whole.
        self.worn.add(self.new[0].0 / self.page * self.page);
        for (at, byte) in std::mem::take(&mut self.new) {
            self.cells.set(at, byte);
        }
        self.busy_until = now + self.takes;
    }
}

impl Slave for Eeprom {
    fn worn(&self) -> Option<(u32, usize)> {
        self.worn.told()
    }

    fn power(&mut self, _now: f64, _is_on: bool) {
        // What was not yet written is lost.
        self.new.clear();
        (self.at, self.told, self.busy_until) = (0, 0, 0.0);
    }

    fn edge(&mut self, _now: f64, pin: usize, is_high: bool, _out: &mut Vec<Change>) {
        match pin {
            2..=4 => {
                let bit = 1 << (pin - 2);
                self.straps = self.straps & !bit | if is_high { bit } else { 0 };
            }
            5 => self.is_protected = is_high,
            _ => {}
        }
    }
}

// Flash.

const CS: usize = 0;
const CLOCK: usize = 1;
const IN: usize = 2;
const OUT: usize = 3;
const PROTECTS: usize = 4;
const HOLDS: usize = 5;

/// Typical times of a W25Q32JV: to write a page, to erase 4, 32 and 64 KB, 4 MB, and its status.
const PROGRAMS: f64 = 0.4e-3;
const ERASES: [(u32, f64); 3] = [(0x1000, 45e-3), (0x8000, 120e-3), (0x1_0000, 150e-3)];
const ERASES_MEGA: f64 = 2.5;
const SETS: f64 = 10e-3;

#[derive(Clone, Debug)]
struct Flash {
    own: Memory,
    bus: Bus,
    wide: Wide,
    is_held: bool,
}

/// Its lines where there are more than one.
const LINES: [usize; 4] = [IN, OUT, PROTECTS, HOLDS];

#[derive(Clone, Debug)]
struct Memory {
    cells: Cells,
    size: u32,
    /// Maker, kind and size as numbers.
    id: [u8; 3],
    /// The three bytes of its state.
    state: [u8; 3],
    can_write: bool,
    /// The write protection by its pin, high if it may be written.
    is_free: bool,
    sleeps: bool,
    busy_until: f64,
    /// What it hears now: the command, the bytes so far, and the address.
    command: Option<u8>,
    count: u32,
    at: u32,
    page: Vec<u8>,
    has_wide_addresses: bool,
    may_reset: bool,
    misses: Option<&'static str>,
    worn: Worn,
}

/// The numbers by which a flash tells who it is, and its size in bytes. By the tables in
/// `drivers/mtd/spi-nor` of Linux 7.4, for Puya and Zetta by the library SPIFlash 5.1.4 of Adafruit. Those of
/// Boya and XTX were compared with nothing.
fn who(name: &str) -> (u32, [u8; 3]) {
    let upper = name.to_uppercase();
    let behind = ["SST26", "MX66", "25"].iter().find_map(|n| upper.split_once(n)).map_or("", |(_, b)| b);
    let from = behind.find(|c: char| c.is_ascii_digit()).unwrap_or(behind.len());
    let (family, rest) = behind.split_at(from);
    let count = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let (digits, suffix) = rest.split_at(count);
    let is = |all: &[&str]| all.iter().any(|n| upper.contains(n));
    let is_first = |all: &[&str]| all.iter().any(|n| suffix.starts_with(n));
    let mega = 1 << 17;
    let by_digits = |digits: &str| {
        let usual = [512, 256, 128, 64, 32, 16, 8, 4, 2, 1];
        let digits = digits.trim_start_matches('0');
        usual.into_iter().find(|n| digits.starts_with(&n.to_string())).map_or(32 * mega, |n| n * mega)
    };
    let size: u32 = match digits {
        // Half a megabit. MX25L51245G are 512 of them.
        "05" | "050" | "512" if is(&["W25X", "M25P", "MX25L512E", "MX25L512C", "MX25V512"]) => mega / 2,
        "00" | "01" if is(&["W25Q", "MT25Q", "N25Q", "S25FL"]) => 1024 * mega,
        "02" if is(&["W25Q", "MT25Q", "S25FL"]) => 2048 * mega,
        "127" | "129" => 128 * mega,
        // S25FL116K, S25FL204K.
        _ if is(&["S25FL"]) && suffix.starts_with('K') && digits.len() == 3 => by_digits(&digits[1..]),
        // MX66L1G45G.
        _ if suffix.starts_with('G') && is(&["MX66"]) => by_digits(digits) * 1024,
        _ => by_digits(digits),
    };
    // Mostly the third number is the size as a power of two.
    let two = size.trailing_zeros() as u8;
    // Some count on from 512 megabits in another way.
    let jumps = if two >= 0x1A { two + 6 } else { two };
    let atmel = [0x44, 0x45, 0x46, 0x47, 0x48][usize::from(two.saturating_sub(0x13).min(4))];
    let id = match () {
        () if is(&["GD25LQ", "GD25LE", "GD25LB"]) => [0xC8, 0x60, two],
        () if is(&["GD25"]) => [0xC8, 0x40, two],
        () if is(&["MX25R"]) => [0xC2, 0x28, two],
        () if is(&["MX25U", "MX66U"]) => [0xC2, 0x25, two + 0x20],
        () if is(&["MX25V"]) => [0xC2, 0x23, two],
        () if is(&["MX25", "MX66"]) => [0xC2, 0x20, two],
        () if is(&["MT25QL"]) => [0x20, 0xBA, jumps],
        () if is(&["MT25QU"]) => [0x20, 0xBB, jumps],
        // N25Q128A11 works with 1.8 V, N25Q128A13 with 3 V.
        () if is(&["N25Q"]) && !is(&["EN25"]) => [0x20, if is_first(&["A11", "A21"]) { 0xBB } else { 0xBA }, jumps],
        () if is(&["IS25LQ"]) => [0x9D, 0x40, two],
        () if is(&["IS25LP"]) => [0x9D, 0x60, two],
        () if is(&["IS25WP"]) => [0x9D, 0x70, two],
        () if is(&["AT25SF"]) => [0x1F, atmel + 0x40, 1],
        () if is(&["AT25DF"]) => [0x1F, atmel, u8::from(suffix.starts_with('A'))],
        () if is(&["AT25SL"]) => [0x1F, 0x42, two],
        () if is(&["S25FL"]) => match (two, suffix.chars().next()) {
            (_, Some('L')) => [0x01, 0x60, two],
            (_, Some('K')) if digits.starts_with('0') => [0xEF, 0x40, two],
            (_, Some('K')) => [0x01, 0x40, two],
            (0x18, _) => [0x01, 0x20, 0x18],
            (0x19, _) => [0x01, 0x02, 0x19],
            (0x1A, _) => [0x01, 0x02, 0x20],
            _ => [0x01, 0x02, two - 1],
        },
        () if is(&["SST26VF"]) => [0xBF, 0x26, two.max(0x15) - 0x15 + 0x41],
        () if is(&["SST26"]) => [0xBF, 0x26, two.max(0x15) - 0x15 + 0x51],
        () if is(&["SST25WF"]) => [0xBF, 0x25, two.max(0x10) - 0x0F],
        () if is(&["SST25"]) => {
            let own = [0x48, 0x49, 0x8C, 0x8D, 0x8E, 0x41, 0x4A, 0x4B];
            [0xBF, 0x25, own[usize::from(two.saturating_sub(0x10).min(7))]]
        }
        () if is(&["M25PX"]) => [0x20, 0x71, two],
        () if is(&["M25P"]) => [0x20, 0x20, two],
        () if is(&["XM25QH"]) => [0x20, 0x70, two],
        () if is(&["EN25QH"]) => [0x1C, 0x70, two],
        () if is(&["EN25P"]) => [0x1C, 0x20, two],
        () if is(&["EN25F"]) => [0x1C, 0x31, two],
        () if is(&["EN25"]) => [0x1C, 0x30, two],
        () if is(&["BY25"]) => [0x68, 0x40, two],
        () if is(&["XT25"]) => [0x0B, 0x40, two],
        () if is(&["ZD25"]) => [0xBA, 0x60, two],
        () if is(&["P25Q"]) => [0x85, 0x60, two],
        () if family == "X" => [0xEF, 0x30, two],
        () => {
            // Those with 1.8 V, and those that may be used with four lines only once told so.
            let is_low = is_first(&["DW", "EW", "FW", "JW", "NW", "PW"]);
            let is_told = suffix.get(3..).is_some_and(|s| s.contains("IM") || s.contains("JM"));
            let kind = match () {
                () if is_first(&["BW"]) => 0x50,
                () if is_low && is_told => 0x80,
                () if is_low => 0x60,
                () if is_told => 0x70,
                () => 0x40,
            };
            [0xEF, kind, jumps]
        }
    };
    (size, id)
}

impl Flash {
    fn new(name: &str) -> Flash {
        let (size, id) = who(name);
        // Those of Winbond that end with Q come with four lines switched on.
        let is_told = id[0] == 0xEF && name.to_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.starts_with("W25Q") && w.ends_with("IQ"));
        let own = Memory {
            cells: Cells::default(),
            size,
            id,
            state: [0, if is_told { 2 } else { 0 }, 0x60],
            can_write: false,
            is_free: true,
            sleeps: false,
            busy_until: 0.0,
            command: None,
            count: 0,
            at: 0,
            page: Vec::new(),
            has_wide_addresses: false,
            may_reset: false,
            misses: None,
            worn: Worn::default(),
        };
        Flash { own, bus: Bus::default(), wide: Wide::default(), is_held: false }
    }
}

impl Memory {
    fn is_micron(&self) -> bool {
        self.id[0] == 0x20
    }

    /// Whether the pins for write protection and hold are lines for data.
    fn has_four(&self) -> bool {
        match self.id[0] {
            0x20 => true,
            0xC2 | 0x9D => self.state[0] & 0x40 != 0,
            _ => self.state[1] & 2 != 0,
        }
    }

    fn is_busy(&self, now: f64) -> bool {
        now < self.busy_until
    }

    /// Whether a place is protected by the bits for that in its state. Only the usual forms: a part
    /// from the top or from the bottom, by blocks of 64 KB.
    fn is_protected(&self, at: u32) -> bool {
        let blocks = u32::from(self.state[0] >> 2 & 7);
        if blocks == 0 {
            return false;
        }
        let count = ((self.size >> 7) << blocks).min(self.size);
        let is_low = self.state[0] & 0x20 != 0;
        if is_low { at < count } else { at >= self.size - count }
    }

    fn wide(&self) -> u32 {
        if self.has_wide_addresses { 4 } else { 3 }
    }

    /// The byte that follows so many others that it has given for a command.
    fn reads(&self, now: f64, command: u8, k: u32) -> u8 {
        let size = self.size.trailing_zeros() as u8;
        match command {
            0x05 => self.state[0] & 0xFC | u8::from(self.can_write) << 1 | u8::from(self.is_busy(now)),
            0x35 => self.state[1],
            0x15 => self.state[2],
            0x9F => self.id[k as usize % 3],
            0x90 => [self.id[0], size - 1][(self.at + k) as usize % 2],
            0xAB => size - 1,
            // A number of its own.
            0x4B => [0xD1, 0x62, 0x3C, 0x5A, 0x17, 0x2E, 0x84, 0x39][k as usize % 8],
            _ => self.cells.get((self.at + k) % self.size),
        }
    }

    /// How many bytes come behind a command before it gives something. None if it never does.
    fn before(&self, command: u8) -> Option<u32> {
        Some(match command {
            0x05 | 0x35 | 0x15 | 0x9F => 0,
            0x90 | 0xAB => 3,
            0x4B => 4,
            0x03 => self.wide(),
            0x0B => self.wide() + 1,
            _ => return None,
        })
    }
}

impl Swaps for Memory {
    fn begins(&mut self, _now: f64) {
        (self.command, self.count, self.at) = (None, 0, 0);
        self.page.clear();
    }

    fn swaps(&mut self, now: f64, byte: u8) -> Option<u8> {
        let Some(command) = self.command else {
            // While it is busy it only tells its state, and asleep it only wakes up.
            let is_deaf = self.is_busy(now) && !matches!(byte, 0x05 | 0x35 | 0x15)
                || self.sleeps && byte != 0xAB;
            self.command = Some(if is_deaf { 0 } else { byte });
            if matches!(byte, 0x32 | 0x92 | 0x94 | 0x38) && !is_deaf {
                self.misses = Some("commands that write over four lines at once");
            }
            if is_quad(byte) && !self.has_four() {
                self.command = Some(0);
                self.misses = Some("four lines at once before the bit in its state that switches them on is set");
            }
            let first = self.before(byte) == Some(0) && !is_deaf;
            return first.then(|| self.reads(now, byte, 0));
        };
        if command == 0 {
            return None;
        }
        self.count += 1;
        let wide = self.wide();
        let has_address =
            matches!(command, 0x02 | 0x03 | 0x0B | 0x20 | 0x52 | 0xD8) && self.count <= wide
                || command == 0x90 && self.count <= 3;
        if has_address {
            self.at = self.at << 8 | u32::from(byte);
        } else if matches!(command, 0x02 | 0x01 | 0x31 | 0x11) {
            self.page.push(byte);
        }
        let before = self.before(command)?;
        (self.count >= before).then(|| self.reads(now, command, self.count - before))
    }

    fn ends(&mut self, now: f64, bits: u8) {
        let Some(command) = self.command.take() else { return };
        // Whatever changes something only counts if it ends with a whole byte.
        if bits != 0 {
            return;
        }
        let has_address = self.count >= self.wide();
        let at = self.at % self.size;
        let may_reset = std::mem::replace(&mut self.may_reset, command == 0x66);
        match command {
            0x06 | 0x50 => self.can_write = true,
            0x04 => self.can_write = false,
            0xB9 => self.sleeps = true,
            0xAB => self.sleeps = false,
            0xB7 => self.has_wide_addresses = self.size > 1 << 24,
            0xE9 => self.has_wide_addresses = false,
            0x99 if may_reset => {
                (self.can_write, self.has_wide_addresses) = (false, false);
                self.busy_until = now + 30e-6;
            }
            0x02 if self.can_write && has_address && !self.page.is_empty() => {
                self.can_write = false;
                if self.is_protected(at) {
                    return;
                }
                let page = at / PAGE as u32 * PAGE as u32;
                for (k, byte) in (0..).zip(std::mem::take(&mut self.page)) {
                    // Only ones can become zeros.
                    let at = page + (at + k) % PAGE as u32;
                    self.cells.set(at, self.cells.get(at) & byte);
                }
                self.busy_until = now + PROGRAMS;
            }
            0x20 | 0x52 | 0xD8 if self.can_write && has_address => {
                self.can_write = false;
                let (size, takes) = ERASES[match command {
                    0x20 => 0,
                    0x52 => 1,
                    _ => 2,
                }];
                if !self.is_protected(at) {
                    self.cells.erase(at / size * size, size);
                    (0..size).step_by(0x1000).for_each(|k| self.worn.add(at / size * size + k));
                    self.busy_until = now + takes;
                }
            }
            0xC7 | 0x60 if self.can_write => {
                self.can_write = false;
                if self.state[0] & 0x1C == 0 {
                    self.cells = Cells::default();
                    (0..self.size).step_by(0x1000).for_each(|k| self.worn.add(k));
                    self.busy_until = now + ERASES_MEGA * f64::from(self.size >> 20);
                }
            }
            0x01 | 0x31 | 0x11 if self.can_write => {
                self.can_write = false;
                // With the first bit of protection set, the pin decides.
                if self.state[0] & 0x80 != 0 && !self.is_free {
                    return;
                }
                let first = [0x01, 0x31, 0x11].iter().position(|c| *c == command).unwrap_or(0);
                for (own, new) in self.state[first..].iter_mut().zip(&self.page) {
                    *own = *new;
                }
                self.state[0] &= 0xFC;
                self.busy_until = now + SETS;
            }
            _ => {}
        }
    }
}

impl Act for Flash {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, _now: f64, _is_on: bool, out: &mut Vec<Change>) {
        out.push(Change { pin: OUT, to: Drive::Off, after: 0.0 });
        self.bus = Bus::default();
        self.wide.rest();
        self.is_held = false;
        let own = &mut self.own;
        (own.can_write, own.sleeps, own.busy_until) = (false, false, 0.0);
        (own.command, own.has_wide_addresses, own.is_free) = (None, false, true);
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        if let Some(k) = LINES.iter().position(|l| *l == pin) {
            self.wide.line(k, is_high);
        }
        match pin {
            CS => {
                self.wide.end(LINES, out);
                let was_on = self.bus.is_selected();
                self.bus.select(now, !is_high, Some(OUT), &mut self.own, out);
                if let Some(command) = self.wide.stays().filter(|_| !is_high && !was_on) {
                    self.own.command = Some(command);
                    self.wide.begin(command, self.own.wide(), self.own.is_micron());
                }
            }
            IN => self.bus.data(is_high),
            CLOCK if self.wide.is_on() => {
                self.wide.clock(is_high, &self.own.cells, self.own.size, LINES, out);
                self.bus.passes(is_high);
            }
            CLOCK if !self.is_held => {
                self.wide.clock(is_high, &self.own.cells, self.own.size, LINES, out);
                self.bus.clock(now, is_high, Some(OUT), &mut self.own, out);
                if let Some(command) = self.own.command.filter(|c| self.own.count == 0 && is_high && is_wide(*c)) {
                    self.wide.begin(command, self.own.wide(), self.own.is_micron());
                }
            }
            PROTECTS => self.own.is_free = is_high,
            // With the bit for four lines set, this pin is one of them.
            HOLDS => self.is_held = !is_high && !self.own.has_four() && !self.wide.is_on() && self.bus.is_selected(),
            _ => {}
        }
    }

    fn talk(&self, clock: usize, data: usize) -> Talk {
        if self.is_held || self.wide.is_on() || (clock, data) != (CLOCK, IN) {
            return Talk::Edges;
        }
        self.bus.talk(true)
    }

    fn bytes(&mut self, now: f64, bit: f64, bytes: &[u8], answers: &mut [Option<u8>], out: &mut Vec<Change>) {
        self.bus.bytes(now, bit, bytes, answers, Some(OUT), &mut self.own, out);
    }

    fn fill(&mut self, bytes: &[u8]) -> bool {
        let own = &mut self.own;
        own.cells.erase(0, own.size);
        // Erased places needn't be kept.
        (0..own.size).zip(bytes).filter(|b| *b.1 != 0xFF).for_each(|(at, b)| own.cells.set(at, *b));
        true
    }

    fn misses(&self) -> Option<&'static str> {
        self.own.misses
    }

    fn worn(&self) -> Option<(u32, usize)> {
        self.own.worn.told()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends bytes, and gives what came back.
    fn swap(chip: &mut Flash, now: &mut f64, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut line = false;
        let mut back = Vec::new();
        chip.edge(*now, CS, false, &mut out);
        for byte in bytes {
            let mut got = 0;
            for k in (0..8).rev() {
                chip.edge(*now, IN, byte >> k & 1 != 0, &mut out);
                *now += 5e-8;
                out.drain(..).filter(|c| c.pin == OUT).for_each(|c| line = c.to == crate::Drive::High);
                chip.edge(*now, CLOCK, true, &mut out);
                got = got << 1 | u8::from(line);
                *now += 5e-8;
                chip.edge(*now, CLOCK, false, &mut out);
            }
            back.push(got);
        }
        chip.edge(*now, CS, true, &mut out);
        *now += 1e-7;
        back
    }

    #[test]
    fn flash_is_written_and_erased_as_a_real_one() {
        let mut chip = Flash::new("W25Q32JVSS");
        let mut now = 0.0;
        chip.power(0.0, true, &mut Vec::new());
        chip.edge(0.0, CS, true, &mut Vec::new());
        assert_eq!(swap(&mut chip, &mut now, &[0x9F, 0, 0, 0])[1..], [0xEF, 0x40, 0x16]);
        // Without leave to write, nothing happens.
        swap(&mut chip, &mut now, &[0x02, 0, 0, 0xFE, 1, 2, 3]);
        assert_eq!(swap(&mut chip, &mut now, &[0x03, 0, 0, 0xFE, 0])[4], 0xFF);
        swap(&mut chip, &mut now, &[0x06]);
        assert_eq!(swap(&mut chip, &mut now, &[0x05, 0])[1], 2);
        swap(&mut chip, &mut now, &[0x02, 0, 0, 0xFE, 1, 2, 3]);
        assert_eq!(swap(&mut chip, &mut now, &[0x05, 0, 0])[1..], [1, 1], "busy");
        now += 1e-3;
        // The third byte went to the start of the page.
        assert_eq!(swap(&mut chip, &mut now, &[0x0B, 0, 0, 0xFE, 0, 0, 0, 0])[5..], [1, 2, 0xFF]);
        assert_eq!(swap(&mut chip, &mut now, &[0x03, 0, 0, 0, 0])[4], 3);
        swap(&mut chip, &mut now, &[0x06]);
        swap(&mut chip, &mut now, &[0x20, 0, 0x0A, 0]);
        now += 0.05;
        assert_eq!(swap(&mut chip, &mut now, &[0x03, 0, 0, 0, 0])[4], 0xFF);
        // Only clearing wears it out: one sector, once.
        assert_eq!(chip.worn(), Some((1, 1)));
    }

    /// A talk over several lines: the command over one, then so many lines and edges for each group of bits.
    fn read_wide(chip: &mut Flash, now: &mut f64, begin: &[u8], into: usize, rest: &[u8], skips: u32, lines: usize, is_double: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut seen = [true; 4];
        let mut clock = false;
        let mut tick = |chip: &mut Flash, now: &mut f64, seen: &mut [bool; 4]| {
            *now += 1e-8;
            clock = !clock;
            chip.edge(*now, CLOCK, clock, &mut out);
            for c in out.drain(..).filter(|c| c.to != Drive::Off) {
                seen[LINES.iter().position(|l| *l == c.pin).expect("a line")] = c.to == Drive::High;
            }
        };
        chip.edge(*now, CS, false, &mut Vec::new());
        for byte in begin {
            for k in (0..8).rev() {
                chip.edge(*now, IN, byte >> k & 1 != 0, &mut Vec::new());
                tick(chip, now, &mut seen);
                tick(chip, now, &mut seen);
            }
        }
        for byte in rest {
            for k in (0..8 / into).rev() {
                (0..into).for_each(|l| chip.edge(*now, LINES[l], byte >> (k * into + l) & 1 != 0, &mut Vec::new()));
                tick(chip, now, &mut seen);
                if !is_double {
                    tick(chip, now, &mut seen);
                }
            }
        }
        (0..2 * skips).for_each(|_| tick(chip, now, &mut seen));
        let mut all = Vec::new();
        for _ in 0..3 {
            let mut byte = 0;
            for _ in 0..8 / lines {
                byte = (0..lines).rev().fold(byte, |b, l| b << 1 | u8::from(seen[l]));
                tick(chip, now, &mut seen);
                if !is_double {
                    tick(chip, now, &mut seen);
                }
            }
            all.push(byte);
        }
        chip.edge(*now, CS, true, &mut Vec::new());
        *now += 1e-7;
        all
    }

    #[test]
    fn flash_is_read_over_two_and_four_lines() {
        let mut chip = Flash::new("W25Q128JVSIQ");
        let mut now = 0.0;
        chip.power(0.0, true, &mut Vec::new());
        for pin in [CS, PROTECTS, HOLDS] {
            chip.edge(0.0, pin, true, &mut Vec::new());
        }
        let text: Vec<u8> = (0..=255).map(|k: u8| k.wrapping_mul(37) ^ 0x5A).collect();
        assert!(chip.fill(&text));
        let want = &text[0x21..0x24];
        assert_eq!(read_wide(&mut chip, &mut now, &[0x3B, 0, 0, 0x21, 0], 1, &[], 0, 2, false), want);
        assert_eq!(read_wide(&mut chip, &mut now, &[0x6B, 0, 0, 0x21, 0], 1, &[], 0, 4, false), want);
        assert_eq!(read_wide(&mut chip, &mut now, &[0xBB], 2, &[0, 0, 0x21, 0xFF], 0, 2, false), want);
        assert_eq!(read_wide(&mut chip, &mut now, &[0xEB], 4, &[0, 0, 0x21, 0xA5], 4, 4, false), want);
        // It was told to go on without the command, and now no longer.
        assert_eq!(read_wide(&mut chip, &mut now, &[], 4, &[0, 0, 0x22, 0xFF], 4, 4, false), &text[0x22..0x25]);
        assert_eq!(read_wide(&mut chip, &mut now, &[0xBD], 2, &[0, 0, 0x21, 0xFF], 4, 2, true), want);
        assert_eq!(read_wide(&mut chip, &mut now, &[0xED], 4, &[0, 0, 0x21, 0xFF], 7, 4, true), want);
        assert_eq!(swap(&mut chip, &mut now, &[0x9F, 0, 0, 0])[1..], [0xEF, 0x40, 0x18]);
        // Another one has to be told first that it has four lines.
        let mut chip = Flash::new("W25Q128JVSIM");
        chip.power(0.0, true, &mut Vec::new());
        chip.edge(0.0, CS, true, &mut Vec::new());
        assert!(chip.fill(&text));
        assert_eq!(read_wide(&mut chip, &mut now, &[0xEB], 4, &[0, 0, 0x21, 0xFF], 4, 4, false), [0xFF; 3]);
        assert!(chip.misses().is_some());
        swap(&mut chip, &mut now, &[0x06]);
        swap(&mut chip, &mut now, &[0x31, 2]);
        now += 1.0;
        assert_eq!(read_wide(&mut chip, &mut now, &[0xEB], 4, &[0, 0, 0x21, 0xFF], 4, 4, false), want);
    }

    #[test]
    fn sizes_follow_from_names() {
        for (name, bytes) in [
            ("24C02", 256),
            ("24LC256-I/SN", 32 << 10),
            ("AT24C512", 64 << 10),
            ("AT24CM02-SSHD-B", 256 << 10),
            ("24AA025E48T-I", 256),
            ("AT24CS01_SOIC8", 128),
        ] {
            assert_eq!(Eeprom::new(name).size, bytes, "{name}");
        }
        for (name, megabytes) in [
            ("W25Q32JVSS", 4),
            ("W25Q80DV_USON", 1),
            ("W25Q128JVSIQ", 16),
            ("MT25QU512ABB8ESF", 64),
            ("S25FL064L", 8),
            ("MX25L3233F", 4),
            ("GD25Q16C", 2),
        ] {
            assert_eq!(Flash::new(name).own.size, megabytes << 20, "{name}");
        }
    }

    #[test]
    fn flash_tells_who_it_is() {
        for (name, id) in [
            ("W25Q32JVSSIQ", [0xEF, 0x40, 0x16]),
            ("W25Q128JVSIM", [0xEF, 0x70, 0x18]),
            ("W25Q16JWSNIM", [0xEF, 0x80, 0x15]),
            ("W25Q16DWSSIG", [0xEF, 0x60, 0x15]),
            ("W25Q512JVEIQ", [0xEF, 0x40, 0x20]),
            ("W25Q01JVZEIQ", [0xEF, 0x40, 0x21]),
            ("W25X05CLSNIG", [0xEF, 0x30, 0x10]),
            ("MX25L25645GM2I", [0xC2, 0x20, 0x19]),
            ("MX25L51245GMI", [0xC2, 0x20, 0x1A]),
            ("MX25U3235F", [0xC2, 0x25, 0x36]),
            ("MX25V8035FM1I", [0xC2, 0x23, 0x14]),
            ("GD25LQ32E", [0xC8, 0x60, 0x16]),
            ("MT25QL512ABB", [0x20, 0xBA, 0x20]),
            ("IS25LQ040B", [0x9D, 0x40, 0x13]),
            ("IS25LP128F", [0x9D, 0x60, 0x18]),
            ("AT25DF041A", [0x1F, 0x44, 1]),
            ("AT25DF321", [0x1F, 0x47, 0]),
            ("AT25SF321B", [0x1F, 0x87, 1]),
            ("S25FL064L", [0x01, 0x60, 0x17]),
            ("S25FL116K", [0x01, 0x40, 0x15]),
            ("S25FL127S", [0x01, 0x20, 0x18]),
            ("S25FL256SAGMFI", [0x01, 0x02, 0x19]),
            ("SST26VF064B", [0xBF, 0x26, 0x43]),
            ("SST25VF080B", [0xBF, 0x25, 0x8E]),
            ("SST25WF040", [0xBF, 0x25, 4]),
            ("EN25QH16A", [0x1C, 0x70, 0x15]),
            ("XM25QH64C", [0x20, 0x70, 0x17]),
            ("M25P40", [0x20, 0x20, 0x13]),
        ] {
            assert_eq!(who(name).1, id, "{name}");
        }
    }

    #[test]
    fn some_eeproms_have_a_number_of_their_own() {
        let mut chip = Eeprom::new("AT24CS02-SSHM");
        assert!(chip.answers(0.0, 0x58) && !chip.answers(0.0, 0x59));
        chip.begins(0.0, 0x58, false);
        chip.takes(0.0, 0x80);
        chip.begins(0.0, 0x58, true);
        let number: Vec<u8> = (0..17).map(|_| chip.gives(0.0)).collect();
        assert!(number[0] == 0x5C && number[16] == 0xFF, "{number:X?}");
        let mut chip = Eeprom::new("24AA025E48T-I/OT");
        assert!(!chip.answers(0.0, 0x58));
        chip.begins(0.0, 0x50, false);
        chip.takes(0.0, 0xFA);
        assert!(!chip.takes(0.0, 1), "nobody changes it");
        chip.begins(0.0, 0x50, true);
        assert_eq!([0; 3].map(|_| chip.gives(0.0)), [0x00, 0x04, 0xA3]);
        // The bank of this one stands where others have A2.
        let mut chip = Eeprom::new("24LC1025-I/SM");
        assert!(chip.answers(0.0, 0x50) && chip.answers(0.0, 0x54) && !chip.answers(0.0, 0x51));
        chip.begins(0.0, 0x54, false);
        [0, 7, 9].map(|b| chip.takes(0.0, b));
        chip.ends(0.0);
        assert_eq!(chip.cells.get(0x1_0007), 9);
    }

    #[test]
    fn a_16_kbit_eeprom_has_part_of_its_address_in_that_of_the_chip() {
        let mut chip = Eeprom::new("24C16");
        assert!((0x50..0x58).all(|a| chip.answers(0.0, a)));
        chip.begins(0.0, 0x53, false);
        chip.takes(0.0, 0x1F);
        chip.takes(0.0, 7);
        chip.takes(0.0, 8);
        chip.ends(0.0);
        assert!(!chip.answers(1e-3, 0x50), "busy");
        assert_eq!((chip.cells.get(0x31F), chip.cells.get(0x310)), (7, 8));
        assert_eq!(chip.worn(), Some((1, 1)));
    }
}
