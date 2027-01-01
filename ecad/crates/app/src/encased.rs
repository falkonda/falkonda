//! "Check in its case": the case from a STEP file stands around the board in 3D, and a list says what does not meet its
//! opening, what is in the way, and how warm it gets inside. What a person says here is kept beside the board.

use ecad_say::{Said, Say, Word, code, say};
use crate::app::{App, Command, Request};
use crate::broken::names;
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::noise::{head, says};
use crate::power::row;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::{Settings, degrees, three};
use ecad_board::{Board, NetId};
use ecad_compute::Compute;
use ecad_enclosure::{About, Case, Level, Look, Matter, P, Seat, Setup, Solids, Warm, middle, turned};
use ecad_heat::Enclose;
use ecad_intent::Intent;
use ecad_library::Places;
use ecad_render3d::glam::{Vec2, Vec3};
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use ecad_solid::Solid;
use ecad_space::{Finder, Place};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};
use std::time::SystemTime;

const GAP: f32 = 8.0;
const LINE: f32 = 17.0;
/// Rows of what is in order, as long as nobody asks for more.
const FEW: usize = 6;
/// Parts in the list of the warmth.
const WARM: usize = 5;
/// One sees the board through the case.
pub(crate) const GLASS: f32 = 0.26;
/// So much around a place is seen when one goes there, in millimetres.
const NEAR: f32 = 13.0;
/// Seconds after which one looks whether another program has written the file again.
const AGAIN: f64 = 1.0;
/// How far one click moves the board, in millimetres.
const STEPS: [f64; 4] = [0.1, 0.5, 1.0, 10.0];

/// A file as it was read.
pub(crate) struct Read {
    pub(crate) file: PathBuf,
    pub(crate) time: Option<SystemTime>,
    pub(crate) case: Case,
}

/// A board in its case, as it was looked at last.
struct Seen {
    look: Look,
    /// Where the front of the board lies, in its own middle.
    middle: P,
    /// The pieces of the case, to be drawn around the board.
    glass: Solid,
}

enum News {
    Look(Arc<Read>, Box<Seen>, Result<Arc<dyn Enclose>, String>),
    /// The place of the pads, by the names of their parts, and the warmth.
    Warm(Vec<(String, Option<f64>)>, Box<Result<Warm, String>>),
    Trouble(String),
}

