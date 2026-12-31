//! Part libraries that a team shares: brings them together in the background, and tells what is newer there than in the
//! design. Their window is `team_page.rs`, and all the work is that of `ecad-team`.

use crate::app::{App, Command};
use crate::change::Mark;
use crate::guide_view::Click;
use crate::input::Key;
use crate::team_page::Page;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_library::{Libraries, Places};
use ecad_team::{News, Newer, Put, Report, Team};
use std::collections::{HashMap, HashSet, VecDeque};
use ecad_sexpr::Doc;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::SystemTime;

/// Seconds between two looks at a shared folder. At a git repository it is every so many times.
const OFTEN: f64 = 60.0;
const GIT: usize = 5;
/// Seconds without a change before a design is compared with the libraries.
const CALM: f64 = 1.0;
const LINE: f32 = 18.0;

/// Something that takes a moment, or waits for a server. It gets the folder of the own parts.
type Work = Box<dyn FnOnce(&Path) -> Said + Send>;

/// What came of it.
#[derive(Default)]
pub(crate) struct Said {
    pub notice: Option<(String, bool)>,
    /// For the window about it.
    pub reply: Option<Reply>,
}

pub(crate) enum Reply {
    Joined(String),
    /// What became of parts that were given to the library with this name.
    Put(String, Put),
    Failed(String),
    Done,
}

/// The libraries as they are on this computer.
struct Seen {
    teams: Vec<Team>,
    /// What people have to know, with the name of the library.
    notes: Vec<(String, String)>,
    /// Another number, other parts.
    stamp: u64,
}

pub(crate) struct Crew {
    pub teams: Arc<Vec<Team>>,
    pub notes: Vec<(String, String)>,
    stamp: u64,
    /// Somebody has looked whether there are any.
    is_known: bool,
    waiting: VecDeque<Work>,
    running: Option<Receiver<(Seen, Said)>>,
    /// When the next look at the others is due.
    next: Option<f64>,
    rounds: usize,
    look: Look,
    pub page: Option<Page>,
    review: Option<Review>,
    /// A footprint that was drawn just now. The copy has it a moment later.
    pub saved: Option<(String, Doc)>,
}

impl Default for Crew {
    fn default() -> Crew {
        let none = Default::default;
        let (teams, notes, waiting) = (none(), Vec::new(), VecDeque::new());
        Crew { teams, notes, stamp: 0, is_known: false, waiting, running: None, next: Some(0.0), rounds: 0, look: Look::default(), page: None, review: None, saved: None }
    }
}

type Key3 = (PathBuf, Option<Mark>, u64);

/// What of the design is newer in a library.
#[derive(Default)]
struct Look {
    /// The state that was looked at, or will be.
    of: Option<Key3>,
    since: f64,
    is_due: bool,
    coming: Option<(PathBuf, Receiver<Vec<Newer>>)>,
    found: Vec<Newer>,
    /// Those that a person has seen and left.
    later: HashSet<(String, u64)>,
    /// The line above the foot tells it, and was not open before.
    opened: bool,
    is_told: bool,
}

/// The window that shows each of them.
#[derive(Default)]
struct Review {
    /// Where somebody has said something else than what is usual.
    ticks: HashMap<String, bool>,
    tall: f32,
}

/// A part of a shared library that somebody draws on.
#[derive(Clone)]
pub(crate) struct Lent {
    folder: PathBuf,
    team: String,
    part: String,
    /// How it was when they began.
    pub text: String,
}

impl Lent {
    pub fn is_called(&self, name: &str) -> bool {
        Path::new(&self.part).file_stem().is_some_and(|s| *s == *ecad_parts::file_name(name))
    }
}

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs())
}

/// `by Anna, 3 days ago`
pub(crate) fn by(who: &str, when: u64) -> String {
    let ago = crate::newer::ago(now().saturating_sub(when));
    if who.is_empty() { ago } else { format!("by {who}, {ago}") }
}

pub(crate) fn large(words: &str) -> String {
    let mut all = words.chars();
    all.next().map_or(String::new(), |c| c.to_uppercase().chain(all).collect())
}

