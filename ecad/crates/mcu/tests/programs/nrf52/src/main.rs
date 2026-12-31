//! What `tests/nrf52.rs` runs, built with `embassy-nrf` 0.11 for `thumbv7em-none-eabihf`. It answers letters at its
//! serial port at P0.06 and P0.08.
#![no_std]
#![no_main]

use core::fmt::Write;
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_futures::select::select;
use embassy_nrf::config::{Config, HfclkSource, LfclkSource};
use embassy_nrf::gpio::{Input, Level, Output, OutputDrive, Pull};
use embassy_nrf::gpiote::{OutputChannel, OutputChannelPolarity};
use embassy_nrf::ppi::Ppi;
use embassy_nrf::saadc::{CallbackResult, ChannelConfig, Saadc, VddInput};
use embassy_nrf::usb::vbus_detect::HardwareVbusDetect;
use embassy_nrf::{bind_interrupts, nvmc, pac, peripherals, pwm, rng, saadc, spim, temp, timer, twim, uarte, usb, wdt};
use embassy_time::{Instant, Ticker, Timer};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};

bind_interrupts!(struct Irqs {
    UARTE0 => uarte::InterruptHandler<peripherals::UARTE0>;
    TWISPI0 => twim::InterruptHandler<peripherals::TWISPI0>;
    TWISPI1 => spim::InterruptHandler<peripherals::TWISPI1>;
    SPIM3 => spim::InterruptHandler<peripherals::SPI3>;
    SAADC => saadc::InterruptHandler;
    TEMP => temp::InterruptHandler;
    RNG => rng::InterruptHandler<peripherals::RNG>;
    USBD => usb::InterruptHandler<peripherals::USBD>;
    CLOCK_POWER => usb::vbus_detect::InterruptHandler;
});

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        cortex_m::asm::bkpt();
    }
}

/// Words that lie in memory, as the parts can't read the flash.
struct Text {
    bytes: [u8; 96],
    long: usize,
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes().take(96 - self.long) {
            self.bytes[self.long] = b;
            self.long += 1;
        }
        Ok(())
    }
}

