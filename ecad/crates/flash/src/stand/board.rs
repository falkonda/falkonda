//! A board on a table that isn't there: a chip with its real program, from the simulation, and around it what a probe
//! sees of it. So what we write to it is run as a processor does, and its flash is as slow and as strict as a real one.

use ecad_mcu::{Arm, Chip, Core, Esp, Firmware, Halt, Stop};

/// What a debugger reads and writes in the core itself (ARMv6-M and ARMv7-M, "Debug registers in the SCS").
const DHCSR: u32 = 0xE000_EDF0;
const DCRSR: u32 = 0xE000_EDF4;
const DCRDR: u32 = 0xE000_EDF8;
const DEMCR: u32 = 0xE000_EDFC;
const DFSR: u32 = 0xE000_ED30;
const AIRCR: u32 = 0xE000_ED0C;
/// Where an STM32 says who it is, and whether it waits for a debugger.
const DBGMCU: u32 = 0xE004_2000;

/// What one access takes over the wire, and what the computer needs to send a new piece, in seconds.
const ACCESS: f64 = 12e-6;
const PIECE: f64 = 0.5e-3;

/// What is wrong with the board, to try every sentence.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Faults {
    /// It has no power.
    pub is_off: bool,
    /// After so many bytes or accesses the cable is gone.
    pub lost_after: Option<u64>,
    /// This place of the flash takes nothing any more.
    pub worn: Option<u32>,
    /// Somebody else has the probe or port open.
    pub is_taken: bool,
    /// This user may not use it.
    pub is_forbidden: bool,
}

pub struct Board {
    pub chip: Chip,
    pub core: Core,
    quartz: Option<f64>,
    pub faults: Faults,
    /// Nobody may read its flash from outside.
    pub is_locked: bool,
    /// Accesses so far.
    pub count: u64,
    time: f64,
    is_held: bool,
    /// Parts of `DHCSR`, `DEMCR` and `DFSR`.
    control: u32,
    catches: u32,
    causes: u32,
    value: u32,
    was_reset: bool,
    /// The register of an STM32 that stops its clocks for a debugger.
    stops: u32,
    /// How many keys for its settings were right, and whether they are open.
    keys: usize,
    is_open: bool,
    /// All of its flash from the first byte on, while a loader has it, and always for those that no probe can write here.
    store: Vec<u8>,
    /// Its own loader runs, not the program.
    is_loading: bool,
    /// There is nothing on it that could run.
    is_blank: bool,
    /// When somebody looked last.
    last: std::time::Instant,
}

/// Bytes of the flash of this chip, or of the one beside it.
pub fn size(chip: &Chip) -> u32 {
    match chip {
        Chip::Esp(kind) => kind.flash.unwrap_or(4 << 20) as u32,
        Chip::Pico => 2 << 20,
        _ => chip.flash().map_or(0, |f| f.1),
    }
}

fn plain(bytes: Vec<u8>) -> Firmware {
    Firmware { pieces: vec![(0, bytes)], is_plain: true, ..Firmware::default() }
}

impl Board {
    /// One with this program on it, or an empty one, and with a quartz of so many hertz.
    pub fn new(chip: Chip, program: Option<&Firmware>, quartz: Option<f64>) -> Result<Board, String> {
        let mut store = Vec::new();
        let core = match (program, &chip) {
            (None, Chip::Esp(kind)) => Core::Esp(Box::new(Esp::empty(*kind, quartz))),
            // A jump to itself.
            (None, Chip::Avr(_)) => chip.start(&plain(vec![0xFF, 0xCF]), quartz)?,
            (Some(firmware), _) => chip.start(firmware, quartz)?,
            (None, Chip::Stm32(c)) => Core::Arm(Box::new(Arm::new(&[], *c, quartz))),
            (None, Chip::Nrf(c)) => Core::Arm(Box::new(Arm::nrf(&[], *c, quartz, 0, &[]))),
            (None, Chip::Pico) => Core::Pico(Box::new(ecad_mcu::Pico::new(&[], 2 << 20, quartz))),
        };
        if let Chip::Esp(_) | Chip::Avr(_) = &chip {
            store = vec![0xFF; size(&chip) as usize];
            for (at, bytes) in match (program, &chip) {
                (Some(firmware), Chip::Esp(kind)) => Esp::for_flash(firmware, *kind)?,
                (Some(firmware), _) => vec![(0, firmware.image(0, size(&chip) as usize))],
                _ => Vec::new(),
            } {
                store[at as usize..][..bytes.len()].copy_from_slice(&bytes);
            }
        }
        let time = core.now();
        Ok(Board {
            chip,
            core,
            quartz,
            faults: Faults::default(),
            is_locked: false,
            count: 0,
            time,
            is_held: false,
            control: 0,
            catches: 0,
            causes: 0,
            value: 0,
            was_reset: true,
            stops: 0,
            keys: 0,
            is_open: false,
            store,
            is_loading: false,
            is_blank: program.is_none(),
            last: std::time::Instant::now(),
        })
    }

