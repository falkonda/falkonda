//! Finds the files that belong together: in a folder, in a packed file, or beside one of them.

use ecad_say::{Said, Told, say};
use crate::set::{self, Remark, Set};
use crate::{odb, pack, sets};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

type Files = Vec<(String, Vec<u8>)>;

const HEAD: u64 = 1 << 14;
/// Folders inside a folder that is opened.
const DEEPEST: usize = 6;
const MOST_FILES: usize = 20_000;
/// No file for a factory is larger.
const LARGEST: u64 = 1 << 30;

/// What a file is good for here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A layer or holes.
    Part,
    /// Only of use together with those.
    Beside,
    /// Files for a factory in a packed one.
    Packed,
    /// The matrix of ODB++ in a folder.
    Matrix,
}

fn head(path: &Path) -> io::Result<Vec<u8>> {
    let mut head = Vec::new();
    File::open(path)?.take(HEAD).read_to_end(&mut head)?;
    Ok(head)
}

fn is_matrix(path: &Path) -> bool {
    let same = |p: Option<&Path>| p.and_then(Path::file_name).is_some_and(|n| n.eq_ignore_ascii_case("matrix"));
    same(Some(path)) && same(path.parent())
}

/// Looks at a file. `None` if no factory gets such files.
pub fn kind(path: &Path) -> io::Result<Option<Kind>> {
    let head = head(path)?;
    if is_matrix(path) {
        return Ok(Some(Kind::Matrix));
    }
    if pack::is_one(&head) {
        return Ok(is_packed(path)?.then_some(Kind::Packed));
    }
    Ok(match () {
        () if crate::plot::is_one(&head) || crate::drill::is_one(&head) => Some(Kind::Part),
        () if set::is_part(&head) => Some(Kind::Beside),
        () => None,
    })
}

fn is_packed(path: &Path) -> io::Result<bool> {
    let Ok(mut zip) = zip::ZipArchive::new(io::BufReader::new(File::open(path)?)) else {
        // The names in a packed tar are only known once it is unpacked.
        let Ok(files) = unpacked(path) else { return Ok(false) };
        return Ok(odb::is_among(files.iter().map(|f| f.0.as_str())) || files.iter().any(|f| is_layer(&f.1)));
    };
    if odb::is_among(zip.file_names().filter_map(Result::ok).collect::<Vec<_>>().iter().map(AsRef::as_ref)) {
        return Ok(true);
    }
    for i in 0..zip.len().min(300) {
        let Ok(file) = zip.by_index(i) else { continue };
        let mut head = Vec::new();
        if file.is_file() && file.take(HEAD).read_to_end(&mut head).is_ok() && (is_layer(&head) || head.starts_with(b"PK\x03\x04") || is_tgz(&head)) {
            // One packed file in another needs a closer look.
            return Ok(is_layer(&head) || unpacked(path).is_ok_and(|all| odb::is_among(all.iter().map(|f| f.0.as_str())) || all.iter().any(|f| is_layer(&f.1))));
        }
    }
    Ok(false)
}

fn is_tgz(head: &[u8]) -> bool {
    head.starts_with(&[0x1f, 0x8b])
}

fn is_layer(data: &[u8]) -> bool {
    crate::plot::is_one(data) || crate::drill::is_one(data)
}

fn unpacked(path: &Path) -> io::Result<Files> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    pack::unpack(&name, fs::read(path)?).map_err(|e| io::Error::other(Told(e)))
}

/// All files of a folder with their paths from there. `depth` is how far down it goes.
fn walk(folder: &Path, front: &str, depth: usize, wanted: &dyn Fn(&Path) -> bool, out: &mut Files) -> io::Result<()> {
    let mut all: Vec<_> = fs::read_dir(folder)?.filter_map(Result::ok).collect();
    all.sort_by_key(fs::DirEntry::file_name);
    for entry in all {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Links can lead in circles.
        let Ok(what) = entry.file_type() else { continue };
        if name.starts_with('.') || out.len() >= MOST_FILES {
            continue;
        }
        if what.is_dir() && depth > 0 {
            // One that may not be read says nothing.
            _ = walk(&entry.path(), &format!("{front}{name}/"), depth - 1, wanted, out);
        } else if what.is_file() && entry.metadata().is_ok_and(|m| m.len() < LARGEST) && wanted(&entry.path()) {
            out.push((format!("{front}{name}"), fs::read(entry.path())?));
        }
    }
    Ok(())
}

fn is_wanted(path: &Path) -> bool {
    head(path).is_ok_and(|h| set::is_part(&h))
}

/// Which of the two a folder has by itself: copper or other layers, and holes.
fn has(files: &Files) -> (bool, bool) {
    (files.iter().any(|f| crate::plot::is_one(&f.1)), files.iter().any(|f| crate::drill::is_one(&f.1)))
}