/// P0.14 changes each millisecond.
#[embassy_executor::task]
async fn beat(mut pin: Output<'static>) {
    let mut ticker = Ticker::every(embassy_time::Duration::from_ticks(33));
    loop {
        ticker.next().await;
        pin.toggle();
    }
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let why = pac::POWER.resetreas().read().0;
    pac::POWER.resetreas().write(|w| w.0 = !0);
    let mut config = Config::default();
    config.hfclk_source = HfclkSource::ExternalXtal;
    config.lfclk_source = LfclkSource::InternalRC;
    let mut p = embassy_nrf::init(config);

    let mut set = uarte::Config::default();
    set.baudrate = uarte::Baudrate::Baud115200;
    let mut uart = uarte::Uarte::new(p.UARTE0, p.P0_08, p.P0_06, Irqs, set);

    // P0.13 is a quarter of a millisecond high, every millisecond.
    let mut wave = pwm::SimplePwm::new_1ch(p.PWM0, p.P0_13, &pwm::SimpleConfig::default());
    wave.set_prescaler(pwm::Prescaler::Div1);
    wave.set_max_duty(16_000);
    wave.set_duty(0, pwm::DutyCycle::inverted(4_000));
    spawner.spawn(beat(Output::new(p.P0_14, Level::Low, OutputDrive::Standard)).unwrap());

    let mut room = [0; 8];
    let mut wires = twim::Config::default();
    wires.frequency = twim::Frequency::K400;
    (wires.sda_pullup, wires.scl_pullup) = (true, true);
    let mut i2c = twim::Twim::new(p.TWISPI0, Irqs, p.P0_26, p.P0_27, wires, &mut room);
    let mut set = spim::Config::default();
    set.frequency = spim::Frequency::M4;
    let mut spi = spim::Spim::new(p.TWISPI1, Irqs, p.P0_19, p.P0_21, p.P0_20, set);
    let mut set = spim::Config::default();
    set.frequency = spim::Frequency::M32;
    let mut quick = spim::Spim::new_txonly(p.SPI3, Irqs, p.P0_22, p.P0_23, set);
    let mut warm = temp::Temp::new(p.TEMP, Irqs);
    let mut dice = rng::Rng::new(p.RNG, Irqs);
    let mut flash = nvmc::Nvmc::new(p.NVMC);
    let mut button = Input::new(p.P0_11, Pull::Up);
    let mut mark = Output::new(p.P0_15, Level::Low, OutputDrive::HighDrive);
    let mut steps = pwm::SequencePwm::new_1ch(p.PWM1, p.P0_17, {
        let mut c = pwm::Config::default();
        c.prescaler = pwm::Prescaler::Div1;
        c.max_duty = 20;
        c.sequence_load = pwm::SequenceLoad::Common;
        c
    })
    .unwrap();
    let mut wdt = Some(p.WDT);
    let mut usb = Some((p.USBD, p.TIMER4, p.PPI_CH5, p.GPIOTE_CH3, p.P0_16));

    let mut text = Text { bytes: [0; 96], long: 0 };
    let _ = write!(text, "ready {why:x}\r\n");
    loop {
        let _ = uart.write(&text.bytes[..text.long]).await;
        let mut byte = [0];
        if uart.read(&mut byte).await.is_err() {
            continue;
        }
        text.long = 0;
        let _ = match byte[0] {
            b'a' => {
                let ends = [
                    ChannelConfig::single_ended(p.P0_02.reborrow()),
                    ChannelConfig::single_ended(VddInput),
                    ChannelConfig::differential(p.P0_04.reborrow(), p.P0_05.reborrow()),
                ];
                let mut adc = Saadc::new(p.SAADC.reborrow(), Irqs, saadc::Config::default(), ends);
                let mut got = [0; 3];
                adc.sample(&mut got).await;
                write!(text, "{} {} {}\r\n", got[0], got[1], got[2])
            }
            b'A' => {
                // A thousand times a second, without the processor.
                let ends = [ChannelConfig::single_ended(p.P0_02.reborrow())];
                let mut adc = Saadc::new(p.SAADC.reborrow(), Irqs, saadc::Config::default(), ends);
                let mut bufs = [[[0; 1]; 4]; 2];
                let (mut all, mut count) = ([0; 12], 0);
                adc.run_task_sampler(
                    p.TIMER1.reborrow(), p.PPI_CH0.reborrow(), p.PPI_CH1.reborrow(), timer::Frequency::F1MHz, 1000,
                    &mut bufs,
                    |some| {
                        for one in some.iter().take(12 - count) {
                            all[count] = one[0];
                            count += 1;
                        }
                        if count == 12 { CallbackResult::Stop } else { CallbackResult::Continue }
                    },
                )
                .await;
                write!(text, "{all:?}\r\n")
            }
            b'i' => {
                let mut got = [0; 2];
                let good = i2c.write_read(0x5C, &[0x0F], &mut got).await;
                let bad = i2c.read(0x33, &mut [0]).await;
                write!(text, "{} {got:?} {}\r\n", good.is_ok(), bad.is_err())
            }
            b's' => {
                let mut words = [0xA5, 0x3C, 0x01];
                spi.transfer_in_place(&mut words).await.unwrap();
                write!(text, "{words:?}\r\n")
            }
            b'S' => {
                quick.write(&[0xC3; 64]).await.unwrap();
                write!(text, "sent\r\n")
            }
            b't' => {
                let t: i32 = (warm.read().await * 4).to_num();
                write!(text, "{t}\r\n")
            }
            b'r' => {
                let mut got = [0; 4];
                dice.fill_bytes(&mut got).await;
                write!(text, "{got:?}\r\n")
            }
            b'e' => {
                // The first example of FIPS 197.
                let mut data = [0u8; 48];
                for k in 0..16 {
                    (data[k], data[16 + k]) = (k as u8, 0x11 * k as u8);
                }
                let e = pac::ECB;
                e.ecbdataptr().write_value(data.as_mut_ptr() as u32);
                e.tasks_startecb().write_value(1);
                while e.events_endecb().read() == 0 {}
                e.events_endecb().write_value(0);
                let out = unsafe { core::ptr::read_volatile(data.as_ptr().add(32) as *const [u8; 16]) };
                write!(text, "{:032x}\r\n", u128::from_be_bytes(out))
            }
            b'z' => {
                mark.set_high();
                let from = Instant::now();
                Timer::after_millis(10).await;
                mark.set_low();
                write!(text, "{}\r\n", (Instant::now() - from).as_ticks())
            }
            b'q' => {
                let words = [0x8000 | 5, 0x8000 | 15, 0x8000 | 10, 0x8000 | 0];
                let one = pwm::SingleSequencer::new(&mut steps, &words, pwm::SequenceConfig::default());
                one.start(pwm::SingleSequenceMode::Times(2)).unwrap();
                Timer::after_millis(1).await;
                write!(text, "steps\r\n")
            }
            b'b' => {
                mark.set_high();
                button.wait_for_low().await;
                mark.set_low();
                write!(text, "pressed\r\n")
            }
            b'F' => {
                const AT: u32 = 0xF_F000;
                let (mut before, mut empty, mut after) = ([0; 4], [0; 4], [0; 4]);
                flash.read(AT, &mut before).unwrap();
                flash.erase(AT, AT + 4096).unwrap();
                flash.read(AT, &mut empty).unwrap();
                flash.write(AT, &[1, 2, 3, 4]).unwrap();
                flash.read(AT, &mut after).unwrap();
                write!(text, "{before:?} {empty:?} {after:?}\r\n")
            }
            b'w' => {
                let mut c = wdt::Config::default();
                c.timeout_ticks = 655;
                if let Some(w) = wdt.take() {
                    let _ = wdt::Watchdog::try_new::<_, 1>(w, c);
                }
                write!(text, "waits\r\n")
            }
            b'o' => {
                pac::P0.pin_cnf(11).modify(|w| w.set_sense(pac::gpio::vals::Sense::Low));
                let _ = uart.write(b"off\r\n").await;
                embassy_nrf::power::set_system_off();
                continue;
            }
            b'u' => {
                if let Some((usbd, count, join, edge, pin)) = usb.take() {
                    let _ = uart.write(b"usb\r\n").await;
                    // A timer changes P0.16 each 50 µs, and no program is needed for that.
                    let count = timer::Timer::new(count);
                    count.set_frequency(timer::Frequency::F1MHz);
                    count.cc(0).write(50);
                    count.cc(0).short_compare_clear();
                    let out = OutputChannel::new(edge, pin, Level::Low, OutputDrive::Standard, OutputChannelPolarity::Toggle);
                    let mut join = Ppi::new_one_to_one(join, count.cc(0).event_compare(), out.task_out());
                    join.enable();
                    count.start();
                    talk(usbd).await;
                }
                write!(text, "over\r\n")
            }
            b'x' => {
                let _ = uart.write(b"breaks\r\n").await;
                unsafe { (0x6000_0000 as *mut u32).write_volatile(1) };
                Ok(())
            }
            n => write!(text, "{}\r\n", n + 1),
        };
    }
}

