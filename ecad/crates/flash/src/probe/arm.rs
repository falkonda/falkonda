//! A Cortex-M behind a probe: who it is, its memory, and its processor: to hold it, let it run, and give it a little
//! program of ours. From the "Debug" chapters of the ARMv6-M and ARMv7-M manuals.

use super::{burn, trouble};
use crate::chips;
use crate::link::{Found, Link, Look, Piece, Step, Tell, compare, tell, trimmed};
use crate::load::Load;
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use probe_rs::architecture::arm::sequences::ArmDebugSequence;
use probe_rs::architecture::arm::{DapProbe, ArmDebugInterface, ArmError, FullyQualifiedApAddress, RegisterAddress, dp::*};
use probe_rs::architecture::arm::memory::ArmMemoryInterface;
use probe_rs::config::ScanChainElement;
use probe_rs::probe::{Probe, WireProtocol};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DHCSR: u32 = 0xE000_EDF0;
const DCRSR: u32 = 0xE000_EDF4;
const DCRDR: u32 = 0xE000_EDF8;
const DEMCR: u32 = 0xE000_EDFC;
const AIRCR: u32 = 0xE000_ED0C;
const DBGMCU: u32 = 0xE004_2000;
/// Writes to `DHCSR` count only with this.
const KEY: u32 = 0xA05F_0000;
/// The registers by their numbers.
pub(super) const SP: u32 = 13;
pub(super) const LR: u32 = 14;
pub(super) const PC: u32 = 15;
const FLAGS: u32 = 16;
/// The number by which the first processor of an RP2040 is called.
const PICO: u32 = 0x0100_2927;

/// Connects as the library does, but gives up sooner: a chip answers within milliseconds or not at all.
#[derive(Debug)]
struct Quick;

impl ArmDebugSequence for Quick {
    fn debug_port_connect(&self, probe: &mut dyn DapProbe, dp: DpAddress) -> Result<(), ArmError> {
        if probe.active_protocol() == Some(WireProtocol::Jtag) {
            return Ok(());
        }
        let begun = Instant::now();
        loop {
            // The line is high for more than 50 clocks, then low for a few.
            probe.swj_sequence(54, 0x0007_FFFF_FFFF_FFFF)?;
            if let DpAddress::Multidrop(number) = dp {
                let parity = u64::from(number.count_ones() % 2);
                probe.swj_sequence(48, parity << 45 | u64::from(number) << 13 | 0x1F99)?;
            }
            match probe.raw_read_register(RegisterAddress::DpRegister(DPIDR::ADDRESS)) {
                Ok(_) => break,
                Err(_) if begun.elapsed() < Duration::from_millis(40) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => return Err(ArmError::NoTargetResponse { source: Box::new(e) }),
            }
        }
        let mut abort = Abort(0);
        abort.set_orunerrclr(true);
        abort.set_wderrclr(true);
        abort.set_stkerrclr(true);
        abort.set_stkcmpclr(true);
        probe.raw_write_register(Abort::ADDRESS.into(), abort.0)?;
        probe.raw_write_register(SelectV1::ADDRESS.into(), 0)?;
        probe.raw_flush()
    }
}

/// A chip that a probe is connected to.
pub struct Arm {
    // None only while it goes from one form into the other.
    face: Option<Box<dyn ArmDebugInterface>>,
    ap: FullyQualifiedApAddress,
    pub(super) chip: Chip,
    found: Found,
    is_locked: bool,
    is_jtag: bool,
    /// What its flash held when it was read last.
    seen: Option<Vec<u8>>,
}

impl Arm {
    /// Connects, and looks who answers. Nothing is changed by that, and the program runs on.
    pub fn open(probe: Probe, chip: &Chip, protocol: WireProtocol) -> Done<Arm> {
        Arm::connect(probe, chip, protocol, false)
    }

    /// The same while the chip is held in its reset, for programs that use the pins of the probe for something else
    /// or sleep all the time. Its program begins anew after it.
    pub fn open_in_reset(probe: Probe, chip: &Chip, protocol: WireProtocol) -> Done<Arm> {
        Arm::connect(probe, chip, protocol, true)
    }

