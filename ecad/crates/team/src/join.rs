//! Joining a shared library, or starting one.

use crate::ledger::Ledger;
use crate::{Error, Report, Team, failed, git, part, sync, write};
use ecad_library::Libraries;
use ecad_library::team::{TEAMS, teams};
use ecad_parts::file_name;
use serde_json::json;
use std::path::{Path, PathBuf};

/// What others may call the person at this computer, until somebody says otherwise.
pub fn usual_name() -> String {
    let of_system = || ["USER", "USERNAME", "LOGNAME"].iter().find_map(|n| std::env::var(n).ok()).filter(|n| !n.is_empty());
    git::own_name().or_else(of_system).unwrap_or_default()
}

impl Team {
    /// Joins the library at this address, a folder or a git repository, or starts one there with this name. `own` is the
    /// folder for own parts, `who` is what others read beside changes. Gives also what the first look found.
    pub fn join(own: &Path, address: &str, name: &str, who: &str) -> Result<(Team, Report), Error> {
        let address = address.trim();
        if address.is_empty() {
            return Err("say the folder or the git address that all of you can reach".to_owned().into());
        }
        let is_git = git::is_address(address);
        let place = if is_git { address.to_owned() } else { folder_for(Path::new(address), name)? };
        if let Some(team) = teams(own).into_iter().filter_map(|t| Team::peek(&t.folder).ok()).find(|t| t.address == place) {
            return Err(format!("you have already joined {}", team.name).into());
        }
        // Two people can start the same one at once. Then the second one finds that of the first.
        let mut last = None;
        for _ in 0..3 {
            match Team::try_join(own, &place, is_git, name, who) {
                Ok(done) => return Ok(done),
                Err(e) => last = Some(e),
            }
            if !is_git {
                break;
            }
        }
        Err(last.unwrap_or_else(|| "nothing was found".to_owned().into()))
    }

