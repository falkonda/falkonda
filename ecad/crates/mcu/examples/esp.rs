//! Runs a program on an ESP32 without a board, and shows what it says:
//! `esp flash.bin [seconds] [pins] [say TEXT]`. With `pins` every change of a pin is shown. The text is typed
//! after half a second, with `\n` for the key Enter.

use ecad_mcu::{Esp, EspKind, EspModel, Stop};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().ok_or("Name a program.")?;
    let seconds: f64 = args.get(1).map_or(Ok(1.0), |s| s.parse())?;
    let shows = args.iter().any(|a| a == "pins");
    let file = std::fs::read(path)?;
    // Which chip it is for stands in the head of the program.
    let first = file.first() != Some(&0xE9);
    let model = match file.get(12) {
        _ if first => EspModel::First,
        Some(0) => EspModel::First,
        Some(2) => EspModel::S2,
        Some(5) => EspModel::C3,
        Some(9) => EspModel::S3,
        Some(16) => EspModel::H2,
        _ => EspModel::C6,
    };
    let size = file.len().next_power_of_two().max(4 << 20);
    let mut esp = match args.iter().find(|a| a.starts_with("ESP32")) {
        // By the name of a module, with all that is in it.
        Some(name) => {
            let kind = EspKind::of(name).ok_or("This is no such module.")?;
            Esp::start(&ecad_mcu::read(&file)?, kind, kind.model.quartz())?
        }
        None => Esp::new(model, &file, size, model.quartz()),
    };
    if shows {
        // Nobody holds up the pin that asks for a program at the start.
        esp.watch(if model == EspModel::First { !1 } else { u128::MAX });
    }
    let mut typed = args.iter().position(|a| a == "say").and_then(|k| args.get(k + 1));
    let mut pins = [ecad_mcu::Pin::Free; 49];
    let begun = std::time::Instant::now();
    let mut until = 0.0;
    let phones = args.iter().any(|a| a == "phone");
    if phones { esp.ask_near(ecad_mcu::Ask::Look(true)); }
    while until < seconds {
        for told in esp.take_near() {
            println!("{until:.2} {told:02x?}");
            match told {
                ecad_mcu::Told::Shows(s) => { esp.ask_near(ecad_mcu::Ask::Look(false)); esp.ask_near(ecad_mcu::Ask::Join(s.who)); }
                ecad_mcu::Told::Joined(_) => esp.ask_near(ecad_mcu::Ask::Say(vec![3, 0, 4, 0, 2, 0, 1])),
                _ => {}
            }
        }
        until += 0.01;
        if until > 0.5
            && let Some(text) = typed.take()
        {
            esp.hear(text.replace("\\n", "\r").as_bytes());
        }
        loop {
            let stop = esp.run(until);
            std::io::stdout().write_all(&esp.said())?;
            match stop {
                // Nobody is on the wires, so it makes the edges.
                Stop::Bytes | Stop::Tones | Stop::Power | Stop::Halt => {}
                Stop::Time => break,
                Stop::Sample(source, _) => {
                    // Half a volt at the first pin, and a tenth more at each further one.
                    let volts = match source {
                        ecad_mcu::Source::Pin(k) => 0.5 + 0.1 * f64::from(k),
                        _ => 0.0,
                    };
                    esp.give(volts / 1.1);
                }
                Stop::Pins => {
                    for (k, old) in pins.iter_mut().enumerate().filter(|_| shows) {
                        let new = esp.pin(k);
                        if new != *old {
                            println!("{:.7} GPIO{k} {new:?}", esp.changed());
                            *old = new;
                        }
                    }
                }
            }
        }
        if begun.elapsed().as_secs() > 20 {
            break;
        }
    }
    let took = begun.elapsed().as_secs_f64();
    eprintln!(
        "{until:.2} s in {took:.3} s, {:.1} times as fast, at {} MHz",
        until / took,
        esp.hz() / 1e6
    );
    let missing = esp.misses();
    if !missing.is_empty() {
        eprintln!("not simulated: {}", missing.join(", "));
    }
    eprintln!("{}", esp.state());
    Ok(())
}
