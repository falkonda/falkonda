//! Replaces files so that the power can go off at any point, and either the old or the new one is there.
//!
//! The new one is written beside the old one, brought to the disk, and only then takes its name.
//! Everything that a person would miss is saved this way: designs, projects, rules, settings, libraries.
//! Tests switch the power off at each step with [`cut`].

#[cfg(feature = "cut")]
pub mod cut;
#[cfg(not(feature = "cut"))]
mod cut {
    pub(crate) fn step() -> std::io::Result<()> {
        Ok(())
    }
    pub(crate) fn begin(_: &std::path::Path) {}
    pub(crate) fn is_safe(_: &std::path::Path) {}
    pub(crate) fn has_moved(_: &std::path::Path, _: &std::path::Path) {}
}

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

/// What a stopped program left beside a file goes after this time.
const LEFT: Duration = Duration::from_secs(3600);

/// Replaces a file, or makes a new one.
pub fn write(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> io::Result<()> {
    write_all(&[(path.as_ref(), text.as_ref())])
}

/// Replaces files that belong together. The first gets its name only when all of them are on the disk.
/// So what is left to go wrong in between is a few names, and no file is ever half.
pub fn write_all<P: AsRef<Path>, T: AsRef<[u8]>>(files: &[(P, T)]) -> io::Result<()> {
    let mut ready: Vec<Ready> = Vec::new();
    let done: io::Result<()> = files.iter().try_for_each(|(path, text)| {
        ready.extend(prepare(path.as_ref(), text.as_ref())?);
        Ok(())
    });
    let done = done.and_then(|()| {
        ready.iter_mut().try_for_each(|r| {
            rename(&r.new, &r.path)?;
            r.is_done = true;
            Ok(())
        })
    });
    for r in ready.iter().filter(|r| !r.is_done) {
        let _ = remove(&r.new);
    }
    done?;
    let mut folders: Vec<&Path> = ready.iter().map(|r| folder(&r.path)).collect();
    folders.sort_unstable();
    folders.dedup();
    folders.iter().for_each(|f| settle(f));
    ready.iter().for_each(tidy);
    Ok(())
}

/// Writes a file that nobody reads yet, and brings it to the disk. It is no whole file until then.
pub fn put(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> io::Result<()> {
    let (path, text) = (path.as_ref(), text.as_ref());
    cut::step()?;
    let mut file = File::create(path)?;
    cut::begin(path);
    cut::step()?;
    file.write_all(text)?;
    cut::step()?;
    file.sync_all()?;
    cut::is_safe(path);
    Ok(())
}

/// Gives a file another name, in one step. One that had the name before is gone.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    cut::step()?;
    fs::rename(&from, &to)?;
    cut::has_moved(from.as_ref(), to.as_ref());
    Ok(())
}

pub fn remove(path: impl AsRef<Path>) -> io::Result<()> {
    cut::step()?;
    fs::remove_file(path)
}

/// Brings the names in a folder to the disk. It is no fault if a system can't.
pub fn settle(folder: impl AsRef<Path>) {
    if cut::step().is_ok() && cfg!(unix) {
        let _ = File::open(folder).and_then(|f| f.sync_all());
    }
}

struct Ready {
    new: PathBuf,
    path: PathBuf,
    is_done: bool,
}

/// The new content beside the file. `None` if it had to be written right away.
fn prepare(path: &Path, text: &[u8]) -> io::Result<Option<Ready>> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    // A link stays a link.
    let path = match fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() => fs::canonicalize(path).or_else(|_| fs::read_link(path).map(|to| folder(path).join(to)))?,
        _ => path.to_owned(),
    };
    let old = fs::metadata(&path).ok();
    if let Some(old) = &old {
        // Such as /dev/stdout.
        if !old.is_file() {
            return fs::write(&path, text).map(|()| None);
        }
        // A file that must not be changed is not replaced either, which its folder would allow.
        if old.permissions().readonly() {
            File::options().append(true).open(&path)?;
        }
    }
    let mut name = beginning(&path);
    name.push(format!("{}-{}.new", std::process::id(), COUNT.fetch_add(1, Relaxed)));
    let new = path.with_file_name(name);
    let mut done = put(&new, text);
    if let (Ok(()), Some(old)) = (&done, old) {
        done = fs::set_permissions(&new, old.permissions());
    }
    match done {
        Ok(()) => Ok(Some(Ready { new, path, is_done: false })),
        // In a folder where no file can be made, one that is there can still be written over.
        Err(e) if e.kind() == ErrorKind::PermissionDenied && path.is_file() => {
            let _ = remove(&new);
            put(&path, text).map(|()| None)
        }
        Err(e) => {
            let _ = remove(&new);
            Err(e)
        }
    }
}

/// How the names of new files beside this one begin.
fn beginning(path: &Path) -> OsString {
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".");
    name
}

fn folder(path: &Path) -> &Path {
    path.parent().filter(|f| !f.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// Takes away what a program that was stopped has left beside a file.
fn tidy(done: &Ready) {
    let begin = beginning(&done.path);
    let Some(begin) = begin.to_str() else { return };
    // Only designs are worth looking for. A folder of settings or of a library can have thousands of files.
    if !done.path.extension().is_some_and(|e| e.to_string_lossy().starts_with("kicad_")) {
        return;
    }
    for e in fs::read_dir(folder(&done.path)).into_iter().flatten().flatten() {
        let name = e.file_name();
        let middle = name.to_str().and_then(|n| n.strip_prefix(begin)?.strip_suffix(".new"));
        let is_ours = middle.is_some_and(|m| m.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
        let age = || e.metadata().ok()?.modified().ok()?.elapsed().ok();
        if is_ours && age().is_some_and(|a| a > LEFT) {
            let _ = fs::remove_file(e.path());
        }
    }
}
