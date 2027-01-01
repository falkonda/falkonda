//! The program of a test frame, for a Raspberry Pi Pico. What it expects of a board stands in a table behind it in the
//! flash (`judge.rs`), which `ecad frame` writes for each board, so the program itself never changes.
//!
//! Build: `cargo build --release`, then `rust-objcopy -O binary` into `../data/tester.bin`.
#![no_std]
#![no_main]

use core::fmt::Write;
use embedded_hal::digital::{InputPin, OutputPin};
use hal::usb::UsbBus;
use hal::{gpio, pac, Adc, Sio, Timer, Watchdog};
use rp2040_hal as hal;
use usb_device::{class_prelude::*, prelude::*};
use usbd_serial::SerialPort;

#[path = "../../src/judge.rs"]
#[allow(dead_code)]
mod judge;
use judge::{median, microvolts, Table, BEFORE, FEED, GROUND, HEAD, JUDGED, MOST, PLACE, REFERENCE, ROW};

#[link_section = ".boot2"]
#[used]
static BOOT2: [u8; 256] = rp2040_boot2::BOOT_LOADER_W25Q080;

/// Pins: who wires a frame finds them in its list.
const ADDRESS: u32 = 2;
const ENABLE: u32 = 6;
const GREEN: u32 = 22;
const RED: u32 = 27;
const TRICKLE: u32 = 28;
const POWER: u32 = 0;
const BUTTON: u32 = 1;
const LAMP: u32 = 25;

const ROUNDS: usize = 31;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // Without power nothing can burn.
    unsafe { (*pac::SIO::ptr()).gpio_out_clr().write(|w| w.bits(1 << POWER | 1 << TRICKLE)) };
    loop {
        cortex_m::asm::nop();
    }
}

fn set(pin: u32, is_high: bool) {
    let sio = unsafe { &*pac::SIO::ptr() };
    if is_high {
        sio.gpio_out_set().write(|w| unsafe { w.bits(1 << pin) });
    } else {
        sio.gpio_out_clr().write(|w| unsafe { w.bits(1 << pin) });
    }
}

struct Port<'a> {
    device: UsbDevice<'a, UsbBus>,
    serial: SerialPort<'a, UsbBus>,
    timer: Timer,
}

impl Port<'_> {
    fn look(&mut self) {
        self.device.poll(&mut [&mut self.serial]);
    }

    fn wait(&mut self, millis: u32) {
        let end = self.timer.get_counter().ticks() + u64::from(millis) * 1000;
        while self.timer.get_counter().ticks() < end {
            self.look();
        }
    }

    /// Whether a computer asks for a test.
    fn asks(&mut self) -> bool {
        self.look();
        let mut bytes = [0; 16];
        self.serial.read(&mut bytes).is_ok_and(|n| n > 0)
    }
}

impl Write for Port<'_> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let mut rest = text.as_bytes();
        // Nobody may listen: then it goes on without.
        let end = self.timer.get_counter().ticks() + 20_000;
        while !rest.is_empty() && self.device.state() == UsbDeviceState::Configured && self.timer.get_counter().ticks() < end {
            if let Ok(n) = self.serial.write(rest) {
                rest = &rest[n..];
            }
            self.look();
        }
        Ok(())
    }
}

struct Frame {
    _adc: Adc,
    muxes: usize,
}

impl Frame {
    fn choose(&self, channel: u16) {
        for m in 0..self.muxes as u32 {
            // Low switches one on.
            set(ENABLE + m, true);
        }
        for bit in 0..4 {
            set(ADDRESS + bit, channel >> bit & 1 != 0);
        }
        set(ENABLE + u32::from(channel >> 4), false);
        // Through 100 kΩ the converter's pin needs a while.
        cortex_m::asm::delay(125 * 60);
    }

    fn once(&self) -> u16 {
        let adc = unsafe { &*pac::ADC::ptr() };
        adc.cs().modify(|_, w| unsafe { w.ainsel().bits(0).start_once().set_bit() });
        while adc.cs().read().ready().bit_is_clear() {}
        adc.result().read().result().bits()
    }

    /// Sixteen at once, as their sum, so in sixteenths of a step.
    fn raw(&self, channel: u16) -> u16 {
        self.choose(channel);
        (0..16).map(|_| self.once()).sum::<u16>()
    }
}

/// `-3.301`: volts from millivolts.
struct Volts(i32);

impl core::fmt::Display for Volts {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let a = self.0.unsigned_abs();
        write!(f, "{}{}.{:03}", if self.0 < 0 { "-" } else { "" }, a / 1000, a % 1000)
    }
}

static mut SEEN: [[u16; ROUNDS]; MOST] = [[0; ROUNDS]; MOST];

