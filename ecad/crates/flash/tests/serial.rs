//! Programs onto chips through a serial port that isn't there: see `stand`. What is written is then run.

use ecad_flash::stand::{Board, End, Faults, Shared, StandInPort, lock};
use ecad_flash::{Done, Link, Load, Stk, Stm, Step, Trouble};
use ecad_mcu::{Chip, Pin};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn chip(name: &str) -> Chip {
    Chip::of(name).unwrap()
}

fn program(name: &str) -> PathBuf {
    if name == "avr.hex" { Path::new("../bench/tests/data").join(name) } else { Path::new("../mcu/tests").join(name) }
}

fn quartz(chip: &Chip) -> Option<f64> {
    match chip {
        Chip::Avr(_) => Some(16e6),
        Chip::Stm32(c) if c.is_big() => Some(25e6),
        Chip::Stm32(_) => Some(8e6),
        _ => None,
    }
}

fn board(chip: &Chip, on_it: Option<&str>) -> Shared {
    let firmware = on_it.map(|n| ecad_mcu::open(&program(n)).unwrap());
    Arc::new(Mutex::new(Board::new(*chip, firmware.as_ref(), quartz(chip)).unwrap()))
}

fn silent() -> impl FnMut(Step, f32) -> bool {
    |_, _| true
}

fn open(shared: &Shared, chip: &Chip, end: End) -> Done<Box<dyn Link>> {
    let line = Box::new(StandInPort::new(shared.clone(), end));
    Ok(match (chip, end) {
        (Chip::Stm32(_), _) => Box::new(Stm::open(line, chip)?),
        (_, End::Loader) => Box::new(Stk::open(line, chip)?),
        _ => Box::new(Stk::open_isp(line, chip)?),
    })
}

/// What the program says within so many seconds, and what each pin is used for.
fn does(shared: &Shared, seconds: f64) -> (String, Vec<&'static str>) {
    let mut board = lock(shared);
    board.pass(seconds);
    let pins = (0..if matches!(board.chip, Chip::Avr(_)) { 20 } else { 32 }).map(|k| match board.core.pin(k) { Pin::Free => "free", Pin::High | Pin::Low => "out", _ => "other" }).collect();
    (String::from_utf8_lossy(&board.core.said()).into_owned(), pins)
}

/// Written, read back, run like on the simulated board.
fn through(link: &mut dyn Link, shared: &Shared, chip: &Chip, file: &str) {
    println!("{}: {:?}", chip.name(), link.found());
    let load = Load::open(&program(file), chip).unwrap();
    link.write(&load, &mut silent()).unwrap_or_else(|e| panic!("{}: {e}", chip.name()));
    let back = link.read(&mut silent()).unwrap();
    for (at, bytes) in &load.pieces {
        let there = back.iter().rfind(|p| p.0 <= *at).unwrap();
        let k = (at - there.0) as usize;
        let used = bytes.iter().rposition(|b| *b != 0xFF).unwrap() + 1;
        assert!(there.1[k..k + used] == bytes[..used]);
    }
    link.start().unwrap();
    let same = board(chip, Some(file));
    let (here, there) = (does(shared, 1.5), does(&same, 1.5));
    println!("{here:?}");
    assert_eq!(here, there);
    assert!(here.1.contains(&"out"));
}

#[test]
fn atmega_by_its_loader_and_by_a_programmer() {
    let uno = chip("ATMEGA328P-PU");
    for end in [End::Loader, End::Programmer] {
        let shared = board(&uno, None);
        through(&mut *open(&shared, &uno, end).unwrap(), &shared, &uno, "avr.hex");
    }
}

#[test]
fn stm32_by_its_loader() {
    for (name, file) in [("STM32F103C8T6", "stm32.hex"), ("STM32F411CEU6", "f4-pill.bin")] {
        let chip = chip(name);
        let shared = board(&chip, None);
        through(&mut *open(&shared, &chip, End::Loader).unwrap(), &shared, &chip, file);
    }
}

/// The sentence that comes out.
fn sentence<T>(done: Done<T>) -> String {
    let said = done.err().unwrap().to_string();
    println!("{said}");
    said
}

/// The cable comes off as soon as the first bytes were written.
fn in_the_middle(chip: &Chip, file: &str, open: impl Fn(&Shared) -> Done<Box<dyn Link>>) -> String {
    let shared = board(chip, None);
    let load = Load::open(&program(file), chip).unwrap();
    let mut link = open(&shared).unwrap();
    sentence(link.write(&load, &mut |step, _| {
        let mut board = lock(&shared);
        if step == Step::Write && board.faults.lost_after.is_none() {
            board.faults.lost_after = Some(board.count);
        }
        true
    }))
}

