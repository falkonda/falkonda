//! The program beside the app that opens and writes files of other CAD programs. It runs on its own, so that a broken file can
//! never take the app along, and so that the app can stop it at any time.
//!
//! ```text
//! cad-exchange open part.f3d part.cad
//! cad-exchange save fusion|solidworks part.cad part.f3d
//! ```
//! What it says while it works are lines with tabs between their words: `at` (step, of how many, its name), `step` (what became
//! of it, its name, why), `note`, and at the end `done` (the solids are those of the file: yes or no, and one sentence). An
//! error goes to the other output, and the program ends with 1.
use app_doc::file::{Project, What, replace};
use app_exchange::{How, Kind, open_with, save};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const HELP: &str = "cad-exchange open part.f3d|all.f3z|part.sldprt|all.sldasm part.cad\ncad-exchange save fusion|solidworks part.cad part.f3d|part.sldprt";

/// One line. When nobody listens any more, the work is of no use.
fn say(words: &[&str]) {
    let line = words.iter().map(|w| w.replace(['\t', '\n', '\r'], " ")).collect::<Vec<_>>().join("\t");
    let mut o = std::io::stdout().lock();
    if writeln!(o, "{line}").and_then(|()| o.flush()).is_err() { std::process::exit(2); }
}

/// A file that an assembly names, on this computer: SolidWorks writes down where it was on the other one. The nearest folder
/// counts first, then the same folders below the one of the assembly.
fn beside(dir: &Path, named: &str) -> Option<Vec<u8>> {
    let l: Vec<&str> = named.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").collect();
    // Windows does not tell large letters from small ones.
    let step = |d: &Path, n: &str| std::fs::read_dir(d).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == n.to_lowercase()).map(|e| e.path());
    (1..=l.len()).find_map(|n| l[l.len() - n..].iter().try_fold(dir.to_path_buf(), |d, p| step(&d, p)).filter(|p| p.is_file())).and_then(|p| std::fs::read(p).ok())
}

fn read(from: &str, to: &str) -> Result<(), String> {
    let bytes = std::fs::read(from).map_err(|e| e.to_string())?;
    let name = Path::new(from).file_stem().map_or("Part".into(), |s| s.to_string_lossy().into_owned());
    let dir = Path::new(from).parent().unwrap_or(Path::new(".")).to_path_buf();
    let o = open_with(&bytes, &name, &|p| beside(&dir, p), &|i, n, step| say(&["at", &i.to_string(), &n.to_string(), step])).map_err(|e| e.to_string())?;
    let mut p = Project::new(&name);
    p.add(What::Part(o.part));
    for (q, _) in o.parts { p.add(What::Part(q)); }
    replace(Path::new(to), p.write().as_bytes())?;
    for l in &o.report.steps {
        let (what, why) = match &l.how { How::Same => ("same", ""), How::Unsure => ("unsure", ""), How::Partly(w) => ("partly", &**w), How::Solid(w) => ("solid", &**w), How::Behind => ("behind", ""), How::Left(w) => ("left", &**w), How::Lost(w) => ("lost", &**w) };
        match &l.part { Some(p) => say(&["step", what, &l.name, why, p]), None => say(&["step", what, &l.name, why]) }
    }
    for n in &o.report.notes { say(&["note", n]); }
    say(&["done", if o.report.exact { "yes" } else { "no" }, &o.report.short()]);
    Ok(())
}

fn write(kind: &str, from: &str, to: &str) -> Result<(), String> {
    let kind = [Kind::Fusion, Kind::SolidWorks].into_iter().find(|k| k.word() == kind).ok_or(HELP)?;
    let p = Project::read(&std::fs::read_to_string(from).map_err(|e| e.to_string())?)?;
    let Some(What::Part(part)) = p.items.first().map(|i| &i.what) else { return Err("There is no part in this project.".into()) };
    let s = save(part, kind).map_err(|e| e.to_string())?;
    replace(Path::new(to), &s.bytes)?;
    for n in &s.notes { say(&["note", n]); }
    say(&["done", "yes", if s.whole { "Its steps are in the file, too." } else { "It holds the exact shape." }]);
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if matches!(a.first().map(String::as_str), Some("--version")) { println!("cad-exchange {}", env!("CARGO_PKG_VERSION")); return; }
    // Taking a file apart can take seconds without a step to name. A sign of life shows who listens that it goes on.
    static OVER: AtomicBool = AtomicBool::new(false);
    std::thread::spawn(|| while !OVER.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(200)); say(&["alive"]); });
    let run = move || match &a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["open", from, to] => read(from, to),
        ["save", kind, from, to] => write(kind, from, to),
        _ => Err(HELP.into()),
    };
    // Deep trees of shapes need more room than a program gets by itself, and so do the threads that help.
    let _ = rayon::ThreadPoolBuilder::new().stack_size(256 << 20).build_global();
    let r = std::thread::Builder::new().stack_size(256 << 20).spawn(run).map_err(|e| e.to_string()).and_then(|t| t.join().unwrap_or_else(|_| Err("Something in this file is not understood.".into())));
    OVER.store(true, Ordering::Relaxed);
    if let Err(e) = r { eprintln!("{e}"); std::process::exit(1); }
}
