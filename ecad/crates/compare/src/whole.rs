//! Runs designs of other people through the whole program: opening, saving, checks, fills, pictures,
//! 3D, simulation and factory files. It looks for crashes, for steps that never end, and for files
//! that change where nobody changed anything. It needs no KiCad.
//!
//! `ecad-compare --fetch LIST FOLDER` gets the designs with git, each at the version in the list.
//! `ecad-compare --whole [--only STEP,STEP] [--at-once N] [--limit SECONDS] LIST FOLDER OUT` runs them.
//! `ECAD` names the program, `ecad` beside this one by default.
//!
//! Each line of the list has a link, a version and the board, with a tab between them.

use crate::probe::Failure;
use ecad_sexpr::{Doc, NodeId};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// What is worth getting of a project: the design, its libraries, bodies and programs.
const WANTED: &[&str] = &[
    "*.kicad_*", "*.sch", "*.lib", "*.dcm", "*.pro", "*.net", "fp-lib-table", "sym-lib-table", "*.wrl", "*.step",
    "*.stp", "*.STEP", "*.hex", "*.elf", "*.uf2", "*.mod", "*.cir",
];

/// `{b}` is the board, `{s}` the first page of the schematic, `{o}` a folder for what comes out, and `{made}` one with what
/// an earlier step made. `{large}` is the part with the most pads, `{small}` one with two. Only `--times` knows the last three.
pub const STEPS: &[(&str, &str)] = &[
    ("convert", "convert {s}"),
    ("roundtrip", "roundtrip -v {b} {s}"),
    ("info", "info {b}"),
    ("rules", "rules {b}"),
    ("netlist", "netlist {s}"),
    ("erc", "erc {s} --all --json"),
    ("mistakes", "mistakes {s}"),
    ("feed", "feed {s}"),
    ("drc", "drc {b} --all --json"),
    ("fill", "fill {b} -o {o}/filled.kicad_pcb"),
    ("mask", "mask {b} blue -o {o}/blue.kicad_pcb"),
    ("draw", "draw {b} {o}/front.png --width 1600"),
    ("draw back", "draw {b} {o}/back.png --width 1600 --back"),
    ("draw page", "draw {s} {o}/page.png --width 1600"),
    ("print", "print {b} {o}/board.pdf"),
    ("print pages", "print {s} {o}/pages.pdf"),
    ("drawing", "drawing {b} {o}/drawing.pdf"),
    ("step", "step {b} {o}/board.step"),
    ("simulate", "simulate {b} --all"),
    ("plug in", "simulate {b} --table {o}/supplies.csv"),
    ("warmth", "simulate {b} --picture {o}/warm.png"),
    ("first", "first {b}"),
    ("live", "live {b} wait 0.1"),
    ("broken", "broken {b}"),
    ("fab", "fab {b} {o}/fab"),
    ("panel", "panel {b} {o}/panel"),
    ("ipc2581", "ipc2581 {b} {o}/board.xml"),
    ("odb", "odb {b} {o}/board.tgz"),
    ("factory", "factory {b}"),
    ("solder", "solder {b}"),
    ("names", "names {b}"),
    ("update", "update {s} {b}"),
    ("roles", "roles {b}"),
    ("advice", "advice {b}"),
    ("signals", "signals {b}"),
    ("edge", "edge {b}"),
    ("eye", "eye {b}"),
    ("noise", "noise {b}"),
    ("impedance", "impedance {b}"),
    ("why", "why {b}"),
    ("judge", "judge {b}"),
    ("flex", "flex {b}"),
    ("vna", "vna {b}"),
    ("pins", "pins {b}"),
    ("repeat", "repeat {b}"),
    ("table", "table {s}"),
    ("buy", "parts buy {s}"),
    ("layers", "layers {s}"),
    ("ages", "ages {b}"),
    ("shocks", "shocks {b}"),
    ("conducted", "conducted {b}"),
    ("returns", "returns {b}"),
    ("pairs", "pairs {b}"),
    ("probes", "probes {b}"),
    ("backdrill", "backdrill {b}"),
    ("balance", "balance {b}"),
    ("swap", "swap {b}"),
    ("teardrops", "teardrops {b}"),
    ("widths", "widths {b}"),
    ("intent", "intent {b}"),
    ("heights", "heights {b}"),
    ("shape", "shape {b}"),
    ("keep-out", "keep-out {b}"),
    ("measure", "measure {b} -o {o}/measured.kicad_pcb"),
    ("curve", "curve {b} -o {o}/curved.kicad_pcb"),
    ("remarks", "remarks {b}"),
    ("review", "review {b}"),
    ("pdf3d", "pdf3d {b} {o}/board.pdf"),
    ("around", "around {s}"),
    ("tidy", "tidy {s} --try"),
    ("number", "number {s} --try"),
    ("variants", "variants {s}"),
    ("replace", "replace {s} GND GROUND"),
    ("diff", "diff {b} {made}/filled.kicad_pcb"),
    ("merge", "merge {b} {made}/filled.kicad_pcb {b} -o {o}/merged.kicad_pcb"),
    ("move small", "move {b} {small} by 0.3,0 --anyway -o {o}/moved.kicad_pcb"),
    ("move large", "move {b} {large} by 0.3,0 --anyway -o {o}/moved.kicad_pcb"),
    ("fanout", "fanout {b} {large} -o {o}/fanout.kicad_pcb"),
    ("tune", "tune {b} -o {o}/tuned.kicad_pcb"),
    ("repair", "repair {b} --seconds 60 -o {o}/repaired.kicad_pcb"),
];

