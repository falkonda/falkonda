//! "What ages, and when": which part of the board wears out or gets empty first, after how many years, and what
//! would help. What a data sheet says, and how often something is used, is typed right here. It goes into the
//! fields of the part, on the board and in the schematic, so that it stays with the design.

use ecad_say::{Said, Say, say, word};
use crate::app::{App, Command, Request};
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::power::{head, row};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use crate::unread::unwritten;
use ecad_bench::{Age, Ages, By, Habits, Often, Settings, Until, Wears, rate};
use ecad_board::Board;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// Between lines, and around what belongs together.
const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Rows of a list, as long as nobody asks for more.
const FEW: usize = 10;
/// Of the names in front of the fields.
const LABEL: f32 = 72.0;
/// Whoever uses a board should know what lasts less than this, in years.
const SOON: f64 = 3.0;
/// The longest that is told, in years: a line that is full.
const LONG: f64 = 15.0;
/// What ran for less than this, in seconds, tells nothing about a day.
const SEEN: f64 = 2.0;
/// The field of a part that tells how often a day it is used.
const USED: &str = "Used";

/// What can be typed.
#[derive(Clone, PartialEq, Debug)]
enum Spot {
    /// The hours a day that the board is on.
    Hours,
    /// A field of these parts, by their names.
    Field(Vec<String>, Wears, &'static str),
}

/// How often a part was used while the board ran in the window.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Counted {
    pub part: String,
    pub count: u32,
    pub seconds: f64,
}

impl Counted {
    /// The board only does it while it is on.
    fn an_hour(&self) -> f64 {
        (f64::from(self.count) / self.seconds * 3600.0).max(1.0).round()
    }
}

#[derive(Default)]
pub struct Page {
    pub open: bool,
    ages: Option<Ages>,
    trouble: Option<Said>,
    /// The board that this is about.
    board: Weak<Board>,
    /// The voltages, the air and the wind that it was worked out for.
    given: Option<Settings>,
    running: Option<Receiver<Result<Ages, String>>>,
    habits: Habits,
    /// The part that is shown whole, by its name. Of parts that nothing is known of, the first one.
    picked: Option<String>,
    is_whole: bool,
    typing: Option<(Spot, Line)>,
    /// What was typed last and can't be read.
    wrong: Option<(Spot, String)>,
    /// What the running board did before it was switched off.
    pub(crate) counted: Vec<Counted>,
    project: PathBuf,
}

enum Pressed {
    Close,
    Save,
    /// By its name, as the list can be older than the board.
    Part(String),
    Write(Vec<String>, &'static str, String),
}

impl Page {
    pub fn ages(&self) -> Option<&Ages> {
        self.ages.as_ref()
    }

