//! A folder with work from another program, or a zip of one, is dropped on the window or chosen.
//! A page says what is in it, and one button brings all designs and libraries over.

use ecad_say::{say, Said, Say};
use crate::parts::FAULT;
use crate::app::{App, Request};
use crate::input::Key;
use crate::question::Next;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_formats::{Level, Report};
use ecad_migrate::{Done, Plan, Progress, place_for};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

const ROW: f32 = 44.0;
const LINE: f32 = 19.0;
/// So many of the names in a note.
const NAMED: usize = 6;

/// Work from another program on its way.
pub(crate) struct Bringing {
    source: PathBuf,
    state: State,
    /// Tells the thread that does the work to end it.
    stop: Arc<AtomicBool>,
}

enum State {
    Looking(Arc<AtomicUsize>, Receiver<Result<Plan, Said>>),
    Found(Box<Plan>),
    Working(Arc<Mutex<Progress>>, Receiver<Result<Done, Said>>),
    Done(Box<Done>),
}

/// What is said about some files that could not be brought over, or need a look.
struct Note {
    text: Said,
    is_bad: bool,
}

impl Drop for Bringing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// The first few names, and how many more there are.
fn few<'a>(all: impl ExactSizeIterator<Item = &'a Path>) -> Said {
    let more = all.len().saturating_sub(NAMED);
    let names = Said::join(all.take(NAMED).map(|p| Said::name(name_of(p))), ", ");
    let more = if more > 0 { say!(" and {more} more") } else { Said::default() };
    names + more
}