    fn connect(mut probe: Probe, chip: &Chip, protocol: WireProtocol, in_reset: bool) -> Done<Arm> {
        let said = |e: &(dyn std::error::Error + 'static)| trouble(e);
        probe.select_protocol(protocol).map_err(|e| said(&e))?;
        if in_reset {
            match probe.try_as_dap_probe() {
                Some(dap) => Quick.reset_hardware_assert(dap).map_err(|e| said(&e))?,
                None => probe.target_reset_assert().map_err(|e| said(&e))?,
            }
        }
        if protocol == WireProtocol::Jtag
            && let Some(jtag) = probe.try_as_jtag_probe()
        {
            // The pins of an STM32 are a device of their own in the chain.
            let element = |name: &str, length| ScanChainElement { name: Some(name.to_owned()), ir_len: Some(length) };
            jtag.set_expected_scan_chain(&[element("core", 4), element("pins", 5)]).map_err(|e| said(&e))?;
        }
        probe.attach_to_unspecified().map_err(|e| said(&e))?;
        if protocol == WireProtocol::Jtag
            && let Some(jtag) = probe.try_as_jtag_probe()
        {
            if jtag.scan_chain().map_err(|e| said(&e))?.is_empty() {
                return Err(Trouble::Silent(super::LOOK));
            }
            jtag.select_target(0).map_err(|e| said(&e))?;
        }
        let mut face = probe.try_into_arm_debug_interface(Arc::new(Quick)).map_err(|(_, e)| said(&e))?;
        // The one that is meant first, and then the other way, to say who is there instead.
        let pico = DpAddress::Multidrop(PICO);
        let ways = if matches!(chip, Chip::Pico) { [pico, DpAddress::Default] } else { [DpAddress::Default, pico] };
        let ways = if protocol == WireProtocol::Jtag { &[DpAddress::Default][..] } else { &ways[..] };
        let mut first = None;
        let mut dp = None;
        for way in ways {
            match face.select_debug_port(*way) {
                Ok(()) => {
                    dp = Some(*way);
                    break;
                }
                Err(e) => first = first.or(Some(said(&e))),
            }
        }
        let Some(dp) = dp else { return Err(first.unwrap_or(Trouble::Silent(super::LOOK))) };
        let mut arm = Arm {
            face: Some(face),
            ap: FullyQualifiedApAddress::v1_with_dp(dp, 0),
            chip: *chip,
            found: Found::default(),
            is_locked: false,
            is_jtag: protocol == WireProtocol::Jtag,
            seen: None,
        };
        arm.look_who(dp == pico)?;
        if in_reset {
            arm.hold_at_begin(true)?;
        }
        Ok(arm)
    }

    fn face(&mut self) -> &mut Box<dyn ArmDebugInterface> {
        self.face.as_mut().expect("it is only away for a moment")
    }

    /// Who is there, and whether it lets us in.
    fn look_who(&mut self, is_pico: bool) -> Done<()> {
        let wanted = self.chip;
        let other = |found: String| Err(Trouble::Other { wanted: wanted.name().to_owned(), found });
        if is_pico {
            // Its maker and part, and how often it was changed since.
            let id = self.word(0x4000_0000)?;
            if id & 0x0FFF_FFFF != 0x0000_2927 {
                return other("another chip with the same port".to_owned());
            }
            self.found = Found { name: "RP2040".to_owned(), flash: None, number: None };
            return if matches!(wanted, Chip::Pico) { Ok(()) } else { other("an RP2040".to_owned()) };
        }
        // Nordic has a second port, which also answers while the first one is closed.
        let second = FullyQualifiedApAddress::v1_with_dp(self.ap.dp(), 1);
        let is_nordic = self.face().read_raw_ap_register(&second, 0xFC).map_err(|e| trouble(&e))? == 0x0288_0000;
        if is_nordic {
            self.found = Found { name: "nRF52".to_owned(), ..Found::default() };
            if !matches!(wanted, Chip::Nrf(_)) {
                return other("an nRF52 from Nordic".to_owned());
            }
            if self.face().read_raw_ap_register(&second, 0x0C).map_err(|e| trouble(&e))? & 1 == 0 {
                self.is_locked = true;
                return Ok(());
            }
            let part = self.word(0x1000_0100)?;
            let (each, count) = (self.word(0x1000_0010)?, self.word(0x1000_0014)?);
            let number = self.words(0x1000_0060, 2)?;
            self.found = Found {
                name: format!("nRF{part:x}"),
                flash: each.checked_mul(count).filter(|s| *s > 0 && *s <= 1 << 21),
                number: Some(format!("{:08X}{:08X}", number[1], number[0])),
            };
            return if self.found.name == wanted.name() { Ok(()) } else { other(format!("an {}", self.found.name)) };
        }
        let core = match self.word(0xE000_ED00)? >> 4 & 0xFFF {
            0xC20 => "a chip with a Cortex-M0",
            0xC60 => "a chip with a Cortex-M0+",
            0xC23 => "a chip with a Cortex-M3",
            0xC24 => "a chip with a Cortex-M4",
            0xC27 => "a chip with a Cortex-M7",
            0xD21 => "a chip with a Cortex-M33",
            _ => "a chip of another kind",
        };
        // It is somewhere else in those of the smallest kind, and nowhere in those of other makers.
        let id = self.word(DBGMCU).unwrap_or(0);
        let Some(name) = chips::stm32(id) else { return other(core.to_owned()) };
        if !chips::is_like(&wanted, id) {
            return other(format!("an {name}"));
        }
        let is_big = matches!(&wanted, Chip::Stm32(c) if c.is_big());
        let (size, number, is_locked) = if is_big {
            (self.word(0x1FFF_7A20)? >> 16, self.words(0x1FFF_7A10, 3)?, self.word(0x4002_3C14)? >> 8 & 0xFF != 0xAA)
        } else {
            (self.word(0x1FFF_F7E0)? & 0xFFFF, self.words(0x1FFF_F7E8, 3)?, self.word(0x4002_201C)? & 2 != 0)
        };
        self.found = Found {
            name: name.to_owned(),
            flash: Some(size).filter(|s| (16..=2048).contains(s)).map(|s| s << 10),
            number: Some(number.iter().rev().map(|n| format!("{n:08X}")).collect()),
        };
        self.is_locked = is_locked;
        Ok(())
    }

    // Memory.

    pub(super) fn memory<T>(&mut self, does: impl FnOnce(&mut dyn ArmMemoryInterface) -> Result<T, ArmError>) -> Done<T> {
        let ap = self.ap.clone();
        let mut memory = self.face().memory_interface(&ap).map_err(|e| trouble(&e))?;
        let out = does(&mut *memory).map_err(|e| trouble(&e))?;
        drop(memory);
        if self.is_jtag {
            // Over four wires an access that failed looks like any other, and the library doesn't ask.
            let dp = self.ap.dp();
            let now = Ctrl(self.face().read_raw_dp_register(dp, Ctrl::ADDRESS).map_err(|e| trouble(&e))?);
            if now.sticky_err() {
                // Written back, the bit takes itself away.
                self.face().write_raw_dp_register(dp, Ctrl::ADDRESS, now.0).map_err(|e| trouble(&e))?;
                return Err(Trouble::Said("the chip has nothing at this address".to_owned()));
            }
        }
        Ok(out)
    }

    pub(super) fn word(&mut self, at: u32) -> Done<u32> {
        self.memory(|m| m.read_word_32(at.into()))
    }

    fn words(&mut self, at: u32, count: usize) -> Done<Vec<u32>> {
        let mut out = vec![0; count];
        self.memory(|m| m.read_32(at.into(), &mut out))?;
        Ok(out)
    }

    pub(super) fn set(&mut self, at: u32, value: u32) -> Done<()> {
        self.memory(|m| {
            m.write_word_32(at.into(), value)?;
            m.flush()
        })
    }

    pub(super) fn set_half(&mut self, at: u32, value: u16) -> Done<()> {
        self.memory(|m| {
            m.write_16(at.into(), &[value])?;
            m.flush()
        })
    }

    pub(super) fn bytes(&mut self, at: u32, count: usize) -> Done<Vec<u8>> {
        let before = (at & 3) as usize;
        let words = self.words(at & !3, (before + count).div_ceil(4))?;
        Ok(words.iter().flat_map(|w| w.to_le_bytes()).skip(before).take(count).collect())
    }

    pub(super) fn set_bytes(&mut self, at: u32, bytes: &[u8]) -> Done<()> {
        let words: Vec<u32> = bytes.chunks(4).map(|b| (0..4).fold(0, |w, k| w | u32::from(*b.get(k).unwrap_or(&0xFF)) << (8 * k))).collect();
        self.memory(|m| {
            m.write_32(at.into(), &words)?;
            m.flush()
        })
    }

    // The processor.

    pub(super) fn register(&mut self, which: u32, value: u32) -> Done<()> {
        self.set(DCRDR, value)?;
        self.set(DCRSR, 1 << 16 | which)?;
        self.ready()
    }

    pub(super) fn register_now(&mut self, which: u32) -> Done<u32> {
        self.set(DCRSR, which)?;
        self.ready()?;
        self.word(DCRDR)
    }

    /// A register was moved.
    fn ready(&mut self) -> Done<()> {
        self.wait(1 << 16, Duration::from_millis(200), "The processor")
    }

    /// Waits until one of these bits is there in `DHCSR`.
    fn wait(&mut self, bits: u32, most: Duration, what: &'static str) -> Done<()> {
        let begun = Instant::now();
        loop {
            if self.word(DHCSR)? & bits != 0 {
                return Ok(());
            }
            if begun.elapsed() > most {
                return Err(Trouble::Slow(what));
            }
            std::thread::sleep(Duration::from_micros(500));
        }
    }

    /// Begins anew and stands before the first instruction, so that no program is in the way.
    pub(super) fn hold_at_begin(&mut self, is_pressed: bool) -> Done<()> {
        self.set(DHCSR, KEY | 1)?;
        // Stop behind a reset.
        self.set(DEMCR, 1)?;
        if is_pressed {
            let ap = self.ap.clone();
            Quick.reset_hardware_deassert(&mut **self.face(), &ap).map_err(|e| trouble(&e))?;
        } else {
            self.reset()?;
        }
        if matches!(self.chip, Chip::Stm32(_)) {
            // Its clocks run on while it sleeps, and its watchdogs wait.
            self.set(DBGMCU + 4, 0x307)?;
        }
        // Without any interrupt, whatever comes.
        self.set(DHCSR, KEY | 3)?;
        self.wait(1 << 17, Duration::from_millis(500), "The processor")?;
        self.set(DHCSR, KEY | 0xB)?;
        self.set(DEMCR, 0)
    }

    fn reset(&mut self) -> Done<()> {
        // Some lose the connection with it, so the answer to this one doesn't count.
        let _ = self.set(AIRCR, 0x05FA_0004);
        let begun = Instant::now();
        loop {
            match self.word(DHCSR) {
                Ok(now) if now >> 25 & 1 == 0 => return Ok(()),
                Ok(_) => {}
                Err(e @ (Trouble::Gone(_) | Trouble::Taken(_))) => return Err(e),
                Err(e) if begun.elapsed() > Duration::from_millis(600) => return Err(e),
                Err(_) => drop(self.face().reinitialize()),
            }
            if begun.elapsed() > Duration::from_secs(1) {
                return Err(Trouble::Slow("The reset"));
            }
        }
    }

    /// Runs something in its memory until that is at its end, a `bkpt`.
    pub(super) fn run(&mut self, at: u32, registers: &[(u32, u32)], most: Duration) -> Done<()> {
        for (which, value) in registers {
            self.register(*which, *value)?;
        }
        self.register(FLAGS, 1 << 24)?;
        self.register(PC, at & !1)?;
        self.set(DHCSR, KEY | 9)?;
        self.wait(1 << 17, most, "The flash")
    }

    /// Bytes of its flash: what it says, or what the name of the chip on the board says.
    pub(super) fn size(&self) -> u32 {
        self.found.flash.or(self.chip.flash().map(|f| f.1)).unwrap_or(0)
    }

    fn is_closed(&self) -> Done<()> {
        if self.is_locked { Err(Trouble::Locked { chip: self.found.name.clone(), opens: true }) } else { Ok(()) }
    }
}

impl Link for Arm {
    fn found(&self) -> &Found {
        &self.found
    }

