//! Hands at random: clicks, types and drags in the app for as long as one wants, and writes down the
//! shortest way to each crash, hang or wrong file.
//!
//! `hands [--minutes M] [--steps N] [--seed S] [--at-once J] [--out FOLDER] BOARD...`
//! `hands --one BOARD SEED STEPS [--only I,J,...] [--loud]` does one row of steps again.
//! `hands --untried FOLDER` lists what no row that wrote into that folder has pressed yet.
//! `hands --huge PARTS FILE` writes a board with that many parts and twenty times as many tracks.
//! `hands --long CHANGES BOARD...` opens all boards at once, changes each that often, takes all back and does it again.
//!
//! Each row runs in a process and a copy of the project of its own, so nothing that breaks there ends the
//! search, and nothing is written into the project itself. After every few steps the design is looked at:
//! what it knows of its parts, tracks and so on must be what a program would read from the file, taking
//! everything back must give the file from before byte by byte, and doing it again the present one.

mod huge;
mod long;
mod look;
mod shorten;
mod steps;
mod untried;

use look::Watch;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

pub type Failure = Box<dyn std::error::Error + Send + Sync>;

/// A step that takes longer than this is a hang.
const HANG: Duration = Duration::from_secs(60);

/// One row of steps.
#[derive(Clone, Debug)]
pub struct Row {
    pub board: PathBuf,
    pub seed: u64,
    pub steps: usize,
    /// Only these of them.
    pub only: Option<Vec<usize>>,
}

/// What became of a row.
#[derive(Clone, Default, Debug)]
pub struct End {
    /// What broke, in the same words each time. Empty if nothing did.
    pub kind: String,
    /// More about it.
    pub words: String,
    /// The steps that were done, in words.
    pub done: Vec<String>,
    /// The slowest steps: milliseconds and what it was.
    pub slow: Vec<(u64, String)>,
    /// What was pressed: the names of commands and the numbers of buttons.
    pub used: BTreeSet<String>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, Failure> {
    if args.first().is_some_and(|a| a == "--one") {
        return one(&args[1..]);
    }
    if let [flag, parts, file] = args && flag == "--huge" {
        huge::write(parts.parse()?, Path::new(file))?;
        return Ok(ExitCode::SUCCESS);
    }
    if let [flag, changes, boards @ ..] = args && flag == "--long" {
        let boards: Vec<PathBuf> = boards.iter().map(PathBuf::from).collect();
        return long::run(changes.parse()?, &boards);
    }
    if let [flag, folder] = args && flag == "--untried" {
        return untried::list(Path::new(folder));
    }
    let (mut minutes, mut steps, mut seed, mut at_once) = (1.0, 200usize, 1u64, 2usize);
    let (mut out, mut boards) = (PathBuf::from("hands-found"), Vec::new());
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut next = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--minutes" => minutes = next()?.parse::<f64>()?,
            "--steps" => steps = next()?.parse()?,
            "--seed" => seed = next()?.parse()?,
            "--at-once" => at_once = next()?.parse()?,
            "--out" => out = next()?.into(),
            _ if std::path::Path::new(a).is_file() => boards.push(PathBuf::from(a)),
            _ => return Err(format!("there is no file {a}").into()),
        }
    }
    if boards.is_empty() {
        return Err("usage: hands [--minutes M] [--steps N] [--seed S] [--at-once J] [--out FOLDER] BOARD...".into());
    }
    std::fs::create_dir_all(&out)?;
    let until = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    let (next, rows, moves) = (AtomicU64::new(seed), AtomicU64::new(0), AtomicU64::new(0));
    let found: Mutex<BTreeMap<String, usize>> = Mutex::default();
    let slow: Mutex<BTreeMap<String, (u64, String)>> = Mutex::default();
    let used: Mutex<BTreeSet<String>> = Mutex::new(untried::read(&out));
    std::thread::scope(|s| {
        for _ in 0..at_once {
            s.spawn(|| {
                while Instant::now() < until {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    let board = boards[seed as usize % boards.len()].clone();
                    let row = Row { board, seed, steps, only: None };
                    let end = child(&row);
                    rows.fetch_add(1, Ordering::Relaxed);
                    moves.fetch_add(end.done.len() as u64, Ordering::Relaxed);
                    used.lock().unwrap().extend(end.used.iter().cloned());
                    for (ms, what) in &end.slow {
                        let mut slow = slow.lock().unwrap();
                        let most = slow.entry(what.split_once(' ').map_or("", |w| w.1).split('(').next().unwrap_or("").to_owned()).or_default();
                        if most.0 < *ms {
                            *most = (*ms, format!("{} {seed}: {what}", row.board.display()));
                        }
                    }
                    if end.kind.is_empty() {
                        continue;
                    }
                    let is_new = {
                        let mut found = found.lock().unwrap();
                        let n = found.entry(end.kind.clone()).or_default();
                        *n += 1;
                        *n == 1
                    };
                    if !is_new {
                        continue;
                    }
                    println!("seed {seed} on {}: {}", row.board.display(), end.kind);
                    let (short, end) = shorten::shorten(&row, end);
                    let name: String = end.kind.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).take(80).collect();
                    let text = told(&short, &end);
                    println!("{text}");
                    let _ = std::fs::write(out.join(format!("{name}.txt")), text);
                }
            });
        }
    });
    let found = found.into_inner()?;
    untried::write(&out, &used.into_inner()?)?;
    println!("{} rows, {} steps, {} kinds of faults", rows.into_inner(), moves.into_inner(), found.len());
    for (kind, n) in &found {
        println!("{n:5}  {kind}");
    }
    let mut slow: Vec<(String, (u64, String))> = slow.into_inner()?.into_iter().collect();
    slow.sort_by_key(|s| std::cmp::Reverse(s.1.0));
    println!("The slowest steps:");
    for (_, (ms, what)) in slow.iter().take(15) {
        println!("{ms:6} ms  {what}");
    }
    Ok(if found.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// A step without its numbers.
fn kind_of(what: &str) -> String {
    what.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect::<String>().split(" at ").next().unwrap_or("").to_owned()
}

fn told(row: &Row, end: &End) -> String {
    let only = row.only.as_ref().map_or(String::new(), |o| {
        let all: Vec<String> = o.iter().map(usize::to_string).collect();
        format!(" --only {}", all.join(","))
    });
    let mut text = format!("{}\n{}\n\n", end.kind, end.words);
    text += &format!("hands --one {:?} {} {}{only}\n\n", row.board, row.seed, row.steps);
    for d in &end.done {
        text += &format!("  {d}\n");
    }
    text
}

static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// Does a row in a process of its own and a copy of the project.
pub fn child(row: &Row) -> End {
    let n = FOLDERS.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("hands-{}-{n}", std::process::id()));
    let end = child_in(row, &folder).unwrap_or_else(|e| End { kind: format!("could not run: {e}"), ..End::default() });
    let _ = std::fs::remove_dir_all(&folder);
    end
}

