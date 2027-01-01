//! `ecad-harm run SEEDS WORK [--minutes N] [--at-once N] [READER...]` damages files until the time is over.
//! `ecad-harm try FILE...` reads single files, `ecad-harm shrink FILE [OUT]` makes one smaller that fails.
//! For both the reader comes from the folder that the file lies in, or from `--reader NAME`.

use ecad_harm::cover::Seen;
use ecad_harm::damage::{Dice, damage};
use ecad_harm::readers::{ALL, Reader, named};
use ecad_harm::watch::{self, Counting, FULL, SLOW, STACK};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[global_allocator]
static MEMORY: Counting = Counting;

/// Seconds that one file may take. This build is about four times slower than the app, on fewer cores.
fn seconds(reader: &Reader) -> u64 {
    let set = std::env::var("HARM_SECONDS").ok().and_then(|s| s.parse().ok());
    set.unwrap_or(match reader.name {
        "kicad-board-checks" => 40,
        // The reader of PDF goes over long gaps again and again, but comes to an end.
        "data-sheet" => 60,
        _ => 20,
    })
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut option = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.remove(at);
        (at < args.len()).then(|| args.remove(at))
    };
    let minutes: f64 = option("--minutes").and_then(|m| m.parse().ok()).unwrap_or(10.0);
    let at_once: usize = option("--at-once").and_then(|m| m.parse().ok()).unwrap_or(4);
    let reader = option("--reader");
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match &words[..] {
        ["run", seeds, work, names @ ..] => {
            let all: Vec<_> = ALL.iter().filter(|r| names.is_empty() || names.contains(&r.name)).collect();
            run(Path::new(seeds), Path::new(work), &all, minutes, at_once);
            ExitCode::SUCCESS
        }
        ["work", name, work, end] => {
            if let (Some(reader), Ok(end)) = (named(name), end.parse()) {
                on_small_stack(|| work_on(reader, Path::new(work), Duration::from_secs_f64(end)));
            }
            ExitCode::SUCCESS
        }
        ["one", name, file] => {
            // Alone in its process, as it may take that down.
            let Some(reader) = named(name) else { return ExitCode::FAILURE };
            let Ok(data) = fs::read(file) else { return ExitCode::FAILURE };
            let mut done = Ok(());
            on_small_stack(|| {
                let place = Place::new();
                let watched = watch::start(&place.0.join("why"), seconds(reader));
                done = place.read(reader, file, &data, &watched);
            });
            if let Err(why) = done {
                eprintln!("{why}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        ["try", files @ ..] => {
            let mut bad = 0;
            for file in files {
                let begin = Instant::now();
                let end = one(&reader_of(Path::new(file), reader.as_deref()), Path::new(file));
                bad += usize::from(end.is_some());
                let end = end.as_deref().map_or("fine", |e| e.lines().next().unwrap_or(""));
                println!("{file}: {end} ({:.1} s)", begin.elapsed().as_secs_f64());
            }
            println!("{bad} of {} fail", files.len());
            ExitCode::from(u8::from(bad > 0))
        }
        ["shrink", file, rest @ ..] => {
            let file = Path::new(file);
            let out = rest.first().map_or_else(|| file.with_extension("small"), PathBuf::from);
            shrink(&reader_of(file, reader.as_deref()), file, &out);
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("ecad-harm run SEEDS WORK [--minutes N] [--at-once N] [READER...]\necad-harm try [--reader NAME] FILE...\necad-harm shrink [--reader NAME] FILE [OUT]\nReaders:");
            ALL.iter().for_each(|r| eprintln!("  {} ({})", r.name, r.endings.join(", ")));
            ExitCode::FAILURE
        }
    }
}

/// A small stack finds what nests too deep.
fn on_small_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        let thread = std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, f);
        let _ = thread.map(|t| t.join());
    });
}

fn reader_of(file: &Path, name: Option<&str>) -> String {
    let folder = || file.ancestors().skip(1).find_map(|p| named(&p.file_name()?.to_string_lossy()).map(|r| r.name.to_owned()));
    name.map(str::to_owned).or_else(folder).unwrap_or_default()
}

/// A folder of our own for each file that is read.
struct Place(PathBuf);

