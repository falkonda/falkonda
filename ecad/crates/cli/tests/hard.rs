//! Every command with files that are broken, empty, gone or absurd, and with words that make no sense.
//! It may refuse, in words. It never crashes, hangs or says nothing.
//!
//! `ECAD_HARD=1` tries many more words with each file (minutes). `ECAD_HARD=drc` does so for one command.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Those that ask the internet, open a window or wait for another program.
const NOT_HERE: [&str; 5] = ["upgrade", "serve", "show", "help", "skill"];
const LONGEST: Duration = Duration::from_secs(30);

/// All there are, as `lib.rs` lists them.
fn commands() -> Vec<String> {
    let list = include_str!("../src/lib.rs").split_once("match args.as_slice()").unwrap().1;
    let mut all: Vec<String> = list
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("[\"")?.split_once('"'))
        .map(|(name, _)| name.to_owned())
        .filter(|n| !NOT_HERE.contains(&n.as_str()))
        .collect();
    all.dedup();
    assert!(all.len() > 80, "{all:?}");
    all
}

fn files(at: &Path) -> Vec<PathBuf> {
    let good = std::fs::read_to_string("../app/courses/blinker.kicad_pcb").unwrap();
    let half = |t: &str| t[..(0..=t.len() / 2).rev().find(|i| t.is_char_boundary(*i)).unwrap()].to_owned();
    let head = "(kicad_pcb (version 20240108) (generator \"x\") (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))";
    let part = |inside: &str| format!("{head} (net 0 \"\") (net 1 \"A\") {inside})");
    let boards: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("bytes", (0..4000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()),
        ("half", half(&good).into_bytes()),
        ("nothing", b"(kicad_pcb)".to_vec()),
        ("bare", part("").into_bytes()),
        ("other", b"(kicad_sch (version 20231120) (generator \"x\") (uuid \"a\") (paper \"A4\"))".to_vec()),
        ("words", b"This is no board at all.\n".to_vec()),
        ("deep", ["(kicad_pcb ".to_owned(), "(a ".repeat(200_000), ")".repeat(200_001)].concat().into_bytes()),
        ("huge", part("(gr_rect (start -1e300 0) (end 1e300 1e18) (layer \"Edge.Cuts\")) (segment (start 9999999 -9999999) (end nan inf) (width -3) (layer \"F.Cu\") (net 1)) (via (at 1e12 0) (size -1) (drill 9e9) (layers \"F.Cu\" \"B.Cu\") (net 77))").into_bytes()),
        ("odd", part("(gr_line (start 0 0) (end 0 0) (layer \"Edge.Cuts\")) (footprint \"\" (layer \"F.Cu\") (at 0 0) (pad \"1\" smd rect (at 0 0) (size 0 0) (layers \"F.Cu\") (net 1)) (pad \"1\" thru_hole circle (at 0 0) (size 1 1) (drill 5) (layers \"*.Cu\") (net 1))) (zone (net 1) (layer \"F.Cu\") (polygon (pts))) (segment (start 0 0) (end 0 0) (width 0) (layer \"Nowhere\") (net 1))").into_bytes()),
    ];
    let mut all: Vec<PathBuf> = Vec::new();
    for (name, text) in &boards {
        for kind in ["kicad_pcb", "kicad_sch"] {
            let file = at.join(format!("{name}.{kind}"));
            std::fs::write(&file, text).unwrap();
            all.push(file);
        }
    }
    let page = std::fs::read_to_string("../app/courses/blinker.kicad_sch").unwrap_or_default();
    std::fs::write(at.join("half.kicad_sch"), half(&page)).unwrap();
    std::fs::create_dir_all(at.join("folder.kicad_pcb")).unwrap();
    all.extend(["gone.kicad_pcb", "gone.kicad_sch", "folder.kicad_pcb", "no-folder/x.kicad_pcb"].map(|n| at.join(n)));
    all
}

/// What stands after the file. `%` is the same file, `@` a place to write to.
const FEW: [&str; 4] = ["", "@", "--zzz", "% -o @"];
const MANY: [&str; 16] = [
    "%", "@ --json", "--json", "-o", "-o /", "-1", "nan nan", "1e999 -1e999 0", "R1", "A B C D", "R1 R1 R1", "0 0 0 0 0", "\u{1F600} \u{0}", "--at 1e30,1e30", "% %",
    "F.Cu 0,0 1,1",
];

