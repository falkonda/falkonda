//! "What it does", at the top of what has changed: both versions of a board are powered up in the background, and what
//! the new one does differently is told in words. A click shows the part or net that it is about.

use crate::app::App;
use crate::document::{Document, Goal, Target};
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use crate::why::sign;
use ecad_advice::Verdict;
use ecad_behaviour::{Behaviour, Shift, Turn, headline, shifts};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_schematic::Design;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

const STEP: f32 = 16.0;
const GAP: f32 = 7.0;
/// Rows, as long as nobody asks for more, so that the list of changes below stays in sight.
const FEW: usize = 4;
/// Lines of a row that is not picked.
const SHORT: usize = 2;
/// What takes longer than this is only worked out again when one asks for it.
const LONG: Duration = Duration::from_secs(20);

enum News {
    /// The version from before, which stays as it is.
    Old(Arc<Behaviour>),
    Found(Vec<Shift>, Option<String>),
}

struct Running {
    stop: Arc<AtomicBool>,
    news: Receiver<News>,
    since: Instant,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What the board does differently from the version that it is compared with.
#[derive(Default)]
pub(crate) struct Doing {
    old: Option<Arc<Behaviour>>,
    running: Option<Running>,
    /// The board that this is about.
    board: Weak<Board>,
    /// The board has changed since, and it takes too long to follow each change.
    is_old: bool,
    took: Duration,
    found: Option<Vec<Shift>>,
    trouble: Option<String>,
    picked: Option<usize>,
    whole: bool,
}

/// What a click in the list asks for.
pub(crate) enum Asked {
    Show(usize),
    Again,
    All,
}

impl Doing {
    pub fn found(&self) -> Option<&[Shift]> {
        self.found.as_deref().filter(|_| self.running.is_none() && !self.is_old)
    }

    /// Follows the board, which is `now`, and takes what was found.
    pub fn hear(&mut self, now: &Arc<Board>) {
        while let Some(running) = &self.running {
            match running.news.try_recv() {
                Ok(News::Old(old)) => self.old = Some(old),
                Ok(News::Found(found, trouble)) => {
                    // The row that is picked stays so, if it is still there.
                    let kept = self.picked.and_then(|i| self.found.as_ref()?.get(i));
                    let is_it = |k: &Shift, s: &Shift| k.kind == s.kind && k.name == s.name && k.part == s.part;
                    self.picked = kept.and_then(|k| found.iter().position(|s| is_it(k, s)));
                    self.took = running.since.elapsed();
                    (self.found, self.trouble, self.running) = (Some(found), trouble, None);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.trouble = Some("this program has a fault there".to_owned());
                    (self.found, self.running) = (Some(Vec::new()), None);
                }
            }
        }
        let is_same = std::ptr::eq(self.board.as_ptr(), Arc::as_ptr(now));
        self.is_old = !is_same && self.found.is_some() && self.took > LONG;
    }

    /// Whether the board has to be powered up, as it is another one than before.
    pub fn wants(&self, now: &Arc<Board>) -> bool {
        !self.is_old && !std::ptr::eq(self.board.as_ptr(), Arc::as_ptr(now))
    }

    /// Both are the same again. What the old one does is still known.
    pub fn forget(&mut self) {
        *self = Doing { old: self.old.take(), whole: self.whole, ..Doing::default() };
    }

    pub fn again(&mut self) {
        (self.took, self.is_old) = (Duration::ZERO, false);
    }

    pub fn whole(&mut self) {
        self.whole = true;
    }

    /// Powers both up in the background. The one from before only once. `settings` are for each of them, and
    /// `design` is the schematic, which knows the names of pins.
    pub fn begin(
        &mut self,
        [then, now]: [Arc<Board>; 2],
        project: Option<String>,
        design: Option<Design>,
        settings: [Settings; 2],
        pool: Arc<rayon::ThreadPool>,
        wake: crate::app::Wake,
    ) {
        let (send, news) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.board = Arc::downgrade(&now);
        self.running = Some(Running { stop: stop.clone(), news, since: Instant::now() });
        let known = self.old.clone();
        std::thread::spawn(move || {
            pool.install(|| {
                let new = Board::clone(&now);
                // Whoever changes the board next need not copy it.
                drop(now);
                let same = ecad_diff::same(&then, &new);
                let [before, after] = settings;
                let old = known.or_else(|| {
                    let mut old = Board::clone(&then);
                    if let Some(project) = project {
                        old.beside.settings = Some(project.into());
                    }
                    Behaviour::of(old, design.as_ref(), &before, &stop).map(Arc::new)
                });
                let Some(old) = old else { return };
                let _ = send.send(News::Old(old.clone()));
                let Some(new) = Behaviour::of(new, design.as_ref(), &after, &stop) else { return };
                let trouble = old.report.as_ref().err().and(new.report.as_ref().err()).cloned();
                let _ = send.send(News::Found(shifts(&old, &new, &same, false), trouble));
            });
            drop(send);
            wake();
        });
    }

    /// The rows that are there: all, or the first of each kind and then the first ones.
    fn shown(&self, found: &[Shift]) -> Vec<usize> {
        if self.whole || found.len() <= FEW + 1 {
            return (0..found.len()).collect();
        }
        let is_first = |i: &usize| *i == 0 || found[i - 1].kind != found[*i].kind;
        let (first, rest): (Vec<usize>, Vec<usize>) = (0..found.len()).partition(is_first);
        let mut out: Vec<usize> = first.into_iter().chain(rest).take(FEW).collect();
        // One that is picked stays in sight.
        out.extend(self.picked.filter(|p| !out.contains(p)));
        out.sort();
        out
    }

