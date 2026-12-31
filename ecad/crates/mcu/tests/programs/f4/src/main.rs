//! What `tests/stm32f4.rs` runs, built with `stm32f4xx-hal` 0.23 for `thumbv7em-none-eabihf`:
//! `--features pill` for the Black Pill with an STM32F411CE (a quartz of 25 MHz, lamp at PC13, serial port over USB) and
//! `--features nucleo` for the Nucleo with an STM32F446RE (8 MHz from outside, lamp at PA5, serial port at PA2 and PA3).
//! `rust-objcopy -O binary` makes `f4-pill.bin` and `f4-nucleo.bin` of them.
//!
//! The lamp changes each millisecond in an interrupt, PB6 is a quarter of each millisecond high. It answers letters.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use embedded_storage::nor_flash::NorFlash;
use hal::adc::config::{AdcConfig, Dma, SampleTime, Scan, Sequence};
use hal::adc::{Adc, Vref};
use hal::dma::{config::DmaConfig, StreamsTuple, Transfer};
use hal::flash::FlashExt;
use hal::pac::{self, interrupt};
use hal::prelude::*;
use hal::rcc::Config;
use hal::rtc::{Event, Rtc};
use hal::spi::{Mode, Phase, Polarity, Spi};
use hal::watchdog::IndependentWatchdog;
use hal::{gpio, i2c::I2c, timer};
use stm32f4xx_hal as hal;

static TICKS: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicU32 = AtomicU32::new(0);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        cortex_m::asm::bkpt();
    }
}

#[interrupt]
fn TIM3() {
    // What the lamp hangs on.
    #[cfg(feature = "pill")]
    let (port, bit) = (pac::GPIOC::ptr(), 13);
    #[cfg(feature = "nucleo")]
    let (port, bit) = (pac::GPIOA::ptr(), 5);
    unsafe {
        (*pac::TIM3::ptr()).sr().write(|w| w.bits(0));
        let is_on = (*port).odr().read().bits() >> bit & 1 != 0;
        (*port).bsrr().write(|w| w.bits(if is_on { 1 << (bit + 16) } else { 1 << bit }));
    }
    TICKS.store(TICKS.load(Relaxed) + 1, Relaxed);
}

/// The button.
fn pressed(line: u8) {
    unsafe { (*pac::EXTI::ptr()).pr().write(|w| w.bits(1 << line)) };
    PRESSED.store(PRESSED.load(Relaxed) + 1, Relaxed);
}

#[cfg(feature = "pill")]
#[interrupt]
fn EXTI0() {
    pressed(0);
}

#[cfg(feature = "nucleo")]
#[interrupt]
fn EXTI15_10() {
    pressed(13);
}

#[interrupt]
fn RTC_WKUP() {
    unsafe {
        (*pac::EXTI::ptr()).pr().write(|w| w.bits(1 << 22));
        (*pac::RTC::ptr()).isr().modify(|_, w| w.wutf().clear_bit());
    }
}

#[cfg(feature = "pill")]
mod port {
    use super::hal::otg_fs::{UsbBus, UsbBusType, USB};
    use usb_device::{bus::UsbBusAllocator, prelude::*};
    use usbd_serial::SerialPort;

    static mut MEMORY: [u32; 256] = [0; 256];
    static mut BUS: Option<UsbBusAllocator<UsbBusType>> = None;

    pub struct Port {
        device: UsbDevice<'static, UsbBusType>,
        serial: SerialPort<'static, UsbBusType>,
    }

    impl Port {
        pub fn new(usb: USB) -> Port {
            #[allow(static_mut_refs)]
            let bus = unsafe { BUS.insert(UsbBus::new(usb, &mut MEMORY)) };
            let serial = SerialPort::new(bus);
            let device = UsbDeviceBuilder::new(bus, UsbVidPid(0x16C0, 0x27DD))
                .device_class(usbd_serial::USB_CLASS_CDC)
                .build();
            Port { device, serial }
        }

        pub fn is_open(&mut self) -> bool {
            self.device.poll(&mut [&mut self.serial]);
            self.device.state() == UsbDeviceState::Configured && self.serial.dtr()
        }

        pub fn read(&mut self) -> Option<u8> {
            self.device.poll(&mut [&mut self.serial]);
            let mut one = [0];
            matches!(self.serial.read(&mut one), Ok(1)).then_some(one[0])
        }

        pub fn write(&mut self, mut bytes: &[u8]) {
            while !bytes.is_empty() {
                self.device.poll(&mut [&mut self.serial]);
                if let Ok(n) = self.serial.write(bytes) {
                    bytes = &bytes[n..];
                }
            }
            while self.serial.flush().is_err() {
                self.device.poll(&mut [&mut self.serial]);
            }
        }
    }
}

#[cfg(feature = "nucleo")]
mod port {
    use super::hal::{pac::USART2, prelude::*, serial::Serial};

