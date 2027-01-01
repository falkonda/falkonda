//! Sends designs that chance drew all the way to the factory files, and counts what goes wrong.
//!
//! `ecad-compare --chance FOLDER [--from SEED] [--count N] [--at-once N] [--limit SECONDS] [--keep] [--draw]`. `ECAD` names the program,
//! `ecad` beside this one by default. With `KICAD_CLI` KiCad looks at each finished board, too.
//! `ecad-compare --chance FOLDER --sum` only tells again what stands in `FOLDER/results.tsv`.
//!
//! What is there already is not done again, so a run that was stopped goes on where it was. Each design that had a fault
//! keeps its folder, named by its seed; of the others only the line in the table stays, unless `--keep` is given. `--draw` stops at the schematic.

use crate::probe::Failure;
use crate::whole::{each, watch};
use ecad_blocks::chance;
use ecad_schematic::{BLANK, Design, Page};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::Duration;

pub struct Options {
    pub from: u64,
    pub count: u64,
    pub at_once: usize,
    pub limit: Duration,
    pub keep: bool,
    /// Stops once the schematics are drawn and checked, to try the circuits themselves.
    pub is_drawn_only: bool,
}

/// A design that takes longer than this until it is finished is one that people would complain about.
const LONG: f64 = 300.0;

/// What nearly all chips bear inside, in °C. They are looked at with all parts at their most at once, in still air of 25 °C.
const WARM: f64 = 125.0;

const HEAD: &str = "seed\tkind\tparts\tlayers\tseconds\tMB\tfaults\twhat";

/// A line of the table.
#[derive(Clone, Debug, Default)]
struct Line {
    seed: u64,
    kind: String,
    parts: usize,
    layers: usize,
    seconds: f64,
    megabytes: u64,
    /// Each with the kind before the first colon, so that the same ones can be counted.
    faults: Vec<String>,
    what: String,
}

impl Line {
    fn write(&self) -> String {
        let clean = |t: &str| t.replace(['\t', '\n', '\r'], " ").replace(" ;; ", " ; ");
        let faults: Vec<String> = self.faults.iter().map(|f| clean(f)).collect();
        format!(
            "{}\t{}\t{}\t{}\t{:.1}\t{}\t{}\t{}",
            self.seed, self.kind, self.parts, self.layers, self.seconds, self.megabytes, faults.join(" ;; "), clean(&self.what)
        )
    }

    fn read(line: &str) -> Option<Line> {
        let [seed, kind, parts, layers, seconds, megabytes, faults, what] = line.split('\t').collect::<Vec<_>>()[..] else { return None };
        Some(Line {
            seed: seed.parse().ok()?,
            kind: kind.to_owned(),
            parts: parts.parse().ok()?,
            layers: layers.parse().ok()?,
            seconds: seconds.parse().ok()?,
            megabytes: megabytes.parse().ok()?,
            faults: faults.split(" ;; ").filter(|f| !f.is_empty()).map(str::to_owned).collect(),
            what: what.to_owned(),
        })
    }
}

fn read(table: &Path) -> BTreeMap<u64, Line> {
    let text = fs::read_to_string(table).unwrap_or_default();
    text.lines().filter_map(Line::read).map(|l| (l.seed, l)).collect()
}

pub fn run(folder: &Path, options: &Options) -> Result<ExitCode, Failure> {
    fs::create_dir_all(folder)?;
    let folder = fs::canonicalize(folder)?;
    let program = match std::env::var_os("ECAD") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe()?.with_file_name("ecad"),
    };
    let program = fs::canonicalize(&program).map_err(|e| format!("{}: {e}", program.display()))?;
    let table = folder.join("results.tsv");
    let done = read(&table);
    let seeds: Vec<u64> = (options.from..options.from + options.count).filter(|s| !done.contains_key(s)).collect();
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&table)?;
    if done.is_empty() {
        writeln!(file, "{HEAD}")?;
    }
    let file = Mutex::new(file);
    each(&seeds, options.at_once, |_, &seed| {
        let own = folder.join(seed.to_string());
        let _ = fs::remove_dir_all(&own);
        let line = one(seed, &own, &program, options).unwrap_or_else(|e| Line { seed, faults: vec![format!("runner: {e}")], ..Line::default() });
        println!("{seed:>6} {:<8} {:>4} parts {:>5.0} s  {}", line.kind, line.parts, line.seconds, if line.faults.is_empty() { "good".into() } else { line.faults.join("; ") });
        let mut file = file.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = writeln!(file, "{}", line.write()) {
            eprintln!("{}: {e}", table.display());
        }
        if line.faults.is_empty() && !options.keep {
            let _ = fs::remove_dir_all(&own);
        }
    });
    sum(&folder, options)
}

