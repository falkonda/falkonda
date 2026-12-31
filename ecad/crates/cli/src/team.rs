//! `ecad parts team`: parts that several people share through a folder or git, without a server of their own.

use crate::Outcome;
use ecad_board::Board;
use ecad_library::{Libraries, own_folder};
use ecad_schematic::Design;
use ecad_team::{Change, Mark, Newer, News, PartNow, Report, Same, Team, Way};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, UNIX_EPOCH};

const WORDS: &str = "join, sync, parts, put, approve, history, take, remove, settle, newer, name and leave";

pub fn team(words: &[&str]) -> Outcome {
    let own = own_folder().ok_or("no folder for own parts is known")?;
    let (what, words) = words.split_first().unwrap_or((&"", &[]));
    let mut words = Words::read(words)?;
    match *what {
        "" => list(&own)?,
        "join" => {
            let name = words.value("--name")?.unwrap_or_default();
            let who = words.value("--as")?.unwrap_or_else(ecad_team::usual_name);
            let address = words.only("ecad parts team join FOLDER-OR-GIT-ADDRESS [--name NAME] [--as YOUR-NAME]")?;
            let (team, report) = Team::join(&own, &address, &name, &who)?;
            println!("joined {} at {}", team.name, team.address);
            println!("{}", counted(&team));
            println!("others read this name beside your changes: {}", if team.who.is_empty() { "none" } else { &team.who });
            tell(&team, &report);
            hidden(&team);
            println!("\nin KiCad, add the libraries in {}", team.folder().display());
        }
        "sync" => {
            let names = words.rest()?;
            let (mut teams, wrong) = Team::all(&own);
            wrong.iter().for_each(|w| eprintln!("warning: {w}"));
            if let Some(name) = names.iter().find(|n| !teams.iter().any(|t| t.name == **n)) {
                return Err(format!("there is no shared library {name}").into());
            }
            teams.retain(|t| names.is_empty() || names.contains(&t.name));
            if teams.is_empty() {
                return Err("no library is shared yet: ecad parts team join FOLDER-OR-GIT-ADDRESS".into());
            }
            let mut is_good = wrong.is_empty();
            for mut team in teams {
                let report = team.sync()?;
                println!("{}: {}", team.name, summary(&report));
                tell(&team, &report);
                is_good &= report.away.is_none();
            }
            return Ok(if is_good { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        "parts" => {
            let mut team = words.team(&own)?;
            let looked_for = words.rest()?.join(" ").to_lowercase();
            looked(&mut team)?;
            for p in team.parts().iter().filter(|p| p.id.to_lowercase().contains(&looked_for)) {
                println!("{}", line_of(p));
            }
        }
        "put" => {
            let (replace, both, to) = (words.has("--replace"), words.has("--both"), words.value("--to")?);
            let project = words.value("--from")?.map(PathBuf::from);
            let mut team = words.team(&own)?;
            let ids = words.rest()?;
            if ids.is_empty() || replace && both {
                return Err("say: ecad parts team put LIBRARY:NAME... [--replace | --both] [--to LIBRARY] [--from PROJECT-FOLDER]".into());
            }
            let folder = project.as_deref().map_or(Path::new("."), |p| if p.is_dir() { p } else { p.parent().unwrap_or(p) });
            let libraries = Libraries::for_project(folder);
            let ids: Vec<String> = ids.iter().map(|id| own_id(&libraries, id)).collect();
            let same = if replace { Same::Replace } else if both { Same::Both } else { Same::Ask };
            looked(&mut team)?;
            let put = team.put(&libraries, &ids, to.as_deref(), same, Some(folder))?;
            put.notes.iter().for_each(|n| eprintln!("warning: {n}"));
            put.same.iter().for_each(|id| println!("{id} is there already, just like this"));
            put.done.iter().for_each(|p| println!("{} {}", if p.is_new { "new:" } else { "changed:" }, p.id));
            for r in &put.refused {
                println!("{} is another part than yours{}. With yours it would be:", r.id, by(&r.who, r.when));
                r.what.iter().for_each(|w| println!("  {w}"));
            }
            if !put.done.is_empty() {
                send(&mut team)?;
            }
            if !put.refused.is_empty() {
                println!("say --replace to change them for all, or --both to keep both");
                return Ok(ExitCode::FAILURE);
            }
        }
        "approve" => {
            let (no, note) = (words.has("--no"), words.value("--note")?.unwrap_or_default());
            let mut team = words.team(&own)?;
            looked(&mut team)?;
            for name in words.some("ecad parts team approve PART... [--note TEXT] [--no]")? {
                let part = team.find(&name)?;
                let ids = team.approve(&part, None, !no, &note)?;
                println!("{}: {}", if no { "not approved any more" } else { "approved" }, ids.join(", "));
            }
            send(&mut team)?;
        }
        "history" => {
            let mut team = words.team(&own)?;
            looked(&mut team)?;
            let part = any_part(&team, &words.only("ecad parts team history PART")?)?;
            for c in team.history(&part) {
                println!("{}", told(&team, &c));
                c.what.iter().for_each(|w| println!("            {w}"));
                for clash in &c.clashes {
                    println!("            {}: {} stays, and not {}", clash.what, clash.stays, clash.other);
                }
            }
        }
        "take" => {
            let mut team = words.team(&own)?;
            looked(&mut team)?;
            let words = words.rest()?;
            let [name, version] = &words[..] else {
                return Err("say: ecad parts team take PART VERSION, as `ecad parts team history PART` shows it".into());
            };
            let part = any_part(&team, name)?;
            team.take(&part, version)?;
            println!("{name} is as it was in {version} again");
            send(&mut team)?;
        }
        "remove" => {
            let mut team = words.team(&own)?;
            looked(&mut team)?;
            for name in words.some("ecad parts team remove PART...")? {
                let part = team.find(&name)?;
                team.remove(&part)?;
                println!("{name} is out of {}. `ecad parts team take` brings it back", team.name);
            }
            send(&mut team)?;
        }
        "settle" => {
            let other = words.has("--other");
            let mut team = words.team(&own)?;
            looked(&mut team)?;
            let name = words.only("ecad parts team settle PART [--other]")?;
            let part = team.find(&name)?;
            team.settle(&part, other)?;
            println!("{name}: {}", if other { "the other one counts now" } else { "it stays as it is" });
            send(&mut team)?;
        }
        "newer" => {
            let write = words.has("--write");
            return newer(&words.rest()?, write);
        }
        "name" => {
            let mut team = words.team(&own)?;
            let who = words.rest()?.join(" ");
            if !who.is_empty() {
                team.call_me(&who)?;
            }
            println!("others read this name beside your changes: {}", if team.who.is_empty() { "none" } else { &team.who });
        }
        "leave" => {
            let even_so = words.has("--even-so");
            let name = words.only("ecad parts team leave NAME [--even-so]")?;
            let team = Team::named(&own, &name)?;
            let words = format!("left {}. Its parts stay at {}", team.name, team.address);
            team.leave(even_so).map_err(|e| format!("{e}. To leave all the same, say --even-so"))?;
            println!("{words}");
        }
        other => return Err(format!("ecad parts team can {WORDS}, not {other}").into()),
    }
    Ok(ExitCode::SUCCESS)
}

/// What stands behind the command, with the options taken out one by one.
struct Words(Vec<String>);

impl Words {
    fn read(words: &[&str]) -> Result<Words, Box<dyn Error>> {
        Ok(Words(words.iter().map(|w| (*w).to_owned()).collect()))
    }

    fn has(&mut self, option: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|w| w != option);
        self.0.len() < before
    }

    fn value(&mut self, option: &str) -> Result<Option<String>, Box<dyn Error>> {
        let Some(at) = self.0.iter().position(|w| w == option) else { return Ok(None) };
        if self.0.get(at + 1).is_none_or(|v| v.starts_with("--")) {
            return Err(format!("{option} needs a word behind it").into());
        }
        self.0.remove(at);
        Ok(Some(self.0.remove(at)))
    }

    /// The library that `--team` names, or the only one.
    fn team(&mut self, own: &Path) -> Result<Team, Box<dyn Error>> {
        if let Some(name) = self.value("--team")? {
            return Ok(Team::named(own, &name)?);
        }
        let all = ecad_library::team::teams(own);
        match &all[..] {
            [] => Err("no library is shared yet: ecad parts team join FOLDER-OR-GIT-ADDRESS".into()),
            [one] => Ok(Team::open(&one.folder)?),
            _ => {
                let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
                Err(format!("say which library with --team: {}", names.join(", ")).into())
            }
        }
    }

    fn rest(&self) -> Result<Vec<String>, Box<dyn Error>> {
        match self.0.iter().find(|w| w.starts_with("--")) {
            Some(other) => Err(format!("unknown option '{other}'").into()),
            None => Ok(self.0.clone()),
        }
    }

    fn some(&self, say: &str) -> Result<Vec<String>, Box<dyn Error>> {
        let all = self.rest()?;
        if all.is_empty() { Err(format!("say: {say}").into()) } else { Ok(all) }
    }

    fn only(&self, say: &str) -> Result<String, Box<dyn Error>> {
        match &self.rest()?[..] {
            [one] => Ok(one.clone()),
            _ => Err(format!("say: {say}").into()),
        }
    }
}

fn ago(when: u64) -> String {
    let words = ecad_earlier::ago(UNIX_EPOCH + Duration::from_secs(when));
    words.strip_prefix('L').map_or(words.clone(), |rest| format!("l{rest}"))
}

/// ` by Anna, 3 days ago`
fn by(who: &str, when: u64) -> String {
    if who.is_empty() { format!(", {}", ago(when)) } else { format!(" by {who}, {}", ago(when)) }
}

fn way(c: &Change) -> &'static str {
    match (c.way, &c.version) {
        (Way::Together, None) | (_, None) => "taken out",
        (Way::Together, _) => "two changes put together",
        (Way::Outside, _) => "changed with another program",
        (Way::Back, _) => "an older version again",
        (Way::Made, _) if c.after.is_empty() => "new",
        (Way::Made, _) => "changed",
    }
}

fn approved(mark: &Mark) -> String {
    let note = if mark.note.is_empty() { String::new() } else { format!(": {}", mark.note) };
    format!("approved{}{note}", by(&mark.who, mark.when))
}

fn told(team: &Team, c: &Change) -> String {
    let good = team.approval(c).map_or(String::new(), |m| format!("  ({})", approved(m)));
    format!("{}  {}{}{good}", &c.id[..10], way(c), by(&c.who, c.when))
}

fn line_of(p: &PartNow) -> String {
    let kind = if p.is_symbol { "" } else { "  (footprint)" };
    let state = match (&p.approved, p.was_approved) {
        _ if !p.clashes.is_empty() => "to look at: two people changed the same thing".to_owned(),
        (Some(m), _) => approved(m),
        (None, true) => "changed since it was approved".to_owned(),
        (None, false) => String::new(),
    };
    format!("{}{kind}\t{}{}\t{state}", p.id, way(&p.change), by(&p.change.who, p.change.when)).trim_end().to_owned()
}

fn counted(team: &Team) -> String {
    let parts = team.parts();
    let symbols = parts.iter().filter(|p| p.is_symbol).count();
    let good = parts.iter().filter(|p| p.approved.is_some()).count();
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    format!("{} and {}, {good} approved", count(symbols, "symbol"), count(parts.len() - symbols, "footprint"))

}

/// Takes in what was changed with other programs in the copy, before something is done with it.
fn looked(team: &mut Team) -> Result<(), Box<dyn Error>> {
    team.look()?.1.iter().for_each(|n| eprintln!("warning: {n}"));
    Ok(())
}

fn send(team: &mut Team) -> Result<(), Box<dyn Error>> {
    let report = team.sync()?;
    tell(team, &report);
    Ok(())
}

fn summary(report: &Report) -> String {
    let count = |n: usize| if n == 1 { "1 change".to_owned() } else { format!("{n} changes") };
    match (report.brought.len(), report.sent) {
        _ if report.away.is_some() => "away just now, your copy goes on working".to_owned(),
        (0, 0) => "nothing new".to_owned(),
        (new, 0) => format!("{} came", count(new)),
        (0, sent) => format!("{} went to the others", count(sent)),
        (new, sent) => format!("{} came, {} went to the others", count(new), count(sent)),
    }
}

fn tell(team: &Team, report: &Report) {
    for b in &report.brought {
        let what = if b.is_gone { "taken out" } else if b.is_new { "new" } else { "changed" };
        println!("  {} {what}{}", b.id, by(&b.who, b.when));
        b.what.iter().for_each(|w| println!("    {w}"));
    }
    for p in &report.clashes {
        println!("  {}: two people changed the same thing, look at it", p.id);
        p.clashes.iter().for_each(|c| println!("    {}: {} stays, and not {}", c.what, c.stays, c.other));
        println!("    ecad parts team settle {} [--other]", p.id);
    }
    report.notes.iter().for_each(|n| eprintln!("warning: {n}"));
    if let Some(why) = &report.away {
        let waiting = match team.waiting() {
            0 => String::new(),
            1 => ". 1 change of yours waits here".to_owned(),
            n => format!(". {n} changes of yours wait here"),
        };
        eprintln!("warning: {} is away: {why}{waiting}", team.name);
    }
}

fn hidden(team: &Team) {
    for name in team.hidden(&Libraries::for_project(Path::new("."))) {
        eprintln!("warning: another library of yours is called {name}, too, so that one is used and not the shared one");
    }
}

fn list(own: &Path) -> Result<(), Box<dyn Error>> {
    let (mut teams, wrong) = Team::all(own);
    wrong.iter().for_each(|w| eprintln!("warning: {w}"));
    if teams.is_empty() && wrong.is_empty() {
        println!("no library is shared yet: ecad parts team join FOLDER-OR-GIT-ADDRESS");
    }
    for team in &mut teams {
        looked(team)?;
        println!("{}  {}", team.name, team.address);
        println!("  {}", counted(team));
        let looked = team.synced.map_or("never".to_owned(), ago);
        println!("  last brought together {looked}; you are {}", if team.who.is_empty() { "nameless" } else { &team.who });
        if let Some(why) = &team.away {
            println!("  away: {why}");
        }
        if team.waiting() > 0 {
            println!("  changes of yours that others have not got yet: {}", team.waiting());
        }
        for p in team.parts().iter().filter(|p| !p.clashes.is_empty()) {
            println!("  to look at: {}, as two people changed the same thing", p.id);
        }
        hidden(team);
    }
    Ok(())
}

/// `LM358` among the own parts is meant if no library is named.
fn own_id(libraries: &Libraries, name: &str) -> String {
    if name.contains(':') {
        return name.to_owned();
    }
    let id = format!("{}:{name}", ecad_library::OWN_LIBRARY);
    let is_there = libraries.symbol(&id).is_ok() || libraries.footprint(&id).is_ok();
    if is_there { id } else { name.to_owned() }
}

/// A part, also one that was taken out.
fn any_part(team: &Team, name: &str) -> Result<String, Box<dyn Error>> {
    team.find(name).or_else(|why| team.find_gone(name).ok_or(why)).map_err(Into::into)
}

/// Parts of a design that are newer in the library.
fn newer(words: &[String], write: bool) -> Outcome {
    let Some((design, only)) = words.split_first() else {
        return Err("say: ecad parts team newer DESIGN [LIBRARY:NAME...] [--write]".into());
    };
    let path = Path::new(design);
    // A project stands for its schematic and its board.
    let files: Vec<PathBuf> = match path.extension().and_then(|e| e.to_str()) {
        Some("kicad_pro") => ["kicad_sch", "kicad_pcb"].iter().map(|e| path.with_extension(e)).filter(|p| p.exists()).collect(),
        _ => vec![path.to_owned()],
    };
    let libraries = Libraries::for_project(path.parent().unwrap_or(Path::new("")));
    let teams = ecad_team::teams_of(&libraries);
    let mut open = 0;
    for file in files {
        // Those that are named, or all that nothing speaks against.
        let wanted = |all: &[Newer]| -> Vec<String> {
            let is_it = |n: &&Newer| n.news != News::Gone && if only.is_empty() { n.is_easy() } else { only.contains(&n.id) };
            all.iter().filter(is_it).map(|n| n.id.clone()).collect()
        };
        let name = file.display().to_string();
        let (all, taken) = if file.extension().is_some_and(|e| e == "kicad_pcb") {
            let mut board = Board::open(&file).map_err(|e| format!("{name}: {e}"))?;
            let all = ecad_team::of_board(&teams, &libraries, &board);
            let ids = if write { wanted(&all) } else { Vec::new() };
            if ecad_team::take_in_board(&libraries, &mut board, &ids)? > 0 {
                crate::files::save(&board, &file)?;
            }
            (all, ids)
        } else {
            let mut design = Design::load(&file).map_err(|e| format!("{name}: {e}"))?;
            let all = ecad_team::of_design(&teams, &libraries, &design);
            let ids = if write { wanted(&all) } else { Vec::new() };
            let old = crate::around::texts(&design);
            if ecad_team::take_in_design(&libraries, &mut design, &ids)? > 0 {
                crate::around::save(&design, &old)?;
                crate::parts::keep_with(&design, &file)?;
            }
            (all, ids)
        };
        for n in &all {
            let is_in = taken.contains(&n.id);
            open += usize::from(!is_in);
            show(n, &name, is_in);
        }
        if all.is_empty() {
            println!("{name}: nothing is newer in a shared library");
        }
    }
    Ok(if open == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn show(n: &Newer, file: &str, is_in: bool) {
    let names = if n.places.len() > 6 { format!("{} and more", n.places[..6].join(", ")) } else { n.places.join(", ") };
    let what = match n.news {
        _ if is_in => "taken in",
        News::Newer => "newer in the library",
        News::Changed => "changed in this design, or in a way that the library never had",
        News::Gone => "not in the library any more",
    };
    println!("{file}: {} ({names}): {what}{}", n.id, by(&n.who, n.when));
    n.what.iter().for_each(|w| println!("  {w}"));
    n.care.iter().for_each(|w| println!("  look after it: {w}"));
    if let Some(mark) = &n.approved {
        println!("  {}", approved(mark));
    }
}
