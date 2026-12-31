//! Runs the instructions of an ESP32-C6, C3 or H2 here and in QEMU (`virt`), with random registers, and says
//! where the two differ: `against_rv c6|c3|h2 [how many of each kind] [states] [only these names]`.
//!
//! The program that does it is `tests/rv.bin`, its source `tests/programs/rv`.

use ecad_mcu::{Esp, EspModel};
use std::collections::BTreeMap;
use std::process::Command;

const PROGRAM: &[u8] = include_bytes!("../tests/rv.bin");
const PLAN: usize = 0x1000;
const STATE: usize = 32;
/// The middle of the memory that instructions may touch.
const MIDDLE: u32 = 0x3_0400 + 128;

/// Small letters `d`, `n`, `m` stand for registers, `p` and `q` for the short names of them, `s` for one bit
/// that comes again, `i` for any bit. A name with a star touches memory, by the register 10, or 2 in the
/// short forms with `sp`. What stands behind a jump is left out if it is taken.
const KINDS: &[(&str, &str)] = &[
    ("lui", "iiiiiiiiiiiiiiiiiiii ddddd 0110111"),
    ("addi", "iiiiiiiiiiii nnnnn 000 ddddd 0010011"),
    ("slti", "iiiiiiiiiiii nnnnn 010 ddddd 0010011"),
    ("sltiu", "iiiiiiiiiiii nnnnn 011 ddddd 0010011"),
    ("xori", "iiiiiiiiiiii nnnnn 100 ddddd 0010011"),
    ("ori", "iiiiiiiiiiii nnnnn 110 ddddd 0010011"),
    ("andi", "iiiiiiiiiiii nnnnn 111 ddddd 0010011"),
    ("slli", "0000000iiiii nnnnn 001 ddddd 0010011"),
    ("srli", "0000000iiiii nnnnn 101 ddddd 0010011"),
    ("srai", "0100000iiiii nnnnn 101 ddddd 0010011"),
    ("add", "0000000 mmmmm nnnnn 000 ddddd 0110011"),
    ("sub", "0100000 mmmmm nnnnn 000 ddddd 0110011"),
    ("sll", "0000000 mmmmm nnnnn 001 ddddd 0110011"),
    ("slt", "0000000 mmmmm nnnnn 010 ddddd 0110011"),
    ("sltu", "0000000 mmmmm nnnnn 011 ddddd 0110011"),
    ("xor", "0000000 mmmmm nnnnn 100 ddddd 0110011"),
    ("srl", "0000000 mmmmm nnnnn 101 ddddd 0110011"),
    ("sra", "0100000 mmmmm nnnnn 101 ddddd 0110011"),
    ("or", "0000000 mmmmm nnnnn 110 ddddd 0110011"),
    ("and", "0000000 mmmmm nnnnn 111 ddddd 0110011"),
    ("mul", "0000001 mmmmm nnnnn 000 ddddd 0110011"),
    ("mulh", "0000001 mmmmm nnnnn 001 ddddd 0110011"),
    ("mulhsu", "0000001 mmmmm nnnnn 010 ddddd 0110011"),
    ("mulhu", "0000001 mmmmm nnnnn 011 ddddd 0110011"),
    ("div", "0000001 mmmmm nnnnn 100 ddddd 0110011"),
    ("divu", "0000001 mmmmm nnnnn 101 ddddd 0110011"),
    ("rem", "0000001 mmmmm nnnnn 110 ddddd 0110011"),
    ("remu", "0000001 mmmmm nnnnn 111 ddddd 0110011"),
    ("beq", "0000000 mmmmm nnnnn 000 01000 1100011 000000000001 11111 100 11111 0010011"),
    ("bne", "0000000 mmmmm nnnnn 001 01000 1100011 000000000001 11111 100 11111 0010011"),
    ("blt", "0000000 mmmmm nnnnn 100 01000 1100011 000000000001 11111 100 11111 0010011"),
    ("bge", "0000000 mmmmm nnnnn 101 01000 1100011 000000000001 11111 100 11111 0010011"),
    ("bltu", "0000000 mmmmm nnnnn 110 01000 1100011 000000000001 11111 100 11111 0010011"),
    ("bgeu", "0000000 mmmmm nnnnn 111 01000 1100011 000000000001 11111 100 11111 0010011"),
    ("fence", "000011111111 00000 000 00000 0001111"),
    ("fence.i", "000000000000 00000 001 00000 0001111"),
    ("lb*", "sssssiiiiiii 01010 000 ddddd 0000011"),
    ("lh*", "sssssiiiiiii 01010 001 ddddd 0000011"),
    ("lw*", "sssssiiiiiii 01010 010 ddddd 0000011"),
    ("lbu*", "sssssiiiiiii 01010 100 ddddd 0000011"),
    ("lhu*", "sssssiiiiiii 01010 101 ddddd 0000011"),
    ("sb*", "sssssii mmmmm 01010 000 iiiii 0100011"),
    ("sh*", "sssssii mmmmm 01010 001 iiiii 0100011"),
    ("sw*", "sssssii mmmmm 01010 010 iiiii 0100011"),
    ("c.addi4spn", "000 iiiiii1i ppp 00"),
    ("c.lw*", "010 iii 010 ii ppp 00"),
    ("c.sw*", "110 iii 010 ii ppp 00"),
    ("c.addi", "000 i ddddd iiiii 01"),
    ("c.li", "010 i ddddd iiiii 01"),
    ("c.addi16sp", "011 i 00010 iiii1 01"),
    ("c.lui", "011 i ddddd iiii1 01"),
    ("c.srli", "100 0 00 ppp iiiii 01"),
    ("c.srai", "100 0 01 ppp iiiii 01"),
    ("c.andi", "100 i 10 ppp iiiii 01"),
    ("c.sub", "100 0 11 ppp 00 qqq 01"),
    ("c.xor", "100 0 11 ppp 01 qqq 01"),
    ("c.or", "100 0 11 ppp 10 qqq 01"),
    ("c.and", "100 0 11 ppp 11 qqq 01"),
    ("c.beqz", "110 000 ppp 00110 01 000000000001 11111 100 11111 0010011"),
    ("c.bnez", "111 000 ppp 00110 01 000000000001 11111 100 11111 0010011"),
    ("c.j", "101 00000000110 01 000000000001 11111 100 11111 0010011"),
    ("c.slli", "000 0 ddddd iiiii 10"),
    ("c.lwsp*", "010 i ddddd iii00 10"),
    ("c.swsp*", "110 iiii00 mmmmm 10"),
    ("c.mv", "100 0 ddddd mmmmm 10"),
    ("c.add", "100 1 ddddd mmmmm 10"),
];