fn tries(words: &[String], home: &Path) -> Result<(), String> {
    // No absurd file may eat all memory of a computer.
    let mut program = Command::new(if cfg!(unix) { "sh" } else { env!("CARGO_BIN_EXE_ecad") });
    if cfg!(target_os = "linux") {
        program.args(["-c", "ulimit -v 5000000; exec \"$0\" \"$@\""]);
    } else if cfg!(unix) {
        program.args(["-c", "exec \"$0\" \"$@\""]);
    }
    if cfg!(unix) {
        program.arg(env!("CARGO_BIN_EXE_ecad"));
    }
    let mut child = program
        .args(words)
        .current_dir(home)
        .envs(["HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"].map(|n| (n, home)))
        .envs(["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "ALL_PROXY"].map(|n| (n, "http://127.0.0.1:9")))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let read = |mut from: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let _ = from.read_to_end(&mut all);
            String::from_utf8_lossy(&all).into_owned()
        })
    };
    let said = [read(Box::new(child.stdout.take().unwrap())), read(Box::new(child.stderr.take().unwrap()))];
    let begin = Instant::now();
    let status = loop {
        match child.try_wait().unwrap() {
            Some(s) => break s,
            None if begin.elapsed() > LONGEST => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("it hangs".to_owned());
            }
            None => std::thread::sleep(Duration::from_millis(3)),
        }
    };
    let [out, err] = said.map(|s| s.join().unwrap());
    if let Some(at) = err.find("panicked at") {
        return Err(err[at..].chars().take(200).collect::<String>().replace('\n', " "));
    }
    if err.contains("memory allocation of") {
        return Err("it wants more than 5 GB of memory".to_owned());
    }
    match status.code() {
        None => Err(format!("it was stopped: {status}")),
        Some(0) => Ok(()),
        Some(_) if out.trim().is_empty() && err.trim().is_empty() => Err("it fails and does not say why".to_owned()),
        Some(_) => Ok(()),
    }
}

#[test]
fn no_file_and_no_word_breaks_a_command() {
    let at = std::env::temp_dir().join(format!("ecad-hard-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let files = files(&at);
    let wish = std::env::var("ECAD_HARD").unwrap_or_default();
    let all: Vec<String> = commands().into_iter().filter(|c| ["", "1"].contains(&wish.as_str()) || *c == wish).collect();
    let words = FEW.iter().chain(MANY.iter().filter(|_| !wish.is_empty()));
    let mut jobs: Vec<Vec<String>> = all.iter().map(|c| vec![c.clone()]).collect();
    for name in &all {
        for file in &files {
            for after in words.clone() {
                let file = file.to_str().unwrap();
                let word = |w: &str| match w {
                    "%" => file.to_owned(),
                    // Each its own, as they run beside each other.
                    "@" => at.join(format!("out-{}.kicad_pcb", jobs.len())).to_str().unwrap().to_owned(),
                    // No program can be given this letter.
                    w => w.replace('\0', ""),
                };
                let line = [name.clone(), file.to_owned()].into_iter().chain(after.split_whitespace().map(word)).collect();
                jobs.push(line);
            }
        }
    }
    let (next, wrong) = (AtomicUsize::new(0), Mutex::new(BTreeMap::<String, (usize, String)>::new()));
    std::thread::scope(|s| {
        for i in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            let (next, wrong, jobs, home) = (&next, &wrong, &jobs, at.join(format!("home{i}")));
            std::fs::create_dir_all(&home).unwrap();
            s.spawn(move || {
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(e) = tries(job, &home) {
                        let key = if e.starts_with("panicked") { e } else { format!("{}: {e}", job[0]) };
                        eprintln!("{key}: ecad {}", job.join(" "));
                        wrong.lock().unwrap().entry(key).or_insert_with(|| (0, job.join(" "))).0 += 1;
                    }
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&at);
    let wrong = wrong.into_inner().unwrap();
    let list: Vec<String> = wrong.iter().map(|(what, (n, words))| format!("{n} × {what}\n    ecad {words}")).collect();
    assert!(wrong.is_empty(), "{} of {} runs:\n{}", wrong.values().map(|w| w.0).sum::<usize>(), jobs.len(), list.join("\n"));
}

/// `std::fs::write` empties the old file first. On a full disk that was the end of a board.
#[test]
fn no_command_leaves_half_a_file() {
    for entry in std::fs::read_dir("src").unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let is_ours = text.lines().take_while(|l| !l.contains("#[cfg(test)]")).all(|l| !l.contains("fs::write("));
        assert!(is_ours, "{} has to use ecad_save::write", path.display());
    }
}

#[test]
fn everything_stands_in_the_note() {
    let note = std::fs::read_to_string("../../docs/notes/hard-tests.md").unwrap();
    let list = note.split("### Commands").nth(1).unwrap();
    let new: Vec<_> = commands().into_iter().filter(|c| !list.contains(&format!("`{c}`"))).collect();
    assert!(new.is_empty(), "try {new:?} as docs/notes/hard-tests.md says, then add them there");
}
