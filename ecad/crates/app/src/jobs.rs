//! The menus above the design: File, then the jobs in their order from the schematic to the files, then all
//! tools. A job opens a list of all it can do, in plain words, so that nothing has to be known by its key. The
//! lines stand by what one wants to do ([`Group`]), and what each is called, says and needs is in `tools.rs`.

use ecad_say::{Said, say, word};
use crate::app::{App, Command};
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::input::Key;
use crate::settings::Setting;
use crate::theme;
use crate::tools::{Group, Need};
use crate::ui::{Area, Side, TextStyle, id, text};
use ecad_board::NetId;
use ecad_guide::{Stage, State};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// Files, settings and help.
    File,
    Schematic,
    Place,
    Route,
    Check,
    Simulate,
    Make,
    /// Every tool there is, by its group.
    Tools,
}

/// What a line of a list does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    Run(Command),
    /// All parts, whatever is selected.
    PlaceAll,
    /// Only the selected ones.
    PlaceSome,
}

impl Does {
    pub fn command(self) -> Command {
        match self {
            Does::Run(c) => c,
            Does::PlaceAll | Does::PlaceSome => Command::Arrange,
        }
    }

    fn title(self, doc: Option<&Document>) -> &'static str {
        match self {
            Does::PlaceSome => word!("Place only the selected parts"),
            _ => self.command().title(doc),
        }
    }

    fn says(self, doc: Option<&Document>) -> &'static str {
        match self {
            Does::PlaceAll => word!("Finds the best place for each one. Lays no tracks"),
            Does::PlaceSome => word!("All others stay where they are"),
            Does::Run(c) => c.note(doc),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Does::PlaceSome => Icon::Move,
            _ => self.command().icon(),
        }
    }
}

/// What each job lists: its own group first, then the others in their order.
mod lists {
    use super::Does::{self, PlaceAll, PlaceSome, Run};
    use crate::tools::Command::*;

    pub const SCHEMATIC: &[Does] = &[
        Run(Part), Run(Around), Run(Power), Run(Feed), Run(Supplies), Run(Number), Run(Tidy), Run(Blocks), Run(MakePart), Run(DrawSymbol), Run(DrawFootprint),
        Run(AddParts), Run(Packs), Run(Team), Run(NewerParts), Run(Give), Run(Wire), Run(Label), Run(Unused), Run(Signal),
    ];
    pub const PLACE: &[Does] = &[
        PlaceAll, PlaceSome, Run(Whole), Run(Update), Run(Outline), Run(Compare), Run(Flex), Run(Coils), Run(Keep), Run(Usual), Run(Pins), Run(SwapGates),
        Run(Repeat), Run(Pattern), Run(Array), Run(KeyLayout), Run(NewerParts),
    ];
    pub const ROUTE: &[Does] = &[
        Run(Route), Run(Wanted), Run(Rules), Run(Track), Run(Pair), Run(Zone), Run(Stroke), Run(Fanout), Run(Lengths), Run(Rows), Run(Fill),
        Run(FillSome), Run(Teardrops), Run(RoundOff), Run(Dsn), Run(Ses), Run(KeepOut), Run(NextLoose), Run(Loose),
    ];
    pub const CHECK: &[Does] = &[
        Run(Check), Run(Repair), Run(What), Run(Returns), Run(Pairs), Run(Signals), Run(Encase), Run(Product), Run(Remarks), Run(Review), Run(Differs),
        Run(Space),
    ];
    pub const SIMULATE: &[Does] = &[
        Run(Live), Run(Plots), Run(Measured), Run(Loops), Run(Simulate), Run(Cycle), Run(Shocks), Run(Conducted), Run(Misuse), Run(Broken), Run(Battery), Run(Ages), Run(Cracks), Run(Exact), Run(Analyzer), Run(Differs),
    ];
    pub const MAKE: &[Does] = &[
        Run(Make), Run(Cost), Run(Buy), Run(Soldering), Run(Drawings), Run(Print), Run(Many), Run(Balance), Run(Backdrill), Run(Probes), Run(ForCase), Run(Turning), Run(Gltf), Run(Photo), Run(Pinout), Run(Stencil), Run(Share), Run(BoardView), Run(Etch), Run(Mill), Run(Program), Run(FirstOn),
        Run(Measure), Run(Note), Run(Names), Run(Variants), Run(Space),
    ];
}

