//! A program goes onto a chip that isn't there, by the same buttons as onto a real one.

use crate::live::{of, part};
use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::{Event, Key};
use ecad_app::ui::id;
use std::path::{Path, PathBuf};

/// An STM32F103 with its wires for a probe at a connector, in a folder of its own that holds its program.
fn board(name: &str) -> (PathBuf, Person) {
    let folder = std::env::temp_dir().join(format!("ecad-flash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../mcu/tests/stm32.hex"), folder.join("lamp.hex")).unwrap();
    let mut nets = vec!["+3V3"; 48];
    for (pad, net) in [(8, "GND"), (18, "/LAMP"), (23, "GND"), (34, "/SWDIO"), (35, "GND"), (37, "/SWCLK"), (44, "GND"), (47, "GND")] {
        nets[pad - 1] = net;
    }
    let parts = [
        part("Package_QFP:LQFP-48_7x7mm_P0.5mm", "U1", "STM32F103C8T6", 5.0, 15.0, &nets),
        part("Connector_PinHeader_2.54mm:PinHeader_1x04", "J2", "SWD", 5.0, 5.0, &["+3V3", "/SWDIO", "/SWCLK", "GND"]),
    ];
    let p = Person::at(Document::new(folder.join("lamp.kicad_pcb"), of(&parts, 250.0)));
    (folder, p)
}

impl Person {
    fn until(&mut self, what: &str, is_there: impl Fn(&Person) -> bool) {
        for _ in 0..10_000 {
            self.wait(0.01);
            if is_there(self) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("{what} never happens: {:?}", self.app.flash.says());
    }

    /// Clicks a button of the page, wherever one has to scroll to.
    fn flashes(&mut self, name: &str) {
        self.app.ui.scroll_by("flash", -1e6);
        for _ in 0..30 {
            self.wait(0.5);
            if self.app.place_of_button(name).is_some_and(|at| at[1] > 120.0 && at[1] < 740.0) {
                return self.clicks_button(name);
            }
            self.app.ui.scroll_by("flash", 150.0);
        }
        panic!("there is no {name}");
    }
}

#[test]
fn a_program_goes_onto_the_chip_and_the_old_one_comes_back() {
    let (folder, mut p) = board("whole");
    p.app.run(Command::Flash);
    p.until("the look at what is plugged in", |p| !p.app.flash.is_busy());
    p.flashes("flash practice");
    p.until("the simulated chip", |p| !p.app.flash.is_busy());
    // Nothing was written yet: the button names the file, the part and the chip.
    assert!(!folder.join("kept-programs").exists());
    p.flashes("Write lamp.hex to U1 (STM32F103x8)");
    p.until("the writing", |p| !p.app.flash.is_busy());
    let says = p.app.flash.says().unwrap_or_default().to_owned();
    assert!(says.starts_with("lamp.hex is on U1, 1083 bytes.") && says.ends_with("empty before."), "{says}");
    // Now there is something to keep.
    p.flashes("Write lamp.hex to U1 (STM32F103x8)");
    p.until("the writing", |p| !p.app.flash.is_busy());
    let kept: Vec<_> = std::fs::read_dir(folder.join("kept-programs")).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);

    // It is looked into by itself, and the program answers what one types.
    p.until("a pin that is high", |p| p.app.flash.pins().iter().any(|s| s.name == "PC13" && s.is_high));
    p.flashes("flash say");
    p.types("A");
    p.presses(Key::Enter);
    p.until("the answer", |p| p.app.flash.heard().contains('B'));
    p.presses(Key::Escape);

    p.flashes("flash back");
    p.until("the old program", |p| !p.app.flash.is_busy());
    let says = p.app.flash.says().unwrap_or_default();
    assert!(says.starts_with("What was on U1 before is on it again"), "{says}");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_program_for_another_chip_stays_away_from_it() {
    let (folder, mut p) = board("other");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../mcu/tests/c3.elf"), folder.join("other.elf")).unwrap();
    p.app.run(Command::Flash);
    p.until("the look at what is plugged in", |p| !p.app.flash.is_busy());
    p.flashes("flash program");
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseProgram(_))));
    // The page takes the file, and no board is plugged in on the table.
    p.does(Event::File(folder.join("other.elf")));
    assert!(!p.app.live.open);
    p.flashes("flash practice");
    p.until("the simulated chip", |p| !p.app.flash.is_busy());
    p.flashes("Write other.elf to U1 (STM32F103x8)");
    p.until("the answer", |p| !p.app.flash.is_busy());
    let says = p.app.flash.says().unwrap_or_default();
    assert!(!says.contains("is on U1") && !says.is_empty(), "{says}");
    assert!(!folder.join("kept-programs").exists());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_click_on_a_wire_goes_to_its_connector() {
    let (folder, mut p) = board("wires");
    p.app.run(Command::Flash);
    p.until("the look at what is plugged in", |p| !p.app.flash.is_busy());
    p.flashes("flash practice");
    p.until("the simulated chip", |p| !p.app.flash.is_busy());
    p.wait(0.2);
    let at = p.app.ui.place(id(("flash choice", "SWDIO"))).expect("the wire");
    p.does(Event::Pointer([f64::from(at.x) + 30.0, f64::from(at.y) + 8.0]));
    p.does(Event::Press(ecad_app::input::Button::Left));
    p.does(Event::Release(ecad_app::input::Button::Left));
    p.wait(0.1);
    assert_eq!(p.has().len(), 1);
    assert!(p.has()[0].contains("J2"), "{:?}", p.has());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn variables_are_read_out_of_the_chip_by_their_names() {
    let (folder, mut p) = board("variables");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../mcu/tests/swing-arm.elf"), folder.join("swing.elf")).unwrap();
    p.app.run(Command::Flash);
    p.until("the look at what is plugged in", |p| !p.app.flash.is_busy());
    p.does(Event::File(folder.join("swing.elf")));
    p.flashes("flash practice");
    p.until("the simulated chip", |p| !p.app.flash.is_busy());
    p.flashes("Write swing.elf to U1 (STM32F103x8)");
    // Its timer counts milliseconds.
    let ticks = |p: &Person| -> Option<u32> {
        let all = p.app.flash.values();
        let (_, value) = all.iter().find(|v| v.0.ends_with("SEEN"))?;
        value.split("ticks: ").nth(1)?.trim_end_matches('}').parse().ok()
    };
    p.until("a count", |p| ticks(p).is_some_and(|t| t > 0));
    let before = ticks(&p).unwrap();
    p.until("a higher count", |p| ticks(p).is_some_and(|t| t > before));
    let _ = std::fs::remove_dir_all(folder);
}
