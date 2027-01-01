//! The real gdb joins a board that runs, on an STM32F103 and an ESP32-C3.

#[path = "../../bench/tests/common/mod.rs"]
mod common;
#[path = "../../bench/tests/common/swing.rs"]
mod swing;
#[path = "../../bench/tests/common/table.rs"]
mod table;

use ecad_debug::{Debugger, Eyes, Lines, Stops};
use std::process::{Command, Stdio};
use std::time::Duration;
use swing::{left, swing};
use table::Table;

const FRAME: f64 = 1.0 / 60.0;
const PROGRAMS: [&str; 2] = ["../mcu/tests/swing-arm.elf", "../mcu/tests/swing-risc.elf"];

/// Lets the board run for so many frames beside gdb, or as long as gdb wants if that is more. Gives what gdb wrote.
fn gdb(t: &mut Table, is_risc: bool, frames: usize, commands: &[&str]) -> Option<String> {
    gdb_with(t, &PROGRAMS[usize::from(is_risc)..][..1], frames, commands)
}

fn gdb_with(t: &mut Table, program: &[&str], frames: usize, commands: &[&str]) -> Option<String> {
    let name = ["gdb-multiarch", "gdb"].into_iter().find(|n| {
        let asked = Command::new(n).args(["--batch", "-ex", "set architecture arm"]).output();
        asked.is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stderr).contains("Undefined"))
    });
    let Some(name) = name else {
        // Whoever has to know sets this.
        assert!(std::env::var_os("NEEDS_GDB").is_none(), "there is no gdb for other processors");
        eprintln!("There is no gdb for other processors here, so this is not tested.");
        return None;
    };
    let mut debugger = Debugger::open(&t.live, 0).unwrap();
    let mut eyes = Eyes::new(t.nets.clone());
    let door = debugger.ports().next().unwrap().number;
    let join = format!("target remote 127.0.0.1:{door}");
    let mut all = Command::new(name);
    all.args(["--nx", "--batch", "-ex", "set confirm off", "-ex", "set pagination off", "-ex", "set width 0", "-ex", &join]);
    all.args(commands.iter().flat_map(|c| ["-ex", *c]));
    // Into a file, as it says more than fits in a pipe that nobody empties.
    let log = std::env::temp_dir().join(format!("falkonda-gdb-{}-{door}.log", std::process::id()));
    let file = std::fs::File::create(&log).unwrap();
    all.args(program).stdin(Stdio::null()).stderr(file.try_clone().unwrap()).stdout(file);
    let mut child = all.spawn().unwrap();
    // It has to be there before the board runs.
    while !debugger.holds() {
        debugger.serve(&mut t.live, &mut eyes, Duration::ZERO);
        assert!(child.try_wait().unwrap().is_none(), "gdb is gone");
    }
    let mut done = 0;
    let begun = std::time::Instant::now();
    // It may take a while to go after it has left the board.
    while done < frames || debugger.ports().any(|p| p.is_joined) {
        if begun.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            panic!("gdb doesn't end:\n{}", std::fs::read_to_string(&log).unwrap());
        }
        debugger.serve(&mut t.live, &mut eyes, Duration::from_millis(20));
        t.run(FRAME);
        done += usize::from(t.live.stands().is_empty());
    }
    assert_eq!(done.max(frames), if frames > 0 { frames } else { done }, "gdb was there for too long");
    child.wait().unwrap();
    let said = std::fs::read_to_string(&log).unwrap();
    std::fs::remove_file(log).unwrap();
    println!("{said}");
    Some(said)
}

fn line(text: &str) -> usize {
    let all = include_str!("../../mcu/tests/programs/debug/src/main.rs");
    1 + all.lines().position(|l| l.contains(text)).unwrap()
}

