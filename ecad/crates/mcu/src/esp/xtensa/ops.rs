//! Takes the instructions of an Xtensa processor apart (LX6 and LX7, as in the ESP32, S2 and S3).

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Kind {
    Nop,
    Set,
    Literal,
    Move,
    MoveSp,
    And,
    Or,
    Xor,
    Add,
    Add2,
    Add4,
    Add8,
    Sub,
    Sub2,
    Sub4,
    Sub8,
    AddI,
    Neg,
    Abs,
    SllI,
    SrlI,
    SraI,
    /// Some bits: `v` is the first of them, `b` how many.
    Bits,
    Sll,
    Srl,
    Sra,
    Src,
    ShiftRight,
    ShiftLeft,
    ShiftBytes,
    ShiftBytesBig,
    ShiftBy,
    Signs,
    Zeros,
    Sext,
    Clamp,
    Min,
    Max,
    Minu,
    Maxu,
    IsBelow,
    IsLess,
    IfZero,
    IfNot,
    IfLess,
    IfMore,
    IfFalse,
    IfTrue,
    Mul16u,
    Mul16s,
    Mul,
    Muluh,
    Mulsh,
    Divu,
    Div,
    Remu,
    Rem,
    BitAnd,
    BitAndNot,
    BitOr,
    BitOrNot,
    BitXor,
    /// Whether any of so many bits, or all of them.
    Any,
    All,
    LoadBu,
    LoadHu,
    LoadH,
    LoadW,
    StoreB,
    StoreH,
    StoreW,
    StoreIf,
    Mac,
    Read,
    Write,
    Swap,
    ReadUser,
    WriteUser,
    ReadFar,
    WriteFar,
    /// The way of an address: this chip leads each one to itself.
    Way,
    // Numbers with a point.
    FLoad,
    FLoadMove,
    FLoadBy,
    FLoadByMove,
    FStore,
    FStoreMove,
    FStoreBy,
    FStoreByMove,
    FAdd,
    FSub,
    FMul,
    FMulAdd,
    FMulSub,
    FMulAddN,
    FDivN,
    FRound,
    FTrunc,
    FFloor,
    FCeil,
    FTruncU,
    FOf,
    FOfU,
    FMove,
    FAbs,
    FNeg,
    FConst,
    FGet,
    FSet,
    FDiv0,
    FRecip0,
    FSqrt0,
    FRsqrt0,
    FNexp,
    FMksadj,
    FMkdadj,
    FAddExp,
    FAddExpM,
    FUn,
    FOeq,
    FUeq,
    FOlt,
    FUlt,
    FOle,
    FUle,
    FIfZero,
    FIfNot,
    FIfLess,
    FIfMore,
    FIfFalse,
    FIfTrue,
    /// Pins that belong to the processor itself.
    OwnIn,
    OwnOut,
    OwnSet,
    /// Many numbers at once, only in the ESP32-S3. `v` is the whole instruction.
    Vector,
    // What a piece of the program ends with.
    Beqz,
    Bnez,
    Bltz,
    Bgez,
    BeqI,
    BneI,
    BltI,
    BgeI,
    BltuI,
    BgeuI,
    Bnone,
    Beq,
    Blt,
    Bltu,
    Ball,
    Bbc,
    BbcI,
    Bany,
    Bne,
    Bge,
    Bgeu,
    Bnall,
    Bbs,
    BbsI,
    Bf,
    Bt,
    Jump,
    JumpTo,
    Call,
    CallTo,
    Return,
    ReturnWindow,
    Entry,
    Loop,
    LoopNez,
    LoopGtz,
    /// As `Write` and `Swap`, where what follows may run otherwise.
    WriteNow,
    SwapNow,
    Hold,
    Wait,
    Turn,
    /// Back from an exception: `v` tells from which.
    Back,
    BackWindow,
    Break,
    System,
    Unknown,
}

impl Kind {
    pub fn ends(self) -> bool {
        self >= Kind::Beqz
    }

