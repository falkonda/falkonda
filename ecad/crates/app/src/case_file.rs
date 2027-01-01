//! Saves the board with its parts next to it: as a STEP file for whoever draws its case, as a PDF that can be turned,
//! or as a page for whoever solders it by hand, as
//! pictures, for Blender, or with its schematic as a page to look around in.

use crate::app::{App, Request};
use crate::document::Target;
use ecad_board::{Board, Layer};
use ecad_compute::Compute;
use ecad_library::Places;
use ecad_schematic::Design;
use ecad_space::{Finder, Shelf, Space};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum As {
    Step,
    Pdf,
    Page,
    Gltf,
    /// Three pictures: from the front, from the back and at an angle.
    Photo,
    /// From above, with a label at each pin of the plugs.
    Pinout,
    /// For solder paste, from a 3D printer.
    Stencil,
    /// For another autorouter.
    Dsn,
    /// Parts, pins and nets, for whoever repairs it.
    Repair,
    /// For any browser, with the schematic.
    Share,
}

impl As {
    /// What the name of the file ends with.
    fn ending(self) -> [&'static str; 2] {
        match self {
            As::Step => ["", "step"],
            As::Pdf => [" 3D", "pdf"],
            As::Page => [" soldering", "html"],
            As::Gltf => ["", "glb"],
            As::Photo => [" picture", "png"],
            As::Pinout => [" pinout", "png"],
            As::Stencil => [" stencil front", "stl"],
            As::Dsn => ["", "dsn"],
            As::Repair => ["", "brd"],
            As::Share => [" design", "html"],
        }
    }

    /// What is in every such file that is from here.
    fn mark(self) -> &'static [u8] {
        match self {
            As::Step => b"'Falkonda','Falkonda'",
            As::Pdf => b"/NM(Falkonda model)",
            As::Page => ecad_hand::MARK.as_bytes(),
            As::Gltf => b"\"generator\":\"Falkonda\"",
            As::Photo | As::Pinout => b"Software\0Falkonda",
            As::Stencil => ecad_stencil::MARK.as_bytes(),
            As::Dsn => b"(host_cad \"Falkonda\")",
            As::Repair => ecad_fab::VIEW_MARK.as_bytes(),
            As::Share => ecad_show::MARK.as_bytes(),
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
    let [after, ending] = kind.ending();
    named(board, after, ending, kind.mark())
}

fn named(board: &Path, after: &str, ending: &str, mark: &[u8]) -> PathBuf {
    let name = board.file_stem().unwrap_or_default().to_string_lossy();
    let is_ours = |p: &Path| std::fs::read(p).is_ok_and(|all| all.windows(mark.len()).any(|w| w == mark));
    let names = std::iter::once(format!("{name}{after}.{ending}")).chain((2..).map(|i| format!("{name}{after} {i}.{ending}")));
    let mut paths = names.map(|n| board.with_file_name(n));
    paths.find(|p| !p.exists() || is_ours(p)).unwrap_or_else(|| board.with_extension(ending))
}

/// The page needs no bodies from the library, so it is there at once.
fn save_page(board: &Board, path: &Path) -> std::io::Result<Written> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let plan = ecad_hand::Plan::new(board, &name, &ecad_fab::Stamp::now().time[..10]);
    let file = free(path, As::Page);
    ecad_save::write(&file, ecad_hand::write(&plan))?;
    let [parts, off] = plan.count();
    let mut says = Vec::new();
    if off > 0 {
        says.push(format!("{off} more stay off"));
    }
    says.push("It works without a network and keeps what you tick".to_owned());
    // Without an outline the page takes the box round all parts.
    Ok(Written { file, parts, says, has_outline: true })
}