fn test(port: &mut Port, frame: &Frame, table: &Table) -> bool {
    let _ = write!(port, "\r\nTesting {}\r\n", table.name());
    let (ground, reference) = (i32::from(frame.raw(GROUND)), i32::from(frame.raw(REFERENCE)));
    if !judge::is_wired(ground, reference) {
        let _ = write!(port, "BAD FRAME: the reference of 2.5 V is not there, see the wiring list\r\n");
        return false;
    }
    let see = |channel: u16| microvolts(i32::from(frame.raw(channel)), ground, reference);
    let rows = || (0..table.rows).map(|i| table.row(i));
    let mut is_good = true;

    // A little current first: what is shorted stays at nothing.
    set(TRICKLE, true);
    port.wait(300);
    for row in rows().filter(|r| r.flags & BEFORE != 0) {
        if see(row.channel) < row.open {
            let _ = write!(port, "BAD {}: shorted to ground, so the board gets no power\r\n", row.title());
            is_good = false;
        }
    }
    set(TRICKLE, false);
    if !is_good {
        return false;
    }

    set(POWER, true);
    port.wait(60);
    for row in rows().filter(|r| r.flags & FEED != 0) {
        // Less than half of it: the supply is at its limit.
        if i64::from(row.millivolts(see(row.channel))).abs() * 2 < i64::from(row.millivolts(row.low)).abs() {
            set(POWER, false);
            let _ = write!(port, "BAD {}: falls to {} V under load, switched off at once\r\n", row.title(), Volts(row.millivolts(see(row.channel))));
            return false;
        }
    }
    port.wait(table.settles);
    let seen = unsafe { &mut *core::ptr::addr_of_mut!(SEEN) };
    for round in 0..ROUNDS {
        for (i, row) in rows().enumerate() {
            seen[i][round] = frame.raw(row.channel);
            port.look();
        }
    }
    set(POWER, false);
    for (i, row) in rows().enumerate() {
        let at = microvolts(i32::from(median(&mut seen[i])), ground, reference);
        let [is, low, high] = [at, row.low, row.high].map(|v| Volts(row.millivolts(v)));
        let is_right = row.is_right(at);
        let word = match (row.flags & JUDGED != 0, is_right) {
            (true, true) => "ok ",
            (true, false) => "BAD",
            (false, _) => "see",
        };
        is_good &= row.flags & JUDGED == 0 || is_right;
        let _ = write!(port, "{word} {}: {is} V, should be {low} to {high}\r\n", row.title());
    }
    is_good
}

#[hal::entry]
fn main() -> ! {
    let mut pac = pac::Peripherals::take().unwrap();
    let mut watchdog = Watchdog::new(pac.WATCHDOG);
    let clocks = hal::clocks::init_clocks_and_plls(
        12_000_000, pac.XOSC, pac.CLOCKS, pac.PLL_SYS, pac.PLL_USB, &mut pac.RESETS, &mut watchdog,
    )
    .ok()
    .unwrap();
    let sio = Sio::new(pac.SIO);
    let pins = gpio::Pins::new(pac.IO_BANK0, pac.PADS_BANK0, sio.gpio_bank0, &mut pac.RESETS);
    let timer = Timer::new(pac.TIMER, &mut pac.RESETS, &clocks);
    let bus = UsbBusAllocator::new(UsbBus::new(pac.USBCTRL_REGS, pac.USBCTRL_DPRAM, clocks.usb_clock, true, &mut pac.RESETS));
    let serial = SerialPort::new(&bus);
    let device = UsbDeviceBuilder::new(&bus, UsbVidPid(0x2E8A, 0x000A))
        .strings(&[StringDescriptors::default().manufacturer("Falkonda").product("Test frame")])
        .unwrap()
        .device_class(usbd_serial::USB_CLASS_CDC)
        .build();
    let mut port = Port { device, serial, timer };

    macro_rules! outputs { ($($pin:ident)*) => { $( let mut pin = pins.$pin.into_push_pull_output(); let _ = pin.set_low(); core::mem::forget(pin); )* } }
    outputs!(gpio0 gpio2 gpio3 gpio4 gpio5 gpio22 gpio25 gpio27 gpio28);
    // High switches a multiplexer off.
    macro_rules! enables { ($($pin:ident)*) => { $( let mut pin = pins.$pin.into_push_pull_output_in_state(gpio::PinState::High); let _ = pin.set_high(); core::mem::forget(pin); )* } }
    enables!(gpio6 gpio7 gpio8 gpio9 gpio10 gpio11 gpio12 gpio13 gpio14 gpio15 gpio16 gpio17 gpio18 gpio19 gpio20 gpio21);
    let mut button = pins.gpio1.into_pull_up_input();
    let adc = Adc::new(pac.ADC, &mut pac.RESETS);
    let _see = hal::adc::AdcPin::new(pins.gpio26.into_floating_input());

    let bytes = unsafe { core::slice::from_raw_parts((0x1000_0000 + PLACE) as *const u8, HEAD + MOST * ROW) };
    let Some(table) = Table::read(bytes) else {
        // The file was not written for a board.
        loop {
            set(RED, true);
            port.wait(100);
            set(RED, false);
            port.wait(100);
        }
    };
    let frame = Frame { _adc: adc, muxes: table.muxes };
    let _ = BUTTON;
    loop {
        set(LAMP, true);
        while !port.asks() && button.is_high().unwrap_or(true) {}
        set(LAMP, false);
        set(GREEN, false);
        set(RED, false);
        let is_good = test(&mut port, &frame, &table);
        set(POWER, false);
        set(TRICKLE, false);
        set(if is_good { GREEN } else { RED }, true);
        let _ = write!(port, "{}\r\n", if is_good { "GOOD" } else { "BAD" });
        while button.is_low().unwrap_or(false) {
            port.look();
        }
        port.wait(200);
    }
}