/// Tells what stands in the table about the seeds that were asked for, the most common fault first.
pub fn sum(folder: &Path, options: &Options) -> Result<ExitCode, Failure> {
    let all = read(&folder.join("results.tsv"));
    let all: Vec<&Line> = all.range(options.from..options.from + options.count).map(|l| l.1).collect();
    if all.is_empty() {
        return Err("no design of these seeds is in the table".into());
    }
    let mut kinds: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for line in &all {
        let mut own: Vec<&str> = line.faults.iter().map(|f| f.split_once(": ").map_or(f.as_str(), |f| f.0)).collect();
        own.sort_unstable();
        own.dedup();
        own.into_iter().for_each(|k| kinds.entry(k).or_default().push(line.seed));
    }
    let mut kinds: Vec<(&str, Vec<u64>)> = kinds.into_iter().collect();
    kinds.sort_by_key(|k| std::cmp::Reverse(k.1.len()));
    let good = all.iter().filter(|l| l.faults.is_empty()).count();
    let mut text = String::new();
    writeln!(text, "{} designs, {good} without a fault", all.len())?;
    for (kind, seeds) in &kinds {
        let some: Vec<String> = seeds.iter().take(8).map(u64::to_string).collect();
        writeln!(text, "  {:>4}  {kind} ({}{})", seeds.len(), some.join(", "), if seeds.len() > 8 { ", ..." } else { "" })?;
    }
    for kind in chance::Kind::ALL.map(chance::Kind::name) {
        let own: Vec<&&Line> = all.iter().filter(|l| l.kind == kind).collect();
        if own.is_empty() {
            continue;
        }
        let mut times: Vec<f64> = own.iter().map(|l| l.seconds).collect();
        times.sort_by(f64::total_cmp);
        let parts = own.iter().map(|l| l.parts);
        writeln!(
            text, "{kind:<9} {:>4} designs, {:>4} good, {} to {} parts, half done after {:.0} s, the slowest after {:.0} s", own.len(),
            own.iter().filter(|l| l.faults.is_empty()).count(), parts.clone().min().unwrap_or(0), parts.max().unwrap_or(0), times[times.len() / 2], times[times.len() - 1]
        )?;
    }
    let mut row = 0;
    let mut longest = 0;
    for l in &all {
        row = if l.faults.is_empty() { row + 1 } else { 0 };
        longest = longest.max(row);
    }
    writeln!(text, "{longest} in a row without a fault")?;
    print!("{text}");
    Ok(if good == all.len() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// The ids of a design, made anew from its seed. They decide which of two equal things comes first, so with others the same
/// design could become another board.
struct Ids {
    luck: chance::Luck,
    known: HashMap<String, String>,
}

impl Ids {
    fn again(&mut self, text: &str) -> String {
        const LONG: usize = 36;
        let is_id = |t: &[u8]| t.iter().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { *b == b'-' } else { b.is_ascii_hexdigit() });
        let (bytes, mut out, mut from, mut at) = (text.as_bytes(), String::with_capacity(text.len()), 0, 0);
        while at + LONG <= bytes.len() {
            if !is_id(&bytes[at..at + LONG]) {
                at += 1;
                continue;
            }
            let luck = &mut self.luck;
            let new = self.known.entry(text[at..at + LONG].to_owned()).or_insert_with(|| {
                let mut digits = |n: usize| (0..n).map(|_| format!("{:x}", luck.below(16))).collect::<String>();
                format!("{}-{}-4{}-8{}-{}", digits(8), digits(4), digits(3), digits(3), digits(12))
            });
            out.push_str(&text[from..at]);
            out.push_str(new);
            at += LONG;
            from = at;
        }
        out + &text[from..]
    }
}

/// The first page of a design, and all others, as files of a new project.
fn write(own: &Path, seed: u64) -> Result<chance::Told, String> {
    let first = own.join("d.kicad_sch");
    // Each seed gets the same ids for its page, as they give nets and parts their order.
    let page = BLANK.replace("UUID", &format!("00000000-0000-4000-8000-{seed:012x}"));
    let mut design = Design::new(&first, Page::parse(page).map_err(|e| e.to_string())?);
    let told = chance::draw(&mut design, seed).map_err(|e| e.to_string())?;
    fs::write(first.with_extension("kicad_pro"), &told.project).map_err(|e| e.to_string())?;
    let mut ids = Ids { luck: chance::Luck::new(!seed), known: HashMap::new() };
    for (_, (path, page)) in design.pages.iter().enumerate().filter(|(i, _)| design.is_used(*i)) {
        let text = ids.again(&page.doc.write(Default::default()).to_string());
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(told)
}

fn one(seed: u64, own: &Path, program: &Path, options: &Options) -> Result<Line, Failure> {
    fs::create_dir_all(own)?;
    let mut line = Line { seed, kind: chance::kind(seed).name().to_owned(), ..Line::default() };
    let told = match std::panic::catch_unwind(|| write(own, seed)) {
        Ok(Ok(told)) => told,
        Ok(Err(e)) => {
            line.faults.push(format!("not drawn: {e}"));
            return Ok(line);
        }
        Err(_) => {
            line.faults.push("crash while drawing: see the output".into());
            return Ok(line);
        }
    };
    line.what = told.what + if told.options.is_empty() { "" } else { "; " } + &told.options.join(" ");
    if told.project.contains("net_settings") {
        line.what += "; wide rules";
    }
    let logs = own.join("logs");
    fs::create_dir_all(&logs)?;
    let [page, board] = ["kicad_sch", "kicad_pcb"].map(|e| own.join("d").with_extension(e).to_string_lossy().into_owned());
    let words = |all: &[&str]| all.iter().map(|w| (*w).to_owned()).collect::<Vec<String>>();
    let mut ask = |step: &'static str, args: Vec<String>, limit: Duration, faults: &mut Vec<String>| -> Result<_, Failure> {
        let ended = watch(step, program, &args, &logs, limit)?;
        match ended.how {
            "crashed" => {
                // Where it happened says which ones are the same.
                let place = ended.words.split("panicked at ").nth(1).and_then(|w| w.split(".rs").next()).unwrap_or("nobody knows where");
                faults.push(format!("crash of {step} in {place}.rs: {}", ended.words));
            }
            "never ended" => faults.push(format!("{step} never ended: stopped after {:.0} s", ended.seconds)),
            _ => {}
        }
        line.megabytes = line.megabytes.max(ended.megabytes);
        Ok(ended)
    };

    let found = ask("erc", words(&["erc", &page, "--errors", "--json"]), Duration::from_secs(60), &mut line.faults)?;
    if found.how == "found faults" || found.how == "refused" {
        let text = fs::read_to_string(logs.join("erc.txt"))?;
        let kinds = counted(&serde_json::from_str::<Value>(&text).unwrap_or_default());
        line.faults.extend(kinds.into_iter().map(|(kind, n)| format!("schematic {kind}: {n}")));
    }

    if options.is_drawn_only {
        return Ok(line);
    }
    let mut args = words(&["make", &page]);
    args.extend(told.options);
    let made = ask("make", args, options.limit, &mut line.faults)?;
    line.seconds = made.seconds;
    if made.seconds > LONG && made.how != "never ended" {
        line.faults.push(format!("slow: {:.0} s", made.seconds));
    }
    let says = fs::read_to_string(logs.join("make.err"))?;
    if made.how == "refused" {
        let mut doubts = says.lines().skip_while(|l| !l.starts_with("Not finished")).map(|l| l.trim_start_matches("Not finished:").trim()).take_while(|l| !l.starts_with("So there are"));
        let first = doubts.next();
        match first {
            Some(_) => line.faults.extend(first.into_iter().chain(doubts).filter(|l| !l.is_empty()).filter(|l| !l.starts_with("warning")).map(doubt)),
            None => line.faults.push(format!("make refused: {}", says.lines().filter(|l| !l.contains(" s: ")).take(2).collect::<Vec<_>>().join(" "))),
        }
    }
    if !Path::new(&board).exists() {
        return Ok(line);
    }
    let text = fs::read_to_string(&board)?;
    line.parts = text.matches("(footprint \"").count();
    line.layers = text.lines().filter(|l| l.contains(".Cu\" ") && (l.contains(" signal") || l.contains(" power") || l.contains(" mixed"))).count();
    if made.how == "well" && !own.join("fabrication").join("d-gerber.zip").exists() {
        line.faults.push("no factory files: it said that all was well".into());
    }

    let warm = ask("simulate", words(&["simulate", &board, "--all"]), Duration::from_secs(120), &mut line.faults)?;
    if warm.how == "well" {
        line.faults.extend(too_warm(&fs::read_to_string(logs.join("simulate.txt"))?));
    } else if warm.how == "refused" {
        line.faults.push(format!("simulate refused: {}", warm.words));
    }

    if let Some(kicad) = std::env::var_os("KICAD_CLI") {
        let report = logs.join("kicad.json");
        let args = words(&["pcb", "drc", "--severity-error", "--format", "json", "-o", &report.to_string_lossy(), &board]);
        let ended = watch("kicad", Path::new(&kicad), &args, &logs, Duration::from_secs(300))?;
        match fs::read(&report).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()) {
            None => line.faults.push(format!("KiCad gave no answer: {}", ended.words)),
            Some(said) => {
                for list in ["violations", "unconnected_items"] {
                    line.faults.extend(counted(&said[list]).into_iter().map(|(kind, n)| format!("KiCad {kind}: {n}")));
                }
            }
        }
    }
    Ok(line)
}

