//! Drawings for paper and for the web: a PDF of the schematic or the board, or pictures as SVG.

use ecad_say::{Said, say};
use crate::app::{App, Request};
use crate::document::Document;
use crate::input::Key;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, text};
use ecad_board::{Board, Layer};
use ecad_paper::pages::{self, Style};
use ecad_paper::{Etching, Page, etching, etching_page, pdf, svg};
use ecad_schematic::{Classes, Design, Nets};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// What one chose last.
#[derive(Clone, Copy)]
pub(crate) struct Wishes {
    /// All sheets of a schematic, or a page for each layer of a board.
    all: bool,
    svg: bool,
    black: bool,
    /// A board fills the page.
    large: bool,
    open: bool,
    /// For a board that is etched at home.
    etching: Etching,
}

impl Default for Wishes {
    fn default() -> Wishes {
        Wishes { all: true, svg: false, black: false, large: false, open: true, etching: Etching::default() }
    }
}

/// What is printed, apart from the window.
enum Subject {
    Sheets(Box<Design>, Vec<usize>),
    /// With the layers on one page, the last on top, and whether it is seen from the back. Without
    /// layers each gets a page.
    Board(Arc<Board>, Option<Vec<Layer>>, bool),
    /// Its copper, to be etched at home.
    Copper(Arc<Board>),
}

type Written = Result<Vec<PathBuf>, Said>;

impl Document {
    /// The layers one sees, the last on top.
    fn seen(&self, flipped: bool) -> Vec<Layer> {
        let mut all: Vec<Layer> =
            self.layers.iter().filter(|r| r.visible).filter_map(|r| r.layer()).collect();
        // Copper is listed from the front to the back, and lies below the rest.
        let copper = all.iter().take_while(|l| l.is_copper()).count();
        if !flipped {
            all[..copper].reverse();
        }
        let active = self.active.and_then(|a| match a {
            ecad_scene::Surface::Layer(l) => all.iter().position(|o| *o == l),
            _ => None,
        });
        if let Some(i) = active {
            let copper = all.iter().take_while(|l| l.is_copper()).count();
            let to = if i < copper { copper - 1 } else { all.len() - 1 };
            let layer = all.remove(i);
            all.insert(to, layer);
        }
        all
    }
}

impl Subject {
    fn write(&self, file: &Path, w: Wishes) -> std::io::Result<Vec<PathBuf>> {
        let mut style = Style { is_black: w.black, scale: 1.0 };
        match self {
            Subject::Sheets(design, wanted) => {
                let nets = Nets::new(design);
                let classes = Classes::new(design, &nets);
                let scenes: Vec<_> =
                    wanted.iter().map(|i| ecad_scene::build_page(design, &classes, *i)).collect();
                let all = wanted.iter().zip(&scenes).map(|(i, s)| {
                    let paints = ecad_render::look::inks(s);
                    let paints = paints.into_iter().map(|p| (p.surface, p.color));
                    pages::sheet(design, &classes, *i, s, paints, wanted, style)
                });
                write(file, &all.collect::<Vec<_>>(), w.svg)
            }
            Subject::Board(board, set, flipped) => {
                let scene = ecad_scene::build(board);
                if w.large {
                    style.scale = pages::filling(scene.bounds);
                }
                let all = match set {
                    Some(set) => vec![pages::layers(board, &scene, set, *flipped, style)],
                    None => pages::each_layer(board, &scene, *flipped, style),
                };
                // What fills a page has no room for a frame.
                let all = if w.large { all } else { pages::framed(board, all, w.black) };
                write(file, &all, w.svg)
            }
            Subject::Copper(board) => {
                let sides = etching(board, w.etching);
                write(file, &sides.iter().map(|s| etching_page(s, w.etching)).collect::<Vec<_>>(), w.svg)
            }
        }
    }
}

/// Writes one PDF, or an SVG for each page, whose names tell them apart.
fn write(file: &Path, all: &[Page], is_svg: bool) -> std::io::Result<Vec<PathBuf>> {
    if !is_svg {
        ecad_save::write(file, pdf(all))?;
        return Ok(vec![file.to_owned()]);
    }
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut out = Vec::new();
    for page in all {
        let own: String =
            page.title.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let path = match all.len() {
            1 => file.to_owned(),
            _ => file.with_file_name(format!("{name} {own}.svg")),
        };
        ecad_save::write(&path, svg(page))?;
        out.push(path);
    }
    Ok(out)
}

