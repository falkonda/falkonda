//! Memories on SPI that are written byte by byte (EEPROM, FRAM, MRAM and SRAM), and the small ones
//! with three wires: 93C46 to 93C86.

use ecad_say::word;
use crate::memory::Cells;
use crate::{Act, Bus, Change, Drive, Model, PLAIN, Swaps, Talk, number_behind};

pub const MODELS: &[Model] = &[
    Model {
        names: &["25LC", "25AA", "25C##", "25CSM", "AT25", "CAT25", "BR25", "M95", "X25", "NV25", "AT25M",
            "FM25", "MB85RS", "MR25H", "MR20H", "CY15B", "23LC", "23K", "23A"],
        pins: &["CS|S|CE", "CLK|SCK|C|SCLK", "DI|SI|D|SDI|MOSI", "DO|SO|Q|SDO|MISO", "WP|W", "HOLD"],
        numbers: &[(8, &[1, 6, 5, 2, 3, 7]), (9, &[1, 6, 5, 2, 3, 7])],
        listens: &[0, 1, 2, 4, 5],
        ohms: 60.0,
        lacks: word!("its own number can't be asked for"),
        make: |name| Box::new(Store::new(name)),
        needs: 4,
        ..PLAIN
    },
    Model {
        names: &["93C", "93LC", "93AA", "AT93C", "M93C", "CAT93C", "BR93", "M93S", "93LCXX", "93AAXX", "93CXX"],
        pins: &["CS|S", "CLK|SK|SCLK|C", "DI|D", "DO|Q", "ORG"],
        numbers: &[(8, &[1, 2, 3, 4, 6]), (6, &[5, 4, 3, 1, 0]), (9, &[1, 2, 3, 4, 6])],
        listens: &[0, 1, 2, 4],
        ohms: 200.0,
        lacks: word!("writing all of it at once is missing"),
        make: |name| Box::new(Micro::new(name)),
        needs: 4,
        ..PLAIN
    },
];

const OUT: usize = 3;

#[derive(Clone, Debug)]
struct Store {
    own: Bytes,
    bus: Bus,
    is_held: bool,
}

#[derive(Clone, Debug)]
struct Bytes {
    cells: Cells,
    size: u32,
    page: u32,
    /// Bytes of an address, and whether one more bit of it stands in the command.
    wide: u32,
    /// Seconds to write.
    takes: f64,
    /// It needs no leave to write.
    is_free: bool,
    /// Its state can only be changed with this pin high, if its highest bit says so.
    is_open: bool,
    can_write: bool,
    state: u8,
    busy_until: f64,
    command: Option<u8>,
    count: u32,
    at: u32,
    new: Vec<(u32, u8)>,
}

impl Store {
    fn new(name: &str) -> Store {
        let name = name.to_uppercase();
        let is = |all: &[&str]| all.iter().any(|n| name.contains(n));
        let number = number_behind(&name, &["85RS", "25CSM", "25H", "20H", "25CL", "25V", "25", "95", "23LC", "23K", "23A"]);
        let is_mega = is(&["M01", "M02", "1M", "2M", "4M", "CSM04", "25H", "20H", "V10", "V20"]);
        let kilo = match number {
            Some(n @ (1 | 2 | 4 | 10 | 20 | 40)) if is_mega => if n >= 10 { n / 10 * 1024 } else { n * 1024 },
            Some(1024 | 1025) => 1024,
            Some(n) if [640, 320, 160, 80, 40, 20, 10].contains(&n) => n / 10,
            Some(n) => [512, 256, 128, 64, 32, 16, 8, 4, 2, 1].into_iter().find(|k| n.to_string().starts_with(&k.to_string())).unwrap_or(256),
            None => 256,
        };
        let is_ferro = is(&["85RS", "FM25", "CY15B", "25H", "20H"]);
        let is_ram = is(&["23LC", "23K", "23A"]);
        let own = Bytes {
            cells: Cells::default(),
            size: kilo * 128,
            page: match () {
                () if is_ferro || is_ram => kilo * 128,
                () if kilo <= 4 => 16,
                () if kilo <= 64 => 32,
                () if kilo <= 256 => 64,
                () if kilo == 512 => 128,
                () => 256,
            },
            wide: if kilo <= 4 { 1 } else if kilo <= 512 { 2 } else { 3 },
            takes: if is_ferro || is_ram { 0.0 } else { 5e-3 },
            is_free: is_ram,
            is_open: true,
            can_write: false,
            state: 0,
            busy_until: 0.0,
            command: None,
            count: 0,
            at: 0,
            new: Vec::new(),
        };
        Store { own, bus: Bus::default(), is_held: false }
    }
}

