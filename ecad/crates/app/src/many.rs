//! Several boards on one sheet, the same or different ones: chooses how they lie and what holds them, shows it, says why, and writes the files.

use ecad_say::{Said, say};
use crate::app::{App, Request};
use crate::input::Key;
use crate::mini::Mini;
use crate::parts::{FAULT, answered};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_board::Board;
use crate::icons::Icon;
use ecad_panel::{Cut, List, Other, Panel, Wish};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::SystemTime;

/// The folder for the files, next to the board. It is not that of the single board, so that nobody sends both.
const FOLDER: &str = "fabrication-panel";
/// So many strokes show the parts of dozens of boards.
const STROKES: usize = 60_000;
const ROW: f32 = 30.0;
const STEP: f32 = 18.0;
/// The column with the choices.
const CHOICES: f32 = 340.0;

/// Other boards that were read, with the time of their files.
type Read = Arc<Mutex<HashMap<PathBuf, (Option<SystemTime>, Arc<Board>)>>>;

/// A sheet that was worked out, and its drawing.
struct Found {
    panel: Panel,
    /// The boards on it, with their nets settled, and what they are called.
    boards: Vec<Arc<Board>>,
    names: Vec<String>,
    mini: Option<Mini>,
    /// What does not look finished about the board itself.
    open: Vec<String>,
}

type Answer = Result<Box<Found>, String>;

/// The page.
pub struct Many {
    list: List,
    read: Read,
    /// The others of the product that the board belongs to, with how many of each, and its name.
    family: Option<(String, Vec<(PathBuf, usize)>)>,
    /// What went wrong with the last thing that somebody did here.
    wrong: Option<Said>,
    /// The board it is about. A changed one has to be laid out again.
    of: Weak<Board>,
    found: Option<Answer>,
    looking: Option<Receiver<Answer>>,
    writing: Option<Receiver<Result<(), Said>>>,
    folder: PathBuf,
    written: bool,
}

impl App {
    pub(crate) fn open_many(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let folder = doc.path.parent().map_or(PathBuf::new(), |p| p.join(FOLDER));
        let (list, wrong) = match List::read(&doc.path) {
            Ok(list) => (list, None),
            Err(e) => (List::default(), Some(e)),
        };
        let family = family(&doc.path);
        self.palette = None;
        self.many = Some(Many {
            list,
            read: Read::default(),
            family,
            wrong: wrong.map(Said::from),
            of: Weak::new(),
            found: None,
            looking: None,
            writing: None,
            folder,
            written: false,
        });
    }

    /// Another board for the sheet, while the page is open.
    pub(crate) fn take_panel_board(&mut self, path: &Path) -> bool {
        let is_board = path.extension().is_some_and(|e| ["kicad_pro", "kicad_sch", "kicad_pcb"].iter().any(|k| e == *k));
        let (Some(many), Some(doc)) = (self.many.as_mut().filter(|_| is_board), &self.doc) else { return false };
        let mut list = many.list.clone();
        let board = path.with_extension("kicad_pcb");
        let added = if board.is_file() { list.add(&doc.path, &board).map_err(Said::from) } else { Err(say!("{} has no board yet", path.display())) };
        match added {
            Ok(()) => self.change_many(list),
            Err(e) => many.wrong = Some(e),
        }
        true
    }

    /// Takes another choice, keeps it beside the board, and lays the sheet out again.
    fn change_many(&mut self, list: List) {
        let Some(mut many) = self.many.take() else { return };
        // A board that was never saved has no place for it.
        let kept = self.doc.as_ref().filter(|d| d.path.exists()).map(|d| list.write(&d.path));
        many.wrong = kept.and_then(Result::err).map(|e| crate::unread::unwritten(&e).into());
        (many.list, many.written, many.writing) = (list, false, None);
        // What was being laid out is of no use any more.
        many.looking = None;
        self.lay_many(&mut many);
        self.many = Some(many);
    }

    /// The sheet that the page shows, or why there is none.
    pub fn sheet_of_many(&self) -> Option<Result<&Panel, &str>> {
        let many = self.many.as_ref().filter(|m| m.looking.is_none())?;
        many.found.as_ref().map(|f| f.as_ref().map(|f| &f.panel).map_err(String::as_str))
    }

    /// Whether its files are on the disk.
    pub fn has_written_many(&self) -> bool {
        self.many.as_ref().is_some_and(|m| m.written)
    }