#[test]
fn it_stops_steps_and_looks() {
    for is_risc in [false, true] {
        let mut t = swing(is_risc);
        let at = format!("tbreak main.rs:{}", line("seen.sum = "));
        let stop = if is_risc { "monitor stop RC > 1.7" } else { "monitor stop RC > 1.5" };
        let commands = [
            "break add", "continue", "backtrace", "info registers pc sp", "print took", "delete", &at, "continue", "print place",
            "info locals", "next", "next", "x/7xw &SEEN", "stepi", "print/x $pc", "finish", "set language c", "watch *(int*)&SEEN", "continue",
            stop, "monitor stops", "delete", "continue", "info line *$pc", "set {int}&SEEN = 77",
            "print/x *(int*)&SEEN", "monitor time", "info threads", "detach",
        ];
        let Some(said) = gdb(&mut t, is_risc, 0, &commands) else { return };
        for wanted in [
            "Breakpoint 1, swing::add", "#1 ", "Temporary breakpoint 2", "= 0x4d", "The board stands still: /RC > 1.",
            "Old value", "The board runs since", "detached",
        ] {
            assert!(said.contains(wanted), "{wanted:?} is missing in\n{said}");
        }
    }
}

/// A hundred stops in gdb, with the program looked at each time, and all goes on as if nobody had been there.
#[test]
fn a_hundred_stops_change_nothing() {
    const FRAMES: usize = 9;
    for is_risc in [false, true] {
        let mut t = swing(is_risc);
        (0..FRAMES).for_each(|_| t.run(FRAME));
        let plain = left(&mut t, is_risc);
        let mut t = swing(is_risc);
        let commands =
            ["break add", "set $k = 0", "while $k < 100\ncontinue\ninfo registers\nx/7xw &SEEN\nstepi\nset $k = $k + 1\nend", "print $k", "detach"];
        let script = std::env::temp_dir().join(format!("falkonda-gdb-{}-{is_risc}", std::process::id()));
        std::fs::write(&script, commands.join("\n")).unwrap();
        let said = gdb(&mut t, is_risc, FRAMES, &[&format!("source {}", script.display())]);
        std::fs::remove_file(script).unwrap();
        let Some(said) = said else { return };
        assert_eq!(said.matches("Breakpoint 1, ").count(), 100, "{said}");
        assert_eq!(left(&mut t, is_risc), plain);
    }
}

/// The line that ran is told without a debugger as well.
#[test]
fn a_pin_that_falls_tells_its_line() {
    for is_risc in [false, true] {
        let mut t = swing(is_risc);
        let lines = Lines::open(PROGRAMS[usize::from(is_risc)].as_ref());
        let mut eyes = Eyes::new(t.nets.clone());
        let out = eyes.add(&mut t.live, "out falls").unwrap();
        assert_eq!(out.text(), "/OUT falls");
        for _ in 0..9 {
            t.run(FRAME);
        }
        assert_eq!(t.live.stands(), [ecad_bench::Stopped::Eye(out.id)]);
        let ran = t.live.ran(Some(out.net));
        let places = lines.places(ran[0].at);
        // All three are one function for the compiler.
        let wanted = [
            ("put", "write_volatile(at as *mut u32, value)"),
            ("drive", if is_risc { "put(PORT + if is_high { 8 }" } else { "put(PORT + 0x10" }),
            (if is_risc { "main" } else { "begin" }, "chip::drive(goes_up);"),
        ];
        let said: Vec<String> = places.iter().map(|p| p.to_string()).collect();
        assert_eq!(said, wanted.map(|(name, text)| format!("main.rs:{} in {name}", line(text))));
    }
}