impl Bytes {
    fn shows_state(&self, now: f64) -> u8 {
        self.state | u8::from(self.can_write) << 1 | u8::from(now < self.busy_until)
    }

    /// A part from the top is protected by two bits of its state.
    fn is_protected(&self, at: u32) -> bool {
        let part = match self.state >> 2 & 3 {
            0 => return false,
            1 => self.size / 4,
            2 => self.size / 2,
            _ => self.size,
        };
        at >= self.size - part
    }
}

impl Swaps for Bytes {
    fn begins(&mut self, _now: f64) {
        (self.command, self.count, self.at) = (None, 0, 0);
        self.new.clear();
    }

    fn swaps(&mut self, now: f64, byte: u8) -> Option<u8> {
        let Some(command) = self.command else {
            let is_deaf = now < self.busy_until && byte != 5;
            // The ninth bit of the address of the smallest ones.
            let high = u32::from(self.wide == 1 && self.size > 256 && byte & 8 != 0);
            self.at = high;
            self.command = Some(if is_deaf { 0xFF } else { byte & !((high as u8) << 3) });
            return (byte == 5).then(|| self.shows_state(now));
        };
        self.count += 1;
        match command {
            5 => return Some(self.shows_state(now)),
            2 | 3 | 0x0B if self.count <= self.wide => {
                self.at = self.at << 8 | u32::from(byte);
                if self.count == self.wide {
                    self.at %= self.size;
                    if command == 3 {
                        return Some(self.cells.get(self.at));
                    }
                }
            }
            0x0B if self.count == self.wide + 1 => return Some(self.cells.get(self.at)),
            3 | 0x0B => {
                self.at = (self.at + 1) % self.size;
                return Some(self.cells.get(self.at));
            }
            2 => {
                self.new.push((self.at, byte));
                self.at = self.at / self.page * self.page + (self.at + 1) % self.page;
            }
            1 if self.count == 1 => self.new.push((0, byte)),
            _ => {}
        }
        None
    }

    fn ends(&mut self, now: f64, bits: u8) {
        if bits != 0 {
            return;
        }
        let may = self.can_write || self.is_free;
        match self.command.take() {
            Some(6) => self.can_write = true,
            Some(4) => self.can_write = false,
            Some(1) if may && !self.new.is_empty() => {
                self.can_write = false;
                if self.state & 0x80 == 0 || self.is_open {
                    self.state = self.new[0].1 & 0x8C;
                    self.busy_until = now + self.takes;
                }
            }
            Some(2) if may && !self.new.is_empty() => {
                self.can_write = false;
                for (at, byte) in std::mem::take(&mut self.new) {
                    if !self.is_protected(at) {
                        self.cells.set(at, byte);
                    }
                }
                self.busy_until = now + self.takes;
            }
            _ => {}
        }
    }
}

impl Act for Store {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, _now: f64, is_on: bool, out: &mut Vec<Change>) {
        out.push(Change { pin: OUT, to: Drive::Off, after: 0.0 });
        (self.bus, self.is_held) = (Bus::default(), false);
        (self.own.can_write, self.own.busy_until, self.own.command) = (false, 0.0, None);
        if !is_on && self.own.is_free {
            // Without power this kind forgets everything.
            self.own.cells = Cells::default();
        }
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        match pin {
            0 => self.bus.select(now, !is_high, Some(OUT), &mut self.own, out),
            1 if !self.is_held => self.bus.clock(now, is_high, Some(OUT), &mut self.own, out),
            2 => self.bus.data(is_high),
            4 => self.own.is_open = is_high,
            5 => self.is_held = !is_high && self.bus.is_selected(),
            _ => {}
        }
    }

    fn talk(&self, clock: usize, data: usize) -> Talk {
        if self.is_held || (clock, data) != (1, 2) { Talk::Edges } else { self.bus.talk(true) }
    }

    fn bytes(&mut self, now: f64, bit: f64, bytes: &[u8], answers: &mut [Option<u8>], out: &mut Vec<Change>) {
        self.bus.bytes(now, bit, bytes, answers, Some(OUT), &mut self.own, out);
    }
}

