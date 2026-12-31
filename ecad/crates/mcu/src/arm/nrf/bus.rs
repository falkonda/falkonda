//! The four parts of an nRF52 that are either SPI or I²C, byte by byte or from lists in memory. All kinds share
//! their registers, and what stands in `ENABLE` says which one it is.

use super::spi::Spi;
use super::twi::Twi;
use super::{Block, Events, List, Unit, Want};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Kind {
    #[default]
    Off,
    /// Byte by byte.
    Spi,
    Twi,
    /// From lists.
    SpiLists,
    TwiLists,
    /// Another one gives the clock.
    Follows,
}

/// The registers that all of them have.
#[derive(Clone, Debug)]
pub(super) struct Desk {
    pub kind: Kind,
    pub mode: u32,
    pub pins: [u32; 5],
    pub speed: u32,
    pub config: u32,
    /// What it sends when its list is at the end.
    pub filler: u32,
    pub address: u32,
    pub source: u32,
    pub shorts: u32,
    /// What it hears, and what it sends.
    pub hears: List,
    pub sends: List,
    /// One byte that waits to be sent, and those that were heard.
    pub waits: Option<u8>,
    pub heard: [Option<u8>; 2],
    /// It wants the next byte of its list, and has one for the other list.
    pub fetches: bool,
    pub puts: Option<u8>,
    pub is_watched: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Bus {
    desk: Desk,
    spi: Spi,
    twi: Twi,
    pub follows: bool,
}

impl Default for Bus {
    fn default() -> Bus {
        Bus {
            desk: Desk {
                kind: Kind::Off,
                mode: 0,
                pins: [!0; 5],
                speed: 0x0400_0000,
                config: 0,
                filler: 0,
                address: 0,
                source: 0,
                shorts: 0,
                hears: List::default(),
                sends: List::default(),
                waits: None,
                heard: [None; 2],
                fetches: false,
                puts: None,
                is_watched: false,
            },
            spi: Spi::default(),
            twi: Twi::default(),
            follows: false,
        }
    }
}

impl Bus {
    pub fn is_at_work(&self) -> bool {
        self.spi.is_at_work() || self.twi.is_at_work()
    }

    fn is_spi(&self) -> bool {
        matches!(self.desk.kind, Kind::Spi | Kind::SpiLists)
    }

    fn is_twi(&self) -> bool {
        matches!(self.desk.kind, Kind::Twi | Kind::TwiLists)
    }
}

impl Unit for Bus {
    fn read(&mut self, at: u32, now: u64) -> u32 {
        let d = &mut self.desk;
        match at {
            0x4C4 => d.source,
            0x500 => d.mode,
            0x508..=0x514 => d.pins[(at as usize - 0x508) / 4],
            0x518 => {
                let byte = d.heard[0].take();
                d.heard.swap(0, 1);
                if d.kind == Kind::Twi {
                    self.twi.go_on(&mut self.desk, now);
                }
                byte.unwrap_or(0).into()
            }
            0x524 => d.speed,
            0x534..=0x540 => d.hears.read(at - 0x534),
            0x544..=0x550 => d.sends.read(at - 0x544),
            0x554 => d.config,
            0x56C => d.pins[4],
            0x588 => d.address,
            0x5C0 => d.filler,
            _ => 0,
        }
    }

    fn write(&mut self, at: u32, value: u32, now: u64) -> Events {
        let d = &mut self.desk;
        match at {
            0x4C4 => d.source &= !value,
            0x500 => {
                d.mode = value & 15;
                d.kind = match d.mode {
                    1 => Kind::Spi,
                    2 | 9 => Kind::Follows,
                    5 => Kind::Twi,
                    6 => Kind::TwiLists,
                    7 => Kind::SpiLists,
                    _ => Kind::Off,
                };
                self.follows |= d.kind == Kind::Follows;
                (d.waits, d.heard, d.fetches, d.puts) = (None, [None; 2], false, None);
                self.spi = Spi::default();
                self.twi.stop_all();
            }
            0x508..=0x514 => d.pins[(at as usize - 0x508) / 4] = value,
            0x51C => {
                d.waits = Some(value as u8);
                match d.kind {
                    Kind::Spi => self.spi.go_on(d, now),
                    Kind::Twi => return self.twi.go_on(d, now),
                    _ => {}
                }
            }
            0x524 => d.speed = value,
            0x534..=0x540 => d.hears.write(at - 0x534, value),
            0x544..=0x550 => d.sends.write(at - 0x544, value),
            0x554 => d.config = value,
            0x56C => d.pins[4] = value,
            0x588 => d.address = value & 0x7F,
            0x5C0 => d.filler = value & 0xFF,
            _ => {}
        }
        0
    }

    fn task(&mut self, at: u32, now: u64) -> Events {
        if self.is_spi() {
            self.spi.task(&mut self.desk, at, now)
        } else if self.is_twi() {
            self.twi.task(&mut self.desk, at, now)
        } else {
            0
        }
    }

    fn tell(&mut self, block: Block, _now: u64) {
        self.desk.shorts = block.shorts;
    }

    fn next(&self) -> u64 {
        self.spi.next(&self.desk).min(self.twi.next())
    }

    fn look(&mut self, now: u64) -> Events {
        if self.is_spi() {
            self.spi.look(&mut self.desk, now)
        } else {
            self.twi.look(&mut self.desk, now)
        }
    }

    fn wants(&mut self) -> Option<Want> {
        let d = &mut self.desk;
        if let Some(byte) = d.puts.take() {
            return d.hears.step(1).map(|at| Want::Write(at, 0, byte.into()));
        }
        if std::mem::take(&mut d.fetches) {
            return d.sends.step(1).map(|at| Want::Read(at, 0));
        }
        None
    }

    fn take(&mut self, value: u32, now: u64) -> Events {
        let d = &mut self.desk;
        d.waits = Some(value as u8);
        if self.is_spi() {
            self.spi.go_on(&mut self.desk, now);
            0
        } else {
            self.twi.go_on(&mut self.desk, now)
        }
    }

    fn pins(&self) -> &[u32] {
        if self.is_spi() {
            &self.desk.pins[..4]
        } else if self.is_twi() {
            &self.desk.pins[..2]
        } else {
            &[]
        }
    }

    fn level(&self, k: usize, _now: u64) -> Option<bool> {
        if self.is_spi() { self.spi.level(&self.desk, k) } else { self.twi.level(k) }
    }

    fn see(&mut self, k: usize, level: bool, now: u64) -> Events {
        if self.is_spi() {
            self.spi.see(k, level);
            0
        } else {
            self.twi.see(&mut self.desk, k, level, now)
        }
    }

    fn watched(&mut self, is: bool) {
        self.desk.is_watched = is;
    }
}