fn child_in(row: &Row, folder: &Path) -> Result<End, Failure> {
    let design = folder.join("design");
    std::fs::create_dir_all(&design)?;
    let from = row.board.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    copy(from, &design, 0)?;
    let board = design.join(row.board.file_name().ok_or("no name")?);
    let mut c = Command::new(std::env::current_exe()?);
    c.arg("--one").arg(&board).arg(row.seed.to_string()).arg(row.steps.to_string());
    if let Some(only) = &row.only {
        c.arg("--only").arg(only.iter().map(usize::to_string).collect::<Vec<_>>().join(","));
    }
    // Nothing of the person at this computer, and no net.
    for (name, at) in [("XDG_STATE_HOME", "state"), ("XDG_DATA_HOME", "data"), ("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"), ("HOME", "home")] {
        c.env(name, folder.join(at));
        std::fs::create_dir_all(folder.join(at))?;
    }
    for name in ["HTTPS_PROXY", "HTTP_PROXY", "https_proxy", "http_proxy", "ALL_PROXY"] {
        c.env(name, "http://127.0.0.1:9");
    }
    let mut p = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (send, lines) = mpsc::channel();
    let out = BufReader::new(p.stdout.take().ok_or("no output")?);
    std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|l| send.send(l)));
    let err = BufReader::new(p.stderr.take().ok_or("no output")?);
    let said = std::thread::spawn(move || err.lines().map_while(Result::ok).take(2000).collect::<Vec<_>>());
    let mut end = End::default();
    loop {
        match lines.recv_timeout(HANG) {
            Ok(line) => match line.split_once('\t') {
                Some(("step", what)) => end.done.push(what.to_owned()),
                Some(("slow", what)) => {
                    let (ms, what) = what.split_once('\t').unwrap_or(("0", what));
                    end.slow.push((ms.parse().unwrap_or(0), what.to_owned()));
                }
                Some(("used", what)) => drop(end.used.insert(what.to_owned())),
                Some(("wrong", what)) => {
                    let (kind, words) = what.split_once('\t').unwrap_or((what, ""));
                    if end.kind.is_empty() {
                        (end.kind, end.words) = (kind.to_owned(), words.replace("\\n", "\n"));
                    }
                }
                _ => {}
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = p.kill();
                let _ = p.wait();
                let last = end.done.last().map_or("the start", String::as_str);
                end.kind = format!("hangs: {}", kind_of(last.split_once(' ').map_or(last, |l| l.1)));
                return Ok(end);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = p.wait()?;
    if !status.success() && end.kind.is_empty() {
        let said = said.join().unwrap_or_default();
        let at = said.iter().position(|l| l.contains("panicked at") || l.contains("overflowed its stack"));
        let words = at.map_or(&said[said.len().saturating_sub(5)..], |i| &said[i..(i + 3).min(said.len())]);
        let place = at.map_or("", |i| said[i].split("panicked at ").nth(1).unwrap_or(&said[i]));
        end.kind = format!("crash: {status} {}", place.trim_end_matches(':'));
        // With RUST_BACKTRACE=1 also the way there, as far as it goes through our own code.
        let way = said.iter().skip(at.unwrap_or(said.len())).filter(|l| l.contains(" at ") && l.contains("crates/")).take(12);
        end.words = words.iter().chain(way).cloned().collect::<Vec<_>>().join("\n");
    }
    Ok(end)
}

/// The project alone: what lies beside the board, and small folders of it.
fn copy(from: &Path, to: &Path, depth: usize) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let (path, Ok(kind)) = (e.path(), e.metadata()) else { continue };
        let name = e.file_name();
        if kind.is_dir() && depth < 2 && !name.to_string_lossy().starts_with('.') {
            copy(&path, &to.join(&name), depth + 1)?;
        } else if kind.is_file() {
            let ending = path.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
            let is_part = ["kicad_sch", "kicad_pcb", "kicad_pro", "kicad_dru", "kicad_sym", "kicad_mod", "sch", "pro", "lib", "kicad_wks"];
            if is_part.contains(&ending.as_str()) || name.to_string_lossy().ends_with("lib-table") {
                std::fs::copy(&path, to.join(&name))?;
            }
        }
    }
    Ok(())
}

