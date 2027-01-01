//! Programs onto chips through a probe that isn't there: see `stand`. What is written is then run.

use ecad_flash::stand::{Board, Faults, Shared, StandInProbe, lock};
use ecad_flash::{Arm, Done, Link, Load, Step, Trouble};
use ecad_mcu::{Chip, Firmware, Pin};
use probe_rs::probe::{Probe, WireProtocol};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const SWD: WireProtocol = WireProtocol::Swd;

fn chip(name: &str) -> Chip {
    Chip::of(name).unwrap()
}

fn program(name: &str) -> PathBuf {
    Path::new("../mcu/tests").join(name)
}

fn board(chip: &Chip, on_it: Option<&str>) -> Shared {
    let quartz = match chip.name() { n if n.starts_with("nRF") => 32e6, "STM32F411" => 25e6, n if n.starts_with("STM") => 8e6, _ => 12e6 };
    let firmware: Option<Firmware> = on_it.map(|n| ecad_mcu::open(&program(n)).unwrap());
    Arc::new(Mutex::new(Board::new(*chip, firmware.as_ref(), Some(quartz)).unwrap()))
}

fn open(shared: &Shared, chip: &Chip, protocol: WireProtocol) -> Done<Arm> {
    Arm::open(Probe::new(StandInProbe::new(shared.clone())), chip, protocol)
}

fn silent() -> impl FnMut(Step, f32) -> bool {
    |_, _| true
}

/// What the program says at its serial port within so many seconds.
fn says(shared: &Shared, seconds: f64) -> String {
    let mut board = lock(shared);
    board.pass(seconds);
    String::from_utf8_lossy(&board.core.said()).into_owned()
}

/// Empty, written, run, read.
fn through(name: &str, file: &str, protocol: WireProtocol) {
    let chip = chip(name);
    let shared = board(&chip, None);
    let load = Load::open(&program(file), &chip).unwrap();
    let mut link = open(&shared, &chip, protocol).unwrap_or_else(|e| panic!("{name}: {e}"));
    println!("{name}: {:?}", link.found());
    let before = std::time::Instant::now();
    link.write(&load, &mut silent()).unwrap_or_else(|e| panic!("{name}: {e}"));
    let (count, now) = { let b = lock(&shared); (b.count, b.core.now()) };
    println!("{} bytes, {:?}, {count} accesses, {now:.2} s there", load.len(), before.elapsed());
    link.start().unwrap();
    // It does what the same program does on the simulated board.
    let same = board(&chip, Some(file));
    assert_eq!(says(&shared, 1.5), says(&same, 1.5));
    assert_eq!(pins(&lock(&shared)), pins(&lock(&same)));
    assert!(pins(&lock(&shared)).contains(&"out"));
    let all = link.read(&mut silent()).unwrap();
    let back = Load::back(all, Path::new("x.hex"), &chip);
    for (at, bytes) in &load.pieces {
        let there = back.pieces.iter().find(|p| p.0 <= *at && p.0 + p.1.len() as u32 >= at + bytes.len() as u32 - 4).unwrap();
        let k = (at - there.0) as usize;
        let count = bytes.len().min(there.1.len() - k);
        assert!(there.1[k..k + count] == bytes[..count]);
    }
}

#[test]
fn stm32f1_by_swd() {
    through("STM32F103C8T6", "stm32.hex", SWD);
}

#[test]
fn stm32f1_by_jtag() {
    through("STM32F103C8T6", "stm32.hex", WireProtocol::Jtag);
}

#[test]
fn stm32f4_by_swd() {
    through("STM32F411CEU6", "f4-pill.bin", SWD);
}

#[test]
fn stm32f4_by_jtag() {
    through("STM32F411CEU6", "f4-pill.bin", WireProtocol::Jtag);
}

#[test]
fn nrf52_by_swd() {
    through("NRF52840-QIAA", "nrf52.bin", SWD);
}

#[test]
fn rp2040_by_swd() {
    through("RP2040", "pico.bin", SWD);
}

/// What each pin is used for, without whether it is high just now.
fn pins(board: &Board) -> Vec<&'static str> {
    (0..48).map(|k| match board.core.pin(k) { Pin::Free => "free", Pin::High | Pin::Low => "out", _ => "other" }).collect()
}

fn write(shared: &Shared, chip: &Chip, file: &str) -> Done<()> {
    let load = Load::open(&program(file), chip).unwrap();
    let mut link = open(shared, chip, SWD)?;
    link.write(&load, &mut silent())?;
    link.start()
}

/// The sentence that comes out.
fn sentence(done: Done<()>) -> String {
    let said = done.unwrap_err().to_string();
    println!("{said}");
    said
}