/// Those that an ESP32-C3 doesn't have.
const IN_ONE_GO: &[(&str, &str)] = &[
    ("lr*", "0001000 00000 01010 010 ddddd 0101111"),
    ("lr sc*", "0001000 00000 01010 010 00101 0101111 0001100 mmmmm 01010 010 ddddd 0101111"),
    ("sc*", "0001100 mmmmm 01010 010 ddddd 0101111"),
    ("amoswap*", "00001ii mmmmm 01010 010 ddddd 0101111"),
    ("amoadd*", "00000ii mmmmm 01010 010 ddddd 0101111"),
    ("amoxor*", "00100ii mmmmm 01010 010 ddddd 0101111"),
    ("amoand*", "01100ii mmmmm 01010 010 ddddd 0101111"),
    ("amoor*", "01000ii mmmmm 01010 010 ddddd 0101111"),
    ("amomin*", "10000ii mmmmm 01010 010 ddddd 0101111"),
    ("amomax*", "10100ii mmmmm 01010 010 ddddd 0101111"),
    ("amominu*", "11000ii mmmmm 01010 010 ddddd 0101111"),
    ("amomaxu*", "11100ii mmmmm 01010 010 ddddd 0101111"),
];

struct Luck(u64);

impl Luck {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (self.0 >> 32) as u32
    }

    /// A number, often one of those where mistakes hide.
    fn value(&mut self) -> u32 {
        let x = self.next();
        match self.next() % 8 {
            0 => [0, 1, !0, 0x8000_0000, 0x7FFF_FFFF, 0x8000_0001, 0xFFFF, 0x8000][x as usize & 7],
            1 => x & 63,
            2 => x | 0xFFFF_FF00,
            3 => x & 0xFFFF,
            _ => x,
        }
    }

    /// Fills in the letters of a pattern, and gives its half words.
    fn encode(&mut self, name: &str, pattern: &str) -> Vec<u16> {
        let mut fields = BTreeMap::new();
        for c in ['d', 'n', 'm', 'p', 'q', 's'] {
            let mut value = self.next();
            // Not those that say where the memory is. Some short ones mean another thing with 0 and 2.
            let is_wrong = |v: u32| match c {
                'd' | 'm' if name.ends_with('*') && matches!(v & 31, 2 | 10) => true,
                'p' if name.ends_with('*') => v & 7 == 2,
                'd' => name.starts_with("c.") && matches!(v & 31, 0 | 2),
                _ => false,
            };
            while is_wrong(value) {
                value = self.next();
            }
            if c == 'm' && name.starts_with("c.") && value & 31 == 0 {
                value += 1;
            }
            fields.insert(c, value);
        }
        let mut left = BTreeMap::new();
        let bits: Vec<char> = pattern.chars().filter(|c| *c != ' ').collect();
        let mut out = Vec::new();
        for c in &bits {
            out.push(match c {
                '0' => 0,
                '1' => 1,
                'i' => self.next() & 1,
                's' => fields[c] & 1,
                _ => {
                    let width = if "pq".contains(*c) { 3 } else { 5 };
                    let k = left.entry(*c).or_insert(width);
                    *k -= 1;
                    fields[c] >> *k & 1
                }
            });
        }
        // Short ones come first, and long ones begin with their lower half.
        let mut halves = Vec::new();
        let mut rest = &out[..];
        let word = |bits: &[u32]| bits.iter().fold(0u32, |all, b| all << 1 | b);
        while !rest.is_empty() {
            let size = if rest.len() % 32 == 16 { 16 } else { 32 };
            let one = word(&rest[..size]);
            halves.push(one as u16);
            if size == 32 {
                halves.push((one >> 16) as u16);
            }
            rest = &rest[size..];
        }
        halves
    }
}