/// Every one of them, without waiting for a program that is changing it.
fn seen(own: &Path) -> Seen {
    let mut out = Seen { teams: Vec::new(), notes: Vec::new(), stamp: 0 };
    let shared = ecad_library::team::teams(own);
    if shared.is_empty() {
        return out;
    }
    let mut hash = DefaultHasher::new();
    let libraries = Libraries::with(&Places { own: own.to_owned(), ..Places::of_user(Path::new("")) });
    for one in shared {
        let team = match Team::peek(&one.folder) {
            Ok(team) => team,
            Err(e) => {
                out.notes.push((one.name, e.to_string()));
                continue;
            }
        };
        (&team.name, team.folder()).hash(&mut hash);
        for p in team.parts() {
            (&p.change.id, p.approved.is_some()).hash(&mut hash);
        }
        for name in team.hidden(&libraries) {
            let words = format!("Another library of yours is called {name}, too. That one is used, and not the shared one");
            out.notes.push((team.name.clone(), words));
        }
        out.teams.push(team);
    }
    out.stamp = hash.finish();
    out
}

pub(crate) fn failed(why: impl ToString) -> Said {
    Said { notice: None, reply: Some(Reply::Failed(large(&why.to_string()))) }
}

/// What a person hears after they asked for it.
fn told(name: &str, report: &Report, waiting: usize) -> (String, bool) {
    let count = |n: usize| if n == 1 { "1 change".to_owned() } else { format!("{n} changes") };
    if report.away.is_some() {
        let more = if waiting > 0 { format!(". {} of yours will go there later", count(waiting)) } else { String::new() };
        return (format!("{name} is away just now. Your copy goes on working{more}"), false);
    }
    if let [first, ..] = &report.clashes[..] {
        return (format!("Two people changed the same thing in {}. Look at it in the list", first.id), true);
    }
    let words = match (report.brought.len(), report.sent) {
        (0, 0) => format!("{name} is the same everywhere"),
        (new, 0) => format!("{} came from the others", count(new)),
        (0, sent) => format!("{} went to the others", count(sent)),
        (new, sent) => format!("{} came from the others, and {} went to them", count(new), count(sent)),
    };
    (words, false)
}

/// Opens a library, does something with it and sends that to the others.
pub(crate) fn with_team(folder: &Path, act: impl FnOnce(&mut Team) -> Result<Said, ecad_team::Error>) -> Said {
    let done = || {
        let mut team = Team::open(folder)?;
        team.look()?;
        let mut said = act(&mut team)?;
        let report = team.sync()?;
        if report.away.is_some() || !report.clashes.is_empty() {
            said.notice = Some(told(&team.name, &report, team.waiting()));
        }
        Ok::<_, ecad_team::Error>(said)
    };
    done().unwrap_or_else(failed)
}

/// Looks at all shared places once, those of git only now and then.
fn round(own: &Path, with_git: bool) -> Said {
    let mut said = Said::default();
    for one in ecad_library::team::teams(own) {
        let is_git = Team::peek(&one.folder).is_ok_and(|t| t.is_git());
        if is_git && !with_git {
            continue;
        }
        // Whatever is wrong with it stands in its window.
        let Ok(mut team) = Team::open(&one.folder) else { continue };
        let Ok(report) = team.sync() else { continue };
        if !report.clashes.is_empty() {
            said.notice = Some(told(&team.name, &report, 0));
        }
    }
    said
}

impl App {
    pub(crate) fn own_folder(&self) -> Option<PathBuf> {
        self.own_parts().map(|s| s.folder().to_owned())
    }

    /// Does something with the shared libraries, after what was asked before.
    pub(crate) fn ask_team(&mut self, work: impl FnOnce(&Path) -> Said + Send + 'static) {
        self.crew.waiting.push_back(Box::new(work));
        self.look_at_team();
    }

    /// Brings all of them together now, and says what came of it.
    pub(crate) fn sync_team(&mut self, folder: PathBuf) {
        self.ask_team(move |_| {
            let done = Team::open(&folder).and_then(|mut t| Ok((t.sync()?, t)));
            done.map_or_else(failed, |(report, team)| Said {
                notice: Some(told(&team.name, &report, team.waiting())),
                reply: Some(Reply::Done),
            })
        });
    }

    /// Whether something is still being done with the shared libraries, or looked up in them.
    pub fn is_busy_with_team(&self) -> bool {
        let look = &self.crew.look;
        !self.crew.is_known || self.crew.running.is_some() || !self.crew.waiting.is_empty() || look.is_due || look.coming.is_some()
    }

    pub(crate) fn time_to_team(&self) -> Option<f64> {
        let look = &self.crew.look;
        let calm = (look.is_due && look.coming.is_none()).then_some(look.since + CALM);
        let next = self.crew.next.filter(|_| self.crew.running.is_none());
        calm.into_iter().chain(next).map(|t| (t - self.now).max(0.0)).reduce(f64::min)
    }