/// What the warmth goes by, besides the board and the case.
#[derive(Clone, PartialEq, Debug, Default)]
struct Given {
    volts: Vec<(NetId, f64)>,
    around: f64,
    wind: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum List {
    Fits,
    Pieces,
    ByHand,
}

pub(crate) struct Encased {
    pub open: bool,
    /// Whether it is drawn around the board.
    pub is_shown: bool,
    /// The board whose file was looked for.
    asked: Option<PathBuf>,
    setup: Option<Setup>,
    read: Option<Arc<Read>>,
    seen: Option<Seen>,
    warm: Option<Result<Warm, String>>,
    pads: Vec<(String, Option<f64>)>,
    trouble: Option<String>,
    /// The board that this is about.
    board: Weak<Board>,
    given: Given,
    running: Option<Receiver<News>>,
    /// The case or its place is another than on the graphics card.
    is_fresh: bool,
    /// The person saw no case yet, so the picture makes room for it.
    is_new: bool,
    looked: f64,
    /// A finding, by its number.
    picked: Option<usize>,
    /// It is to be seen in the list.
    reveal: bool,
    piece: Option<usize>,
    whole: Vec<List>,
    step: f64,
    /// How high the list is on the screen.
    room: f32,
}

impl Default for Encased {
    fn default() -> Encased {
        Encased {
            open: false,
            is_shown: true,
            asked: None,
            setup: None,
            read: None,
            seen: None,
            warm: None,
            pads: Vec::new(),
            trouble: None,
            board: Weak::new(),
            given: Given::default(),
            running: None,
            is_fresh: false,
            is_new: true,
            looked: 0.0,
            picked: None,
            reveal: false,
            piece: None,
            whole: Vec::new(),
            step: 0.5,
            room: 0.0,
        }
    }
}

enum Pressed {
    Close,
    Choose,
    Board,
    /// Several boards in the same case.
    More,
    Power,
    Forget,
    Finding(usize),
    Part(u32),
    /// Another word about the case.
    Say(Setup),
}

/// The files that hold cases.
pub(crate) fn is_case(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["step", "stp", "stpz"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

pub(crate) fn time_of(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).ok()?.modified().ok()
}

struct Job {
    board: Arc<Board>,
    path: PathBuf,
    setup: Setup,
    settings: Settings,
    design: Option<Design>,
    read: Option<Arc<Read>>,
    models: Option<PathBuf>,
    compute: Compute,
    wants_warmth: bool,
}

impl Job {
    fn work(self, send: &dyn Fn(News) -> bool) -> Result<(), String> {
        let file = self.setup.case_path(&self.path);
        let time = time_of(&file);
        let read = match self.read.filter(|r| r.file == file && r.time == time) {
            Some(r) => r,
            None => Arc::new(Read { case: Case::open(&file)?, file, time }),
        };
        let board = ecad_bench::filled(Board::clone(&self.board))?;
        // Whoever changes the board next need not copy it.
        drop(self.board);
        let roles = Roles::with_pins(&board, &Drawn::default(), &ecad_bench::all_pins(&board, self.design.as_ref()));
        let folder = self.path.parent().map(PathBuf::from).unwrap_or_default();
        let solids = Solids::new(&board, &mut Finder::new(Places::of_user(&folder)), self.models, self.compute);
        let fitted = solids.fitted(&board, &roles);
        let look = Look::new(read.case.clone(), &fitted, &self.setup)?;
        let mut glass = Solid::default();
        for (_, p) in look.case.pieces.iter().enumerate().filter(|(i, _)| !look.found.own.contains(i)) {
            glass.pieces.extend(p.solid.pieces.iter().cloned().map(|mut p| {
                p.material.opacity = p.material.opacity.min(GLASS);
                p
            }));
        }
        let inside = look.inside(&fitted, &self.setup).map(Arc::new);
        let seen = Seen { middle: middle(fitted.plate), look, glass };
        let enclose = inside.clone().map(|i| i as Arc<dyn Enclose>);
        if !send(News::Look(read, Box::new(seen), enclose)) || !self.wants_warmth {
            return Ok(());
        }
        let mut pads = Vec::new();
        let warm = inside.and_then(|inside| {
            let number = |name: &String| board.footprints.iter().position(|f| f.reference() == name);
            pads = self.setup.pads.iter().map(|name| (name.clone(), number(name).and_then(|i| inside.pad_thick(i)))).collect();
            let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
            let mut settings = self.settings;
            self.setup.heats(&board, &mut settings);
            Warm::new(inside, &fitted, &intent, settings)
        });
        send(News::Warm(pads, Box::new(warm)));
        Ok(())
    }
}

impl Encased {
    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    fn has_case(&self) -> bool {
        self.setup.as_ref().is_some_and(|s| !s.file.is_empty())
    }

    /// The name of the file of the case.
    fn name(&self) -> &str {
        self.setup.as_ref().map_or("", |s| s.file.rsplit('/').next().unwrap_or(&s.file))
    }

    pub fn look(&self) -> Option<&Look> {
        self.seen.as_ref().map(|s| &s.look)
    }

    /// Whether the case is in the picture.
    fn is_drawn(&self) -> bool {
        self.is_shown && self.seen.is_some()
    }

    /// A box around the case, seen from the board.
    pub fn bounds(&self) -> Option<[Vec3; 2]> {
        let seen = self.seen.as_ref().filter(|_| self.is_shown)?;
        let own = &seen.look.found.own;
        let rooms = seen.look.case.pieces.iter().enumerate().filter(|(i, _)| !own.contains(i)).map(|(_, p)| seen.look.found.seat.back_room(p.room));
        let vec = |p: P| Vec3::from_array(p.map(|v| v as f32));
        rooms.map(|r| [vec(r[0]), vec(r[1])]).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }

    /// The case for the picture, and where it stands from the board on. `None` in it if none is shown.
    pub fn glass(&self) -> Option<(&Solid, Place)> {
        let seen = self.seen.as_ref().filter(|_| self.is_shown)?;
        let seat = seen.look.found.seat;
        let short = |p: P| p.map(|v| v as f32);
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| short(seat.back_direction(a)));
        Some((&seen.glass, Place { axes, origin: short(seat.back([0.0; 3])) }))
    }

    /// Whether the picture needs another case than it has.
    pub fn take_fresh(&mut self) -> bool {
        std::mem::take(&mut self.is_fresh)
    }

    /// Where a finding is, seen from the board, and what it looks towards.
    fn place(&self, i: usize) -> Option<(Vec3, Option<Vec3>)> {
        let look = self.look()?;
        let (f, seat) = (look.findings.get(i)?, &look.found.seat);
        let vec = |p: P| Vec3::from_array(p.map(|v| v as f32));
        let out = f.meeting.map(|m| vec(seat.back_direction(look.meetings[m].out)));
        Some((vec(seat.back(f.at)), out))
    }
}

impl App {
    pub(crate) fn encase_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.encased.open = !self.encased.open;
        if self.encased.open {
            self.close_beside(Command::Encase);
            self.encased.asked = None;
            // Only there one sees it.
            if !self.in_space() {
                self.run(Command::Space);
            }
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_encased(&self) -> bool {
        self.encased.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_encased(&mut self) {
        let (open, is_shown) = (self.encased.open, self.encased.is_shown);
        self.encased = Encased { open, is_shown, is_fresh: true, ..Encased::default() };
        self.power.case = None;
    }

    /// What is known about the board in its case: the look, and the warmth once it is worked out.
    pub fn in_case(&self) -> Option<(&Look, Option<&Result<Warm, String>>)> {
        Some((self.encased.look()?, self.encased.warm.as_ref()))
    }

    /// Whether the case is still being looked at.
    pub fn is_busy_with_case(&self) -> bool {
        self.encased.is_busy() || self.joined.as_ref().is_some_and(|p| p.case.is_busy() || p.case.around.is_busy() || p.case.around.is_to_come())
    }

    /// Whether the board has a case that is not looked at yet, so that nothing can be told about its warmth.
    pub(crate) fn case_is_coming(&self) -> bool {
        let (Some(doc), own) = (&self.doc, &self.encased) else { return false };
        own.has_case() && own.trouble.is_none() && !std::ptr::eq(own.board.as_ptr(), Arc::as_ptr(&doc.board))
    }

    /// Looks at the board in its case in the background: when one has opened the page, or wants to know how warm it gets.
    pub(crate) fn look_at_case(&mut self) {
        let is_wanted = self.shows_encased() || self.shows_power() || self.shows_broken();
        if !is_wanted {
            return;
        }
        while let Some(news) = self.encased.running.as_ref().map(Receiver::try_recv) {
            match news {
                Ok(news) => self.take_news_of_case(news),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.encased.running = None,
            }
        }
        let now = self.now;
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let own = &mut self.encased;
        if own.asked.as_ref() != Some(&doc.path) {
            own.asked = Some(doc.path.clone());
            match Setup::load(&doc.path) {
                Some(Ok(setup)) if own.setup.as_ref() != Some(&setup) => (own.setup, own.board) = (Some(setup), Weak::new()),
                Some(Err(trouble)) => own.trouble = Some(trouble),
                _ => {}
            }
        }
        // Another program has saved the case again.
        if now - own.looked > AGAIN && own.running.is_none() {
            own.looked = now;
            if own.read.as_ref().is_some_and(|r| time_of(&r.file).is_some_and(|t| Some(t) != r.time)) {
                (own.board, own.trouble) = (Weak::new(), None);
            }
        }
        if !own.has_case() || own.running.is_some() {
            return;
        }
        let mut settings = self.power.settings(doc);
        settings.case = None;
        let given = Given { volts: settings.volts.clone(), around: settings.around, wind: settings.wind };
        let is_same = std::ptr::eq(self.encased.board.as_ptr(), Arc::as_ptr(&doc.board));
        let wants_warmth = self.shows_encased();
        let is_cold = wants_warmth && (self.encased.given != given || self.encased.warm.is_none());
        if is_same && !(is_cold && self.encased.trouble.is_none()) {
            return;
        }
        if self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        let Some(setup) = self.encased.setup.clone() else { return };
        let (send, running) = channel();
        let wake = self.wake.clone();
        let job = Job {
            board: doc.board.clone(),
            path: doc.path.clone(),
            setup,
            settings,
            design: self.halves().find_map(|d| Some(d.pages.as_ref()?.design.clone())),
            read: self.encased.read.clone(),
            models: self.depth.folder.clone(),
            compute: self.compute.clone(),
            wants_warmth,
        };
        let own = &mut self.encased;
        (own.board, own.given, own.running) = (Arc::downgrade(&job.board), given, Some(running));
        (own.warm, own.trouble) = (None, None);
        // Not in the pool: it waits there for models that are read in it.
        std::thread::spawn(move || {
            let tell = |news| {
                let is_heard = send.send(news).is_ok();
                wake();
                is_heard
            };
            if let Err(trouble) = job.work(&tell) {
                tell(News::Trouble(trouble));
            }
            drop(send);
            wake();
        });
    }

    fn take_news_of_case(&mut self, news: News) {
        let own = &mut self.encased;
        match news {
            News::Look(read, seen, inside) => {
                // The same finding stays open, also if the list has another order now.
                let title = |s: &Seen, i: usize| s.look.findings.get(i).map(|f| (f.about, f.footprint));
                let before = own.picked.and_then(|i| title(own.seen.as_ref()?, i));
                own.picked = before.and_then(|b| (0..seen.look.findings.len()).find(|i| title(&seen, *i) == Some(b)));
                (own.read, own.seen, own.is_fresh) = (Some(read), Some(*seen), true);
                let heat = own.setup.as_ref().map(|s| s.heat.clone()).unwrap_or_default();
                let name = own.name().to_owned();
                self.power.now_in(inside.ok().map(|inside| crate::power::InCase { name, inside, heat }));
                self.depth.touch_now();
                if std::mem::take(&mut self.encased.is_new) && self.in_space() {
                    self.run(Command::Fit);
                }
            }
            News::Warm(pads, warm) => (own.pads, own.warm) = (pads, Some(*warm)),
            News::Trouble(trouble) => {
                (own.trouble, own.seen, own.warm, own.is_fresh) = (Some(trouble), None, None, true);
                self.power.now_in(None);
                self.depth.touch_now();
            }
        }
    }

    fn choose_case(&mut self) {
        let folder = self.doc.as_ref().and_then(|d| d.path.parent()).map(Into::into);
        self.requests.push(Request::ChooseCase(folder));
    }

    /// Takes the STEP file of a case, and looks at the board in it.
    pub fn take_case(&mut self, file: &Path) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let mut setup = self.encased.setup.clone().unwrap_or_default();
        setup.choose(&doc.path, file);
        self.encased.is_new = true;
        self.say_of_case(setup);
        if !self.encased.open {
            self.encase_or_not();
        }
    }

    /// Goes by other words about the case, and keeps them beside the board.
    fn say_of_case(&mut self, setup: Setup) {
        let Some(doc) = &self.doc else { return };
        let kept = setup.save(&doc.path);
        let own = &mut self.encased;
        (own.setup, own.board, own.trouble, own.asked) = (Some(setup), Weak::new(), None, Some(doc.path.clone()));
        // What is still worked out is about the words from before.
        own.running = None;
        if let Err(e) = kept {
            self.tell(say!("What you said about the case could not be kept: {e}"), true);
        }
    }

    /// The board has no case any more. Its STEP file stays.
    fn take_case_away(&mut self) {
        let Some(doc) = &self.doc else { return };
        let gone = std::fs::remove_file(Setup::path(&doc.path));
        self.forget_encased();
        self.power.now_in(None);
        self.depth.touch_now();
        match gone {
            Ok(()) => self.tell(say!("The board has no case any more. The STEP file is still there"), false),
            Err(e) => self.tell(say!("What was kept about the case could not be removed: {e}"), true),
        }
    }

    /// Goes to a finding: its part is selected, and one looks at it from outside.
    fn go_to_finding(&mut self, i: usize) {
        self.encased.picked = Some(i);
        let Some(f) = self.encased.look().and_then(|l| l.findings.get(i)) else { return };
        let (footprint, is_place) = (f.footprint, f.about == About::Place);
        let count = self.doc.as_ref().map_or(0, |d| d.board.footprints.len());
        match footprint.filter(|p| *p < count) {
            Some(p) if self.in_space() => self.select(vec![Target::Part(p as u32)]),
            Some(p) => return self.go_to_warm(Target::Part(p as u32)),
            None => {}
        }
        if !self.in_space() {
            return;
        }
        match self.encased.place(i).filter(|_| !is_place) {
            Some((at, out)) => self.look_at_place(at, out, NEAR),
            None => self.run(Command::Fit),
        }
    }

    /// The marks at the places that do not fit.
    pub(crate) fn draw_case_marks(&mut self, window: Area) {
        if !self.shows_encased() || !self.in_space() || !self.encased.is_drawn() {
            return;
        }
        let design = self.rooms(window).design;
        let Some(look) = self.encased.look() else { return };
        let mut marks = Vec::new();
        for (i, f) in look.findings.iter().enumerate() {
            let is_picked = self.encased.picked == Some(i);
            if (f.level < Level::Doubt && !is_picked) || f.about == About::Place {
                continue;
            }
            let at = self.encased.place(i).and_then(|p| self.seen_at(p.0));
            marks.extend(at.map(|at| (i, at, f.level, is_picked)));
        }
        let mut chosen = None;
        self.ui.clipped(design, |ui| {
            for (i, [x, y], level, is_picked) in marks {
                if !design.has([x, y]) {
                    continue;
                }
                let r = ui.sense(id(("case mark", i)), Area::new(x - 10.0, y - 10.0, 20.0, 20.0));
                let size = if is_picked || r.hovered { 22.0 } else { 16.0 };
                let ring = |s: f32| Area::new(x - s / 2.0, y - s / 2.0, s, s);
                ui.frame(ring(size + 2.0), size / 2.0 + 1.0, Color::CLEAR, theme::GROUND);
                ui.frame(ring(size), size / 2.0, color(level).fade(0.25), color(level));
                ui.frame(ring(size - 2.0), size / 2.0 - 1.0, Color::CLEAR, color(level));
                if r.clicked {
                    chosen = Some(i);
                }
            }
        });
        if let Some(i) = chosen {
            self.go_to_finding(i);
            self.encased.reveal = true;
        }
    }

    pub(crate) fn show_encased(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_encased() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.encased);
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc));
        self.encased = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.encase_or_not(),
            Some(Pressed::Choose) => self.choose_case(),
            Some(Pressed::Board) => self.run(Command::ForCase),
            Some(Pressed::Power) => self.run(Command::Simulate),
            Some(Pressed::Forget) => self.take_case_away(),
            Some(Pressed::Finding(i)) if self.encased.picked == Some(i) => self.encased.picked = None,
            Some(Pressed::Finding(i)) => self.go_to_finding(i),
            Some(Pressed::Part(part)) => self.go_to_warm(Target::Part(part)),
            Some(Pressed::More) => self.run(Command::Product),
            Some(Pressed::Say(setup)) => self.say_of_case(setup),
        }
    }

    /// A tick for the case beside those for copper and parts, if there is one.
    pub(crate) fn has_case_in_space(&self) -> bool {
        self.encased.seen.is_some()
    }

    /// Puts the case around the board into the picture, or takes it out.
    pub(crate) fn show_case(&mut self, on: bool) {
        (self.encased.is_shown, self.encased.is_fresh) = (on, true);
        self.depth.touch_now();
    }

    /// Where a place of the board is in the window, in points.
    fn seen_at(&self, at: Vec3) -> Option<[f32; 2]> {
        let [w, h] = self.camera.size();
        let size = Vec2::new(w as f32, h as f32);
        let p = self.depth.camera.clip(size, Vec2::ZERO).project_point3(at);
        let k = self.ui.scale;
        (0.0..=1.0).contains(&p.z).then(|| [(p.x + 1.0) / 2.0 * size.x / k, (1.0 - p.y) / 2.0 * size.y / k])
    }
}