fn one(args: &[String]) -> Result<ExitCode, Failure> {
    let [board, seed, steps, rest @ ..] = args else {
        return Err("usage: hands --one BOARD SEED STEPS [--only I,J,...]".into());
    };
    let (seed, steps): (u64, usize) = (seed.parse()?, steps.parse()?);
    let only: Option<Vec<usize>> = match rest.iter().position(|r| r == "--only") {
        Some(i) => Some(rest.get(i + 1).ok_or("--only needs steps")?.split(',').filter_map(|n| n.parse().ok()).collect()),
        None => None,
    };
    let out = std::io::stdout();
    let tell = |line: String| {
        let mut out = out.lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    };
    let mut hand = steps::Hand::new(Path::new(board), seed)?;
    let mut watch = Watch::new(&hand.app);
    if let Some((kind, words)) = watch.look(&hand.app, true) {
        tell(format!("wrong\tat the start, {kind}\t{}", words.replace('\n', "\\n")));
        return Ok(ExitCode::SUCCESS);
    }
    let all: Vec<usize> = only.unwrap_or_else(|| (0..steps).collect());
    for (n, &i) in all.iter().enumerate() {
        let step = hand.step(i);
        tell(format!("step\t{i} {step}"));
        hand.does(&step);
        let took = hand.slowest;
        if took > Duration::from_millis(100) {
            tell(format!("slow\t{}\t{i} {step}", took.as_millis()));
        }
        let wrong = watch.look(&hand.app, n % 10 == 9 || n + 1 == all.len());
        if let Some((kind, words)) = wrong {
            tell(format!("wrong\t{kind}\t{}", words.replace('\n', "\\n")));
            return Ok(ExitCode::SUCCESS);
        }
    }
    if let Some((kind, words)) = hand.ends(&mut watch) {
        tell(format!("wrong\t{kind}\t{}", words.replace('\n', "\\n")));
    }
    Ok(ExitCode::SUCCESS)
}
