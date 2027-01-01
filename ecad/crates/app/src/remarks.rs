//! Remarks at places of the board and of the pages, with answers and "done", and the list that one goes through
//! before the board is made. Both are in a file beside the project (`ecad_remarks`), and written at once.

use ecad_say::{Said, Say, say};
use crate::app::{App, Command, Request};
use crate::camera::Point as Pointed;
use crate::document::Target;
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::pages::Owner;
use crate::prefs::Prefs;
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_board::Board;
use ecad_finish::{About, Doubt};
use ecad_geom::{Pt, Rect};
use ecad_remarks::{Event, Half, How, Place, Point, Remark, Remarks, Review, Seen, Stands, What, Where, author, on_board, on_page, path_for, stands};
use ecad_scene::Source;
use ecad_schematic::{Design, Nets};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::SystemTime;

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Half as wide as a sign on the design.
const SIGN: f32 = 9.0;
/// The number before a remark in the list.
const NUMBER: f32 = 24.0;
/// What is shown around a place, in nanometres.
const NEAR: [i32; 2] = [6_000_000, 25_000_000];
/// After so many seconds the file is looked at again, as somebody else may have written it.
const AGAIN: f64 = 2.0;
const MONTHS: [Said; 12] = [say!("Jan"), say!("Feb"), say!("Mar"), say!("Apr"), say!("May"), say!("Jun"), say!("Jul"), say!("Aug"), say!("Sep"), say!("Oct"), say!("Nov"), say!("Dec")];

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Remarks,
    Review,
}

/// What is being written.
#[derive(Clone, PartialEq, Debug)]
enum Words {
    Remark(Option<Place>),
    Answer(String),
    /// Why a point of the review is wrong.
    Wrong(String),
    /// A point of one's own.
    Point,
    Name,
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    tab: Tab,
    all: Remarks,
    list: Vec<Remark>,
    file: PathBuf,
    written: Option<SystemTime>,
    looked: f64,
    trouble: Option<String>,
    /// The next click on the design says what a remark is about.
    placing: bool,
    writing: Option<(Words, Line)>,
    /// The remark or point that is open in the list.
    picked: Option<String>,
    /// It is on the other half, which is on its way.
    going: Option<String>,
    /// The signs on the design, and which remark each is for.
    signs: Vec<(String, [f32; 2])>,
    author: String,
    seen: Seen,
    seen_of: (Weak<Board>, Weak<Nets>),
    review: Review,
    shows_done: bool,
}

enum Pressed {
    Close,
    Show(Tab),
    Place,
    Write(Words),
    Pick(Option<String>),
    Tell(What),
    /// A remark about a point that is wrong.
    About(String),
}

/// `31 Dec`
fn day(time: &str) -> Said {
    let part = |r: std::ops::Range<usize>| time.get(r).and_then(|t| t.parse::<usize>().ok());
    match (part(8..10), part(5..7).and_then(|m| MONTHS.into_iter().nth(m.wrapping_sub(1)))) {
        (Some(day), Some(month)) => say!("{day} {month}"),
        _ => Said::default(),
    }
}

/// Where a remark is, in a few words.
fn spot(place: Option<&Place>, now: Option<&Stands>) -> Said {
    let Some(place) = place else { return say!("about everything") };
    let Some(now) = now else {
        return if place.half() == Half::Board { say!("on the board") } else { say!("in the schematic") }.to_owned();
    };
    match (&now.part, &place.with, &now.on) {
        (Some(part), ..) => say!("at {part}"),
        (None, Some(was), _) if now.is_gone => say!("{} is gone", was.name),
        (_, _, Where::Front) => say!("on the front"),
        (_, _, Where::Back) => say!("on the back"),
        (_, _, Where::Page(file)) => say!("on {}", file.trim_end_matches(".kicad_sch")),
    }
}

impl Panel {
    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.writing.is_some()
    }

    pub fn remarks(&self) -> &[Remark] {
        &self.list
    }

    pub fn review(&self) -> &Review {
        &self.review
    }

    /// Reads the file if it is another one than before.
    fn look(&mut self, design: &Path) {
        let file = path_for(design);
        let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        if self.file == file && self.written == written {
            return;
        }
        (self.file, self.written) = (file, written);
        match Remarks::load(design) {
            Ok(all) => (self.all, self.trouble) = (all, None),
            Err(e) => (self.all, self.trouble) = (Remarks::default(), Some(e.to_string())),
        }
        self.renew();
    }

    fn renew(&mut self) {
        self.list = self.all.all();
        self.review = self.all.review(&self.seen);
    }

    fn write(&mut self, words: Words, line: String) {
        self.placing = false;
        self.writing = Some((words, Line::new(line)));
    }

    /// Takes keys. Gives what is finished.
    fn hear(&mut self, ui: &mut Ui) -> Option<(Words, String)> {
        if self.writing.is_none() || ui.blocked {
            return None;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.writing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.writing) {
                (Key::Escape, _) => self.writing = None,
                (Key::Enter, Some(_)) => return self.finished(),
                (key, Some((_, line))) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
        None
    }

    fn finished(&mut self) -> Option<(Words, String)> {
        let (words, line) = self.writing.take()?;
        let said = line.text().trim().to_owned();
        (!said.is_empty()).then_some((words, said))
    }
}

