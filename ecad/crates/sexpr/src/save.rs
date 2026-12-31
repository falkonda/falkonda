//! Files are replaced in one step. A full disk or a power cut half way leaves the old one, never half of the new.

use std::fs;
use std::io::{ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes a file, or replaces the one that is there. If that fails, the old one stays as it was.
pub fn save(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> Result<()> {
    match Beside::put(path.as_ref(), bytes.as_ref())? {
        Some(new) => new.take_place(),
        None => Ok(()),
    }
}

/// The same for files that belong together: all of them are written before the first one is replaced. So nobody
/// finds the drill file of today beside the copper of yesterday.
pub fn save_all<N: AsRef<Path>, B: AsRef<[u8]>>(files: impl IntoIterator<Item = (N, B)>) -> Result<()> {
    let new: Result<Vec<Option<Beside>>> = files.into_iter().map(|(p, b)| Beside::put(p.as_ref(), b.as_ref())).collect();
    new?.into_iter().flatten().try_for_each(Beside::take_place)
}

/// A finished file under another name. It goes away unless it takes its place.
struct Beside {
    new: PathBuf,
    place: PathBuf,
}

impl Beside {
    /// `None` if it was written right away, as into `/dev/stdout`, which nothing can take the place of.
    fn put(path: &Path, bytes: &[u8]) -> Result<Option<Beside>> {
        // A link stays a link: what it leads to is written.
        let place = if path.is_symlink() { fs::canonicalize(path).unwrap_or_else(|_| path.to_owned()) } else { path.to_owned() };
        let old = fs::metadata(&place).ok();
        if old.as_ref().is_some_and(|m| !m.is_file()) {
            return fs::write(&place, bytes).map(|()| None);
        }
        // Renaming would get around it.
        if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
            fs::OpenOptions::new().write(true).open(&place)?;
        }
        let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let name = format!(".{name}.{}-{}.new", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let beside = Beside { new: place.with_file_name(name), place };
        let mut file = match fs::File::create(&beside.new) {
            // Some folders let one change a file, but add none.
            Err(e) if e.kind() == ErrorKind::PermissionDenied && old.is_some() => {
                return fs::write(&beside.place, bytes).map(|()| None);
            }
            made => made?,
        };
        file.write_all(bytes)?;
        file.sync_all()?;
        if let Some(old) = old {
            fs::set_permissions(&beside.new, old.permissions())?;
        }
        Ok(Some(beside))
    }

    fn take_place(self) -> Result<()> {
        fs::rename(&self.new, &self.place)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        // After it took its place there is none.
        let _ = fs::remove_file(&self.new);
    }
}