impl App {
    /// Looks at what is in a folder or a zip.
    pub(crate) fn bring(&mut self, source: PathBuf) {
        if self.takes_shared_folder(&source) {
            return;
        }

        let (send, coming) = channel();
        let (count, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (wake, path) = (self.wake.clone(), source.clone());
        let (seen, stopped) = (count.clone(), stop.clone());
        std::thread::spawn(move || {
            let go_on = |n: usize| {
                if seen.swap(n, Ordering::Relaxed) / 100 != n / 100 {
                    wake();
                }
                !stopped.load(Ordering::Relaxed)
            };
            let plan = Plan::look(&path, &go_on).map_err(|e| Said::of(&e));
            if send.send(plan).is_ok() {
                wake();
            }
        });
        self.bringing = Some(Bringing { source, state: State::Looking(count, coming), stop });
    }

    /// Whether the folder is still being read or brought over.
    pub fn is_bringing(&self) -> bool {
        let state = self.bringing.as_ref().map(|b| &b.state);
        matches!(state, Some(State::Looking(..) | State::Working(..)))
    }

    /// What was brought over last, while its page is open.
    pub fn brought(&self) -> Option<&Done> {
        match &self.bringing.as_ref()?.state {
            State::Done(done) => Some(done),
            _ => None,
        }
    }

    fn begin_bringing(&mut self, mut bringing: Bringing, plan: Plan) {
        let (send, coming) = channel();
        let progress = Progress { done: 0, total: 0, last: String::new() };
        let progress = Arc::new(Mutex::new(progress));
        let (told, stop, wake) = (progress.clone(), bringing.stop.clone(), self.wake.clone());
        let (source, store, home) = (bringing.source.clone(), self.own_parts(), self.home.clone());
        std::thread::spawn(move || {
            let go_on = |now: Progress| {
                // They come from several threads.
                if let Ok(mut told) = told.lock()
                    && told.done < now.done
                {
                    *told = now;
                }
                wake();
                !stop.load(Ordering::Relaxed)
            };
            let folder = place_for(&source, home.as_deref());
            let done = plan.run(&folder, store.as_ref(), &go_on).map_err(|e| Said::of(&e));
            if send.send(done).is_ok() {
                wake();
            }
        });
        bringing.state = State::Working(progress, coming);
        self.bringing = Some(bringing);
    }

    /// Takes what the threads have found or done.
    pub(crate) fn look_at_bringing(&mut self) {
        let is_unsaved = self.is_unsaved();
        let Some(bringing) = &mut self.bringing else { return };
        let name = name_of(&bringing.source);
        match &bringing.state {
            State::Looking(_, coming) => match coming.try_recv() {
                Ok(Ok(plan)) if plan.is_empty() => {
                    self.bringing = None;
                    self.say_nothing_found(&name, &plan);
                }
                // One design is taken over as if its file was opened. More, or libraries that
                // stay for every project, are worth a look first.
                Ok(Ok(plan)) if is_simple(&plan) => {
                    if let Some(bringing) = self.bringing.take() {
                        self.begin_bringing(bringing, plan);
                    }
                }
                Ok(Ok(plan)) => bringing.state = State::Found(Box::new(plan)),
                Ok(Err(e)) => {
                    self.bringing = None;
                    self.tell(say!("{name} could not be read: {e}"), true);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.bringing = None;
                    self.tell(say!("{name} could not be read: {FAULT}", FAULT = Said::known(FAULT)), true);
                }
            },
            State::Working(_, coming) => match coming.try_recv() {
                Ok(Ok(mut done)) => {
                    // The page is only for what has more to say than the design itself.
                    let only = only_project(&done).is_some() && says_nothing(&done);
                    match done.designs.pop_if(|_| only && !is_unsaved) {
                        Some((_, Ok(new))) => {
                            self.bringing = None;
                            self.leave(Next::Open(new.project.clone()));
                            self.arrive(new);
                        }
                        _ => bringing.state = State::Done(Box::new(done)),
                    }
                    // The own parts are read again with the new libraries.
                    self.shelves.forget();
                    self.chooser = None;
                }
                Ok(Err(e)) => {
                    self.bringing = None;
                    self.tell(say!("{name} could not be brought over: {e}"), true);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.bringing = None;
                    self.tell(say!("{name} could not be brought over: {FAULT}", FAULT = Said::known(FAULT)), true);
                }
            },
            State::Found(_) | State::Done(_) => {}
        }
    }

    fn say_nothing_found(&mut self, name: &str, plan: &Plan) {
        // Those of KiCad need nothing done, so the one that lies highest is opened.
        let own = plan.own.iter().filter(|f| f.file.is_file());
        if let Some(own) = own.min_by_key(|f| f.shown.components().count()) {
            return self.leave(Next::Open(own.file.clone()));
        }
        let others: Vec<&str> = plan.others.keys().copied().collect();
        let why = match others[..] {
            [] => say!("There are no designs or libraries in {name}"),
            _ => say!("{name} has files of {}, which cannot be read yet", others.join(", ")),
        };
        self.tell(why, true);
    }

    pub(crate) fn show_bringing(&mut self, window: Area) {
        let Some(mut bringing) = self.bringing.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let keys = std::mem::take(&mut self.ui.input.keys);
        let enter = keys.contains(&Key::Enter);
        let mut close = keys.contains(&Key::Escape);
        let name = name_of(&bringing.source);
        match &mut bringing.state {
            State::Looking(count, _) => {
                let n = count.load(Ordering::Relaxed);
                let says = if n > 0 { say!("{n} files so far") } else { Said::default() };
                close |= self.busy(window, &say!("Looking through “{name}”"), &says, None);
            }
            State::Working(progress, _) => {
                let now = progress.lock().map(|p| p.clone());
                let (says, part) = match now {
                    Ok(p) if p.total > 0 => (
                        say!("{} of {}: {}", p.done, p.total, p.last),
                        Some(p.done as f32 / p.total as f32),
                    ),
                    _ => (Said::default(), Some(0.0)),
                };
                close |= self.busy(window, &say!("Bringing over “{name}”"), &says, part);
            }
            State::Found(plan) => {
                let (go, no) = self.offer(window, &name, plan);
                close |= no;
                if go || enter {
                    let plan = std::mem::take(&mut **plan);
                    return self.begin_bringing(bringing, plan);
                }
            }
            State::Done(done) => {
                let (open, no) = self.show_brought(window, &name, done);
                close |= no;
                // With one project there is only one thing to go on with.
                let only = only_project(done).filter(|_| no || enter);
                close |= enter;
                if let Some(file) = open.or(only) {
                    // The page can be found again in the notes.
                    return self.leave(Next::Open(file));
                }
            }
        }
        if !close {
            self.bringing = Some(bringing);
        } else if matches!(bringing.state, State::Working(..)) {
            self.tell(say!("Stopped. What was done until then stays"), false);
        }
    }

    /// While something takes long. True if one has enough of it.
    fn busy(&mut self, window: Area, title: impl Say, says: impl Say, part: Option<f32>) -> bool {
        let w = 460.0f32.min(window.w - 24.0);
        let area = Area::new((window.w - w) / 2.0, window.h * 0.4 - 66.0, w, 132.0);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(22.0), Side::Left, title, head);
        self.ui.text(rest.cut_top(22.0), Side::Left, says, text(theme::BODY, theme::QUIET));
        let line = rest.cut_top(12.0).inset(0.0, 4.5);
        match part {
            Some(part) => self.ui.done_line(line, part),
            None => self.ui.moving_line(line, self.now),
        }
        let mut row = rest.cut_bottom(28.0);
        self.ui.side_button("stop bringing", row.cut_right(90.0), say!("Stop"))
    }

