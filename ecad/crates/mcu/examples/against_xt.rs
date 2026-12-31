//! Holds the instructions of the Xtensa processor against QEMU (`qemu-system-xtensa`, the core `de233_fpu`):
//! random registers go into random instructions, and all that comes out has to be the same.
//!
//! `against_xt [how many of each kind] [states for each] [kind or all] [core of QEMU]`. The usual core has no
//! `muluh` and `mulsh`, so those are left out.

use ecad_mcu::run_bare_xtensa;
use std::process::Command;

const BASE: u32 = 0;
const SIZE: usize = 24 << 20;
/// Where things are from the base on: the program, the states, and what comes out.
const START: usize = 0x1000;
const STATES: usize = 0x90_0000;
const AREA: usize = 0xF0_0000;
const RESULTS: usize = 0xF1_0000;
/// Words of a state: 16 registers, 16 numbers with a point, and the rest.
const WORDS: usize = 44;
const OUT: usize = 46;

/// Special registers that hold what the frame around an instruction needs.
const FROM: u32 = 210;
const TO: u32 = 211;
const SPARE: u32 = 212;
const PLACE: u32 = 213;
const CAUSE: u32 = 214;
const COUNT: u32 = 215;
const SHIFT: u32 = 3;
const BITS: u32 = 4;
const COMPARE: u32 = 12;
const SUM: u32 = 16;
const FACTORS: u32 = 32;

struct Luck(u64);

impl Luck {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }

    /// Numbers in which mistakes hide.
    fn value(&mut self) -> u32 {
        let n = self.next();
        match self.next() % 8 {
            0 => n & 3,
            1 => (n & 3).wrapping_neg(),
            2 => 1 << (n & 31),
            3 => (1u32 << (n & 31)).wrapping_sub(1),
            4 => n & 0xFFFF,
            _ => n,
        }
    }

    fn float(&mut self) -> u32 {
        const ODD: [u32; 12] = [
            0, 0x8000_0000, 0x7F80_0000, 0xFF80_0000, 0x3F80_0000, 0xBF80_0000, 0x3F00_0000, 0x7F7F_FFFF, 1, 0x80_0000,
            0x4F00_0000, 0xCF00_0000,
        ];
        let n = self.next();
        match self.next() % 4 {
            0 => ODD[n as usize % ODD.len()],
            1 => n,
            // Near to one another and to whole numbers.
            2 => (((n as i32) >> 12) as f32 / 16.0).to_bits(),
            _ => ((n as i32 >> (n & 15)) as f32 * 1.001).to_bits(),
        }
    }
}

