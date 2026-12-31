//! How long each command takes, and how much memory: on one board, or beside an older version of the program.
//!
//! `ecad-compare --times [--only STEP,STEP] [--rounds N] [--limit SECONDS] [--against OLD] OUT BOARD...`
//!
//! `ECAD` names the program, `ecad` beside this one by default. The best of N runs counts (3 by default), as what
//! else the computer does only ever makes a run longer. With `--against`, both programs take turns, so that both have
//! the same luck. It then also looks whether both say and write the same, and names what got slower by more
//! than a fifth: as a warning where GitHub runs it. `OUT/times.tsv` has all numbers.

use crate::probe::Failure;
use crate::whole::{self, STEPS};
use std::collections::{BTreeMap, hash_map::DefaultHasher};
use std::fmt::Write as _;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// Slower by this counts as slower.
const SLOWER: f64 = 1.2;
/// Less than this nobody feels, and it is not measured well, in seconds.
const LEAST: f64 = 0.03;
/// Runs of both before something is called slower.
const SURE: usize = 9;

pub struct Options {
    pub only: Vec<String>,
    pub rounds: usize,
    pub limit: Duration,
    pub against: Option<PathBuf>,
}

/// The best runs of one program.
#[derive(Clone)]
struct Best {
    how: &'static str,
    seconds: f64,
    /// Of all processor cores together.
    work: f64,
    megabytes: u64,
    /// What it said and wrote.
    result: BTreeMap<String, u64>,
}

struct Line {
    board: String,
    step: &'static str,
    now: Best,
    old: Option<Best>,
}

impl Line {
    fn is_slower(&self) -> bool {
        self.old.as_ref().is_some_and(|o| o.how == self.now.how && self.now.seconds > (o.seconds * SLOWER).max(o.seconds + LEAST))
    }

    /// The first file that is not the same.
    fn other(&self) -> Option<&str> {
        let old = self.old.as_ref()?;
        let names = self.now.result.keys().chain(old.result.keys());
        names.into_iter().find(|n| self.now.result.get(*n) != old.result.get(*n)).map(String::as_str)
    }
}

