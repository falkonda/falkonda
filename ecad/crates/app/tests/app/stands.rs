//! The running board stands still: at a line of its program, at a pin that falls, and for a debugger.

use crate::live::{of, part};
use crate::person::Person;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key};
use ecad_app::live::Halted;
use std::net::TcpStream;
use std::path::PathBuf;

const PROGRAM: &[u8] = include_bytes!("../../../mcu/tests/swing-arm.elf");
const SOURCE: &str = include_str!("../../../mcu/tests/programs/debug/src/main.rs");

/// A Blue Pill whose program charges and discharges a capacitor, with its source beside it.
fn running(folder: &str) -> (Person, PathBuf) {
    const NAMES: &str = "B12 B13 B14 B15 A8 A9 A10 A11 A12 A15 B3 B4 B5 B6 B7 B8 B9 5V GND 3.3V VBAT C13 C14 C15 A0 A1 A2 A3 A4 A5 A6 \
                         A7 B0 B1 B10 B11 R 3.3V GND GND";
    let names: Vec<&str> = NAMES.split_whitespace().collect();
    let net = |name: &&str| match *name {
        "GND" => "GND",
        "3.3V" => "+3.3V",
        "A1" => "/OUT",
        "A0" => "/RC",
        _ => "",
    };
    let nets: Vec<&str> = names.iter().map(net).collect();
    let mut module = part("Module:Board", "U1", "BluePill", 5.0, 15.0, &nets);
    for (k, name) in names.iter().enumerate().rev() {
        let old = format!(r#"(pinfunction "{}")"#, k + 1);
        module = module.replacen(&old, &format!(r#"(pinfunction "{name}")"#), 1);
    }
    let parts = [
        module,
        part("Resistor_SMD:R_0603", "R1", "10k", 20.0, 5.0, &["/OUT", "/RC"]),
        part("Capacitor_SMD:C_0603", "C1", "100n", 40.0, 5.0, &["/RC", "GND"]),
    ];
    let folder = std::env::temp_dir().join(format!("ecad-stands-{folder}-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("build")).unwrap();
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("build/swing.elf"), PROGRAM).unwrap();
    std::fs::write(folder.join("src/main.rs"), SOURCE).unwrap();
    let mut p = Person::at(Document::new(folder.join("a.kicad_pcb"), of(&parts, 210.0)));
    p.presses(Key::F(11));
    p.sees("the program", Person::has_begun);
    (p, folder)
}

impl Person {
    fn halted(&self) -> &Halted {
        &self.app.live.shown().halted
    }

    fn stands(&self) -> bool {
        !self.halted().reasons.is_empty()
    }

    fn time(&self) -> f64 {
        self.app.live.shown().time
    }

    /// The line where the program is, and what is in it.
    fn line(&self) -> (u32, String) {
        let stood = &self.halted().reasons[0].stood[0];
        let line = stood.was.places[0].line;
        (line, stood.source.iter().find(|l| l.0 == line).unwrap().1.trim().to_owned())
    }

    fn goes_on(&mut self) {
        let before = self.time();
        self.sees("it go on", |p| !p.stands() && p.time() > before + 0.02);
    }
}

#[test]
fn it_stops_at_a_line_and_goes_on_from_line_to_line() {
    let (mut p, folder) = running("lines");
    let line = 1 + SOURCE.lines().position(|l| l.contains("seen.last[place] = took")).unwrap() as u32;
    p.uses("stand still when");
    p.types(&format!("main.rs:{line}"));
    p.presses(Key::Enter);
    p.sees("it stand", Person::stands);
    assert_eq!(p.line(), (line, "seen.last[place] = took;".to_owned()));
    let time = p.time();
    p.wait(0.2);
    std::thread::sleep(std::time::Duration::from_millis(100));
    p.wait(0.2);
    assert_eq!(p.time(), time, "its time stands too");
    p.uses("next line");
    p.sees("the next line", |p| p.stands() && p.line().0 == line + 1);
    assert!(p.time() > time && p.time() < time + 1e-5);
    p.uses(&format!("forget main.rs:{line}"));
    p.uses("go on");
    p.goes_on();
    assert!(p.halted().wishes.is_empty());

    // What nobody understands is said, and a board that is plugged in again still knows the rest.
    p.uses("stand still when");
    p.types("nothing like this");
    p.presses(Key::Enter);
    p.sees("the trouble", |p| p.halted().trouble.is_some());
    p.uses("stand still when");
    p.types("out falls");
    p.presses(Key::Enter);
    p.sees("it stand", Person::stands);
    assert_eq!(p.halted().wishes, ["/OUT falls"]);
    assert_eq!(p.halted().reasons[0].stood[0].was.places.len(), 3, "who called the line that did it");
    p.presses(Key::F(11));
    p.presses(Key::F(11));
    p.sees("it stand again", Person::stands);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_probe_stops_it_when_its_pin_falls() {
    let (mut p, folder) = running("probe");
    p.clicks(20.0, 5.0);
    p.does(Event::Pointer([1.0, 1.0]));
    p.uses("/OUT falls");
    p.sees("it stand", Person::stands);
    assert_eq!(p.halted().reasons[0].wish.as_deref(), Some("/OUT falls"));
    // What is above it in the list makes room.
    let at = p.app.live.place_of("stand still when").unwrap();
    p.does(Event::Pointer([at[0], 600.0]));
    p.does(Event::Wheel(-30.0));
    p.uses("/OUT falls");
    p.uses("go on");
    p.goes_on();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_debugger_joins_only_if_somebody_wants_it() {
    let (mut p, folder) = running("debugger");
    assert!(p.halted().ports.is_empty());
    p.uses("debugger U1");
    p.sees("a port", |p| !p.halted().ports.is_empty());
    let number = p.halted().ports[0].number;
    let debugger = TcpStream::connect(("127.0.0.1", number)).unwrap();
    p.sees("it be held", |p| p.halted().is_held() && p.stands());
    // Only the debugger says when it goes on.
    assert!(p.app.live.place_of("go on").is_none());
    drop(debugger);
    p.goes_on();
    p.uses("debugger U1");
    p.sees("no port", |p| p.halted().ports.is_empty());
    assert!(TcpStream::connect(("127.0.0.1", number)).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}