const ROW: f32 = 46.0;
/// They stand closer before a list has to be scrolled, as what is out of sight isn't found.
const CLOSE_ROW: f32 = 40.0;
/// The names of the groups, left of the lines.
const GUTTER: f32 = 112.0;
/// The sign before a line.
const SIGNS: f32 = 28.0;
const WIDE: f32 = GUTTER + SIGNS + 448.0;
/// A column of all tools.
const COLUMN: f32 = 232.0;
const WIDEST_COLUMN: f32 = 300.0;
/// What the line under the pointer is for, below all of them.
const FOOT: f32 = 30.0;
/// A line of the menu with all tools in a small window. Lower ones could hardly be hit.
const LEAST_ROW: f32 = 18.0;

/// A line of the menu with all tools.
#[derive(Clone, Copy)]
enum Cell {
    Head(Group),
    Tool(usize),
}

/// The groups one after the other, in as many columns as there may be. A head never stands alone at the end, and
/// stands again over a group that goes on in the next column.
fn in_columns(groups: &[(Group, Vec<Command>)], most: usize) -> Vec<Vec<Cell>> {
    let mut all = Vec::new();
    let mut i = 0;
    for (group, commands) in groups {
        all.push(Cell::Head(*group));
        all.extend((i..i + commands.len()).map(Cell::Tool));
        i += commands.len();
    }
    let split = |tall: usize| {
        let mut columns: Vec<Vec<Cell>> = vec![Vec::new()];
        let mut head = None;
        for (n, cell) in all.iter().enumerate() {
            let full = columns.last().map_or(0, Vec::len);
            let is_last_head = matches!(cell, Cell::Head(_)) && full + 2 >= tall && n > 0;
            if full >= tall || is_last_head {
                columns.push(match cell {
                    Cell::Tool(_) => head.into_iter().collect(),
                    Cell::Head(_) => Vec::new(),
                });
            }
            if matches!(cell, Cell::Head(_)) {
                head = Some(*cell);
            }
            columns.last_mut().expect("one at least").push(*cell);
        }
        columns
    };
    let least = all.len().div_ceil(most.max(1)).max(3);
    (least..).map(split).find(|c| c.len() <= most.max(1)).unwrap_or_default()
}

impl Job {
    pub const ALL: [Job; 8] = {
        use Job::*;
        [File, Schematic, Place, Route, Check, Simulate, Make, Tools]
    };

    fn name(self) -> &'static str {
        match self {
            Job::File => word!("File"),
            Job::Schematic => word!("Schematic"),
            Job::Place => word!("Place"),
            Job::Route => word!("Route"),
            Job::Check => word!("Check"),
            Job::Simulate => word!("Simulate"),
            Job::Make => word!("Make"),
            Job::Tools => word!("All tools"),
        }
    }

    /// Whether it is a menu of commands and no step of the way.
    pub fn is_menu(self) -> bool {
        matches!(self, Job::File | Job::Tools)
    }

    /// All it can do. A menu has groups instead.
    pub fn entries(self) -> &'static [Does] {
        match self {
            Job::Schematic => lists::SCHEMATIC,
            Job::Place => lists::PLACE,
            Job::Route => lists::ROUTE,
            Job::Check => lists::CHECK,
            Job::Simulate => lists::SIMULATE,
            Job::Make => lists::MAKE,
            Job::File | Job::Tools => &[],
        }
    }

    pub fn groups(self) -> &'static [Group] {
        match self {
            Job::File => &Group::OF_FILES,
            Job::Tools => &Group::OF_TOOLS,
            _ => &[],
        }
    }

    /// The commands that can be reached from the lists.
    pub fn commands() -> impl Iterator<Item = Command> {
        let own = |j: Job| {
            let listed = j.entries().iter().map(|d| d.command());
            listed.chain(j.groups().iter().flat_map(|g| g.commands()))
        };
        Job::ALL.into_iter().flat_map(own)
    }

    /// The steps of the way that belong to it.
    fn stages(self) -> &'static [Stage] {
        match self {
            Job::Schematic => &[Stage::Schematic],
            Job::Place => &[Stage::Parts, Stage::Placement],
            Job::Route => &[Stage::Tracks],
            Job::Check => &[Stage::Check],
            Job::Make => &[Stage::Make],
            Job::Simulate | Job::File | Job::Tools => &[],
        }
    }
}

#[derive(Default)]
pub(crate) struct Jobs {
    pub open: Option<Job>,
    /// The line that the keys are on.
    chosen: usize,
    /// What the open list shows. It stays while the list is open, so that no line moves away under a
    /// hand when work in the background ends.
    lines: Vec<Option<usize>>,
    /// Where each one was drawn last.
    places: Vec<(Job, Area)>,
}

/// How a job stands.
struct Shown {
    job: Job,
    stage: Option<Stage>,
    state: State,
    note: Said,
}