/// `r s t` stand for registers, `i` for any bit, `-` for a branch of six bytes. What stands behind the name says
/// more: `*` takes its register `s` for an address, `f` counts with a point.
const KINDS: &[(&str, &str)] = &[
    ("and", "0001 0000 rrrr ssss tttt 0000"),
    ("or", "0010 0000 rrrr ssss tttt 0000"),
    ("xor", "0011 0000 rrrr ssss tttt 0000"),
    ("ssr", "0100 0000 0000 ssss 0000 0000"),
    ("ssl", "0100 0000 0001 ssss 0000 0000"),
    ("ssa8l", "0100 0000 0010 ssss 0000 0000"),
    ("ssa8b", "0100 0000 0011 ssss 0000 0000"),
    ("ssai", "0100 0000 0100 iiii 000i 0000"),
    ("nsa", "0100 0000 1110 ssss tttt 0000"),
    ("nsau", "0100 0000 1111 ssss tttt 0000"),
    ("neg", "0110 0000 rrrr 0000 tttt 0000"),
    ("abs", "0110 0000 rrrr 0001 tttt 0000"),
    ("add", "1000 0000 rrrr ssss tttt 0000"),
    ("addx2", "1001 0000 rrrr ssss tttt 0000"),
    ("addx4", "1010 0000 rrrr ssss tttt 0000"),
    ("addx8", "1011 0000 rrrr ssss tttt 0000"),
    ("sub", "1100 0000 rrrr ssss tttt 0000"),
    ("subx2", "1101 0000 rrrr ssss tttt 0000"),
    ("subx4", "1110 0000 rrrr ssss tttt 0000"),
    ("subx8", "1111 0000 rrrr ssss tttt 0000"),
    ("any4", "0000 0000 1000 ii00 bbbb 0000"),
    ("all4", "0000 0000 1001 ii00 bbbb 0000"),
    ("any8", "0000 0000 1010 i000 bbbb 0000"),
    ("all8", "0000 0000 1011 i000 bbbb 0000"),
    ("slli", "0000 0001 rrrr ssss iii1 0000"),
    ("slli", "0001 0001 rrrr ssss iiii 0000"),
    ("srai", "001i 0001 rrrr iiii tttt 0000"),
    ("srli", "0100 0001 rrrr iiii tttt 0000"),
    ("src", "1000 0001 rrrr ssss tttt 0000"),
    ("srl", "1001 0001 rrrr 0000 tttt 0000"),
    ("sll", "1010 0001 rrrr ssss 0000 0000"),
    ("sra", "1011 0001 rrrr 0000 tttt 0000"),
    ("mul16u", "1100 0001 rrrr ssss tttt 0000"),
    ("mul16s", "1101 0001 rrrr ssss tttt 0000"),
    ("andb", "0000 0010 bbbb bbbb bbbb 0000"),
    ("andbc", "0001 0010 bbbb bbbb bbbb 0000"),
    ("orb", "0010 0010 bbbb bbbb bbbb 0000"),
    ("orbc", "0011 0010 bbbb bbbb bbbb 0000"),
    ("xorb", "0100 0010 bbbb bbbb bbbb 0000"),
    ("mull", "1000 0010 rrrr ssss tttt 0000"),
    ("quou", "1100 0010 rrrr ssss tttt 0000"),
    ("quos", "1101 0010 rrrr ssss tttt 0000"),
    ("remu", "1110 0010 rrrr ssss tttt 0000"),
    ("rems", "1111 0010 rrrr ssss tttt 0000"),
    ("sext", "0010 0011 rrrr ssss iiii 0000"),
    ("clamps", "0011 0011 rrrr ssss iiii 0000"),
    ("min", "0100 0011 rrrr ssss tttt 0000"),
    ("max", "0101 0011 rrrr ssss tttt 0000"),
    ("saltu", "0110 0010 rrrr ssss tttt 0000"),
    ("salt", "0111 0010 rrrr ssss tttt 0000"),
    ("minu", "0110 0011 rrrr ssss tttt 0000"),
    ("maxu", "0111 0011 rrrr ssss tttt 0000"),
    ("moveqz", "1000 0011 rrrr ssss tttt 0000"),
    ("movnez", "1001 0011 rrrr ssss tttt 0000"),
    ("movltz", "1010 0011 rrrr ssss tttt 0000"),
    ("movgez", "1011 0011 rrrr ssss tttt 0000"),
    ("movf", "1100 0011 rrrr ssss bbbb 0000"),
    ("movt", "1101 0011 rrrr ssss bbbb 0000"),
    ("extui", "iiii 010i rrrr iiii tttt 0000"),
    ("movi", "iiii iiii 1010 iiii tttt 0010"),
    ("addi", "iiii iiii 1100 ssss tttt 0010"),
    ("addmi", "iiii iiii 1101 ssss tttt 0010"),
    ("add.n", "rrrr ssss tttt 1010"),
    ("addi.n", "rrrr ssss iiii 1011"),
    ("movi.n", "iiii ssss 0iii 1100"),
    ("mov.n", "0000 ssss tttt 1101"),
    ("l8ui*", "iiii iiii 0000 ssss tttt 0010"),
    ("l16ui*", "iiii iiii 0001 ssss tttt 0010"),
    ("l32i*", "iiii iiii 0010 ssss tttt 0010"),
    ("s8i*", "iiii iiii 0100 ssss tttt 0010"),
    ("s16i*", "iiii iiii 0101 ssss tttt 0010"),
    ("s32i*", "iiii iiii 0110 ssss tttt 0010"),
    ("l16si*", "iiii iiii 1001 ssss tttt 0010"),
    ("s32c1i*", "0000 0000 1110 ssss tttt 0010"),
    ("l32i.n*", "iiii ssss tttt 1000"),
    ("s32i.n*", "iiii ssss tttt 1001"),
    ("umul.aa", "0111 00ii 0000 ssss tttt 0100"),
    ("mul.aa", "0111 01ii 0000 ssss tttt 0100"),
    ("mul.ad", "0011 01ii 0000 ssss 0i00 0100"),
    ("mul.da", "0110 01ii 0i00 0000 tttt 0100"),
    ("mul.dd", "0010 01ii 0i00 0000 0i00 0100"),
    ("mula.aa", "0111 10ii 0000 ssss tttt 0100"),
    ("mula.ad", "0011 10ii 0000 ssss 0i00 0100"),
    ("mula.da", "0110 10ii 0i00 0000 tttt 0100"),
    ("mula.dd", "0010 10ii 0i00 0000 0i00 0100"),
    ("muls.aa", "0111 11ii 0000 ssss tttt 0100"),
    ("muls.dd", "0010 11ii 0i00 0000 0i00 0100"),
    ("mula.da.ldinc*", "0100 10ii 0iii ssss tttt 0100"),
    ("mula.da.lddec*", "0101 10ii 0iii ssss tttt 0100"),
    ("mula.dd.ldinc*", "0000 10ii 0iii ssss 0i00 0100"),
    ("mula.dd.lddec*", "0001 10ii 0iii ssss 0i00 0100"),
    ("ldinc*", "1000 0000 00ii ssss 0000 0100"),
    ("lddec*", "1001 0000 00ii ssss 0000 0100"),
    ("beqz-", "0000 0000 0010 ssss 0001 0110"),
    ("bnez-", "0000 0000 0010 ssss 0101 0110"),
    ("bltz-", "0000 0000 0010 ssss 1001 0110"),
    ("bgez-", "0000 0000 0010 ssss 1101 0110"),
    ("beqi-", "0000 0010 iiii ssss 0010 0110"),
    ("bnei-", "0000 0010 iiii ssss 0110 0110"),
    ("blti-", "0000 0010 iiii ssss 1010 0110"),
    ("bgei-", "0000 0010 iiii ssss 1110 0110"),
    ("bltui-", "0000 0010 iiii ssss 1011 0110"),
    ("bgeui-", "0000 0010 iiii ssss 1111 0110"),
    ("bf-", "0000 0010 0000 bbbb 0111 0110"),
    ("bt-", "0000 0010 0001 bbbb 0111 0110"),
    ("b-", "0000 0010 iiii ssss tttt 0111"),
    ("j-", "0000 0000 0000 0000 1000 0110"),
    ("lsi*", "iiii iiii 0000 ssss tttt 0011"),
    ("ssi*", "iiii iiii 0100 ssss tttt 0011"),
    ("lsiu*", "iiii iiii 1000 ssss tttt 0011"),
    ("ssiu*", "iiii iiii 1100 ssss tttt 0011"),
    ("add.s", "0000 1010 rrrr ssss tttt 0000"),
    ("sub.s", "0001 1010 rrrr ssss tttt 0000"),
    ("mul.s", "0010 1010 rrrr ssss tttt 0000"),
    ("madd.s", "0100 1010 rrrr ssss tttt 0000"),
    ("msub.s", "0101 1010 rrrr ssss tttt 0000"),
    ("round.s", "1000 1010 rrrr ssss iiii 0000"),
    ("trunc.s", "1001 1010 rrrr ssss iiii 0000"),
    ("floor.s", "1010 1010 rrrr ssss iiii 0000"),
    ("ceil.s", "1011 1010 rrrr ssss iiii 0000"),
    ("float.s", "1100 1010 rrrr ssss iiii 0000"),
    ("ufloat.s", "1101 1010 rrrr ssss iiii 0000"),
    ("utrunc.s", "1110 1010 rrrr ssss iiii 0000"),
    ("mov.s", "1111 1010 rrrr ssss 0000 0000"),
    ("abs.s", "1111 1010 rrrr ssss 0001 0000"),
    ("neg.s", "1111 1010 rrrr ssss 0110 0000"),
    ("rfr", "1111 1010 rrrr ssss 0100 0000"),
    ("wfr", "1111 1010 rrrr ssss 0101 0000"),
    ("const.s", "1111 1010 rrrr 00ii 0011 0000"),
    ("un.s", "0001 1011 bbbb ssss tttt 0000"),
    ("oeq.s", "0010 1011 bbbb ssss tttt 0000"),
    ("ueq.s", "0011 1011 bbbb ssss tttt 0000"),
    ("olt.s", "0100 1011 bbbb ssss tttt 0000"),
    ("ult.s", "0101 1011 bbbb ssss tttt 0000"),
    ("ole.s", "0110 1011 bbbb ssss tttt 0000"),
    ("ule.s", "0111 1011 bbbb ssss tttt 0000"),
    ("moveqz.s", "1000 1011 rrrr ssss tttt 0000"),
    ("movnez.s", "1001 1011 rrrr ssss tttt 0000"),
    ("movltz.s", "1010 1011 rrrr ssss tttt 0000"),
    ("movgez.s", "1011 1011 rrrr ssss tttt 0000"),
    ("movf.s", "1100 1011 rrrr ssss bbbb 0000"),
    ("movt.s", "1101 1011 rrrr ssss bbbb 0000"),
];

