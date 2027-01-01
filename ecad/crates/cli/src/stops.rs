//! Lets a running board stand still: at a voltage, at a line of a program, or because a debugger wants it.
//! `ecad live BOARD stop "LED falls" wait 1`, `ecad live BOARD --gdb`.

use crate::bench::seconds;
use crate::live::Names;
use ecad_bench::Live;
use ecad_debug::{Debugger, FIRST, Port, Was, Why};
use std::path::PathBuf;
use std::time::Duration;

/// So many times it is told, and then only counted.
const TOLD: usize = 20;
/// How long a debugger is listened to before the clock is looked at again.
const LISTENS: Duration = Duration::from_millis(10);

pub struct Stops {
    own: ecad_debug::Stops,
    count: usize,
    debugger: Option<Debugger>,
}

impl Stops {
    pub fn new(live: &mut Live, names: &Names, programs: Vec<(u32, PathBuf)>) -> Stops {
        let mut own = ecad_debug::Stops::new(names.board.nets.to_vec());
        programs.iter().for_each(|(part, path)| own.program(live, *part, path));
        Stops { own, count: 0, debugger: None }
    }

    /// Lets debuggers join, and says how.
    pub fn listen(&mut self, live: &Live, names: &Names, port: Option<u16>) -> Result<(), String> {
        let debugger = Debugger::open(live, port.unwrap_or(FIRST))?;
        for Port { part, number, .. } in debugger.ports() {
            println!("A debugger joins {} with: target remote localhost:{number}", names.part(part));
        }
        self.debugger = Some(debugger);
        Ok(())
    }

    /// `LED falls`, `+3V3 < 3`, `main.c:42`, or the name of a function.
    pub fn add(&mut self, live: &mut Live, text: &str) -> Result<(), String> {
        self.own.add(live, text).map(drop)
    }

    /// Goes on for so many seconds, and tells each time why it stood still.
    pub fn run(&mut self, live: &mut Live, names: &Names, time: f64) -> Result<(), String> {
        // By the clock of the board, as it may take several turns to get there.
        let end = live.time() + time;
        loop {
            let left = end - live.time();
            if left <= 1e-12 * end && live.stands().is_empty() {
                return Ok(());
            }
            let stands = self.own.run(live, left.max(0.0))?;
            if let Some(debugger) = &mut self.debugger {
                debugger.serve(live, &mut self.own.eyes, LISTENS);
                if debugger.holds() {
                    return Ok(());
                }
            }
            if stands && !live.stands().is_empty() {
                self.tell(live, names);
                self.own.go_on(live);
            }
        }
    }

    fn tell(&mut self, live: &mut Live, names: &Names) {
        self.count += 1;
        if self.count > TOLD {
            return;
        }
        for Why { wish, is_own, was } in self.own.why(live) {
            let why = match wish {
                Some(wish) => wish,
                None if is_own => "the program asks for a debugger".to_owned(),
                None => continue,
            };
            println!("The board stood still after {}: {why}", seconds(live.time()));
            for Was { part, core, is_next, place, places } in was {
                let which = core.map_or(String::new(), |c| format!(", processor {c}"));
                let when = if is_next { "is" } else { "was" };
                println!("  {}{which} {when} at {place}", names.part(part));
                places.iter().skip(1).for_each(|p| println!("    called from {p}"));
            }
        }
    }

    /// How often it stood still, if that wasn't told each time.
    pub fn sum(&self) {
        if self.count > TOLD {
            println!("The board stood still {} times in all.", self.count);
        }
    }
}
