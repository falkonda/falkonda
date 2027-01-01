//! The real gdb joins a board that runs, on an STM32F103 and an ESP32-C3.

#[path = "../../bench/tests/common/mod.rs"]
mod common;
#[path = "../../bench/tests/common/swing.rs"]
mod swing;
#[path = "../../bench/tests/common/table.rs"]
mod table;

use ecad_debug::{Debugger, Eyes, Lines};
use std::process::{Command, Stdio};
use std::time::Duration;
use swing::{left, swing};
use table::Table;

const FRAME: f64 = 1.0 / 60.0;
const PROGRAMS: [&str; 2] = ["../mcu/tests/swing-arm.elf", "../mcu/tests/swing-risc.elf"];

/// Lets the board run for so many frames beside gdb, or as long as gdb wants if that is more. Gives what gdb wrote.
fn gdb(t: &mut Table, is_risc: bool, frames: usize, commands: &[&str]) -> Option<String> {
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
    all.arg(PROGRAMS[usize::from(is_risc)]).stdin(Stdio::null()).stderr(file.try_clone().unwrap()).stdout(file);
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
        let place = lines.place(ran[0].at).unwrap();
        println!("{place}");
        assert_eq!(place.line as usize, line(if is_risc { "put(PORT + if is_high { 8 }" } else { "put(PORT + 0x10" }));
    }
}
