//! Boards that others measured: works out our numbers for each value in `measured.tsv` of `ecad-bench` anew.
//!
//! `ecad-compare --measured FOLDER [--only KEY,KEY] [--write FILE] [--note FILE]` gets the boards of the list into the folder,
//! imports them with `ecad` (`ECAD` names it, the one beside this program by default) and prints all errors. `--write` puts our
//! numbers into the table, `--note` the table into the note.

use crate::probe::Failure;
use ecad_bench::trust::{self, Kind, Measured, Sure, TABLE, Tested};
use ecad_bench::{Bench, Settings, Work};
use ecad_board::{Board, Layer, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn ran(c: &mut Command) -> Result<(), Failure> {
    let out = c.output()?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_owned().into()) }
}

/// All files below a folder that end so.
fn ending(folder: &Path, end: &str, out: &mut Vec<PathBuf>) {
    let Ok(all) = fs::read_dir(folder) else { return };
    let mut all: Vec<PathBuf> = all.flatten().map(|e| e.path()).collect();
    all.sort();
    for path in all {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        // What a Mac leaves in archives.
        if name.starts_with("._") || name == "__macosx" {
            continue;
        }
        if path.is_dir() {
            ending(&path, end, out);
        } else if name.ends_with(end) {
            out.push(path);
        }
    }
}

/// The board of a KiCad project, fetched and imported if it isn't there yet.
fn fetch(b: &Tested, folder: &Path) -> Result<PathBuf, Failure> {
    let own = folder.join(b.key);
    let files = own.join("files");
    if !files.exists() {
        fs::create_dir_all(&own)?;
        let zip = own.join("files.zip");
        ran(Command::new("curl").args(["-sSfL", "-m", "120", "-o"]).arg(&zip).arg(b.link))?;
        ran(Command::new("unzip").arg("-qo").arg(&zip).arg("-d").arg(&files))?;
    }
    let first = |folder: &Path, end: &str| {
        let mut all = Vec::new();
        ending(folder, end, &mut all);
        all.into_iter().find(|p| b.file.is_empty() || p.ends_with(b.file) || end != ".kicad_pcb")
    };
    let made = own.join("made");
    if let Some(board) = first(&files, ".kicad_pcb").or_else(|| first(&made, ".kicad_pcb")) {
        return Ok(board);
    }
    let other = first(&files, ".brd").ok_or("there is no board in it")?;
    let program = match std::env::var_os("ECAD") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe()?.with_file_name("ecad"),
    };
    ran(Command::new(program).arg("import").arg(other).arg(&made).arg("--no-parts"))?;
    Ok(first(&made, ".kicad_pcb").ok_or("no board came out of its import")?)
}

/// What stands in the column `how`.
#[derive(Default)]
struct How<'a> {
    net: Option<&'a str>,
    volts: Option<f64>,
    without: Vec<&'a str>,
    is_most: bool,
    takes: Option<(&'a str, f64)>,
    gives: Option<(&'a str, f64)>,
    part: Option<&'a str>,
}

fn how(text: &str) -> Result<How<'_>, Failure> {
    let mut out = How::default();
    let pair = |w: &str| w.split_once('=').and_then(|(n, v)| Some((n.len(), v.parse().ok()?)));
    let mut words = text.split_whitespace();
    while let Some(word) = words.next() {
        let mut next = || words.next().ok_or_else(|| Failure::from(format!("`{text}` ends too early")));
        match word {
            "net" => out.net = Some(next()?),
            "volts" => out.volts = Some(next()?.parse()?),
            "without" => out.without = next()?.split(',').collect(),
            "most" => out.is_most = true,
            "in" | "out" => {
                let own = next()?;
                let (end, value) = pair(own).ok_or_else(|| Failure::from(format!("`{own}` should be NET=NUMBER")))?;
                *(if word == "in" { &mut out.takes } else { &mut out.gives }) = Some((&own[..end], value));
            }
            "part" => out.part = Some(next()?),
            other => return Err(format!("`{other}` isn't known").into()),
        }
    }
    Ok(out)
}