/// A serial port at USB gives back what it gets in capitals, until that is a full stop.
async fn talk(usbd: embassy_nrf::Peri<'static, peripherals::USBD>) {
    let driver = usb::Driver::new(usbd, Irqs, HardwareVbusDetect::new(Irqs));
    let mut config = embassy_usb::Config::new(0xC0DE, 0xCAFE);
    config.product = Some("test");
    let (mut a, mut b, mut c, mut d) = ([0; 256], [0; 64], [0; 64], [0; 64]);
    let mut state = State::new();
    let mut builder = embassy_usb::Builder::new(driver, config, &mut a, &mut b, &mut c, &mut d);
    let mut port = CdcAcmClass::new(&mut builder, &mut state, 64);
    let mut device = builder.build();
    let talks = async {
        port.wait_connection().await;
        while !port.dtr() {
            Timer::after_millis(1).await;
        }
        let _ = port.write_packet(b"hello\r\n").await;
        let mut some = [0; 64];
        while let Ok(n) = port.read_packet(&mut some).await {
            some[..n].make_ascii_uppercase();
            let _ = port.write_packet(&some[..n]).await;
            if some[..n].contains(&b'.') {
                break;
            }
        }
        Timer::after_millis(1).await;
    };
    select(join(device.run(), core::future::pending::<()>()), talks).await;
}