fn save(board: &Board, path: &Path, kind: As, chosen: &[String], folder: Option<PathBuf>, compute: Compute) -> std::io::Result<Written> {
    if kind == As::Page {
        return save_page(board, path);
    }
    if kind == As::Repair {
        let (file, (text, parts)) = (free(path, kind), ecad_fab::board_view(board));
        ecad_save::write(&file, text)?;
        let says = vec!["OpenBoardView opens it: click a pin to see its net everywhere. Tracks are not in such files".to_owned()];
        return Ok(Written { file, parts, says, has_outline: true });
    }
    if kind == As::Stencil {
        return save_stencils(board, path);
    }
    if kind == As::Dsn {
        return save_dsn(board, path);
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
        As::Gltf => {
            let mut w = ecad_u3d::Written::default();
            let model = ecad_u3d::model(board, &space, &shelf, Default::default(), &mut w);
            ecad_save::write(&file, ecad_u3d::glb(&model, &name))?;
            let mut says = w.says();
            says.push("In Blender: File, Import, glTF 2.0".to_owned());
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Photo => {
            use ecad_u3d::Shot;
            let mut w = ecad_u3d::Written::default();
            let model = ecad_u3d::model(board, &space, &shelf, Default::default(), &mut w);
            let write = |shot: Shot, file: &Path| {
                let (picture, _) = ecad_u3d::photo(&model, &shot).map_err(std::io::Error::other)?;
                ecad_save::write(file, picture)
            };
            write(Shot::ANGLE, &file)?;
            for (shot, after) in [(Shot::FRONT, " picture front"), (Shot::BACK, " picture back")] {
                write(shot, &named(path, after, "png", kind.mark()))?;
            }
            let mut says = w.says();
            says.push("Two more show it straight from the front and from the back".to_owned());
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Pinout => {
            let labels = ecad_pinout::labels(board, chosen).map_err(std::io::Error::other)?;
            let mut w = ecad_u3d::Written::default();
            let model = ecad_u3d::model(board, &space, &shelf, ecad_u3d::Options { fold: 0.0, ..Default::default() }, &mut w);
            let flat = ecad_u3d::Flat::new(&model, 1600, false);
            let seen = ecad_pinout::Seen { rgba: &flat.rgba, size: flat.size, at: &|p| flat.at(&space, p) };
            let drawing = ecad_pinout::draw(&labels, &seen);
            ecad_save::write(&file, ecad_pinout::png(&drawing, &seen, None).map_err(std::io::Error::other)?)?;
            ecad_save::write(&named(path, " pinout", "svg", ecad_pinout::MARK.as_bytes()), ecad_pinout::svg(&drawing, &seen, &format!("{name}: pins")).map_err(std::io::Error::other)?)?;
            let mut says = w.says();
            let some = if chosen.len() > 6 { format!("{} and {} more", chosen[..5].join(", "), chosen.len() - 5) } else { chosen.join(", ") };
            says.push(format!("Labels at {} pins of {some}. The SVG file beside it stays sharp at any size", labels.len()));
            Ok(Written { file, parts: w.parts, says, has_outline: w.has_outline })
        }
        As::Page | As::Repair | As::Share | As::Stencil | As::Dsn => unreachable!("it needs no bodies"),
    }
}

/// The work for another autorouter.
fn save_dsn(board: &Board, path: &Path) -> std::io::Result<Written> {
    let file = free(path, As::Dsn);
    let rules = ecad_rules::Rules::load(board, &ecad_shape::Places::new(board));
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let design = ecad_specctra::design(board, &rules, &name).map_err(std::io::Error::other)?;
    ecad_save::write(&file, design.text.as_bytes())?;
    let mut says = vec!["Open it in the other program, and bring its session back with Import Specctra session".to_owned()];
    says.extend(design.says);
    Ok(Written { file, parts: 0, says, has_outline: true })
}

/// One for each side that has pads for paste.
fn save_stencils(board: &Board, path: &Path) -> std::io::Result<Written> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let (mut files, mut says) = (Vec::new(), Vec::new());
    for (is_back, side) in [(false, "front"), (true, "back")] {
        let how = ecad_stencil::How { is_back, ..Default::default() };
        if let Some(s) = ecad_stencil::stencil(board, how) {
            let file = named(path, &format!(" stencil {side}"), "stl", ecad_stencil::MARK.as_bytes());
            ecad_save::write(&file, s.stl(&name))?;
            files.push(file);
            let own = s.says();
            if own.len() > says.len() {
                says = own;
            }
        }
    }
    if files.len() > 1 {
        says.insert(0, "One for the front and one for the back".to_owned());
    }
    let why = "There is no stencil to make: no pad wants solder paste, or the board has no closed outline";
    let file = files.into_iter().next().ok_or_else(|| std::io::Error::other(why))?;
    Ok(Written { file, parts: 0, says, has_outline: true })
}

/// Both halves of the project, as far as they are there.
fn save_share(design: Option<&Design>, board: Option<Board>, path: &Path) -> std::io::Result<Written> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let board = board.map(|mut b| {
        ecad_connect::settle_nets(&mut b);
        b
    });
    let show = ecad_show::Show::new(design, board.as_ref(), &name, &ecad_fab::Stamp::now().time[..10]);
    let file = free(path, As::Share);
    ecad_save::write(&file, ecad_show::write(&show))?;
    let says = vec!["Send it, or put it on a website. It opens in any browser and needs no network".to_owned()];
    Ok(Written { file, parts: show.parts.len(), says, has_outline: true })
}