/// One job in the row, as it is drawn.
struct Tab {
    job: Job,
    sign: Option<Sign>,
    /// It is what one is at.
    is_at: bool,
    named: bool,
    /// Without an arrow, as there is little room.
    is_close: bool,
    w: f32,
}

/// How far a job is, as a shape and not only as a colour.
#[derive(Clone, Copy)]
enum Sign {
    Done,
    /// Something is open.
    Open,
    /// The board runs.
    On,
    /// Its turn has not come.
    Ahead,
}

/// Beside the words of a job, and for the sign before them, which is always there. So nothing moves when
/// something is done or open: one would click on the wrong job.
const GAP: f32 = 10.0;
const SIGN: f32 = 18.0;
/// The same where the window is small.
const CLOSE: f32 = 7.0;

/// How the jobs share the room.
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Wide,
    /// All names, without the arrows.
    Close,
    /// Only the sign, except where one is.
    Signs,
}

fn name_style() -> TextStyle {
    text(theme::BODY, theme::TEXT).medium()
}

impl App {
    /// Opens the list of a job, or closes it.
    pub fn open_job(&mut self, job: Option<Job>) {
        (self.jobs.open, self.jobs.chosen) = (job, 0);
        self.jobs.lines = job.map_or(Vec::new(), |j| self.lines(j));
        self.watch(None);
    }

    /// Whether the list of a job is open.
    pub(crate) fn has_list(&self) -> bool {
        self.jobs.open.is_some()
    }

    fn how_it_stands(&self, job: Job) -> Option<Shown> {
        let shown = |stage, state, note| Some(Shown { job, stage, state, note });
        let Some(path) = self.guide.path() else {
            return shown(None, State::Ahead, Said::default());
        };
        let own = job.stages().iter().map(|s| path.step(*s));
        let mut there = own.filter(|s| s.state != State::Missing).peekable();
        if job.stages().is_empty() {
            let is_on = job == Job::Simulate
                && (self.shows_live() || self.shows_power() || self.shows_analyzer() || self.shows_plots() || self.shows_measured());
            return shown(None, State::Ahead, if is_on { say!("on") } else { Said::default() });
        }
        // A project without a file for it has nothing to do there.
        there.peek()?;
        let mut all = there.collect::<Vec<_>>();
        // What is open comes first, then what has a tip.
        let first = all.iter().position(|s| s.state == State::Open);
        let first = first.or_else(|| all.iter().position(|s| !s.tips.is_empty()));
        let step = all.swap_remove(first.unwrap_or(all.len() - 1));
        if let Some(making) = self.whole_stage() {
            // The board on the way is further than the one that is shown.
            let state = match step.stage {
                _ if job.stages().contains(&making) => State::Open,
                // Making a board mends nothing in its schematic.
                Stage::Schematic if step.problems() > 0 => step.state,
                s if s < making => State::Done,
                _ => State::Ahead,
            };
            return shown(Some(step.stage), state, Said::default());
        }
        let is_done = step.state == State::Done && step.tips.is_empty();
        shown(Some(step.stage), step.state, if is_done { Said::default() } else { Said::from(step.note()) })
    }

    /// What the jobs need, if there is so much room for them.
    pub(crate) fn jobs_width(&mut self, room: f32) -> f32 {
        self.lay_jobs(room).1
    }

    /// Whether all their names fit into so much room.
    pub(crate) fn jobs_keep_names(&mut self, room: f32) -> bool {
        let (tabs, w) = self.lay_jobs(room);
        w <= room && tabs.iter().all(|t| t.named)
    }

    /// The jobs with what is said about each, and how wide they are together.
    fn lay_jobs(&mut self, room: f32) -> (Vec<Tab>, f32) {
        let all: Vec<Shown> = Job::ALL.into_iter().filter_map(|j| self.how_it_stands(j)).collect();
        let current = self.whole_stage().or(self.guide.path().and_then(|p| p.stage()));
        // On a schematic one works on that, whatever is still to do on the board.
        let on_page = self.on_schematic();
        let first_of_board = all.iter().find(|s| s.stage.is_some() && s.job != Job::Schematic);
        let first_of_board = first_of_board.map(|s| s.job);
        let is_at = |s: &Shown| match (on_page, current) {
            (true, _) => s.job == Job::Schematic,
            (false, Some(Stage::Schematic)) => Some(s.job) == first_of_board,
            (false, now) => s.stage.is_some() && s.stage == now,
        };
        let mut tabs = Vec::new();
        // All names if they fit, then closer together, and at last only signs for the others. What is open
        // is said in the list.
        for fit in [Fit::Wide, Fit::Close, Fit::Signs] {
            let is_close = fit == Fit::Close;
            tabs.clear();
            let mut whole = 0.0;
            for s in &all {
                let is_at = is_at(s);
                let named = fit != Fit::Signs || is_at || s.job.is_menu();
                let mut w = if is_close { 2.0 * CLOSE } else { 2.0 * GAP + 4.0 };
                if !s.job.is_menu() {
                    w += SIGN;
                }
                if named {
                    w += self.ui.width(ecad_say::Word(s.job.name()), name_style().semibold());
                    w += if is_close { 0.0 } else { 14.0 };
                }
                whole += w;
                let sign = match s.state {
                    _ if s.job.is_menu() => None,
                    State::Done => Some(Sign::Done),
                    State::Open => Some(Sign::Open),
                    _ if !s.note.is_empty() => Some(Sign::On),
                    _ => Some(Sign::Ahead),
                };
                tabs.push(Tab { job: s.job, sign, is_at, named, is_close, w });
            }
            if whole <= room || fit == Fit::Signs {
                return (tabs, whole);
            }
        }
        (tabs, 0.0)
    }