#[test]
fn each_fault_has_its_sentence() {
    for (name, file) in [("ATMEGA328P-PU", "avr.hex"), ("STM32F103C8T6", "stm32.hex")] {
        let chip = chip(name);
        let with = |faults: Faults| {
            let shared = board(&chip, None);
            lock(&shared).faults = faults;
            let load = Load::open(&program(file), &chip).unwrap();
            sentence(open(&shared, &chip, End::Loader).and_then(|mut l| l.write(&load, &mut silent())))
        };
        assert!(with(Faults { is_off: true, ..Faults::default() }).starts_with("No chip answers."));
        assert!(with(Faults { lost_after: Some(3), ..Faults::default() }).starts_with("The port of the stand-in is gone."));
        assert!(in_the_middle(&chip, file, |s| open(s, &chip, End::Loader)).contains("was lost while it was written"));
        assert!(with(Faults { worn: Some(0x12), ..Faults::default() }).starts_with("What was read back is wrong"));
    }
    let (uno, small) = (chip("ATMEGA328P-PU"), chip("ATMEGA168-PU"));
    assert!(sentence(open(&board(&small, None), &uno, End::Loader)).contains("and an ATmega168 answers"));
    let (pill, other) = (chip("STM32F103C8T6"), chip("STM32F411CEU6"));
    assert!(sentence(open(&board(&other, None), &pill, End::Loader)).contains("and an STM32F411 answers"));
    // The jumper isn't set.
    let mut line = StandInPort::new(board(&pill, None), End::Loader);
    line.is_boot = false;
    assert!(sentence(Stm::open(Box::new(line), &pill)).contains("BOOT0"));
}

#[test]
fn a_locked_stm32_opens() {
    let pill = chip("STM32F103C8T6");
    let shared = board(&pill, Some("stm32.hex"));
    lock(&shared).is_locked = true;
    let mut link = open(&shared, &pill, End::Loader).unwrap();
    assert!(matches!(link.read(&mut silent()), Err(Trouble::Locked { opens: true, .. })));
    link.unlock(&mut silent()).unwrap();
    assert!(link.read(&mut silent()).unwrap().is_empty());
    through(&mut *link, &shared, &pill, "stm32.hex");
}

#[cfg(unix)]
mod esp {
    use super::*;
    use ecad_flash::Esp;
    use ecad_flash::stand::StandInEsp;

    fn open(shared: &Shared, chip: &Chip) -> Done<(StandInEsp, Esp)> {
        let (stand, port, press) = StandInEsp::open(shared).unwrap();
        Ok((stand, Esp::with(port, "of the stand-in", None, chip, Some(press))?))
    }

    #[test]
    fn each_kind_by_its_loader() {
        let all = [
            ("ESP32-C6-WROOM-1", "c6.elf"),
            ("ESP32-C3-MINI-1", "c3.elf"),
            ("ESP32-H2-MINI-1", "h2.elf"),
            ("ESP32-S3-WROOM-1", "s3.elf"),
            ("ESP32-S2-MINI-1", "s2.elf"),
            ("ESP32-WROOM-32E", "esp32.elf"),
        ];
        std::thread::scope(|scope| {
            for (name, file) in all {
                scope.spawn(move || {
                    let chip = chip(name);
                    let shared = board(&chip, None);
                    let (_stand, mut link) = open(&shared, &chip).unwrap_or_else(|e| panic!("{name}: {e}"));
                    through(&mut link, &shared, &chip, file);
                });
            }
        });
    }

    #[test]
    fn faults() {
        let c6 = chip("ESP32-C6-WROOM-1");
        let said = in_the_middle(&c6, "c6.elf", |s| open(s, &c6).map(|(stand, l)| { std::mem::forget(stand); Box::new(l) as Box<dyn Link> }));
        assert!(said.contains("was lost while it was written"));
        let c3 = board(&chip("ESP32-C3-MINI-1"), None);
        assert!(sentence(open(&c3, &c6)).contains("and an ESP32-C3 answers"));
        let closed = board(&c6, None);
        lock(&closed).is_locked = true;
        assert!(sentence(open(&closed, &c6)).contains("is locked for good"));
    }
}
