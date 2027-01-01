//! Programs onto chips by their own USB plug, which isn't there: see `stand`. What is written is then run.

use ecad_flash::stand::{Board, Faults, Shared, StandInJtag, StandInPlug, lock};
use ecad_flash::{Dfu, Done, Drive, Link, Load, Look, Pico, Risc, Step, Trouble};
use ecad_mcu::Chip;
use std::path::Path;
use std::sync::{Arc, Mutex};

const PICO: (&str, &str, f64) = ("RP2040", "pico.bin", 12e6);
const F4: (&str, &str, f64) = ("STM32F411CEU6", "f4-pill.bin", 25e6);

fn load(what: (&str, &str, f64)) -> Load {
    Load::open(&Path::new("../mcu/tests").join(what.1), &Chip::of(what.0).unwrap()).unwrap()
}

fn board(what: (&str, &str, f64), is_full: bool) -> Shared {
    let firmware = ecad_mcu::open(&Path::new("../mcu/tests").join(what.1)).unwrap();
    let chip = Chip::of(what.0).unwrap();
    Arc::new(Mutex::new(Board::new(chip, is_full.then_some(&firmware), Some(what.2)).unwrap()))
}

fn open(shared: &Shared, chip: &str) -> Done<Box<dyn Link>> {
    let plug = Box::new(StandInPlug::new(shared.clone()));
    let chip = Chip::of(chip).unwrap();
    Ok(if matches!(chip, Chip::Pico) { Box::new(Pico::open(plug, &chip)?) } else { Box::new(Dfu::open(plug, &chip)?) })
}

fn silent() -> impl FnMut(Step, f32) -> bool {
    |_, _| true
}

fn says(shared: &Shared) -> String {
    let mut board = lock(shared);
    board.pass(1.5);
    String::from_utf8_lossy(&board.core.said()).into_owned()
}

#[test]
fn written_kept_and_run() {
    for what in [PICO, F4] {
        let shared = board(what, false);
        let mut link = open(&shared, what.0).unwrap();
        println!("{:?}", link.found());
        let load = load(what);
        link.write(&load, &mut silent()).unwrap();
        let old = link.read(&mut silent()).unwrap();
        link.start().unwrap();
        let said = says(&shared);
        assert_eq!(said, says(&board(what, true)));
        assert!(said.starts_with("ready"), "{said}");
        // Something else, and then back.
        let chip = Chip::of(what.0).unwrap();
        let mut link = open(&shared, what.0).unwrap();
        let other = Load::back(vec![(old[0].0, vec![1, 2, 3, 4])], Path::new("other.bin"), &chip);
        link.write(&other, &mut silent()).unwrap();
        assert!(link.read(&mut silent()).unwrap() != old);
        link.write(&Load::back(old.clone(), Path::new("old.hex"), &chip), &mut silent()).unwrap();
        assert!(link.read(&mut silent()).unwrap() == old);
        link.start().unwrap();
        assert!(says(&shared).starts_with("ready"));
    }
}

#[test]
fn faults() {
    for what in [PICO, F4] {
        let shared = board(what, false);
        let mut link = open(&shared, what.0).unwrap();
        let cut = link.write(&load(what), &mut |step, _| {
            let mut board = lock(&shared);
            if step == Step::Write && board.faults.lost_after.is_none() {
                board.faults.lost_after = Some(board.count);
            }
            true
        });
        let said = cut.unwrap_err().to_string();
        assert!(said.starts_with("The USB cable was lost while it was written."), "{said}");
        let worn = board(what, false);
        lock(&worn).faults = Faults { worn: Some(0x42), ..Faults::default() };
        let said = open(&worn, what.0).unwrap().write(&load(what), &mut silent()).unwrap_err().to_string();
        assert!(said.starts_with("What was read back is wrong"), "{said}");
    }
    assert!(matches!(open(&board(PICO, true), "STM32F411CEU6"), Err(Trouble::Other { .. })));
}

#[test]
fn a_locked_one_opens_and_comes_back_empty() {
    let shared = board(F4, true);
    lock(&shared).is_locked = true;
    let mut link = open(&shared, F4.0).unwrap();
    assert!(matches!(link.write(&load(F4), &mut silent()), Err(Trouble::Locked { opens: true, .. })));
    assert_eq!(link.unlock(&mut silent()), Err(Trouble::Again));
    let mut link = open(&shared, F4.0).unwrap();
    assert!(link.read(&mut silent()).unwrap().is_empty());
    link.write(&load(F4), &mut silent()).unwrap();
}

/// A folder that looks like the drive: what is copied there is a file that the chip, and we, can read.
#[test]
fn as_a_drive() {
    let folder = std::env::temp_dir().join(format!("falkonda-drive-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("INFO_UF2.TXT"), "UF2 Bootloader v3.0\r\nModel: Raspberry Pi RP2\r\nBoard-ID: RPI-RP2\r\n").unwrap();
    let chip = Chip::of("RP2040").unwrap();
    let mut link = Drive::open(&folder, &chip).unwrap();
    link.write(&load(PICO), &mut silent()).unwrap();
    assert!(link.read(&mut silent()).unwrap_err().to_string().contains("only shows itself as a drive"));
    let back = Load::open(&folder.join("PROGRAM.UF2"), &chip).unwrap();
    let wanted = load(PICO);
    assert_eq!(back.pieces[0].0, wanted.pieces[0].0);
    assert!(back.pieces[0].1.starts_with(&wanted.pieces[0].1));
    assert!(matches!(Drive::open(&folder, &Chip::of("STM32F411CEU6").unwrap()), Err(Trouble::Other { .. })));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_esp32_shows_its_memory_while_it_runs() {
    for (name, file, ram) in [("ESP32-C6-WROOM-1", "c6.elf", 0x4080_0000), ("ESP32-C3-MINI-1", "c3.elf", 0x3FC8_0000), ("ESP32-H2-MINI-1", "h2.elf", 0x4080_0000)] {
        let firmware = ecad_mcu::open(&Path::new("../mcu/tests").join(file)).unwrap();
        let shared = Arc::new(Mutex::new(Board::new(Chip::of(name).unwrap(), Some(&firmware), None).unwrap()));
        lock(&shared).pass(1.0);
        let mut look = Risc::open(Box::new(StandInJtag::new(shared.clone()))).unwrap();
        for count in [1, 4, 5, 64, 300] {
            let there = look.peek(ram + 1, count).unwrap();
            assert_eq!(there, lock(&shared).core.peek(0, ram + 1, count).unwrap(), "{name} {count}");
        }
    }
}