    /// Hears what became of the work, and begins what is next.
    pub(crate) fn look_at_team(&mut self) {
        if let Some(running) = &self.crew.running {
            let (seen, said) = match running.try_recv() {
                Ok(both) => both,
                Err(TryRecvError::Empty) => return self.look_for_newer(),
                Err(TryRecvError::Disconnected) => {
                    self.crew.running = None;
                    return self.hear_of_team(failed(crate::parts::FAULT));
                }
            };
            self.crew.running = None;
            self.crew.is_known = true;
            self.crew.next = (!seen.teams.is_empty()).then_some(self.now + OFTEN);
            self.crew.notes = seen.notes;
            self.crew.saved = None;
            if std::mem::replace(&mut self.crew.stamp, seen.stamp) != seen.stamp {
                self.shelves.renew(self.own_parts.as_deref(), &self.compute, &self.wake);
            }
            self.crew.teams = Arc::new(seen.teams);
            self.hear_of_team(said);
        }
        let is_due = self.crew.next.is_some_and(|t| t <= self.now);
        let work = self.crew.waiting.pop_front().or_else(|| {
            let is_next = is_due.then_some(self.crew.rounds)?;
            self.crew.rounds += 1;
            Some(Box::new(move |own: &Path| round(own, is_next % GIT == 0)) as Work)
        });
        if let Some(work) = work {
            let Some(own) = self.own_folder() else {
                (self.crew.next, self.crew.is_known) = (None, true);
                return self.hear_of_team(failed("No folder for your own parts was found"));
            };
            let (send, news) = channel();
            let wake = self.wake.clone();
            (self.crew.running, self.crew.next) = (Some(news), None);
            // It waits for a server, so it takes no place from those who work.
            std::thread::spawn(move || {
                let said = work(&own);
                if send.send((seen(&own), said)).is_ok() {
                    wake();
                }
            });
        }
        self.look_for_newer();
    }

    fn hear_of_team(&mut self, said: Said) {
        if let Some((words, is_bad)) = said.notice {
            self.tell(words, is_bad);
        }
        let Some(reply) = said.reply else { return };
        match &mut self.crew.page {
            Some(page) => page.hear(reply),
            None => {
                if let Reply::Failed(why) = reply {
                    self.tell(why, true);
                }
            }
        }
    }