struct One {
    name: &'static str,
    word: u32,
    long: usize,
}

fn encode(luck: &mut Luck, name: &'static str, pattern: &str) -> One {
    let bits: Vec<char> = pattern.chars().filter(|c| !c.is_whitespace()).collect();
    let word = bits.iter().fold(0, |all, c| {
        all << 1 | match c {
            '1' => 1,
            '0' => 0,
            _ => luck.next() & 1,
        }
    });
    One { name, word, long: bits.len() / 8 }
}

/// Writes the program, byte by byte.
struct Program {
    bytes: Vec<u8>,
}

impl Program {
    fn put(&mut self, word: u32) {
        self.bytes.extend(&word.to_le_bytes()[..3]);
    }

    fn three(&mut self, op2: u32, op1: u32, r: u32, s: u32, t: u32) {
        self.put(op2 << 20 | op1 << 16 | r << 12 | s << 8 | t << 4);
    }

    fn load(&mut self, t: u32, s: u32, word: u32) {
        self.put(word << 16 | 2 << 12 | s << 8 | t << 4 | 2);
    }

    fn store(&mut self, t: u32, s: u32, word: u32) {
        self.put(word << 16 | 6 << 12 | s << 8 | t << 4 | 2);
    }

    fn read(&mut self, t: u32, special: u32) {
        self.put(3 << 16 | special << 8 | t << 4);
    }