// 93C46 and its larger ones.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    /// Until the first bit that is set.
    Waits,
    /// The command and the address.
    Asks,
    Gives,
    /// Bits of what is to be written.
    Takes,
    Done,
}

#[derive(Clone, Debug)]
struct Micro {
    cells: Cells,
    /// In bytes.
    size: u32,
    /// Whether it has words of 16 bits. By its name, or by its pin.
    is_wide: bool,
    has_choice: bool,
    has_power: bool,
    can_write: bool,
    clock: bool,
    data: bool,
    is_selected: bool,
    step: Step,
    word: u32,
    count: u32,
    at: u32,
    /// What is written as it is let go of.
    new: Option<(u32, u32)>,
    is_clearing: bool,
    busy_until: f64,
    /// It tells at its pin when it is done.
    tells: bool,
}

impl Micro {
    fn new(name: &str) -> Micro {
        let name = name.to_uppercase();
        let number = number_behind(&name, &["93C", "93LC", "93AA", "93S", "BR93L", "BR93"]).unwrap_or(46);
        let kilo = match number % 100 {
            56 => 2,
            66 => 4,
            76 => 8,
            86 => 16,
            _ => 1,
        };
        // `93LC56B` has words, `93LC56A` bytes, and `93LC56C` a pin for that.
        let behind = name.find(&number.to_string()).and_then(|k| name[k..].chars().find(char::is_ascii_alphabetic));
        let is_marked = name.contains("93LC") || name.contains("93AA") || name.contains("93C");
        let letter = behind.filter(|_| is_marked);
        Micro {
            cells: Cells::default(),
            size: kilo * 128,
            is_wide: letter != Some('A'),
            has_choice: !matches!(letter, Some('A' | 'B')),
            has_power: false,
            can_write: false,
            clock: false,
            data: false,
            is_selected: false,
            step: Step::Waits,
            word: 0,
            count: 0,
            at: 0,
            new: None,
            is_clearing: false,
            busy_until: 0.0,
            tells: false,
        }
    }

    /// The bits of an address. The one of 2 Kbit has the same as that of 4 Kbit, and so on.
    fn wide(&self) -> u32 {
        let bits = match self.size {
            128 => 7,
            256 | 512 => 9,
            _ => 11,
        };
        bits - u32::from(self.is_wide)
    }

    fn get(&self, at: u32) -> u32 {
        let at = if self.is_wide { at * 2 } else { at } % self.size;
        match self.is_wide {
            true => u32::from(self.cells.get(at)) << 8 | u32::from(self.cells.get(at + 1)),
            false => u32::from(self.cells.get(at)),
        }
    }

    fn put(&mut self, at: u32, word: u32) {
        let at = if self.is_wide { at * 2 } else { at } % self.size;
        if self.is_wide {
            self.cells.set(at, (word >> 8) as u8);
            self.cells.set(at + 1, word as u8);
        } else {
            self.cells.set(at, word as u8);
        }
    }

    fn bits(&self) -> u32 {
        if self.is_wide { 16 } else { 8 }
    }

