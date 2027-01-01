//! `ecad flash`: puts the program that runs on the simulated board onto the real one, keeps what was on it, listens to
//! its serial port and looks into the chip. The work is done by `ecad_flash`, as for the window.

use crate::bench::table;
use crate::live::{Names, opened};
use ecad_bench::{Cable, Mounted, mounted, programs_near, typed};
use ecad_board::{Board, NetId};
use ecad_debug::variables;
use ecad_fab::Stamp;
use ecad_flash::stand::{self, Shared};
use ecad_flash::{How, Load, Monitor, Step, Talk, Trouble, Use, Way, job, kept, pins, shows_pins, talks, ways};
use ecad_mcu::Chip;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ONLY_TRIED: &str = "This was only tried with stand-ins that follow the published protocols, never with a real board.";

/// What lies on the table.
struct Table<'a> {
    own: Mounted,
    /// Where the program and the kept ones are.
    folder: PathBuf,
    names: Option<Names<'a>>,
}

impl Table<'_> {
    fn called(&self) -> String {
        let chip = self.own.chip.name();
        if self.names.is_some() { format!("{} ({chip})", self.own.name) } else { chip.to_owned() }
    }
}

/// What was asked for besides the steps.
#[derive(Default)]
struct Asks<'a> {
    part: Option<&'a str>,
    by: Option<&'a str>,
    port: Option<&'a str>,
    baud: Option<u32>,
    is_stand_in: bool,
    is_not_kept: bool,
}

pub fn run(what: &str, words: &[&str]) -> crate::Outcome {
    if what == "rules" {
        print!("{}", ecad_flash::RULES);
        return Ok(ExitCode::SUCCESS);
    }
    let (mut asks, mut steps) = (Asks::default(), Vec::new());
    let mut words = words;
    loop {
        words = match words {
            ["--part", name, more @ ..] => {
                asks.part = Some(name);
                more
            }
            ["--by", how, more @ ..] => {
                asks.by = Some(how);
                more
            }
            ["--port", path, more @ ..] => {
                asks.port = Some(path);
                more
            }
            ["--baud", baud, more @ ..] => {
                asks.baud = Some(baud.parse().map_err(|_| format!("`{baud}` should be a speed such as 115200"))?);
                more
            }
            ["--stand-in", more @ ..] => {
                asks.is_stand_in = true;
                more
            }
            ["--keep-nothing", more @ ..] => {
                asks.is_not_kept = true;
                more
            }
            [option, ..] if option.starts_with("--") => return Err(format!("unknown or incomplete option {option} for `ecad flash`").into()),
            [step, more @ ..] => {
                steps.push(*step);
                more
            }
            [] => break,
        };
    }
    // The name of a chip will do where there is no board.
    if !Path::new(what).exists()
        && let Some(chip) = Chip::of(&what.to_uppercase())
    {
        let own = Mounted { part: 0, name: chip.name().to_owned(), chip, quartz: None, nets: Default::default(), leads: Vec::new() };
        return go(&Table { own, folder: PathBuf::new(), names: None }, &asks, &steps);
    }
    let board = crate::variants::board(Path::new(what), None)?;
    let (roles, intent) = crate::bench::known(what, &board);
    let all = mounted(&board, &roles, &intent);
    let own = match asks.part {
        Some(name) => all.iter().find(|m| m.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("{name} is no processor that takes a program"))?,
        None => match &all[..] {
            [one] => one,
            [] => return Err("there is no processor on the board that takes a program".into()),
            more => {
                let names: Vec<_> = more.iter().map(|m| format!("{} ({})", m.name, m.chip.name())).collect();
                return Err(format!("say which one with --part: {}", names.join(", ")).into());
            }
        },
    };
    let folder = Path::new(what).parent().unwrap_or(Path::new("")).to_owned();
    let names = Some(Names { board: &board, roles: &roles });
    go(&Table { own: own.clone(), folder, names }, &asks, &steps)
}