    /// What was found. Whether to begin, and whether to leave it.
    fn offer(&mut self, window: Area, name: &str, plan: &Plan) -> (bool, bool) {
        let mut found = Vec::new();
        if !plan.designs.is_empty() {
            found.push({
                let n = plan.designs.len();
                say!("{n} design|{n} designs")
            });
        }
        if !plan.libraries.is_empty() {
            found.push({
                let n = plan.libraries.len();
                say!("{n} library of parts|{n} libraries of parts")
            });
        }
        let title = say!("{} in “{name}”", Said::join(found, " and "));
        let mut says = say!("The old files stay as they are.");
        if !plan.designs.is_empty() {
            says = say!("Each design becomes a project in the new folder “{name} (imported)”. ")
                + says;
        }
        if !plan.libraries.is_empty() {
            says += say!(" The libraries become your own, for every project.");
        }
        let notes = left(plan.others.iter().map(|(p, f)| (*p, f)), &plan.unreadable);
        let files: Vec<&Path> = plan.designs.iter().map(|d| &*d.shown).collect();
        let libraries = plan.libraries.iter().filter_map(|l| Some(&*l.first()?.shown));
        let files: Vec<&Path> = files.into_iter().chain(libraries).collect();
        let row = 24.0;
        let list = |ui: &mut Ui, at: Area, place: Area| {
            for (i, file) in files.iter().enumerate() {
                let line = Area::new(at.x, at.y + i as f32 * row, at.w - 10.0, row);
                if line.bottom() < place.y || line.y > place.bottom() {
                    continue;
                }
                let own = name_of(file);
                let used = ui.text(line, Side::Left, &own, text(theme::BODY, theme::TEXT));
                let folder = file.parent().map_or(String::new(), |p| p.to_string_lossy().into());
                let quiet = text(theme::SMALL, theme::FAINT);
                let mut line = line;
                line.cut_left(used + 12.0);
                ui.text(line, Side::Left, &folder, quiet);
            }
            files.len() as f32 * row
        };
        self.page(window, &title, &says, &notes, say!("Bring all over"), Some(say!("Cancel")), list)
    }

