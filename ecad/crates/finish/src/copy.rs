//! A whole project under another name and in another place: "Save as" in the window, `ecad copy` as a command.
//!
//! What belongs to a project is found by what its files name: sheets, libraries, drawing frames, 3D models and models
//! for the simulation. So a board in a folder with a thousand other things takes only its own along.

use crate::create::place;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};

const HOME: &str = "${KIPRJMOD}";
const TABLES: [&str; 3] = ["fp-lib-table", "sym-lib-table", "design-block-lib-table"];
/// Files with the name of the project that no other one has to name.
const OWN: [&str; 10] = ["sch", "pro", "lib", "dcm", "remarks", "settings", "product", "case", "drawings", "json"];

/// What was written.
#[derive(Debug)]
pub struct Copied {
    /// The file that stands for the one it was copied from.
    pub file: PathBuf,
    pub files: usize,
    /// What lies outside of the project's folder and stayed there. The copy uses the same.
    pub outside: Vec<PathBuf>,
}

/// Where a path leads to, without the `..` in it.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

fn is_text(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    TABLES.contains(&&*name) || ending.starts_with("kicad_") || ["json", "product", "case", "drawings", "remarks"].contains(&&*ending)
}

struct Project<'a> {
    home: PathBuf,
    name: String,
    to: PathBuf,
    new_name: String,
    /// As they are in the window, which can be other than on the disk.
    open: BTreeMap<PathBuf, &'a str>,
    /// Sheets from elsewhere, and what they are called in the copy.
    moved: BTreeMap<PathBuf, PathBuf>,
    outside: Vec<PathBuf>,
    seen: HashSet<PathBuf>,
    left: VecDeque<PathBuf>,
}

impl Project<'_> {
    fn is_there(&self, path: &Path) -> bool {
        self.open.contains_key(path) || path.is_file()
    }

    fn wants(&mut self, path: &Path) {
        if self.seen.insert(path.to_owned()) {
            self.left.push_back(path.to_owned());
        }
    }

    /// Where a file of the project comes to lie. None for one that stays where it is.
    fn target(&self, path: &Path) -> Option<PathBuf> {
        if let Some(new) = self.moved.get(path) {
            return Some(self.to.join(new));
        }
        let rest = path.strip_prefix(&self.home).ok()?;
        let name = rest.to_str().filter(|_| rest.components().count() == 1);
        let ending = name.and_then(|n| n.strip_prefix(&self.name)?.strip_prefix('.'));
        Some(match ending {
            Some(ending) => self.to.join(format!("{}.{ending}", self.new_name)),
            None => self.to.join(rest),
        })
    }

    /// A sheet from elsewhere gets a place beside the others, as it can have changes that are in no file.
    fn take_in(&mut self, path: &Path) {
        if self.moved.contains_key(path) {
            return;
        }
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let names = (1..).map(|n| if n == 1 { format!("{stem}.kicad_sch") } else { format!("{stem}-{n}.kicad_sch") });
        let is_free = |n: &String| {
            !self.is_there(&self.home.join(n)) && !self.moved.values().any(|m| m.as_os_str() == n.as_str()) && *n != format!("{}.kicad_sch", self.new_name)
        };
        let name = names.into_iter().find(is_free).unwrap_or_default();
        self.moved.insert(path.to_owned(), name.into());
    }

    /// What a word in a file names, if that is a file or a folder of this project, and what has to stand there in the copy.
    fn named(&mut self, word: &str, from: &Path) -> Option<String> {
        if word.len() > 1000 || word.contains('\n') {
            return None;
        }
        let in_home = word.strip_prefix(HOME);
        // Only what says that it is in the project may be a folder, as `1.0` can be the name of one, too.
        if in_home.is_none() && !word.contains('.') {
            return None;
        }
        let rest = in_home.map_or(word, |r| r.trim_start_matches(['/', '\\'])).replace('\\', "/");
        if Path::new(&rest).is_absolute() || rest.contains(':') {
            return None;
        }
        let beside = from.parent().filter(|_| in_home.is_none()).unwrap_or(&self.home).to_owned();
        let found = [&self.home, &beside].map(|f| plain(&f.join(&rest)));
        if in_home.is_some() && found[0].is_dir() {
            let folder = &found[0];
            if *folder == self.home {
                let all = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
                all.filter(|p| p.extension().is_some_and(|e| e == "kicad_mod")).for_each(|p| self.wants(&p));
                return None;
            }
            if !folder.starts_with(&self.home) {
                return Some(self.stays(folder));
            }
            let mut folders = vec![folder.clone()];
            // A link can lead back to where it lies.
            let mut been = HashSet::new();
            while let Some(folder) = folders.pop() {
                if !been.insert(std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone())) {
                    continue;
                }
                for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                    match entry.path() {
                        p if p.is_dir() => folders.push(p),
                        p if p.is_file() => self.wants(&p),
                        // A link that leads nowhere.
                        _ => {}
                    }
                }
            }
            return None;
        }
        let path = found.into_iter().find(|p| self.is_there(p))?;
        if !path.starts_with(&self.home) {
            if path.extension().is_none_or(|e| e != "kicad_sch") {
                return Some(self.stays(&path));
            }
            self.take_in(&path);
        }
        self.wants(&path);
        let new = self.target(&path)?;
        // As short as it was: from the same folder as before.
        let base = if self.moved.contains_key(from) || in_home.is_some() { self.to.clone() } else { self.target(from)?.parent()?.to_owned() };
        let short = new.strip_prefix(&base).or_else(|_| new.strip_prefix(&self.to)).ok()?.to_str()?.replace('\\', "/");
        let new = if in_home.is_some() { format!("{HOME}/{short}") } else { short };
        let is_same = self.target(&path)? == self.to.join(path.strip_prefix(&self.home).unwrap_or(Path::new("?")));
        (!is_same && new != word).then_some(new)
    }

    fn stays(&mut self, path: &Path) -> String {
        if !self.outside.iter().any(|o| o == path) {
            self.outside.push(path.to_owned());
        }
        path.display().to_string().replace('\\', "/")
    }

    /// The same file for the copy.
    fn renamed(&mut self, text: &str, from: &Path) -> String {
        let mut out = String::with_capacity(text.len() + 64);
        let mut known: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut rest = text;
        while let Some(begin) = rest.find('"') {
            let inside = &rest[begin + 1..];
            let mut is_escaped = false;
            let end = inside.bytes().position(|b| {
                let ends = b == b'"' && !is_escaped;
                is_escaped = b == b'\\' && !is_escaped;
                ends
            });
            let Some(end) = end else { break };
            let raw = &inside[..end];
            let word = raw.replace("\\\"", "\"").replace("\\\\", "\\");
            // The places of parts on the sheets are kept under the name of the project.
            let new = if rest[..begin].trim_end().ends_with("(project") {
                (word == self.name).then(|| self.new_name.clone())
            } else if let Some(new) = known.get(&word) {
                new.clone()
            } else {
                let new = self.named(&word, from);
                known.insert(word, new.clone());
                new
            };
            out.push_str(&rest[..=begin]);
            match new {
                Some(new) => out.push_str(&new.replace('\\', "\\\\").replace('"', "\\\"")),
                None => out.push_str(raw),
            }
            out.push('"');
            rest = &inside[end + 1..];
        }
        out + rest
    }
}