pub(crate) fn color(level: Level) -> Color {
    match level {
        Level::Wrong => theme::ERROR,
        Level::Doubt => theme::WARNING,
        Level::Note => theme::QUIET,
        Level::Good => theme::FRESH,
    }
}

/// Lines of text in a row that can be clicked, with a dot before them. Gives where it began, and whether it was clicked.
fn finding(ui: &mut Ui, at: Area, y: &mut f32, i: usize, words: &str, level: Level, is_picked: bool) -> bool {
    let style = text(theme::BODY, if level > Level::Good { theme::TEXT } else { theme::QUIET });
    let style = if is_picked { style.medium() } else { style };
    let lines = ui.wrapped(words, at.w - 28.0 - 16.0, 6, style);
    let (mut inner, clicked) = row(ui, at, y, LINE * lines.len() as f32 + 7.0, ("case finding", i));
    inner.cut_top(3.0);
    let dot = Area::new(inner.x, inner.y + LINE / 2.0 - 4.0, 8.0, 8.0);
    ui.fill(dot, 4.0, color(level));
    inner.cut_left(16.0);
    for line in &lines {
        ui.text(inner.cut_top(LINE), Side::Left, line, style);
    }
    clicked
}

/// Leads to the page for several boards in one case.
fn more(ui: &mut Ui, at: Area, y: &mut f32) -> Option<Pressed> {
    *y += GAP;
    says(ui, at, y, say!("Are more boards in the same case? They can be in each other’s way, warm each other, and their cables need room."), theme::QUIET);
    buttons(ui, at, y, code("boards in case"), &[say!("Check several boards in one case")]).map(|_| Pressed::More)
}