    /// A bit comes, and with it perhaps one of its own.
    fn takes(&mut self, out: &mut Vec<Change>) {
        match self.step {
            Step::Waits if self.data => (self.step, self.word, self.count) = (Step::Asks, 0, 0),
            Step::Asks => {
                (self.word, self.count) = (self.word << 1 | u32::from(self.data), self.count + 1);
                let wide = self.wide();
                if self.count < wide + 2 {
                    return;
                }
                self.at = self.word & ((1 << wide) - 1);
                (self.count, self.new) = (0, None);
                self.step = match self.word >> wide {
                    2 => {
                        self.word = self.get(self.at);
                        // A zero comes first.
                        out.push(Change { pin: OUT, to: Drive::Low, after: 1e-7 });
                        Step::Gives
                    }
                    1 => Step::Takes,
                    3 => {
                        self.new = Some((self.at, 0xFFFF));
                        Step::Done
                    }
                    _ => {
                        match self.at >> (wide - 2) {
                            0 => self.can_write = false,
                            3 => self.can_write = true,
                            2 => self.is_clearing = true,
                            _ => {}
                        }
                        Step::Done
                    }
                };
            }
            Step::Gives => {
                if self.count == self.bits() {
                    // The next ones follow.
                    self.at += 1;
                    (self.word, self.count) = (self.get(self.at), 0);
                }
                self.count += 1;
                let is_high = self.word >> (self.bits() - self.count) & 1 != 0;
                out.push(Change { pin: OUT, to: Drive::of(is_high), after: 1e-7 });
            }
            Step::Takes => {
                (self.word, self.count) = (self.word << 1 | u32::from(self.data), self.count + 1);
                if self.count == self.bits() {
                    (self.new, self.step) = (Some((self.at, self.word & 0xFFFF)), Step::Done);
                }
            }
            _ => {}
        }
    }
}

impl Act for Micro {
    fn copy(&self) -> Box<dyn Act> {
        Box::new(self.clone())
    }

    fn power(&mut self, _now: f64, is_on: bool, out: &mut Vec<Change>) {
        out.push(Change { pin: OUT, to: Drive::Off, after: 0.0 });
        (self.has_power, self.is_selected, self.can_write, self.tells) = (is_on, false, false, false);
        self.busy_until = 0.0;
    }

    fn edge(&mut self, now: f64, pin: usize, is_high: bool, out: &mut Vec<Change>) {
        match pin {
            0 if self.has_power && self.is_selected != is_high => {
                self.is_selected = is_high;
                if is_high {
                    self.step = Step::Waits;
                    if self.tells {
                        out.push(Change { pin: OUT, to: Drive::of(now >= self.busy_until), after: 1e-7 });
                    }
                    return;
                }
                out.push(Change { pin: OUT, to: Drive::Off, after: 1e-7 });
                let is_free = self.can_write && now >= self.busy_until;
                let clears = std::mem::take(&mut self.is_clearing);
                if let Some((at, word)) = self.new.take().filter(|_| is_free) {
                    self.put(at, word);
                    (self.busy_until, self.tells) = (now + 5e-3, true);
                } else if clears && is_free {
                    self.cells = Cells::default();
                    (self.busy_until, self.tells) = (now + 5e-3, true);
                }
            }
            1 if self.clock != is_high => {
                self.clock = is_high;
                if is_high && self.is_selected && now >= self.busy_until {
                    if self.step == Step::Waits && self.data {
                        self.tells = false;
                    }
                    self.takes(out);
                }
            }
            2 => self.data = is_high,
            4 if self.has_choice => self.is_wide = is_high,
            _ => {}
        }
    }

    fn due(&self) -> f64 {
        if self.is_selected && self.tells { self.busy_until.max(0.0) } else { f64::INFINITY }
    }