fn go(t: &Table, asks: &Asks, steps: &[&str]) -> crate::Outcome {
    let chip = &t.own.chip;
    let shared: Option<Shared> = match asks.is_stand_in {
        true => Some(Arc::new(Mutex::new(stand::Board::new(*chip, None, t.own.quartz)?))),
        false => None,
    };
    let all = ways(chip, shared.as_ref());
    if steps.is_empty() {
        return overview(t, &all);
    }
    let wanted = match asks.by {
        None => None,
        Some("swd") => Some(How::Swd),
        Some("jtag") => Some(How::Jtag),
        Some("serial") => Some(How::Serial),
        Some("isp") => Some(How::Programmer),
        Some("usb") => Some(How::Usb),
        Some(other) => return Err(format!("`{other}` should be swd, jtag, serial, isp or usb").into()),
    };
    // At a port everything can be: one has to say which, if there are several.
    let fits = |w: &&Way| wanted.is_none_or(|h| w.how == h) && asks.port.is_none_or(|p| w.port().is_some_and(|t| t.key() == p) || w.key.contains(p));
    let found: Vec<&Way> = all.iter().filter(fits).collect();
    let is_clear = found.len() == 1 || asks.is_stand_in || !found.is_empty() && found.iter().filter(|w| w.how == found[0].how).count() == 1;
    let way = || -> Result<&Way, String> {
        match &found[..] {
            [] => Err(format!("Nothing is plugged in that leads to the {}. `ecad flash` without a step says what to connect.", chip.name())),
            [first, ..] if is_clear => Ok(first),
            more => {
                let names: Vec<_> = more.iter().map(|w| format!("{} by {}", w.name, w.says())).collect();
                Err(format!("There are several ways. Choose with --by or --port: {}", names.join(", ")))
            }
        }
    };
    let chosen = || asks.port.and_then(|p| talks(shared.as_ref()).into_iter().find(|t| t.key() == p));
    let baud = asks.baud.unwrap_or(115_200);
    let mut program: Option<PathBuf> = None;
    println!("{}", if asks.is_stand_in { "This is the stand-in, no real board." } else { ONLY_TRIED });
    let mut steps = steps;
    loop {
        steps = match steps {
            ["write", file, more @ ..] => {
                let path = PathBuf::from(file);
                write(t, way()?, &path, asks, chosen().as_ref())?;
                program = Some(path);
                more
            }
            ["back", more @ ..] => {
                // The one that is named, or the newest.
                let is_file = |f: &&&str| f.ends_with(".hex") || f.ends_with(".bin");
                let (path, more) = match more.first().filter(is_file) {
                    Some(file) => (PathBuf::from(file), &more[1..]),
                    None => {
                        let none = format!("no program of {} was kept in {}", t.own.name, t.folder.join(job::FOLDER).display());
                        (job::kept_for(&t.folder, &t.own.name).first().cloned().ok_or(none)?, more)
                    }
                };
                let told = job::write(way()?, &kept(&path, chip)?, None, &mut progress())?;
                println!("\r{} is on the {} again: {} bytes, checked.", path.display(), told.found.name, told.bytes);
                more
            }
            ["keep", file, more @ ..] => {
                let told = job::read(way()?, chip, Path::new(file), &mut progress())?;
                match told.kept {
                    Some(to) => println!("\r{} holds the {} bytes of the {}.", to.display(), told.bytes, told.found.name),
                    None => println!("\rThe {} is empty, so there is nothing to keep.", told.found.name),
                }
                more
            }
            ["unlock-and-erase", more @ ..] => {
                let found = job::unlock(way()?, chip, &mut progress())?;
                println!("\rThe {} is open and empty.", found.name);
                more
            }
            ["say", text, more @ ..] => {
                let talk = talk(way().ok(), chosen().as_ref())?;
                listen(&talk, baud, 1.0, Some(typed(text)))?;
                more
            }
            ["listen", seconds, more @ ..] => {
                let seconds = seconds.trim_end_matches('s').parse().map_err(|_| format!("`{seconds}` should be so many seconds"))?;
                listen(&talk(way().ok(), chosen().as_ref())?, baud, seconds, None)?;
                more
            }
            ["look", more @ ..] => {
                let count = more.iter().take_while(|w| !["write", "back", "keep", "unlock-and-erase", "say", "listen", "look"].contains(w)).count();
                // It gets a moment to set up its pins.
                std::thread::sleep(Duration::from_millis(300));
                look(t, way()?, program.as_deref(), &more[..count])?;
                &more[count..]
            }
            [] => return Ok(ExitCode::SUCCESS),
            [other, ..] => return Err(format!("unknown or incomplete step {other} for `ecad flash`").into()),
        };
    }
}