    /// Lays the boards out in the background, once the copper is as it will be.
    fn lay_many(&self, many: &mut Many) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.filling.is_busy()) else { return };
        let (send, looking) = channel();
        let (wake, board, list, old) = (self.wake.clone(), doc.board.clone(), many.list.clone(), doc.filling.is_old());
        let (path, read) = (doc.path.clone(), many.read.clone());
        many.of = Arc::downgrade(&board);
        self.compute.pool.spawn(move || {
            let lay = || {
                let mut settled = (*board).clone();
                ecad_connect::settle_nets(&mut settled);
                let others: Result<Vec<Arc<Board>>, String> = list.paths(&path).par_iter().map(|p| other(&read, p)).collect();
                let boards: Vec<Arc<Board>> = std::iter::once(Arc::new(settled)).chain(others?).collect();
                let names = list.names(&path);
                let all: Vec<&Board> = boards.iter().map(|b| &**b).collect();
                let (panel, open) = rayon::join(|| list.lay(&all, &names), || ecad_finish::doubts(&board, old));
                let panel = panel?;
                let mini = Mini::detailed(&panel.board, STROKES);
                Ok(Box::new(Found { panel, boards, names, mini, open: open.into_iter().map(|d| d.text).collect() }))
            };
            let found = lay();
            if send.send(found).is_ok() {
                wake();
            }
        });
        many.looking = Some(looking);
    }

    fn write_many(&self, many: &mut Many) {
        let (Some(doc), Some(Ok(found))) = (&self.doc, &many.found) else { return };
        let name = doc.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let (boards, names, list) = (found.boards.clone(), found.names.clone(), many.list.clone());
        let (panel, folder) = (found.panel.clone(), many.folder.clone());
        let (send, writing) = channel();
        let wake = self.wake.clone();
        self.compute.pool.spawn(move || {
            let write = || {
                std::fs::create_dir_all(&folder)?;
                let all: Vec<&Board> = boards.iter().map(|b| &**b).collect();
                let files = ecad_finish::panel_files(&list.designs(&all, &names), &panel, &name);
                ecad_save::write_all(&files.iter().map(|f| (folder.join(&f.name), &f.bytes)).collect::<Vec<_>>())
            };
            if send.send(write().map_err(|e: std::io::Error| crate::unread::unwritten(&e))).is_ok() {
                wake();
            }
        });
        many.writing = Some(writing);
    }

    pub(crate) fn show_many(&mut self, window: Area) {
        let Some(mut many) = self.many.take() else { return };
        let is_now = self.doc.as_ref().is_some_and(|d| Weak::ptr_eq(&many.of, &Arc::downgrade(&d.board)));
        if many.looking.is_none() && (many.found.is_none() || !is_now) {
            self.lay_many(&mut many);
        }
        match many.looking.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => (many.found, many.looking) = (Some(found), None),
            Some(Err(TryRecvError::Disconnected)) => {
                return self.tell(say!("The panel could not be made"), true);
            }
            _ => {}
        }
        if let Some(done) = many.writing.as_ref().and_then(answered) {
            many.writing = None;
            let done = done.unwrap_or_else(|| Err(FAULT.into()));
            if let Err(e) = done {
                return self.tell(say!("The files could not be written: {e}"), true);
            }
            many.written = true;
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
        let (w, h) = (1040.0f32.min(window.w - 24.0), 680.0f32.min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        let quiet = text(theme::BODY, theme::QUIET);
        self.ui.text(rest.cut_top(22.0), Side::Left, ecad_say::Word(crate::app::Command::Many.name()), head);
        let words = say!("The factory makes them together. You break them apart, or the factory does");
        self.ui.text(rest.cut_top(22.0), Side::Left, words, quiet);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(14.0);

        let mut side = rest.cut_right(CHOICES.min(rest.w * 0.55));
        rest.cut_right(24.0);
        self.ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);
        let found = many.found.as_ref().and_then(|f| f.as_ref().ok());
        if let Some(found) = found {
            draw(&mut self.ui, rest.inset(16.0, 16.0), found);
        } else if many.found.is_none() {
            self.ui.text(rest, Side::Center, say!("Laying out the boards…"), quiet);
        }

        let (own, folder) = match &self.doc {
            Some(d) => (d.path.clone(), d.path.parent().map(Path::to_owned)),
            None => Default::default(),
        };
        let mut list = many.list.clone();
        let mut add = false;
        boards(&mut self.ui, &mut side, &mut list, &own, found.map(|f| &f.panel), &mut add, many.family.as_ref());
        holding(&mut self.ui, &mut side, &mut list);
        if add {
            self.requests.push(Request::ChooseBoard(folder));
        }
        side.cut_top(8.0);
        let mut says: Vec<(Said, bool)> = many.wrong.iter().map(|w| (w.clone().into(), true)).collect();
        match &many.found {
            Some(Ok(found)) => {
                if let Some(first) = found.open.first() {
                    let more = match found.open.len() {
                        1 => Said::default(),
                        n => say!(", and {} more", n - 1),
                    };
                    says.push((say!("The board itself is not finished: {first}{more}"), true));
                }
                // Its size stands below the drawing already.
                let is_careful = |s: &String| s.starts_with("Careful");
                says.extend(found.panel.says.iter().skip(1).map(|s| (s.clone().into(), is_careful(s))));
            }
            Some(Err(why)) => says.push((why.clone().into(), true)),
            None => {}
        }
        self.ui.scrolled("many says", side, |ui, mut inside| {
            let top = inside.y;
            for (words, is_warning) in &says {
                let lines = ui.wrapped(words, inside.w - 18.0 - 10.0, 8, text(theme::BODY, theme::TEXT));
                let mut row = inside.cut_top(lines.len() as f32 * STEP + 8.0);
                let dot = row.cut_left(18.0);
                let color = if *is_warning { theme::WARNING } else { theme::CONTROL };
                ui.fill(Area::new(dot.x + 1.0, dot.y + 6.0, 6.0, 6.0), 3.0, color);
                for line in lines {
                    ui.text(row.cut_top(STEP), Side::Left, &line, text(theme::BODY, theme::TEXT));
                }
            }
            inside.y - top
        });

        if many.written {
            close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0)) || go;
            foot.cut_right(8.0);
            if self.ui.side_button("Show the folder", foot.cut_right(120.0), say!("Show the folder")) {
                self.requests.push(Request::Show(many.folder.clone()));
            }
        } else {
            if found.is_some() && many.looking.is_none() && many.writing.is_none() {
                let is_open = found.is_some_and(|f| !f.open.is_empty());
                let label = if is_open { say!("Make them anyway") } else { say!("Make the files") };
                go = self.ui.main_button(label, foot.cut_right(160.0)) || go && !is_open;
                foot.cut_right(8.0);
                if go {
                    self.write_many(&mut many);
                }
            }
            close |= self.ui.side_button("Cancel", foot.cut_right(90.0), say!("Cancel"));
        }
        let words = match (many.writing.is_some(), many.written) {
            (true, _) => say!("Writing the files…"),
            (_, true) => say!("They are in the folder “{FOLDER}” next to the board"),
            _ => say!("They go to the folder “{FOLDER}” next to the board"),
        };
        self.ui.text(foot, Side::Left, &words, text(theme::SMALL, theme::QUIET));

        if close {
            return;
        }
        let is_changed = list != many.list;
        self.many = Some(many);
        if is_changed {
            self.change_many(list);
        }
    }
}