/// Buttons beside each other, equally wide. Gives the number of the one that was clicked.
fn buttons(ui: &mut Ui, at: Area, y: &mut f32, name: &str, all: &[Said]) -> Option<usize> {
    let mut place = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
    *y += theme::BUTTON + GAP;
    let w = (place.w - 4.0 * (all.len() - 1) as f32) / all.len() as f32;
    let mut chosen = None;
    for (i, label) in all.iter().enumerate() {
        if ui.side_button(&format!("{name} {i}"), place.cut_left(w), label) {
            chosen = Some(i);
        }
        place.cut_left(4.0);
    }
    chosen
}

impl Encased {
    fn opens(&mut self, ui: &mut Ui, at: Area, y: &mut f32, list: List, words: impl Say, note: impl Say) -> bool {
        let is_open = self.whole.contains(&list);
        let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("case list", list));
        ui.icon(inner.cut_left(16.0), if is_open { Icon::Below } else { Icon::After }, 14.0, theme::QUIET);
        let used = ui.text(inner, Side::Right, note, text(theme::SMALL, theme::QUIET));
        inner.cut_right(used + GAP);
        ui.text(inner, Side::Left, words, text(theme::BODY, theme::TEXT));
        if clicked {
            match is_open {
                true => self.whole.retain(|l| *l != list),
                false => self.whole.push(list),
            }
        }
        is_open
    }

    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document) -> Option<Pressed> {
        let mut pressed = None;
        let mut rest = area;
        let note = match (&self.running, &self.seen) {
            (None, _) => Said::default(),
            (Some(_), None) => say!("Reading the case…"),
            (Some(_), Some(_)) => say!("Working…"),
        };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(crate::app::Command::Encase.name()), note, "close check in its case") {
            pressed = Some(Pressed::Close);
        }
        let Some(setup) = self.setup.clone().filter(|s| !s.file.is_empty()) else {
            return self.show_empty(ui, rest).or(pressed);
        };
        let mut file = rest.cut_top(theme::BUTTON + 10.0).inset(14.0, 5.0);
        if ui.side_button("other case", file.cut_right(76.0), say!("Other…")) {
            pressed = Some(Pressed::Choose);
        }
        file.cut_right(GAP);
        ui.text(file, Side::Left, self.name(), text(theme::BODY, theme::TEXT).medium());
        let (seen, warm) = (self.seen.take(), self.warm.take());
        self.room = rest.h;
        ui.scrolled("in its case", rest, |ui, at| {
            let mut y = at.y;
            if let Some(trouble) = &self.trouble {
                says(ui, at, &mut y, &format!("{}.", trouble.trim_end_matches('.')), theme::ERROR);
                if buttons(ui, at, &mut y, code("case trouble"), &[say!("Choose another file…")]).is_some() {
                    pressed = Some(Pressed::Choose);
                }
            }
            if let Some(seen) = &seen {
                self.findings(ui, at, &mut y, &seen.look, warm.as_ref(), &mut pressed);
                self.place_of_board(ui, at, &mut y, seen, &setup, &mut pressed);
                self.warmth(ui, at, &mut y, doc, seen, warm.as_ref(), &setup, &mut pressed);
                self.pieces(ui, at, &mut y, &seen.look, &setup, &mut pressed);
                y += GAP;
                says(ui, at, &mut y, say!("How sure is this? Openings are measured in the file. How thick the grip of a plug is, is usual for its kind, and cables differ. Warmth is a few degrees off, as real cases are."), theme::QUIET);
            }
            pressed = more(ui, at, &mut y).or(pressed.take());
            y += GAP;
            if buttons(ui, at, &mut y, code("no case"), &[say!("Take the case away")]).is_some() {
                pressed = Some(Pressed::Forget);
            }
            y + GAP - at.y
        });
        (self.seen, self.warm) = (seen, warm);
        pressed
    }

    fn show_empty(&self, ui: &mut Ui, area: Area) -> Option<Pressed> {
        let mut y = area.y + GAP;
        says(ui, area, &mut y, say!("Do plugs, buttons and lamps meet their openings? Is a part in the way of the lid? How warm does it get inside?"), theme::TEXT);
        if let Some(trouble) = &self.trouble {
            says(ui, area, &mut y, trouble, theme::ERROR);
        }
        says(ui, area, &mut y, say!("Choose the case as a STEP file, which every mechanical program can save. The place of the board in it is found by itself."), theme::QUIET);
        let place = Area::new(area.x, y, area.w, theme::BUTTON).inset(14.0, 0.0);
        y += theme::BUTTON + 2.0 * GAP;
        if ui.main_button_wide(say!("Choose the case…"), place, 0.0) {
            return Some(Pressed::Choose);
        }
        says(ui, area, &mut y, say!("No case yet? Save the board for the program that you draw it with."), theme::QUIET);
        let board = buttons(ui, area, &mut y, code("board for case"), &[say!("Save the board as STEP…")]).map(|_| Pressed::Board);
        board.or(more(ui, area, &mut y))
    }

    fn findings(&mut self, ui: &mut Ui, at: Area, y: &mut f32, look: &Look, warm: Option<&Result<Warm, String>>, pressed: &mut Option<Pressed>) {
        let hot = match warm {
            Some(Ok(w)) => w.findings(),
            _ => Vec::new(),
        };
        let bad = look.count(Level::Wrong) + look.count(Level::Doubt);
        if bad == 0 && !hot.iter().any(|f| f.level > Level::Note) && look.count(Level::Good) > 0 {
            says(ui, at, y, say!("Everything that was looked at fits."), theme::TEXT);
        }
        for (level, words) in [(Level::Wrong, say!("Does not fit")), (Level::Doubt, say!("Look at this")), (Level::Note, say!("Good to know")), (Level::Good, say!("Fits"))] {
            let own: Vec<usize> = (0..look.findings.len()).filter(|i| look.findings[*i].level == level).collect();
            let hot = hot.iter().filter(|f| f.level == level);
            let count = own.len() + hot.clone().count();
            if count == 0 {
                continue;
            }
            head(ui, at, y, words, &count.to_string());
            for f in hot {
                // It has no place in the list of the look, as it comes later.
                finding(ui, at, y, usize::MAX, &f.title, level, false);
                says(ui, Area { x: at.x + 16.0, w: at.w - 16.0, ..at }, y, &format!("{}.", f.help), theme::QUIET);
            }
            let is_long = level == Level::Good && own.len() > FEW + 1 && !self.whole.contains(&List::Fits);
            let shown = if is_long { FEW } else { own.len() };
            for (n, &i) in own.iter().enumerate() {
                let is_picked = self.picked == Some(i);
                if n >= shown && !is_picked {
                    continue;
                }
                let f = &look.findings[i];
                let top = *y;
                if finding(ui, at, y, i, &f.title, level, is_picked) {
                    *pressed = Some(Pressed::Finding(i));
                }
                if is_picked {
                    let inner = Area { x: at.x + 16.0, w: at.w - 16.0, ..at };
                    if !f.help.is_empty() {
                        says(ui, inner, y, &format!("{}.", f.help.trim_end_matches('.')), theme::QUIET);
                    }
                    if std::mem::take(&mut self.reveal) {
                        ui.reveal("in its case", self.room, top - at.y, *y - at.y);
                    }
                }
            }
            if shown < own.len() {
                let (inner, clicked) = row(ui, at, y, theme::ROW, ("case list", List::Fits));
                ui.text(inner, Side::Left, &say!("{} more", own.len() - shown), text(theme::SMALL, theme::QUIET));
                if clicked {
                    self.whole.push(List::Fits);
                }
            }
        }
        if look.meetings.is_empty() {
            says(ui, at, y, say!("No plug, button, lamp or screen of this board needs an opening, as far as names and shapes tell."), theme::QUIET);
        }
    }

    fn place_of_board(&mut self, ui: &mut Ui, at: Area, y: &mut f32, seen: &Seen, setup: &Setup, pressed: &mut Option<Pressed>) {
        let look = &seen.look;
        head(ui, at, y, say!("Where the board is"), "");
        let how = look.found.how.says(&look.case);
        let how = match look.found.how {
            ecad_enclosure::How::Middle => say!("It is {how}."),
            ecad_enclosure::How::Told => say!("Where you put it."),
            _ => say!("Found {how}."),
        };
        says(ui, at, y, &how, theme::TEXT);
        let mut puts = |seat: Seat| *pressed = Some(Pressed::Say(setup.with_seat(Some(seat))));
        let seat = look.found.seat;
        if let Some(by) = look.shift {
            let far = ecad_enclosure::mm(by.iter().map(|v| v * v).sum::<f64>().sqrt());
            if buttons(ui, at, y, code("shift board"), &[say!("Move it {far}, so that all openings fit")]).is_some() {
                puts(seat.moved(by));
            }
        }
        let next = if look.others.is_empty() { &[say!("Turn it"), say!("Turn it over")][..] } else { &[say!("Turn it"), say!("Turn it over"), say!("Next place")] };
        match buttons(ui, at, y, code("turn board"), next) {
            Some(0) => puts(turned(&seat, seen.middle, 90.0, false)),
            Some(1) => puts(turned(&seat, seen.middle, 0.0, true)),
            Some(_) => {
                // The one after this in the list of all places, which starts again at its end.
                let is_here = |s: &Seat| (0..3).all(|k| (s.origin[k] - seat.origin[k]).abs() < 0.01 && s.axes[0][k] * seat.axes[0][k] > -0.01 && (s.axes[0][k] - seat.axes[0][k]).abs() < 0.01);
                let now = look.others.iter().position(|o| is_here(&o.seat));
                puts(look.others[now.map_or(0, |n| (n + 1) % look.others.len())].seat);
            }
            None => {}
        }
        if self.opens(ui, at, y, List::ByHand, say!("Move it by hand"), "") {
            let place = Area::new(at.x, *y, at.w, theme::BUTTON + 2.0).inset(14.0, 0.0);
            *y += theme::BUTTON + 2.0 + GAP;
            let all = STEPS.map(|s| (say!("{} mm", three(s)), s));
            if let Some(step) = ui.one_of("board step", place, &all, self.step) {
                self.step = step;
            }
            let ways = [([say!("Left"), say!("Right")], 0), ([say!("Down"), say!("Up")], 1), ([say!("Towards the back"), say!("Towards the front")], 2)];
            for (words, k) in ways {
                if let Some(i) = buttons(ui, at, y, &format!("move board {k}"), &words) {
                    let far = if i == 0 { -self.step } else { self.step };
                    puts(seat.moved(seat.axes[k].map(|v| v * far)));
                }
            }
            says(ui, at, y, say!("As you see the board when you look at its front."), theme::QUIET);
        }
        if setup.seat.is_some() && buttons(ui, at, y, code("find board"), &[say!("Find its place again")]).is_some() {
            *pressed = Some(Pressed::Say(setup.with_seat(None)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn warmth(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, seen: &Seen, warm: Option<&Result<Warm, String>>, setup: &Setup, pressed: &mut Option<Pressed>) {
        head(ui, at, y, say!("How warm it gets"), "");
        let name = |part: u32| doc.board.footprints.get(part as usize).map(|f| f.reference());
        match warm {
            None => says(ui, at, y, say!("Working it out…"), theme::QUIET),
            Some(Err(why)) => says(ui, at, y, &say!("It can’t be told: {}. Select a part to say how much heat it makes.", why.trim_end_matches('.')), theme::QUIET),
            Some(Ok(w)) => {
                let mut line = |ui: &mut Ui, words: &Said, open: Option<f64>, inside: Option<f64>, part: Option<u32>| {
                    let quiet = text(theme::SMALL, theme::QUIET);
                    let (mut inner, clicked) = match part {
                        Some(p) => row(ui, at, y, theme::ROW, ("warm in case", p)),
                        None => {
                            *y += theme::ROW;
                            (Area::new(at.x, *y - theme::ROW, at.w, theme::ROW).inset(14.0, 0.0), false)
                        }
                    };
                    let (second, first) = (inner.cut_right(66.0), inner.cut_right(60.0));
                    let is_head = open.is_none() && inside.is_none();
                    let show = |c: Option<f64>, words: &Said| if is_head { words.to_owned() } else { c.map_or(String::new(), |c| degrees(c).replace("about ", "")).into() };
                    ui.text(first, Side::Right, &show(open, &say!("In the open")), if is_head { quiet } else { text(theme::BODY, theme::QUIET) });
                    ui.text(second, Side::Right, &show(inside, &say!("In the case")), if is_head { quiet } else { text(theme::BODY, theme::TEXT).medium() });
                    ui.text(inner, Side::Left, words, text(theme::BODY, theme::TEXT));
                    clicked
                };
                line(ui, &Said::default(), None, None, None);
                for &(part, open, inside) in w.parts.iter().take(WARM) {
                    if line(ui, &Said::name(name(part).unwrap_or("?").to_owned()), Some(open), Some(inside), Some(part)) {
                        *pressed = Some(Pressed::Part(part));
                    }
                }
                line(ui, &say!("The board itself"), Some(w.board[0]), Some(w.board[1]), None);
                line(ui, &say!("The air inside"), None, Some(w.around.air), None);
                line(ui, &say!("The case outside"), None, Some(w.around.touch), None);
                *y += 4.0;
                let words = match w.is_told {
                    true => say!("With {} W, as you said, and {:.0} °C around the case.", three(w.watts), w.outside),
                    false => say!("With {} W, at most, and {:.0} °C around the case.", three(w.watts), w.outside),
                };
                let words = words.then(w.says().into(), " ");
                says(ui, at, y, &words, theme::QUIET);
            }
        }
        for (name, thick) in &self.pads {
            let words = match thick {
                Some(t) => say!("The pad on {name} has to be {} thick.", ecad_enclosure::mm(*t)),
                None => say!("A pad on {name} reaches nothing: no case is within 12 mm over it."),
            };
            says(ui, at, y, &words, if thick.is_some() { theme::TEXT } else { theme::WARNING });
        }
        let mut new = setup.clone();
        let part = match &doc.selection[..] {
            [Target::Part(p)] => name(*p).filter(|n| !n.is_empty()),
            _ => None,
        };
        let shown = part.into_iter().chain(setup.pads.iter().map(String::as_str).filter(|p| Some(*p) != part));
        for part in shown {
            let place = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW;
            let is_on = setup.pads.iter().any(|p| p == part);
            if ui.check(&format!("pad {part}"), place, &say!("A pad leads heat from {part} to the case"), is_on) {
                match is_on {
                    true => new.pads.retain(|p| p != part),
                    false => new.pads.push(part.to_owned()),
                }
            }
        }
        if let Some(part) = part {
            *y += 4.0;
            says(ui, at, y, &say!("Heat of {part}"), theme::QUIET);
            *y -= 4.0;
            let place = Area::new(at.x, *y, at.w, theme::BUTTON + 2.0).inset(14.0, 0.0);
            *y += theme::BUTTON + 2.0 + GAP;
            let all = [(say!("Known"), None), (Said::from("0.5 W"), Some(0.5)), (Said::from("1 W"), Some(1.0)), (Said::from("2 W"), Some(2.0)), (Said::from("5 W"), Some(5.0))];
            let now = setup.heat.iter().find(|h| h.0 == part).map(|h| h.1);
            if let Some(heat) = ui.one_of("heat of part", place, &all, now).filter(|h| *h != now) {
                new.heat.retain(|h| h.0 != part);
                new.heat.extend(heat.map(|h| (part.to_owned(), h)));
            }
        } else {
            says(ui, at, y, say!("Select a part to lead its heat to the case with a pad."), theme::QUIET);
        }
        let place = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
        *y += theme::ROW;
        if ui.check("case on table", place, say!("It stands on a table"), setup.on_table) {
            new.on_table = !setup.on_table;
        }
        *y += 4.0;
        says(ui, at, y, say!("A fan that blows through it, in m³ an hour"), theme::QUIET);
        *y -= 4.0;
        let place = Area::new(at.x, *y, at.w, theme::BUTTON + 2.0).inset(14.0, 0.0);
        *y += theme::BUTTON + 2.0 + GAP;
        let all = [(say!("None"), 0.0), (Said::same("5"), 5.0), (Said::same("10"), 10.0), (Said::same("30"), 30.0)].map(|(w, v)| (w.to_owned(), v));
        new.fan = ui.one_of("case fan", place, &all, setup.fan).unwrap_or(setup.fan);
        says(ui, at, y, say!("Which side is up"), theme::QUIET);
        *y -= 4.0;
        let seat = &seen.look.found.seat;
        let sides = [(say!("Front of the board"), 2, 1.0), (say!("Its back"), 2, -1.0), (say!("Its top edge"), 1, 1.0), (say!("Its lower edge"), 1, -1.0), (say!("Its left edge"), 0, -1.0), (say!("Its right edge"), 0, 1.0)];
        let ways = sides.map(|(words, k, sign)| (words, seat.axes[k].map(|v| v * sign)));
        let now = ways.iter().position(|(_, w)| (0..3).map(|k| w[k] * setup.up[k]).sum::<f64>() > 0.9);
        let inner = Area::new(at.x, at.y, at.w, at.h).inset(14.0, 0.0);
        if let Some(up) = names(ui, inner, y, code("case up"), &ways, now) {
            new.up = up;
        }
        if buttons(ui, at, y, code("power in case"), &[say!("See the heat on the board")]).is_some() {
            *pressed = Some(Pressed::Power);
        }
        if new != *setup {
            *pressed = Some(Pressed::Say(new));
        }
    }

    fn pieces(&mut self, ui: &mut Ui, at: Area, y: &mut f32, look: &Look, setup: &Setup, pressed: &mut Option<Pressed>) {
        let own: Vec<usize> = (0..look.case.pieces.len()).filter(|i| !look.found.own.contains(i)).collect();
        head(ui, at, y, say!("What the case is made of"), "");
        let first = own.first().map_or("", |i| look.case.pieces[*i].matter.name);
        let is_one = own.iter().all(|i| look.case.pieces[*i].matter.name == first);
        let words = if is_one { Said::known(first) } else { say!("Several materials") };
        let count = say!("{} piece|{} pieces", own.len());
        if !self.opens(ui, at, y, List::Pieces, words.large(), &count) {
            return;
        }
        let inner = at.inset(14.0, 0.0);
        let all: Vec<(Word, &str)> = ecad_enclosure::MATTERS.iter().map(|m: &Matter| (Word(m.name), m.name)).collect();
        let mut chosen = None;
        for &i in &own {
            let p = &look.case.pieces[i];
            let (mut line, clicked) = row(ui, at, y, theme::ROW, ("case piece", i));
            let note = if p.is_guess { say!("{}, a guess", Word(p.matter.name)) } else { Said::known(p.matter.name) };
            let used = ui.text(line, Side::Right, &note, text(theme::SMALL, theme::QUIET));
            line.cut_right(used + GAP);
            ui.text(line, Side::Left, &p.name, text(theme::BODY, theme::TEXT));
            if clicked {
                self.piece = if self.piece == Some(i) { None } else { Some(i) };
            }
            if self.piece == Some(i) {
                let now = all.iter().position(|m| m.1 == p.matter.name);
                chosen = names(ui, inner, y, "matter", &all, now).map(|m| (p.name.clone(), m)).or(chosen);
            }
        }
        if let Some((_, matter)) = chosen.as_ref().filter(|_| own.len() == 1) {
            chosen = Some((String::new(), matter));
        }
        if let Some((piece, matter)) = chosen {
            let mut new = setup.clone();
            new.say_made_of(&piece, matter);
            *pressed = Some(Pressed::Say(new));
        }
    }
}

/// Puts the case into the picture around the board, as the last of `count` things in it.
pub(crate) fn put(own: &Encased, renderer: &mut ecad_render3d::Renderer, boards: usize) {
    match own.glass() {
        None => renderer.set_count(boards),
        Some((glass, place)) => {
            renderer.set_count(boards);
            renderer.set_count(boards + 1);
            renderer.set_loose(boards, glass);
            renderer.set_place(boards, &place);
        }
    }
}