    fn sign(&mut self, at: Area, sign: Sign) {
        let dot = |d: f32| Area::new(at.x + (at.w - d) / 2.0, at.y + (at.h - d) / 2.0, d, d);
        match sign {
            Sign::Done => self.ui.icon(at, Icon::Check, 13.0, theme::QUIET),
            Sign::Open => {
                self.ui.frame(dot(9.0), 4.5, theme::WARNING.fade(0.25), theme::WARNING);
            }
            Sign::On => self.ui.fill(dot(8.0), 4.0, self.ui.light),
            Sign::Ahead => self.ui.frame(dot(9.0), 4.5, theme::HEAD, theme::FAINT),
        }
    }

    /// The jobs in a row, each with the sign how far it is.
    pub(crate) fn jobs_row(&mut self, area: Area) {
        self.jobs.places.clear();
        if area.w <= 0.0 || area.h <= 0.0 {
            return;
        }
        let mut rest = area;
        for tab in self.lay_jobs(area.w).0 {
            let own = rest.cut_left(tab.w);
            if own.w <= 0.0 || own.right() > area.right() + 0.5 {
                break;
            }
            self.jobs.places.push((tab.job, own));
            let r = self.ui.sense(id(("job", tab.job as u8)), own);
            let lit = self.ui.glide(id(("job lit", tab.job as u8)), r.hovered as u8 as f32);
            let is_open = self.jobs.open == Some(tab.job);
            let back = match (is_open, tab.is_at) {
                (true, _) => theme::PRESSED,
                (_, true) => theme::FIELD,
                _ => theme::HOVER.fade(lit),
            };
            self.ui.fill(own, 0.0, back);
            if tab.is_at {
                self.ui.fill(Area { y: own.bottom() - 2.0, h: 2.0, ..own }, 0.0, theme::TEXT);
            }
            let mut inner = own.inset(if tab.is_close { CLOSE } else { GAP }, 0.0);
            if let Some(sign) = tab.sign {
                self.sign(inner.cut_left(12.0), sign);
                inner.cut_left(SIGN - 12.0);
            }
            let color = if tab.is_at { theme::TEXT } else { theme::QUIET.mix(theme::TEXT, lit) };
            let style = TextStyle { color, ..name_style() };
            let style = if tab.is_at { style.semibold() } else { style };
            if tab.named {
                let used = self.ui.text(inner, Side::Left, ecad_say::Word(tab.job.name()), style);
                inner.cut_left(used + 6.0);
            }
            if tab.named && !tab.is_close {
                let color = theme::FAINT.mix(theme::TEXT, lit);
                self.ui.icon(inner.cut_left(12.0), Icon::Below, 11.0, color);
            }
            if r.clicked && !self.goes_across(tab.job) {
                self.open_job(if is_open { None } else { Some(tab.job) });
            }
        }
    }

    /// The jobs of the other half of a project lead there. Gives `true` if it was so.
    fn goes_across(&mut self, job: Job) -> bool {
        let on_page = self.on_schematic();
        let is_there = match job {
            Job::Schematic => on_page,
            Job::Place | Job::Route => !on_page,
            _ => true,
        };
        if is_there || !self.has_other_half() {
            return false;
        }
        self.open_job(None);
        self.run(Command::Switch);
        true
    }