    /// Whether it needs the part for numbers with a point.
    pub fn is_float(self) -> bool {
        (Kind::FLoad..=Kind::FIfTrue).contains(&self)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Op {
    pub kind: Kind,
    pub d: u8,
    pub a: u8,
    pub b: u8,
    /// The highest group of four registers that it touches.
    pub high: u8,
    pub v: i32,
}

/// The numbers of the special registers that count here.
pub mod special {
    pub const LOOP_BEGIN: u8 = 0;
    pub const LOOP_END: u8 = 1;
    pub const LOOP_COUNT: u8 = 2;
    pub const SHIFT: u8 = 3;
    pub const BITS: u8 = 4;
    pub const COMPARE: u8 = 12;
    pub const SUM_LOW: u8 = 16;
    pub const SUM_HIGH: u8 = 17;
    pub const FACTORS: u8 = 32;
    pub const WINDOW: u8 = 72;
    pub const WINDOWS: u8 = 73;
    pub const BACK: u8 = 177;
    pub const DOUBLE: u8 = 192;
    pub const STATES: u8 = 194;
    pub const ENABLED: u8 = 224;
    pub const RAISED: u8 = 226;
    pub const CLEARED: u8 = 227;
    pub const HEARD: u8 = 228;
    pub const STATE: u8 = 230;
    pub const TABLE: u8 = 231;
    pub const CAUSE: u8 = 232;
    pub const WHO: u8 = 235;
    pub const COUNT: u8 = 234;
    pub const VALUE: u8 = 238;
    pub const ALARMS: u8 = 240;
}

const CONST: [i32; 16] = [-1, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 16, 32, 64, 128, 256];
const CONST_U: [i32; 16] = [32768, 65536, 2, 3, 4, 5, 6, 7, 8, 10, 12, 16, 32, 64, 128, 256];

/// What the second number of a comparison stands for.
pub fn constant(k: u8, is_signed: bool) -> i32 {
    if is_signed { CONST[usize::from(k & 15)] } else { CONST_U[usize::from(k & 15)] }
}

/// How many bytes an instruction has that begins with this one.
pub fn length(first: u8) -> u32 {
    match first & 15 {
        0..=7 => 3,
        8..=13 => 2,
        _ => 4,
    }
}

/// Whether writing it can change what the instructions behind it do.
fn is_deep(register: u8) -> bool {
    use special::*;
    matches!(
        register,
        LOOP_BEGIN | LOOP_END | LOOP_COUNT | WINDOW | WINDOWS | ENABLED | RAISED | CLEARED | HEARD | STATE | COUNT
    ) || (ALARMS..ALARMS + 3).contains(&register)
}

/// `word` holds the bytes at `pc` from its lowest one on.
pub fn decode(word: u32, pc: u32) -> Op {
    let field = |at: u32| (word >> at & 15) as u8;
    let (t, s, r, op1, op2) = (field(4), field(8), field(12), field(16), field(20));
    let imm8 = (word >> 16 & 0xFF) as i32;
    let near = (word as i32) << 8 >> 24;
    // What touches registers of the window, as d, a, b.
    let op = |kind, d: u8, a: u8, b: u8, v: i32| Op { kind, d, a, b, v, high: d.max(a).max(b) >> 2 };
    // And what names others, with those of the window at the end.
    let other = |kind, d, a, b, v, uses: u8| Op { kind, d, a, b, v, high: uses >> 2 };
    let unknown = other(Kind::Unknown, 0, 0, 0, 0, 0);
    let there = |by: i32| pc.wrapping_add_signed(by + 4) as i32;
    match field(0) {
        0 => match op1 {
            0 => match op2 {
                0 => match r {
                    0 => match (t >> 2, t & 3) {
                        (2, 0) => other(Kind::Return, 0, 0, 0, 0, 0),
                        (2, 1) => other(Kind::ReturnWindow, 0, 0, 0, 0, 0),
                        (2, 2) => other(Kind::JumpTo, 0, s, 0, 0, s),
                        (3, n) => other(Kind::CallTo, n * 4, s, 0, 0, s.max(n * 4)),
                        _ => unknown,
                    },
                    1 => op(Kind::MoveSp, t, s, 0, 0),
                    2 => other(Kind::Nop, 0, 0, 0, 0, 0),
                    3 => match (t, s) {
                        (0, 0..=2) => other(Kind::Back, 0, 0, 0, i32::from(s == 2), 0),
                        (0, 4 | 5) => other(Kind::BackWindow, 0, 0, 0, i32::from(s == 5), 0),
                        (1, 2..=7) => other(Kind::Back, 0, 0, 0, s.into(), 0),
                        _ => unknown,
                    },
                    4 => other(Kind::Break, 0, 0, 0, 0, 0),
                    5 => other(Kind::System, 0, 0, 0, s.into(), 0),
                    6 => other(Kind::Hold, t, 0, 0, s.into(), t),
                    7 => other(Kind::Wait, 0, 0, 0, s.into(), 0),
                    8 => other(Kind::Any, t, s, 4, 0, 0),
                    9 => other(Kind::All, t, s, 4, 0, 0),
                    10 => other(Kind::Any, t, s, 8, 0, 0),
                    11 => other(Kind::All, t, s, 8, 0, 0),
                    _ => unknown,
                },
                1 => op(Kind::And, r, s, t, 0),
                2 if s == t => op(Kind::Move, r, s, 0, 0),
                2 => op(Kind::Or, r, s, t, 0),
                3 => op(Kind::Xor, r, s, t, 0),
                4 => match r {
                    0 => op(Kind::ShiftRight, 0, s, 0, 0),
                    1 => op(Kind::ShiftLeft, 0, s, 0, 0),
                    2 => op(Kind::ShiftBytes, 0, s, 0, 0),
                    3 => op(Kind::ShiftBytesBig, 0, s, 0, 0),
                    4 => other(Kind::ShiftBy, 0, 0, 0, i32::from(s | (t & 1) << 4), 0),
                    6 => op(Kind::ReadFar, t, s, 0, 0),
                    7 => op(Kind::WriteFar, 0, s, t, 0),
                    8 => other(Kind::Turn, 0, 0, 0, i32::from(t) << 28 >> 28, 0),
                    14 => op(Kind::Signs, t, s, 0, 0),
                    15 => op(Kind::Zeros, t, s, 0, 0),
                    _ => unknown,
                },
                5 => match r & 7 {
                    3 | 5 | 7 => op(Kind::Way, t, s, 0, 0),
                    4 => op(Kind::Nop, 0, s, 0, 0),
                    6 => op(Kind::Nop, 0, s, t, 0),
                    _ => unknown,
                },
                6 if s == 0 => op(Kind::Neg, r, t, 0, 0),
                6 if s == 1 => op(Kind::Abs, r, t, 0, 0),
                8 => op(Kind::Add, r, s, t, 0),
                9 => op(Kind::Add2, r, s, t, 0),
                10 => op(Kind::Add4, r, s, t, 0),
                11 => op(Kind::Add8, r, s, t, 0),
                12 => op(Kind::Sub, r, s, t, 0),
                13 => op(Kind::Sub2, r, s, t, 0),
                14 => op(Kind::Sub4, r, s, t, 0),
                15 => op(Kind::Sub8, r, s, t, 0),
                _ => unknown,
            },
            1 => match op2 {
                0 | 1 => op(Kind::SllI, r, s, 0, 32 - i32::from(t | (op2 & 1) << 4)),
                2 | 3 => op(Kind::SraI, r, t, 0, i32::from(s | (op2 & 1) << 4)),
                4 => op(Kind::SrlI, r, t, 0, s.into()),
                6 => {
                    let register = word >> 8 & 0xFF;
                    let kind = if is_deep(register as u8) { Kind::SwapNow } else { Kind::Swap };
                    other(kind, t, t, 0, register as i32, t)
                }
                8 => op(Kind::Src, r, s, t, 0),
                9 => op(Kind::Srl, r, t, 0, 0),
                10 => op(Kind::Sll, r, s, 0, 0),
                11 => op(Kind::Sra, r, t, 0, 0),
                12 => op(Kind::Mul16u, r, s, t, 0),
                13 => op(Kind::Mul16s, r, s, t, 0),
                _ => unknown,
            },
            2 => match op2 {
                0 => other(Kind::BitAnd, r, s, t, 0, 0),
                1 => other(Kind::BitAndNot, r, s, t, 0, 0),
                2 => other(Kind::BitOr, r, s, t, 0, 0),
                3 => other(Kind::BitOrNot, r, s, t, 0, 0),
                4 => other(Kind::BitXor, r, s, t, 0, 0),
                6 => op(Kind::IsBelow, r, s, t, 0),
                7 => op(Kind::IsLess, r, s, t, 0),
                8 => op(Kind::Mul, r, s, t, 0),
                10 => op(Kind::Muluh, r, s, t, 0),
                11 => op(Kind::Mulsh, r, s, t, 0),
                12 => op(Kind::Divu, r, s, t, 0),
                13 => op(Kind::Div, r, s, t, 0),
                14 => op(Kind::Remu, r, s, t, 0),
                15 => op(Kind::Rem, r, s, t, 0),
                _ => unknown,
            },
            3 => match op2 {
                0 => other(Kind::Read, t, 0, 0, (word >> 8 & 0xFF) as i32, t),
                1 => {
                    let register = word >> 8 & 0xFF;
                    let kind = if is_deep(register as u8) { Kind::WriteNow } else { Kind::Write };
                    other(kind, 0, t, 0, register as i32, t)
                }
                2 => op(Kind::Sext, r, s, 0, i32::from(t) + 7),
                3 => op(Kind::Clamp, r, s, 0, i32::from(t) + 7),
                4 => op(Kind::Min, r, s, t, 0),
                5 => op(Kind::Max, r, s, t, 0),
                6 => op(Kind::Minu, r, s, t, 0),
                7 => op(Kind::Maxu, r, s, t, 0),
                8 => op(Kind::IfZero, r, s, t, 0),
                9 => op(Kind::IfNot, r, s, t, 0),
                10 => op(Kind::IfLess, r, s, t, 0),
                11 => op(Kind::IfMore, r, s, t, 0),
                12 => other(Kind::IfFalse, r, s, t, 0, r.max(s)),
                13 => other(Kind::IfTrue, r, s, t, 0, r.max(s)),
                14 => other(Kind::ReadUser, r, 0, 0, i32::from(s) << 4 | i32::from(t), r),
                _ => other(Kind::WriteUser, 0, t, 0, i32::from(r) << 4 | i32::from(s), t),
            },
            4 | 5 => other(Kind::Bits, r, t, op2 + 1, i32::from(s | (op1 & 1) << 4), r.max(t)),
            6 | 7 => other(Kind::Vector, 0, 0, 0, (word & 0xFF_FFFF) as i32, 0),
            8 => {
                let kind = match op2 {
                    0 => Kind::FLoadBy,
                    1 => Kind::FLoadByMove,
                    4 => Kind::FStoreBy,
                    5 => Kind::FStoreByMove,
                    _ => return unknown,
                };
                other(kind, r, s, t, 0, s.max(t))
            }
            9 => {
                let v = (i32::from(r) << 2) - 64;
                match op2 {
                    0 => op(Kind::LoadW, t, s, 0, v),
                    4 => op(Kind::StoreW, 0, s, t, v),
                    5 => op(Kind::StoreW, 0, s, t, i32::from(r) << 2),
                    _ => unknown,
                }
            }
            10 => {
                let to = |kind| other(kind, r, s, 0, t.into(), r);
                let three = |kind| other(kind, r, s, t, 0, 0);
                let two = |kind| other(kind, r, s, 0, 0, 0);
                match op2 {
                    0 => three(Kind::FAdd),
                    1 => three(Kind::FSub),
                    2 => three(Kind::FMul),
                    4 => three(Kind::FMulAdd),
                    5 => three(Kind::FMulSub),
                    6 => three(Kind::FMulAddN),
                    7 => three(Kind::FDivN),
                    8 => to(Kind::FRound),
                    9 => to(Kind::FTrunc),
                    10 => to(Kind::FFloor),
                    11 => to(Kind::FCeil),
                    12 => other(Kind::FOf, r, s, 0, t.into(), s),
                    13 => other(Kind::FOfU, r, s, 0, t.into(), s),
                    14 => to(Kind::FTruncU),
                    15 => match t {
                        0 => two(Kind::FMove),
                        1 => two(Kind::FAbs),
                        3 => other(Kind::FConst, r, 0, 0, s.into(), 0),
                        4 => to(Kind::FGet),
                        5 => other(Kind::FSet, r, s, 0, 0, s),
                        6 => two(Kind::FNeg),
                        7 => two(Kind::FDiv0),
                        8 => two(Kind::FRecip0),
                        9 => two(Kind::FSqrt0),
                        10 => two(Kind::FRsqrt0),
                        11 => two(Kind::FNexp),
                        12 => two(Kind::FMksadj),
                        13 => two(Kind::FMkdadj),
                        14 => two(Kind::FAddExp),
                        15 => two(Kind::FAddExpM),
                        _ => unknown,
                    },
                    _ => unknown,
                }
            }
            11 => {
                let kind = match op2 {
                    1 => Kind::FUn,
                    2 => Kind::FOeq,
                    3 => Kind::FUeq,
                    4 => Kind::FOlt,
                    5 => Kind::FUlt,
                    6 => Kind::FOle,
                    7 => Kind::FUle,
                    8 => return other(Kind::FIfZero, r, s, t, 0, t),
                    9 => return other(Kind::FIfNot, r, s, t, 0, t),
                    10 => return other(Kind::FIfLess, r, s, t, 0, t),
                    11 => return other(Kind::FIfMore, r, s, t, 0, t),
                    12 => Kind::FIfFalse,
                    13 => Kind::FIfTrue,
                    _ => return unknown,
                };
                other(kind, r, s, t, 0, 0)
            }
            _ => unknown,
        },
        1 => {
            let at = (pc.wrapping_add(3) & !3).wrapping_add(0xFFFC_0000 | (word >> 8 & 0xFFFF) << 2);
            op(Kind::Literal, t, 0, 0, at as i32)
        }
        2 => match r {
            0 => op(Kind::LoadBu, t, s, 0, imm8),
            1 => op(Kind::LoadHu, t, s, 0, imm8 * 2),
            2 | 11 => op(Kind::LoadW, t, s, 0, imm8 * 4),
            4 => op(Kind::StoreB, 0, s, t, imm8),
            5 => op(Kind::StoreH, 0, s, t, imm8 * 2),
            6 | 15 => op(Kind::StoreW, 0, s, t, imm8 * 4),
            7 => op(Kind::Nop, 0, s, 0, 0),
            9 => op(Kind::LoadH, t, s, 0, imm8 * 2),
            10 => op(Kind::Set, t, 0, 0, (i32::from(s) << 8 | imm8) << 20 >> 20),
            12 => op(Kind::AddI, t, s, 0, near),
            13 => op(Kind::AddI, t, s, 0, near << 8),
            14 => op(Kind::StoreIf, t, s, 0, imm8 * 4),
            _ => unknown,
        },
        3 => {
            let kind = match r {
                0 => Kind::FLoad,
                4 => Kind::FStore,
                8 => Kind::FLoadMove,
                12 => Kind::FStoreMove,
                _ => return unknown,
            };
            other(kind, t, s, 0, imm8 * 4, s)
        }
        4 => {
            // The eight pins of the processor itself, in the ESP32-S3.
            match (op2, op1, r) {
                (6, 5, 0) if s == 8 => return op(Kind::OwnIn, t, 0, 0, 0),
                (7, 2, 4) => return op(Kind::OwnOut, 0, t, s, 0),
                (7, 5 | 6, 4) => return other(Kind::OwnSet, 0, 0, 0, i32::from(op1 == 5) << 8 | i32::from(s) << 4 | i32::from(t), 0),
                _ => {}
            }
            // How the products are made, and what is loaded besides.
            // What names no register has to be zero, or it is an instruction for many numbers.
            let is_half = |f: u8| f & 0b1011 == 0;
            let is_known = match op2 {
                0 | 1 => op1 >> 2 == 2 && r < 8 && is_half(t),
                2 => op1 >> 2 != 0 && s == 0 && is_half(r) && is_half(t),
                3 => op1 >> 2 != 0 && r == 0 && is_half(t),
                4 | 5 => op1 >> 2 == 2 && r < 8,
                6 => op1 >> 2 != 0 && s == 0 && is_half(r),
                7 => r == 0,
                8 | 9 => op1 == 0 && t == 0 && r < 4,
                _ => false,
            };
            let has_load = matches!(op2, 0 | 1 | 4 | 5 | 8 | 9);
            let mut uses = if has_load || matches!(op2, 3 | 7) { s } else { 0 };
            uses = uses.max(if matches!(op2, 4..=7) { t } else { 0 });
            if is_known {
                other(Kind::Mac, r, s, t, i32::from(op2) << 4 | i32::from(op1), uses)
            } else {
                other(Kind::Vector, 0, 0, 0, (word & 0xFF_FFFF) as i32, 0)
            }
        }
        5 => {
            let to = (pc & !3).wrapping_add_signed((word as i32) << 8 >> 14 << 2).wrapping_add(4);
            let n = (t & 3) * 4;
            other(Kind::Call, n, 0, 0, to as i32, n)
        }
        6 => {
            let (n, m) = (t & 3, t >> 2);
            let far = there((word as i32) << 8 >> 20);
            match (n, m) {
                (0, _) => other(Kind::Jump, 0, 0, 0, there((word as i32) << 8 >> 14), 0),
                (1, 0) => op(Kind::Beqz, 0, s, 0, far),
                (1, 1) => op(Kind::Bnez, 0, s, 0, far),
                (1, 2) => op(Kind::Bltz, 0, s, 0, far),
                (1, _) => op(Kind::Bgez, 0, s, 0, far),
                (2, 0) => other(Kind::BeqI, 0, s, r, there(near), s),
                (2, 1) => other(Kind::BneI, 0, s, r, there(near), s),
                (2, 2) => other(Kind::BltI, 0, s, r, there(near), s),
                (2, _) => other(Kind::BgeI, 0, s, r, there(near), s),
                (_, 0) => other(Kind::Entry, 0, s, 0, (word >> 12 & 0xFFF) as i32 * 8, 0),
                (_, 1) => match r {
                    0 => other(Kind::Bf, 0, 0, s, there(near), 0),
                    1 => other(Kind::Bt, 0, 0, s, there(near), 0),
                    8 => op(Kind::Loop, 0, s, 0, there(imm8)),
                    9 => op(Kind::LoopNez, 0, s, 0, there(imm8)),
                    10 => op(Kind::LoopGtz, 0, s, 0, there(imm8)),
                    _ => unknown,
                },
                (_, 2) => other(Kind::BltuI, 0, s, r, there(near), s),
                _ => other(Kind::BgeuI, 0, s, r, there(near), s),
            }
        }
        7 => {
            let to = there(near);
            let kind = match r {
                0 => Kind::Bnone,
                1 => Kind::Beq,
                2 => Kind::Blt,
                3 => Kind::Bltu,
                4 => Kind::Ball,
                5 => Kind::Bbc,
                6 | 7 => return other(Kind::BbcI, 0, s, t | (r & 1) << 4, to, s),
                8 => Kind::Bany,
                9 => Kind::Bne,
                10 => Kind::Bge,
                11 => Kind::Bgeu,
                12 => Kind::Bnall,
                13 => Kind::Bbs,
                _ => return other(Kind::BbsI, 0, s, t | (r & 1) << 4, to, s),
            };
            op(kind, 0, s, t, to)
        }
        8 => op(Kind::LoadW, t, s, 0, i32::from(r) * 4),
        9 => op(Kind::StoreW, 0, s, t, i32::from(r) * 4),
        10 => op(Kind::Add, r, s, t, 0),
        11 => op(Kind::AddI, r, s, 0, if t == 0 { -1 } else { t.into() }),
        12 => {
            let six = i32::from((t & 3) << 4 | r);
            match t {
                0..=7 => {
                    let seven = i32::from((t & 7) << 4 | r);
                    op(Kind::Set, s, 0, 0, if seven >= 96 { seven - 128 } else { seven })
                }
                8..=11 => op(Kind::Beqz, 0, s, 0, there(six)),
                _ => op(Kind::Bnez, 0, s, 0, there(six)),
            }
        }
        13 => match (r, t) {
            (0, _) => op(Kind::Move, t, s, 0, 0),
            (15, 0) => other(Kind::Return, 0, 0, 0, 0, 0),
            (15, 1) => other(Kind::ReturnWindow, 0, 0, 0, 0, 0),
            (15, 2) => other(Kind::Break, 0, 0, 0, 1, 0),
            (15, 3) => other(Kind::Nop, 0, 0, 0, 0, 0),
            _ => unknown,
        },
        _ => other(Kind::Vector, 1, 0, 0, word as i32, 0),
    }
}