/// The sheet with its grooves.
fn draw(ui: &mut Ui, mut area: Area, found: &Found) {
    let plan = &found.panel.plan;
    let size = plan.size();
    let words = found.panel.says.first().map_or("", String::as_str);
    ui.text(area.cut_bottom(20.0), Side::Center, words, text(theme::SMALL, theme::QUIET));
    area.cut_bottom(6.0);
    let Some(mini) = &found.mini else { return };
    mini.draw(ui, area);
    // The drawing lies in the middle and fills one way.
    let [w, h] = [size.x, size.y].map(|v| v as f32);
    let k = (area.w / w).min(area.h / h);
    let (x, y) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let middle = [plan.bounds.min.x as f32 + w / 2.0, plan.bounds.min.y as f32 + h / 2.0];
    let at = |p: ecad_geom::Pt| [x + (p.x as f32 - middle[0]) * k, y + (p.y as f32 - middle[1]) * k];
    for [a, b] in &plan.scores {
        ui.line(at(*a), at(*b), 1.5, theme::TEXT);
    }
    // Which is which, where they are not all the same.
    if found.names.len() > 1 {
        for c in &plan.copies {
            let ([x, y], [x2, y2]) = (at(c.bounds.min), at(c.bounds.max));
            let (style, name) = (text(theme::SMALL, theme::TEXT).medium(), &found.names[c.design]);
            let w = (ui.width(name, style) + 12.0).min(x2 - x);
            if w > 24.0 && y2 - y > 18.0 {
                let place = Area::new((x + x2 - w) / 2.0, (y + y2) / 2.0 - 9.0, w, 18.0);
                ui.fill(place, theme::SMALL_RADIUS, theme::PANEL.fade(0.85));
                ui.text(place.inset(4.0, 0.0), Side::Center, name, style);
            }
        }
    }
}

