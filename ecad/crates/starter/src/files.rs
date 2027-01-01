//! The files of a program and where they go. Only what comes from the schematic is ever made anew. What somebody wrote
//! stays: each file ends with a mark of its text, and one that was changed no longer fits its mark.

use crate::brain::Family;
use crate::plan::{Job, Plan};
use crate::{arduino, python, rust, zephyr};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Arduino,
    MicroPython,
    Rust,
    Zephyr,
}

impl Language {
    pub const ALL: [Language; 4] = [Language::Arduino, Language::MicroPython, Language::Rust, Language::Zephyr];

    pub fn name(self) -> &'static str {
        match self {
            Language::Arduino => "Arduino",
            Language::MicroPython => "MicroPython",
            Language::Rust => "Rust",
            Language::Zephyr => "Zephyr",
        }
    }

    /// Whom it is for, in one line.
    pub fn about(self) -> &'static str {
        match self {
            Language::Arduino => "The easiest to begin with, and most parts have a library",
            Language::MicroPython => "Python on the board, without building anything",
            Language::Rust => "Fast, and the compiler finds many mistakes (embedded-hal)",
            Language::Zephyr => "An overlay with the pins and parts, for a program of your own",
        }
    }

    pub fn folder(self) -> String {
        self.name().to_lowercase()
    }

    /// Why there is none in this language for a processor.
    pub fn refuses(self, plan: &Plan) -> Option<String> {
        let chip = &plan.brain.chip;
        match self {
            Language::Arduino => None,
            _ if plan.brain.family == Family::Atmega328 => {
                Some(format!("{} is too small for {}. Take Arduino for it.", plan.brain.name, self.name()))
            }
            Language::MicroPython if python::build(plan).is_none() => {
                Some(format!("There is no ready build of MicroPython for {chip}"))
            }
            Language::Zephyr if zephyr::board(plan).is_none() => {
                Some(format!("Falkonda doesn't know a board of Zephyr with {chip} yet"))
            }
            _ => None,
        }
    }
}

/// How a file is treated once it is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    /// It comes from the schematic and is made anew with it.
    Schematic,
    /// It belongs around the program. It is made anew until somebody changes it.
    Around,
    /// It is written once.
    Yours,
}

#[derive(Clone, PartialEq, Debug)]
pub struct File {
    /// Its place in the folder of the language, with `/`.
    pub at: String,
    pub text: String,
    pub whose: Whose,
}

/// What became of a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Came {
    New,
    Renewed,
    /// It was as it should be already.
    Same,
    /// It is somebody's own and wasn't touched.
    Kept,
    /// It is somebody's own, but what belongs there has changed since, such as the processor.
    Old,
    /// It was changed by hand though it comes from the schematic. What was there is now in this file.
    Aside(PathBuf),
}

/// Where the programs of a processor go: the folder `firmware` beside its schematic, or one in it for each processor if
/// there are several. `all` are those from [`crate::brains`].
pub fn folder(schematic: &Path, all: &[String], reference: &str) -> PathBuf {
    let whole = schematic.with_file_name("firmware");
    if all.len() > 1 { whole.join(tidy(reference)) } else { whole }
}

/// A name that all the tools take for a folder: `my_board`.
pub fn tidy(name: &str) -> String {
    let all: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let all = all.trim_matches(['_', '-']).to_owned();
    if all.is_empty() { "board".to_owned() } else { all }
}

/// The lines around a comment in a file.
fn comment(at: &str) -> (&'static str, &'static str) {
    match at.rsplit('.').next().unwrap_or("") {
        "rs" | "h" | "ino" => ("// ", ""),
        "x" | "overlay" => ("/* ", " */"),
        "md" => ("<!-- ", " -->"),
        _ => ("# ", ""),
    }
}