impl Place {
    fn new() -> Place {
        let memory = Path::new("/dev/shm");
        let root = if memory.is_dir() { memory.to_owned() } else { std::env::temp_dir() };
        let place = root.join(format!("ecad-harm-{}", std::process::id()));
        let _ = fs::create_dir_all(&place);
        Place(place)
    }

    fn read(&self, reader: &Reader, name: &str, data: &[u8], watched: &impl Fn(&(dyn Fn() + Sync)) -> Result<(), String>) -> Result<(), String> {
        let folder = self.0.join("in");
        let _ = fs::remove_dir_all(&folder);
        let ending = Path::new(name).extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let file = folder.join(format!("it.{ending}"));
        if let Err(e) = fs::create_dir_all(&folder).and_then(|()| fs::write(&file, data)) {
            // Nothing would be tried without this, and nobody would know.
            eprintln!("{}: {e}", file.display());
            std::process::exit(2);
        }
        watched(&|| (reader.read)(&file, data))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Reads one file in a process of its own. How that ended, if not well.
fn one(reader: &str, file: &Path) -> Option<String> {
    let program = std::env::current_exe().ok()?;
    let out = Command::new(program).arg("one").arg(reader).arg(file).stdin(Stdio::null()).output().ok()?;
    let said = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        return None;
    }
    if said.contains("overflowed its stack") {
        return Some("stack: too deep".to_owned());
    }
    let said = if said.is_empty() { out.status.to_string() } else { said.into_owned() };
    Some(said.trim_end().to_owned())
}

/// What makes two failures the same: the place of a panic, or for the others the reader.
fn sort_of(why: &str) -> String {
    let first = why.lines().next().unwrap_or("");
    let mut words = first.splitn(3, ": ");
    match (words.next(), words.next()) {
        (Some("panic"), Some(place)) => place.rsplit("/registry/src/").next().unwrap_or(place).to_owned(),
        (Some("memory"), _) => {
            // The first of our own functions that asked for it.
            let ours = |l: &&str| l.contains("ecad_") && !l.contains("ecad_harm::");
            format!("memory {}", why.lines().find(ours).unwrap_or("").trim().split_once(": ").map_or("", |w| w.1))
        }
        (Some(other), _) => other.to_owned(),
        _ => String::new(),
    }
}

fn hash(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut open = vec![folder.to_owned()];
    while let Some(folder) = open.pop() {
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                open.push(e.path());
            } else {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

/// Copies what a reader can read out of `seeds`. The smallest of each ending come first.
fn plant(reader: &Reader, all: &[PathBuf], to: &Path) -> usize {
    const EACH: usize = 40;
    let _ = fs::create_dir_all(to);
    let mut count = 0;
    for ending in reader.endings {
        let is_one = |p: &&PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending));
        let mut some: Vec<_> = all.iter().filter(is_one).filter_map(|p| Some((fs::metadata(p).ok()?.len() as usize, p))).collect();
        some.sort();
        let some = some.into_iter().filter(|(size, _)| *size > 0 && *size <= reader.largest);
        let some: Vec<_> = some.filter_map(|(_, p)| fs::read(p).ok()).filter(|d| (reader.is_one)(d)).collect();
        // Small ones are quick, but only large ones have everything in them.
        let step = some.len().div_ceil(EACH).max(1);
        for data in some.iter().step_by(step) {
            count += usize::from(fs::write(to.join(format!("seed-{:016x}.{ending}", hash(data))), data).is_ok());
        }
    }
    count
}

/// Damages files for each reader in turn, with some readers at the same time.
fn run(seeds: &Path, work: &Path, readers: &[&Reader], minutes: f64, at_once: usize) {
    let all = files(seeds);
    let next = AtomicUsize::new(0);
    let said = Mutex::new(());
    std::thread::scope(|s| {
        for _ in 0..at_once {
            s.spawn(|| {
                while let Some(reader) = readers.get(next.fetch_add(1, Relaxed)) {
                    let line = run_one(reader, &all, work, minutes);
                    let _one = said.lock();
                    println!("{line}");
                }
            });
        }
    });
}

fn run_one(reader: &Reader, seeds: &[PathBuf], work: &Path, minutes: f64) -> String {
    let own = work.join(reader.name);
    let corpus = own.join("corpus");
    if !corpus.is_dir() {
        plant(reader, seeds, &corpus);
    }
    let count = files(&corpus).len();
    if count == 0 {
        return format!("{:<20} no files to begin with", reader.name);
    }
    let finds = own.join("finds");
    let _ = fs::create_dir_all(&finds);
    let begin = Instant::now();
    let end = Duration::from_secs_f64(60.0 * minutes);
    let program = std::env::current_exe().unwrap_or_default();
    let (mut new, mut again) = (Vec::new(), 0);
    let _ = fs::write(own.join("tried"), "0 0 0");
    let mut tried = 0u64;
    let mut reached = String::new();
    while begin.elapsed() < end {
        let left = end - begin.elapsed();
        let mut c = Command::new(&program);
        c.args(["work", reader.name]).arg(&own).arg(left.as_secs_f64().to_string()).env("RAYON_NUM_THREADS", "2");
        let Ok(out) = c.stdin(Stdio::null()).output() else { return format!("{}: does not start", reader.name) };
        let state = fs::read_to_string(own.join("tried")).unwrap_or_default();
        tried += state.split(' ').next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
        reached = state.split_once(' ').map_or(String::new(), |s| s.1.replace(' ', " of "));
        if out.status.success() {
            continue;
        }
        // It ended with this file.
        let said = String::from_utf8_lossy(&out.stderr);
        let why = if said.contains("overflowed its stack") {
            "stack: too deep".to_owned()
        } else if matches!(out.status.code(), Some(FULL | SLOW | 1)) {
            fs::read_to_string(own.join("why")).unwrap_or_default()
        } else {
            format!("{}: {said}", out.status)
        };
        let now = files(&own).into_iter().find(|f| f.file_stem().is_some_and(|s| s == "now"));
        let Some(now) = now else {
            return format!("{}: {why}", reader.name);
        };
        match keep(&finds, &now, &why) {
            Some(sort) => new.push(sort),
            None => again += 1,
        }
    }
    let quiet = own.join("quiet");
    let before: f64 = fs::read_to_string(&quiet).ok().and_then(|q| q.trim().parse().ok()).unwrap_or(0.0);
    let known = new.is_empty() && again == 0;
    let total = if known { before + minutes } else { 0.0 };
    let _ = fs::write(quiet, total.to_string());
    let list: String = new.iter().map(|n| format!("\n    {n}")).collect();
    format!("{:<20} {tried:>9} files, {reached} places, {} new faults, {again} again, {total:.0} min without one{list}", reader.name, new.len())
}

/// Keeps a file that failed, one for each sort of failure. Says which sort if it is new.
fn keep(finds: &Path, file: &Path, why: &str) -> Option<String> {
    let sort = sort_of(why);
    let ending = file.extension().unwrap_or_default().to_string_lossy();
    let name = format!("{:016x}", hash(&sort));
    let to = finds.join(format!("{name}.{ending}"));
    let size = |p: &Path| fs::metadata(p).map_or(u64::MAX, |m| m.len());
    let is_new = !finds.join(format!("{name}.why")).exists();
    // The smallest one says the most.
    if is_new || size(file) < size(&to) {
        let _ = fs::copy(file, &to);
        let _ = fs::write(finds.join(format!("{name}.why")), why);
    }
    is_new.then(|| format!("{sort}  {}", to.display()))
}

/// Damages files until the time is over. Panics are kept and it goes on; whatever ends the process is for `run`.
fn work_on(reader: &Reader, own: &Path, end: Duration) {
    let begin = Instant::now();
    let place = Place::new();
    let watched = watch::start(&own.join("why"), seconds(reader));
    let finds = own.join("finds");
    let mut seen = Seen::new();
    let corpus = own.join("corpus");
    let mut all: Vec<(String, Vec<u8>)> = files(&corpus)
        .into_iter()
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), fs::read(&p).ok()?)))
        .collect();
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut dice = Dice(time.as_nanos() as u64 ^ hash(reader.name));
    let mut tried = 0u64;
    let mut failed = std::collections::HashMap::<String, u32>::new();
    // How long the first ones took, and so how often each gets its turn.
    let mut weight: Vec<f64> = Vec::new();
    let mut round = |name: &str, data: &[u8], seen: &mut Seen, tried: u64| -> (usize, f64) {
        let ending = name.rsplit_once('.').map_or("", |n| n.1);
        let now = own.join(format!("now.{ending}"));
        let _ = fs::write(&now, data);
        if tried.is_multiple_of(64) {
            let (some, of) = seen.count();
            let _ = fs::write(own.join("tried"), format!("{tried} {some} {of}"));
        }
        seen.clear();
        let start = Instant::now();
        let done = place.read(reader, name, data, &watched);
        let took = start.elapsed().as_secs_f64();
        let new = seen.take();
        if let Err(why) = done {
            let count = failed.entry(sort_of(&why)).or_default();
            *count += 1;
            if *count == 1 && let Some(new) = keep(&finds, &now, &why) {
                println!("{new}");
                let _ = fs::write(own.join("log"), fs::read_to_string(own.join("log")).unwrap_or_default() + &new + "\n");
            }
            // It would be found again and again.
            return (0, took);
        }
        let _ = fs::remove_file(&now);
        (new, took)
    };
    for (name, data) in &all {
        // Those from the last time that no longer reach anything new can go.
        let (new, took) = round(name, data, &mut seen, tried);
        tried += 1;
        weight.push(if new == 0 && seen.is_counting() { 0.0 } else { 1.0 / (0.002 + took) });
        if begin.elapsed() > end {
            return;
        }
    }
    let mut lively: Vec<usize> = (0..all.len()).filter(|i| weight[*i] > 0.0).collect();
    if lively.is_empty() {
        lively = (0..all.len()).collect();
        weight.fill(1.0);
    }
    while begin.elapsed() < end {
        // The better of two, and new ones more often.
        let mut pick = || match dice.below(4) {
            0 => lively[lively.len() - 1 - dice.below(lively.len().min(20))],
            _ => lively[dice.below(lively.len())],
        };
        let (a, b) = (pick(), pick());
        let i = if weight[a] >= weight[b] { a } else { b };
        let other = pick();
        let data = damage(&all[i].1, &all[other].1, &mut dice);
        let name = all[i].0.clone();
        let (new, took) = round(&name, &data, &mut seen, tried);
        tried += 1;
        // What grows with each round would leave no time for others.
        if new > 0 && data.len() <= (1 << 18).max(2 * all[i].1.len()) {
            let ending = name.rsplit_once('.').map_or("", |n| n.1);
            let name = format!("{:016x}.{ending}", hash(&data));
            let _ = fs::write(corpus.join(&name), &data);
            lively.push(all.len());
            all.push((name, data));
            weight.push(1.0 / (0.002 + took));
        }
    }
    let (some, of) = seen.count();
    let _ = fs::write(own.join("tried"), format!("{tried} {some} {of}"));
}