pub fn run(out: &Path, boards: &[&Path], options: &Options) -> Result<ExitCode, Failure> {
    let program = fs::canonicalize(whole::program()?)?;
    let against = options.against.as_ref().map(fs::canonicalize).transpose()?;
    fs::create_dir_all(out)?;
    let out = fs::canonicalize(out)?;
    let mut lines = Vec::new();
    for board in boards {
        let name = board.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let work = out.join("work").join(&name);
        whole::copy(board.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")), &work)?;
        let board = work.join(board.file_name().ok_or("this is no board")?);
        let words = Words::of(&board)?;
        for (step, line) in STEPS.iter().filter(|s| options.only.is_empty() || options.only.iter().any(|o| o == s.0)) {
            let Some(args) = words.fill(line) else { continue };
            let mut own = Line { board: name.clone(), step, now: once(step, &program, &args, &words.out, options)?, old: None };
            let mut rounds = 1;
            loop {
                if let Some(against) = &against {
                    let new = once(step, against, &args, &words.out, options)?;
                    own.old = Some(own.old.map_or(new.clone(), |o| better(o, new)));
                }
                // What takes long is measured well by one run.
                let is_long = own.now.seconds > 20.0;
                let enough = if own.is_slower() { SURE.min(if is_long { 3 } else { SURE }) } else if is_long { 1 } else { options.rounds };
                if rounds >= enough || own.now.how == "never ended" {
                    break;
                }
                own.now = better(own.now, once(step, &program, &args, &words.out, options)?);
                rounds += 1;
            }
            println!("{}", tell(&own));
            lines.push(own);
        }
        fs::remove_dir_all(&work)?;
    }
    let mut table = String::from("board\tstep\tended\tseconds\twork\tMB\told seconds\told work\told MB\tother\n");
    for l in &lines {
        let _ = write!(table, "{}\t{}\t{}\t{:.3}\t{:.2}\t{}", l.board, l.step, l.now.how, l.now.seconds, l.now.work, l.now.megabytes);
        if let Some(o) = &l.old {
            let _ = write!(table, "\t{:.3}\t{:.2}\t{}\t{}", o.seconds, o.work, o.megabytes, l.other().unwrap_or(""));
        }
        table.push('\n');
    }
    fs::write(out.join("times.tsv"), table)?;
    let is_on_github = std::env::var_os("GITHUB_ACTIONS").is_some();
    let slower: Vec<&Line> = lines.iter().filter(|l| l.is_slower()).collect();
    for l in &slower {
        println!("{}slower: {}", if is_on_github { "::warning::" } else { "" }, tell(l));
    }
    println!("{} runs, {} got slower by more than a fifth", lines.len(), slower.len());
    Ok(ExitCode::SUCCESS)
}

fn tell(l: &Line) -> String {
    let (n, mut text) = (&l.now, format!("{:<26} {:<12}", l.board.chars().take(26).collect::<String>(), l.step));
    if let Some(o) = &l.old {
        let _ = write!(text, "{:>8.2} s {:>6} MB  →", o.seconds, o.megabytes);
    }
    let _ = write!(text, "{:>8.2} s {:>6} MB  {:>7.1} s of work", n.seconds, n.megabytes, n.work);
    if let Some(o) = &l.old {
        let _ = write!(text, "  ×{:.2}", n.seconds / o.seconds.max(1e-3));
    }
    if n.how != "well" {
        let _ = write!(text, "  {}", n.how);
    }
    l.other().iter().for_each(|f| _ = write!(text, "  OTHER: {f}"));
    text
}

fn better(a: Best, b: Best) -> Best {
    let result = if a.result == b.result { a.result } else { a.result.into_iter().filter(|(k, v)| b.result.get(k) == Some(v)).collect() };
    Best {
        how: b.how,
        seconds: a.seconds.min(b.seconds),
        work: a.work.min(b.work),
        megabytes: a.megabytes.min(b.megabytes),
        result,
    }
}

fn once(step: &'static str, program: &Path, args: &[String], out: &Path, options: &Options) -> Result<Best, Failure> {
    // What a step made is needed by later ones, so it goes only when the same step comes again.
    let kept = out.with_extension("made");
    let _ = fs::remove_dir_all(out);
    fs::create_dir_all(out)?;
    fs::create_dir_all(&kept)?;
    let before = work_of_children();
    let ended = whole::watch(step, program, args, out, options.limit)?;
    let work = work_of_children() - before;
    let mut result = BTreeMap::new();
    read(out, "", &mut result)?;
    if step == "fill" {
        fs::copy(out.join("filled.kicad_pcb"), kept.join("filled.kicad_pcb"))?;
    }
    Ok(Best { how: ended.how, seconds: ended.seconds, work, megabytes: ended.megabytes, result })
}

fn read(folder: &Path, under: &str, all: &mut BTreeMap<String, u64>) -> Result<(), Failure> {
    for e in fs::read_dir(folder)?.flatten() {
        let name = format!("{under}{}", e.file_name().to_string_lossy());
        if e.file_type()?.is_dir() {
            read(&e.path(), &format!("{name}/"), all)?;
        } else {
            let mut h = DefaultHasher::new();
            let bytes = fs::read(e.path())?;
            // What a command says about its own time is not a result.
            if e.path().extension().is_some_and(|e| e == "err") { timeless(&bytes).hash(&mut h) } else { bytes.hash(&mut h) }
            all.insert(name, h.finish());
        }
    }
    Ok(())
}

/// A text without its times, such as "6.6s" or "12 ms".
fn timeless(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let is_unit = |w: &str| matches!(w.trim_matches(|c: char| !c.is_alphanumeric()), "s" | "ms" | "seconds");
    let mut words: Vec<&str> = text.split([' ', '\n']).collect();
    for i in 0..words.len() {
        let is_number = words[i].starts_with(|c: char| c.is_ascii_digit());
        let unit = words[i].trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        if is_number && (is_unit(unit) || unit.is_empty() && words.get(i + 1).is_some_and(|w| is_unit(w))) {
            words[i] = "";
        }
    }
    words.join(" ")
}

/// Seconds that all programs which this one has started and seen end have worked. Linux only, else 0.
fn work_of_children() -> f64 {
    let text = fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after = text.rsplit(')').next().unwrap_or("");
    // Fields 16 and 17, in hundredths, and the first after the name is the third.
    after.split_whitespace().skip(13).take(2).filter_map(|n| n.parse::<f64>().ok()).sum::<f64>() / 100.0
}

/// What stands for what in the lines of [`STEPS`].
struct Words {
    all: Vec<(&'static str, Option<String>)>,
    out: PathBuf,
}

impl Words {
    fn of(board: &Path) -> Result<Words, Failure> {
        let read = ecad_board::Board::open(board)?;
        let parts = || read.footprints.iter().filter(|f| !f.pads.is_empty() && !f.reference().contains(['*', ' ']) && !f.reference().is_empty());
        let large = parts().max_by_key(|f| f.pads.len());
        // One in the middle of the list, or nearly all small parts of some boards would be special.
        let small: Vec<_> = parts().filter(|f| f.pads.len() == 2).collect();
        let small = small.get(small.len() / 2);
        let page = board.with_extension("kicad_sch");
        let out = board.parent().ok_or("this is no board")?.with_extension("out");
        let text = |p: &Path| Some(p.to_string_lossy().into_owned());
        let all = vec![
            ("{b}", text(board)),
            ("{s}", text(&page).filter(|_| page.exists())),
            ("{o}", text(&out)),
            ("{made}", text(&out.with_extension("made"))),
            ("{large}", large.map(|f| f.reference().to_owned())),
            ("{small}", small.map(|f| f.reference().to_owned())),
        ];
        Ok(Words { all, out })
    }

    /// `None` if the design has no such thing.
    fn fill(&self, line: &str) -> Option<Vec<String>> {
        let word = |w: &str| {
            let mut w = w.to_owned();
            for (name, stands) in &self.all {
                if w.contains(name) {
                    w = w.replace(name, stands.as_deref()?);
                }
            }
            Some(w)
        };
        line.split(' ').map(word).collect()
    }
}
