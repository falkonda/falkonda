//! A board on a table that isn't there: a chip with its real program, from the simulation, and around it what a probe
//! sees of it. So what we write to it is run as a processor does, and its flash is as slow and as strict as a real one.

use ecad_mcu::{Arm, Chip, Core, Firmware, Halt, Stop};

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
}

impl Board {
    /// One with this program on it, or an empty one, and with a quartz of so many hertz.
    pub fn new(chip: Chip, program: Option<&Firmware>, quartz: Option<f64>) -> Result<Board, String> {
        let core = match (program, &chip) {
            (Some(firmware), _) => chip.start(firmware, quartz)?,
            (None, Chip::Stm32(c)) => Core::Arm(Box::new(Arm::new(&[], *c, quartz))),
            (None, Chip::Nrf(c)) => Core::Arm(Box::new(Arm::nrf(&[], *c, quartz, 0, &[]))),
            (None, Chip::Pico) => Core::Pico(Box::new(ecad_mcu::Pico::new(&[], 2 << 20, quartz))),
            (None, _) => return Err("Only chips with a probe can be empty here.".to_owned()),
        };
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
