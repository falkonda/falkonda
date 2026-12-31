//! Takes what Espressif has burnt into a chip out of its ELF file, as the program needs it:
//! `rom esp32c6_rev0_rom.elf 0x40000000 0x50000 esp32c6.rom.gz`.
//!
//! The files are at <https://github.com/espressif/esp-rom-elfs>, under the license Apache-2.0.

use flate2::{Compression, write::GzEncoder};
use std::io::Write;

fn number(text: &str) -> Result<u32, std::num::ParseIntError> {
    u32::from_str_radix(text.trim_start_matches("0x"), 16)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, from, size, out] = args.as_slice() else {
        return Err("Name the ELF file, the address, the size and the file to write.".into());
    };
    let (from, size) = (number(from)?, number(size)? as usize);
    let file = std::fs::read(path)?;
    let short = |at: usize| u16::from_le_bytes([file[at], file[at + 1]]) as usize;
    let long =
        |at: usize| u32::from_le_bytes([file[at], file[at + 1], file[at + 2], file[at + 3]]) as usize;
    let (table, each, count, names) = (long(32), short(46), short(48), short(50));
    // Name, kind, address, place in the file, size.
    let part = |k: usize| {
        let at = table + k * each;
        let name = &file[long(table + names * each + 16) + long(at)..];
        let end = name.iter().position(|b| *b == 0).unwrap_or(0);
        let name = String::from_utf8_lossy(&name[..end]).into_owned();
        (name, long(at + 4), long(at + 12) as u32, long(at + 16), long(at + 20))
    };
    let mut rom = vec![0u8; size];
    let parts: Vec<_> = (0..count).map(part).filter(|p| p.1 == 1 && p.4 > 0).collect();
    // An ESP32-C3 shows the end of it to its data at a place of its own.
    // The first ESP32 does that with another piece.
    let whole = |at: u32| match at >> 16 {
        0x3FF0 | 0x3FF1 => at - 0x3FF0_0000 + 0x4004_0000,
        // The ESP32-S2, which has only 128 KB of it.
        0x3FFA if size == 0x2_0000 => at - 0x3FFA_0000 + 0x4001_0000,
        0x3FF9 => at - 0x3FF9_0000 + 0x4006_0000,
        _ => at,
    };
    let put = |rom: &mut Vec<u8>, at: u32, bytes: &[u8]| {
        let at = whole(at);
        if let Some(at) = at.checked_sub(from).map(|a| a as usize).filter(|a| a + bytes.len() <= size)
        {
            rom[at..at + bytes.len()].copy_from_slice(bytes);
        }
    };
    for (name, _, at, place, length) in &parts {
        if !name.starts_with(".debug") && !name.starts_with(".comment") {
            put(&mut rom, *at, &file[*place..place + length]);
        }
    }
    // What variables begin with is copied by the start, from places that a table names.
    let symbol = |wanted: &str| {
        let k = (0..count).find(|k| long(table + k * each + 4) == 2)?;
        let (at, length) = (long(table + k * each + 16), long(table + k * each + 20));
        let names = long(table + long(table + k * each + 24) * each + 16);
        (0..length / 16).map(|s| at + s * 16).find_map(|s| {
            let name = &file[names + long(s)..];
            let is_it = name.starts_with(wanted.as_bytes()) && name[wanted.len()] == 0;
            is_it.then(|| long(s + 4) as u32)
        })
    };
    let begins = symbol("_data_table_start").or_else(|| symbol("_data_seg_org"));
    let ends = symbol("_bss_start").or_else(|| symbol("_bss_table_start"));
    // That of an ESP32-C3 has rows of four words.
    let other = symbol("_rom_store_table").zip(symbol("_data_end")).map(|(a, b)| (a, b, 16));
    if let Some((begins, ends, step)) = begins.zip(ends).map(|(a, b)| (a, b, 12)).or(other) {
        for row in (begins..ends).step_by(step) {
            let word = |k: u32| {
                let at = (row + k - from) as usize;
                u32::from_le_bytes([rom[at], rom[at + 1], rom[at + 2], rom[at + 3]])
            };
            let (start, end, image) = (word(0), word(4), word(8));
            for (name, _, at, place, length) in &parts {
                if *at >= start && *at < end && !name.starts_with(".bss") {
                    eprintln!("{name}: {length} bytes from {:#x}", image + (at - start));
                    put(&mut rom, image + (at - start), &file[*place..place + length]);
                }
            }
        }
    } else {
        eprintln!("No table of variables.");
    }
    // The first ESP32 keeps those of its Bluetooth apart, and a word says where.
    if let Some(at) = symbol("_data_start_btdm_rom").map(|at| (at - from) as usize) {
        let to = u32::from_le_bytes([rom[at], rom[at + 1], rom[at + 2], rom[at + 3]]);
        for (_, _, _, place, length) in parts.iter().filter(|p| p.0 == ".data_btdm") {
            put(&mut rom, to, &file[*place..place + length]);
        }
    }
    let mut gz = GzEncoder::new(Vec::new(), Compression::best());
    gz.write_all(&rom)?;
    std::fs::write(out, gz.finish()?)?;
    Ok(())
}