/// What is there and what it would take. Nothing is connected for that.
fn overview(t: &Table, all: &[Way]) -> crate::Outcome {
    let chip = &t.own.chip;
    println!("{}", t.called());
    if t.names.is_some()
        && let Some(path) = programs_near(&t.folder).first()
    {
        println!("The newest program near it: {}", path.display());
    }
    println!("\nPlugged in and possible:");
    if all.is_empty() {
        println!("  nothing yet");
    }
    table(&all.iter().map(|w| vec![w.name.clone(), w.says().to_owned()]).collect::<Vec<_>>());
    if let Some(names) = &t.names {
        println!("\nWhere its wires are:");
        let pad = |r: &ecad_roles::PadRef| format!("{} pin {}", names.roles.parts[r.part as usize].reference, names.roles.pad(*r).number);
        let row = |l: &ecad_bench::Lead| {
            let of = match l.of {
                Cable::Swd => "SWD",
                Cable::Jtag => "JTAG",
                Cable::Serial => "serial port",
                Cable::Programmer => "Arduino as programmer",
                Cable::All => "",
            };
            let at = l.at.iter().map(&pad).collect::<Vec<_>>().join(", ");
            vec![of.to_owned(), l.says.to_owned(), if at.is_empty() { format!("only at {}", pad(&l.pad)) } else { at }]
        };
        table(&t.own.leads.iter().map(row).collect::<Vec<_>>());
    }
    println!("\nNothing was written. To do so: ecad flash {} write PROGRAM", if t.names.is_some() { "BOARD" } else { chip.name() });
    println!("{ONLY_TRIED}");
    Ok(ExitCode::SUCCESS)
}

/// Shows each step in the same line.
fn progress() -> impl FnMut(Step, f32) -> bool {
    let mut last = (None, 0);
    let is_seen = std::io::stderr().is_terminal();
    move |step, part| {
        let percent = (part * 100.0) as u32 / 10 * 10;
        if is_seen && last != (Some(step), percent) {
            last = (Some(step), percent);
            eprint!("\r{:<40}", format!("{} {percent} %", step.says()));
            let _ = std::io::stderr().flush();
            if percent == 100 {
                eprint!("\r{:<40}\r", "");
            }
        }
        true
    }
}

fn write(t: &Table, way: &Way, path: &Path, asks: &Asks, chosen: Option<&Talk>) -> Result<(), Box<dyn std::error::Error>> {
    let chip = &t.own.chip;
    let program = opened(path, chip.name())?;
    let load = Load::new(&program.firmware, path, chip)?;
    println!("Writing {} to {} by {}, {}", load.name(), t.called(), way.says(), way.name);
    let day = Stamp::now().time;
    let keep = (!asks.is_not_kept).then(|| job::place(&t.folder, &t.own.name, chip, &day));
    let told = match job::write(way, &load, keep.as_deref(), &mut progress()) {
        Err(e @ Trouble::CantRead(_)) => return Err(format!("{e} With --keep-nothing it is written all the same.").into()),
        Err(e @ Trouble::Locked { opens: true, .. }) => return Err(format!("{e} The step unlock-and-erase does that.").into()),
        other => other?,
    };
    if let Some(old) = told.kept {
        println!("\rWhat was on it lies in {} now. `ecad flash ... back` puts it back.", old.display());
    }
    println!("\r{} bytes are on the {}, checked, and it runs.", told.bytes, told.found.name);
    if !program.scripts.is_empty() {
        let talk = job::talk_after(way, chosen).ok_or("MicroPython is on the chip. Say with --port at which serial port it listens, for its files.")?;
        job::teach(&talk, &program.scripts, &mut progress())?;
        println!("\r{} files in Python are on it, and main.py runs.", program.scripts.len());
    }
    Ok(())
}

fn talk(way: Option<&Way>, chosen: Option<&Talk>) -> Result<Talk, String> {
    if let Some(talk) = chosen {
        return Ok(talk.clone());
    }
    if let Some(talk) = way.and_then(Way::port) {
        return Ok(talk);
    }
    match &talks(None)[..] {
        [one] => Ok(one.clone()),
        [] => Err("There is no serial port. Plug in the board or a USB to serial adapter.".to_owned()),
        more => Err(format!("Say with --port which one: {}", more.iter().map(|t| t.name.clone()).collect::<Vec<_>>().join(", "))),
    }
}

