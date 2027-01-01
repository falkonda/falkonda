//! Runs a program on an STM32 without a board, and shows what it says:
//! `arm program.elf [chip=STM32F411RE] [quartz=8] [seconds=1] [volts=0.25] [type=text] [after=0] [pause=0.3] [pins]`. With `pins` every change
//! of a pin is shown, `volts` is what the converter finds, as a part of the supply, and `type` goes to its serial port
//! `after` some seconds, with a `pause` after each line.

use ecad_mcu::{Arm, Pin, Source, Stm32, Stop, read};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().ok_or("Name a program.")?;
    let word = |name: &str| args.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('='));
    let number = |name: &str, usual: f64| word(name).map_or(Ok(usual), str::parse);
    let (seconds, part) = (number("seconds", 1.0)?, number("volts", 0.25)?);
    let shows = args.iter().any(|a| a == "pins");
    let chip = Stm32::of(word("chip").unwrap_or("STM32F103CBT6")).ok_or("There is no such processor.")?;
    let firmware = read(&std::fs::read(path)?)?;
    let flash = firmware.image(if firmware.is_plain { 0 } else { 0x0800_0000 }, chip.flash);
    let quartz = number("quartz", 8.0)? * 1e6;
    let mut arm = Arm::new(&flash, chip, (quartz > 0.0).then_some(quartz));
    arm.watch(!0 >> 16);
    // Weak resistors hold every line up, as buttons and I²C have them.
    (0..112).for_each(|k| arm.set_level(k, true));
    // A line at a time, or a busy program misses some.
    let text = word("type").unwrap_or("").replace("\\n", "\n");
    let mut lines = text.split_inclusive("\\r").map(|l| l.replace("\\r", "\r"));
    let (mut next, pause) = (number("after", 0.0)?, number("pause", 0.3)?);
    let mut line = lines.next();
    let mut pins = [Pin::Free; 112];
    let begun = std::time::Instant::now();
    loop {
        let stop = arm.run(if line.is_some() { next.min(seconds) } else { seconds });
        std::io::stdout().write_all(&arm.said())?;
        match stop {
            Stop::Time => match line.take() {
                Some(text) if next < seconds => {
                    arm.hear(text.as_bytes());
                    next += pause;
                    line = lines.next();
                }
                _ => break,
            },
            Stop::Sample(Source::Band, _) => arm.give(1.21 / 3.3),
            Stop::Sample(Source::Warmth, _) => arm.give(0.76 / 3.3),
            Stop::Sample(..) => arm.give(part),
            Stop::Bytes | Stop::Tones | Stop::Power => {}
            Stop::Pins => {
                for (k, old) in pins.iter_mut().enumerate() {
                    let new = arm.pin(k);
                    if new != *old {
                        if shows {
                            let port = (b'A' + k as u8 / 16) as char;
                            println!("{:.7} P{port}{} {new:?}", arm.changed(), k % 16);
                        }
                        arm.set_level(k, !matches!(new, Pin::Low | Pin::Down));
                        *old = new;
                    }
                }
            }
        }
    }
    let took = begun.elapsed().as_secs_f64();
    let speed = seconds / took;
    eprintln!("{seconds} s in {took:.3} s, {speed:.1} times as fast, at {} MHz", arm.hz() / 1e6);
    eprintln!("It is at {:#x} now, sleeping: {}.", arm.place(), arm.sleeps());
    for what in arm.misses() {
        eprintln!("Not simulated: {what}.");
    }
    if let Some((at, fault)) = arm.trouble {
        eprintln!("{} at {at:#x}.", fault.said().english());
    }
    Ok(())
}