impl App {
    /// The design as a page to look around in.
    pub(crate) fn share(&mut self) {
        self.settle();
        // The page is of both halves, so it waits for the other one.
        if let Some(loading) = &mut self.loading_other {
            loading.then = Some(crate::tools::Command::Share);
            return;
        }
        if self.case_file.is_some() {
            return;
        }
        let Some(path) = self.doc.as_ref().map(|d| d.path.clone()) else { return };
        let design = self.halves().find_map(|d| Some(d.pages.as_ref()?.design.clone()));
        let board = self.halves().find(|d| !d.is_schematic()).map(|d| (*d.board).clone());
        let wake = self.wake.clone();
        let (send, saving) = channel();
        std::thread::spawn(move || {
            if send.send(save_share(design.as_ref(), board, &path)).is_ok() {
                wake();
            }
        });
        self.case_file = Some(saving);
        self.tell("Writing the page…".to_owned(), false);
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
        // The selected parts, or else all plugs.
        let mut chosen = Vec::new();
        if kind == As::Pinout {
            let is_part = |t: &Target| if let Target::Part(p) = t { Some(doc.board.footprints[*p as usize].reference().to_owned()) } else { None };
            chosen.extend(doc.selection.iter().filter_map(is_part));
            if chosen.is_empty() {
                chosen = ecad_pinout::plugs(&doc.board);
            }
            if chosen.is_empty() {
                return self.tell("There is no plug on this board. Select the parts whose pins get labels".to_owned(), true);
            }
        }
        let has_paste = |p: &ecad_board::Pad| p.layers.contains(Layer::F_PASTE) || p.layers.contains(Layer::B_PASTE);
        if kind == As::Stencil && !board.footprints.iter().any(|f| f.pads.iter().any(has_paste)) {
            return self.tell("No pad of this board wants solder paste, so it needs no stencil".to_owned(), true);
        }
        let (folder, compute, wake) = (self.depth.folder.clone(), self.compute.clone(), self.wake.clone());
        let (send, saving) = channel();
        // It waits for work on the shared threads, so it has to be on one of its own.
        std::thread::spawn(move || {
            let done = save(&board, &path, kind, &chosen, folder, compute);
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
                let parts = match w.parts {
                    // A stencil has none.
                    0 => String::new(),
                    1 => ", with 1 part".to_owned(),
                    n => format!(", with {n} parts"),
                };
                let mut words = format!("“{name}” is written next to the board{parts}");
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