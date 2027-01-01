//! Keeps variables of many kinds at places of their own, for the test of `variables`.
#![no_std]
#![no_main]
use core::sync::atomic::{AtomicU32, Ordering};

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Mode {
    Off = 0,
    Slow = 1,
    Fast = 7,
}

pub struct Point {
    pub x: i16,
    pub y: u8,
    pub z: f32,
}

static TICKS: AtomicU32 = AtomicU32::new(5);
static mut COLD: i8 = -3;
static mut MODE: Mode = Mode::Fast;
static mut POINTS: [Point; 2] = [Point { x: -1, y: 2, z: 1.5 }, Point { x: 3, y: 4, z: 2.5 }];
static mut GRID: [[u16; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
static mut IS_ON: bool = true;

mod motor {
    pub static mut SPEED: f32 = 12.5;
}

#[unsafe(no_mangle)]
pub extern "C" fn start() -> ! {
    loop {
        TICKS.fetch_add(1, Ordering::Relaxed);
        unsafe {
            (&raw mut COLD).write_volatile((&raw const COLD).read_volatile() - 1);
            (&raw mut MODE).write_volatile((&raw const MODE).read_volatile());
            (&raw mut POINTS).read_volatile();
            (&raw mut GRID).read_volatile();
            (&raw mut IS_ON).write_volatile(!(&raw const IS_ON).read_volatile());
            (&raw mut motor::SPEED).write_volatile(0.5);
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
