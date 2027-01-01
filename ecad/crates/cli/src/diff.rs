use crate::bench::Options;
use ecad_behaviour::{Behaviour, Shift, Turn, headline, shifts};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_diff::{Change, Did, State, What, between, commits, same, summary};
use ecad_earlier::Store;
use ecad_roles::{Pins, Roles};
use ecad_schematic::Design;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

/// `ecad diff OLD NEW` or `ecad diff FILE [--git COMMIT | --back N]`, with `[--all] [--json]`, and
/// `--does [--supply NET=VOLTS] [--load NET|PART=AMPS] [--around CELSIUS] [--wind M/S]` for what a board does
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let (mut other, mut commit, mut back, mut all, mut json) = (None, None, None, false, false);
    let (mut does, mut told) = (false, Vec::new());
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--all" => all = true,
            "--json" => json = true,
            "--does" => does = true,
            "--supply" | "--load" | "--around" | "--wind" => {
                does = true;
                told.push([word, words.next().ok_or_else(|| format!("{word} needs a value"))?]);
            }
            "--git" => commit = Some(*words.next().ok_or("--git needs a commit, a tag or a branch")?),
            "--back" => {
                let n: usize = words.next().and_then(|n| n.parse().ok()).ok_or("--back needs the number of a version")?;
                back = Some(n);
            }
            _ if word.starts_with("--") => return Err(format!("unknown option {word}").into()),
            _ if other.is_none() => other = Some(word),
            _ => return Err(format!("what is {word}?").into()),
        }
    }
    let path = Path::new(file);
    if let (Some(new), None, None, false) = (other, commit, back, does)
        && [path, Path::new(new)].iter().any(|p| crate::factory::is_one(p))
    {
        return crate::factory::diff(path, Path::new(new), all, json);
    }
    let (old, new, since) = match (other, commit, back) {
        (Some(new), None, None) => (State::open(path).map_err(String::from)?, State::open(Path::new(new)).map_err(String::from)?, None),
        (Some(_), ..) => return Err("two files need neither --git nor --back".into()),
        (None, Some(commit), None) => (State::of_git(path, commit).map_err(String::from)?, State::open(path).map_err(String::from)?, Some(commit.to_owned())),
        (None, None, None) if !commits(path, 1).is_empty() => {
            (State::of_git(path, "HEAD").map_err(String::from)?, State::open(path).map_err(String::from)?, Some("the last commit".to_owned()))
        }
        (None, None, back) => {
            let store = Store::here().ok_or("there is no folder to keep versions in")?;
            let version = store.versions(path).into_iter().nth(back.unwrap_or(1).checked_sub(1).ok_or("versions count from 1")?);
            let version = version.ok_or("there is no such earlier version. Name two files, or a commit with --git")?;
            (State::of_texts(path, version.read()?).map_err(String::from)?, State::open(path).map_err(String::from)?, Some(version.age().english().to_lowercase()))
        }
        _ => return Err("take either --git or --back".into()),
    };
    let found = between(&old, &new).map_err(String::from)?;
    let doing = if does { Some(doing(old, new, path, &told, all)?) } else { None };
    let shown: Vec<&Change> = found.iter().filter(|c| all || !c.only_looks).collect();
    if json {
        if let Some(why) = doing.as_ref().and_then(|d| d.trouble.as_ref()) {
            eprintln!("Neither can be powered up: {why}");
        }
        println!("{}", as_json(&shown, doing.as_ref().map_or(&[], |d| &d.shifts)));
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(since) = since {
        println!("since {since}:");
    }
    let mut kind = None;
    for c in &shown {
        if kind != Some(c.kind) {
            println!("{}", c.kind.name().english());
            kind = Some(c.kind);
        }
        let sign = match c.did {
            Did::Added => '+',
            Did::Removed => '-',
            Did::Changed => ' ',
        };
        let words = if c.words.is_empty() { String::new() } else { format!(": {}", c.words.english()) };
        println!("  {sign} {}{words}", c.name.english());
    }
    let shown: Vec<Change> = shown.into_iter().cloned().collect();
    println!("{}", summary(&shown).english());
    match found.len() - shown.len() {
        0 => {}
        n => println!("{n} more only look different: --all shows them"),
    }
    if let Some(doing) = doing {
        println!();
        doing.print();
    }
    Ok(ExitCode::SUCCESS)
}

/// What the new version of a board does differently.
struct Doing {
    shifts: Vec<Shift>,
    /// Why neither of them can be powered up.
    trouble: Option<String>,
}