/// Our number for a value.
fn ours(board: &Board, path: &Path, v: &Measured) -> Result<f64, Failure> {
    let how = how(v.how)?;
    let mut board = board.clone();
    for name in &how.without {
        let part = board.footprints.iter_mut().find(|f| f.reference() == *name);
        part.ok_or_else(|| Failure::from(format!("there is no {name}")))?.attributes.push("dnp".to_owned());
    }
    let find = |name: &str| {
        let is_it = |n: &String| n == name || n.rsplit('/').next() == Some(name);
        board.nets.iter().position(is_it).map(|n| NetId(n as u32)).ok_or_else(|| Failure::from(format!("there is no net {name}")))
    };
    let design = ecad_bench::drawn_beside(&board, path);
    let roles = Roles::with_pins(&board, &Drawn::default(), &ecad_bench::all_pins(&board, design.as_ref()));
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let mut settings = Settings::default();
    let net = how.net.map(find).transpose()?;
    if let (Some(net), Some(volts)) = (net, how.volts) {
        settings.volts.push((net, volts));
    }
    if let Some((name, volts)) = how.takes {
        settings.volts.push((find(name)?, volts));
    }
    if let Some((name, amps)) = how.gives {
        settings.loads.push((find(name)?, amps));
    }
    let mut bench = Bench::new(&board, &roles, &intent, &settings);
    if let (None, Some(volts)) = (net, how.volts) {
        // The one that all comes in at.
        let main = bench.inputs.iter().find(|i| i.part.is_some()).or(bench.inputs.first()).map(|i| i.net).filter(|n| *n != NetId::NONE);
        if let Some(net) = main {
            settings.volts.push((net, volts));
            bench = Bench::new(&board, &roles, &intent, &settings);
        }
    }
    let work = if how.is_most { Work::Most } else { Work::Normal };
    let scale = match v.unit {
        "uA" => 1e6,
        "mA" | "mV" => 1e3,
        _ => 1.0,
    };
    let own = match v.kind {
        Kind::Asleep => {
            let own = bench.asleep()?.ok_or("nothing feeds it")?;
            if net.is_some_and(|n| n != own.net) {
                return Err(format!("it is fed by {} and not by {}", board.nets[own.net.0 as usize], how.net.unwrap_or_default()).into());
            }
            own.amps
        }
        Kind::Awake => {
            if let Some(net) = net {
                let mut battery = bench.battery_at(net);
                battery.volts = how.volts.unwrap_or(battery.volts);
                bench.runs_from(&battery);
            }
            let state = bench.run(work)?;
            bench.inputs.iter().map(|i| state.amps[i.element][0].abs()).sum()
        }
        Kind::Warmth => {
            let body = bench.warm_body().ok_or("this board has no size")?;
            let runs = bench.run_all(&body)?;
            let celsius = match how.part {
                Some(name) => {
                    let part = roles.parts.iter().position(|p| p.reference == name).ok_or("that part isn't there")?;
                    bench.hot(&runs).iter().find(|h| h.part as usize == part).ok_or("it stays cold")?.celsius
                }
                None => {
                    let sides = [Layer::F_CU, Layer::B_CU].map(|l| runs.warmth.warmest(&body, l));
                    sides.iter().flatten().map(|s| s.1).fold(settings.around, f64::max)
                }
            };
            celsius - settings.around
        }
        _ => return Err("this kind has to be worked out by a test".into()),
    };
    Ok(own * scale)
}