fn listen(talk: &Talk, baud: u32, seconds: f64, says: Option<Vec<u8>>) -> Result<(), String> {
    println!("{}, {baud} baud:", talk.name);
    let monitor = Monitor::open(talk.clone(), baud, Arc::new(|| {}));
    if let Some(bytes) = says {
        monitor.say(bytes);
    }
    let begun = Instant::now();
    let (mut shown, mut out) = (0, std::io::stdout());
    while begun.elapsed().as_secs_f64() < seconds {
        std::thread::sleep(Duration::from_millis(20));
        let heard = monitor.heard();
        let _ = write!(out, "{}", heard.text.get(shown..).unwrap_or(""));
        let _ = out.flush();
        shown = heard.text.len();
        if let Some(why) = &heard.trouble {
            return Err(why.to_string());
        }
    }
    println!();
    Ok(())
}

/// The name of the net at a pin, if it has one that says something.
fn net_at<'a>(t: &'a Table, pin: usize) -> &'a str {
    let board: Option<&Board> = t.names.as_ref().map(|n| n.board);
    let net = t.own.nets.get(&pin).copied().unwrap_or(NetId::NONE);
    board.and_then(|b| b.nets.get(net.0 as usize)).map_or("", |n| n)
}

/// The pins and the variables of the program, as they are now.
fn look(t: &Table, way: &Way, program: Option<&Path>, wanted: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let chip = &t.own.chip;
    // That of the program whose file is named with it, or that was just written, or the newest one near the board.
    let is_file = |w: &&str| Path::new(w).is_file();
    let named = wanted.iter().find(|w| is_file(w)).map(PathBuf::from);
    let path = named.or_else(|| program.map(ToOwned::to_owned)).or_else(|| t.names.is_some().then(|| programs_near(&t.folder).into_iter().next()).flatten());
    let wanted: Vec<&str> = wanted.iter().copied().filter(|w| !is_file(w)).collect();
    let mut all = path.as_deref().map(variables).unwrap_or_default();
    let is_wanted = |name: &str| wanted.iter().any(|w| name == *w || name.rsplit("::").next() == Some(w));
    all.retain(|v| if wanted.is_empty() { v.is_own } else { is_wanted(&v.name) });
    if let Some(missing) = wanted.iter().find(|w| !all.iter().any(|v| v.name == **w || v.name.rsplit("::").next() == Some(w))) {
        return Err(format!("the program has no variable {missing} with a place of its own. Was it built with debug information?").into());
    }
    let mut eyes = way.watch(chip)?;
    if shows_pins(chip) && wanted.is_empty() {
        println!("Pins:");
        let row = |p: &ecad_flash::State| {
            let used = match p.used {
                Use::Input => "input",
                Use::Output => "output",
                Use::Part => "a part of the chip",
                Use::Analog => "analog",
            };
            let level = if p.used == Use::Analog { "" } else if p.is_high { "high" } else { "low" };
            vec![p.name.clone(), net_at(t, p.pin).to_owned(), used.to_owned(), level.to_owned()]
        };
        // Those that lead somewhere, or that the program uses.
        let states = pins(chip, &mut eyes)?;
        let rows: Vec<_> = states.iter().filter(|p| t.own.nets.contains_key(&p.pin) || matches!(p.used, Use::Output | Use::Part)).map(row).collect();
        table(&rows);
    }
    if !all.is_empty() {
        println!("Variables:");
        use ecad_flash::Look;
        let mut rows = Vec::new();
        for v in all.iter().take(if wanted.is_empty() { 40 } else { usize::MAX }) {
            let value = match eyes.peek(v.at, v.kind.size().min(4096)) {
                Ok(bytes) => v.kind.show(&bytes),
                Err(Trouble::Said(_)) => "?".to_owned(),
                Err(e) => return Err(e.into()),
            };
            rows.push(vec![v.name.clone(), v.kind.name(), value]);
        }
        table(&rows);
    } else if wanted.is_empty() {
        println!("The program brings no names of variables. Built as .elf with debug information it does.");
    }
    Ok(())
}