/// How often each kind is in a list of findings.
fn counted(list: &Value) -> BTreeMap<String, usize> {
    let mut all = BTreeMap::new();
    for f in list.as_array().into_iter().flatten() {
        let kind = f["type"].as_str().or(f["kind"].as_str()).unwrap_or("of an unknown kind");
        *all.entry(kind.to_owned()).or_default() += 1;
    }
    all
}

/// A doubt of `ecad make` with its kind in front, without numbers and names.
fn doubt(text: &str) -> String {
    let kind = match text {
        t if t.contains("connection") && t.contains("missing") => "open",
        t if t.contains("rules of this board") => "rules",
        t if t.contains("isolat") || t.contains("mains") => "isolation",
        t if t.contains("outline") => "outline",
        t if t.contains("copper area") || t.contains("Copper area") => "copper",
        _ => "doubt",
    };
    format!("{kind}: {text}")
}

/// Parts that get too warm, and those that bear less than they get.
fn too_warm(text: &str) -> Vec<String> {
    let part = |title: &str| {
        let lines = text.lines().skip_while(move |l| !l.starts_with(title)).skip(1);
        lines.take_while(|l| l.starts_with("  ")).collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    for l in part("Warmest parts") {
        let degrees = l.split_whitespace().zip(l.split_whitespace().skip(1)).filter(|w| w.1.starts_with("°C")).filter_map(|w| w.0.parse::<f64>().ok());
        if let Some(celsius) = degrees.fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b)))).filter(|c| *c > WARM) {
            out.push(format!("warm: {celsius:.0} °C, {}", l.split_whitespace().collect::<Vec<_>>().join(" ")));
        }
    }
    for l in part("Closest to what they are made for") {
        let share = l.split_whitespace().zip(l.split_whitespace().skip(1)).find(|w| w.1 == "%").and_then(|w| w.0.parse::<f64>().ok());
        if share.is_some_and(|s| s > 100.0) {
            out.push(format!("strained: {}", l.split_whitespace().collect::<Vec<_>>().join(" ")));
        }
    }
    out
}