#[test]
fn each_fault_has_its_sentence() {
    let pill = chip("STM32F103C8T6");
    let with = |faults: Faults| {
        let shared = board(&pill, Some("stm32.hex"));
        lock(&shared).faults = faults;
        sentence(write(&shared, &pill, "stm32.hex"))
    };
    assert!(with(Faults { is_off: true, ..Faults::default() }).starts_with("No chip answers."));
    assert!(with(Faults { lost_after: Some(5), ..Faults::default() }).starts_with("The probe is gone."));
    assert!(with(Faults { lost_after: Some(500), ..Faults::default() }).starts_with("The probe was lost while it was written."));
    assert!(with(Faults { worn: Some(0x0800_0102), ..Faults::default() }).contains("at 0x08000102"));
}

#[test]
fn another_chip_is_refused() {
    let names = ["STM32F103C8T6", "STM32F411CEU6", "NRF52840-QIAA", "RP2040"];
    let files = ["stm32.hex", "f4-pill.bin", "nrf52.bin", "pico.bin"];
    for (k, there) in names.iter().enumerate() {
        for (i, wanted) in names.iter().enumerate().filter(|(i, _)| *i != k) {
            let shared = board(&chip(there), Some(files[k]));
            let said = sentence(write(&shared, &chip(wanted), files[i]));
            assert!(said.starts_with("This is another chip") && said.ends_with("Nothing was written."), "{there} {wanted}: {said}");
        }
    }
}

#[test]
fn locked_chips_open_and_lose_all() {
    for (name, file) in [("STM32F103C8T6", "stm32.hex"), ("STM32F411CEU6", "f4-pill.bin"), ("NRF52840-QIAA", "nrf52.bin")] {
        let chip = chip(name);
        let shared = board(&chip, Some(file));
        lock(&shared).is_locked = true;
        let said = sentence(write(&shared, &chip, file));
        assert!(said.contains("is locked"), "{name}: {said}");
        let mut link = open(&shared, &chip, SWD).unwrap();
        assert!(matches!(link.read(&mut silent()), Err(Trouble::Locked { opens: true, .. })));
        link.unlock(&mut silent()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(link.read(&mut silent()).unwrap().is_empty());
        link.write(&Load::open(&program(file), &chip).unwrap(), &mut silent()).unwrap();
        link.start().unwrap();
    }
}

#[test]
fn stopped_before_and_in_the_middle() {
    let pill = chip("STM32F103C8T6");
    let shared = board(&pill, Some("stm32.hex"));
    let load = Load::open(&program("stm32.hex"), &pill).unwrap();
    let mut link = open(&shared, &pill, SWD).unwrap();
    assert_eq!(link.read(&mut |_, _| false), Err(Trouble::Stopped { is_half: false }));
    assert_eq!(link.write(&load, &mut |step, _| step != Step::Write), Err(Trouble::Stopped { is_half: true }));
}

#[test]
fn what_was_on_it_comes_back() {
    for (name, file) in [("STM32F103C8T6", "stm32.hex"), ("STM32F411CEU6", "f4-pill.bin"), ("RP2040", "pico.bin"), ("NRF52840-QIAA", "nrf52.bin")] {
        let chip = chip(name);
        let shared = board(&chip, Some(file));
        let mut link = open(&shared, &chip, SWD).unwrap();
        let old = link.read(&mut silent()).unwrap();
        let from = chip.flash().unwrap().0;
        // Something else over its begin, and behind it nothing changes.
        let other = Load::back(vec![(from, vec![0x55; 300])], Path::new("other.bin"), &chip);
        link.write(&other, &mut silent()).unwrap();
        let now = link.read(&mut silent()).unwrap();
        assert!(now[0].1[..300] == [0x55; 300] && now != old, "{name}");
        link.write(&Load::back(old.clone(), Path::new("old.hex"), &chip), &mut silent()).unwrap();
        assert!(link.read(&mut silent()).unwrap() == old, "{name}");
    }
}

#[test]
fn its_memory_is_seen_while_it_runs() {
    let pill = chip("STM32F103C8T6");
    let shared = board(&pill, Some("stm32.hex"));
    let mut link = open(&shared, &pill, SWD).unwrap();
    assert!(!lock(&shared).is_held());
    let look = link.look().unwrap();
    // The reset value of the stack, and how the pins are set.
    assert_eq!(look.peek(0x0800_0000, 4).unwrap(), lock(&shared).core.peek(0, 0x0800_0000, 4).unwrap());
    assert_eq!(look.peek(0x4001_0800, 8).unwrap(), lock(&shared).core.peek(0, 0x4001_0800, 8).unwrap());
    assert!(!lock(&shared).is_held());
}