/// Writes the project of `from` under another name. `to` is where it was asked for, as `folder/name`, and gets a folder of
/// its own, as a new project does. `open` is what has changes that are in no file yet.
pub fn copy(from: &Path, to: &Path, open: &[(PathBuf, String)]) -> Result<Copied, String> {
    let full = |p: &Path| std::path::absolute(p).map(|p| plain(&p)).map_err(|e| e.to_string());
    let from = full(from)?;
    let (folder, new_name) = place(&full(to)?)?;
    let home = from.parent().ok_or("it has no folder")?.to_owned();
    let name = from.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if folder == home {
        return Err(format!("{} is the folder that it is in already", folder.display()));
    }
    if folder.exists() && folder.read_dir().map_or(true, |mut d| d.next().is_some()) {
        return Err(format!("{} is already there", folder.display()));
    }
    let mut p = Project {
        home,
        name,
        to: folder,
        new_name,
        open: open.iter().map(|(p, t)| Ok((full(p)?, t.as_str()))).collect::<Result<_, String>>()?,
        moved: BTreeMap::new(),
        outside: Vec::new(),
        seen: HashSet::new(),
        left: VecDeque::new(),
    };
    for path in p.home.read_dir().into_iter().flatten().flatten().map(|e| e.path()) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let ending = name.strip_prefix(&p.name).and_then(|n| n.strip_prefix('.'));
        let is_own = |e: &str| !e.contains('.') && (e.starts_with("kicad_") || OWN.contains(&e));
        if (ending.is_some_and(is_own) || TABLES.contains(&name)) && path.is_file() {
            p.wants(&path);
        }
    }
    for path in p.open.keys().cloned().collect::<Vec<_>>() {
        if !path.starts_with(&p.home) {
            p.take_in(&path);
        }
        p.wants(&path);
    }
    if !p.is_there(&from) {
        return Err(format!("{}: there is no such file", from.display()));
    }
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    while let Some(path) = p.left.pop_front() {
        let own = p.open.get(&path).map(|t| t.as_bytes().to_vec());
        let bytes = match own {
            Some(own) => own,
            None => std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        };
        let bytes = match String::from_utf8(bytes) {
            Ok(text) if is_text(&path) => p.renamed(&text, &path).into_bytes(),
            Ok(text) => text.into_bytes(),
            Err(e) => e.into_bytes(),
        };
        files.push((p.target(&path).ok_or("a file has no place")?, bytes));
    }
    let was_there = p.to.exists();
    let written = files.iter().try_for_each(|(path, _)| path.parent().map_or(Ok(()), std::fs::create_dir_all));
    if let Err(e) = written.and_then(|()| ecad_save::write_all(&files)) {
        // It was not there before, or empty.
        for path in p.to.read_dir().into_iter().flatten().flatten().map(|e| e.path()) {
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
        if !was_there {
            let _ = std::fs::remove_dir(&p.to);
        }
        return Err(e.to_string());
    }
    let file = p.target(&from).ok_or("a file has no place")?;
    p.outside.sort();
    Ok(Copied { file, files: files.len(), outside: p.outside })
}