    pub struct Port(pub Serial<USART2>);

    impl Port {
        pub fn is_open(&mut self) -> bool {
            true
        }

        pub fn read(&mut self) -> Option<u8> {
            self.0.read().ok()
        }

        pub fn write(&mut self, bytes: &[u8]) {
            for b in bytes {
                let _ = nb::block!(self.0.write(*b));
            }
            let _ = nb::block!(self.0.flush());
        }
    }
}

impl Write for port::Port {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.write(s.as_bytes());
        Ok(())
    }
}

fn clocks() -> Config {
    #[cfg(feature = "pill")]
    return Config::hse(25.MHz()).sysclk(96.MHz()).require_pll48clk();
    #[cfg(feature = "nucleo")]
    return Config::hse(8.MHz()).bypass_hse_oscillator().sysclk(180.MHz());
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut dp = pac::Peripherals::take().unwrap();
    let mut cp = cortex_m::Peripherals::take().unwrap();
    // Why it began, once for each start.
    let why = dp.RCC.csr().read().bits() >> 24;
    dp.RCC.csr().modify(|_, w| w.rmvf().set_bit());
    let mut rcc = dp.RCC.freeze(clocks());
    let mut wait = cp.SYST.delay(&rcc.clocks);
    let (a, b, c) = (dp.GPIOA.split(&mut rcc), dp.GPIOB.split(&mut rcc), dp.GPIOC.split(&mut rcc));

    #[cfg(feature = "pill")]
    let (mut port, mut button, _lamp) = {
        let usb = hal::otg_fs::USB::new(
            (dp.OTG_FS_GLOBAL, dp.OTG_FS_DEVICE, dp.OTG_FS_PWRCLK),
            (a.pa11, a.pa12),
            &rcc.clocks,
        );
        let button: gpio::ErasedPin<gpio::Input> = a.pa0.into_pull_up_input().erase();
        (port::Port::new(usb), button, c.pc13.into_push_pull_output())
    };
    #[cfg(feature = "nucleo")]
    let (mut port, mut button, _lamp) = {
        let serial = dp.USART2.serial((a.pa2, a.pa3), 115_200.bps(), &mut rcc).unwrap();
        let button: gpio::ErasedPin<gpio::Input> = c.pc13.into_input().erase();
        (port::Port(serial), button, a.pa5.into_push_pull_output())
    };

    let mut tick = dp.TIM3.counter_us(&mut rcc);
    tick.start(1.millis()).unwrap();
    tick.listen(timer::Event::Update);
    let mut wave = dp.TIM4.pwm_hz(1.kHz(), &mut rcc).1 .0.with(b.pb6);
    wave.set_duty(wave.get_max_duty() / 4);
    wave.enable();

    let mut choices = dp.SYSCFG.constrain(&mut rcc);
    button.make_interrupt_source(&mut choices);
    button.trigger_on_edge(&mut dp.EXTI, gpio::Edge::Falling);
    button.enable_interrupt(&mut dp.EXTI);

    let mut wires = I2c::new(dp.I2C1, (b.pb8, b.pb9), 400.kHz(), &mut rcc);
    let mode = Mode { polarity: Polarity::IdleLow, phase: Phase::CaptureOnFirstTransition };
    let mut bus = Spi::new(dp.SPI2, (Some(b.pb13), Some(b.pb14), Some(b.pb15)), mode, 4.MHz(), &mut rcc);
    let config = AdcConfig::default().scan(Scan::Enabled).dma(Dma::Continuous);
    let mut adc = Adc::new(dp.ADC1, true, config, &mut rcc);
    let knob = a.pa1.into_analog();
    adc.configure_channel(&knob, Sequence::One, SampleTime::Cycles_84);
    adc.configure_channel(&Vref, Sequence::Two, SampleTime::Cycles_480);
    #[cfg(feature = "nucleo")]
    adc.configure_channel(&hal::adc::Temperature, Sequence::Three, SampleTime::Cycles_480);
    // It is at 18 there, where the crate only knows the battery. It says 16, which is nothing.
    #[cfg(feature = "pill")]
    adc.configure_channel(&hal::adc::Vbat, Sequence::Three, SampleTime::Cycles_480);
    adc.enable_temperature_and_vref();
    let streams = StreamsTuple::new(dp.DMA2, &mut rcc);
    let room = cortex_m::singleton!(: [u16; 3] = [0; 3]).unwrap();
    let settings = DmaConfig::default().memory_increment(true).transfer_complete_interrupt(false);
    let mut measures = Transfer::init_peripheral_to_memory(streams.0, adc, room, None, settings);
    let mut spare = cortex_m::singleton!(: [u16; 3] = [0; 3]);
    let mut clock = Rtc::new_lsi(dp.RTC, &mut rcc, &mut dp.PWR);
    let (mut flash, mut exti) = (dp.FLASH, dp.EXTI);

    unsafe {
        pac::NVIC::unmask(interrupt::TIM3);
        #[cfg(feature = "pill")]
        pac::NVIC::unmask(interrupt::EXTI0);
        #[cfg(feature = "nucleo")]
        pac::NVIC::unmask(interrupt::EXTI15_10);
        pac::NVIC::unmask(interrupt::RTC_WKUP);
    }
    while !port.is_open() {}
    let _ = writeln!(port, "ready {:x} at {} MHz", why, rcc.clocks.sysclk().raw() / 1_000_000);

    loop {
        let Some(letter) = port.read() else { continue };
        let _ = match letter {
            // The voltage at PA1, the one that it makes, and its sensor for the temperature, without the processor.
            b'?' => {
                measures.start(|adc| adc.start_conversion());
                while !measures.is_transfer_complete() {}
                let (seen, _) = measures.next_transfer(spare.take().unwrap()).unwrap();
                let [volts, band, warmth] = *seen;
                spare = Some(seen);
                writeln!(port, "{volts} {band} {warmth}")
            }
            b'i' => {
                let mut one = [0];
                match wires.write_read(0x5Cu8, &[0x0F], &mut one) {
                    Ok(()) => writeln!(port, "{:x}", one[0]),
                    Err(e) => writeln!(port, "{e:?}"),
                }
            }
            b's' => {
                let mut word = [0xA5, 0x3C];
                let _ = bus.transfer_in_place(&mut word);
                writeln!(port, "{:x} {:x}", word[0], word[1])
            }
            b'n' => writeln!(port, "{}", TICKS.load(Relaxed)),
            b'b' => writeln!(port, "{}", PRESSED.load(Relaxed)),
            // The unit for numbers with a point, alone and in what is built on it.
            b'f' => {
                let x = TICKS.load(Relaxed) as f32 * 0.0 + 2.0;
                writeln!(port, "{} {} {:.6}", root(x), x * 0.1 + 1.0 / 3.0, libm::sin(f64::from(x)))
            }
            // Its own flash: sector 5 is 128 KB from 0x0802_0000 on.
            b'e' => {
                let mut open = flash.unlocked();
                let begun = TICKS.load(Relaxed);
                let erased = open.erase(5).is_ok();
                let took = TICKS.load(Relaxed) - begun;
                let _ = NorFlash::write(&mut open, 0x2_0000, b"kept, too");
                drop(open);
                let seen = unsafe { core::slice::from_raw_parts(0x0802_0000 as *const u8, 10) };
                writeln!(port, "{erased} {took} {} {:x}", core::str::from_utf8(&seen[..9]).unwrap_or("?"), seen[9])
            }
            // A calendar, across the end of a year.
            b'y' => {
                let _ = clock.set_datetime(&time::macros::datetime!(2026 - 12 - 31 23:59:59));
                wait.delay_ms(1100u32);
                writeln!(port, "{}", clock.get_datetime())
            }
            // Deeply asleep for a while, until its calendar wakes it. The clock of the processor stands still.
            b'z' => {
                clock.enable_wakeup(50.millis().into());
                clock.listen(&mut exti, Event::Wakeup);
                cp.SCB.set_sleepdeep();
                let begun = TICKS.load(Relaxed);
                cortex_m::asm::wfi();
                cp.SCB.clear_sleepdeep();
                // It runs from its own 16 MHz now.
                let source = unsafe { (*pac::RCC::ptr()).cfgr().read().bits() >> 2 & 3 };
                let took = TICKS.load(Relaxed) - begun;
                let hse = 1 << 16;
                unsafe {
                    let r = &*pac::RCC::ptr();
                    r.cr().modify(|r, w| w.bits(r.bits() | hse));
                    while r.cr().read().bits() >> 17 & 1 == 0 {}
                    r.cr().modify(|r, w| w.bits(r.bits() | 1 << 24));
                    while r.cr().read().bits() >> 25 & 1 == 0 {}
                    r.cfgr().modify(|r, w| w.bits(r.bits() & !3 | 2));
                    while r.cfgr().read().bits() >> 2 & 3 != 2 {}
                }
                writeln!(port, "woke {source} {took}")
            }
            b'w' => {
                let mut dog = IndependentWatchdog::new(unsafe { pac::Peripherals::steal() }.IWDG);
                dog.start(20.millis());
                write!(port, "")
            }
            b'x' => {
                unsafe { (0x6000_0000 as *mut u32).write_volatile(1) };
                Ok(())
            }
            other => writeln!(port, "{}", (other + 1) as char),
        };
    }
}

/// By the unit for numbers with a point.
fn root(mut x: f32) -> f32 {
    unsafe { core::arch::asm!("vsqrt.f32 {0}, {0}", inout(sreg) x) };
    x
}
