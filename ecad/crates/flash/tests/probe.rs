//! Programs onto chips through a probe that isn't there: see `stand`. What is written is then run.

use ecad_flash::stand::{Board, Faults, Shared, StandInProbe, lock};
use ecad_flash::{Arm, Done, Link, Load, Step, Trouble};
use ecad_mcu::{Chip, Firmware};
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
    let firmware: Option<Firmware> = on_it.map(|n| ecad_mcu::open(&program(n)).unwrap());
    Arc::new(Mutex::new(Board::new(*chip, firmware.as_ref()).unwrap()))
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
    let _ = board.core.said();
    board.pass(seconds);
    String::from_utf8_lossy(&board.core.said()).into_owned()
}

/// Empty, written, run, read.
fn through(name: &str, file: &str, protocol: WireProtocol, word: &str) {
    let chip = chip(name);
    let shared = board(&chip, None);
    let load = Load::open(&program(file), &chip).unwrap();
    let mut link = open(&shared, &chip, protocol).unwrap();
    println!("{name}: {:?}", link.found());
    let before = std::time::Instant::now();
    link.write(&load, &mut silent()).unwrap();
    let (count, now) = { let b = lock(&shared); (b.count, b.core.now()) };
    println!("{} bytes, {:?}, {count} accesses, {now:.2} s there", load.len(), before.elapsed());
    link.start().unwrap();
    let said = says(&shared, 1.5);
    assert!(said.contains(word), "{said:?}");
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
    through("STM32F103C8T6", "stm32.hex", SWD, "");
}
