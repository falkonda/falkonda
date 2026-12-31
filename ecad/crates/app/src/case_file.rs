//! Saves the board with its parts next to it: as a STEP file for whoever draws its case, as a PDF that can be turned,
//! or as a page for whoever solders it by hand.

use ecad_say::{Said, say};
use crate::app::{App, Request};
use ecad_board::Board;
use ecad_compute::Compute;
use ecad_library::Places;
use ecad_space::{Finder, Shelf, Space};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum As {
    Step,
    Pdf,
    Page,
}

impl As {
    /// What the name of the file ends with.
    fn ending(self) -> [&'static str; 2] {
        match self {
            As::Step => ["", "step"],
            As::Pdf => [" 3D", "pdf"],
            As::Page => [" soldering", "html"],
        }
    }

    /// What is in every such file that is from here.
    fn mark(self) -> &'static [u8] {
        match self {
            As::Step => b"'Falkonda','Falkonda'",
            As::Pdf => b"/NM(Falkonda model)",
            As::Page => ecad_hand::MARK.as_bytes(),
        }
    }
}

pub(crate) struct Written {
    file: PathBuf,
    parts: usize,
    says: Vec<Said>,
    has_outline: bool,
}

pub(crate) type Saving = Receiver<std::io::Result<Written>>;

/// Next to the board. A file of that name that somebody else made stays.
pub(crate) fn free(board: &Path, kind: As) -> PathBuf {
    let name = board.file_stem().unwrap_or_default().to_string_lossy();
    let [after, ending] = kind.ending();
    let is_ours = |p: &Path| std::fs::read(p).is_ok_and(|all| all.windows(kind.mark().len()).any(|w| w == kind.mark()));
    let names = std::iter::once(format!("{name}{after}.{ending}")).chain((2..).map(|i| format!("{name}{after} {i}.{ending}")));
    let mut paths = names.map(|n| board.with_file_name(n));
    paths.find(|p| !p.exists() || is_ours(p)).unwrap_or_else(|| board.with_extension(ending))
}

/// The page needs no bodies from the library, so it is there at once.
fn save_page(board: &Board, path: &Path) -> std::io::Result<Written> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let plan = ecad_hand::Plan::new(board, &name, &ecad_fab::Stamp::now().time[..10]);
    let file = free(path, As::Page);
    std::fs::write(&file, ecad_hand::write(&plan))?;
    let [parts, off] = plan.count();
    let mut says = Vec::new();
    if off > 0 {
        says.push(say!("{off} more stay off"));
    }
    says.push(say!("It works without a network and keeps what you tick"));
    // Without an outline the page takes the box round all parts.
    Ok(Written { file, parts, says, has_outline: true })
}

fn save(board: &Board, path: &Path, kind: As, folder: Option<PathBuf>, compute: Compute) -> std::io::Result<Written> {
    if kind == As::Page {
        return save_page(board, path);
    }
    let mut finder = Finder::new(Places::of_user(path.parent().unwrap_or(Path::new("."))));
    let space = Space::new(board, &mut finder);
    let mut shelf = Shelf::new(folder, compute, || {});
    shelf.fetch(board, &space);
    shelf.finish();
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let time = ecad_fab::Stamp::now().time;
    let file = free(path, kind);
    match kind {
        As::Step => {
            let w = ecad_step::write(board, &space, &shelf, &name, &time, Default::default());
            ecad_save::write(&file, &w.text)?;
            let mut says: Vec<Said> = w.says().into_iter().map(Said::from).collect();
            // The last line is only where zero is.
            says.pop();
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Pdf => {
            let w = ecad_u3d::write(board, &space, &shelf, &name, &time[..10], Default::default());
            ecad_save::write(&file, &w.pdf)?;
            let mut says: Vec<Said> = w.says().into_iter().map(Said::from).collect();
            says.push(say!("Adobe Acrobat Reader turns it. Other programs show a still picture"));
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Page => unreachable!("it needs no bodies"),
    }
}

impl App {
    pub(crate) fn save_whole(&mut self, kind: As) {
        self.settle();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else {
            return self.tell(say!("Open the board first. The schematic has no shape"), true);
        };
        if self.case_file.is_some() {
            return;
        }
        let (board, path) = (doc.board.clone(), doc.path.clone());
        let (folder, compute, wake) = (self.depth.folder.clone(), self.compute.clone(), self.wake.clone());
        let (send, saving) = channel();
        // It waits for work on the shared threads, so it has to be on one of its own.
        std::thread::spawn(move || {
            let done = save(&board, &path, kind, folder, compute);
            drop(board);
            if send.send(done).is_ok() {
                wake();
            }
        });
        self.case_file = Some(saving);
        self.tell(say!("Writing the board with all its parts…"), false);
    }

    /// Says what has been written once it is there.
    pub(crate) fn finish_case_file(&mut self) {
        let done = match self.case_file.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(done) => done,
        };
        self.case_file = None;
        match done {
            Ok(Ok(w)) => {
                let name = w.file.file_name().unwrap_or_default().to_string_lossy();
                let parts = say!("{} part|{} parts", w.parts);
                let mut words = say!("“{name}” is written next to the board, with {parts}");
                for line in &w.says {
                    words = say!("{words}. {line}");
                }
                self.tell(words, !w.has_outline);
                self.requests.push(Request::Show(w.file));
            }
            Ok(Err(e)) => {
                let why = crate::unread::unwritten(&e);
                self.tell(say!("This could not be written: {}", why.english()), true);
            }
            Err(_) => self.tell(say!("The board could not be written"), true),
        }
    }
}
