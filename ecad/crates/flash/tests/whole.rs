//! One click, from what is plugged in to the running program, its text and its pins, for each processor and each way to
//! it. All of it with stand-ins.

use ecad_flash::stand::{Board, Shared, lock};
use ecad_flash::{How, Load, Monitor, Step, Use, Watch, job, kept, talks, ways};
use ecad_mcu::{Chip, Leg};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn program(name: &str) -> PathBuf {
    if name == "avr.hex" { Path::new("../bench/tests/data").join(name) } else { Path::new("../mcu/tests").join(name) }
}

fn board(chip: &Chip, file: Option<&str>) -> Shared {
    let quartz = match chip {
        Chip::Avr(_) => Some(16e6),
        Chip::Stm32(c) if c.is_big() => Some(25e6),
        Chip::Stm32(_) => Some(8e6),
        Chip::Nrf(_) => Some(32e6),
        Chip::Pico => Some(12e6),
        Chip::Esp(_) => None,
    };
    let firmware = file.map(|f| ecad_mcu::open(&program(f)).unwrap());
    Arc::new(Mutex::new(Board::new(*chip, firmware.as_ref(), quartz).unwrap()))
}

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let begun = Instant::now();
    loop {
        if let Some(done) = f() {
            return done;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "{what} never came");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn whole(name: &str, file: &str) {
    let chip = Chip::of(name).unwrap();
    let folder = std::env::temp_dir().join(format!("falkonda-whole-{}-{}", chip.name(), std::process::id()));
    let load = Load::open(&program(file), &chip).unwrap();
    let shared = board(&chip, None);
    let all = ways(&chip, Some(&shared));
    assert!(!all.is_empty() && all.iter().all(|w| w.is_stand_in()));
    for (k, way) in all.iter().enumerate() {
        let keep = job::place(&folder, "U1", &chip, "2027-01-01");
        let mut steps = Vec::new();
        let told = job::write(way, &load, Some(&keep), &mut |step, part| {
            assert!((0.0..=1.0).contains(&part));
            if steps.last() != Some(&step) {
                steps.push(step);
            }
            true
        });
        let told = told.unwrap_or_else(|e| panic!("{name} by {}: {e}", way.says()));
        println!("{name} by {}: {} bytes, {steps:?}", way.says(), told.bytes);
        assert_eq!(steps.first(), Some(&Step::Connect));
        assert_eq!(steps.last(), Some(&Step::Start));
        // The first time it was empty, then there was the program of the time before.
        assert_eq!(told.kept.is_some(), k > 0, "{name} by {}", way.says());
        if let Some(path) = &told.kept {
            let old = kept(path, &chip).unwrap();
            let (from, bytes) = &load.pieces[0];
            let there = old.pieces.iter().find(|p| p.0 <= *from && p.0 + p.1.len() as u32 > *from).unwrap();
            assert!(there.1[(from - there.0) as usize..].starts_with(&bytes[..64]));
            assert_eq!(job::kept_for(&folder, "U1").len(), k);
        }
    }
    let _ = std::fs::remove_dir_all(&folder);

    let said = Monitor::open(talks(Some(&shared)).remove(0), 115_200, Arc::new(|| {}));
    // Some of them only answer, and not always with a whole line.
    said.say(b"A\n".to_vec());
    let text = until("text", || Some(said.heard().text.clone()).filter(|t| t.contains('\n') || matches!(chip, Chip::Avr(_) | Chip::Stm32(_)) && !t.is_empty()));
    println!("{name} says {:?}", text.lines().next());
    drop(said);

    let Some(way) = all.iter().find(|w| w.can_look(&chip)) else {
        assert!(matches!(chip, Chip::Avr(_)) || all.iter().all(|w| w.how == How::Usb));
        let why = all[0].watch(&chip).err().unwrap().to_string();
        assert!(why.contains("while its program runs"), "{why}");
        return;
    };
    let watch = Watch::open(way, &chip, Duration::from_millis(5), Arc::new(|| {}));
    watch.ask(vec![(if matches!(chip, Chip::Esp(_)) { 0x4080_0000 } else { 0x2000_0000 }, 8), (0xF000_0000, 4)]);
    let seen = until("a look", || Some(watch.seen().clone()).filter(|s| s.count > 3 && s.bytes.len() == 2));
    assert_eq!(seen.trouble, None);
    assert_eq!(seen.bytes[0].as_ref().map(Vec::len), Some(8));
    let used: Vec<String> = seen.pins.iter().filter(|p| matches!(p.used, Use::Output | Use::Part)).map(|p| format!("{} {:?}", p.name, p.used)).collect();
    println!("{name} uses {used:?}");
    assert!(!used.is_empty());
    for p in &seen.pins {
        // A pin has the same number as on the simulated board. One may be for more than that.
        let leg = chip.leg(&p.name);
        assert!(leg == Some(Leg::Pin(p.pin)) || leg.is_none_or(|l| !matches!(l, Leg::Pin(_))), "{}: {leg:?}", p.name);
        // And the chip itself agrees on what drives.
        let drives = matches!(lock(&shared).core.pin(p.pin), ecad_mcu::Pin::High | ecad_mcu::Pin::Low);
        // One that only pulls down lets go in between.
        if p.used == Use::Output && !matches!(chip, Chip::Nrf(_)) {
            assert!(drives, "{name} {}", p.name);
        }
    }
    drop(watch);
}

#[test]
fn atmega328p() {
    whole("ATMEGA328P-PU", "avr.hex");
}

#[test]
fn stm32f103() {
    whole("STM32F103C8T6", "stm32.hex");
}

#[test]
fn stm32f411() {
    whole("STM32F411CEU6", "f4-pill.bin");
}

#[test]
fn rp2040() {
    whole("RP2040", "pico.bin");
}

#[test]
fn nrf52840() {
    whole("NRF52840-QIAA", "nrf52.bin");
}

#[cfg(unix)]
#[test]
fn esp32_c6() {
    whole("ESP32-C6-WROOM-1", "c6.elf");
}

#[test]
fn what_is_gone_is_told_and_found_again() {
    let chip = Chip::of("STM32F103C8T6").unwrap();
    let shared = board(&chip, Some("stm32.hex"));
    let said = Monitor::open(talks(Some(&shared)).remove(0), 9600, Arc::new(|| {}));
    said.say(b"A".to_vec());
    until("text", || Some(()).filter(|()| !said.heard().text.is_empty()));
    let count = lock(&shared).count;
    lock(&shared).faults.lost_after = Some(count);
    let why = until("the trouble", || said.heard().trouble.clone());
    assert!(why.to_string().contains("is gone"), "{why}");
    lock(&shared).faults.lost_after = None;
    until("the port again", || Some(()).filter(|()| said.heard().trouble.is_none()));
}
