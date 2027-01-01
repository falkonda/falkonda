//! "Save as": the whole project under another name and in another place, where one then goes on.

use crate::app::{App, Request};
use crate::document::Document;
use crate::naming::{Naming, free_name};
use crate::question::Next;
use ecad_finish::Copied;
use ecad_say::say;
use ecad_sexpr::Style;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub(crate) enum Copying {
    /// For the copper of the last change.
    Waits(PathBuf),
    Runs(Receiver<Result<Copied, String>>),
}

/// Whether something can be written there. Only trying says so for sure: a disk that can only be read still has folders that
/// one may write to.
fn takes_files(folder: &Path) -> bool {
    let try_it = folder.join(format!(".falkonda-{}", std::process::id()));
    std::fs::create_dir(&try_it).is_ok() && std::fs::remove_dir(&try_it).is_ok()
}

/// What is open, as it would be saved.
fn texts(doc: &Document) -> Vec<(PathBuf, String)> {
    match &doc.pages {
        Some(p) => {
            let used = p.design.pages.iter().enumerate().filter(|(i, _)| p.design.is_used(*i));
            used.map(|(_, (path, page))| (path.clone(), page.doc.write(Style::Normal))).collect()
        }
        None => vec![(doc.path.clone(), doc.board.doc.write(Style::Normal))],
    }
}

/// What a design has beside its own files, and is not written yet.
struct Beside {
    board: Option<Arc<ecad_board::Board>>,
    variants: Option<ecad_schematic::Project>,
}

impl Beside {
    fn of<'a>(docs: impl Iterator<Item = &'a Document>) -> Beside {
        let mut all = Beside { board: None, variants: None };
        for d in docs {
            match &d.pages {
                Some(p) if d.names_changed => all.variants = Some(p.design.project.clone()),
                None if d.board.beside.settings.is_some() => all.board = Some(d.board.clone()),
                _ => {}
            }
        }
        all
    }

    fn write(self, file: &Path) -> std::io::Result<()> {
        if let Some(names) = self.variants {
            names.save_variants(&file.with_extension("kicad_sch"))?;
        }
        if let Some(board) = self.board {
            let to = file.with_extension("kicad_pcb");
            ecad_finish::keep_sizes(&board, &to)?;
            ecad_finish::keep(&mut Arc::unwrap_or_clone(board), &to)?;
        }
        Ok(())
    }
}

impl App {
    /// Whether it asks for a name of a project.
    pub fn is_naming(&self) -> bool {
        self.naming.is_some()
    }

    /// Whether a copy of the project is being written.
    pub fn is_copying(&self) -> bool {
        self.naming.as_ref().is_some_and(|n| n.copying.is_some())
    }

    /// Asks for the name of the copy. Next to this project if one may write there.
    pub(crate) fn name_copy(&mut self) {
        let Some(doc) = &self.doc else { return };
        let name = doc.name();
        let beside = doc.path.parent().and_then(Path::parent).filter(|p| !p.as_os_str().is_empty());
        let beside = beside.filter(|p| takes_files(p)).map(Path::to_owned);
        self.palette = None;
        let Some(folder) = beside.or_else(|| self.home.clone()) else {
            return self.requests.push(Request::NameCopy(name));
        };
        // Blinker, then Blinker 2, and after Blinker 2 comes Blinker 3.
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = if stem.ends_with(' ') { stem.trim_end() } else { &name };
        self.naming = Some(Naming::of_copy(free_name(&folder, stem, 2), folder));
    }

    /// Writes a copy to `folder/name`. Until it is there, the window with its name stays and nothing can be changed.
    pub fn save_as(&mut self, to: &Path) {
        if self.doc.is_none() || self.is_copying() {
            return;
        }
        let naming = self.naming.get_or_insert_with(|| {
            let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Naming::of_copy(name, to.parent().unwrap_or(Path::new("")).to_owned())
        });
        naming.stuck = None;
        naming.copying = Some(Copying::Waits(to.to_owned()));
        self.look_at_copying();
    }

    fn begin_copy(&self, to: PathBuf) -> Option<Copying> {
        let from = self.doc.as_ref()?.path.clone();
        let open: Vec<(PathBuf, String)> = self.halves().flat_map(texts).collect();
        let beside = Beside::of(self.halves());
        let (send, copying) = channel();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let copied = ecad_finish::copy(&from, &to, &open);
            let copied = copied.and_then(|c| beside.write(&c.file).map(|()| c).map_err(|e| e.to_string()));
            if send.send(copied).is_ok() {
                wake();
            }
        });
        Some(Copying::Runs(copying))
    }

    /// Goes on in the copy as soon as it is there.
    pub(crate) fn look_at_copying(&mut self) {
        let copying = match self.naming.as_ref().and_then(|n| n.copying.as_ref()) {
            None => return,
            Some(Copying::Waits(_)) if self.copper_is_coming() => return,
            Some(Copying::Waits(to)) => {
                let copying = self.begin_copy(to.clone());
                if let Some(naming) = &mut self.naming {
                    naming.copying = copying;
                }
                return;
            }
            Some(Copying::Runs(copying)) => copying,
        };
        let copied = match copying.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(crate::parts::FAULT.to_string()),
            Ok(copied) => copied,
        };
        let Some(naming) = &mut self.naming else { return };
        naming.copying = None;
        match copied {
            Ok(Copied { file, outside, .. }) => {
                self.naming = None;
                let folder = crate::naming::shown(file.parent().unwrap_or(&file));
                let words = match outside.len() {
                    0 => say!("Saved in {folder}. You work on this one now"),
                    n => say!("Saved in {folder}. {n} file from outside of the project stays where it is|Saved in {folder}. {n} files from outside of the project stay where they are"),
                };
                self.go_on(Next::Open(file));
                self.tell(words, false);
            }
            Err(why) => naming.stuck = Some(say!("It could not be saved there: {why}")),
        }
    }
}