    /// Draws the list from `y` on.
    pub fn show(&self, ui: &mut Ui, at: Area, y: &mut f32, seen: Area, now: f64) -> Option<Asked> {
        let mut asked = None;
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        *y += GAP;
        ui.text(Area::new(at.x + 14.0, *y, at.w - 28.0, 22.0), Side::Left, "What it does", body.semibold());
        *y += 24.0;
        let inner = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
        let says = |ui: &mut Ui, y: &mut f32, words: &str, style| {
            *y += ui.paragraph(Area { y: *y, ..inner }, words, STEP, style) + GAP;
        };
        if self.running.is_some() {
            says(ui, y, "Powering both versions up in simulation. Large boards take a while.", small);
            ui.moving_line(Area { y: *y, h: 2.0, ..inner }, now);
            *y += 2.0 + GAP;
        }
        let Some(found) = &self.found else { return asked };
        if self.is_old {
            says(ui, y, "The board has changed since this was worked out.", small);
            let words = "Work it out again";
            let button = Area { y: *y, h: theme::BUTTON, w: ui.width(words, body) + 24.0, ..inner };
            if ui.side_button("behaviour again", button, words) {
                asked = Some(Asked::Again);
            }
            *y += theme::BUTTON + GAP;
        }
        if let Some(why) = &self.trouble {
            says(ui, y, &format!("It can't be powered up: {why}."), small);
            if found.is_empty() {
                return asked;
            }
        } else {
            says(ui, y, &headline(found), body);
        }
        let shown = self.shown(found);
        for (i, s) in found.iter().enumerate().filter(|f| shown.contains(&f.0)) {
            let is_picked = self.picked == Some(i);
            let wide = at.w - 44.0;
            let most = if is_picked { 40 } else { SHORT };
            let words = if s.is_guess { format!("{}. Rests on a guess", s.words()) } else { s.words() };
            let mut letters = words.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            let words = first.collect::<String>() + letters.as_str();
            let names = ui.wrapped(&s.name, wide, 1, body);
            let lines = ui.wrapped(&words, wide, most, small);
            let h = (names.len() + lines.len()) as f32 * STEP + 10.0;
            let place = Area::new(at.x, *y, at.w, h);
            *y += h;
            if place.bottom() < seen.y || place.y > seen.bottom() {
                continue;
            }
            let r = ui.sense(id(("behaviour", i)), place);
            if is_picked || r.hovered {
                ui.fill(place, 0.0, if is_picked { theme::PRESSED } else { theme::HOVER });
            }
            if r.clicked {
                asked = Some(Asked::Show(i));
            }
            let mut own = Area::new(at.x + 14.0, place.y + 5.0, at.w - 28.0, h - 10.0);
            let verdict = match s.turn {
                Turn::Better => Verdict::Good,
                Turn::Worse => Verdict::Flaw,
                Turn::Other => Verdict::Fact,
            };
            let mark = own.cut_left(16.0).cut_top(STEP);
            sign(ui, Area { w: 12.0, x: mark.x - 2.0, ..mark }, verdict);
            for line in &names {
                ui.text(own.cut_top(STEP), Side::Left, line, if is_picked { body.medium() } else { body });
            }
            for line in &lines {
                ui.text(own.cut_top(STEP), Side::Left, line, small);
            }
        }
        if shown.len() < found.len() {
            let place = Area::new(at.x, *y, at.w, theme::ROW);
            *y += theme::ROW;
            let r = ui.sense(id("more behaviour"), place);
            if r.hovered {
                ui.fill(place, 0.0, theme::HOVER);
            }
            if r.clicked {
                asked = Some(Asked::All);
            }
            let words = format!("{} more", found.len() - shown.len());
            ui.text(place.inset(14.0, 0.0), Side::Left, &words, small);
        }
        asked
    }
}

impl App {
    /// What the board does differently from the version that it is compared with, once that is known.
    pub fn behaves(&self) -> Option<&[Shift]> {
        self.differs.doing.found()
    }

    /// Shows what a difference is about on the board, or lets go of it.
    pub fn show_behaviour(&mut self, i: usize) {
        let doing = &mut self.differs.doing;
        doing.picked = if doing.picked == Some(i) { None } else { Some(i) };
        let Some(s) = doing.picked.and_then(|i| doing.found.as_ref()?.get(i)) else {
            return self.select(Vec::new());
        };
        let (part, net, was) = (s.part, s.net, s.was_part.is_some() || s.was_net.is_some());
        let Some(doc) = &self.doc else { return };
        // The board may have lost it since.
        let part = part.filter(|&p| (p as usize) < doc.board.footprints.len());
        let net = net.filter(|n| (n.0 as usize) < doc.board.nets.len());
        match (part, net) {
            (Some(part), _) => self.go_to_warm(Target::Part(part)),
            (None, Some(net)) => self.go_to(Goal::Here(Target::Net(net))),
            (None, None) if was => self.tell("It isn't on this board any more".to_owned(), false),
            (None, None) => {}
        }
    }
}

/// The settings that a person made for the simulation, for a board of another time.
pub(crate) fn settings(app: &App, old: &Document, new: &Document) -> [Settings; 2] {
    // The case was looked at with one of the boards only.
    [old, new].map(|b| ecad_bench::Settings { case: None, ..app.power.settings(b) })
}