    /// Compares what is open with the shared libraries, once it is left alone for a moment.
    fn look_for_newer(&mut self) {
        let look = &mut self.crew.look;
        if let Some((path, coming)) = &look.coming {
            match coming.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(found) if look.of.as_ref().is_some_and(|k| k.0 == *path) => look.found = found,
                _ => {}
            }
            look.coming = None;
        }
        let Some(doc) = &self.doc else { return look.found.clear() };
        let key = (doc.path.clone(), doc.versions.mark(), self.crew.stamp);
        if look.of.as_ref() != Some(&key) {
            if look.of.as_ref().is_none_or(|k| k.0 != key.0) {
                look.found.clear();
                look.is_told = false;
                // Somebody may have joined one with the command since.
                if self.crew.teams.is_empty() && self.crew.next.is_none() && self.crew.running.is_none() {
                    self.crew.next = Some(self.now);
                }
            }
            (look.of, look.since, look.is_due) = (Some(key), self.now, true);
        }
        if self.crew.teams.is_empty() {
            look.is_due = false;
            return look.found.clear();
        }
        let is_calm = self.moving.is_none() && self.drag.is_none() && self.drawing.is_none();
        if !look.is_due || self.now < look.since + CALM || !is_calm {
            return self.tell_of_newer();
        }
        look.is_due = false;
        let (send, news) = channel();
        look.coming = Some((doc.path.clone(), news));
        let folder = doc.path.parent().unwrap_or(Path::new("")).to_owned();
        let (teams, own, wake) = (self.crew.teams.clone(), self.own_parts.clone(), self.wake.clone());
        let board = doc.pages.is_none().then(|| doc.board.clone());
        let design = doc.pages.as_ref().map(|p| p.design.clone());
        self.compute.pool.spawn(move || {
            let libraries = crate::shelf::libraries(&folder, own.as_deref());
            let mut all = match (board, design) {
                (Some(board), _) => ecad_team::of_board(&teams, &libraries, &board),
                (_, Some(design)) => ecad_team::of_design(&teams, &libraries, &design),
                _ => Vec::new(),
            };
            all.sort_by_key(|n| (n.news != News::Newer, !n.is_easy()));
            if send.send(all).is_ok() {
                wake();
            }
        });
    }

    /// Those that nobody has looked at yet.
    fn fresh(&self) -> impl Iterator<Item = &Newer> {
        let look = &self.crew.look;
        look.found.iter().filter(|n| n.news == News::Newer && !look.later.contains(&(n.id.clone(), n.when)))
    }

    /// Opens the line above the foot for it, but not while somebody is busy.
    fn tell_of_newer(&mut self) {
        let has_some = self.fresh().next().is_some();
        if !has_some || self.crew.look.is_told || self.ui.blocked || self.takes_text() || self.ui.is_held() || self.looks_only() {
            return;
        }
        self.crew.look.is_told = true;
        if self.guide.run().is_none() {
            self.crew.look.opened = !self.guide.shown;
            (self.guide.shown, self.guide.stage) = (true, None);
        }
    }

    /// What the line above the foot says about parts that are newer in a shared library: its title, more, and buttons.
    pub(crate) fn newer_words(&self) -> Option<(String, String, Vec<(String, Click)>)> {
        if !self.crew.look.is_told {
            return None;
        }
        let all: Vec<&Newer> = self.fresh().collect();
        let easy = all.iter().filter(|n| n.is_easy()).count();
        let undo = self.keys_for(Command::Undo);
        let (title, mut says) = match &all[..] {
            [] => return None,
            [one] => {
                let what = match &one.what[..] {
                    [] => "drawn anew".to_owned(),
                    [w] => w.clone(),
                    [w, more @ ..] => format!("{w}, and {} more", more.len()),
                };

                let name = one.id.split_once(':').map_or(one.id.as_str(), |(_, n)| n);
                (format!("Newer: {name}"), format!("Changed in the shared library {}: {what}. ", by(&one.who, one.when)))

            }
            _ => {
                let names: Vec<String> = all.iter().map(|n| n.id.clone()).collect();
                (format!("{} parts are newer in the shared library", all.len()), format!("{}. ", crate::draw_part::few(&names)))
            }
        };
        let take = match (all.len(), easy) {
            (1, 1) => "Take it in".to_owned(),
            (n, e) if n == e => "Take them in".to_owned(),
            (_, e) => format!("Take in {e}"),
        };
        says += &match all.len() - easy {
            0 => format!("{undo} takes it back."),
            1 if easy == 0 => "It needs a look first, as something would end in the open.".to_owned(),
            n => format!("{n} of them need a look first."),
        };
        let mut row = Vec::new();
        if easy > 0 {
            row.push((take, Click::TakeNewer));
        }
        row.push(("See what is new".to_owned(), Click::Run(Command::NewerParts)));
        row.push(("Later".to_owned(), Click::LaterNewer));
        Some((title, says, row))
    }

    /// Those that nothing speaks against.
    pub(crate) fn take_easy(&mut self) {
        let ids = self.fresh().filter(|n| n.is_easy()).map(|n| n.id.clone()).collect();
        self.take_newer(ids);
    }

    /// Leaves them, until something is newer again.
    pub(crate) fn leave_newer(&mut self) {
        let seen: Vec<_> = self.fresh().map(|n| (n.id.clone(), n.when)).collect();
        let look = &mut self.crew.look;
        if look.is_told && !seen.is_empty() && look.opened {
            self.guide.shown = false;
        }
        look.later.extend(seen);
        (look.is_told, look.opened) = (false, false);
    }

    /// Gives all parts of what is open with these names the form of the library, as one step.
    fn take_newer(&mut self, ids: Vec<String>) {
        if self.refuses() || ids.is_empty() {
            return;
        }
        self.drop_tool();
        let Some(doc) = &mut self.doc else { return };
        let folder = doc.path.parent().unwrap_or(Path::new("")).to_owned();
        let libraries = crate::shelf::libraries(&folder, self.own_parts.as_deref());
        let done = match &doc.pages {
            Some(pages) => {
                let mut design = pages.design.clone();
                let has_one = |p: &ecad_schematic::Page| p.symbols.iter().any(|s| ids.contains(&s.lib_id));
                let own: Vec<usize> = (0..design.pages.len()).filter(|i| has_one(&design.pages[*i].1)).collect();
                let done = ecad_team::take_in_design(&libraries, &mut design, &ids);
                done.inspect(|n| if *n > 0 { doc.take_design(design, &own) })
            }
            None => {
                let mut board = ecad_board::Board::clone(&doc.board);
                let done = ecad_team::take_in_board(&libraries, &mut board, &ids);
                done.inspect(|n| if *n > 0 { doc.take_moved(board, "Take in newer parts") })
            }
        };
        let is_page = doc.is_schematic();
        match done {
            Ok(n) => {
                self.behind |= is_page;
                self.after_change();
                let undo = self.keys_for(Command::Undo);
                let it = if n == 1 { "1 part is" } else { &format!("{n} parts are") };
                self.tell(format!("{it} as in the shared library now. {undo} takes it back"), false);
                // Who takes that back does not want to be told again.
                self.leave_newer();
                self.crew.look.found.retain(|f| !ids.contains(&f.id));
            }
            Err(e) => self.tell(format!("They could not be taken in: {e}"), true),
        }
    }

    /// The parts of what is open that are newer in a shared library, and whether nothing speaks against them.
    pub fn newer_parts(&self) -> Vec<(&str, bool)> {
        self.crew.look.found.iter().map(|n| (&*n.id, n.is_easy())).collect()
    }

    pub(crate) fn open_newer_parts(&mut self) {
        (self.palette, self.chooser, self.prefs_open) = (None, None, false);
        self.crew.review = Some(Review { ticks: HashMap::new(), tall: 200.0 });
        // Not what it was a minute ago.
        self.crew.next = Some(self.now);
        self.crew.look.is_due = true;
    }

    pub(crate) fn has_team_window(&self) -> bool {
        self.crew.page.is_some() || self.crew.review.is_some()
    }

    /// Each part that is newer, with what is new about it.
    pub(crate) fn show_newer_parts(&mut self, window: Area) {
        let Some(mut review) = self.crew.review.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut close, mut go) = (false, false);
        for key in std::mem::take(&mut self.ui.input.keys) {
            close |= key == Key::Escape;
            go |= key == Key::Enter;
        }
        let is_busy = self.is_busy_with_team();
        let found = &self.crew.look.found;
        let (head, foot) = (46.0, 64.0);
        let w = 600f32.min(window.w - 24.0);
        let tall = review.tall.clamp(40.0, (window.h - 40.0 - head - foot).max(40.0));
        let h = head + tall + foot + 18.0;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let title = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(28.0), Side::Left, "Newer in the shared library", title);
        let place = rest.cut_top(tall);
        let mut foot = rest.cut_bottom(30.0);
        foot.cut_right(8.0);
        let has_team = !self.crew.teams.is_empty();
        let mut now = 0.0;
        self.ui.scrolled("newer parts", place, |ui, at| {
            let at = Area { w: at.w - 10.0, h: 1e6, ..at };
            now = match found.is_empty() {
                true => {
                    let words = match (has_team, is_busy) {
                        (_, true) => "Comparing the parts of this design with the library…",
                        (true, _) => "Nothing. All parts of this design that come from a shared library are as they are there.",
                        _ => "You share no library yet. With one, a team has the same parts, and each design says when one of its parts was changed.",
                    };
                    ui.paragraph(at, words, LINE, text(theme::BODY, theme::QUIET))
                }
                false => rows(ui, at, found, &mut review.ticks),
            };
            now
        });
        if (now - review.tall).abs() > 0.5 {
            review.tall = now;
            self.ui.moving = true;
        }
        let is_on = |n: &&Newer| n.news != News::Gone && *review.ticks.get(&n.id).unwrap_or(&n.is_easy());
        let ids: Vec<String> = self.crew.look.found.iter().filter(is_on).map(|n| n.id.clone()).collect();
        if !has_team && !is_busy {
            if self.ui.main_button("Share parts with a team", foot.cut_right(190.0)) || go {
                self.crew.review = None;
                return self.open_team();
            }
            foot.cut_right(8.0);
        } else if !ids.is_empty() {
            let label = if ids.len() == 1 { "Take in 1 part".to_owned() } else { format!("Take in {} parts", ids.len()) };
            if self.ui.main_button(&label, foot.cut_right(150.0)) || go {
                return self.take_newer(ids);
            }
            foot.cut_right(8.0);
        }
        if self.ui.side_button("close newer parts", foot.cut_right(80.0), "Close") || close || go {
            return;
        }
        self.crew.review = Some(review);
    }

    /// The part of a shared library with this name, to draw on it.
    pub(crate) fn lent(&self, id: &str, is_symbol: bool) -> Option<Lent> {
        self.crew.teams.iter().find_map(|t| {
            let part = t.parts().into_iter().find(|p| p.is_symbol == is_symbol && p.id == id)?.part;
            let text = t.text_of(&part).ok()?;
            Some(Lent { folder: t.folder().to_owned(), team: t.name.clone(), part, text })
        })
    }

    /// A footprint of the libraries as it is now.
    pub(crate) fn footprint_doc(&self, folder: &Path, id: &str) -> Result<Doc, ecad_library::LibraryError> {
        match self.crew.saved.as_ref().filter(|s| s.0 == id) {
            Some((_, doc)) => Ok(doc.clone()),
            None => crate::shelf::libraries(folder, self.own_parts.as_deref()).footprint(id).map(|f| f.doc),
        }
    }

    /// Saves a part for all. What somebody else changed on it in the meantime stays, too. If that does not work, it goes into
    /// the own library, so that nothing is lost.
    pub(crate) fn save_lent(&mut self, lent: Lent, id: &str, new: String, words: String) {
        let (id, store) = (id.to_owned(), self.own_parts());
        self.ask_team(move |_| {
            let done = || {
                let mut team = Team::open(&lent.folder)?;
                team.look()?;
                team.save(&lent.part, &lent.text, &new)?;
                let report = team.sync()?;
                Ok::<_, ecad_team::Error>((report, team.waiting()))
            };
            let notice = match done() {
                Ok((report, _)) if !report.clashes.is_empty() => told(&lent.team, &report, 0),
                Ok((report, _)) if report.away.is_some() => (format!("{words}. {} is away, so the others get it later", lent.team), false),
                Ok(_) => (format!("{words} for all who share {}", lent.team), false),
                Err(why) => {
                    let ending = if lent.part.ends_with("kicad_sym") { "kicad_sym" } else { "kicad_mod" };
                    let name = id.rsplit(':').next().unwrap_or("part");
                    let mut found = ecad_parts::Found::default();
                    found.add(&format!("{name}.{ending}"), new.as_bytes());
                    let kept = store.and_then(|s| s.add(&found, ecad_parts::Same::KeepBoth).ok());
                    let more = if kept.is_some() { ". It is among your own parts now" } else { "" };
                    (format!("{id} could not be saved in {}: {why}{more}", lent.team), true)
                }
            };
            Said { notice: Some(notice), reply: None }
        });
    }
}

