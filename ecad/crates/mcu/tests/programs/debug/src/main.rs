//! One pin loads a capacitor through a resistor, and another one looks at it. When it is seen high, the first pin
//! goes low, and the other way around. How many cycles each way took goes into `SUM`, so that it is another number if
//! only one of them took a cycle longer. A debugger that stops it must not change that.
//!
//! On an STM32F103 (PA1 drives, PA0 looks, the timer of the core counts milliseconds by an interrupt) and an ESP32-C3
//! (GPIO4 drives, GPIO5 looks). Build, both in this folder:
//! `cargo build --release --target thumbv7m-none-eabi`, then `cp target/*/release/swing ../../swing-arm.elf`,
//! `cargo build --release --target riscv32imc-unknown-none-elf`, then `cp target/*/release/swing ../../swing-risc.elf`.

#![no_std]
#![no_main]

#[cfg(target_arch = "riscv32")]
use core::arch::asm;
use core::arch::global_asm;
use core::ptr::{read_volatile, write_volatile};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

/// All that a test looks at.
#[repr(C)]
pub struct Seen {
    pub count: u32,
    pub sum: u32,
    pub last: [u32; 4],
    pub ticks: u32,
}

#[unsafe(no_mangle)]
pub static mut SEEN: Seen = Seen { count: 0, sum: 0, last: [0; 4], ticks: 0 };

fn put(at: u32, value: u32) {
    unsafe { write_volatile(at as *mut u32, value) }
}

fn get(at: u32) -> u32 {
    unsafe { read_volatile(at as *const u32) }
}

#[cfg(target_arch = "arm")]
mod chip {
    use super::*;

    global_asm!(
        ".section .vectors, \"a\"",
        ".word begin + 1",
        ".rept 13",
        ".word lost + 1",
        ".endr",
        ".word tick + 1",
        ".text",
        ".thumb_func",
        ".global lost",
        "lost: b lost",
    );

    const PORT: u32 = 0x4001_0800;

    pub fn set_up() {
        put(0x4002_1018, 1 << 2);
        // PA1 drives with up to 2 MHz, PA0 only looks.
        put(PORT, 0x4444_4424);
        // The counter of cycles, and an interrupt each millisecond at 8 MHz.
        put(0xE000_EDFC, 1 << 24);
        put(0xE000_1000, 1);
        put(0xE000_E014, 7_999);
        put(0xE000_E018, 0);
        put(0xE000_E010, 7);
    }

    #[unsafe(no_mangle)]
    extern "C" fn tick() {
        unsafe {
            let ticks = &raw mut SEEN.ticks;
            write_volatile(ticks, read_volatile(ticks) + 1)
        }
    }

    pub fn drive(is_high: bool) {
        put(PORT + 0x10, if is_high { 1 << 1 } else { 1 << 17 });
    }

    pub fn is_high() -> bool {
        get(PORT + 8) & 1 != 0
    }

    pub fn cycles() -> u32 {
        get(0xE000_1004)
    }
}

#[cfg(target_arch = "riscv32")]
mod chip {
    use super::*;

    global_asm!(
        ".section .first, \"ax\"",
        ".global begin",
        "begin:",
        "la sp, 0x3FCA0000",
        "j main",
    );

    const PORT: u32 = 0x6000_4000;
    const PADS: u32 = 0x6000_9004;

    pub fn set_up() {
        // The watchdogs that the bootloader leaves on.
        put(0x6000_80A8, 0x50D8_3AA1);
        put(0x6000_8090, 0);
        put(0x6000_80B0, 0x8F1D_312A);
        put(0x6000_80AC, 1 << 31);
        put(0x6001_F064, 0x50D8_3AA1);
        put(0x6001_F048, 0);
        // Their function is that of a plain pin, and GPIO5 listens.
        put(PADS + 4 * 4, 1 << 12 | 2 << 10);
        put(PADS + 4 * 5, 1 << 12 | 1 << 9);
        put(PORT + 0x554 + 4 * 4, 0x80);
        put(PORT + 0x24, 1 << 4);
        unsafe { asm!("csrw 0x7E0, {0}", "csrw 0x7E1, {0}", in(reg) 1) }
    }

    pub fn drive(is_high: bool) {
        put(PORT + if is_high { 8 } else { 12 }, 1 << 4);
    }

    pub fn is_high() -> bool {
        get(PORT + 0x3C) & 1 << 5 != 0
    }

    pub fn cycles() -> u32 {
        let now;
        unsafe { asm!("csrr {}, 0x7E2", out(reg) now) }
        now
    }
}

/// Puts one more time into the sum.
#[inline(never)]
#[unsafe(no_mangle)]
fn add(seen: &mut Seen, took: u32) -> u32 {
    let place = (seen.count & 3) as usize;
    seen.last[place] = took;
    seen.sum = seen.sum.wrapping_mul(31).wrapping_add(took);
    seen.count += 1;
    seen.count
}

#[cfg_attr(target_arch = "arm", unsafe(export_name = "begin"))]
#[cfg_attr(target_arch = "riscv32", unsafe(export_name = "main"))]
extern "C" fn main() -> ! {
    let seen = unsafe { &mut *&raw mut SEEN };
    #[cfg(target_arch = "riscv32")]
    unsafe {
        // Nobody else has put zeros there.
        write_volatile(seen, Seen { count: 0, sum: 0, last: [0; 4], ticks: 0 });
    }
    chip::set_up();
    let mut goes_up = true;
    let mut before = chip::cycles();
    loop {
        chip::drive(goes_up);
        while chip::is_high() != goes_up {}
        let now = chip::cycles();
        add(seen, now.wrapping_sub(before));
        before = now;
        goes_up = !goes_up;
    }
}
