//! Saves the board with its parts next to it: as a STEP file for whoever draws its case, as a PDF that can be turned,
//! as a moving picture, or as a page for whoever solders it by hand.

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
    /// A moving picture that looks at it from this angle, 0 from above, 180 from below.
    Gif(f32),
    Page,
}

impl As {
    /// What the name of the file ends with.
    fn ending(self) -> [&'static str; 2] {
        match self {
            As::Step => ["", "step"],
            As::Pdf => [" 3D", "pdf"],
            As::Gif(_) => [" turning", "gif"],
            As::Page => [" soldering", "html"],
        }
    }

    /// What is in every such file that is from here.
    fn mark(self) -> &'static [u8] {
        match self {
            As::Step => b"'Falkonda','Falkonda'",
            As::Pdf => b"/NM(Falkonda model)",
            As::Gif(_) => ecad_u3d::MARK.as_bytes(),
            As::Page => ecad_hand::MARK.as_bytes(),
        }
    }
}

pub(crate) struct Written {
    file: PathBuf,
    parts: usize,
    says: Vec<String>,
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
        says.push(format!("{off} more stay off"));
    }
    says.push("It works without a network and keeps what you tick".to_owned());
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
            let mut says = w.says();
            // The last line is only where zero is.
            says.pop();
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Pdf => {
            let w = ecad_u3d::write(board, &space, &shelf, &name, &time[..10], Default::default());
            ecad_save::write(&file, &w.pdf)?;
            let mut says = w.says();
            says.push("Adobe Acrobat Reader turns it. Other programs show a still picture".to_owned());
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Gif(tilt) => {
            let turn = ecad_u3d::Turn { size: [800, 600], tilt, ..Default::default() };
            let (gif, w) = ecad_u3d::turning(board, &space, &shelf, Default::default(), &turn);
            ecad_save::write(&file, &gif)?;
            let mut says = w.says();
            says.push("It moves in every browser, in mails and in a README".to_owned());
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Page => unreachable!("it needs no bodies"),
    }
}

impl App {
    /// As one looks at it in 3D now, or a little from above.
    pub(crate) fn save_gif(&mut self) {
        let seen = self.in_space().then(|| self.depth.camera.tilt.to_degrees());
        self.save_whole(As::Gif(seen.unwrap_or(ecad_u3d::Turn::default().tilt)));
    }

    pub(crate) fn save_whole(&mut self, kind: As) {
        self.settle();
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else {
            return self.tell("Open the board first. The schematic has no shape".to_owned(), true);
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
        self.tell("Writing the board with all its parts…".to_owned(), false);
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
                let parts = if w.parts == 1 { "1 part".to_owned() } else { format!("{} parts", w.parts) };
                let mut words = format!("“{name}” is written next to the board, with {parts}");
                for line in &w.says {
                    words = format!("{words}. {line}");
                }
                self.tell(words, !w.has_outline);
                self.requests.push(Request::Show(w.file));
            }
            Ok(Err(e)) => {
                let why = crate::unread::unwritten(&e);
                self.tell(format!("This could not be written: {}", why.english()), true);
            }
            Err(_) => self.tell("The board could not be written".to_owned(), true),
        }
    }
}