    fn read(&mut self, to: Tell) -> Done<Vec<Piece>> {
        const AT_ONCE: usize = 0x1000;
        self.is_closed()?;
        self.hold_at_begin(false)?;
        let from = self.chip.flash().map_or(0, |f| f.0);
        let size = if matches!(self.chip, Chip::Pico) { burn::find_size(self)? } else { self.size() } as usize;
        let mut all = Vec::with_capacity(size);
        while all.len() < size {
            tell(to, Step::Read, all.len(), size)?;
            let count = AT_ONCE.min(size - all.len());
            all.extend(self.bytes(from + all.len() as u32, count)?);
        }
        tell(to, Step::Read, size, size)?;
        self.seen = Some(all.clone());
        let bytes = trimmed(all);
        Ok(if bytes.is_empty() { Vec::new() } else { vec![(from, bytes)] })
    }

    fn write(&mut self, load: &Load, to: Tell) -> Done<()> {
        self.is_closed()?;
        let (from, room) = (self.chip.flash().map_or(0, |f| f.0), self.size());
        let end = load.pieces.last().map_or(0, |p| p.0 + p.1.len() as u32 - from);
        if end > room {
            return Err(Trouble::TooLarge { bytes: end as usize, room: room as usize });
        }
        self.hold_at_begin(false)?;
        // Only what the program needs is erased, and only what isn't there yet.
        let cut = chips::sectors(&self.chip, end.next_multiple_of(4));
        let mut parts = Vec::new();
        for s in cut {
            let Some(wanted) = load.part(s.start, s.end) else { continue };
            let k = (s.start - from) as usize;
            let now = self.seen.as_ref().and_then(|all| all.get(k..k + wanted.len()));
            let is_there = now.is_some_and(|now| now == wanted);
            if !is_there {
                parts.push((s, wanted));
            }
        }
        self.seen = None;
        // From here on the old program is gone.
        burn::burn(self, &parts, to).map_err(Trouble::amid)?;
        let all: usize = load.len();
        let mut done = 0;
        for (at, bytes) in &load.pieces {
            for (k, wanted) in bytes.chunks(0x1000).enumerate() {
                tell(to, Step::Check, done, all).map_err(Trouble::amid)?;
                let at = at + k as u32 * 0x1000;
                compare(at, wanted, &self.bytes(at, wanted.len()).map_err(Trouble::amid)?)?;
                done += wanted.len();
            }
        }
        Ok(())
    }