    fn write(&mut self, t: u32, special: u32) {
        self.put(0x13 << 16 | special << 8 | t << 4);
    }

    /// Any number: a small one, and what comes from shifts.
    fn set(&mut self, t: u32, value: u32) {
        let movi = |p: &mut Program, t: u32, v: u32| p.put((v & 0xFF) << 16 | 10 << 12 | (v >> 8 & 15) << 8 | t << 4 | 2);
        movi(self, t, value >> 21);
        for (part, shift) in [(value >> 10 & 0x7FF, 11), (value & 0x3FF, 10)] {
            // slli t, t, shift
            let sa = 32 - shift;
            self.three(sa >> 4, 1, t, t, sa & 15);
            // addmi and addi: the number has eleven bits, so in two steps.
            let low = part & 0xFF;
            let sign = u32::from(low >= 128);
            self.put(((part >> 8) + sign) << 16 | 13 << 12 | t << 8 | t << 4 | 2);
            self.put(low << 16 | 12 << 12 | t << 8 | t << 4 | 2);
        }
    }

    fn address(&mut self, t: u32, at: usize) {
        self.set(t, BASE + at as u32);
    }
}

fn program(ops: &[One], count: usize, tells_all: bool) -> Vec<u8> {
    let mut vectors = Program { bytes: Vec::new() };
    // After an exception: keeps its cause and goes on behind the instruction.
    for at in [0x300, 0x340] {
        vectors.bytes.resize(at, 0);
        vectors.write(0, SPARE);
        vectors.read(0, 232);
        vectors.put(1 << 16 | 12 << 12 | 2);
        vectors.write(0, CAUSE);
        vectors.read(0, 177);
        vectors.put(3 << 16 | 12 << 12 | 2);
        vectors.write(0, 177);
        vectors.read(0, SPARE);
        vectors.three(0, 0, 3, 0, 0);
    }
    let mut p = Program { bytes: Vec::new() };
    p.address(2, 0);
    p.write(2, 231);
    p.set(2, 1);
    p.write(2, 224);
    // Lets `s32c1i` do its work in memory without a cache.
    p.set(2, 0x15);
    p.write(2, 99);
    p.set(2, 0x4_0020);
    p.write(2, 230);
    p.address(2, AREA + 0x4000);
    p.write(2, PLACE);
    for (n, op) in ops.iter().enumerate() {
        p.address(2, STATES);
        p.write(2, FROM);
        p.address(2, RESULTS + if tells_all { n * count * OUT * 4 } else { n * 4 });
        p.write(2, TO);
        p.set(2, count as u32);
        p.write(2, COUNT);
        let again = p.bytes.len();
        // All registers from the state.
        p.read(15, FROM);
        for f in 0..16 {
            p.put((16 + f) << 16 | 15 << 8 | f << 4 | 3);
        }
        let others = [SHIFT, BITS, COMPARE, SUM, SUM + 1, FACTORS, FACTORS + 1, FACTORS + 2, FACTORS + 3];
        for (k, special) in others.iter().enumerate() {
            p.load(2, 15, 32 + k as u32);
            p.write(2, *special);
        }
        p.set(2, 0);
        p.write(2, CAUSE);
        for k in 0..16 {
            p.load(k, 15, k);
        }
        if op.name.ends_with('*') {
            p.read(op.word >> 8 & 15, PLACE);
        }
        p.bytes.extend(&op.word.to_le_bytes()[..op.long]);
        // What a branch leaves out.
        if op.name.ends_with('-') {
            p.three(4, 0, 4, 5, 1);
        }
        p.write(0, SPARE);
        p.address(0, AREA);
        for k in 1..16 {
            p.store(k, 0, k);
        }
        p.read(1, SPARE);
        p.store(1, 0, 0);
        for f in 0..16 {
            p.put((16 + f) << 16 | 4 << 12 | f << 4 | 3);
        }
        for (k, special) in others.iter().chain(&[CAUSE]).enumerate() {
            p.read(1, *special);
            p.store(1, 0, 32 + k as u32);
        }
        p.read(1, PLACE);
        p.load(2, 1, 0);
        p.store(2, 0, 42);
        p.three(2, 0, 3, 0, 0);
        // Into one number, or as it is.
        p.read(1, TO);
        p.set(3, OUT as u32 - 3);
        if tells_all {
            p.put(11 << 16 | 8 << 12 | 3 << 8 | 7 << 4 | 6);
            p.load(4, 0, 0);
            p.store(4, 1, 0);
            p.put(4 << 16 | 12 << 12 | 2);
            p.put(4 << 16 | 12 << 12 | 1 << 8 | 1 << 4 | 2);
        } else {
            p.load(2, 1, 0);
            p.put(17 << 16 | 8 << 12 | 3 << 8 | 7 << 4 | 6);
            p.load(4, 0, 0);
            p.put(4 << 16 | 12 << 12 | 2);
            // hash = hash * 9 + word, then its bits turned round by seven.
            p.three(11, 0, 2, 2, 2);
            p.three(8, 0, 2, 2, 4);
            p.three(4, 0, 4, 7, 0);
            p.three(8, 1, 2, 2, 2);
            p.store(2, 1, 0);
        }
        if tells_all {
            // It went on by itself, and three words stay free.
            p.put(12 << 16 | 12 << 12 | 1 << 8 | 1 << 4 | 2);
            p.write(1, TO);
        }
        p.read(1, FROM);
        p.put(((WORDS as u32 * 4) >> 8 | u32::from(WORDS * 4 & 255 >= 128)) << 16 | 13 << 12 | 1 << 8 | 1 << 4 | 2);
        p.put((WORDS as u32 * 4 & 0xFF) << 16 | 12 << 12 | 1 << 8 | 1 << 4 | 2);
        p.write(1, FROM);
        p.read(1, COUNT);
        p.put(0xFF << 16 | 12 << 12 | 1 << 8 | 1 << 4 | 2);
        p.write(1, COUNT);
        // beqz over a jump, as the way is far.
        p.put(2 << 12 | 1 << 8 | 1 << 4 | 6);
        let by = again as i32 - p.bytes.len() as i32 - 4;
        p.put((by as u32) << 6 & 0xFF_FFC0 | 6);
    }
    // Writes all results, and ends.
    p.set(2, 4);
    p.set(3, 1);
    p.address(4, RESULTS);
    p.set(5, results(ops.len(), count, tells_all) as u32);
    p.three(0, 0, 5, 1, 0);
    p.set(2, 4);
    p.set(3, 1);
    p.address(4, AREA + 0x3000);
    p.set(5, 0x2000);
    p.three(0, 0, 5, 1, 0);
    p.set(2, 1);
    p.set(3, 0);
    p.three(0, 0, 5, 1, 0);
    p.three(0, 0, 7, 0, 0);
    assert!(START + p.bytes.len() < STATES, "too much for its memory");
    let mut memory = vectors.bytes;
    memory.resize(START, 0);
    memory.extend(p.bytes);
    memory
}

