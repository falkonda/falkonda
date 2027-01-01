//! Finds out what is there.

use ecad_say::{Said, say};
use crate::unpack::{Unpacked, has_parts, unpack};
use ecad_formats::{Files, Kind, kind, title};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Folders inside folders.
const DEEPEST: usize = 40;
/// Folders that no design is in.
const LEFT_ALONE: &[&str] =
    &["node_modules", "__MACOSX", "$RECYCLE.BIN", "System Volume Information"];

/// What a folder has for us.
#[derive(Debug, Default)]
pub struct Plan {
    pub designs: Vec<Design>,
    /// Libraries of parts, each with its files. The path is as [`Design::shown`].
    pub libraries: Vec<Vec<Found>>,
    /// Schematics and boards that open as they are.
    pub own: Vec<Found>,
    /// Files of programs that we cannot read, by the names of the programs.
    pub others: BTreeMap<&'static str, Vec<PathBuf>>,
    /// Files that should be of use but are not, and why.
    pub unreadable: Vec<(PathBuf, Said)>,
    /// The content of zips.
    _unpacked: Vec<Unpacked>,
}

/// A design of another program. Its other files are not listed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Design {
    /// The file to open.
    pub file: PathBuf,
    /// Its path as the user knows it, in the folder or the zip.
    pub shown: PathBuf,
    /// The folder for the result, inside the one for all.
    pub goal: PathBuf,
}

/// A file and its path as the user knows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    pub file: PathBuf,
    pub shown: PathBuf,
}

impl Plan {
    /// Looks through a folder and those below it, or through a zip. `go_on` gets the number of
    /// files so far, and can stop it.
    pub fn look(source: &Path, go_on: &(dyn Fn(usize) -> bool + Sync)) -> io::Result<Plan> {
        let mut files = Vec::new();
        let mut plan = Plan::default();
        if source.is_dir() {
            walk(source, Path::new(""), 0, &mut files, &mut plan.unreadable, go_on)?;
        } else {
            let shown = PathBuf::from(source.file_name().unwrap_or_default());
            files.push(Found { file: source.to_owned(), shown });
        }
        let zips: Vec<Found> =
            files.iter().filter(|f| has_ending(&f.file, "zip")).cloned().collect();
        let zips: Vec<_> = zips.into_par_iter().map(|zip| (unpack(&zip.file), zip)).collect();
        for (done, zip) in zips {
            match done {
                Ok(None) => {}
                Ok(Some(unpacked)) => {
                    files.retain(|f| *f != zip);
                    // The only file of all needs no folder of its own.
                    let shown = if files.is_empty() && !source.is_dir() {
                        PathBuf::new()
                    } else {
                        zip.shown.with_extension("")
                    };
                    walk(unpacked.folder(), &shown, 0, &mut files, &mut plan.unreadable, go_on)?;
                    plan._unpacked.push(unpacked);
                }
                Err(e) => plan.unreadable.push((zip.shown, Said::known(e.to_string()))),
            }
        }
        let kinds: Vec<_> = files.into_par_iter().map(|f| (kind(&f.file), f)).collect();
        let mut designs = Vec::new();
        let mut libraries = Vec::new();
        let mut factory = Vec::new();
        for (kind, found) in kinds {
            match kind {
                Ok(None) if has_ending(&found.file, "zip") && has_parts(&found.file) => {
                    libraries.push(found);
                }
                Ok(None) => {}
                Ok(Some(Kind::Design(more))) => designs.push((found, more)),
                Ok(Some(Kind::Library)) => libraries.push(found),
                Ok(Some(Kind::Factory(kind))) => factory.push((found, kind)),
                Ok(Some(Kind::Own)) => plan.own.push(found),
                Ok(Some(Kind::Other(program))) => {
                    plan.others.entry(program).or_default().push(found.shown);
                }
                Err(e) => plan.unreadable.push((found.shown, Said::known(e.to_string()))),
            }
        }
        let theirs: Vec<&Path> = designs.iter().map(|(f, _)| f).chain(&plan.own).filter_map(|f| f.shown.parent()).collect();
        let sets = of_factories(factory, &theirs, &mut plan.unreadable);
        let mut all = of_their_own(designs, &mut plan.unreadable);
        all.extend(sets);
        plan.designs = with_goals(all);
        plan.libraries = grouped(libraries);
        plan.unreadable.sort();
        Ok(plan)
    }

    /// Whether there is nothing to bring over.
    pub fn is_empty(&self) -> bool {
        self.designs.is_empty() && self.libraries.is_empty()
    }
}