fn doing(old: State, new: State, path: &Path, told: &[[&str; 2]], all: bool) -> Result<Doing, Box<dyn std::error::Error>> {
    let board = |s: State| match s.what {
        What::Board(mut board) => {
            // Its rules are those of its own time.
            if let Some(project) = s.project {
                board.beside.settings = Some(project.into());
            }
            Ok(*board)
        }
        What::Pages(_) => Err("--does is about boards: name a .kicad_pcb, as only a board can be powered up"),
    };
    let boards = [board(old)?, board(new)?];
    let same = same(&boards[0], &boards[1]);
    // What is said about a net or a part counts for each version that has it.
    let mut settings = [Settings::default(), Settings::default()];
    let roles = boards.each_ref().map(Roles::of);
    for words in told {
        let options = Options::read(words)?;
        let own = [0, 1].map(|i| options.settings(&boards[i], &roles[i]));
        if let [Err(why), Err(_)] = own {
            return Err(why.into());
        }
        for (all, own) in settings.iter_mut().zip(own.into_iter().map(Result::ok)) {
            let Some(own) = own else { continue };
            all.volts.extend(own.volts);
            all.loads.extend(own.loads);
            all.parts.extend(own.parts);
            all.heat.extend(own.heat);
            match words[0] {
                "--around" => all.around = own.around,
                "--wind" => all.wind = own.wind,
                _ => {}
            }
        }
    }
    let schematic = path.with_extension("kicad_sch");
    let is_missing = |b: &Board| b.footprints.iter().any(|f| Pins::are_missing(b, f));
    let design = (schematic.exists() && boards.iter().any(is_missing)).then(|| Design::load(&schematic).ok()).flatten();
    let never = AtomicBool::new(false);
    let mut both = boards.into_iter().zip(&settings).map(|(b, s)| Behaviour::of(b, design.as_ref(), s, &never));
    let (Some(Some(old)), Some(Some(new))) = (both.next(), both.next()) else { return Err("this was stopped".into()) };
    let trouble = match (&old.report, &new.report) {
        (Err(_), Err(why)) => Some(String::from(why.clone())),
        _ => None,
    };
    Ok(Doing { shifts: shifts(&old, &new, &same, all), trouble })
}

impl Doing {
    fn print(&self) {
        println!("What it does");
        if let Some(why) = &self.trouble {
            println!("  Neither can be powered up: {why}. So only fast signals were compared");
        }
        let mut kind = None;
        for s in &self.shifts {
            if kind != Some(s.kind) {
                println!("  {}", s.kind.name().english());
                kind = Some(s.kind);
            }
            let sign = match s.turn {
                Turn::Better => '+',
                Turn::Worse => '!',
                Turn::Other => ' ',
            };
            let guess = if s.is_guess { " (rests on a guess)" } else { "" };
            println!("  {sign} {}: {}{guess}", s.name.english(), s.words().english());
        }
        println!("{}", headline(&self.shifts).english());
        if self.shifts.iter().any(|s| s.is_guess) {
            println!("What nobody told is guessed alike for both versions. --supply and --load tell it");
        }
    }
}

fn as_json(all: &[&Change], does: &[Shift]) -> String {
    let text = |s: &str| {
        let mut out = String::from("\"");
        for c in s.chars() {
            match c {
                '"' | '\\' => out.extend(['\\', c]),
                c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
                c => out.push(c),
            }
        }
        out + "\""
    };
    let one = |c: &&Change| {
        let did = match c.did {
            Did::Added => "added",
            Did::Removed => "removed",
            Did::Changed => "changed",
        };
        let (kind, name, words) = (text(c.kind.name().english()), text(c.name.english()), text(c.words.english()));
        format!("{{\"kind\": {kind}, \"did\": \"{did}\", \"name\": {name}, \"words\": {words}, \"only_looks\": {}}}", c.only_looks)
    };
    let number = |n: Option<f64>| n.filter(|n| n.is_finite()).map_or("null".to_owned(), |n| format!("{n:e}"));
    let shift = |s: &Shift| {
        let turn = match s.turn {
            Turn::Better => "better",
            Turn::Worse => "worse",
            Turn::Other => "changed",
        };
        let (kind, name, words, unit) = (text(s.kind.name().english()), text(s.name.english()), text(s.words().english()), text(s.unit));
        let (before, after) = (number(s.before), number(s.after));
        format!(
            "{{\"kind\": {kind}, \"did\": \"{turn}\", \"name\": {name}, \"words\": {words}, \"before\": {before}, \
             \"after\": {after}, \"unit\": {unit}, \"is_guess\": {}, \"is_little\": {}}}",
            s.is_guess, s.is_little
        )
    };
    let all: Vec<String> = all.iter().map(one).chain(does.iter().map(shift)).collect();
    format!("[{}]", all.join(",\n "))
}