fn results(ops: usize, count: usize, tells_all: bool) -> usize {
    if tells_all { ops * count * OUT * 4 } else { ops * 4 }
}

fn image(ops: &[One], states: &[u32], count: usize, tells_all: bool) -> Vec<u8> {
    let mut memory = program(ops, count, tells_all);
    memory.resize(STATES, 0);
    memory.extend(states.iter().flat_map(|w| w.to_le_bytes()));
    assert!(memory.len() <= AREA);
    memory.resize(AREA + 0x3000, 0);
    let mut luck = Luck(77);
    memory.extend((0..0x800).flat_map(|_| luck.next().to_le_bytes()));
    memory
}

fn here(image: &[u8], size: usize) -> Vec<u8> {
    let mut memory = image.to_vec();
    memory.resize(SIZE, 0);
    let after = run_bare_xtensa(BASE, &memory, BASE + START as u32, 1 << 40);
    let mut out = after[RESULTS..RESULTS + size].to_vec();
    out.extend(&after[AREA + 0x3000..AREA + 0x5000]);
    out
}

fn there(image: &[u8], model: &str) -> std::io::Result<Vec<u8>> {
    let path = std::env::temp_dir().join(format!("against-{}.bin", std::process::id()));
    std::fs::write(&path, image)?;
    let out = Command::new("qemu-system-xtensa")
        .args(["-M", "sim", "-cpu", model, "-m", "64M", "-semihosting", "-display", "none", "-monitor", "none"])
        .args(["-serial", "none", "-device", &format!("loader,file={},addr=0,force-raw=on", path.display())])
        .args(["-device", &format!("loader,addr={:#x},cpu-num=0", BASE + START as u32)])
        .output()?;
    std::fs::remove_file(path)?;
    if !out.stderr.is_empty() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(out.stdout)
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |k: usize, usual| args.get(k).and_then(|a| a.parse().ok()).unwrap_or(usual);
    let (each, count): (usize, usize) = (number(0, 40), number(1, 100));
    let only = args.get(2).filter(|o| *o != "all");
    let model = args.get(3).map_or("de233_fpu", |m| m);
    let mut luck = Luck(0x9E37_79B9_7F4A_7C15);
    let mut ops = Vec::new();
    for (name, pattern) in KINDS.iter().filter(|k| only.is_none_or(|o| k.0.starts_with(&**o))) {
        for _ in 0..each {
            ops.push(encode(&mut luck, name, pattern));
        }
    }
    let states: Vec<u32> = (0..count * WORDS)
        .map(|k| match k % WORDS {
            16..32 => luck.float(),
            32 => luck.next() % 33,
            33 => luck.next() & 0xFFFF,
            _ => luck.value(),
        })
        .collect();
    let mut wrong: Vec<&One> = Vec::new();
    for some in ops.chunks(7000) {
        let image = image(some, &states, count, false);
        let (ours, its) = (here(&image, results(some.len(), count, false)), there(&image, model)?);
        if ours.len() != its.len() {
            println!("QEMU gave {} bytes of {}", its.len(), ours.len());
            return Ok(());
        }
        let words = |all: &[u8]| -> Vec<u32> { all.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect() };
        let (ours, its) = (words(&ours), words(&its));
        // At some places of a long program QEMU refuses sound instructions for booleans. So each that differs is tried
        // again alone.
        for (_, op) in some.iter().enumerate().filter(|(k, _)| ours[*k] != its[*k]) {
            let one = [One { name: op.name, word: op.word, long: op.long }];
            let image = self::image(&one, &states, count, false);
            if here(&image, 4)[..4] != there(&image, model)?[..4] {
                wrong.push(op);
            }
        }
        if ours[some.len()..] != its[some.len()..] {
            println!("the memory differs at the end");
        }
    }
    println!("{} instructions with {count} states each, {} differ", ops.len(), wrong.len());
    let mut seen: Vec<&str> = Vec::new();
    for op in wrong {
        if seen.contains(&op.name) {
            continue;
        }
        seen.push(op.name);
        let one = [One { name: op.name, word: op.word, long: op.long }];
        let count = count.min(400);
        let image = image(&one, &states[..count * WORDS], count, true);
        let (ours, its) = (here(&image, results(1, count, true)), there(&image, model)?);
        let is_other = |k: &usize| ours[*k] != its[*k];
        let Some(at) = (0..count * OUT * 4).find(is_other) else { continue };
        let (state, word) = (at / 4 / OUT, at / 4 % OUT);
        let get = |all: &[u8]| u32::from_le_bytes(all[at & !3..][..4].try_into().unwrap());
        let s = &states[state * WORDS..][..WORDS];
        let (r, a, b) = (op.word >> 12 & 15, op.word >> 8 & 15, op.word >> 4 & 15);
        println!(
            "{} {:06x} state {state}: word {word} is {:08x} here and {:08x} there; r{r} s{a} t{b}: a {:08x} {:08x} {:08x} f {:08x} {:08x} {:08x} sar {}",
            op.name, op.word, get(&ours), get(&its),
            s[r as usize], s[a as usize], s[b as usize],
            s[r as usize + 16], s[a as usize + 16], s[b as usize + 16], s[32]
        );
    }
    Ok(())
}
