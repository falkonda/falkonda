//! What `tests/esp32.rs` runs, built with `esp-hal`. It answers letters at its first serial port.
#![no_std]
#![no_main]

use core::fmt::Write;
use esp_hal::aes::Aes;
use esp_hal::analog::adc::{Adc, AdcConfig, Attenuation};
#[cfg(not(any(feature = "first", feature = "s2")))]
use esp_hal::{analog::adc::AdcCalCurve, peripherals::ADC1};
use esp_hal::gpio::{DriveMode, Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as Wires, I2c};
use esp_hal::ledc::channel::{self, ChannelIFace};
use esp_hal::ledc::timer::{self, TimerIFace};
use esp_hal::ledc::{LSGlobalClkSource, Ledc, LowSpeed};
use esp_hal::rmt::{PulseCode, Rmt, RmtConfig, TxConfig};
use esp_hal::rng::Rng;
use esp_hal::rtc_cntl::sleep::{LowPower, RtcSleepConfig};
use esp_hal::rtc_cntl::reset_reason;
use esp_hal::sha::{Sha, Sha256};
use esp_hal::spi::master::{Config as Bus, Spi};
use esp_hal::system::Cpu;
use esp_hal::time::{Duration, Instant, Rate};
use esp_hal::uart::{Config, Uart};
use esp_hal::{Blocking, clock::CpuClock, main};

esp_bootloader_esp_idf::esp_app_desc!();

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[cfg(any(feature = "first", feature = "s3"))]
mod second {
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

    pub static COUNT: AtomicU32 = AtomicU32::new(0);
    pub static IS_DONE: AtomicBool = AtomicBool::new(false);
    pub static mut ITS_STACK: esp_hal::system::Stack<4096> = esp_hal::system::Stack::new();

    pub fn count() {
        for _ in 0..1000 {
            COUNT.fetch_add(1, SeqCst);
        }
    }
}
#[cfg(any(feature = "first", feature = "s3"))]
use {core::sync::atomic::Ordering::SeqCst, second::{COUNT, IS_DONE, ITS_STACK, count}};

/// Three bytes for a colour lamp, as pulses of 100 ns steps.
fn colour(green: u8, red: u8, blue: u8) -> [PulseCode; 25] {
    let bits = u32::from_be_bytes([green, red, blue, 0]);
    let mut out = [PulseCode::end_marker(); 25];
    for (k, code) in out.iter_mut().take(24).enumerate() {
        let (high, low) = if bits >> (31 - k) & 1 != 0 { (8, 4) } else { (4, 8) };
        *code = PulseCode::new(Level::High, high, Level::Low, low);
    }
    out
}