/// Takes away all that can go while it still fails in the same way.
fn shrink(reader: &str, file: &Path, out: &Path) {
    let Ok(mut data) = fs::read(file) else { return };
    let ending = file.extension().unwrap_or_default().to_string_lossy();
    let place = Place::new();
    let next = place.0.join(format!("small.{ending}"));
    let fails = |data: &[u8]| -> Option<String> {
        fs::write(&next, data).ok()?;
        one(reader, &next).map(|w| sort_of(&w))
    };
    let Some(sort) = fails(&data) else {
        println!("{}: fine", file.display());
        return;
    };
    let begin = Instant::now();
    let mut size = data.len().div_ceil(2);
    while size > 0 && begin.elapsed() < Duration::from_secs(300) {
        let mut at = 0;
        let mut any = false;
        while at < data.len() && begin.elapsed() < Duration::from_secs(300) {
            let end = (at + size).min(data.len());
            let less = [&data[..at], &data[end..]].concat();
            if fails(&less).as_ref() == Some(&sort) {
                data = less;
                any = true;
            } else {
                at = end;
            }
        }
        if !any || size > data.len() {
            size = if size == 1 { 0 } else { size / 2 };
        }
    }
    let _ = fs::write(out, &data);
    println!("{}: {sort}, {} bytes", out.display(), data.len());
}
