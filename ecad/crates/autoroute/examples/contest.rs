//! Lets several routers lay the same boards, one at a time, on the same cores and with the same limit, and lets
//! KiCad judge all of them alike.
//!
//! `contest run FOLDER ROUTER BOARD...` adds lines to `FOLDER/ROUTER.tsv`. Each BOARD is a board without tracks,
//! with its project beside it, and for Freerouting its `.dsn`. ROUTER is `ours`, `finished` (the board as people
//! laid it, `NAME.finished`), or any other name with `JAR` set to a Freerouting. What is there already stays.
//! `contest table FOLDER ROUTER... [-- NAME...]` compares them, on some boards only if names follow.
//!
//! Environment: `KICAD_CLI`, `ECAD` and `AGAINST` (this example's sister) as programs, `CORES` (`0-2`), `SECONDS`,
//! `TRIES`, `JAVA`, `PASSES`, `OPTIONS` (more words for the router).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn told(name: &str, or: &str) -> String {
    std::env::var(name).unwrap_or(or.to_owned())
}

/// Runs a program on the chosen cores and stops it when its time is over. `None` if that was needed.
fn timed(words: &[String], cores: &str, most: Duration, log: &Path) -> Option<(bool, f64)> {
    let file = std::fs::File::create(log).unwrap();
    let start = Instant::now();
    let mut child = Command::new("taskset").args(["-c", cores]).args(words)
        .stdout(file.try_clone().unwrap()).stderr(file).stdin(Stdio::null()).spawn().unwrap();
    loop {
        if let Some(end) = child.try_wait().unwrap() {
            return Some((end.success(), start.elapsed().as_secs_f64()));
        }
        if start.elapsed() > most {
            // `taskset` becomes the program, so this ends the router itself.
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What KiCad says about a board: connections that are open, and faults, which every router is blamed for alike.
struct Verdict {
    open: usize,
    faults: BTreeMap<String, usize>,
}

fn judge(board: &Path) -> Option<Verdict> {
    let report = board.with_extension("json");
    let _ = std::fs::remove_file(&report);
    Command::new(told("KICAD_CLI", "kicad-cli"))
        .args(["pcb", "drc", "--format", "json", "--severity-error", "--all-track-errors", "-o"]).arg(&report).arg(board)
        .output().ok()?;
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&report).ok()?).ok()?;
    let mut faults = BTreeMap::new();
    for v in json["violations"].as_array()? {
        *faults.entry(v["type"].as_str()?.to_owned()).or_default() += 1;
    }
    Some(Verdict { open: json["unconnected_items"].as_array()?.len(), faults })
}

/// Millimetres of track, and vias.
fn sizes(board: &Path) -> (f64, usize) {
    let board = ecad_board::Board::open(board).unwrap();
    (board.tracks.iter().map(|t| t.start.distance(t.end)).sum::<f64>() / 1e6, board.vias.len())
}

fn copy_project(from: &Path, to: &Path) {
    for ext in ["kicad_pro", "kicad_dru"] {
        let _ = std::fs::copy(from.with_extension(ext), to.with_extension(ext));
    }
}

fn run(folder: &Path, router: &str, boards: &[String]) {
    let work = folder.join(router);
    std::fs::create_dir_all(&work).unwrap();
    let list = folder.join(format!("{router}.tsv"));
    let done: BTreeSet<(String, String)> = lines(&list).iter().map(|l| (l[0].clone(), l[1].clone())).collect();
    let mut list = std::fs::OpenOptions::new().create(true).append(true).open(list).unwrap();
    let (cores, seconds) = (told("CORES", "0-2"), told("SECONDS", "300").parse::<u64>().unwrap());
    let tries: usize = if ["ours", "finished"].contains(&router) { 1 } else { told("TRIES", "5").parse().unwrap() };
    let count = Command::new("taskset").args(["-c", &cores, "nproc"]).output().unwrap().stdout;
    let count = String::from_utf8(count).unwrap().trim().to_owned();
    for board in boards.iter().map(PathBuf::from) {
        assert!(board.exists(), "{} is not there", board.display());
        let name = board.file_stem().unwrap().to_string_lossy().into_owned();
        for t in 1..=tries {
            if done.contains(&(name.clone(), t.to_string())) {
                continue;
            }
            let out = work.join(format!("{name}.{t}.kicad_pcb"));
            let _ = std::fs::remove_file(&out);
            copy_project(&board, &out);
            let log = out.with_extension("log");
            let text = |p: &Path| p.to_string_lossy().into_owned();
            // Ours stops by itself and keeps what it has. It gets a little longer to write that down.
            let most = Duration::from_secs(seconds);
            let ran = match router {
                "ours" => {
                    let mut words: Vec<String> = [&told("ECAD", "ecad"), "route", &text(&board), "-o", &text(&out), "--cores", &count, "--seconds", &seconds.to_string()].map(str::to_owned).into();
                    words.extend(told("OPTIONS", "").split_whitespace().map(str::to_owned));
                    timed(&words, &cores, most + Duration::from_secs(60), &log)
                }
                "finished" => std::fs::copy(board.with_extension("finished"), &out).ok().map(|_| (true, 0.0)),
                _ => {
                    let session = out.with_extension("ses");
                    let _ = std::fs::remove_file(&session);
                    let mut words: Vec<String> = [&told("JAVA", "java"), "-Djava.awt.headless=true", "-Xmx4g", "-jar", &told("JAR", ""), "-de", &text(&board.with_extension("dsn")), "-do", &text(&session), "-mp", &told("PASSES", "10")].map(str::to_owned).into();
                    words.extend(told("OPTIONS", "").split_whitespace().map(str::to_owned));
                    let ran = timed(&words, &cores, most, &log);
                    let add = Command::new(told("AGAINST", "against")).arg("add").args([&board, &session, &out]).output().unwrap();
                    if !add.status.success() {
                        eprintln!("{name}, try {t}: {}", String::from_utf8_lossy(&add.stderr).lines().take(3).collect::<Vec<_>>().join(" "));
                    }
                    ran
                }
            };
            let state = match ran {
                None => "stopped",
                Some((false, _)) => "failed",
                Some(_) => "ran",
            };
            let took = ran.map_or(seconds as f64, |r| r.1);
            // Whoever leaves no board has left all of it open.
            let is_there = out.exists();
            if !is_there {
                std::fs::copy(&board, &out).unwrap();
            }
            let Some(found) = judge(&out) else {
                eprintln!("{name}, try {t}: KiCad can't check it");
                continue;
            };
            let (length, vias) = sizes(&out);
            let faults: Vec<String> = found.faults.iter().map(|(k, n)| format!("{k}:{n}")).collect();
            let sum: usize = found.faults.values().sum();
            let line = format!("{name}\t{t}\t{}\t{took:.2}\t{}\t{sum}\t{length:.1}\t{vias}\t{}", if is_there { state } else { "nothing" }, found.open, faults.join(","));
            println!("{line}");
            writeln!(list, "{line}").unwrap();
        }
    }
}

fn lines(list: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(list).unwrap_or_default();
    text.lines().map(|l| l.split('\t').map(str::to_owned).collect()).collect()
}

/// One try: seconds, open, faults, millimetres, vias.
type Try = [f64; 5];

fn is_clean(t: &Try) -> bool {
    t[1] + t[2] == 0.0
}

fn table(folder: &Path, routers: &[String], names: &[String]) {
    let all: Vec<BTreeMap<String, Vec<Try>>> = routers.iter().map(|r| {
        let mut tries: BTreeMap<String, Vec<Try>> = BTreeMap::new();
        for l in lines(&folder.join(format!("{r}.tsv"))) {
            let numbers = [3, 4, 5, 6, 7].map(|i| l[i].parse().unwrap());
            tries.entry(l[0].clone()).or_default().push(numbers);
        }
        tries
    }).collect();
    // Only boards that every one of them tried.
    let boards: Vec<&String> = all[0].keys().filter(|b| (names.is_empty() || names.contains(b)) && all.iter().all(|r| r.contains_key(*b))).collect();
    // The best try is the one with the least open, then the fewest faults, then the least copper.
    let best = |tries: &[Try]| *tries.iter().min_by(|a, b| [a[1], a[2], a[3]].partial_cmp(&[b[1], b[2], b[3]]).unwrap()).unwrap();
    let bests: Vec<Vec<Try>> = all.iter().map(|r| boards.iter().map(|b| best(&r[*b])).collect()).collect();
    // Copper can only be compared where all are clean.
    let common: Vec<usize> = (0..boards.len()).filter(|&i| bests.iter().all(|r| is_clean(&r[i]))).collect();
    println!("{} boards, copper on the {} that are clean for all", boards.len(), common.len());
    println!("| Router | Tries | Clean, best try | Clean, each try | Open | Faults | Track, mm | Vias | Middle time, s | Mean time, s | Longest, s |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for ((router, tries), best) in routers.iter().zip(&all).zip(&bests) {
        let n = boards.len() as f64;
        let share = |clean: f64| format!("{:.2}", clean / n);
        let each: f64 = boards.iter().map(|b| tries[*b].iter().filter(|t| is_clean(t)).count() as f64 / tries[*b].len() as f64).sum();
        let sum = |i: usize| best.iter().map(|t| t[i]).sum::<f64>();
        let of_common = |i: usize| common.iter().map(|&c| best[c][i]).sum::<f64>();
        let mut times: Vec<f64> = boards.iter().map(|b| tries[*b].iter().map(|t| t[0]).sum::<f64>() / tries[*b].len() as f64).collect();
        times.sort_by(f64::total_cmp);
        let clean = best.iter().filter(|t| is_clean(t)).count();
        println!(
            "| {router} | {} | {} ({clean}) | {} | {} | {} | {:.0} | {} | {:.1} | {:.1} | {:.1} |",
            tries.values().map(Vec::len).max().unwrap_or(0), share(clean as f64), share(each), sum(1), sum(2), of_common(3), of_common(4),
            times[times.len() / 2], times.iter().sum::<f64>() / n, times[times.len() - 1],
        );
    }
    println!();
    for (i, board) in boards.iter().enumerate().filter(|(i, _)| bests.iter().any(|r| !is_clean(&r[*i]))) {
        let of = |r: &Vec<Try>| format!("{} open {} faults", r[i][1], r[i][2]);
        println!("{board}: {}", routers.iter().zip(&bests).map(|(r, b)| format!("{r} {}", of(b))).collect::<Vec<_>>().join(", "));
    }
}

/// Millimetres of track, and those of them that are thinner than people made this net on the finished board.
fn thin(folder: &Path, routers: &[String]) {
    let open = |p: &Path| ecad_board::Board::open(p).unwrap();
    for r in routers {
        let [mut all, mut thin] = [0.0; 2];
        for l in lines(&folder.join(format!("{r}.tsv"))).iter().filter(|l| l[1] == "1") {
            let finished = open(&folder.join("finished").join(format!("{}.1.kicad_pcb", l[0])));
            let mut usual: BTreeMap<&str, i32> = BTreeMap::new();
            for t in &finished.tracks {
                let least = usual.entry(&finished.nets[t.net.0 as usize]).or_insert(t.width);
                *least = t.width.min(*least);
            }
            let board = open(&folder.join(r).join(format!("{}.1.kicad_pcb", l[0])));
            for t in &board.tracks {
                let mm = t.start.distance(t.end) / 1e6;
                all += mm;
                // Conversions round to a tenth of a micrometre.
                if usual.get(&board.nets[t.net.0 as usize][..]).is_some_and(|&w| t.width + 200 < w) {
                    thin += mm;
                }
            }
        }
        println!("{r}: {all:.0} mm, {thin:.0} of them thinner than on the finished boards");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args[..] {
        [what, folder, router, boards @ ..] if what == "run" => run(Path::new(folder), router, boards),
        [what, folder, routers @ ..] if what == "thin" => thin(Path::new(folder), routers),
        [what, folder, rest @ ..] if what == "table" => {
            let end = rest.iter().position(|r| r == "--").unwrap_or(rest.len());
            table(Path::new(folder), &rest[..end], rest.get(end + 1..).unwrap_or(&[]));
        }
        _ => eprintln!("contest run FOLDER ROUTER BOARD..., or contest table FOLDER ROUTER... [-- NAME...]"),
    }
}