/// A number that changes with every letter (FNV-1a).
fn sum(text: &str) -> u32 {
    text.bytes().filter(|b| *b != b'\r').fold(0x811C_9DC5, |s, b| (s ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

const MARK: &str = "Mark of Falkonda, to see whether somebody changed this file: ";

fn marked(at: &str, text: &str) -> String {
    let (open, close) = comment(at);
    format!("{text}{open}{MARK}{:08x}{close}\n", sum(text))
}

/// Nobody has changed it since Falkonda wrote it.
fn is_untouched(text: &str) -> bool {
    let Some(at) = text.rfind(MARK) else { return false };
    let begins = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let told = &text[at + MARK.len()..];
    let has_more = told.trim_end().trim_end_matches("-->").trim_end_matches("*/").trim().len() != 8;
    !has_more && told.get(..8).and_then(|t| u32::from_str_radix(t, 16).ok()) == Some(sum(&text[..begins]))
}

/// All files of a program in one language.
pub fn files(plan: &Plan, name: &str, language: Language) -> Vec<File> {
    let mut out = Vec::new();
    let mut add = |at: &str, text: String, whose: Whose| {
        let mut text = text;
        if whose == Whose::Schematic && !at.ends_with(".md") && !plan.troubles.is_empty() {
            let (open, close) = comment(at);
            text.push_str(&format!("\n{open}Not written, as it can't work so:{close}\n"));
            for t in &plan.troubles {
                text.push_str(&format!("{open}{}: {}{close}\n", t.at, t.text));
            }
        }
        if whose != Whose::Yours {
            text = marked(at, &text);
        }
        out.push(File { at: at.to_owned(), text, whose });
    };
    match language {
        Language::Arduino => {
            let name = tidy(name);
            add(&format!("{name}/pins.h"), arduino::pins(plan, &name), Whose::Schematic);
            add(&format!("{name}/{name}.ino"), arduino::main(&name), Whose::Yours);
            add(&format!("{name}/sketch.yaml"), arduino::project(plan), Whose::Around);
        }
        Language::MicroPython => {
            add("pins.py", python::pins(plan, name), Whose::Schematic);
            add("main.py", python::main(name), Whose::Yours);
        }
        Language::Rust => {
            add("src/pins.rs", rust::pins(plan, name), Whose::Schematic);
            add("src/main.rs", rust::main(plan, name), Whose::Yours);
            for (at, text) in rust::around(plan, name) {
                add(at, text, Whose::Around);
            }
        }
        Language::Zephyr => {
            add("app.overlay", zephyr::overlay(plan, name), Whose::Schematic);
            add("board.conf", zephyr::drivers(plan), Whose::Schematic);
        }
    }
    add("README.md", readme(plan, name, language), Whose::Schematic);
    out
}

/// Writes them into a folder of their own below this one, and says what became of each.
pub fn write(folder: &Path, plan: &Plan, name: &str, language: Language) -> std::io::Result<Vec<(PathBuf, Came)>> {
    let folder = folder.join(language.folder());
    let mut out = Vec::new();
    for f in files(plan, name, language) {
        let path = f.at.split('/').fold(folder.clone(), |p, part| p.join(part));
        let old = match std::fs::read(&path) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let came = match old {
            None => Came::New,
            Some(old) if old.replace('\r', "") == f.text => Came::Same,
            Some(_) if f.whose == Whose::Yours => Came::Kept,
            Some(old) if is_untouched(&old) => Came::Renewed,
            Some(_) if f.whose == Whose::Around => Came::Old,
            Some(_) => {
                let aside = free_name(&path);
                std::fs::rename(&path, &aside)?;
                Came::Aside(aside)
            }
        };
        if matches!(came, Came::New | Came::Renewed | Came::Aside(_)) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, &f.text)?;
        }
        out.push((path, came));
    }
    Ok(out)
}

/// `pins.old.h` beside `pins.h`, or with a number if that is there already.
fn free_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let end = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let names = std::iter::once(format!("{stem}.old{end}")).chain((2..).map(|n| format!("{stem}.old{n}{end}")));
    names.map(|n| path.with_file_name(n)).find(|p| !p.exists()).unwrap_or_default()
}

/// What a pin does, in two or three words.
pub fn does(job: &Job) -> String {
    match job {
        Job::Light { .. } => "lamp".to_owned(),
        Job::Button { .. } => "button".to_owned(),
        Job::Output { .. } => "output".to_owned(),
        Job::Input { .. } => "input".to_owned(),
        Job::Voltage { .. } => "measures a voltage".to_owned(),
        Job::Pixels { count: 1, .. } => "colour lamp".to_owned(),
        Job::Pixels { count, .. } => format!("{count} colour lamps"),
        Job::Line => "line of a bus".to_owned(),
        Job::Free => "free".to_owned(),
    }
}