    fn try_join(own: &Path, place: &str, is_git: bool, name: &str, who: &str) -> Result<(Team, Report), Error> {
        let all = own.join(TEAMS);
        std::fs::create_dir_all(&all).map_err(failed(&all))?;
        // A folder that is made out of sight, so that half a library is never seen.
        let new = all.join(format!(".new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new).map_err(failed(&new))?;
        let made = make(own, &new, place, is_git, name, who);
        if made.is_err() {
            let _ = std::fs::remove_dir_all(&new);
        }
        let folder = made?;
        let mut team = Team::open(&folder)?;
        match team.sync() {
            Ok(Report { away: None, .. }) if team.away.is_some() => unreachable!("one is told as the other"),
            Ok(report) if report.away.is_none() => Ok((team, report)),
            failed => {
                drop(team);
                let _ = std::fs::remove_dir_all(&folder);
                Err(failed.err().unwrap_or_else(|| "the library cannot be reached".to_owned().into()))
            }
        }
    }

    /// Goes out of the library. Its parts stay with the others and leave this computer; designs keep the copies that they
    /// have of them. Refused while changes wait to be sent, unless `even_so`.
    pub fn leave(self, even_so: bool) -> Result<(), Error> {
        if self.lock.is_none() {
            return Err("this library was only opened to be read".to_owned().into());
        }
        if !self.unsent.is_empty() && !even_so {
            let what = if self.unsent.len() == 1 { "1 change" } else { &format!("{} changes", self.unsent.len()) };
            return Err(format!("{what} of yours never reached the others and would be lost").into());
        }
        let folder = self.folder.clone();
        drop(self);
        std::fs::remove_dir_all(&folder).map_err(failed(&folder))
    }

    /// Libraries in here that nobody sees, as others with the same name come first.
    pub fn hidden(&self, libraries: &Libraries) -> Vec<String> {
        let mut all: Vec<&str> = self.known.parts.keys().filter_map(|p| part::split(p)).map(|p| p.library).collect();
        all.dedup();
        let is_other = |name: &&str| {
            let rows = libraries.symbols.iter().chain(&libraries.footprints);
            rows.filter(|l| l.name == *name).any(|l| l.path.as_ref().is_none_or(|p| !p.starts_with(&self.folder)))
        };
        let mut out: Vec<String> = all.into_iter().filter(is_other).map(str::to_owned).collect();
        out.sort();
        out.dedup();
        out
    }
}

/// The copy with all but its parts. Gives its folder.
fn make(own: &Path, new: &Path, place: &str, is_git: bool, name: &str, who: &str) -> Result<PathBuf, Error> {
    let there = match is_git {
        true => {
            let clone = new.join(git::CLONE);
            git::clone(place, &clone)?;
            clone
        }
        false => PathBuf::from(place),
    };
    let card = Ledger::card(&there).map_err(failed(&there))?;
    let (id, name) = match card {
        Some(card) => card,
        None => {
            let id = ecad_edit::new_id().replace('-', "");
            let name = if name.trim().is_empty() { name_of(place) } else { name.trim().to_owned() };
            if !is_git {
                Ledger::at(&there).write_card(&id, &name).map_err(failed(&there))?;
            }
            // Somebody else may have been first by the blink of an eye.
            if is_git { (id, name) } else { sync::reach(&there)? }
        }
    };
    if let Some(known) = teams(own).into_iter().find(|t| t.id == id) {
        return Err(format!("you have already joined {}", known.name).into());
    }
    Ledger::at(new).write_card(&id, &name).map_err(failed(new))?;
    let here = json!({ "address": place, "git": is_git, "who": who.trim() }).to_string();
    let path = new.join(crate::HERE);
    write(&path, here.as_bytes()).map_err(failed(&path))?;
    let base = own.join(TEAMS).join(file_name(&name));
    let free = std::iter::once(base.clone()).chain((2..).map(|n| base.with_file_name(format!("{}_{n}", file_name(&name)))));
    let folder = free.into_iter().find(|f| !f.exists()).unwrap_or(base);
    std::fs::rename(new, &folder).map_err(failed(&folder))?;
    Ok(folder)
}

/// `parts` of `https://example.com/us/parts.git`.
fn name_of(place: &str) -> String {
    let place = place.trim_end_matches(['/', '\\']);
    let last = place.rsplit(['/', '\\', ':']).next().unwrap_or(place).trim_end_matches(".git");
    if last.is_empty() { "Team".to_owned() } else { last.to_owned() }
}

/// Where in a folder the library is or can be: itself if it holds one or is empty, else a new folder in it, so that nothing
/// is spread between the files of others.
fn folder_for(folder: &Path, name: &str) -> Result<String, Error> {
    let folder = std::path::absolute(folder).map_err(failed(folder))?;
    let text = |f: &Path| f.to_string_lossy().into_owned();
    if !folder.is_dir() {
        // Its parent has to be there: a drive that is not plugged in must not become a folder on the disk.
        return match folder.parent().is_some_and(Path::is_dir) && std::fs::create_dir(&folder).is_ok() {
            true => Ok(text(&folder)),
            false => Err(format!("the folder {} is not there", folder.display()).into()),
        };
    }
    let is_library = |f: &Path| f.join(crate::ledger::FOLDER).join("library.json").is_file();
    if is_library(&folder) {
        return Ok(text(&folder));
    }
    let inside: Vec<PathBuf> = std::fs::read_dir(&folder).map_err(failed(&folder))?.filter_map(|e| Some(e.ok()?.path())).collect();
    let is_hidden = |f: &Path| f.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    let shared: Vec<&PathBuf> = inside.iter().filter(|f| is_library(f)).collect();
    if let [one] = shared[..] {
        return Ok(text(one));
    }
    let has_parts = !part::all_in(&folder).map_err(failed(&folder))?.0.is_empty();
    if has_parts || inside.iter().all(|f| is_hidden(f)) {
        return Ok(text(&folder));
    }
    let own = if name.trim().is_empty() { "Parts".to_owned() } else { file_name(name) };
    let new = folder.join(own);
    match new.exists() {
        true => folder_for(&new, name),
        false => std::fs::create_dir(&new).map(|()| text(&new)).map_err(failed(&new)),
    }
}