    fn wake(&mut self, _now: f64, out: &mut Vec<Change>) {
        self.tells = false;
        out.push(Change { pin: OUT, to: Drive::High, after: 0.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slave::tests::Line;

    /// Selects it and swaps bits, the first ones highest.
    fn swap(line: &mut Line, is_low: bool, bits: &[(u32, u32)]) -> u32 {
        line.edge(0, !is_low);
        line.rests(1e-6);
        let mut got = 0;
        for (word, count) in bits {
            for k in (0..*count).rev() {
                line.edge(2, word >> k & 1 != 0);
                line.rests(1e-6);
                if is_low {
                    got = got << 1 | u32::from(line.drive(OUT) == Drive::High);
                }
                line.edge(1, true);
                line.rests(1e-6);
                if !is_low {
                    got = got << 1 | u32::from(line.drive(OUT) == Drive::High);
                }
                line.edge(1, false);
                line.rests(1e-6);
            }
        }
        line.edge(0, is_low);
        line.rests(1e-6);
        got
    }

    #[test]
    fn an_eeprom_on_spi_keeps_bytes() {
        let mut line = Line::new("25LC256-I/SN");
        line.edge(0, true);
        line.edge(4, true);
        line.edge(1, false);
        swap(&mut line, true, &[(2, 8), (0x003F, 16), (0xAB, 8)]);
        assert_eq!(swap(&mut line, true, &[(3, 8), (0x003F, 16), (0, 8)]), 0xFF, "without leave");
        swap(&mut line, true, &[(6, 8)]);
        // The second one goes to the start of the page.
        swap(&mut line, true, &[(2, 8), (0x003F, 16), (0xABCD, 16)]);
        assert_eq!(swap(&mut line, true, &[(5, 8), (0, 8)]), 1);
        line.rests(6e-3);
        assert_eq!(swap(&mut line, true, &[(5, 8), (0, 8)]), 0);
        assert_eq!(swap(&mut line, true, &[(3, 8), (0x003F, 16), (0, 8)]), 0xAB);
        assert_eq!(swap(&mut line, true, &[(3, 8), (0, 16), (0, 8)]), 0xCD);
        // One of 4 Kbit has the ninth bit in its command, and FRAM never waits.
        let mut line = Line::new("25AA040A");
        line.edge(1, false);
        swap(&mut line, true, &[(6, 8)]);
        swap(&mut line, true, &[(0x0A, 8), (5, 8), (0x77, 8)]);
        line.rests(6e-3);
        assert_eq!(swap(&mut line, true, &[(0x0B, 8), (5, 8), (0, 8)]), 0x77);
        assert_eq!(swap(&mut line, true, &[(3, 8), (5, 8), (0, 8)]), 0xFF);
        let mut line = Line::new("MB85RS2MTAPNF");
        line.edge(1, false);
        swap(&mut line, true, &[(6, 8)]);
        swap(&mut line, true, &[(2, 8), (0x3FFFF, 24), (0x5A, 8)]);
        assert_eq!(swap(&mut line, true, &[(3, 8), (0x3FFFF, 24), (0, 8)]), 0x5A);
    }

    #[test]
    fn sizes_go_by_the_name() {
        for (name, kilo) in [("25LC1024", 1024), ("25AA640A", 64), ("AT25010B", 1), ("M95256-W", 256), ("CAT25040", 4),
            ("FM25V10", 1024), ("FM25CL64B", 64), ("MB85RS64V", 64), ("AT25M01", 1024), ("MR25H40", 4096), ("23LC1024", 1024),
            ("25LC080", 8), ("M95M01", 1024), ("MB85RS1MT", 1024)] {
            assert_eq!(Store::new(name).own.size / 128, kilo, "{name}");
        }
        for (name, size, is_wide) in [("93LC56B-I/SN", 256, true), ("93LC46A", 128, false), ("93LC66C", 512, true), ("93C86A", 2048, false)] {
            let own = Micro::new(name);
            assert_eq!((own.size, own.is_wide), (size, is_wide), "{name}");
        }
    }

    #[test]
    fn one_with_three_wires_keeps_words() {
        let mut line = Line::new("93LC56B-I/SN");
        line.edge(0, false);
        line.edge(1, false);
        // Leave to write, and a word to place 5.
        swap(&mut line, false, &[(0b1_0011_0000_00, 11)]);
        swap(&mut line, false, &[(0b101, 3), (5, 8), (0xBEEF, 16)]);
        line.edge(0, true);
        line.rests(1e-6);
        assert_eq!(line.drive(OUT), Drive::Low, "busy");
        line.rests(6e-3);
        assert_eq!(line.drive(OUT), Drive::High);
        line.edge(0, false);
        assert_eq!(swap(&mut line, false, &[(0b110, 3), (5, 8), (0, 16)]) & 0xFFFF, 0xBEEF);
        assert_eq!(swap(&mut line, false, &[(0b110, 3), (6, 8), (0, 16)]) & 0xFFFF, 0xFFFF);
    }
}