#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    #[cfg(feature = "c3")]
    let (tx, rx, wave, lamp, mark) = (p.GPIO21, p.GPIO20, p.GPIO8, p.GPIO10, p.GPIO5);
    #[cfg(feature = "c6")]
    let (tx, rx, wave, lamp, mark) = (p.GPIO16, p.GPIO17, p.GPIO15, p.GPIO8, p.GPIO5);
    #[cfg(feature = "h2")]
    let (tx, rx, wave, lamp, mark) = (p.GPIO24, p.GPIO23, p.GPIO13, p.GPIO8, p.GPIO5);
    #[cfg(feature = "s3")]
    let (tx, rx, wave, lamp, mark) = (p.GPIO43, p.GPIO44, p.GPIO15, p.GPIO48, p.GPIO5);
    #[cfg(feature = "s2")]
    let (tx, rx, wave, lamp, mark) = (p.GPIO43, p.GPIO44, p.GPIO15, p.GPIO21, p.GPIO5);
    // The first one has its flash and its serial port where the others have free pins, and hears voltages elsewhere.
    #[cfg(feature = "first")]
    let (tx, rx, wave, lamp, mark) = (p.GPIO1, p.GPIO3, p.GPIO15, p.GPIO27, p.GPIO5);
    #[cfg(feature = "first")]
    let (voltage, sda, scl, clock, data, button) = (p.GPIO34, p.GPIO21, p.GPIO22, p.GPIO18, p.GPIO23, p.GPIO13);
    #[cfg(feature = "h2")]
    let (voltage, sda, scl, clock, data, button) = (p.GPIO2, p.GPIO3, p.GPIO4, p.GPIO10, p.GPIO11, p.GPIO9);
    #[cfg(not(any(feature = "first", feature = "h2")))]
    let (voltage, sda, scl, clock, data, button) = (p.GPIO2, p.GPIO3, p.GPIO4, p.GPIO6, p.GPIO7, p.GPIO9);

    let mut uart = Uart::new(p.UART0, Config::default()).unwrap().with_tx(tx).with_rx(rx);
    let _ = write!(uart, "ready {:?}\r\n", reset_reason(Cpu::ProCpu).map(|r| r as u32));

    // A quarter of a millisecond high, every millisecond.
    let mut ledc = Ledc::new(p.LEDC);
    ledc.set_global_slow_clock(LSGlobalClkSource::APBClk);
    let mut beat = ledc.timer::<LowSpeed>(timer::Number::Timer0);
    beat.configure(timer::config::Config {
        duty: timer::config::Duty::Duty10Bit,
        clock_source: timer::LSClockSource::APBClk,
        frequency: Rate::from_khz(1),
    })
    .unwrap();
    let mut one = ledc.channel(channel::Number::Channel0, wave);
    one.configure(channel::config::Config { timer: &beat, duty_pct: 25, drive_mode: DriveMode::PushPull }).unwrap();

    let mut ends = AdcConfig::new();
    #[cfg(not(any(feature = "first", feature = "s2")))]
    let mut turn = ends.enable_pin_with_cal::<_, AdcCalCurve<ADC1>>(voltage, Attenuation::_11dB).unwrap();
    #[cfg(any(feature = "first", feature = "s2"))]
    let mut turn = ends.enable_pin(voltage, Attenuation::_11dB);
    let mut adc = Adc::new(p.ADC1, ends).unwrap();
    let mut i2c = I2c::new(p.I2C0, Wires::default().with_frequency(Rate::from_khz(400))).unwrap().with_sda(sda).with_scl(scl);
    #[cfg(feature = "h2")]
    let mut second = I2c::new(p.I2C1, Wires::default().with_frequency(Rate::from_khz(400))).unwrap().with_sda(p.GPIO12).with_scl(p.GPIO22);
    let speed = Rate::from_mhz(if cfg!(feature = "h2") { 8 } else { 10 });
    let mut spi = Spi::new(p.SPI2, Bus::default().with_frequency(speed)).unwrap().with_sck(clock).with_mosi(data);
    let mut mark = Output::new(mark, Level::Low, OutputConfig::default());
    let button = Input::new(button, InputConfig::default().with_pull(Pull::Up));
    let steps = TxConfig::default().with_tick_rate(Rate::from_mhz(10));
    let rmt = Rmt::new(p.RMT, RmtConfig::default()).unwrap();
    let mut pixel = rmt.tx_channel(p.RMT_CH0, steps).unwrap().with_pin(lamp);
    let (mut aes, mut sha, mut low) = (Aes::new(p.AES), Sha::new(p.SHA), LowPower::new(p.LPWR));

    #[cfg(feature = "first")]
    let mut giver = esp_hal::analog::dac::Dac::new(p.DAC1, p.GPIO25);
    #[cfg(feature = "s2")]
    let mut giver = esp_hal::analog::dac::Dac::new(p.DAC1, p.GPIO17);
    #[cfg(any(feature = "first", feature = "s3"))]
    let mut second = esp_hal::system::CpuControl::new(p.CPU_CTRL);

    loop {
        let mut byte = [0];
        if uart.read(&mut byte).is_err() {
            continue;
        }
        let _ = match byte[0] {
            b'a' => {
                let millivolts = loop {
                    if let Ok(v) = adc.read_oneshot(&mut turn) {
                        break v;
                    }
                };
                write!(uart, "{millivolts}\r\n")
            }
            b'i' => ask_sensor(&mut i2c, &mut uart),
            #[cfg(feature = "h2")]
            b'j' => ask_sensor(&mut second, &mut uart),
            b's' => {
                spi.write(&[0xA5, 0x3C, 0x01]).unwrap();
                write!(uart, "sent\r\n")
            }
            b'p' => {
                pixel.transmit(&colour(0, 255, 0)).unwrap();
                write!(uart, "red\r\n")
            }
            b'z' => {
                uart.flush().unwrap();
                mark.set_high();
                low.set_wakeup_deadline(Instant::now() + Duration::from_millis(10));
                low.sleep_light(RtcSleepConfig::default());
                mark.set_low();
                write!(uart, "slept\r\n")
            }
            b'd' => {
                uart.flush().unwrap();
                low.set_wakeup_deadline(Instant::now() + Duration::from_millis(50));
                low.sleep_deep(RtcSleepConfig::deep())
            }
            b'e' => {
                // The first example of FIPS 197.
                let key: [u8; 16] = core::array::from_fn(|k| k as u8);
                let mut block: [u8; 16] = core::array::from_fn(|k| 0x11 * k as u8);
                aes.encrypt(&mut block, key);
                write!(uart, "{:032x}\r\n", u128::from_be_bytes(block))
            }
            b'h' => {
                let mut out = [0; 32];
                let mut sum = sha.start::<Sha256>();
                let mut rest = &b"abc"[..];
                while !rest.is_empty() {
                    if let Ok(r) = sum.update(rest) {
                        rest = r;
                    }
                }
                while sum.finish(&mut out).is_err() {}
                write!(uart, "{:08x}\r\n", u32::from_be_bytes([out[0], out[1], out[2], out[3]]))
            }
            // A voltage of 100 parts of 255.
            #[cfg(any(feature = "first", feature = "s2"))]
            b'v' => {
                giver.write(100);
                write!(uart, "given\r\n")
            }
            #[cfg(any(feature = "first", feature = "s3"))]
            b'c' => {
                // Both processors count at the same number, a thousand times each.
                COUNT.store(0, SeqCst);
                let other = || {
                    count();
                    IS_DONE.store(true, SeqCst);
                    loop {}
                };
                let guard = second.start_app_core(unsafe { &mut *core::ptr::addr_of_mut!(ITS_STACK) }, other).unwrap();
                count();
                while !IS_DONE.load(SeqCst) {}
                drop(guard);
                write!(uart, "{}\r\n", COUNT.load(SeqCst))
            }
            b'r' => write!(uart, "{} {}\r\n", Rng::new().random(), Rng::new().random()),
            b'b' => {
                while button.is_high() {}
                write!(uart, "pressed\r\n")
            }
            b'x' => {
                let _ = write!(uart, "breaks\r\n");
                unsafe { (0x1000_0000 as *mut u32).write_volatile(1) };
                Ok(())
            }
            n => write!(uart, "{}\r\n", n + 1),
        };
        done(&mut uart);
    }
}

/// Asks a sensor who it is, and one that isn't there.
fn ask_sensor(i2c: &mut I2c<'_, Blocking>, uart: &mut Uart<'_, Blocking>) -> core::fmt::Result {
    let mut got = [0; 2];
    let good = i2c.write_read(0x5Cu8, &[0x0F], &mut got);
    let bad = i2c.read(0x33u8, &mut [0]);
    write!(uart, "{} {got:?} {}\r\n", good.is_ok(), bad.is_err())
}

fn done(uart: &mut Uart<'_, Blocking>) {
    let _ = uart.flush();
}
