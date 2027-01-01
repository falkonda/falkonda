//! What is done with a chip at one click, from the cable to the running program.

use crate::link::{Found, Step, Tell};
use crate::load::{Load, save};
use crate::trouble::{Done, Trouble};
use crate::ways::Way;
use ecad_mcu::Chip;
use std::path::{Path, PathBuf};

/// What came of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Told {
    pub found: Found,
    /// Bytes that were written or read.
    pub bytes: usize,
    /// The file with what was on the chip before. None if nobody asked for it, or if the chip was empty.
    pub kept: Option<PathBuf>,
}

/// Writes a program, checks it, and lets it run. With `keep` what is on the chip goes into that file before, and if that
/// fails nothing is written.
pub fn write(way: &Way, load: &Load, keep: Option<&Path>, tell: Tell) -> Done<Told> {
    begin(tell)?;
    if keep.is_some() && !way.can_read() {
        return Err(Trouble::CantRead("Write without keeping it, or take another way."));
    }
    let mut link = way.open(&load.chip)?;
    let mut kept = None;
    if let Some(to) = keep {
        let old = link.read(tell)?;
        if old.iter().any(|p| !p.1.is_empty()) {
            save(to, &old)?;
            kept = Some(to.to_owned());
        }
    }
    link.write(load, tell)?;
    tell(Step::Start, 0.0);
    link.start()?;
    Ok(Told { found: link.found().clone(), bytes: load.len(), kept })
}

/// Reads what is on the chip into a file. The chip stays as it is, and its program begins anew.
pub fn read(way: &Way, chip: &Chip, to: &Path, tell: Tell) -> Done<Told> {
    begin(tell)?;
    if !way.can_read() {
        return Err(Trouble::CantRead("Take another way."));
    }
    let mut link = way.open(chip)?;
    let old = link.read(tell)?;
    let bytes = old.iter().map(|p| p.1.len()).sum();
    if bytes > 0 {
        save(to, &old)?;
    }
    link.start()?;
    Ok(Told { found: link.found().clone(), bytes, kept: (bytes > 0).then(|| to.to_owned()) })
}

/// Opens a locked chip. Everything on it is gone after that.
pub fn unlock(way: &Way, chip: &Chip, tell: Tell) -> Done<Found> {
    begin(tell)?;
    let mut link = way.open(chip)?;
    match link.unlock(tell) {
        // It is open, and only has to be found again.
        Ok(()) | Err(Trouble::Again) => Ok(link.found().clone()),
        Err(e) => Err(e),
    }
}

fn begin(tell: Tell) -> Done<()> {
    if tell(Step::Connect, 0.0) { Ok(()) } else { Err(Trouble::Stopped { is_half: false }) }
}

/// The folder beside the project where old programs are kept.
pub const FOLDER: &str = "kept-programs";

/// A file that isn't there yet for what was on a chip. `day` is the date as it shall stand in the name.
pub fn place(project: &Path, part: &str, chip: &Chip, day: &str) -> PathBuf {
    let plain = |s: &str| s.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '.') { c } else { '-' }).collect::<String>();
    let name = format!("{}-{}-{}", plain(part), plain(chip.name()), plain(day));
    let folder = project.join(FOLDER);
    let all = std::iter::once(folder.join(format!("{name}.hex"))).chain((2..).map(|k| folder.join(format!("{name}-{k}.hex"))));
    all.into_iter().find(|p| !p.exists()).unwrap_or_default()
}

/// The programs that were kept for a part, the newest first.
pub fn kept_for(project: &Path, part: &str) -> Vec<PathBuf> {
    let Ok(all) = std::fs::read_dir(project.join(FOLDER)) else { return Vec::new() };
    let start = format!("{part}-");
    let mut own: Vec<_> = all
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&start) && e.path().extension().is_some_and(|x| x == "hex"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    own.sort_by(|a, b| b.cmp(a));
    own.into_iter().map(|e| e.1).collect()
}