/// Three digits are more than anybody knows.
fn three(v: f64) -> String {
    let digits = (2 - v.abs().max(1e-9).log10().floor() as i32).clamp(0, 4) as usize;
    let text = format!("{v:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}

pub fn run(folder: &Path, only: &[String], write: Option<&Path>, note: Option<&Path>) -> Result<ExitCode, Failure> {
    let mut found: Vec<Option<f64>> = Vec::new();
    let mut boards: BTreeMap<&str, Result<(Board, PathBuf), String>> = BTreeMap::new();
    let mut failed = 0;
    for v in &TABLE.values {
        let is_wanted = only.is_empty() || only.iter().any(|o| o == v.board || o == trust::named(v.kind).0);
        if v.how.starts_with("by ") || !is_wanted {
            found.push(v.ours);
            continue;
        }
        let own = TABLE.boards.iter().find(|b| b.key == v.board).ok_or("a board is missing")?;
        let board = boards.entry(v.board).or_insert_with(|| {
            let get = || -> Result<(Board, PathBuf), Failure> {
                let path = fetch(own, folder)?;
                Ok((ecad_bench::filled(Board::open(&path)?)?, path))
            };
            get().map_err(|e| e.to_string())
        });
        let own = match board {
            Ok((board, path)) => ours(board, path, v).map_err(|e| e.to_string()),
            Err(e) => Err(e.clone()),
        };
        match own {
            Ok(own) => {
                let now = Measured { ours: Some(own), ..v.clone() };
                let error = now.error().unwrap_or(1.0);
                let mark = if error > 2.0 { "  <<<" } else { "" };
                println!("{:9} {:10} {:42} measured {:>6}  ours {:>6} {}{mark}", trust::named(v.kind).0, v.board, v.how, three(v.was), three(own), v.unit);
                found.push(Some(own));
            }
            Err(e) => {
                failed += 1;
                println!("{:9} {:10} {:42} {e}", trust::named(v.kind).0, v.board, v.how);
                found.push(v.ours);
            }
        }
    }
    if let Some(path) = write {
        let old = fs::read_to_string(path)?;
        let mut out = String::new();
        let mut found = found.iter();
        for line in old.lines() {
            let mut words: Vec<String> = line.split('\t').map(str::to_owned).collect();
            if words.len() == 9 && !line.starts_with('#')
                && let Some(Some(own)) = found.next()
            {
                words[4] = three(*own);
            }
            let _ = writeln!(out, "{}", words.join("\t"));
        }
        fs::write(path, out)?;
        println!("Our numbers are in {}. Build again before anything reads them.", path.display());
    }
    if let Some(path) = note {
        put(path)?;
    }
    Ok(if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Between these two lines of the note stands what this program writes.
const FROM: &str = "<!-- from here on by `ecad-compare --measured` -->";
const TO: &str = "<!-- to here -->";

fn put(path: &Path) -> Result<(), Failure> {
    let old = fs::read_to_string(path)?;
    let (before, rest) = old.split_once(FROM).ok_or("the note has no place for the table")?;
    let (_, after) = rest.split_once(TO).ok_or("the note has no end of the table")?;
    fs::write(path, format!("{before}{FROM}\n\n{}\n{TO}{after}", tables()))?;
    Ok(())
}

fn tables() -> String {
    let mut out = String::from("| | How far off |\n| --- | --- |\n");
    for kind in trust::kinds() {
        let says = trust::usual(kind).map_or_else(|| "never compared with a real board".to_owned(), |u| u.says());
        let _ = writeln!(out, "| {} | {says} |", trust::named(kind).1);
    }
    out += "\nAll values. How sure: *good* where the board and what it did are told, *fair* where something had to be taken for granted, *rough* where it was rounded or read off a picture.\n";
    for kind in trust::kinds() {
        let own: Vec<&Measured> = TABLE.values.iter().filter(|v| v.kind == kind).collect();
        if own.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n**{}**\n\n| Board | When | Measured | Ours | Off | How sure | Source |\n| --- | --- | --- | --- | --- | --- | --- |", trust::named(kind).1);
        for v in own {
            let b = TABLE.boards.iter().find(|b| b.key == v.board);
            let name = b.map_or(String::new(), |b| match b.link {
                "" => format!("{} {}", b.maker, b.name),
                link => format!("[{} {}]({})", b.maker, b.name, link.replace(' ', "%20")),
            });
            let off = match (v.ours, v.error()) {
                (Some(o), Some(_)) if v.unit.starts_with("dBu") => format!("{:+.1} dB", o - v.was),
                (Some(o), Some(e)) if e < 2.0 => format!("{:+.0} %", 100.0 * (o / v.was - 1.0)),
                (Some(o), Some(e)) => format!("{e:.1} times too {}", if o < v.was { "low" } else { "high" }),
                _ => String::new(),
            };
            let when = match (v.how, v.remark) {
                (how, "") => how.to_owned(),
                (how, remark) if how.is_empty() => remark.to_owned(),
                (how, remark) => format!("{how}. {remark}"),
            };
            let sure = match v.sure {
                Sure::Good => "good",
                Sure::Fair => "fair",
                Sure::Rough => "rough",
            };
            let source = if v.source.is_empty() { String::new() } else { format!("[there]({})", v.source) };
            let _ = writeln!(out, "| {name} | {when} | {} {} | {} | {off} | {sure} | {source} |", three(v.was), v.unit, v.ours.map_or("-".to_owned(), three));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_has_the_table_of_today() {
        let note = include_str!("../../../docs/notes/measured-boards.md");
        assert!(note.contains(&tables()), "run `ecad-compare --measured FOLDER --note docs/notes/measured-boards.md`");
    }

    #[test]
    fn every_line_is_understood() {
        for v in TABLE.values.iter().filter(|v| !v.how.starts_with("by ")) {
            assert!(how(v.how).is_ok(), "{}", v.how);
        }
        let own = how("net VBAT volts 3.8 without R1,R2 most").unwrap();
        assert!(own.is_most && own.net == Some("VBAT") && own.volts == Some(3.8) && own.without == ["R1", "R2"]);
        assert_eq!(how("in VIN=5 out +3.3V=0.5").unwrap().gives, Some(("+3.3V", 0.5)));
        assert!(how("volts").is_err() && how("loud").is_err());
    }
}