impl App {
    pub(crate) fn remarks_or_not(&mut self, tab: Tab) {
        let was_whole = self.sees_all();
        let panel = &mut self.remarks;
        panel.open = !panel.open || panel.tab != tab;
        (panel.tab, panel.placing, panel.writing) = (tab, false, None);
        if self.remarks.open {
            self.close_beside(Command::Remarks);
            if self.in_space() {
                self.run(Command::Space);
            }
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_remarks(&self) -> bool {
        self.remarks.open && !self.is_at_start() && self.doc.is_some() && !self.is_comparing()
    }

    pub(crate) fn forget_remarks(&mut self) {
        self.remarks = Panel { open: self.remarks.open, tab: self.remarks.tab, ..Panel::default() };
    }

    /// Ends the wait for a click.
    pub(crate) fn stop_placing_remark(&mut self) -> bool {
        std::mem::take(&mut self.remarks.placing)
    }

    pub(crate) fn places_remark(&self) -> bool {
        self.remarks.placing && self.shows_remarks() && !self.in_space()
    }

    fn both(&self) -> (Option<&Arc<Board>>, Option<&Design>) {
        let board = self.halves().find(|d| !d.is_schematic()).map(|d| &d.board);
        (board, self.halves().find_map(|d| Some(&d.pages.as_ref()?.design)))
    }

    /// Reads again what others wrote, and looks if ticks are still true.
    pub(crate) fn look_at_remarks(&mut self) {
        if !self.shows_remarks() {
            return;
        }
        let Some(path) = self.doc.as_ref().map(|d| d.path.clone()) else { return };
        if self.remarks.file.as_os_str().is_empty() || self.now - self.remarks.looked > AGAIN {
            self.remarks.looked = self.now;
            self.remarks.look(&path);
        }
        if self.remarks.author.is_empty() {
            let own = self.prefs.name.clone();
            self.remarks.author = own.unwrap_or_else(|| author(path.parent().unwrap_or(Path::new("."))));
        }
        if self.remarks.tab == Tab::Review && self.moving.is_none() && self.drag.is_none() {
            let nets = self.halves().find_map(|d| Some(&d.pages.as_ref()?.nets));
            let (board, design) = self.both();
            let now = (board.map_or(Weak::new(), Arc::downgrade), nets.map_or(Weak::new(), Arc::downgrade));
            let was = &self.remarks.seen_of;
            if !(Weak::ptr_eq(&was.0, &now.0) && Weak::ptr_eq(&was.1, &now.1)) {
                let seen = Seen::of(board.map(|b| &**b), design);
                (self.remarks.seen, self.remarks.seen_of) = (seen, now);
                self.remarks.renew();
            }
        }
        if let Some(id) = self.remarks.going.take_if(|_| self.loading_other.is_none()) {
            self.go_to_remark(&id);
        }
    }

    /// Writes something into the file. Says so if it can't be.
    fn note_down(&mut self, what: What) -> bool {
        let Some(path) = self.doc.as_ref().map(|d| d.path.clone()) else { return false };
        if !path.parent().is_some_and(|p| p.as_os_str().is_empty() || p.is_dir()) || !path.exists() {
            self.tell(say!("Save the design first, as remarks go into a file beside it"), true);
            return false;
        }
        let event = Event::new(&self.remarks.author, what);
        if let Err(e) = self.remarks.all.add(&path, event) {
            self.tell(e.to_string(), true);
            return false;
        }
        self.remarks.written = std::fs::metadata(&self.remarks.file).and_then(|m| m.modified()).ok();
        self.remarks.renew();
        true
    }

    /// What was clicked on the design, as a place for a remark.
    fn place_here(&self, at: Pt, under: Option<Target>) -> Option<Place> {
        let doc = self.doc.as_ref()?;
        if let Some(pages) = &doc.pages {
            let symbol = match under {
                Some(Target::Part(p)) => Some(pages.owner(p)),
                Some(Target::Item(i)) => pages.part_of(doc.item(i).source).map(|p| pages.owner(p)),
                _ => None,
            };
            let symbol = symbol.and_then(|o| if let Owner::Symbol(s) = o { Some(pages.symbol(s)) } else { None });
            return Some(on_page(&pages.design, pages.design.sheets[pages.sheet].page, at, symbol));
        }
        let part = match under {
            Some(Target::Part(p)) => Some(p),
            Some(Target::Item(i)) => match doc.item(i).source {
                Source::Pad { footprint, .. } | Source::FootprintShape { footprint, .. } | Source::FootprintText { footprint, .. } => Some(footprint),
                _ => None,
            },
            _ => None,
        };
        let part = part.and_then(|p| doc.board.footprints.get(p as usize));
        Some(on_board(&doc.board, at, self.camera.flipped(), part))
    }

    /// Takes a click on the design if it is for a remark.
    pub(crate) fn click_remark(&mut self, p: Pointed) -> bool {
        if !self.shows_remarks() || self.in_space() {
            return false;
        }
        if self.remarks.placing {
            let under = self.pick(p).into_iter().next();
            let place = self.place_here(self.board_point(p), under);
            // A point of the review may have brought its words along.
            let words = self.remarks.writing.take().map_or(String::new(), |w| w.1.text().to_owned());
            self.remarks.write(Words::Remark(place), words);
            return true;
        }
        let k = f64::from(self.ui.scale);
        let near = |at: &[f32; 2]| (f64::from(at[0]) - p[0] / k).hypot(f64::from(at[1]) - p[1] / k) <= f64::from(SIGN) + 1.0;
        let Some((id, _)) = self.remarks.signs.iter().rev().find(|s| near(&s.1)).cloned() else { return false };
        (self.remarks.tab, self.remarks.picked) = (Tab::Remarks, Some(id));
        true
    }

    /// Where a remark is now.
    fn now_at(&self, r: &Remark) -> Option<Stands> {
        let (board, design) = self.both();
        stands(r.place.as_ref()?, board.map(|b| &**b), design)
    }

    /// Whether a place is on what is shown now.
    fn is_here(&self, s: &Stands) -> bool {
        let Some(doc) = &self.doc else { return false };
        match (&s.on, &doc.pages) {
            (Where::Front, None) => !self.camera.flipped(),
            (Where::Back, None) => self.camera.flipped(),
            (page @ Where::Page(_), Some(pages)) => page.page(&pages.design) == Some(pages.design.sheets[pages.sheet].page),
            _ => false,
        }
    }

    /// Brings the place of a remark into view, on whatever page or side it is.
    fn go_to_remark(&mut self, id: &str) {
        let Some(r) = self.remarks.list.iter().find(|r| r.id == id).cloned() else { return };
        let Some(place) = &r.place else { return };
        let on_schematic = place.half() == Half::Schematic;
        if on_schematic != self.on_schematic() {
            if self.other.is_none() && self.loading_other.is_none() {
                let words = match on_schematic {
                    true => say!("It is on the schematic, which is not here"),
                    false => say!("It is on the board, which is not here"),
                };
                return self.tell(words, true);
            }
            if self.loading_other.is_none() {
                self.select(Vec::new());
                self.run(Command::Switch);
            }
            // Only once, or it would go back and forth.
            if on_schematic != self.on_schematic() {
                self.remarks.going = self.loading_other.is_some().then(|| id.to_owned());
                return;
            }
        }
        let Some(now) = self.now_at(&r) else {
            return self.tell(say!("The page of this remark is not in the schematic any more"), true);
        };
        if let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) {
            let page = now.on.page(&pages.design);
            let sheet = pages.design.sheets.iter().position(|s| Some(s.page) == page);
            if let Some(sheet) = sheet.filter(|_| !self.is_here(&now)) {
                self.show_sheet(sheet);
            }
        } else if (now.on == Where::Back) != self.camera.flipped() {
            self.camera.flip();
        }
        let around = Rect::of([now.at]).grown(NEAR[usize::from(self.on_schematic())]);
        if !self.sees_whole(around) {
            self.camera.fly(around, self.insets(), f64::MAX);
        }
    }

    /// Puts the number of each remark on its place.
    pub(crate) fn mark_remarks(&mut self) {
        self.remarks.signs.clear();
        if !self.shows_remarks() || self.in_space() {
            return;
        }
        let k = f64::from(self.ui.scale);
        let mut signs = Vec::new();
        for r in &self.remarks.list {
            let is_picked = self.remarks.picked.as_ref() == Some(&r.id);
            if r.done.is_some() && !is_picked {
                continue;
            }
            let Some(now) = self.now_at(r).filter(|s| self.is_here(s)) else { continue };
            let at = self.camera.to_screen([f64::from(now.at.x), f64::from(now.at.y)]).map(|v| (v / k) as f32);
            signs.push((r.id.clone(), at, r.number.to_string(), is_picked));
        }
        // The one that is open lies above the others.
        signs.sort_by_key(|s| s.3);
        for (_, at, number, is_picked) in &signs {
            let (back, ink) = if *is_picked { (self.ui.light, theme::INK) } else { (theme::PANEL, theme::TEXT) };
            let style = text(theme::SMALL, ink).semibold();
            let half = (self.ui.width(number, style) / 2.0 + 5.0).max(SIGN);
            let area = Area::new(at[0] - half, at[1] - SIGN, 2.0 * half, 2.0 * SIGN);
            self.ui.frame(area, SIGN, back, theme::TEXT);
            self.ui.text(area, Side::Center, number, style);
        }
        if let Some((Words::Remark(Some(place)), _)) = &self.remarks.writing
            && (place.half() == Half::Schematic) == self.on_schematic()
        {
            let at = self.camera.to_screen([f64::from(place.at.x), f64::from(place.at.y)]).map(|v| (v / k) as f32);
            let area = Area::new(at[0] - SIGN, at[1] - SIGN, 2.0 * SIGN, 2.0 * SIGN);
            self.ui.fill(area, SIGN, self.ui.light);
        }
        self.remarks.signs = signs.into_iter().map(|s| (s.0, s.1)).collect();
    }

    /// What people still have to say about the design, before it is made.
    pub(crate) fn open_remarks(&self) -> Vec<Doubt> {
        let Some(kept) = self.doc.as_ref().and_then(|d| Remarks::load(&d.path).ok()) else { return Vec::new() };
        // The ticks are not compared with the design here: that takes the panel, which reads both halves.
        let wrong = kept.review(&ecad_remarks::Seen::default()).points.iter().filter(|p| p.is_wrong()).count();
        let open = match kept.open() {
            0 => None,
            n => Some(say!("{n} remark is still open. Check, then Remarks shows it|{n} remarks are still open. Check, then Remarks shows them")),
        };
        let wrong = match wrong {
            0 => None,
            n => Some(say!("{n} point of the review is wrong. Check, then Review shows it|{n} points of the review are wrong. Check, then Review shows them")),
        };
        let doubt = |text: Said| Doubt { text: text.into(), nodes: Vec::new(), about: About::Question };
        open.into_iter().chain(wrong).map(doubt).collect()
    }

    fn take_words(&mut self, words: Words, said: String) {
        let what = match words {
            Words::Remark(place) => What::Remark { place, text: said },
            Words::Answer(to) => What::Answer { to, text: said },
            Words::Wrong(to) => {
                let Some(p) = self.remarks.review.points.iter().find(|p| p.id == to) else { return };
                let seen = self.remarks.seen.on(p.half, p.only_places).unwrap_or_default();
                What::Tick { to, how: How::Wrong, seen, text: said }
            }
            Words::Point => {
                let half = if self.on_schematic() { Half::Schematic } else { Half::Board };
                What::Point { half, text: said }
            }
            Words::Name => {
                self.remarks.author.clone_from(&said);
                self.set_prefs(Prefs { name: Some(said), ..self.prefs.clone() });
                return self.requests.push(Request::Prefs);
            }
        };
        let is_new = matches!(what, What::Remark { .. });
        if self.note_down(what) && is_new {
            self.remarks.picked = self.remarks.list.iter().max_by_key(|r| r.number).map(|r| r.id.clone());
        }
    }

    pub(crate) fn show_remarks(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_remarks() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.remarks);
        let finished = own.hear(&mut self.ui);
        let places: Vec<Option<Stands>> = own.list.iter().map(|r| self.now_at(r)).collect();
        let on_schematic = self.on_schematic();
        let (pressed, kept) = own.show(&mut self.ui, area, &places, on_schematic);
        self.remarks = own;
        if let Some((words, said)) = finished.or(kept) {
            self.take_words(words, said);
        }
        match pressed {
            None => {}
            Some(Pressed::Close) => self.remarks_or_not(self.remarks.tab),
            Some(Pressed::Show(tab)) => {
                (self.remarks.tab, self.remarks.picked, self.remarks.writing) = (tab, None, None);
                self.remarks.placing = false;
            }
            Some(Pressed::Place) => {
                self.cancel_move();
                self.drop_tool();
                (self.remarks.placing, self.remarks.writing) = (!self.remarks.placing, None);
            }
            Some(Pressed::Write(words)) => {
                let line = if words == Words::Name { self.remarks.author.clone() } else { String::new() };
                self.remarks.write(words, line);
            }
            Some(Pressed::Pick(picked)) => {
                self.remarks.picked.clone_from(&picked);
                self.remarks.writing = None;
                if let Some(id) = picked.filter(|_| self.remarks.tab == Tab::Remarks) {
                    self.go_to_remark(&id);
                }
            }
            Some(Pressed::Tell(what)) => {
                self.remarks.writing = None;
                _ = self.note_down(what);
            }
            Some(Pressed::About(words)) => {
                self.remarks.write(Words::Remark(None), words);
                (self.remarks.tab, self.remarks.placing) = (Tab::Remarks, true);
            }
        }
    }
}