    pub fn habits(&self) -> &Habits {
        &self.habits
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// The part that is shown whole.
    pub fn picked(&self) -> Option<&str> {
        self.picked.as_deref()
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    /// Takes what was typed. `stays` if one may go on typing where it can't be read.
    fn settle(&mut self, stays: bool) -> Option<Pressed> {
        let (spot, line) = self.typing.take()?;
        let said = line.text().trim().to_owned();
        self.wrong = None;
        match &spot {
            Spot::Hours => {
                let number = said.trim_end_matches(|c: char| !c.is_ascii_digit()).replace(',', ".");
                match number.parse::<f64>() {
                    Ok(hours) if hours > 0.0 && hours <= 24.0 => {
                        self.habits.hours = hours;
                        return None;
                    }
                    Err(_) if said.is_empty() => {
                        self.habits.hours = Habits::default().hours;
                        return None;
                    }
                    _ => {}
                }
            }
            Spot::Field(parts, wears, field) => {
                if said.is_empty() || wears.reads(field, &said) {
                    return Some(Pressed::Write(parts.clone(), field, said));
                }
            }
        }
        self.wrong = Some((spot.clone(), said));
        self.typing = stays.then_some((spot, line));
        None
    }

    fn keys(&mut self, ui: &mut Ui) -> Option<Pressed> {
        self.typing.as_ref()?;
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let mut pressed = None;
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => (self.typing, self.wrong) = (None, None),
                (Key::Enter | Key::Tab, Some(_)) => pressed = self.settle(true).or(pressed),
                (key, Some((_, line))) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
        pressed
    }
}

impl App {
    pub(crate) fn ages_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.ages.open = !self.ages.open;
        if self.ages.open {
            self.close_beside(Command::Ages);
        }
        (self.ages.typing, self.ages.wrong) = (None, None);
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_ages(&self) -> bool {
        self.ages.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_ages(&mut self) {
        let project = self.doc.as_ref().map(|d| d.path.with_extension("")).unwrap_or_default();
        let old = std::mem::take(&mut self.ages);
        let new = Page { open: old.open, project, ..Page::default() };
        self.ages = match old.project == new.project {
            true => Page { habits: old.habits, counted: old.counted, ..new },
            false => new,
        };
    }

    /// Works the page out in the background, again after each change.
    pub(crate) fn look_at_ages(&mut self) {
        if !self.shows_ages() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let of = &mut self.ages;
        match of.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            None => {}
            Some(answer) => {
                of.running = None;
                let fault = |_| Err(String::from(say!("the simulation stopped because of a fault in this program")));
                (of.ages, of.trouble) = match answer.unwrap_or_else(fault) {
                    Ok(ages) => (Some(ages), None),
                    Err(trouble) => (None, Some(trouble.into())),
                };
            }
        }
        let settings = self.power.settings(doc);
        let is_same = std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) && of.given.as_ref() == Some(&settings);
        if is_same || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        let design = self.drawing();
        let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
        let (send, running) = channel();
        let wake = self.wake.clone();
        let of = &mut self.ages;
        (of.board, of.given, of.running) = (Arc::downgrade(&board), Some(settings.clone()), Some(running));
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            if send.send(Ages::of(own, design.as_ref(), &settings)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_ages(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_ages() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.ages);
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc));
        self.ages = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.ages_or_not(),
            Some(Pressed::Part(name)) => {
                let part = self.doc.as_ref().and_then(|d| d.board.footprints.iter().position(|f| f.reference() == name));
                if let Some(part) = part {
                    self.go_to_warm(Target::Part(part as u32));
                }
            }
            Some(Pressed::Write(parts, field, said)) => {
                let Some(doc) = &self.doc else { return };
                let own = doc.board.footprints.iter().filter(|f| parts.iter().any(|p| p == f.reference()));
                let all = own.map(|f| (f.node, said.clone())).collect();
                self.write_fields(word!("Say how long a part lasts"), field, all, false);
            }
            Some(Pressed::Save) => {
                let name = self.doc.as_ref().and_then(|d| d.path.file_stem()).unwrap_or_default();
                let name = name.to_string_lossy().into_owned();
                self.requests.push(Request::NameAges(name));
            }
        }
    }

    /// Writes the list for a spreadsheet into the file that was chosen.
    pub(crate) fn save_ages(&mut self, mut file: PathBuf) {
        let Some(ages) = self.ages.ages.as_ref().filter(|_| !self.ages.is_busy()) else {
            return self.tell(say!("The list is being worked out. Save it in a moment"), true);
        };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            file.as_mut_os_string().push(".csv");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, ages.csv(&self.ages.habits)) {
            Ok(()) => self.tell(say!("{name} is written"), false),
            Err(e) => self.tell(say!("{name} could not be written: {}", unwritten(&e)), true),
        }
    }
}

pub(crate) fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

pub(crate) fn says(ui: &mut Ui, at: Area, y: &mut f32, words: impl Say, color: Color) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::BODY, color)) + GAP;
}

/// How long it lasts, in the few words that a row has room for.
fn short(until: &Until) -> (Said, Color) {
    match until {
        Until::TooMuch(_) => (say!("too much"), theme::ERROR),
        Until::Years(y, _) if *y < SOON => (until.says().into(), theme::WARNING),
        _ => (until.says().into(), theme::TEXT),
    }
}

