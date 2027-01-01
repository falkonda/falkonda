//! A look into an ESP32-C3, C6 or H2 while its program runs, by the USB plug of the chip itself: beside its serial port it
//! has an interface that drives the JTAG wires inside ("USB Serial/JTAG Controller" in its manual). The processor isn't
//! stopped: the debug module reads the memory by itself ("RISC-V External Debug Support", 0.13, "System Bus Access").

use super::{Kind, Plug};
use crate::link::Look;
use crate::trouble::{Done, Trouble};
use std::time::Duration;

/// The instructions of the JTAG port, and what the debug module has at which address.
const CONTROL: u32 = 0x10;
const MODULE: u32 = 0x11;
const DMCONTROL: u32 = 0x10;
const SBCS: u32 = 0x38;
const SBADDRESS: u32 = 0x39;
const SBDATA: u32 = 0x3C;

/// Halves of a byte that the interface takes: a clock with its two lines and whether the answer counts, the end of a
/// piece, and nothing.
const FLUSH: u8 = 0xA;

pub struct Risc {
    plug: Box<dyn Plug>,
    /// What is sent next, and how many bits come back for it.
    halves: Vec<u8>,
    bits: usize,
}

impl Risc {
    pub fn open(mut plug: Box<dyn Plug>) -> Done<Risc> {
        // As fast as it goes, as the wires are inside of the chip.
        plug.tell(Kind::Vendor, 0, 2, &[])?;
        let mut risc = Risc { plug, halves: Vec::new(), bits: 0 };
        risc.restart()?;
        let way = risc.control(0)?;
        if way & 0xF != 1 || way >> 4 & 0x3F != 7 {
            return Err(Trouble::CantRead("The chip doesn't answer over its debug port. Its program may use the pins of the USB plug."));
        }
        // Away with what went wrong before us, then on.
        risc.control(1 << 16)?;
        risc.write(DMCONTROL, 1)?;
        let can = risc.read(SBCS)?;
        // Words of 32 bits over an address of 32.
        if can >> 2 & 1 == 0 || can >> 5 & 0x7F != 32 {
            return Err(Trouble::CantRead("The chip doesn't show its memory while it runs."));
        }
        Ok(risc)
    }

    fn clock(&mut self, tms: bool, tdi: bool, counts: bool) {
        self.halves.push(u8::from(counts) << 2 | u8::from(tdi) << 1 | u8::from(tms));
        self.bits += usize::from(counts);
    }

    /// Sends what was gathered, and gives the bits that came back.
    fn go(&mut self) -> Done<Vec<bool>> {
        self.halves.push(FLUSH);
        if self.halves.len() % 2 == 1 {
            self.halves.push(FLUSH);
        }
        let bytes: Vec<u8> = self.halves.chunks(2).map(|h| h[0] << 4 | h[1]).collect();
        self.halves.clear();
        let count = std::mem::take(&mut self.bits);
        self.plug.send(&bytes, Duration::from_millis(500))?;
        let mut all = Vec::new();
        while all.len() < count.div_ceil(8) {
            let some = self.plug.get(64, Duration::from_millis(500))?;
            if some.is_empty() {
                return Err(Trouble::Slow("The chip"));
            }
            all.extend(some);
        }
        Ok((0..count).map(|k| all[k / 8] >> (k % 8) & 1 != 0).collect())
    }

    fn restart(&mut self) -> Done<()> {
        (0..6).for_each(|_| self.clock(true, false, false));
        self.clock(false, false, false);
        self.go().map(drop)
    }

    /// Gathers a scan from rest to rest. What comes back is taken if it counts.
    fn scan(&mut self, is_instruction: bool, value: u64, count: usize, counts: bool) {
        self.clock(true, false, false);
        if is_instruction {
            self.clock(true, false, false);
        }
        self.clock(false, false, false);
        self.clock(false, false, false);
        for k in 0..count {
            self.clock(k + 1 == count, value >> k & 1 != 0, counts);
        }
        self.clock(true, false, false);
        // Time for the module to do it.
        (0..8).for_each(|_| self.clock(false, false, false));
    }

    fn control(&mut self, value: u32) -> Done<u32> {
        self.scan(true, CONTROL.into(), 5, false);
        self.scan(false, value.into(), 32, true);
        self.scan(true, MODULE.into(), 5, false);
        let bits = self.go()?;
        Ok(number(&bits) as u32)
    }

    /// Does all of these one after another: an address, and what goes there, or nothing to read it.
    fn all(&mut self, what: &[(u32, Option<u32>)]) -> Done<Vec<u32>> {
        let mut out = Vec::new();
        // As many as fit into what the chip keeps for us until we take it.
        for some in what.chunks(8) {
            for (at, value) in some {
                let op = if value.is_some() { 2 } else { 1 };
                self.scan(false, u64::from(*at) << 34 | u64::from(value.unwrap_or(0)) << 2 | op, 41, true);
            }
            // The answer to each comes with the next one.
            self.scan(false, 0, 41, true);
            let bits = self.go()?;
            for (answer, (_, value)) in bits.chunks(41).skip(1).zip(some) {
                let answer = number(answer);
                if answer & 3 != 0 {
                    self.control(1 << 16)?;
                    return Err(Trouble::Slow("The chip"));
                }
                if value.is_none() {
                    out.push((answer >> 2) as u32);
                }
            }
        }
        Ok(out)
    }

    fn write(&mut self, at: u32, value: u32) -> Done<()> {
        self.all(&[(at, Some(value))]).map(drop)
    }

    fn read(&mut self, at: u32) -> Done<u32> {
        Ok(self.all(&[(at, None)])?[0])
    }
}

fn number(bits: &[bool]) -> u64 {
    bits.iter().enumerate().fold(0, |n, (k, b)| n | u64::from(*b) << k)
}

impl Look for Risc {
    fn peek(&mut self, at: u32, count: u32) -> Done<Vec<u8>> {
        // Words. Each address that is written reads one, and each word that is taken the next one, but not behind the
        // last: reading some registers changes them.
        const ON_ADDRESS: u32 = 1 << 20 | 2 << 17 | 1 << 16;
        const ON_DATA: u32 = 1 << 15;
        const ERRORS: u32 = 1 << 22 | 7 << 12;
        let before = (at & 3) as usize;
        let words = (before + count as usize).div_ceil(4);
        let first = if words > 1 { ON_ADDRESS | ON_DATA } else { ON_ADDRESS };
        let mut what = vec![(SBCS, Some(first | ERRORS)), (SBADDRESS, Some(at & !3))];
        // Each gives a word and has the next one read. Before the last that is switched off.
        what.extend((1..words).map(|_| (SBDATA, None)));
        what.extend([(SBCS, Some(ON_ADDRESS)), (SBDATA, None), (SBCS, None)]);
        let mut all = self.all(&what)?;
        if all.pop().is_some_and(|s| s >> 12 & 7 != 0) {
            return Err(Trouble::Said("the chip has nothing at this address".to_owned()));
        }
        Ok(all.iter().flat_map(|w| w.to_le_bytes()).skip(before).take(count as usize).collect())
    }
}