struct One {
    name: &'static str,
    code: Vec<u16>,
    touches: bool,
}

/// A machine that runs it.
struct Machine {
    base: u32,
    /// Port, how full it is, what ends it, and with what.
    port: [u32; 4],
    first: [[u32; 2]; 4],
}

/// So many at a time, as a chip is not made to say more and never to look at its other port.
const PART: usize = 1500;
const KEY: u32 = 0x50D8_3AA1;
const QEMU: Machine =
    Machine { base: 0x8000_0000, port: [0x1000_0000, 0, 0x10_0000, 0x5555], first: [[0; 2]; 4] };

fn chip(model: EspModel) -> Machine {
    let (base, guard, small) = match model {
        EspModel::C3 => (0x4038_0000, 0x6001_F048, [0x6000_80A8, 0x6000_8090]),
        EspModel::C6 => (0x4081_0000, 0x6000_8048, [0x600B_1C18, 0x600B_1C00]),
        // Less memory, and the end of it belongs to what is burnt in.
        EspModel::H2 => (0x4080_0000, 0x6000_9048, [0x600B_1C1C, 0x600B_1C00]),
        EspModel::S3 | EspModel::S2 | EspModel::First => unreachable!("its processors are compared by against_xt"),
    };
    let first = [[guard + 0x1C, KEY], [guard, 0], [small[0], KEY], [small[1], 0]];
    Machine { base, port: [0x6000_0000, 0x6000_001C, 0, 0], first }
}

fn image(ops: &[One], states: &[u32], machine: &Machine, tells_all: bool) -> Vec<u8> {
    let mut image = PROGRAM.to_vec();
    assert!(image.len() <= PLAN);
    image.resize(PLAN, 0);
    let count = states.len() / STATE / 2;
    let mut words = machine.port.to_vec();
    words.extend([u32::from(tells_all), ops.len() as u32, count as u32]);
    words.extend(machine.first.as_flattened());
    for op in ops {
        let mut half = op.code.clone();
        // On to the way back, which stands behind the first instruction of the program.
        let here = PLAN + words.len() * 4 + half.len() * 2;
        let by = 4u32.wrapping_sub(here as u32);
        let jump = (by >> 20 & 1) << 31 | (by >> 1 & 0x3FF) << 21 | (by >> 11 & 1) << 20 | (by >> 12 & 0xFF) << 12 | 0x6F;
        half.extend([jump as u16, (jump >> 16) as u16]);
        half.resize(10, 1);
        words.extend(half.chunks(2).map(|h| u32::from(h[0]) | u32::from(h[1]) << 16));
        words.push(op.touches.into());
    }
    let middle = machine.base + MIDDLE;
    let is_place = |k: usize| k >= count * STATE && matches!(k % STATE, 2 | 10);
    words.extend(states.iter().enumerate().map(|(k, s)| if is_place(k) { middle } else { *s }));
    image.extend(words.iter().flat_map(|w| w.to_le_bytes()));
    assert!(image.len() < 0x3_0000, "too much for its memory");
    image
}