    /// What came of it. A project to open, and whether to leave the page.
    fn show_brought(&mut self, window: Area, name: &str, done: &Done) -> (Option<PathBuf>, bool) {
        let (projects, libraries) = (done.projects().count(), done.new_libraries().count());
        let mut all = Vec::new();
        if !done.designs.is_empty() {
            all.push(say!("{projects} project|{projects} projects"));
        }
        if libraries > 0 {
            all.push(say!("{libraries} library|{libraries} libraries"));
        }
        if all.is_empty() {
            all.push(say!("Nothing"));
        }
        let title = say!("{} from “{name}”", Said::join(all, " and "));
        let folder = name_of(&done.folder);
        let says = say!("They are in the new folder “{folder}”, and notes about all of it too.");
        let mut notes = left(std::iter::empty(), &done.left);
        if let Some(e) = &done.library_error {
            let text = say!("The libraries could not be stored: {e}");
            notes.insert(0, Note { text, is_bad: true });
        }
        for l in done.libraries.iter().filter(|l| !l.without_footprint.is_empty()) {
            let n = l.without_footprint.len();
            let text = say!("Library {}: {n} symbol names a footprint that is in none of the libraries|Library {}: {n} symbols name a footprint that is in none of the libraries", l.name);
            notes.push(Note { text, is_bad: false });
        }
        let yes = if only_project(done).is_some() { say!("Go on") } else { say!("Close") };
        let mut open = None;
        let list = |ui: &mut Ui, at: Area, place: Area| {
            let is_good = |d: &&_| -> bool { matches!(d, &&(_, Ok(_))) };
            let bad = done.designs.iter().filter(|d| !is_good(d));
            let mut y = at.y;
            for (i, (design, result)) in bad.chain(done.designs.iter().filter(is_good)).enumerate()
            {
                let row = Area::new(at.x, y, at.w - 10.0, ROW);
                y += ROW;
                if row.bottom() < place.y || row.y > place.bottom() {
                    continue;
                }
                let mut inner = row.inset(0.0, 4.0);
                let (says, color) = match result {
                    Ok(new) => {
                        let button = inner.cut_right(70.0).inset(0.0, 4.0);
                        if ui.side_button(&format!("open project {i}"), button, say!("Open")) {
                            open = Some(new.project.clone());
                        }
                        inner.cut_right(12.0);
                        (came(&new.report), theme::QUIET)
                    }
                    Err(e) => (say!("Not brought over: {e}"), theme::WARNING),
                };
                let name = match result {
                    Ok(new) => new.project.file_stem().unwrap_or_default().to_string_lossy(),
                    Err(_) => design.shown.file_name().unwrap_or_default().to_string_lossy(),
                };
                let own = text(theme::BODY, theme::TEXT).medium();
                let mut line = inner.cut_top(18.0);
                let used = ui.text(line, Side::Left, &name, own);
                line.cut_left(used + 12.0);
                let folder = design.goal.to_string_lossy();
                ui.text(line, Side::Left, &folder, text(theme::SMALL, theme::FAINT));
                ui.text(inner, Side::Left, &says, text(theme::SMALL, color));
            }
            for l in done.new_libraries() {
                let row = Area::new(at.x, y, at.w - 10.0, ROW);
                y += ROW;
                if row.bottom() < place.y || row.y > place.bottom() {
                    continue;
                }
                let mut inner = row.inset(0.0, 4.0);
                let own = text(theme::BODY, theme::TEXT).medium();
                ui.text(inner.cut_top(18.0), Side::Left, &say!("Library {}", l.name), own);
                let (symbols, footprints) = (l.symbols, l.footprints);
                let says = [say!("{symbols} symbol|{symbols} symbols"), say!("{footprints} footprint|{footprints} footprints")];
                let says = Said::join(says, ", ");
                ui.text(inner, Side::Left, &says, text(theme::SMALL, theme::QUIET));
            }
            y - at.y
        };
        let (close, show) =
            self.page(window, &title, &says, &notes, yes, Some(say!("Show the folder")), list);
        if show {
            self.requests.push(Request::Show(done.folder.clone()));
        }
        (open, close)
    }

