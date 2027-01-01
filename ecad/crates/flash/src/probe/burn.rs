//! Writes the flash of a Cortex-M: a little loop of our own in its memory takes the bytes from there to the flash, as
//! fast as that takes them. Erasing is done from outside. The RP2040 has programs for both burnt in, and we call those.

use super::arm::{Arm, LR, PC, SP};
use crate::chips;
use crate::link::{Step, Tell, tell};
use crate::trouble::{Done, Trouble};
use ecad_mcu::Chip;
use std::ops::Range;
use std::time::{Duration, Instant};

const RAM: u32 = 0x2000_0000;
/// Behind our program.
const BUFFER: u32 = RAM + 0x40;

/// For every Cortex-M: r0 from, r1 to, r2 how many, r3 the register to wait for, r4 which of its bits, r5 what they
/// are when it is ready.
///
/// ```text
///       cmp   r2, #0
///       beq   done
///       ldrh  r6, [r0]      ; or a whole word
///       strh  r6, [r1]
///       adds  r0, #2        ; or 4
///       adds  r1, #2
///       dsb
/// wait: ldr   r6, [r3]
///       ands  r6, r4
///       cmp   r6, r5
///       bne   wait
///       subs  r2, #1
///       b     (begin)
/// done: bkpt
/// ```
fn code(is_word: bool) -> Vec<u8> {
    let [load, store, step] = if is_word { [0x6806, 0x600E, 4] } else { [0x8806, 0x800E, 2] };
    let all: [u16; 15] = [
        0x2A00, 0xD00B, load, store, 0x3000 | step, 0x3100 | step, 0xF3BF, 0x8F4F, 0x681E, 0x4026, 0x42AE, 0xD1FB, 0x3A01, 0xE7F1, 0xBE00,
    ];
    all.into_iter().chain([0xBE00]).flat_map(u16::to_le_bytes).collect()
}

/// How the flash of one family is asked.
struct Way {
    /// Writes whole words, not halves.
    is_word: bool,
    /// Where it says that it is at work, which bits, and what they are then no more.
    status: u32,
    busy: u32,
    ready: u32,
    /// Bits of the same register that say that something went wrong.
    wrong: u32,
}

const KEYS: [u32; 2] = [0x4567_0123, 0xCDEF_89AB];
const FIRST: Way = Way { is_word: false, status: 0x4002_200C, busy: 1, ready: 0, wrong: 0x14 };
const FOURTH: Way = Way { is_word: false, status: 0x4002_3C0C, busy: 1 << 16, ready: 0, wrong: 0xF2 };
const NORDIC: Way = Way { is_word: true, status: 0x4001_E400, busy: 1, ready: 1, wrong: 0 };

fn way(chip: &Chip) -> &'static Way {
    match chip {
        Chip::Stm32(c) if c.is_big() => &FOURTH,
        Chip::Stm32(_) => &FIRST,
        _ => &NORDIC,
    }
}