    fn start(&mut self) -> Done<()> {
        if self.is_locked {
            return Ok(());
        }
        self.set(DEMCR, 0)?;
        if matches!(self.chip, Chip::Stm32(_)) {
            // Or it would never sleep deeply until its power is taken away.
            self.set(DBGMCU + 4, 0)?;
        }
        self.set(DHCSR, KEY)?;
        self.reset()
    }

    fn unlock(&mut self, to: Tell) -> Done<()> {
        if !self.is_locked {
            return Ok(());
        }
        tell(to, Step::Unlock, 0, 1)?;
        burn::unlock(self)?;
        self.seen = None;
        self.is_locked = false;
        self.look_who(false)?;
        tell(to, Step::Unlock, 1, 1)?;
        self.is_closed()
    }

    fn look(&mut self) -> Option<&mut dyn Look> {
        (!self.is_locked).then_some(self)
    }
}

impl Look for Arm {
    fn peek(&mut self, at: u32, count: u32) -> Done<Vec<u8>> {
        self.bytes(at, count as usize)
    }
}

impl Arm {
    /// The second port of a chip from Nordic.
    pub(super) fn second(&mut self, at: u64, value: Option<u32>) -> Done<u32> {
        let ap = FullyQualifiedApAddress::v1_with_dp(self.ap.dp(), 1);
        match value {
            Some(value) => self.face().write_raw_ap_register(&ap, at, value).map(|()| 0),
            None => self.face().read_raw_ap_register(&ap, at),
        }
        .map_err(|e| trouble(&e))
    }

    /// Connects once more, after a chip has changed what it lets through.
    pub(super) fn again(&mut self) -> Done<()> {
        self.face().reinitialize().map_err(|e| trouble(&e))
    }
}