    /// Something goes over the cable. False once it is lost.
    pub fn send(&mut self) -> bool {
        self.count += 1;
        self.faults.lost_after.is_none_or(|k| self.count <= k)
    }

    pub fn is_held(&self) -> bool {
        self.is_held
    }

    /// Time goes by, and the chip does what it does in it.
    pub fn pass(&mut self, seconds: f64) {
        self.time += seconds;
        if self.is_loading || self.is_blank && !self.can_probe() {
            return;
        }
        if self.is_held {
            return self.core.rest(self.time);
        }
        loop {
            match self.core.run(self.time) {
                Stop::Time => return,
                Stop::Halt => {
                    let is_bkpt = matches!(self.core.probe().why, Some((_, Halt::Program)));
                    self.causes |= if is_bkpt { 2 } else { 1 };
                    self.is_held = true;
                    return self.core.rest(self.time);
                }
                Stop::Sample(..) => self.core.give(0.5),
                Stop::Bytes => {
                    let count = self.core.message().map_or(0, |m| m.bytes.len());
                    self.core.reply(&vec![Some(0xFF); count]);
                }
                Stop::Tones => self.core.tones_are_taken(),
                _ => {}
            }
        }
    }

    /// The program runs as fast as the clock on the wall. Whoever looks says so, and after a longer pause it goes on from there.
    pub fn live(&mut self) {
        let now = self.last.elapsed().min(std::time::Duration::from_millis(200));
        self.last = std::time::Instant::now();
        if !self.is_loading {
            self.pass(now.as_secs_f64());
        }
    }

    /// A new piece comes from the computer.
    pub fn wait_for_computer(&mut self) {
        self.pass(PIECE);
    }

    /// The reset pin, or the debugger asks for it. Gives whether it stands at its first instruction.
    pub fn reset(&mut self) {
        if matches!(self.chip, Chip::Stm32(c) if !c.is_big()) && self.is_open {
            (self.is_open, self.keys) = (false, 0);
        }
        self.core.reset(false);
        self.was_reset = true;
        self.is_held = self.control & 1 != 0 && self.catches & 1 != 0;
        if self.is_held {
            self.causes |= 8;
            if let Core::Pico(p) = &mut self.core {
                p.hold();
            }
        }
        self.core.probe_mut().is_on = self.control & 1 != 0;
    }

    /// The number of its debug port (`DPIDR`), and that of the way to its memory (`IDR`).
    pub fn numbers(&self) -> (u32, u32) {
        match &self.chip {
            Chip::Stm32(c) if !c.is_big() => (0x1BA0_1477, 0x1477_0011),
            Chip::Pico => (0x0BC1_2477, 0x0477_0031),
            _ => (0x2BA0_1477, 0x2477_0011),
        }
    }

    /// Whether a probe can hold and write this one here.
    fn can_probe(&self) -> bool {
        matches!(self.chip, Chip::Stm32(_) | Chip::Nrf(_) | Chip::Pico)
    }

    pub fn is_loading(&self) -> bool {
        self.is_loading
    }

    /// Its own loader takes over.
    pub fn enter(&mut self) {
        if !std::mem::replace(&mut self.is_loading, true) && self.can_probe() {
            let from = self.chip.flash().map_or(0, |f| f.0);
            self.store = self.core.peek(0, from, size(&self.chip)).unwrap_or_else(|| vec![0xFF; size(&self.chip) as usize]);
        }
    }

    /// The loader is done, and what is in the flash now begins.
    pub fn leave(&mut self) {
        if !std::mem::take(&mut self.is_loading) {
            return;
        }
        self.is_blank = true;
        if let Ok(core) = self.chip.start(&plain(crate::link::trimmed(self.store.clone())), self.quartz) {
            (self.core, self.is_blank) = (core, false);
            self.time = self.core.now();
        } else if let Ok(empty) = Board::new(self.chip, None, self.quartz) {
            self.core = empty.core;
            self.time = self.core.now();
        }
    }

    /// The flash as its loader has it.
    pub fn store(&mut self) -> &mut Vec<u8> {
        &mut self.store
    }

    pub fn erase(&mut self, at: u32, count: u32) -> bool {
        let (at, count) = (at as usize, count as usize);
        self.store.get_mut(at..at + count).map(|s| s.fill(0xFF)).is_some()
    }

    /// Writing only takes ones away.
    pub fn burn(&mut self, at: u32, bytes: &[u8]) -> bool {
        let worn = self.faults.worn;
        let Some(to) = self.store.get_mut(at as usize..at as usize + bytes.len()) else { return false };
        for (k, (to, from)) in to.iter_mut().zip(bytes).enumerate() {
            if worn != Some(at + k as u32) {
                *to &= from;
            }
        }
        true
    }

    fn is_flash(&self, at: u32) -> bool {
        match self.chip.flash() {
            Some((from, _)) => at & 0xF000_0000 == from & 0xF000_0000 && at & 0x0FFF_FFFF >= from & 0x0FFF_FFFF && at >> 24 != 0x1F,
            None => false,
        }
    }