/// The page that asks what to print.
pub(crate) struct Printing {
    /// Without its ending.
    file: PathBuf,
    sheets: usize,
    /// For a board that is etched at home, and how many vias need a wire then.
    etch: Option<usize>,
    writing: Option<Receiver<Written>>,
}

impl App {
    pub(crate) fn print(&mut self) {
        self.settle();
        self.cancel_move();
        let Some(doc) = &self.doc else { return };
        let name = doc.path.file_stem().unwrap_or_default().to_string_lossy();
        let sheets = doc.pages.as_ref().map_or(0, |p| p.design.sheets.len());
        // The two halves of a project have the same name.
        let half = if doc.is_schematic() { "schematic" } else { "board" };
        let file = doc.path.with_file_name(format!("{name} {half}"));
        self.palette = None;
        self.printing = Some(Printing { file, sheets, etch: None, writing: None });
    }

    /// The copper on paper or film, for somebody who etches the board at home.
    pub(crate) fn print_to_etch(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let inner = doc.board.layers.iter().filter(|l| l.layer.is_copper()).count().saturating_sub(2);
        if inner > 0 {
            return self.tell(say!("This board has {inner} inner layers of copper, and those can't be etched at home"), true);
        }
        let (name, wires) = (doc.path.file_stem().unwrap_or_default().to_string_lossy(), ecad_mill::wires(&doc.board));
        let file = doc.path.with_file_name(format!("{name} etching"));
        self.print();
        if let Some(p) = &mut self.printing {
            (p.file, p.etch) = (file, Some(wires));
        }
    }

    fn write_print(&self, file: &Path, etch: bool) -> Option<Receiver<Written>> {
        let (doc, w) = (self.doc.as_ref()?, self.wishes);
        let subject = match &doc.pages {
            Some(p) if w.all => {
                Subject::Sheets(Box::new(p.design.clone()), (0..p.design.sheets.len()).collect())
            }
            Some(p) => Subject::Sheets(Box::new(p.design.clone()), vec![p.sheet]),
            None if etch => Subject::Copper(doc.board.clone()),
            None => {
                let flipped = self.camera.flipped();
                let set = (!w.all).then(|| doc.seen(flipped));
                Subject::Board(doc.board.clone(), set, flipped && !w.all)
            }
        };
        let (send, writing) = channel();
        let (wake, file) = (self.wake.clone(), file.to_owned());
        self.compute.pool.spawn(move || {
            let done = subject.write(&file, w).map_err(|e| crate::unread::unwritten(&e));
            drop(subject);
            if send.send(done).is_ok() {
                wake();
            }
        });
        Some(writing)
    }

