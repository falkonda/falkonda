//! What a debugger sees of a processor: its registers, by the names and in the order that gdb has for them.

/// A register now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Register {
    pub name: &'static str,
    pub bits: u8,
    pub value: u64,
}

impl Register {
    pub(crate) fn new(name: &'static str, bits: u8, value: u64) -> Register {
        Register { name, bits, value }
    }
}

/// The kinds of processors that debuggers tell apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Avr,
    /// Cortex-M, and whether it calculates with a point.
    Arm { has_unit: bool },
    RiscV,
    /// The older ESP32.
    Xtensa,
}

pub(crate) const ARM: [&str; 23] = [
    "r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "sp", "lr", "pc", "xpsr", "msp",
    "psp", "primask", "basepri", "faultmask", "control",
];
pub(crate) const FLOAT: [&str; 16] =
    ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9", "d10", "d11", "d12", "d13", "d14", "d15"];
pub(crate) const RISC: [&str; 33] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "fp", "s1", "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "s2",
    "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4", "t5", "t6", "pc",
];
/// Of those that belong to the machine, the ones that tell why it is where it is.
pub(crate) const CONTROL: [(&str, u16); 6] =
    [("mstatus", 0x300), ("mtvec", 0x305), ("mscratch", 0x340), ("mepc", 0x341), ("mcause", 0x342), ("mtval", 0x343)];
pub(crate) const AVR: [&str; 35] = [
    "r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "r16", "r17",
    "r18", "r19", "r20", "r21", "r22", "r23", "r24", "r25", "r26", "r27", "r28", "r29", "r30", "r31", "SREG", "SP", "PC",
];