    /// A page with a list, notes below it and two buttons. Which of them were pressed.
    #[expect(clippy::too_many_arguments)]
    fn page(
        &mut self,
        window: Area,
        title: impl Say,
        says: impl Say,
        notes: &[Note],
        yes: impl Say,
        other: Option<Said>,
        mut list: impl FnMut(&mut Ui, Area, Area) -> f32,
    ) -> (bool, bool) {
        let w = 640.0f32.min(window.w - 24.0);
        let inside = w - 48.0;
        let quiet = text(theme::BODY, theme::QUIET);
        let away = Area::new(0.0, -1e6, inside, 0.0);
        let about = self.ui.paragraph(Area { h: 8.0 * LINE, ..away }, &says, LINE, quiet);
        let write = |ui: &mut Ui, at: Area| {
            let mut y = at.y;
            for note in notes {
                let color = if note.is_bad { theme::WARNING } else { theme::FAINT };
                ui.fill(Area::new(at.x + 1.0, y + 7.0, 6.0, 6.0), 3.0, color);
                let place = Area::new(at.x + 18.0, y, at.w - 28.0, 20.0 * LINE);
                y += ui.paragraph(place, &note.text, LINE, quiet) + 5.0;
            }
            y - at.y
        };
        let room = (window.h - 170.0 - about).max(ROW);
        let noted = write(&mut self.ui, away).min(room * 0.4);
        let gap = if notes.is_empty() { 0.0 } else { 14.0 };
        let listed = list(&mut self.ui, away, away).min(room - noted - gap);
        let h = 36.0 + 24.0 + about + 12.0 + listed + gap + noted + 18.0 + 34.0;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(24.0), Side::Left, title, head);
        self.ui.paragraph(rest.cut_top(about), says, LINE, quiet);
        rest.cut_top(12.0);
        let place = rest.cut_top(listed);
        self.ui.scrolled("brought", place, |ui, at| list(ui, at, place));
        rest.cut_top(gap);
        let place = rest.cut_top(noted);
        self.ui.scrolled("notes on all", place, write);
        rest.cut_top(18.0);
        let mut row = rest.cut_top(34.0);
        let width = self.ui.width(&yes, text(theme::BODY, theme::TEXT).medium()) + 40.0;
        let yes = self.ui.main_button(yes, row.cut_right(width.max(90.0)));
        row.cut_right(8.0);
        let other = other.is_some_and(|label| {
            let place = row.cut_right(130.0);
            self.ui.frame(place, theme::SMALL_RADIUS, Color::CLEAR, theme::PANEL_EDGE);
            self.ui.button(&label, place, &label, false)
        });
        (yes, other)
    }
}

/// Whether there is one design and nothing else to say about the folder.
fn is_simple(plan: &Plan) -> bool {
    let has_rest = !plan.others.is_empty() || !plan.unreadable.is_empty();
    plan.designs.len() == 1 && plan.libraries.is_empty() && !has_rest
}

/// The project, if one design was brought over and that went well.
fn only_project(done: &Done) -> Option<PathBuf> {
    match &done.designs[..] {
        [(_, Ok(new))] => Some(new.project.clone()),
        _ => None,
    }
}

/// Whether nothing is to be told apart from the designs.
fn says_nothing(done: &Done) -> bool {
    done.libraries.is_empty() && done.library_error.is_none() && done.left.is_empty()
}

/// How well a design came over, in a line.
fn came(report: &Report) -> Said {
    let mut missing = report.notes.iter().filter(|n| n.level == Level::Lost);
    match (missing.next(), missing.count(), report.notes.len()) {
        (None, _, 0) => say!("Everything came over"),
        (None, _, n) => say!("Nothing is missing. {n} note in its folder|Nothing is missing. {n} notes in its folder"),
        (Some(first), 0, _) => say!("Missing: {}", first.said()),
        (Some(first), n, _) => say!("Missing, with {n} more in its notes: {}", first.said()),
    }
}

/// Files that stay behind, by the reason for it.
fn left<'a>(
    others: impl Iterator<Item = (&'a str, &'a Vec<PathBuf>)>,
    unreadable: &[(PathBuf, Said)],
) -> Vec<Note> {
    let mut all: Vec<(Said, Vec<&Path>)> = Vec::new();
    for (program, files) in others {
        let why = say!("Files of {program}, which cannot be brought over yet");
        all.push((why, files.iter().map(PathBuf::as_path).collect()));
    }
    for (file, why) in unreadable {
        match all.iter_mut().find(|(w, _)| w == why) {
            Some((_, files)) => files.push(file),
            None => all.push((why.clone(), vec![file])),
        }
    }
    let note = |(why, files): (Said, Vec<&Path>)| {
        let text = say!("{why}: {}", few(files.into_iter()));
        Note { text: text.into(), is_bad: true }
    };
    all.into_iter().map(note).collect()
}