    pub(crate) fn show_printing(&mut self, window: Area) {
        let Some(mut printing) = self.printing.take() else { return };
        match printing.writing.as_ref().map(Receiver::try_recv) {
            Some(Ok(Ok(files))) => return self.has_printed(&files),
            Some(Ok(Err(e))) => return self.tell(say!("This could not be written: {e}"), true),
            Some(Err(TryRecvError::Disconnected)) => {
                return self.tell(say!("This could not be drawn"), true);
            }
            _ => {}
        }
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut go, mut close) = (false, false);
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter => go = true,
                Key::Escape => close = true,
                _ => {}
            }
        }
        const NAMES: f32 = 90.0;
        let is_board = printing.sheets == 0;
        let has_choice = printing.sheets != 1;
        let etch = printing.etch;
        let rows = 1 + has_choice as usize + is_board as usize;
        let mut w = self.wishes;
        let wide = 480.0f32.min(window.w - 24.0);
        let h = 36.0 + 22.0 + 14.0 + rows as f32 * 40.0 + (1 + etch.is_none() as usize) as f32 * 28.0 + 10.0 + 20.0 + 20.0 + 34.0
            + etch.map_or(0.0, |wires| if wires > 0 { 54.0 } else { 34.0 });
        let area = Area::new((window.w - wide) / 2.0, ((window.h - h) * 0.4).max(8.0), wide, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let title = text(theme::TITLE, theme::TEXT).semibold();
        let head = if etch.is_some() { say!("Print it for etching") } else if is_board { say!("Print the board") } else { say!("Print the schematic") };
        self.ui.text(rest.cut_top(22.0), Side::Left, head, title);
        rest.cut_top(14.0);
        let quiet = text(theme::BODY, theme::QUIET);
        let mut choose = |app: &mut App, name: Said, choices: [Said; 2], now: bool| {
            let mut row = rest.cut_top(40.0).inset(0.0, 4.0);
            app.ui.text(row.cut_left(NAMES), Side::Left, &name, quiet);
            let [a, b] = choices;
            app.one_of(name.english(), row, &[(a, false), (b, true)], now).unwrap_or(now)
        };
        if etch.is_some() {
            let e = &mut w.etching;
            e.is_negative = choose(self, say!("Ink"), [say!("On the tracks"), say!("Around them, for film")], e.is_negative);
            let marked = choose(self, say!("Holes"), [say!("As they are"), say!("A point for the drill")], e.mark.is_some());
            e.mark = marked.then(|| e.mark.or(Etching::default().mark)).flatten();
        } else if is_board {
            w.all = choose(self, say!("Pages"), [say!("As I see it now"), say!("One for each layer")], w.all);
            w.large = choose(self, say!("Size"), [say!("True size"), say!("Fill the page")], w.large);
        } else if has_choice {
            w.all = choose(self, say!("Pages"), [say!("This sheet"), say!("All sheets")], w.all);
        }
        w.svg = choose(self, say!("File"), [Said::same("PDF"), say!("SVG picture")], w.svg);
        // What lies on the copper is black anyway.
        let black = etch.is_none().then_some((say!("Black only"), &mut w.black));
        for (label, on) in black.into_iter().chain([(say!("Open it when it is ready"), &mut w.open)]) {
            if self.ui.check(&label, rest.cut_top(28.0), &label, *on) {
                *on = !*on;
            }
        }
        self.wishes = w;
        printing.file.set_extension("");
        let file = printing.file.with_extension(if w.svg { "svg" } else { "pdf" });
        rest.cut_top(10.0);
        let small = text(theme::SMALL, theme::QUIET);
        if let Some(wires) = etch {
            let print = say!("Print it at 100 % and measure the line of 50 mm. The ink goes onto the copper, so the front is mirrored");
            self.ui.paragraph(rest.cut_top(34.0), &print, 16.0, small);
            if wires > 0 {
                let words = say!("Nothing plates the holes: {wires} vias need a wire, soldered on both sides");
                self.ui.text(rest.cut_top(20.0), Side::Left, &words, small);
            }
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let words = match &printing.writing {
            Some(_) => say!("Drawing…"),
            None => say!("It is written to “{name}” next to the design"),
        };
        self.ui.text(rest.cut_top(20.0), Side::Left, &words, small);
        rest.cut_top(20.0);
        let mut row = rest.cut_top(34.0);
        if printing.writing.is_none() {
            let label = if w.svg { say!("Make the SVG") } else { say!("Make the PDF") };
            go |= self.ui.main_button(label, row.cut_right(140.0));
            row.cut_right(8.0);
            if go {
                printing.writing = self.write_print(&file, etch.is_some());
            }
        }
        close |= self.ui.side_button("Cancel", row.cut_right(90.0), say!("Cancel"));
        if !close {
            self.printing = Some(printing);
        }
    }

    fn has_printed(&mut self, files: &[PathBuf]) {
        let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let words = match files {
            [] => return self.tell(say!("There is nothing to print"), true),
            [one] => say!("“{}” is written next to the design", name(one)),
            [first, ..] => {
                say!(
                    "“{}” and {} more are written next to the design",
                    name(first),
                    files.len() - 1
                )
            }
        };
        self.tell(words, false);
        if self.wishes.open {
            // Several pictures are shown as the folder that they are in.
            let show = match files {
                [one] => Some(one.clone()),
                all => all[0].parent().map(Path::to_owned),
            };
            self.requests.extend(show.map(Request::Show));
        }
    }
}