fn here(image: &[u8], model: EspModel) -> String {
    // As the tools write what is loaded first.
    let number = match model {
        EspModel::C3 => 5,
        EspModel::C6 => 13,
        EspModel::H2 => 16,
        EspModel::S3 => 9,
        EspModel::S2 => 2,
        EspModel::First => 0,
    };
    let base = chip(model).base;
    let words = [0x2002_01E9u32, base, 0xEE, number, 0, 0, base, image.len() as u32];
    let mut flash: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    flash.extend(image);
    flash.resize((flash.len() + 1).next_multiple_of(16) - 1, 0);
    flash.push(image.iter().fold(0xEF, |sum, b| sum ^ b));
    let mut esp = Esp::new(model, &flash, 4 << 20, model.quartz());
    let mut said = String::new();
    loop {
        esp.run(esp.now() + 1.0);
        said += &String::from_utf8_lossy(&esp.said());
        let tells = said.split_once("#\n").map(|s| s.1);
        if tells.is_some_and(|s| s.contains(['.', '!'])) || esp.now() > 5.0 && tells.is_none() {
            return tells.unwrap_or(&said).to_owned();
        }
    }
}

fn there(image: &[u8]) -> std::io::Result<String> {
    let path = std::env::temp_dir().join(format!("against-{}.bin", std::process::id()));
    std::fs::write(&path, image)?;
    let out = Command::new("qemu-system-riscv32")
        .args(["-M", "virt", "-bios", "none", "-display", "none", "-monitor", "none", "-serial", "stdio"])
        .args(["-device", &format!("loader,file={},addr=0x80000000", path.display())])
        .output()?;
    std::fs::remove_file(path)?;
    let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    Ok(said.split_once("#\n").map_or(said.clone(), |s| s.1.to_owned()))
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let model = match args.first().map(String::as_str) {
        Some("c3") => EspModel::C3,
        Some("h2") => EspModel::H2,
        _ => EspModel::C6,
    };
    let number = |k: usize, usual| args.get(k).and_then(|a| a.parse().ok()).unwrap_or(usual);
    let (each, count): (usize, usize) = (number(1, 40), number(2, 200));
    let only = args.get(3);
    let mut luck = Luck(0x9E37_79B9_7F4A_7C15);
    let more = if model == EspModel::C3 { &[] } else { IN_ONE_GO };
    let mut ops = Vec::new();
    for (name, pattern) in KINDS.iter().chain(more).filter(|k| only.is_none_or(|o| k.0.contains(&**o))) {
        for _ in 0..each {
            ops.push(One { name, code: luck.encode(name, pattern), touches: name.ends_with('*') });
        }
    }
    let states: Vec<u32> = (0..2 * count * STATE).map(|_| luck.value()).collect();
    let both = |ops: &[One], all: bool| -> std::io::Result<[String; 2]> {
        let begun = std::time::Instant::now();
        let mut ours = String::new();
        for some in ops.chunks(PART) {
            ours += &here(&image(some, &states, &chip(model), all), model);
        }
        let middle = begun.elapsed();
        let mut its = String::new();
        for some in ops.chunks(PART) {
            its += &there(&image(some, &states, &QEMU, all))?;
        }
        eprintln!("{middle:.1?} here, {:.1?} in QEMU", begun.elapsed() - middle);
        Ok([ours, its])
    };
    let [ours, its] = both(&ops, false)?;
    let results = |said: &str| -> Vec<String> {
        said.lines().filter(|l| !l.ends_with('.')).map(str::to_owned).collect()
    };
    let (ours, its) = (results(&ours), results(&its));
    for (who, said) in [("Here", &ours), ("QEMU", &its)] {
        if said.len() < ops.len() {
            println!("{who} stopped after {} of {}: {:?}", said.len(), ops.len(), said.last());
        }
    }
    let differ: Vec<usize> =
        ours.iter().zip(&its).enumerate().filter(|(_, (a, b))| a != b).map(|(k, _)| k).collect();
    println!("{} instructions with {count} states each, {} differ", ops.len(), differ.len());
    let mut shown = Vec::new();
    for k in differ {
        let op = &ops[k];
        if shown.contains(&op.name) || shown.len() >= 12 {
            continue;
        }
        shown.push(op.name);
        println!("{} {:04x?}", op.name, op.code);
        let [ours, its] = both(&ops[k..=k], true)?;
        let words = |said: &str| -> Vec<u32> {
            said.split_whitespace().filter_map(|w| u32::from_str_radix(w, 16).ok()).collect()
        };
        let (ours, its) = (words(&ours), words(&its));
        let step = STATE + if op.touches { 64 } else { 0 };
        let wrong = ours.chunks(step).zip(its.chunks(step)).enumerate().filter(|(_, (a, b))| a != b);
        for (j, (a, b)) in wrong.take(4).filter(|(_, (a, b))| a.len() == step && b.len() == step) {
            let from = &states[(j + if op.touches { count } else { 0 }) * STATE..][..STATE];
            for i in (0..step).filter(|i| a[*i] != b[*i]) {
                println!("  state {j}, word {i}: {:08x} here, {:08x} there, {:08x?} before", a[i], b[i], from.get(i));
            }
            println!("  x {from:08x?}");
        }
    }
    Ok(())
}