/// Reads another board for the sheet, unless it is known as it is now.
fn other(read: &Read, path: &Path) -> Result<Arc<Board>, String> {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let known = |r: &Read| r.lock().ok()?.get(path).filter(|k| k.0 == time).map(|k| k.1.clone());
    if let Some(board) = known(read) {
        return Ok(board);
    }
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut board = Board::open(path).map_err(|e| say!("{name} can't be read: {e}"))?;
    ecad_connect::settle_nets(&mut board);
    let board = Arc::new(board);
    if let Ok(mut all) = read.lock() {
        all.insert(path.to_owned(), (time, board.clone()));
    }
    Ok(board)
}

/// The other boards of the product that a board belongs to.
fn family(board: &Path) -> Option<(String, Vec<(PathBuf, usize)>)> {
    let file = ecad_product::product_of(board)?;
    let product = ecad_product::Product::open(&file).ok()?;
    let own = board.with_extension("kicad_pcb").canonicalize().ok()?;
    let mut out: Vec<(PathBuf, usize)> = Vec::new();
    for used in &product.boards {
        let path = ecad_product::Product::project_of(&file, used).with_extension("kicad_pcb");
        // One that has no board yet can't be made.
        let Some(whole) = path.canonicalize().ok().filter(|p| *p != own) else { continue };
        match out.iter_mut().find(|o| o.0 == whole) {
            Some(o) => o.1 += 1,
            None => out.push((whole, 1)),
        }
    }
    (!out.is_empty()).then_some((product.name, out))
}

/// A number with buttons for less and more. Gives the new one.
fn counter(ui: &mut Ui, row: &mut Area, name: &str, now: usize) -> Option<usize> {
    let more = ui.side_button(&format!("more {name}"), row.cut_right(ROW).inset(2.0, 2.0), "+");
    ui.text(row.cut_right(36.0), Side::Center, &now.to_string(), text(theme::BODY, theme::TEXT).semibold());
    let fewer = ui.side_button(&format!("fewer {name}"), row.cut_right(ROW).inset(2.0, 2.0), "−");
    match (more, fewer) {
        (true, _) => Some(now + 1),
        (_, true) if now > 1 => Some(now - 1),
        _ => None,
    }
}