pub struct Design {
    link: String,
    version: String,
    pub board: String,
}

impl Design {
    pub fn name(&self) -> String {
        self.link.trim_end_matches('/').rsplit('/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("+")
    }
}

pub fn read(list: &Path) -> Result<Vec<Design>, Failure> {
    let text = fs::read_to_string(list)?;
    let lines = text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty());
    lines
        .map(|l| match l.split('\t').collect::<Vec<_>>()[..] {
            [link, version, board, ..] => Ok(Design { link: link.into(), version: version.into(), board: board.into() }),
            _ => Err(format!("this line needs a link, a version and a board: {l}").into()),
        })
        .collect()
}

/// Does `work` for all, `at_once` at a time.
fn each<T: Sync>(all: &[T], at_once: usize, work: impl Fn(usize, &T) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..at_once {
            s.spawn(|| {
                while let Some((i, one)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, all.get(i)?))) {
                    work(i, one);
                }
            });
        }
    });
}

pub fn fetch(list: &Path, folder: &Path) -> Result<ExitCode, Failure> {
    let designs = read(list)?;
    let failed = AtomicUsize::new(0);
    each(&designs, 8, |_, d| {
        if let Err(e) = fetch_one(d, &folder.join(d.name())) {
            failed.fetch_add(1, Ordering::Relaxed);
            println!("{}: {e}", d.link);
        }
    });
    let failed = failed.into_inner();
    println!("{} of {} designs are there", designs.len() - failed, designs.len());
    Ok(if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn fetch_one(d: &Design, to: &Path) -> Result<(), Failure> {
    if to.join(&d.board).exists() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    let git = |args: &[&str]| -> Result<(), Failure> {
        let mut c = Command::new("git");
        // Nothing in a stranger's repository may run here.
        c.arg("-C").arg(to).args(["-c", "core.hooksPath=/dev/null", "-c", "core.symlinks=false"]).args(args);
        let out = c.env("GIT_TERMINAL_PROMPT", "0").env("GIT_LFS_SKIP_SMUDGE", "1").output()?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_owned().into()) }
    };
    git(&["init", "-q"])?;
    git(&["config", "remote.origin.url", &d.link])?;
    git(&["config", "remote.origin.promisor", "true"])?;
    git(&["config", "remote.origin.partialclonefilter", "blob:none"])?;
    git(&["fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", &d.version])?;
    let patterns: Vec<&str> = ["sparse-checkout", "set", "--no-cone"].iter().chain(WANTED).copied().collect();
    git(&patterns)?;
    git(&["checkout", "-q", "FETCH_HEAD"])?;
    if to.join(&d.board).exists() { Ok(()) } else { Err("the board is not in this version".into()) }
}

pub struct Options {
    pub only: Vec<String>,
    pub at_once: usize,
    pub limit: Duration,
}

/// The one that is tried.
pub fn program() -> Result<PathBuf, Failure> {
    let program = match std::env::var_os("ECAD") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe()?.with_file_name("ecad"),
    };
    Ok(fs::canonicalize(&program).map_err(|e| format!("{}: {e}", program.display()))?)
}

/// How a step ended.
pub struct Ended {
    step: &'static str,
    pub how: &'static str,
    pub seconds: f64,
    pub megabytes: u64,
    words: String,
}