/// Waits until the flash is ready.
fn ready(arm: &mut Arm, way: &Way, most: Duration) -> Done<()> {
    let begun = Instant::now();
    loop {
        let now = arm.word(way.status)?;
        if now & way.busy == way.ready {
            return Ok(());
        }
        if begun.elapsed() > most {
            return Err(Trouble::Slow("The flash"));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Opens the flash for writing.
fn open(arm: &mut Arm) -> Done<()> {
    let (key, control) = match way(&arm.chip).status {
        0x4002_200C => (0x4002_2004, 0x4002_2010),
        0x4002_3C0C => (0x4002_3C04, 0x4002_3C10),
        _ => return Ok(()),
    };
    let lock = if key == 0x4002_2004 { 1 << 7 } else { 1 << 31 };
    if arm.word(control)? & lock != 0 {
        KEYS.iter().try_for_each(|k| arm.set(key, *k))?;
        if arm.word(control)? & lock != 0 {
            return Err(Trouble::Said("the flash doesn't open".to_owned()));
        }
    }
    // What went wrong before doesn't count.
    let way = way(&arm.chip);
    arm.set(way.status, way.wrong)
}

fn erase(arm: &mut Arm, from: u32) -> Done<()> {
    let way = way(&arm.chip);
    match way.status {
        0x4002_200C => {
            arm.set(0x4002_2010, 2)?;
            arm.set(0x4002_2014, from)?;
            arm.set(0x4002_2010, 2 | 1 << 6)?;
        }
        0x4002_3C0C => {
            let number = chips::sector_number(from, arm.size());
            arm.set(0x4002_3C10, 2 | number << 3 | 1 << 8)?;
            arm.set(0x4002_3C10, 2 | number << 3 | 1 << 8 | 1 << 16)?;
        }
        _ => {
            arm.set(0x4001_E504, 2)?;
            arm.set(0x4001_E508, from)?;
        }
    }
    // The largest sectors take up to four seconds.
    ready(arm, way, Duration::from_secs(8))
}

/// Lets the flash take bytes, or nothing any more.
fn take(arm: &mut Arm, takes: bool) -> Done<()> {
    match way(&arm.chip).status {
        0x4002_200C => arm.set(0x4002_2010, if takes { 1 } else { 1 << 7 }),
        0x4002_3C0C => arm.set(0x4002_3C10, if takes { 1 | 1 << 8 } else { 1 << 31 }),
        _ => arm.set(0x4001_E504, takes.into()),
    }
}

/// Erases and writes these parts of the flash, each a whole number of sectors.
pub fn burn(arm: &mut Arm, parts: &[(Range<u32>, Vec<u8>)], to: Tell) -> Done<()> {
    if parts.is_empty() {
        return Ok(());
    }
    if matches!(arm.chip, Chip::Pico) {
        return burn_pico(arm, parts, to);
    }
    let way = way(&arm.chip);
    open(arm)?;
    let all: usize = parts.iter().map(|p| p.1.len()).sum();
    let mut done = 0;
    for (range, bytes) in parts {
        tell(to, Step::Erase, done, all)?;
        erase(arm, range.start)?;
        done += bytes.len();
    }
    arm.set_bytes(RAM, &code(way.is_word))?;
    let room = (chips::memory(&arm.chip) / 2).min(0x2000) as usize;
    take(arm, true)?;
    done = 0;
    for (range, bytes) in parts {
        // What is empty at the end is so already.
        let used = bytes.iter().rposition(|b| *b != 0xFF).map_or(0, |k| (k + 1).next_multiple_of(4));
        for (k, piece) in bytes[..used].chunks(room).enumerate() {
            tell(to, Step::Write, done + k * room, all)?;
            arm.set_bytes(BUFFER, piece)?;
            let at = range.start + (k * room) as u32;
            let count = piece.len() as u32 / if way.is_word { 4 } else { 2 };
            let registers = [(0, BUFFER), (1, at), (2, count), (3, way.status), (4, way.busy), (5, way.ready)];
            arm.run(RAM, &registers, Duration::from_secs(10))?;
            if way.wrong != 0 && arm.word(way.status)? & way.wrong != 0 {
                arm.set(way.status, way.wrong)?;
                return Err(Trouble::Worn { at: first_wrong(arm, at, piece)? });
            }
        }
        done += bytes.len();
    }
    take(arm, false)
}

/// Where the flash holds something else than it should.
fn first_wrong(arm: &mut Arm, at: u32, wanted: &[u8]) -> Done<u32> {
    let now = arm.bytes(at, wanted.len())?;
    Ok(at + now.iter().zip(wanted).position(|(a, b)| a != b).unwrap_or(0) as u32)
}

/// Opens a chip that keeps others out. That erases everything on it, by how the chips are made.
pub fn unlock(arm: &mut Arm) -> Done<()> {
    match way(&arm.chip).status {
        0x4002_200C => {
            arm.hold_at_begin(false)?;
            open(arm)?;
            KEYS.iter().try_for_each(|k| arm.set(0x4002_2008, *k))?;
            // Erase the settings, then write the one that lets others in.
            arm.set(0x4002_2010, 1 << 5 | 1 << 9)?;
            arm.set(0x4002_2010, 1 << 5 | 1 << 6 | 1 << 9)?;
            ready(arm, &FIRST, Duration::from_secs(2))?;
            arm.set(0x4002_2010, 1 << 4 | 1 << 9)?;
            arm.set_half(0x1FFF_F800, 0x5AA5)?;
            ready(arm, &FIRST, Duration::from_secs(5))?;
            arm.hold_at_begin(false)
        }
        0x4002_3C0C => {
            arm.hold_at_begin(false)?;
            [0x0819_2A3B, 0x4C5D_6E7F].iter().try_for_each(|k| arm.set(0x4002_3C08, *k))?;
            let now = arm.word(0x4002_3C14)? & !0xFF03 | 0xAA00;
            arm.set(0x4002_3C14, now)?;
            arm.set(0x4002_3C14, now | 2)?;
            // All of it, with up to 2 MB.
            ready(arm, &FOURTH, Duration::from_secs(40))?;
            arm.hold_at_begin(false)
        }
        _ => {
            arm.second(0x04, Some(1))?;
            let begun = Instant::now();
            while arm.second(0x08, None)? != 0 {
                if begun.elapsed() > Duration::from_secs(5) {
                    return Err(Trouble::Slow("The chip"));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            arm.second(0x00, Some(1))?;
            arm.second(0x00, Some(0))?;
            std::thread::sleep(Duration::from_millis(20));
            arm.again()
        }
    }
}

// The RP2040.

/// What is burnt into it for its flash: to connect it, to leave the way in which programs run from it, to erase, to
/// write, to forget what was read before, and to go back into that way.
struct Burnt([u32; 6]);

impl Burnt {
    fn find(arm: &mut Arm) -> Done<Burnt> {
        if arm.word(0x10)? & 0xFF_FFFF != 0x0001_754D {
            return Err(Trouble::Said("what is burnt into this chip is unknown here".to_owned()));
        }
        let table = arm.word(0x14)? & 0xFFFF;
        let all = arm.bytes(table, 0x100)?;
        let find = |name: &[u8; 2]| {
            let entry = all.chunks_exact(4).take_while(|e| e[..2] != [0, 0]).find(|e| e[..2] == name[..]);
            entry.map(|e| u32::from(u16::from_le_bytes([e[2], e[3]])))
        };
        let names = [b"IF", b"EX", b"RE", b"RP", b"FC", b"CX"];
        let mut out = [0; 6];
        for (to, name) in out.iter_mut().zip(names) {
            *to = find(name).ok_or_else(|| Trouble::Said("a program for the flash is missing in this chip".to_owned()))?;
        }
        Ok(Burnt(out))
    }

    fn call(&self, arm: &mut Arm, which: usize, with: [u32; 4], most: u64) -> Done<()> {
        let mut registers: Vec<(u32, u32)> = (0..4).zip(with).collect();
        // It comes back to our `bkpt`.
        registers.extend([(SP, 0x2004_0800), (LR, RAM | 1)]);
        arm.run(self.0[which], &registers, Duration::from_secs(most))?;
        let at = arm.register_now(PC)?;
        if at & !1 == RAM { Ok(()) } else { Err(Trouble::Said(format!("the chip stopped at {at:#x}"))) }
    }

    /// After a reset nothing of its flash can be read, as long as nobody has connected it.
    fn connect(arm: &mut Arm) -> Done<Burnt> {
        let burnt = Burnt::find(arm)?;
        arm.set_bytes(RAM, &[0x00, 0xBE, 0x00, 0xBE])?;
        for which in [0, 1, 4, 5] {
            burnt.call(arm, which, [0; 4], 2)?;
        }
        Ok(burnt)
    }
}

const PICO: u32 = 0x1000_0000;
const LARGEST: u32 = 16 << 20;

/// The flash beside an RP2040 doesn't say how large it is. But behind its end it begins again.
pub fn find_size(arm: &mut Arm) -> Done<u32> {
    Burnt::connect(arm)?;
    let first = arm.bytes(PICO, 0x1000)?;
    if first.iter().all(|b| *b == first[0]) {
        // An empty one tells nothing. Two megabytes are what the board of its maker has.
        return Ok(2 << 20);
    }
    let mut size = 1 << 19;
    while size < LARGEST && arm.bytes(PICO + size, 0x1000)? != first {
        size *= 2;
    }
    Ok(size)
}

fn burn_pico(arm: &mut Arm, parts: &[(Range<u32>, Vec<u8>)], to: Tell) -> Done<()> {
    const AT_ONCE: usize = 0x1_0000;
    let burnt = Burnt::connect(arm)?;
    // Those that follow each other are done together.
    let mut runs: Vec<(u32, Vec<u8>)> = Vec::new();
    for (range, bytes) in parts {
        match runs.last_mut() {
            Some((at, all)) if *at + all.len() as u32 == range.start => all.extend(bytes),
            _ => runs.push((range.start, bytes.clone())),
        }
    }
    let all: usize = runs.iter().map(|r| r.1.len()).sum();
    burnt.call(arm, 0, [0; 4], 2)?;
    burnt.call(arm, 1, [0; 4], 2)?;
    let mut done = 0;
    for (at, bytes) in &runs {
        for (k, piece) in bytes.chunks(AT_ONCE).enumerate() {
            tell(to, Step::Erase, done, all)?;
            let from = at - PICO + (k * AT_ONCE) as u32;
            // By 64 KB where that fits, with the command that nearly every flash has for it.
            burnt.call(arm, 2, [from, piece.len() as u32, 0x1_0000, 0xD8], 20)?;
            done += piece.len();
        }
    }
    done = 0;
    for (at, bytes) in &runs {
        for (k, piece) in bytes.chunks(0x2000).enumerate() {
            tell(to, Step::Write, done, all)?;
            arm.set_bytes(RAM + 0x100, piece)?;
            burnt.call(arm, 3, [at - PICO + k as u32 * 0x2000, RAM + 0x100, piece.len() as u32, 0], 10)?;
            done += piece.len();
        }
    }
    burnt.call(arm, 4, [0; 4], 2)?;
    burnt.call(arm, 5, [0; 4], 2)
}