/// The list of what is newer. Gives its height.
fn rows(ui: &mut Ui, at: Area, all: &[Newer], ticks: &mut HashMap<String, bool>) -> f32 {
    let (small, warn) = (text(theme::SMALL, theme::QUIET), text(theme::SMALL, theme::WARNING));
    let mut rest = at;
    for (i, n) in all.iter().enumerate() {
        if i > 0 {
            ui.fill(Area { h: 1.0, ..rest.cut_top(9.0) }, 0.0, theme::PANEL_EDGE);
        }
        let mut line = rest.cut_top(24.0);
        let where_ = match n.count {
            1 => n.places.join(", "),
            c if n.places.len() == 1 => format!("{}, {c} times", n.places[0]),
            _ => crate::draw_part::few(&n.places),
        };
        let used = ui.width(&where_, small).min(200.0);
        ui.text(line.cut_right(used + 4.0), Side::Right, &where_, small);
        let kind = if n.is_symbol { "" } else { ", the footprint" };
        if n.news == News::Gone {
            ui.text(line, Side::Left, &format!("{}{kind}", n.id), text(theme::BODY, theme::TEXT));
        } else {
            let on = ticks.get(&n.id).copied().unwrap_or(n.is_easy());
            if ui.check(&format!("newer {}", n.id), line, &format!("{}{kind}", n.id), on) {
                ticks.insert(n.id.clone(), !on);
            }
        }
        rest.x += 26.0;
        rest.w -= 26.0;
        let good = if n.approved.is_some() { ", approved" } else { "" };
        let says = match n.news {
            News::Newer => format!("Changed {}{good}", by(&n.who, n.when)),
            News::Changed => "It was changed in this design. Taking it in takes that away".to_owned(),
            News::Gone => format!("Taken out of the library {}. It stays in this design", by(&n.who, n.when)),
        };
        let style = if n.news == News::Changed { warn } else { small };
        ui.text(rest.cut_top(LINE), Side::Left, &says, style);
        for (words, style) in n.care.iter().map(|c| (c, warn)).chain(n.what.iter().map(|w| (w, small))) {
            let h = ui.paragraph(rest, &large(words), LINE, style);
            rest.cut_top(h);
        }
        rest.x -= 26.0;
        rest.w += 26.0;
        rest.cut_top(6.0);
    }

    rest.y - at.y
}
