//! Runs one instruction after the other with many states of all registers, and says what came of it. What to
//! run stands 0x1000 behind its begin, put there by the example `against_rv` of `ecad-mcu`. It asks for no
//! place of its own, so QEMU and we can run the same bytes wherever each of them has memory. (Linked to 0, the
//! linker would make fixed places out of what is counted from the program.)
//!
//! Build: `cargo build --release`, then `llvm-objcopy -O binary target/*/release/against ../../rv.bin`.

#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

unsafe extern "C" {
    fn run(state: *const u32, place: u32, out: *mut u32);
}

/// How it was entered, and what is said about each instruction.
#[repr(C)]
struct Plan {
    /// The serial port, and how full it is: a place of ESP32, or 0.
    port: u32,
    fill: u32,
    /// What ends the program, and with what. An ESP32 only waits.
    end: u32,
    with: u32,
    /// All registers after each run, and not only their sum.
    tells_all: u32,
    ops: u32,
    states: u32,
    /// Places and values that switch off what would begin it anew.
    first: [[u32; 2]; 4],
}

const STATE: usize = 32;
const ROOM: usize = 64;
/// Words of an instruction with its way back, and then whether it touches memory.
const OP: usize = 6;

global_asm!(
    ".section .first, \"ax\"",
    ".option norvc",
    ".global begin",
    "begin: j 2f",
    // The way back from an instruction, at a place that everybody knows.
    "csrrw x31, mscratch, x31",
    "sw x1, 4(x31)",
    "sw x2, 8(x31)",
    ".irp k, 3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30",
    "sw x\\k, (4 * \\k)(x31)",
    ".endr",
    "csrr x1, mscratch",
    "sw x1, 124(x31)",
    "sw x0, 0(x31)",
    "lw x1, 256(x31)",
    "lw x2, 260(x31)",
    "lw x3, 264(x31)",
    "lw x4, 268(x31)",
    "lw x8, 272(x31)",
    "lw x9, 276(x31)",
    ".irp k, 18,19,20,21,22,23,24,25,26,27",
    "lw x\\k, (4 * \\k + 208)(x31)",
    ".endr",
    "ret",
    ".global run",
    "run: csrw mscratch, a2",
    // Back to the same mode, each time anew.
    "lui a3, 2",
    "addi a3, a3, -0x800",
    "csrs mstatus, a3",
    "csrw mepc, a1",
    "sw x1, 256(a2)",
    "sw x2, 260(a2)",
    "sw x3, 264(a2)",
    "sw x4, 268(a2)",
    "sw x8, 272(a2)",
    "sw x9, 276(a2)",
    ".irp k, 18,19,20,21,22,23,24,25,26,27",
    "sw x\\k, (4 * \\k + 208)(a2)",
    ".endr",
    "mv x31, a0",
    ".irp k, 1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30",
    "lw x\\k, (4 * \\k)(x31)",
    ".endr",
    "lw x31, 124(x31)",
    "mret",
    "2: auipc s0, 0",
    "lui t0, 0x40",
    "add sp, s0, t0",
    "lla t0, 3f",
    "ori t0, t0, 1",
    "csrw mtvec, t0",
    "lla a0, begin",
    "call main",
    ".balign 256",
    "3: j 4f",
    "4: csrr a0, mepc",
    "lla sp, begin",
    "lui t0, 0x40",
    "add sp, sp, t0",
    "lla a1, begin",
    "sub a0, a0, a1",
    "csrr a2, mcause",
    "call wrong",
    ".text",
);

fn put(b: u8) {
    unsafe {
        let plan = &*plan();
        while plan.fill != 0 && read_volatile(plan.fill as *const u32) >> 16 & 0x3FF > 64 {
            core::hint::spin_loop();
        }
        if plan.fill == 0 {
            write_volatile(plan.port as *mut u8, b);
        } else {
            write_volatile(plan.port as *mut u32, b.into());
        }
    }
}

fn plan() -> *const Plan {
    let begin: *const u8;
    unsafe { asm!("lla {}, begin", out(reg) begin) };
    begin.wrapping_add(0x1000).cast()
}

fn number(value: u32, end: u8) {
    for k in 0..8 {
        let four = (value >> (28 - 4 * k) & 15) as u8;
        put(if four < 10 { b'0' + four } else { b'a' + four - 10 });
    }
    put(end);
}

#[unsafe(no_mangle)]
extern "C" fn wrong(at: u32, _: u32, why: u32) -> ! {
    number(why, b' ');
    number(at, b'!');
    end()
}

fn end() -> ! {
    number(0, b'.');
    unsafe {
        let plan = &*plan();
        if plan.end != 0 {
            write_volatile(plan.end as *mut u32, plan.with);
        }
    }
    loop {
        core::hint::spin_loop();
    }
}

/// What is called needs a place of 74 words for registers, and beside it is what instructions may touch.
#[unsafe(no_mangle)]
extern "C" fn main(begin: *mut u32) -> ! {
    unsafe {
        let plan = &*plan();
        for [at, value] in plan.first {
            if at != 0 {
                write_volatile(at as *mut u32, value);
            }
        }
        put(b'#');
        put(b'\n');
        let out = begin.byte_add(0x3_0000);
        let memory = begin.byte_add(0x3_0400);
        let ops = (&raw const *plan).add(1).cast::<u32>();
        let states = ops.add(plan.ops as usize * OP);
        for k in 0..plan.ops as usize {
            let op = ops.add(k * OP);
            let touches = *op.add(OP - 1) != 0;
            let mut sum = 0u32;
            for j in 0..plan.states as usize {
                let half = if touches { plan.states as usize } else { 0 };
                let state = states.add((j + half) * STATE);
                if touches {
                    // The two that say where it is stay out of it.
                    let own = |k: usize| if matches!(k % STATE, 2 | 10) { 0 } else { *state.add(k % STATE) };
                    (0..ROOM).for_each(|k| *memory.add(k) = own(k) ^ k as u32);
                }
                run(state, op as u32, out);
                // Where the memory is differs from one machine to the other.
                if touches {
                    *out.add(2) = (*out.add(2)).wrapping_sub(memory as u32);
                    *out.add(10) = (*out.add(10)).wrapping_sub(memory as u32);
                }
                let mut add = |from: *const u32, count: usize| {
                    for k in 0..count {
                        let value = read_volatile(from.add(k));
                        sum = (sum.rotate_left(5) ^ value).wrapping_mul(0x9E37_79B1);
                        if plan.tells_all != 0 {
                            number(value, b' ');
                        }
                    }
                };
                add(out, STATE);
                if touches {
                    add(memory, ROOM);
                }
            }
            number(sum, b'\n');
        }
    }
    end()
}