/// What to do with the files, step by step.
pub fn steps(plan: &Plan, name: &str, language: Language) -> Vec<String> {
    let family = plan.brain.family;
    let mut out = Vec::new();
    match language {
        Language::Arduino => {
            let name = tidy(name);
            let (board, index) = arduino::board(plan);
            out.push(format!("Open `{name}/{name}.ino` in the Arduino IDE."));
            if let Some(index) = index {
                out.push(format!("In File, Preferences, add this address for more boards: {index}"));
            }
            out.push(format!("Choose the board that is `{board}`, then Upload. On the command line: `arduino-cli compile --profile board --upload -p PORT {name}`"));
            if arduino::needs_pixels(plan) {
                out.push("For the colour lamps, install the library Adafruit NeoPixel in the Library Manager.".to_owned());
            }
        }
        Language::MicroPython => {
            let kind = python::build(plan).unwrap_or_default();
            out.push(format!("Put MicroPython onto the board once: https://micropython.org/download/{kind}/"));
            out.push("Copy both files: `mpremote cp pins.py main.py : + reset`. In Thonny: open them, and save them onto the board.".to_owned());
        }
        Language::Rust => {
            let target = rust::target(plan);
            if target.starts_with("xtensa") {
                out.push("Install the compiler for this processor once: `cargo install espup`, then `espup install`.".to_owned());
            } else {
                out.push(format!("Add the processor to the compiler once: `rustup target add {target}`"));
            }
            out.push(match family {
                Family::Rp { .. } => "Hold BOOTSEL while you plug the board in. `picotool` puts the program onto it.".to_owned(),
                Family::Esp(_) => "`cargo install espflash` once. It puts the program onto the board.".to_owned(),
                _ => "Install probe-rs once (https://probe.rs). It puts the program onto the board with a debug probe.".to_owned(),
            });
            out.push("`cargo run --release` builds it, puts it onto the board and shows what it says.".to_owned());
        }
        Language::Zephyr => {
            let board = zephyr::board(plan).unwrap_or("BOARD");
            out.push(format!("In your workspace of Zephyr: `west build -b {board} YOUR_PROGRAM -- -DEXTRA_DTC_OVERLAY_FILE=$PWD/app.overlay -DEXTRA_CONF_FILE=$PWD/board.conf`"));
            out.push("Try it with the examples `basic/blinky` and `basic/button`: they use the first lamp and the first button here.".to_owned());
            out.push("`west flash` puts it onto the board.".to_owned());
        }
    }
    out
}

fn readme(plan: &Plan, name: &str, language: Language) -> String {
    let brain = &plan.brain;
    let mut out = format!("# {name}: {} on {} ({})\n\n", language.name(), brain.reference, brain.name);
    out.push_str("Falkonda makes this file, and the one with the pins, anew when the schematic changes. What you write into the others stays.\n\n");
    for (k, s) in steps(plan, name, language).iter().enumerate() {
        out.push_str(&format!("{}. {s}\n", k + 1));
    }
    out.push_str("\n| Name | Pin | Pad | What it does | Connected to |\n| --- | --- | --- | --- | --- |\n");
    for u in &plan.uses {
        out.push_str(&format!("| {} | {} | {} | {} | {} |\n", u.name, brain.call(u.pin), u.number, does(&u.job), u.to.replace('|', "/")));
    }
    if !plan.devices.is_empty() {
        out.push_str("\n| Part | Address |\n| --- | --- |\n");
        for d in &plan.devices {
            let address = d.address.map_or_else(|| "chosen by its own pin".to_owned(), |a| format!("0x{a:02X}"));
            out.push_str(&format!("| {} {} | {address} |\n", d.reference, d.value));
        }
    }
    if !plan.troubles.is_empty() {
        out.push_str("\n## Not written, as it can't work so\n\n");
        for t in &plan.troubles {
            out.push_str(&format!("- {}: {}\n", t.at, t.text));
        }
    }
    out.push('\n');
    out
}