    /// Why this cannot be done now, if so.
    pub(crate) fn what_lacks(&self, does: Does) -> Option<&'static str> {
        let command = does.command();
        if self.looks_only() && !command.only_looks() {
            return Some(word!("You only look now. Under File you can allow changes again"));
        }
        match does {
            Does::PlaceSome => self.needs(Need::PartOnBoard),
            Does::PlaceAll => self.needs(Need::SomeParts),
            Does::Run(c) => self.needs(c.need()),
        }
    }

    /// Says what has to be there first, or `None` if it is.
    fn needs(&self, need: Need) -> Option<&'static str> {
        // What is still read may have it.
        let waits = self.is_loading_other();
        let doc = self.doc.as_ref();
        let board = self.halves().find(|d| !d.is_schematic());
        let pages = self.halves().find_map(|d| d.pages.as_ref());
        let has_parts = board.is_some_and(|d| !d.board.footprints.is_empty());
        let picked = |f: &dyn Fn(&Document, &Target) -> bool| doc.is_some_and(|d| d.selection.iter().any(|t| f(d, t)));
        let is_part = |_: &Document, t: &Target| matches!(t, Target::Part(_));
        let in_line = |n: usize| doc.is_some_and(|d| d.selection.len() >= n && d.in_line().len() >= n);
        let no_pages = word!("This board has no schematic beside it");
        let no_board = word!("There is no board yet. Place the parts first");
        let (is_there, words) = match need {
            Need::Nothing => return None,
            Need::Design => (doc.is_some(), word!("Open a design first")),
            Need::SomeParts => (has_parts || pages.is_some() || waits, word!("There are no parts yet")),
            Need::Pages => (pages.is_some() || waits, no_pages),
            Need::Symbols if pages.is_none() => (waits, no_pages),
            Need::Symbols => (pages.is_some_and(|p| !p.design.parts.is_empty()), word!("Place a part in the schematic first")),
            Need::Processor if pages.is_none() => (waits, no_pages),
            Need::Processor => (!self.brains().is_empty(), word!("There is no processor in the schematic")),
            Need::Board => (board.is_some() || waits, no_board),
            Need::Parts => (has_parts || waits, word!("Place the parts first")),
            Need::Tracks | Need::Areas if board.is_none() => (waits, no_board),
            Need::Tracks => (board.is_some_and(|d| !d.board.tracks.is_empty()), word!("There are no tracks yet")),
            Need::Areas => (board.is_some_and(|d| !d.board.zones.is_empty()), word!("There is no copper zone yet")),
            Need::Selected => (doc.is_some_and(|d| !d.selection.is_empty()), word!("Select something first")),
            Need::PartSelected => (picked(&is_part), word!("Select a part first")),
            Need::PartOnBoard => (!self.on_schematic() && picked(&is_part), word!("Select one on the board first")),
            Need::Two => (in_line(2), word!("Select two parts or more first")),
            Need::Three => (in_line(3), word!("Select three parts or more first")),
            Need::TrackSelected => {
                let has_width = |d: &Document, t: &Target| d.settings(*t).iter().any(|s| s.1 == Setting::Width);
                (!self.on_schematic() && picked(&has_width), word!("Select a track or line on the board first"))
            }
            Need::AreaSelected => (doc.is_some_and(|d| !d.chosen_areas().is_empty()), word!("Select a copper zone first. Click its edge")),
            Need::NetSelected => (picked(&|d, t| d.net_of(*t) != NetId::NONE), word!("Select something that is connected first")),
            Need::TwoNets => {
                (self.on_schematic() && self.chosen_nets().len() == 2, word!("Select a wire of each net first, the second one with Shift"))
            }
            Need::Sheets => (pages.is_some_and(|p| p.design.sheets.len() > 1), word!("There is only one sheet")),
            Need::SheetSelected => (self.on_sheet_symbol().is_some(), word!("Select a sheet first")),
            // While something is drawn, it takes back its last step.
            Need::ToUndo => (doc.is_some_and(Document::can_undo) || self.drawing.is_some(), word!("There is nothing to take back")),
            Need::ToRedo => (doc.is_some_and(Document::can_redo), word!("Nothing was taken back")),
        };
        (!is_there).then_some(words)
    }

    fn does(&mut self, does: Does) {
        match does {
            Does::Run(c) => self.do_next(c),
            Does::PlaceAll => {
                if !self.on_schematic() {
                    self.select(Vec::new());
                }
                self.run(Command::Arrange);
            }
            Does::PlaceSome => self.run(Command::Arrange),
        }
    }

    /// What the list of a job shows: its entries, and `None` for what is left to do there.
    fn lines(&self, job: Job) -> Vec<Option<usize>> {
        let left = self.how_it_stands(job).filter(|s| s.stage.is_some() && !s.note.is_empty());
        // What is open comes first. Tips can wait.
        let is_urgent = left.as_ref().is_some_and(|l| l.state != State::Done);
        let count = job.entries().len();
        let mut lines: Vec<Option<usize>> = (0..count).map(Some).collect();
        if left.is_some() {
            lines.insert(if is_urgent { 0 } else { count }, None);
        }
        lines
    }

    /// The middle of a line in the open list, on the screen.
    pub fn place_of_line(&self, does: Does) -> Option<[f64; 2]> {
        let job = self.jobs.open?;
        let i = if job.is_menu() {
            job.groups().iter().flat_map(|g| g.commands()).position(|c| Does::Run(c) == does)?
        } else {
            let entry = job.entries().iter().position(|e| *e == does)?;
            self.jobs.lines.iter().position(|l| *l == Some(entry))?
        };
        let r = self.ui.place(id(("job row", job as u8, i)))?;
        Some([r.x + r.w / 2.0, r.y + r.h / 2.0].map(|v| f64::from(v * self.ui.scale)))
    }

    /// The menu that is open, over everything else.
    pub(crate) fn show_job(&mut self, window: Area) {
        let Some(mut job) = self.jobs.open else { return };
        // As in any menu, the pointer leads from one list to the next.
        let over = self.jobs.places.iter().find(|(_, a)| self.ui.hovers(*a)).map(|p| p.0);
        if let Some(other) = over.filter(|o| *o != job) {
            self.open_job(Some(other));
            job = other;
        }
        let place = self.jobs.places.iter().find(|p| p.0 == job).map(|p| p.1);
        let Some(under) = place.filter(|_| self.panels) else {
            return self.open_job(None);
        };
        self.ui.covered = true;
        let count = match job.is_menu() {
            true => job.groups().iter().map(|g| g.commands().count()).sum(),
            false => self.jobs.lines.len(),
        };
        let last = count.saturating_sub(1);
        let (mut take, mut done, mut step) = (false, false, 0);
        let before = self.jobs.chosen;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Escape => done = true,
                Key::Enter => take = true,
                Key::Down => self.jobs.chosen = (self.jobs.chosen + 1).min(last),
                Key::Up => self.jobs.chosen = self.jobs.chosen.saturating_sub(1),
                Key::Right => step = 1,
                Key::Left => step = self.jobs.places.len() - 1,
                _ => {}
            }
        }
        std::mem::take(&mut self.ui.input.text);
        self.jobs.chosen = self.jobs.chosen.min(last);
        let by_keys = self.jobs.chosen != before;
        let area = match job.is_menu() {
            true => self.menu_of_tools(job, under, window, by_keys, &mut take),
            false => self.list_of_job(job, under, window, by_keys, &mut take),
        };
        let Some(area) = area else { return self.open_job(None) };
        if step > 0 {
            let all: Vec<Job> = self.jobs.places.iter().map(|p| p.0).collect();
            let i = all.iter().position(|j| *j == job).unwrap_or(0);
            return self.open_job(Some(all[(i + step) % all.len()]));
        }
        if take {
            return self.take_line(job);
        }
        if done || self.ui.input.pressed.is_some() && !self.ui.hovers(area) {
            self.open_job(None);
        }
    }

    /// Does what the chosen line says, unless something is missing for it.
    fn take_line(&mut self, job: Job) {
        let chosen = self.jobs.chosen;
        let does = if job.is_menu() {
            job.groups().iter().flat_map(|g| g.commands()).nth(chosen).map(Does::Run)
        } else {
            match self.jobs.lines.get(chosen) {
                Some(Some(i)) => Some(job.entries()[*i]),
                Some(None) => {
                    let stage = self.how_it_stands(job).and_then(|l| l.stage);
                    self.open_job(None);
                    if let Some(stage) = stage {
                        self.guide.shown = false;
                        self.look_at_stage(stage);
                    }
                    return;
                }
                None => None,
            }
        };
        if let Some(does) = does.filter(|d| self.what_lacks(*d).is_none()) {
            self.open_job(None);
            self.does(does);
        }
    }

    /// The list of one job, with the names of the groups at its left. Gives its place.
    fn list_of_job(&mut self, job: Job, under: Area, window: Area, by_keys: bool, take: &mut bool) -> Option<Area> {
        let left = self.how_it_stands(job).filter(|s| s.stage.is_some() && !s.note.is_empty());
        let lines = self.jobs.lines.clone();
        let is_urgent = lines.first() == Some(&None);
        let y = under.bottom() + 2.0;
        let room = window.h - y - 8.0;
        let each = ((room - 10.0) / lines.len().max(1) as f32).clamp(CLOSE_ROW, ROW);
        let tall = lines.len() as f32 * each;
        let w = WIDE.min(window.w - 12.0);
        let h = (tall + 10.0).min(room);
        let x = (under.x - 4.0).min(window.w - 6.0 - w).max(6.0);
        if w < 40.0 || h < 20.0 {
            return None;
        }
        let area = Area::new(x, y, w, h);
        let mut chosen = self.jobs.chosen;
        if by_keys {
            let top = chosen as f32 * each;
            self.ui.reveal(job.name(), h - 10.0, top, top + each);
        }
        self.ui.panel(area);
        let doc = self.doc.as_ref();
        let own: Vec<_> = job
            .entries()
            .iter()
            .map(|e| {
                let keys = if *e == Does::PlaceSome { "" } else { self.keys_for(e.command()) };
                (*e, e.title(doc), e.says(doc), keys, self.what_lacks(*e))
            })
            .collect();
        let gutter = GUTTER.min(w * 0.22);
        let title = text(theme::BODY, theme::TEXT).medium();
        let quiet = text(theme::SMALL, theme::QUIET);
        let faint = text(theme::SMALL, theme::FAINT);
        let mut pointed = None;
        let mut group = None;
        self.ui.scrolled(job.name(), area.inset(0.0, 5.0), |ui, at| {
            for (i, own_line) in lines.iter().enumerate() {
                let line = Area::new(at.x + 5.0, at.y + i as f32 * each, at.w - 10.0, each);
                let r = ui.sense(id(("job row", job as u8, i)), line);
                if r.hovered {
                    pointed = Some(i);
                }
                let mut inner = line;
                let mut head = inner.cut_left(gutter);
                if r.hovered || i == chosen {
                    let back = if r.hovered { theme::PRESSED } else { theme::HOVER };
                    ui.fill(inner, theme::SMALL_RADIUS, back);
                }
                if r.clicked {
                    (chosen, *take) = (i, true);
                }
                let here = own_line.map(|n| own[n].0.command().group());
                if here != group || i == 0 {
                    if i > 0 {
                        ui.fill(Area { h: 1.0, ..line }.inset(7.0, 0.0), 0.0, theme::PANEL_EDGE);
                    }
                    let words = here.map_or(if is_urgent { word!("To do") } else { word!("Tips") }, Group::name);
                    head.cut_top((each - 38.0) / 2.0);
                    ui.text(head.cut_top(20.0).inset(8.0, 0.0), Side::Left, ecad_say::Word(words), quiet);
                    group = here;
                }
                inner = inner.inset(8.0, 0.0);
                let sign = inner.cut_left(SIGNS);
                let mut inner = inner.inset(4.0, (each - 38.0) / 2.0);
                let (icon, name, says, key, is_off) = match *own_line {
                    Some(n) => {
                        let (does, name, says, key, lacks) = own[n];
                        (does.icon(), name, Said::known(lacks.unwrap_or(says)), key, lacks.is_some())
                    }
                    None => {
                        let name = if is_urgent { word!("Show what to fix") } else { word!("Show the tips") };
                        (Icon::Mistake, name, left.as_ref().map_or(say!("Nothing any more"), |l| l.note.clone()), "", false)
                    }
                };
                let color = if is_off { theme::FAINT } else { theme::TEXT };
                ui.icon(sign, icon, 18.0, if is_off { theme::FAINT.fade(0.6) } else { theme::QUIET });
                let mut first = inner.cut_top(20.0);
                let used = ui.text(first, Side::Right, key, faint);
                first.cut_right(used + 8.0);
                ui.text(first, Side::Left, ecad_say::Word(name), TextStyle { color, ..title });
                let is_warning = own_line.is_none() && is_urgent;
                let color = if is_warning { theme::WARNING } else { quiet.color };
                ui.text(inner.cut_top(17.0), Side::Left, says, TextStyle { color, ..quiet });
            }
            tall
        });
        // The picture goes with the pointer, and else with the keys.
        let by_keys = (by_keys || self.watched().is_none()).then_some(chosen);
        if let Some(i) = pointed.or(by_keys) {
            self.watch(lines.get(i).copied().flatten().map(|n| own[n].0));
        }
        self.jobs.chosen = chosen;
        self.film_at_list(area, window);
        Some(area)
    }

    /// The menu with commands in columns, by their groups. At its foot stands what the one under the pointer is
    /// for, or what it needs first. Gives its place.
    fn menu_of_tools(&mut self, job: Job, under: Area, window: Area, by_keys: bool, take: &mut bool) -> Option<Area> {
        let groups: Vec<(Group, Vec<Command>)> = job.groups().iter().map(|g| (*g, g.commands().collect())).collect();
        let commands: Vec<Command> = groups.iter().flat_map(|g| g.1.iter().copied()).collect();
        let y = under.bottom() + 2.0;
        let (room, wide) = (window.h - y - 8.0, window.w - 12.0);
        let most = ((wide - 10.0) / COLUMN).floor().clamp(1.0, 6.0) as usize;
        let columns = in_columns(&groups, most.min(job.groups().len()));
        let rows = columns.iter().map(Vec::len).max().unwrap_or(1) as f32;
        let each = ((room - FOOT - 14.0) / rows).clamp(LEAST_ROW, theme::ROW);
        let tall = rows * each + 4.0;
        let column = ((wide - 10.0) / columns.len() as f32).min(WIDEST_COLUMN);
        let w = column * columns.len() as f32 + 10.0;
        let h = (tall + 10.0 + FOOT).min(room);
        if w < 40.0 || h < 20.0 + FOOT {
            return None;
        }
        // From the edge of the window that is nearer, so that it lies under its name.
        let x = (under.x - 4.0).min(window.w - 6.0 - w).max(6.0);
        let area = Area::new(x, y, w, h);
        let mut chosen = self.jobs.chosen;
        let place_in = |i: usize| columns.iter().find_map(|c| c.iter().position(|c| matches!(c, Cell::Tool(n) if *n == i)));
        if let Some(row) = place_in(chosen).filter(|_| by_keys) {
            let top = row as f32 * each;
            self.ui.reveal(job.name(), h - 10.0 - FOOT, top - each, top + each);
        }
        self.ui.panel(area);
        let doc = self.doc.as_ref();
        let all: Vec<_> = commands.iter().map(|c| (c.title(doc), self.keys_for(*c), self.what_lacks(Does::Run(*c)))).collect();
        let notes: Vec<&str> = commands.iter().map(|c| c.note(doc)).collect();
        let quiet = text(theme::SMALL, theme::QUIET);
        let faint = text(theme::SMALL, theme::FAINT);
        let mut pointed = None;
        let mut list = area.inset(0.0, 5.0);
        let foot = list.cut_bottom(FOOT - 5.0);
        self.ui.scrolled(job.name(), list, |ui, at| {
            for (c, cells) in columns.iter().enumerate() {
                let x = at.x + 5.0 + c as f32 * column;
                if c > 0 {
                    ui.fill(Area::new(x, at.y + 4.0, 1.0, tall - 8.0), 0.0, theme::PANEL_EDGE.fade(0.6));
                }
                for (r, cell) in cells.iter().enumerate() {
                    let line = Area::new(x + 3.0, at.y + r as f32 * each, column - 6.0, each);
                    let i = match cell {
                        Cell::Head(group) => {
                            let mut place = line.inset(8.0, 0.0);
                            place.y += 2.0;
                            ui.text(place, Side::Left, ecad_say::Word(group.name()), quiet.semibold());
                            continue;
                        }
                        Cell::Tool(i) => *i,
                    };
                    let r = ui.sense(id(("job row", job as u8, i)), line);
                    if r.hovered {
                        pointed = Some(i);
                    }
                    if r.hovered || i == chosen {
                        let back = if r.hovered { theme::PRESSED } else { theme::HOVER };
                        ui.fill(line, theme::SMALL_RADIUS, back);
                    }
                    if r.clicked {
                        (chosen, *take) = (i, true);
                    }
                    let (name, keys, lacks) = all[i];
                    let mut inner = line.inset(6.0, 0.0);
                    let is_off = lacks.is_some();
                    let color = if is_off { theme::FAINT.fade(0.6) } else { theme::QUIET };
                    ui.icon(inner.cut_left(18.0), commands[i].icon(), 15.0, color);
                    inner.cut_left(7.0);
                    let used = ui.text(inner, Side::Right, keys, faint);
                    inner.cut_right(used + 6.0);
                    let color = if is_off { theme::FAINT } else { theme::TEXT };
                    ui.text(inner, Side::Left, ecad_say::Word(name), text(theme::BODY, color));
                }
            }
            tall
        });
        self.ui.fill(Area { h: 1.0, ..foot }, 0.0, theme::PANEL_EDGE);
        let said = pointed.unwrap_or(chosen);
        if let Some((name, _, lacks)) = all.get(said) {
            let mut inner = foot.inset(14.0, 0.0);
            let used = self.ui.text(inner, Side::Left, ecad_say::Word(name), text(theme::SMALL, theme::TEXT).medium());
            inner.cut_left(used + 10.0);
            self.ui.text(inner, Side::Left, ecad_say::Word(lacks.unwrap_or(notes[said])), quiet);
        }
        self.jobs.chosen = chosen;
        Some(area)
    }
}