pub fn run(list: &Path, folder: &Path, out: &Path, options: &Options) -> Result<ExitCode, Failure> {
    let designs = read(list)?;
    let program = program()?;
    fs::create_dir_all(out)?;
    let table = Mutex::new(BTreeMap::new());
    each(&designs, options.at_once, |i, d| {
        let started = Instant::now();
        let from = folder.join(d.name());
        match run_one(d, &from, &out.join(d.name()), &program, options) {
            Ok(ended) => {
                let bad = ended.iter().filter(|e| BAD.contains(&e.how)).count();
                println!("{:>3} {:<60} {:>5.0} s  {bad} bad", i + 1, d.name(), started.elapsed().as_secs_f64());
                for e in ended.iter().filter(|e| BAD.contains(&e.how)) {
                    println!("      {} {} after {:.0} s: {}", e.step, e.how, e.seconds, e.words);
                }
                table.lock().unwrap_or_else(|e| e.into_inner()).insert(i, (d.name(), ended));
            }
            Err(e) => println!("{:>3} {}: {e}", i + 1, d.name()),
        }
    });
    let table = table.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut text = String::from("design\tstep\tended\tseconds\tMB\twords\n");
    let mut steps: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    for (name, ended) in table.values() {
        for e in ended {
            let _ = writeln!(text, "{name}\t{}\t{}\t{:.2}\t{}\t{}", e.step, e.how, e.seconds, e.megabytes, e.words);
            *steps.entry(e.step).or_default().entry(e.how).or_default() += 1;
        }
    }
    fs::write(out.join("results.tsv"), text)?;
    for (step, _) in STEPS.iter().filter(|s| steps.contains_key(s.0)) {
        let ends: Vec<String> = steps[step].iter().map(|(how, n)| format!("{n} {how}")).collect();
        println!("{step:<12} {}", ends.join(", "));
    }
    let bad: usize = steps.values().flatten().filter(|(how, _)| BAD.contains(how)).map(|(_, n)| n).sum();
    println!("{} designs, {bad} bad ends", table.len());
    Ok(if bad == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

const BAD: &[&str] = &["crashed", "never ended", "changed"];

fn run_one(d: &Design, from: &Path, out: &Path, program: &Path, options: &Options) -> Result<Vec<Ended>, Failure> {
    let work = std::env::temp_dir().join(format!("ecad-whole-{}", std::process::id())).join(d.name());
    copy(from, &work)?;
    fs::create_dir_all(out)?;
    let (work, out) = (fs::canonicalize(work)?, fs::canonicalize(out)?);
    let board = work.join(&d.board);
    let mut page = board.with_extension("kicad_sch");
    let is_old = !page.exists() && board.with_extension("sch").exists();
    if is_old {
        page.set_extension("sch");
    }
    let mut all = Vec::new();
    for (step, line) in STEPS {
        let only = &options.only;
        let is_asked = only.is_empty() || only.iter().any(|o| o == step);
        // Pages of old versions become files of today first, whatever else is asked for.
        let is_convert = *step == "convert";
        let needs_more = ["{made}", "{large}", "{small}"].iter().any(|w| line.contains(w));
        if needs_more || is_convert != (is_convert && is_old) || (!is_asked && !is_convert) || (line.contains("{s}") && !page.exists()) {
            continue;
        }
        let before = [&board, &page].map(|p| fs::read(p).ok());
        let words = line.split(' ').map(|w| {
            let w = w.replace("{b}", &board.to_string_lossy()).replace("{s}", &page.to_string_lossy());
            w.replace("{o}", &out.to_string_lossy())
        });
        let words: Vec<String> = words.collect();
        let mut ended = watch(step, program, &words, &out, options.limit)?;
        if is_convert && page.with_extension("kicad_sch").exists() {
            page.set_extension("kicad_sch");
        } else if ended.how != "crashed" && [&board, &page].map(|p| fs::read(p).ok()) != before {
            (ended.how, ended.words) = ("changed", "the design itself, which was only to be read".into());
        }
        let copies = [("fill", "filled.kicad_pcb"), ("mask", "blue.kicad_pcb")];
        if let Some((_, name)) = copies.iter().find(|c| c.0 == *step)
            && let Ok(new) = fs::read_to_string(out.join(name))
            && let Some(what) = lost(&fs::read_to_string(&board)?, new, step)?
        {
            (ended.how, ended.words) = ("changed", what);
        }
        all.push(ended);
    }
    fs::remove_dir_all(&work)?;
    Ok(all)
}

/// The first thing that is not as before in `new`, though this step has nothing to do with it.
fn lost(old: &str, new: String, step: &str) -> Result<Option<String>, Failure> {
    let (mut a, mut b) = (Doc::parse(old)?, Doc::parse(new)?);
    for d in [&mut a, &mut b] {
        let root = d.root();
        if step == "fill" {
            let is_teardrop = |d: &Doc, z: NodeId| {
                let attr = d.find(z, "attr");
                d.head(z) == Some("zone") && attr.is_some_and(|a| d.find(a, "teardrop").is_some())
            };
            d.remove_where(root, is_teardrop);
            for z in d.find_all(root, "zone").collect::<Vec<_>>() {
                d.remove_where(z, |d, c| {
                    matches!(d.head(c), Some("filled_polygon" | "fill_segments" | "filled_areas_thickness"))
                });
                if let Some(fill) = d.find(z, "fill") {
                    d.remove_where(fill, |d, c| d.raw(c) == "yes");
                }
            }
            // Which layers a hole joins is worked out with the copper.
            let parts: Vec<NodeId> = d.find_all(root, "footprint").collect();
            let pads = parts.into_iter().flat_map(|f| d.find_all(f, "pad").collect::<Vec<_>>());
            let holes: Vec<NodeId> = pads.chain(d.find_all(root, "via")).collect();
            for hole in holes {
                d.remove_where(hole, |d, c| d.head(c) == Some("zone_layer_connections"));
            }
        } else if let Some(setup) = d.find(root, "setup") {
            d.remove_where(setup, |d, c| d.head(c) == Some("stackup"));
        }
    }
    let words = |d: &Doc, n: Option<NodeId>| {
        n.map_or("nothing".to_owned(), |n| {
            let own: Vec<&str> = d.children(n).take(4).map(|c| d.head(c).unwrap_or(d.raw(c))).collect();
            if own.is_empty() { d.raw(n).to_owned() } else { own.join(" ") }
        })
    };
    Ok(a.first_difference(&b).map(|(x, y)| format!("was {}, is {}", words(&a, x), words(&b, y)).replace(['\n', '\t'], " ")))
}

pub fn watch(step: &'static str, program: &Path, args: &[String], out: &Path, limit: Duration) -> Result<Ended, Failure> {
    let [text, errors] = ["txt", "err"].map(|e| out.join(format!("{}.{e}", step.replace(' ', "-"))));
    let mut command = Command::new(program);
    command.args(args).current_dir(out).stdin(Stdio::null());
    let mut child = command.stdout(File::create(&text)?).stderr(File::create(&errors)?).spawn()?;
    let start = Instant::now();
    let memory = PathBuf::from(format!("/proc/{}/status", child.id()));
    let mut most = 0;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if start.elapsed() > limit {
            child.kill()?;
            child.wait()?;
            break None;
        }
        if let Ok(s) = fs::read_to_string(&memory) {
            let line = s.lines().find_map(|l| l.strip_prefix("VmHWM:"));
            let size = line.and_then(|l| l.trim().trim_end_matches(" kB").parse::<u64>().ok());
            most = most.max(size.unwrap_or(0) / 1024);
        }
        std::thread::sleep(Duration::from_millis(if start.elapsed().as_millis() < 200 { 2 } else { 20 }));
    };
    let seconds = start.elapsed().as_secs_f64();
    let said = String::from_utf8_lossy(&fs::read(&errors)?).into_owned();
    let panic = said.find("panicked at");
    let how = match status {
        None => "never ended",
        Some(s) if panic.is_some() || s.code().is_none() => "crashed",
        Some(s) if s.success() => "well",
        Some(_) if !said.trim().is_empty() => "refused",
        Some(_) => "found faults",
    };
    let words = panic.map_or(said.as_str(), |p| &said[p..]).lines().take(2).collect::<Vec<_>>().join(" ").replace('\t', " ");
    Ok(Ended { step, how, seconds, megabytes: most, words })
}

/// Without git's own files, and without links, which could lead anywhere.
pub fn copy(from: &Path, to: &Path) -> Result<(), Failure> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let (kind, goal) = (e.file_type()?, to.join(e.file_name()));
        if kind.is_dir() && e.file_name() != ".git" {
            copy(&e.path(), &goal)?;
        } else if kind.is_file() {
            fs::copy(e.path(), goal)?;
        }
    }
    Ok(())
}