type Kept = Option<(Words, String)>;

/// A button as wide as its words. Gives the room to its right.
fn chip(ui: &mut Ui, row: &mut Area, name: impl Say, words: impl Say) -> bool {
    let w = ui.width(&words, text(theme::BODY, theme::TEXT).medium()) + 22.0;
    let place = row.cut_left(w.min(row.w));
    row.cut_left(6.0);
    ui.side_button(name, place, words)
}

impl Panel {
    /// The field for what is being written, with a button that keeps it.
    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, button: impl Say) -> Kept {
        let (_, line) = self.writing.as_mut()?;
        let body = text(theme::BODY, theme::TEXT);
        // Long words are seen whole above the line.
        let lines = ui.wrapped(line.text(), at.w, 12, body);
        if lines.len() > 1 {
            *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), line.text(), STEP, text(theme::BODY, theme::QUIET)) + 4.0;
        }
        let field = Area::new(at.x, *y, at.w, theme::BUTTON);
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, ui.light);
        ui.typed(id("remark typed"), field.inset(8.0, 0.0), line, 20.0, body);
        *y += theme::BUTTON + 6.0;
        let mut row = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + GAP;
        let w = ui.width(&button, body.medium()) + 28.0;
        if ui.main_button(button, row.cut_left(w)) {
            return self.finished();
        }
        row.cut_left(6.0);
        if chip(ui, &mut row, "drop remark", say!("Leave it")) {
            self.writing = None;
        }
        None
    }

    fn show(&mut self, ui: &mut Ui, area: Area, places: &[Option<Stands>], on_schematic: bool) -> (Option<Pressed>, Kept) {
        let (mut pressed, mut kept) = (None, None);
        let mut rest = area;
        let open = self.list.iter().filter(|r| r.done.is_none()).count();
        let (title, note) = match self.tab {
            Tab::Remarks => (say!("Remarks"), if self.list.is_empty() { Said::default() } else { say!("{open} open") }),
            Tab::Review => (say!("Review"), say!("{} of {}", self.review.settled(), self.review.points.len())),
        };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), title, &note, "close remarks") {
            pressed = Some(Pressed::Close);
        }
        rest.cut_top(GAP);
        let tabs = [(say!("Remarks"), Tab::Remarks), (say!("Review"), Tab::Review)];
        if let Some(tab) = ui.one_of("remarks or review", rest.cut_top(32.0).inset(14.0, 0.0), &tabs, self.tab) {
            pressed = Some(Pressed::Show(tab));
        }
        let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
        rest.cut_top(GAP);
        if let Some(trouble) = &self.trouble {
            let at = rest.inset(14.0, 0.0);
            ui.paragraph(at, trouble, STEP, text(theme::BODY, theme::ERROR));
            return (pressed, None);
        }
        let name = if self.tab == Tab::Remarks { "remarks" } else { "review" };
        let mut own = std::mem::take(self);
        ui.scrolled(name, rest, |ui, at| {
            let mut y = at.y;
            match own.tab {
                Tab::Remarks => own.remarks_tab(ui, at, &mut y, places, on_schematic, &mut pressed, &mut kept),
                Tab::Review => own.review_tab(ui, at, &mut y, on_schematic, &mut pressed, &mut kept),
            }
            y - at.y + GAP
        });
        *self = own;
        self.name_row(ui, foot, &mut pressed);
        (pressed, kept)
    }

    /// Under which name one writes. Everybody who gets the file sees it.
    fn name_row(&mut self, ui: &mut Ui, mut row: Area, pressed: &mut Option<Pressed>) {
        if let Some((Words::Name, line)) = &mut self.writing {
            ui.frame(row, theme::SMALL_RADIUS, theme::FIELD, ui.light);
            return ui.typed(id("your name"), row.inset(8.0, 0.0), line, 20.0, text(theme::BODY, theme::TEXT));
        }
        if ui.side_button("change name", row.cut_right(66.0), say!("Change")) {
            *pressed = Some(Pressed::Write(Words::Name));
        }
        ui.text(row, Side::Left, &say!("You write as {}", self.author), text(theme::SMALL, theme::QUIET));
    }

    #[allow(clippy::too_many_arguments)]
    fn remarks_tab(&mut self, ui: &mut Ui, at: Area, y: &mut f32, places: &[Option<Stands>], on_schematic: bool, pressed: &mut Option<Pressed>, kept: &mut Kept) {
        let inner = at.inset(14.0, 0.0);
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let is_new = matches!(self.writing, Some((Words::Remark(_), _))) && !self.placing;
        if let Some((Words::Remark(place), _)) = self.writing.as_ref().filter(|_| is_new) {
            let words = match place {
                Some(p) if p.with.is_some() => say!("At {}", p.with.as_ref().map_or("", |w| &w.name)),
                Some(_) => say!("At this place"),
                None => say!("About everything"),
            };
            ui.text(Area::new(inner.x, *y, inner.w, STEP), Side::Left, &words, body.medium());
            *y += STEP + 4.0;
            *kept = self.field(ui, inner, y, say!("Keep it"));
        } else if self.placing {
            let words = match on_schematic {
                true => say!("Click what it is about on the page."),
                false => say!("Click what it is about on the board."),
            };
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), &words, STEP, body.medium()) + 6.0;
            let mut row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            if chip(ui, &mut row, "stop placing", say!("Leave it")) {
                *pressed = Some(Pressed::Place);
            }
        } else {
            let mut row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            let words = say!("New remark");
            let w = ui.width(&words, body.medium()) + 28.0;
            if ui.main_button(words, row.cut_left(w)) {
                *pressed = Some(Pressed::Place);
            }
            row.cut_left(6.0);
            if chip(ui, &mut row, "remark about everything", say!("About everything")) {
                *pressed = Some(Pressed::Write(Words::Remark(None)));
            }
        }
        if self.list.is_empty() && !is_new && !self.placing {
            let words = say!("Say something about a place: a question, a wish, a mistake. Others see it there, answer, and tick it off. It is kept in a file beside the project, and the design itself stays as it is.");
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), words, STEP, small) + GAP;
        }
        let done = self.list.iter().filter(|r| r.done.is_some()).count();
        for is_done in [false, true] {
            if is_done && done > 0 {
                let (mut row, clicked) = crate::power::row(ui, at, y, theme::ROW, say!("done remarks"));
                let sign = row.cut_left(18.0);
                ui.icon(Area { w: 14.0, ..sign }, if self.shows_done { Icon::Below } else { Icon::After }, 13.0, theme::QUIET);
                ui.text(row, Side::Left, &say!("{done} done"), text(theme::BODY, theme::QUIET));
                self.shows_done ^= clicked;
            }
            for i in 0..self.list.len() {
                let r = self.list[i].clone();
                let is_picked = self.picked.as_ref() == Some(&r.id);
                if r.done.is_some() == is_done && (!is_done || self.shows_done || is_picked) {
                    self.remark(ui, at, y, &r, places.get(i).and_then(Option::as_ref), is_picked, pressed, kept);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn remark(&mut self, ui: &mut Ui, at: Area, y: &mut f32, r: &Remark, now: Option<&Stands>, is_picked: bool, pressed: &mut Option<Pressed>, kept: &mut Kept) {
        let color = if r.done.is_some() { theme::QUIET } else { theme::TEXT };
        let (body, small) = (text(theme::BODY, color), text(theme::SMALL, theme::QUIET));
        let room = at.w - 28.0 - NUMBER;
        let most = if is_picked { 100 } else { 2 };
        let lines = ui.wrapped(&r.text, room, most, body);
        let h = lines.len() as f32 * STEP + STEP + 8.0;
        let top = *y;
        if is_picked {
            ui.fill(Area::new(at.x, top, at.w, h), 0.0, theme::PRESSED);
        }
        let (mut row, clicked) = crate::power::row(ui, at, y, h, &*format!("remark {}", r.id));
        if clicked {
            *pressed = Some(Pressed::Pick((!is_picked).then(|| r.id.clone())));
        }
        let number = row.cut_left(NUMBER);
        ui.text(Area { y: top + 4.0, h: STEP, ..number }, Side::Left, &r.number.to_string(), body.semibold());
        for (i, line) in lines.iter().enumerate() {
            ui.text(Area { y: top + 4.0 + i as f32 * STEP, h: STEP, ..row }, Side::Left, line, body);
        }
        let mut words = say!("{}, {} {}", spot(r.place.as_ref(), now), r.by, day(&r.time));
        if !is_picked && !r.answers.is_empty() {
            words += say!(", {} answer|, {} answers", r.answers.len());
        }
        ui.text(Area { y: top + h - STEP - 4.0, h: STEP, ..row }, Side::Left, &words, small);
        if !is_picked {
            return;
        }
        let inner = Area::new(at.x + 14.0 + NUMBER, *y, room, 1e4);
        *y += 4.0;
        for a in &r.answers {
            *y += ui.paragraph(Area { y: *y, ..inner }, &a.text, STEP, body);
            ui.text(Area { y: *y, h: STEP, ..inner }, Side::Left, &say!("{} {}", a.by, day(&a.time)), small);
            *y += STEP + 6.0;
        }
        if let Some((by, time)) = &r.done {
            ui.text(Area { y: *y, h: STEP, ..inner }, Side::Left, &say!("Done, {by} {}", day(time)), small);
            *y += STEP + 6.0;
        }
        if self.writing.as_ref().is_some_and(|w| w.0 == Words::Answer(r.id.clone())) {
            *kept = self.field(ui, inner, y, say!("Answer"));
            return;
        }
        let mut row = Area { y: *y, h: theme::BUTTON, ..inner };
        *y += theme::BUTTON + GAP;
        let is_done = r.done.is_some();
        if chip(ui, &mut row, "remark done", if is_done { say!("Open again") } else { say!("Done") }) {
            *pressed = Some(Pressed::Tell(What::Done { to: r.id.clone(), is_done: !is_done }));
        }
        if chip(ui, &mut row, "answer remark", say!("Answer")) {
            *pressed = Some(Pressed::Write(Words::Answer(r.id.clone())));
        }
        if chip(ui, &mut row, "remove remark", say!("Remove")) {
            *pressed = Some(Pressed::Tell(What::Away { to: r.id.clone(), is_away: true }));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn review_tab(&mut self, ui: &mut Ui, at: Area, y: &mut f32, on_schematic: bool, pressed: &mut Option<Pressed>, kept: &mut Kept) {
        let inner = at.inset(14.0, 0.0);
        let small = text(theme::SMALL, theme::QUIET);
        let points = self.review.points.clone();
        let old = points.iter().filter(|p| p.tick.as_ref().is_some_and(|t| t.is_old)).count();
        let words = if !self.review.is_begun() {
            say!("What no program can see for you. Go through it before the board is made, best with somebody who didn't draw it.")
        } else if self.review.settled() == points.len() {
            say!("All points are settled.")
        } else if old > 0 {
            say!("The design has changed. Look again at {old} of them.")
        } else {
            Said::default()
        };
        if !words.is_empty() {
            *y += ui.paragraph(Area::new(inner.x, *y, inner.w, 1e4), &words, STEP, small) + GAP;
        }
        let order = if on_schematic { [Half::Schematic, Half::Board] } else { [Half::Board, Half::Schematic] };
        for half in order {
            let title = if half == Half::Board { say!("Board") } else { say!("Schematic") };
            ui.text(Area::new(inner.x, *y, inner.w, 22.0), Side::Left, title, text(theme::BODY, theme::TEXT).semibold());
            *y += 24.0;
            for p in points.iter().filter(|p| p.half == half) {
                self.point(ui, at, y, p, pressed, kept);
            }
            *y += GAP;
        }
        if matches!(self.writing, Some((Words::Point, _))) {
            *kept = self.field(ui, inner, y, say!("Add it"));
        } else {
            let mut row = Area::new(inner.x, *y, inner.w, theme::BUTTON);
            *y += theme::BUTTON + GAP;
            if chip(ui, &mut row, "add point", say!("Add a point of my own")) {
                *pressed = Some(Pressed::Write(Words::Point));
            }
        }
    }

    fn point(&mut self, ui: &mut Ui, at: Area, y: &mut f32, p: &Point, pressed: &mut Option<Pressed>, kept: &mut Kept) {
        let is_picked = self.picked.as_ref() == Some(&p.id);
        let color = if p.is_settled() && !is_picked { theme::QUIET } else { theme::TEXT };
        let (body, small) = (text(theme::BODY, color), text(theme::SMALL, theme::QUIET));
        let room = at.w - 28.0 - NUMBER;
        let lines = ui.wrapped(&p.text, room, 10, body);
        let told = p.tick.as_ref().map(|t| {
            let what = match (t.how, t.is_old) {
                (How::Wrong, _) => say!("Wrong: {}", t.text),
                (How::Good, false) => say!("Right"),
                (How::Good, true) => say!("Was right, but the design has changed"),
                (How::Skip | How::Open, _) => say!("Doesn't apply"),
            };
            say!("{what}. {} {}", t.by, day(&t.time))
        });
        let told = told.map_or(Vec::new(), |t| ui.wrapped(&t, room, 6, small));
        let h = (lines.len() + told.len()) as f32 * STEP + 6.0;
        let top = *y;
        if is_picked {
            ui.fill(Area::new(at.x, top, at.w, h), 0.0, theme::PRESSED);
        }
        let (mut row, clicked) = crate::power::row(ui, at, y, h, &*format!("review point {}", p.id));
        if clicked {
            *pressed = Some(Pressed::Pick((!is_picked).then(|| p.id.clone())));
        }
        let sign = Area { y: top + 3.0, h: STEP, ..row.cut_left(NUMBER) };
        match &p.tick {
            Some(t) if t.how == How::Wrong => _ = ui.text(sign, Side::Left, "!", text(theme::BODY, theme::ERROR).semibold()),
            Some(t) if t.is_old => _ = ui.text(sign, Side::Left, "?", text(theme::BODY, theme::WARNING).semibold()),
            Some(t) if t.how == How::Good => ui.icon(Area { w: 14.0, ..sign }, Icon::Check, 13.0, theme::TEXT),
            Some(_) => _ = ui.text(sign, Side::Left, "–", small),
            None => ui.frame(Area::new(sign.x, sign.y + 3.0, 12.0, 12.0), theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL),
        }
        for (i, line) in lines.iter().enumerate() {
            ui.text(Area { y: top + 3.0 + i as f32 * STEP, h: STEP, ..row }, Side::Left, line, body);
        }
        for (i, line) in told.iter().enumerate() {
            ui.text(Area { y: top + 3.0 + (lines.len() + i) as f32 * STEP, h: STEP, ..row }, Side::Left, line, small);
        }
        if !is_picked {
            return;
        }
        let inner = Area::new(at.x + 14.0 + NUMBER, *y, room, 1e4);
        *y += 4.0;
        if self.writing.as_ref().is_some_and(|w| w.0 == Words::Wrong(p.id.clone())) {
            ui.text(Area { y: *y, h: STEP, ..inner }, Side::Left, say!("What is wrong?"), small);
            *y += STEP + 2.0;
            *kept = self.field(ui, inner, y, say!("Keep it"));
            return;
        }
        let Some(seen) = self.seen.on(p.half, p.only_places) else {
            let words = if p.half == Half::Board { say!("There is no board yet.") } else { say!("There is no schematic beside this board.") };
            ui.text(Area { y: *y, h: STEP, ..inner }, Side::Left, words, small);
            *y += STEP + 4.0;
            return self.beside_ticks(ui, inner, y, p, pressed, String::new());
        };
        let mut row = Area { y: *y, h: theme::BUTTON, ..inner };
        *y += theme::BUTTON + 6.0;
        if chip(ui, &mut row, "point right", say!("Right")) {
            *pressed = Some(Pressed::Tell(What::Tick { to: p.id.clone(), how: How::Good, seen: seen.clone(), text: String::new() }));
        }
        if chip(ui, &mut row, "point wrong", say!("Wrong…")) {
            *pressed = Some(Pressed::Write(Words::Wrong(p.id.clone())));
        }
        self.beside_ticks(ui, inner, y, p, pressed, seen);
    }

    /// The choices that need nobody to look.
    fn beside_ticks(&mut self, ui: &mut Ui, inner: Area, y: &mut f32, p: &Point, pressed: &mut Option<Pressed>, seen: String) {
        let mut row = Area { y: *y, h: theme::BUTTON, ..inner };
        *y += theme::BUTTON + GAP;
        let how = p.tick.as_ref().map(|t| t.how);
        let mut tick = |how: How| {
            *pressed = Some(Pressed::Tell(What::Tick { to: p.id.clone(), how, seen: seen.clone(), text: String::new() }));
        };
        if how != Some(How::Skip) && chip(ui, &mut row, "point skipped", say!("Doesn't apply")) {
            tick(How::Skip);
        }
        if how.is_some() && how != Some(How::Wrong) && chip(ui, &mut row, "point open", say!("Clear")) {
            tick(How::Open);
        }
        if how == Some(How::Wrong) && chip(ui, &mut row, "point to place", say!("Show where")) {
            let why = p.tick.as_ref().map_or(String::new(), |t| t.text.clone());
            *pressed = Some(Pressed::About(why));
        } else if p.is_own && chip(ui, &mut row, "point away", say!("Remove")) {
            *pressed = Some(Pressed::Tell(What::Away { to: p.id.clone(), is_away: true }));
        }
    }
}

impl App {
    /// Where the signs are, in the units of the interface.
    pub fn remark_signs(&self) -> Vec<[f32; 2]> {
        self.remarks.signs.iter().map(|s| s.1).collect()
    }
}