/// The folder a set is in and those beside it. Some programs put the holes in a folder of their own.
fn beside(path: &Path) -> io::Result<(PathBuf, Vec<PathBuf>)> {
    let own = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut files = Vec::new();
    walk(own, "", 0, &is_wanted, &mut files)?;
    let (layers, holes) = has(&files);
    let real = dunce::canonicalize(own)?;
    let Some(above) = real.parent().filter(|_| layers != holes) else { return Ok((own.to_owned(), vec![own.to_owned()])) };
    let mut fitting = Vec::new();
    for other in fs::read_dir(above)?.filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        let mut files = Vec::new();
        if other.path() != real && walk(&other.path(), "", 0, &is_wanted, &mut files).is_ok() && has(&files) == (holes, layers) {
            fitting.push(other.path());
        }
    }
    // Of several nobody knows which it is.
    let [other] = &fitting[..] else { return Ok((own.to_owned(), vec![own.to_owned()])) };
    let mut both = vec![real.clone(), other.clone()];
    both.sort();
    Ok((above.to_owned(), both))
}

/// The other files that come along with one for a factory.
pub fn with(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for folder in beside(path)?.1 {
        out.extend(fs::read_dir(folder)?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_file() && is_wanted(p)));
    }
    out.sort();
    Ok(out)
}

/// A name for the board. Folders with these files are often called after what is in them.
fn name_of(folder: &Path) -> String {
    let folder = dunce::canonicalize(folder).unwrap_or_else(|_| folder.to_owned());
    let is_plain = |n: &str| {
        let n = n.to_lowercase();
        ["gerber", "fab", "output", "plot", "cam", "export", "production", "manufactur", "odb", "nc", "drill", "gbr"].iter().any(|w| n.starts_with(w))
    };
    let names = || folder.ancestors().filter_map(|a| Some(a.file_name()?.to_string_lossy().into_owned()));
    names().take(3).find(|n| !is_plain(n)).or_else(|| names().next()).unwrap_or_else(|| "board".to_owned())
}

/// The boards in a folder, in a packed file, or that a single file is a part of. `None` if there is
/// nothing for a factory.
pub fn open(path: &Path) -> io::Result<Option<Vec<Set>>> {
    let (name, files) = if path.is_dir() {
        let mut files = Vec::new();
        let is_odb = fs::read_dir(path)?.filter_map(Result::ok).any(|e| {
            let deeper = |p: PathBuf| p.join("matrix").join("matrix").is_file();
            deeper(e.path()) || e.path().join("matrix").is_file() && e.file_name().eq_ignore_ascii_case("matrix")
        });
        walk(path, "", DEEPEST, &|p| is_odb || is_wanted(p), &mut files)?;
        (name_of(path), files)
    } else {
        match kind(path)? {
            None => return Ok(None),
            Some(Kind::Matrix) => {
                let root = path.parent().and_then(Path::parent).filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
                let mut files = Vec::new();
                walk(root, "", DEEPEST, &|_| true, &mut files)?;
                (name_of(root), files)
            }
            Some(Kind::Packed) => {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                (stem.strip_suffix(".tar").unwrap_or(&stem).to_owned(), unpacked(path)?)
            }
            Some(Kind::Part | Kind::Beside) => {
                let (top, folders) = beside(path)?;
                let mut files = Vec::new();
                for folder in &folders {
                    let front = if folders.len() > 1 { format!("{}/", folder.file_name().unwrap_or_default().to_string_lossy()) } else { String::new() };
                    walk(folder, &front, 0, &is_wanted, &mut files)?;
                }
                (name_of(&top), files)
            }
        }
    };
    let itself = files.iter().find(|f| f.0.ends_with(".kicad_pcb")).map(|f| (Remark::Itself, Said::name(f.0.clone())));
    let is_any = odb::is_among(files.iter().map(|f| f.0.as_str())) || files.iter().any(|f| is_layer(&f.1));
    if !is_any {
        return Ok(None);
    }
    let mut found = sets(&name, &files);
    if let Some(set) = found.first_mut() {
        set.remarks.extend(itself);
    }
    if found.iter().all(is_empty) {
        let why = found.iter().flat_map(|s| &s.remarks).find(|r| r.0 == Remark::Broken).map(|r| r.1.clone());
        return Err(io::Error::other(Told(why.unwrap_or_else(|| say!("The files are for a factory, but nothing is drawn in them")))));
    }
    Ok(Some(found.into_iter().filter(|s| !is_empty(s)).collect()))
}

fn is_empty(set: &Set) -> bool {
    set.sheets.iter().all(|s| s.plot.objects.is_empty()) && set.bores.iter().all(|b| b.drills.holes.is_empty())
}
