//! The program of the barrier, for an STM32F103 with nothing but its registers.
//!
//! A press of the button opens the barrier. It stays open for a second and closes again. The arm itself presses a
//! switch at each end, and there the motor stops. If the arm does not get there in time, the motor is switched off and
//! the lamp blinks.
#![no_std]
#![no_main]

use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

const RCC: u32 = 0x4002_1000;
const GPIOA: u32 = 0x4001_0800;
const GPIOB: u32 = 0x4001_0C00;
const TIM3: u32 = 0x4000_0400;
const USART1: u32 = 0x4001_3800;
const SYSTICK: u32 = 0xE000_E010;

/// Milliseconds that the arm may take for its way.
const PATIENCE: u32 = 4000;
/// How hard the motor pushes, in thousandths.
const FULL: u32 = 1000;
const SOFT: u32 = 600;

fn read(at: u32) -> u32 { unsafe { read_volatile(at as *const u32) } }
fn write(at: u32, value: u32) { unsafe { write_volatile(at as *mut u32, value) } }

/// Waits a millisecond by the clock of the processor, 8 MHz.
fn tick() { while read(SYSTICK) & 0x1_0000 == 0 {} }
fn wait(ms: u32) { for _ in 0..ms { tick(); } }

/// The switches pull their pins to ground when they are pressed.
fn button() -> bool { read(GPIOA + 8) & 1 == 0 }
fn is_down() -> bool { read(GPIOB + 8) & 1 == 0 }
fn is_up() -> bool { read(GPIOB + 8) & 2 == 0 }

/// PA6 and PA7 lead to the two inputs of the bridge.
fn motor(up: u32, down: u32) { write(TIM3 + 0x34, up); write(TIM3 + 0x38, down); }
fn lamp(on: bool) { write(GPIOA + 0x10, if on { 1 << 5 } else { 1 << 21 }); }

fn say(text: &str) {
    for b in text.bytes() { while read(USART1) & 0x80 == 0 {} write(USART1 + 4, u32::from(b)); }
}

/// Runs the motor until the arm is there. The last thousandths of a second it may roll on by itself.
fn go(up: bool, there: fn() -> bool) -> bool {
    motor(if up { FULL } else { 0 }, if up { 0 } else { SOFT });
    for _ in 0..PATIENCE {
        tick();
        if there() { motor(1000, 1000); wait(100); return true; }
    }
    motor(0, 0);
    false
}

fn setup() {
    // clocks for ports A and B, the serial port and the timer
    write(RCC + 0x18, 1 << 2 | 1 << 3 | 1 << 14);
    write(RCC + 0x1C, 1 << 1);
    // PA0 with its pull-up, PA5 out, PA6 and PA7 from the timer; PA9 from the serial port
    write(GPIOA, 0xBB24_4448);
    write(GPIOA + 4, 0x4444_44B4);
    write(GPIOA + 0x10, 1);
    // PB0 and PB1 with pull-ups
    write(GPIOB, 0x4444_4488);
    write(GPIOB + 0x10, 3);
    // 8 kHz on both
    write(TIM3 + 0x2C, 999);
    write(TIM3 + 0x18, 0x6868);
    write(TIM3 + 0x20, 0x11);
    write(TIM3, 0x81);
    // 115200 baud
    write(USART1 + 8, 69);
    write(USART1 + 0xC, 1 << 13 | 1 << 3);
    write(SYSTICK + 4, 7999);
    write(SYSTICK + 8, 0);
    write(SYSTICK, 5);
}

fn trouble() -> ! {
    say("the arm is stuck\n");
    loop { lamp(true); wait(100); lamp(false); wait(100); }
}

fn run() -> ! {
    setup();
    say("barrier ready\n");
    if !is_down() && !go(false, is_down) { trouble(); }
    loop {
        while !button() { tick(); }
        lamp(true);
        say("opening\n");
        if !go(true, is_up) { trouble(); }
        say("open\n");
        wait(1000);
        // nobody gets the arm on the head who still presses
        while button() { tick(); }
        say("closing\n");
        if !go(false, is_down) { trouble(); }
        say("closed\n");
        lamp(false);
    }
}

#[unsafe(no_mangle)]
extern "C" fn start() -> ! { run() }

/// Whatever goes wrong inside of the processor stops the motor.
extern "C" fn halt() -> ! { motor(0, 0); loop { unsafe { asm!("bkpt") } } }

#[unsafe(link_section = ".vectors")]
#[used]
static VECTORS: [extern "C" fn() -> !; 15] = [start, halt, halt, halt, halt, halt, halt, halt, halt, halt, halt, halt, halt, halt, halt];

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { halt() }