fn has_ending(path: &Path, ending: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending))
}

/// Whether a file only names the others that make up a design.
fn is_project(path: &Path) -> bool {
    has_ending(path, "PrjPcb") || has_ending(path, "opj")
}

/// All files below a folder, in the order of their names.
fn walk(
    folder: &Path,
    shown: &Path,
    depth: usize,
    out: &mut Vec<Found>,
    unreadable: &mut Vec<(PathBuf, Said)>,
    go_on: &(dyn Fn(usize) -> bool + Sync),
) -> io::Result<()> {
    if !go_on(out.len()) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
    }
    let all = match fs::read_dir(folder) {
        Ok(all) => all,
        Err(e) if depth == 0 => return Err(e),
        Err(e) => {
            unreadable.push((shown.to_owned(), Said::known(e.to_string())));
            return Ok(());
        }
    };
    let mut all: Vec<_> = all.filter_map(Result::ok).collect();
    all.sort_by_key(fs::DirEntry::file_name);
    for entry in all {
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.starts_with('.') || LEFT_ALONE.contains(&&*text) {
            continue;
        }
        // Links can lead in circles, and are left out here.
        let Ok(what) = entry.file_type() else { continue };
        let shown = shown.join(&name);
        if what.is_dir() && depth < DEEPEST {
            walk(&entry.path(), &shown, depth + 1, out, unreadable, go_on)?;
        } else if what.is_dir() {
            unreadable.push((shown, say!("Too many folders in each other")));
        } else if what.is_file() {
            out.push(Found { file: entry.path(), shown });
        }
    }
    Ok(())
}

/// One file for each board among those for factories. Those that were made of a design that is there
/// too are left out, as the design knows more.
fn of_factories(
    files: Vec<(Found, ecad_gerber::open::Kind)>,
    designs: &[&Path],
    left: &mut Vec<(PathBuf, Said)>,
) -> Vec<Found> {
    use ecad_gerber::open::{self, Kind};
    let real = |p: &Path| dunce::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let mut known: HashSet<PathBuf> = HashSet::new();
    let mut out = Vec::new();
    for (found, kind) in files {
        let folder = |p: &Path| p.parent().unwrap_or(Path::new("")).to_owned();
        // The folder that stands for the board: the one it lies in, or of ODB++ the one of all.
        let shown = match kind {
            Kind::Beside => continue,
            Kind::Packed => found.shown.clone(),
            Kind::Part => {
                if known.contains(&real(&folder(&found.file))) {
                    continue;
                }
                let with = open::with(&found.file).unwrap_or_default();
                known.extend(with.iter().map(|p| real(&folder(p))));
                known.insert(real(&folder(&found.file)));
                folder(&found.shown)
            }
            Kind::Matrix => folder(&folder(&found.shown)),
        };
        // Programs put these files beside the design, or into folders below or beside it.
        let above = folder(&shown);
        let place = if matches!(kind, Kind::Packed) { &above } else { &shown };
        if designs.iter().any(|d| place.starts_with(d) || (!above.as_os_str().is_empty() && d.starts_with(&above))) {
            let why = say!("Files for a factory. The design that they were made of is here too, and knows more");
            left.push((shown, why));
        } else {
            let shown = if shown.as_os_str().is_empty() { found.shown } else { shown };
            out.push(Found { file: found.file, shown });
        }
    }
    out
}

/// Leaves out the files that come along with another one, so that every design is there once.
fn of_their_own(
    mut files: Vec<(Found, Files)>,
    unreadable: &mut Vec<(PathBuf, Said)>,
) -> Vec<Found> {
    let real = |p: &Path| dunce::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let paths: HashMap<PathBuf, usize> =
        files.iter().enumerate().map(|(i, (f, _))| (real(&f.file), i)).collect();
    let with: Vec<Vec<usize>> = files
        .iter()
        .map(|(_, f)| f.with.iter().filter_map(|p| paths.get(&real(p)).copied()).collect())
        .collect();
    let needed: HashSet<usize> = with
        .iter()
        .enumerate()
        .flat_map(|(i, all)| all.iter().copied().filter(move |j| *j != i))
        .collect();
    let mut order: Vec<usize> = (0..files.len()).collect();
    // Sheets that others need come last. Those that need each other in a circle are left then.
    order.sort_by_key(|i| (files[*i].1.order, needed.contains(i)));
    let mut claimed = HashSet::new();
    let mut keep = Vec::new();
    for i in order {
        if claimed.contains(&i) {
            continue;
        }
        keep.push(i);
        let mut next = vec![i];
        while let Some(i) = next.pop() {
            if claimed.insert(i) {
                next.extend(&with[i]);
            }
        }
    }
    keep.sort_unstable();
    let mut out = Vec::new();
    for i in keep {
        let (found, more) = &mut files[i];
        let found = std::mem::replace(found, Found { file: PathBuf::new(), shown: PathBuf::new() });
        if is_project(&found.file) && more.with.is_empty() {
            let why = say!("None of the sheets and boards that this project names is there");
            unreadable.push((found.shown, why));
        } else {
            out.push(found);
        }
    }
    out
}