impl Page {
    /// What the running board counted for a part, if it ran long enough.
    fn counted(&self, part: &str) -> Option<&Counted> {
        self.counted.iter().find(|c| c.part == part && c.count > 0 && c.seconds >= SEEN)
    }

    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document) -> Option<Pressed> {
        let mut pressed = self.keys(ui);
        let mut rest = area;
        let note = if self.is_busy() { say!("Working…") } else { Said::default() };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(crate::app::Command::Ages.name()), note, "close what ages") {
            pressed = Some(Pressed::Close);
        }
        let ages = self.ages.take();
        if ages.as_ref().is_some_and(|a| !a.all.is_empty()) {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            if ui.side_button("save ages", foot, say!("Save as a table")) {
                pressed = Some(Pressed::Save);
            }
        }
        ui.scrolled("what ages", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(ages) = &ages else {
                let words = match &self.trouble {
                    Some(trouble) => trouble.clone().sentence(),
                    None => say!("Relays, fans, batteries, lamps, memories and plugs wear out. The board is powered up to see how much each has to bear."),
                };
                says(ui, inner, &mut y, &words, theme::QUIET);
                return y - at.y;
            };
            says(ui, inner, &mut y, &ages.sums_up(&self.habits), theme::TEXT);
            if ages.all.is_empty() {
                return y - at.y;
            }
            self.field(ui, inner, &mut y, (say!("On for"), say!("8 hours a day")), Spot::Hours, &say!("{} hours a day", self.habits.hours), &mut pressed);
            let first = ages.first(&self.habits);
            let (sure, open): (Vec<_>, Vec<_>) = first.iter().partition(|(_, u)| !matches!(u[0], Until::Times(_)));
            for (words, all) in [(say!("What goes first"), sure), (say!("How often these can be used"), open)] {
                if all.is_empty() {
                    continue;
                }
                head(ui, at, &mut y, &words, Some(all.len()));
                let shown = if self.is_whole || all.len() <= FEW + 1 { all.len() } else { FEW };
                for (age, until) in &all[..shown] {
                    self.age(ui, at, &mut y, doc, ages, age, until, &mut pressed);
                }
                self.rest(ui, at, &mut y, &words, all.len() - shown);
            }
            self.unknown(ui, at, &mut y, doc, ages, &mut pressed);
            y += GAP;
            says(ui, inner, &mut y, say!("These are times that most parts reach, and no promise for a single one. How warm it is around the board can be said under “Power and heat”."), theme::QUIET);
            y - at.y
        });
        self.ages = ages;
        pressed
    }

    /// The row for what isn't shown of a list.
    fn rest(&mut self, ui: &mut Ui, at: Area, y: &mut f32, list: impl Say, left: usize) {
        if left == 0 {
            return;
        }
        let (inner, clicked) = row(ui, at, y, theme::ROW, ("more ages", list.english()));
        ui.text(inner, Side::Left, &say!("{left} more"), text(theme::SMALL, theme::QUIET));
        self.is_whole |= clicked;
    }

    /// Two lines: the names and a few words on the right, and what wears out below. Gives whether it is open.
    #[allow(clippy::too_many_arguments)]
    fn line(&mut self, ui: &mut Ui, at: Area, y: &mut f32, names: &[String], value: &str, (right, color): (Said, Color), below: [Said; 2], pressed: &mut Option<Pressed>) -> bool {
        const HIGH: f32 = 42.0;
        let (inner, clicked) = row(ui, at, y, HIGH, ("age", names[0].as_str()));
        let mut is_open = self.picked.as_ref() == Some(&names[0]);
        if clicked {
            is_open = !is_open;
            self.picked = is_open.then(|| names[0].clone());
            if is_open {
                *pressed = Some(Pressed::Part(names[0].clone()));
            }
        }
        let mut lines = inner.inset(0.0, 3.0);
        let mut top = lines.cut_top(STEP);
        let icon = if is_open { Icon::Below } else { Icon::After };
        ui.icon(top.cut_left(16.0), icon, 14.0, theme::QUIET);
        lines.cut_left(16.0);
        let used = ui.text(top, Side::Right, right, text(theme::BODY, color));
        top.cut_right(used + GAP);
        let words = match names.len() {
            0..=3 => Said::from(names.join(", ")),
            n => say!("{}, {} and {} more", names[0], names[1], n - 2),
        };
        let used = ui.text(top, Side::Left, &words, text(theme::BODY, theme::TEXT).medium());
        top.cut_left(used + GAP);
        ui.text(top, Side::Left, value, text(theme::SMALL, theme::QUIET));
        let used = ui.text(lines, Side::Right, &below[1], text(theme::SMALL, theme::QUIET));
        lines.cut_right(used + GAP);
        ui.text(lines, Side::Left, below[0].clone().large(), text(theme::SMALL, theme::QUIET));
        is_open
    }

    #[allow(clippy::too_many_arguments)]
    fn age(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, ages: &Ages, age: &Age, [normal, most]: &[Until; 2], pressed: &mut Option<Pressed>) {
        let Ok(known) = &age.known else { return };
        let names = [ages.name(age.part).to_owned()];
        let (right, color) = short(normal);
        let ten = normal.a_day().map_or(Said::default(), |d| say!("{} for 10 years", rate(d)));
        let is_usual = known.by == By::Usual;
        let ten = if ten.is_empty() && is_usual { say!("as usual ones") } else { ten };
        let is_open = self.line(ui, at, y, &names, ages.value(age.part), (right, color), [Said::known(age.wears.says()), ten], pressed);
        if let Until::Years(years, _) = normal {
            // So one sees at a glance what is far behind the others.
            let full = Area::new(at.x + 30.0, *y - 3.0, at.w - 44.0, 2.0);
            ui.fill(full, 1.0, theme::PRESSED);
            let part = (years / LONG).clamp(0.01, 1.0) as f32;
            ui.fill(Area { w: full.w * part, ..full }, 1.0, if *years < SOON { theme::WARNING } else { theme::QUIET });
        }
        if !is_open {
            return;
        }
        let inner = Area { x: at.x + 30.0, w: at.w - 44.0, ..at };
        *y += 4.0;
        if let Until::TooMuch(what) = normal {
            says(ui, inner, y, &Said::from(what.to_string()).sentence(), theme::ERROR);
        }
        if most != normal {
            says(ui, inner, y, &say!("With all chips at their most: {}.", most.says()), theme::TEXT);
        }
        if let Some((often, use_says)) = age.often(&self.habits).zip(age.wears.use_says()) {
            says(ui, inner, y, &say!("{} {}.", Said::known(use_says).large(), often.says()), theme::TEXT);
        }
        says(ui, inner, y, &say!("Made for {}.", known.told), theme::TEXT);
        if !known.under.is_empty() {
            says(ui, inner, y, &say!("Here: {}.", known.under), theme::TEXT);
        }
        says(ui, inner, y, &known.helps, theme::QUIET);
        self.fields(ui, inner, y, doc, &names, age.wears, pressed);
    }

    /// The parts without a number, and where one types what is missing.
    fn unknown(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, ages: &Ages, pressed: &mut Option<Pressed>) {
        let all = ages.unknown();
        if all.is_empty() {
            return;
        }
        head(ui, at, y, say!("Not known, so without a number"), Some(all.iter().map(|a| a.2.len()).sum()));
        for (wears, why, parts) in &all {
            let names: Vec<String> = parts.iter().map(|p| ages.name(*p).to_owned()).collect();
            let value = if let [one] = parts[..] { ages.value(one) } else { "" };
            if !self.line(ui, at, y, &names, value, (say!("not known"), theme::QUIET), [Said::known(wears.says()), Said::default()], pressed) {
                continue;
            }
            let inner = Area { x: at.x + 30.0, w: at.w - 44.0, ..at };
            *y += 4.0;
            // Where to write it is right below.
            let why = why.split(". Write it into").next().unwrap_or(why);
            says(ui, inner, y, &Said::from(why.to_string()).sentence(), theme::TEXT);
            if names.len() > 1 {
                says(ui, inner, y, &say!("What you type here counts for all {}: {}.", names.len(), names.join(", ")), theme::QUIET);
            }
            self.fields(ui, inner, y, doc, &names, *wears, pressed);
        }
    }

    /// What a data sheet says of these parts, and how often they are used.
    #[allow(clippy::too_many_arguments)]
    fn fields(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, names: &[String], wears: Wears, pressed: &mut Option<Pressed>) {
        let now = |field: &str| {
            let part = doc.board.footprints.iter().find(|f| f.reference() == names[0]);
            part.and_then(|f| f.field(field)).unwrap_or_default().to_owned()
        };
        for (field, example) in wears.fields() {
            let label = match *field {
                "Life" => say!("Made for"),
                "Capacity" => say!("Holds"),
                "Switches" => say!("Current"),
                other => other.to_owned().into(),
            };
            self.field(ui, at, y, (label, Said::known(*example)), Spot::Field(names.to_vec(), wears, field), &now(field), pressed);
        }
        if wears.use_says().is_none() {
            return;
        }
        self.field(ui, at, y, (say!("How often"), say!("20 a day")), Spot::Field(names.to_vec(), wears, USED), &now(USED), pressed);
        if let Some(counted) = self.counted(&names[0]).filter(|_| names.len() == 1) {
            let an_hour = counted.an_hour();
            let words = say!("The running board did it {} times in {:.0} seconds. That is {}.", counted.count, counted.seconds, Often::AnHour(an_hour).says());
            says(ui, at, y, &words, theme::TEXT);
            if ui.side_button("take counted", Area::new(at.x, *y, 110.0, theme::BUTTON), say!("Take that")) {
                *pressed = Some(Pressed::Write(names.to_vec(), USED, format!("{an_hour} an hour")));
            }
            *y += theme::BUTTON + GAP;
        } else if matches!(wears, Wears::Contacts | Wears::Memory) && now(USED).is_empty() {
            says(ui, at, y, say!("Switch the board on with F11 and let it run for a while. Then its count is offered here."), theme::QUIET);
        }
    }

    /// A line with a name and something that can be typed over. An example stands in it while it is empty.
    #[allow(clippy::too_many_arguments)]
    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (label, example): (Said, Said), spot: Spot, value: impl Say, pressed: &mut Option<Pressed>) {
        let mut line = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + 4.0;
        ui.text(line.cut_left(LABEL), Side::Left, &label, text(theme::BODY, theme::TEXT));
        let name = format!("{} {}", label.english(), if let Spot::Field(parts, ..) = &spot { parts[0].as_str() } else { "" });
        let r = ui.sense(id(("age field", name.trim())), line);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == spot);
        let wrong = self.wrong.as_ref().filter(|w| w.0 == spot).map(|w| w.1.clone());
        let edge = match (is_now, &wrong) {
            (_, Some(_)) => theme::WARNING,
            (true, _) => ui.light,
            _ => theme::CONTROL,
        };
        ui.frame(line, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = line.inset(8.0, 0.0);
        let style = text(theme::BODY, theme::TEXT);
        let shown = wrong.as_ref().map_or_else(|| Said::name(value.english().to_owned()), |w| Said::name(w.clone()));
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            if line.text().is_empty() {
                ui.text(inner, Side::Left, &say!("such as {example}"), text(theme::BODY, theme::FAINT));
            }
            ui.typed(id(("age typed", name.trim())), inner, line, 20.0, style);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                *pressed = self.settle(false).or(pressed.take());
            }
        } else {
            match shown.is_empty() {
                true => ui.text(inner, Side::Left, &say!("such as {example}"), text(theme::BODY, theme::FAINT)),
                false => ui.text(inner, Side::Left, &shown, style),
            };
            if r.clicked {
                *pressed = self.settle(false).or(pressed.take());
                let shown = if spot == Spot::Hours { Said::from(format!("{}", self.habits.hours)) } else { shown };
                self.typing = Some((spot, Line::new(shown.into())));
            }
        }
        if wrong.is_some() {
            let example = if label == "On for" { say!("8, and at most 24") } else { example.to_owned().into() };
            says(ui, Area { x: line.x, w: line.w, ..at }, y, &say!("This can’t be read. Write it like {example}."), theme::WARNING);
        }
    }
}