/// The next line without a debugger is the one that gdb finds.
#[test]
fn the_next_line_is_that_of_gdb() {
    const LINES: usize = 14;
    for is_risc in [false, true] {
        let mut t = swing(is_risc);
        let part = t.live.processors()[0].part;
        let mut stops = Stops::new(t.nets.clone());
        stops.program(&mut t.live, part, PROGRAMS[usize::from(is_risc)].as_ref());
        assert_eq!(stops.add(&mut t.live, "add").unwrap(), "add");
        let mut own = Vec::new();
        while own.len() <= LINES + 1 {
            while !stops.run(&mut t.live, FRAME).unwrap() {}
            own.push(t.live.core(part).unwrap().place(0));
            let was = stops.why(&mut t.live);
            assert_eq!(was[0].wish.as_deref(), (own.len() == 1).then_some("add"));
            stops.take_away(&mut t.live, "add");
            assert!(stops.wishes().is_empty());
            stops.next_line(&mut t.live).unwrap();
        }
        // gdb begins behind what each function does first.
        own.remove(0);
        let lines = stops.lines(part).unwrap();
        let said: Vec<String> = own.iter().map(|at| format!("{at:#x} {}", lines.says(*at))).collect();
        println!("{}", said.join("\n"));

        let mut t = swing(is_risc);
        let mut commands = vec!["break add", "continue", "delete", "printf \"at %x\\n\", $pc"];
        (0..LINES).for_each(|_| commands.extend(["next", "printf \"at %x\\n\", $pc"]));
        commands.push("detach");
        let Some(said) = gdb(&mut t, is_risc, 0, &commands) else { return };
        let of_gdb = said.lines().filter_map(|l| l.strip_prefix("at ")).map(|h| u32::from_str_radix(h, 16).unwrap());
        assert_eq!(own, of_gdb.collect::<Vec<_>>());
    }
}

/// gdb writes the program into the chip, as `load` does on a real board, and it begins anew.
#[test]
fn gdb_loads_a_program() {
    {
        let is_risc = false;
        let mut t = swing(is_risc);
        t.run(FRAME);
        let commands = ["load", "print/x $pc", "break add", "continue", "print seen.count", "monitor reset", "continue", "print seen.count", "detach"];
        let Some(said) = gdb(&mut t, is_risc, 0, &commands) else { return };
        assert_eq!(said.matches(" = 0\n").count(), 2, "{said}");
    }
}

/// An RP2040 has two processors. Each is a thread, they stand and go on together, and a step moves only one.
#[test]
fn it_sees_both_processors_of_an_rp2040() {
    let pico = || {
        let names = "0 1 GND 2 3 4 5 GND 6 7 8 9 GND 10 11 12 13 GND 14 15 16 17 GND 18 19 20 21 GND 22 RUN 26 27 GND 28 AGND VREF 3V3 EN GND VSYS VBUS";
        let pins: Vec<(String, String)> = names.split(' ').enumerate().map(|(k, n)| ((k + 1).to_string(), n.to_owned())).collect();
        let named: Vec<String> = pins.iter().map(|p| if p.1.parse::<u32>().is_ok() { format!("GP{}", p.1) } else { p.1.clone() }).collect();
        let pads: Vec<_> = pins.iter().zip(&named).map(|(p, n)| (&*p.0, if n == "GND" { "GND" } else { "" }, &**n, "passive")).collect();
        let mut t = Table::new(&[common::part("Module:RaspberryPi_Pico", "U1", "RaspberryPi_Pico", &pads)]);
        let part = t.live.processors()[0].part;
        let program = ecad_bench::read_firmware(include_bytes!("../../mcu/tests/pico.bin")).unwrap();
        t.live.load(part, &program).unwrap();
        t.run(0.05);
        t
    };
    let places = |t: &mut Table| {
        let part = t.live.processors()[0].part;
        let core = t.live.core(part).unwrap();
        [0, 1].map(|k| core.registers(k).iter().map(|r| r.value).collect::<Vec<_>>())
    };
    let mut t = pico();
    (0..6).for_each(|_| t.run(FRAME));
    let plain = places(&mut t);
    let mut t = pico();
    let commands = ["info threads", "thread 1", "stepi", "print $pc", "thread 2", "print $pc", "stepi", "print $pc", "x/2hx 0x10000100", "detach"];
    let Some(said) = gdb_with(&mut t, &[], 6, &commands) else { return };
    assert!(said.contains("Thread 1") && said.contains("Thread 2"), "{said}");
    assert_eq!(places(&mut t), plain, "{said}");
}