/// Which boards are on the sheet, and how many of each. What was chosen for a person is shown where they left it open.
fn boards(
    ui: &mut Ui,
    side: &mut Area,
    list: &mut List,
    board: &Path,
    now: Option<&Panel>,
    add: &mut bool,
    family: Option<&(String, Vec<(PathBuf, usize)>)>,
) {
    let body = text(theme::BODY, theme::TEXT);
    let plan = now.map(|n| &n.plan);
    if list.others.is_empty() {
        for (name, is_down) in [(say!("Beside each other"), false), (say!("Below each other"), true)] {
            let mut row = side.cut_top(ROW);
            let here = plan.map(|p| if is_down { p.down } else { p.across });
            let asked = if is_down { list.wish.down } else { list.wish.across };
            if let Some(n) = counter(ui, &mut row, name.english(), asked.or(here).unwrap_or(1)) {
                // The other one stays as it is seen, or it would jump while one counts.
                let other = plan.map(|p| if is_down { p.across } else { p.down });
                let w = &mut list.wish;
                let (a, b) = if is_down { (&mut w.down, &mut w.across) } else { (&mut w.across, &mut w.down) };
                (*a, *b) = (Some(n), b.or(other));
            }
            ui.text(row, Side::Left, name, body);
        }
    } else {
        let names = list.names(board);
        // Nothing is known about boards that were just added.
        let seen = |i: usize| plan.map(|p| p.copies.iter().filter(|c| c.design == i).count()).filter(|n| *n > 0);
        let is_turned = |i: usize| plan.is_some_and(|p| p.copies.iter().any(|c| c.design == i && c.is_turned));
        let own = Other { file: String::new(), count: list.count, turned: list.turned };
        let mut all: Vec<Other> = std::iter::once(own).chain(list.others.iter().cloned()).collect();
        let (mut counted, mut gone) = (None, None);
        for (i, name) in names.iter().enumerate() {
            let mut row = side.cut_top(ROW);
            let place = row.cut_right(26.0).inset(1.0, 3.0);
            if i > 0 && ui.icon_button(&format!("take off {name}"), place, Icon::Close, false) {
                gone = Some(i);
            }
            if ui.icon_button(&format!("turn {name}"), row.cut_right(28.0).inset(1.0, 2.0), Icon::Turn, all[i].turned.is_some()) {
                all[i].turned = Some(!all[i].turned.unwrap_or_else(|| is_turned(i)));
            }
            let count = all[i].count.or(seen(i)).unwrap_or(1);
            if let Some(n) = counter(ui, &mut row, name, count) {
                counted = Some((i, n));
            }
            ui.text(row, Side::Left, name, body);
        }
        if let Some((i, n)) = counted {
            // The others stay as they are seen.
            for (k, o) in all.iter_mut().enumerate() {
                o.count = if k == i { Some(n) } else { o.count.or(seen(k)) };
            }
        }
        if let Some(i) = gone {
            all.remove(i);
        }
        let own = all.remove(0);
        (list.count, list.turned, list.others) = (own.count, own.turned, all);
        if list.others.is_empty() {
            // Alone again, it lies in rows.
            (list.count, list.turned) = (None, None);
        }
    }
    let mut row = side.cut_top(ROW);
    *add = ui.side_button("another board", row.cut_left(150.0).inset(0.0, 2.0), say!("Add another board…"));
    let missing = |list: &List, p: &Path| !list.paths(board).iter().any(|o| o.canonicalize().is_ok_and(|o| o == p));
    if let Some((name, others)) = family
        && others.iter().any(|(p, _)| missing(list, p))
    {
        row.cut_left(8.0);
        let label = say!("All of {name}");
        let w = (ui.width(&label, text(theme::BODY, theme::TEXT).medium()) + 24.0).min(row.w);
        if ui.side_button("whole product", row.cut_left(w).inset(0.0, 2.0), &label) {
            for (path, n) in others {
                if missing(list, path) && list.add(board, path).is_ok() && others.iter().any(|o| o.1 > 1) {
                    list.count = list.count.or(Some(1));
                    if let Some(o) = list.others.last_mut() {
                        o.count = Some(*n);
                    }
                }
            }
        }
    }
}

/// What holds the boards, and the way back to what is chosen by itself.
fn holding(ui: &mut Ui, side: &mut Area, list: &mut List) {
    side.cut_top(6.0);
    ui.text(side.cut_top(22.0), Side::Left, say!("What holds them"), text(theme::BODY, theme::QUIET));
    let cuts = [
        (say!("Best"), None),
        (say!("Grooves"), Some(Cut::Score)),
        (say!("Bridges"), Some(Cut::Tabs)),
        (say!("Uncut"), Some(Cut::Uncut)),
    ];
    if let Some(cut) = ui.one_of("cut", side.cut_top(32.0), &cuts, list.wish.cut) {
        list.wish.cut = cut;
    }
    side.cut_top(8.0);
    let rails = list.wish.rails.unwrap_or(list.wish.cut != Some(Cut::Uncut));
    if ui.check("rails", side.cut_top(24.0), say!("Strips for the machine that puts parts on"), rails) {
        list.wish.rails = Some(!rails);
    }
    let is_own = list.wish != Wish::default() || list.count.or(list.others.iter().find_map(|o| o.count)).is_some();
    let is_own = is_own || list.turned.or(list.others.iter().find_map(|o| o.turned)).is_some();
    let place = side.cut_top(28.0);
    if is_own && ui.side_button("best many", Area { w: 160.0, h: 26.0, ..place }, say!("Choose the best again")) {
        (list.wish, list.count, list.turned) = Default::default();
        for o in &mut list.others {
            (o.count, o.turned) = (None, None);
        }
    }
}