/// Gives each design a folder. The folders lie in each other as before, and one that has a single
/// design in it is the folder of the design itself.
fn with_goals(files: Vec<Found>) -> Vec<Design> {
    let parents: Vec<PathBuf> =
        files.iter().map(|f| f.shown.parent().unwrap_or(Path::new("")).to_owned()).collect();
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let mut taken: Vec<PathBuf> = Vec::new();
    let mut out = Vec::new();
    for (i, found) in files.into_iter().enumerate() {
        let parent = &parents[i];
        let is_alone = parents.iter().enumerate().all(|(j, p)| j == i || !p.starts_with(parent));
        let own = if is_alone && !parent.as_os_str().is_empty() {
            parent.clone()
        } else {
            parent.join(title(&found.shown))
        };
        let name = own.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // No project can be inside another one.
        let is_free = |goal: &PathBuf| {
            let goal = lower(goal);
            !taken.iter().any(|t| t.starts_with(&goal) || goal.starts_with(t))
        };
        let names = (2..).map(|n| own.with_file_name(format!("{name} {n}")));
        let mut names = std::iter::once(own.clone()).chain(names);
        let goal = names.find(is_free).expect("some number is free");
        taken.push(lower(&goal));
        out.push(Design { file: found.file, shown: found.shown, goal });
    }
    out
}

/// Files that make one library: those of the same name in a folder, such as symbols and
/// footprints, and all files of a folder that hold a single part each. PADS and CADSTAR have a file
/// that says what belongs together, and if that is the only one in a folder, all pieces there are
/// its own.
fn grouped(files: Vec<Found>) -> Vec<Vec<Found>> {
    let mut groups: BTreeMap<(PathBuf, Option<String>), Vec<Found>> = BTreeMap::new();
    for found in files {
        let folder = found.shown.parent().unwrap_or(Path::new("")).to_owned();
        let single =
            ["esym", "efoo", "dra", "json", "zip"].iter().any(|e| has_ending(&found.shown, e));
        let stem = found.shown.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        groups.entry((folder, (!single).then_some(stem))).or_default().push(found);
    }
    let stem_of = |f: &Found| f.shown.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let folders: BTreeSet<PathBuf> = groups.keys().map(|k| k.0.clone()).collect();
    for (folder, program) in folders.iter().flat_map(|f| [(f, "PADS"), (f, "CADSTAR")]) {
        let own = groups.iter().filter(|(k, _)| k.0 == *folder && k.1.is_some());
        let pieces = own.filter(|(_, all)| all.iter().any(|f| program_of(f) == Some(program)));
        let (main, more): (Vec<_>, Vec<_>) =
            pieces.partition(|(_, all)| all.iter().any(is_main));
        let [(main, _)] = main[..] else { continue };
        let (main, more) = (main.clone(), more.into_iter().map(|m| m.0.clone()).collect::<Vec<_>>());
        let more: Vec<Found> = more.iter().filter_map(|k| groups.remove(k)).flatten().collect();
        groups.entry(main).or_default().extend(more);
    }
    let mut out: Vec<Vec<Found>> = groups.into_values().collect();
    // The first one gives a library its name.
    out.iter_mut().for_each(|all| all.sort_by_key(|f| (!is_main(f), stem_of(f))));
    out
}

/// The program that a piece of a library is of.
fn program_of(found: &Found) -> Option<&'static str> {
    let ending = found.shown.extension()?.to_string_lossy();
    let program = ecad_formats::program_of(&ending)?;
    (!has_ending(&found.shown, "lib") || is_main(found)).then_some(program)
}

/// Whether a library file has the kinds of parts, which name all the rest.
pub(crate) fn is_main(found: &Found) -> bool {
    let name = found.shown.to_string_lossy();
    let is_list = || fs::read(&found.file).is_ok_and(|d| ecad_formats::is_piece(&name, &d));
    has_ending(&found.shown, "p") || has_ending(&found.shown, "pt9") || has_ending(&found.shown, "lib") && is_list()
}