    fn idcode(&self) -> u32 {
        match &self.chip {
            Chip::Stm32(c) if !c.is_big() => if c.flash <= 0x8000 { 0x1000_6412 } else { 0x2003_6410 },
            _ => 0,
        }
    }

    /// Reads a word. None if nothing may be read there.
    pub fn read(&mut self, at: u32) -> Option<u32> {
        self.pass(ACCESS);
        let at = at & !3;
        let is_stm = matches!(self.chip, Chip::Stm32(_));
        let is_first = matches!(&self.chip, Chip::Stm32(c) if !c.is_big());
        Some(match at {
            DHCSR => {
                let sleeps = self.core.trouble().is_some();
                let reset = u32::from(std::mem::take(&mut self.was_reset));
                self.control & 0xF | 1 << 16 | u32::from(self.is_held) << 17 | u32::from(sleeps) << 19 | reset << 25
            }
            DCRSR => 0,
            DCRDR => self.value,
            DEMCR => self.catches,
            DFSR => self.causes,
            DBGMCU if is_first => self.idcode(),
            0xE004_2004 if is_stm => self.stops,
            0x4002_201C if is_first => 0x03FF_FFFC | u32::from(self.is_locked) << 1,
            0x4002_2010 if is_first => self.peek(at)? | u32::from(self.is_open) << 9,
            0x4002_3C14 if is_stm && !is_first => 0x0FFF_00EC | if self.is_locked { 0x5500 } else { 0xAA00 } | u32::from(!self.is_open),
            _ if self.is_locked && self.is_flash(at) => return None,
            _ => self.peek(at)?,
        })
    }

    fn peek(&mut self, at: u32) -> Option<u32> {
        let mut all = self.core.peek(0, at, 4)?;
        if let Some(worn) = self.faults.worn.filter(|w| w & !3 == at) {
            all[(worn & 3) as usize] = 0xFF;
        }
        Some(u32::from_le_bytes(all.try_into().ok()?))
    }

    /// Writes one, two or four bytes. False if nothing may be written there.
    pub fn write(&mut self, at: u32, count: u32, value: u32) -> bool {
        self.pass(ACCESS);
        let is_first = matches!(&self.chip, Chip::Stm32(c) if !c.is_big());
        let is_four = matches!(&self.chip, Chip::Stm32(c) if c.is_big());
        match at {
            DHCSR => {
                if value >> 16 == 0xA05F {
                    self.hold(value);
                }
            }
            DCRSR => {
                let Some(which) = register(value & 0x7F) else { return true };
                if value >> 16 & 1 != 0 {
                    self.core.set_register(0, which, self.value.into());
                } else {
                    self.value = self.core.registers(0).get(which).map_or(0, |r| r.value as u32);
                }
            }
            DCRDR => self.value = value,
            DEMCR => self.catches = value,
            DFSR => self.causes &= !value,
            AIRCR if value >> 16 == 0x05FA && value & 5 != 0 => self.reset(),
            0xE004_2004 if is_first || is_four => self.stops = value,
            // The settings of an STM32F1: two keys, erase, then the one number that opens it. That erases its flash.
            0x4002_2008 if is_first => self.key(value, [0x4567_0123, 0xCDEF_89AB]),
            0x1FFF_F800 if is_first && self.is_open && count == 2 && value & 0xFFFF == 0x5AA5 && self.is_locked => self.open(),
            0x1FFF_F800..=0x1FFF_F80F if is_first && self.is_open => {}
            0x4002_3C08 if is_four => self.key(value, [0x0819_2A3B, 0x4C5D_6E7F]),
            0x4002_3C14 if is_four => {
                if self.is_open && value & 2 != 0 && value >> 8 & 0xFF == 0xAA && self.is_locked {
                    self.open();
                }
            }
            _ if self.is_locked && self.is_flash(at) => return false,
            _ => {
                let bytes = value.to_le_bytes();
                return self.core.poke(0, at, &bytes[..count as usize]);
            }
        }
        true
    }

    fn key(&mut self, value: u32, wanted: [u32; 2]) {
        self.keys = if wanted.get(self.keys) == Some(&value) { self.keys + 1 } else { usize::MAX };
        self.is_open = self.keys == 2;
    }

    /// Everything on it is erased, and then it isn't locked any more.
    pub fn open(&mut self) {
        let empty = Board::new(self.chip, None, self.quartz);
        if let Ok(empty) = empty {
            self.core = empty.core;
            self.core.rest(self.time);
            self.time = self.time.max(self.core.now());
        }
        self.is_locked = false;
    }

    fn hold(&mut self, value: u32) {
        self.control = value & 0xF;
        let is_asked = value & 1 != 0;
        self.core.probe_mut().is_on = is_asked;
        let was = std::mem::replace(&mut self.is_held, is_asked && value & 2 != 0);
        if self.is_held && !was {
            self.causes |= 1;
        }
        if was && !self.is_held {
            self.core.probe_mut().run();
        }
    }
}

/// The place in the list of the simulation of a register that a debugger names by this number.
fn register(number: u32) -> Option<usize> {
    match number {
        0..=16 => Some(number as usize),
        _ => None,
    }
}
