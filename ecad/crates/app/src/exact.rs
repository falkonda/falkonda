//! "Measurement accuracy": what the board measures, how far each number is off over warmth and age, which part is to
//! blame, and what a better one would bring. What hangs at a plug is typed right here and goes into the field `Sensor`
//! of the plug, so that it stays with the design.

use crate::ages::says;
use crate::app::{App, Command, Request};
use crate::document::{Document, Target};
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::power::{head, row};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use crate::unread::unwritten;
use ecad_bench::{Asked, Exacts, Reading, Sensor, Settings, Moment as When};
use ecad_board::Board;
use ecad_say::{Said, Say, say};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const STEP: f32 = 18.0;
const GAP: f32 = 8.0;
/// Of the names in front of the fields.
const LABEL: f32 = 86.0;
/// Of the sign in front of a row.
const SIGN: f32 = 16.0;
/// Causes that are listed, and the least part of the whole that one has to be.
const FEW: usize = 7;
const LEAST: f64 = 0.01;
/// The field of a plug that tells what hangs there.
const SENSOR: &str = "Sensor";

/// What can be typed.
#[derive(Clone, PartialEq, Debug)]
enum Spot {
    Warm,
    Years,
    Mean,
    /// What hangs at a plug, by its name.
    Sensor(String),
}

#[derive(Default)]
pub struct Page {
    pub open: bool,
    found: Option<Exacts>,
    trouble: Option<String>,
    board: Weak<Board>,
    given: Option<(Settings, Asked)>,
    running: Option<Receiver<Result<Exacts, String>>>,
    ask: Asked,
    /// The one that is shown whole, by the pin where it is read.
    picked: Option<String>,
    typing: Option<(Spot, Line)>,
    wrong: Option<(Spot, String)>,
    project: PathBuf,
}

enum Pressed {
    Close,
    Save,
    Part(u32),
    Write(String, String),
}

/// `-20..60`, `-20 to 60` or `0 50`.
fn two(text: &str) -> Option<(f64, f64)> {
    let text = text.replace("..", " ").replace("to", " ").replace("°C", " ");
    let mut all = text.split_whitespace().map(ecad_say::number);
    let (low, high) = (all.next()??, all.next()??);
    (all.next().is_none() && low <= high && low >= -273.0 && high < 500.0).then_some((low, high))
}

impl Page {
    pub fn found(&self) -> Option<&Exacts> {
        self.found.as_ref()
    }

    pub fn ask(&self) -> &Asked {
        &self.ask
    }

    pub fn picked(&self) -> Option<&str> {
        self.picked.as_deref()
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    /// Takes what was typed. `stays` if one may go on typing where it can't be read.
    fn settle(&mut self, stays: bool) -> Option<Pressed> {
        let (spot, line) = self.typing.take()?;
        let said = line.text().trim().to_owned();
        self.wrong = None;
        let usual = Asked::default();
        let number = || ecad_say::number(said.trim_end_matches(|c: char| !c.is_ascii_digit()));
        let is_read = match &spot {
            Spot::Warm => {
                let own = if said.is_empty() { Some(usual.warm) } else { two(&said) };
                own.map(|w| self.ask.warm = w).is_some()
            }
            Spot::Years => {
                let own = if said.is_empty() { Some(usual.years) } else { number().filter(|y| (0.0..=100.0).contains(y)) };
                own.map(|y| self.ask.years = y).is_some()
            }
            Spot::Mean => {
                let own = if said.is_empty() { Some(1.0) } else { number().filter(|n| (1.0..=1e6).contains(n)) };
                own.map(|n| self.ask.samples = n as u32).is_some()
            }
            Spot::Sensor(part) => {
                if said.is_empty() || Sensor::read(&said).is_some() {
                    return Some(Pressed::Write(part.clone(), said));
                }
                false
            }
        };
        if !is_read {
            self.wrong = Some((spot.clone(), said));
            self.typing = stays.then_some((spot, line));
        }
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

    /// The one that is shown whole.
    fn whole(&self) -> Option<&Reading> {
        let all = &self.found.as_ref()?.all;
        all.iter().find(|r| Some(&r.reads) == self.picked.as_ref())
    }
}

impl App {
    pub(crate) fn exact_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.exact.open = !self.exact.open;
        if self.exact.open {
            self.close_beside(Command::Exact);
        }
        (self.exact.typing, self.exact.wrong) = (None, None);
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_exact(&self) -> bool {
        self.exact.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    /// Lets go of another board.
    pub(crate) fn forget_exact(&mut self) {
        let project = self.doc.as_ref().map(|d| d.path.with_extension("")).unwrap_or_default();
        let old = std::mem::take(&mut self.exact);
        let new = Page { open: old.open, project, ..Page::default() };
        self.exact = match old.project == new.project {
            true => Page { ask: old.ask, picked: old.picked, ..new },
            false => new,
        };
    }

    /// Works the page out in the background, again after each change.
    pub(crate) fn look_at_exact(&mut self) {
        if !self.shows_exact() {
            return;
        }
        let Some(doc) = &self.doc else { return };
        let of = &mut self.exact;
        match of.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            None => {}
            Some(answer) => {
                of.running = None;
                let fault = |_| Err("the simulation stopped because of a fault in this program".to_owned());
                (of.found, of.trouble) = match answer.unwrap_or_else(fault) {
                    Ok(found) => (Some(found), None),
                    Err(trouble) => (None, Some(trouble)),
                };
                // One alone needs no click.
                if let Some([only]) = of.found.as_ref().map(|f| &f.all[..]) {
                    of.picked = Some(only.reads.clone());
                }
            }
        }
        let given = Some((self.power.settings(doc), of.ask.clone()));
        let is_same = std::ptr::eq(of.board.as_ptr(), Arc::as_ptr(&doc.board)) && of.given == given;
        if is_same || self.moving.is_some() || self.copper_is_coming() || self.auto.is_busy() {
            return;
        }
        let design = self.drawing();
        let Some(board) = self.doc.as_ref().map(|d| d.board.clone()) else { return };
        let (send, running) = channel();
        let wake = self.wake.clone();
        let of = &mut self.exact;
        (of.board, of.running) = (Arc::downgrade(&board), Some(running));
        of.given = given.clone();
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            // Whoever changes the board next need not copy it.
            drop(board);
            let Some((settings, ask)) = given else { return };
            if send.send(Exacts::of(own, design.as_ref(), &settings, &ask)).is_ok() {
                wake();
            }
        });
    }

    pub(crate) fn show_exact(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_exact() {
            return;
        }
        self.dock(area);
        let mut own = std::mem::take(&mut self.exact);
        let pressed = self.doc.as_ref().and_then(|doc| own.show(&mut self.ui, area, doc));
        self.exact = own;
        match pressed {
            None => {}
            Some(Pressed::Close) => self.exact_or_not(),
            Some(Pressed::Part(part)) => self.go_to_warm(Target::Part(part)),
            Some(Pressed::Write(part, said)) => {
                let Some(doc) = &self.doc else { return };
                let all = doc.board.footprints.iter().filter(|f| f.reference() == part).map(|f| (f.node, said.clone())).collect();
                self.write_fields("Say what is measured", SENSOR, all, false);
            }
            Some(Pressed::Save) => {
                let name = self.doc.as_ref().and_then(|d| d.path.file_stem()).unwrap_or_default();
                let pin = self.exact.whole().map_or(String::new(), |r| format!(" {}", r.reads.replace('/', "-")));
                let name = format!("{}{pin}", name.to_string_lossy());
                self.requests.push(Request::NameExact(name));
            }
        }
    }

    /// Writes all about the one that is shown whole for a spreadsheet into the file that was chosen.
    pub(crate) fn save_exact(&mut self, mut file: PathBuf) {
        let Some(own) = self.exact.whole().filter(|_| !self.exact.is_busy()) else {
            return self.tell(say!("The numbers are being worked out. Save them in a moment"), true);
        };
        if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            file.as_mut_os_string().push(".csv");
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match ecad_save::write(&file, &own.csv) {
            Ok(()) => self.tell(say!("{name} is written"), false),
            Err(e) => self.tell(say!("{name} could not be written: {}", unwritten(&e)), true),
        }
    }
}

/// A name on the left and its value on the right.
fn pair(ui: &mut Ui, at: Area, y: &mut f32, name: impl Say, value: impl Say, color: Color) {
    let mut line = Area::new(at.x, *y, at.w, STEP);
    *y += STEP;
    let used = ui.text(line, Side::Right, value, text(theme::BODY, color));
    line.cut_right(used + GAP);
    ui.text(line, Side::Left, name, text(theme::BODY, theme::QUIET));
}

impl Page {
    fn show(&mut self, ui: &mut Ui, area: Area, doc: &Document) -> Option<Pressed> {
        let mut pressed = self.keys(ui);
        let mut rest = area;
        let note = if self.is_busy() { say!("Working…") } else { Said::default() };
        if ui.closable(rest.cut_top(theme::HEAD_ROW), Command::Exact.name(), note, "close how exactly it measures") {
            pressed = Some(Pressed::Close);
        }
        if self.whole().is_some() {
            let foot = rest.cut_bottom(theme::BUTTON + 2.0 * GAP).inset(14.0, GAP);
            if ui.side_button("save how exactly it measures", foot, say!("Save as a table")) {
                pressed = Some(Pressed::Save);
            }
        }
        let found = self.found.take();
        ui.scrolled("how exactly it measures", rest, |ui, at| {
            let inner = at.inset(14.0, 0.0);
            let mut y = at.y + GAP;
            let Some(found) = &found else {
                match &self.trouble {
                    Some(trouble) => says(ui, inner, &mut y, &crate::ages::capital(trouble), theme::QUIET),
                    None => says(ui, inner, &mut y, say!("Follows each input of a converter back to what comes in there, and adds up what every part on the way makes wrong."), theme::QUIET),
                }
                return y - at.y;
            };
            if found.all.is_empty() && found.open.is_empty() && found.same.is_empty() {
                says(ui, inner, &mut y, say!("Nothing on this board seems to measure. What is looked for: converters, and pins of processors with a sensor, a divider or an amplifier in front, or with a net called such as ADC or SENSE."), theme::QUIET);
                return y - at.y;
            }
            let (low, high) = self.ask.warm;
            self.field(ui, inner, &mut y, (say!("Around it"), "-20..60 °C"), Spot::Warm, &format!("{low}..{high} °C"), &mut pressed);
            self.field(ui, inner, &mut y, (say!("For"), "10 years"), Spot::Years, &format!("{} years", self.ask.years), &mut pressed);
            self.field(ui, inner, &mut y, (say!("Mean of"), "16 samples"), Spot::Mean, &format!("{}", self.ask.samples), &mut pressed);
            if !found.all.is_empty() {
                head(ui, at, &mut y, say!("What it measures"), Some(found.all.len()));
                for own in &found.all {
                    self.one(ui, at, &mut y, doc, own, &mut pressed);
                }
            }
            if !found.same.is_empty() {
                head(ui, at, &mut y, say!("Always the same number"), Some(found.same.len()));
                says(ui, inner, &mut y, &format!("{}.", found.same.join(", ")), theme::TEXT);
                says(ui, inner, &mut y, say!("What comes in there is a part of the supply that the converter goes by. A reference of its own tells them apart."), theme::QUIET);
            }
            if !found.open.is_empty() {
                head(ui, at, &mut y, say!("Not understood"), Some(found.open.len()));
                says(ui, inner, &mut y, &format!("{}.", found.open.join(", ")), theme::TEXT);
                says(ui, inner, &mut y, say!("Something on the way there is a part whose work isn’t known, so there is no number."), theme::QUIET);
            }
            y += GAP;
            says(ui, inner, &mut y, say!("997 of 1,000 boards are off by no more than that, if each part keeps its promise. Noise from tracks beside it isn’t in it."), theme::QUIET);
            y - at.y
        });
        self.found = found;
        pressed
    }

    /// Two lines: what is measured and how far it is off, and below who reads it and who is to blame.
    fn one(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, own: &Reading, pressed: &mut Option<Pressed>) {
        const HIGH: f32 = 42.0;
        let (inner, clicked) = row(ui, at, y, HIGH, ("measures", own.reads.as_str()));
        let mut is_open = self.picked.as_ref() == Some(&own.reads);
        if clicked {
            is_open = !is_open;
            self.picked = is_open.then(|| own.reads.clone());
            if let Some(part) = own.own.from.filter(|_| is_open) {
                *pressed = Some(Pressed::Part(part));
            }
        }
        let size = |v: f64| own.own.unit.text(v);
        let mut lines = inner.inset(0.0, 3.0);
        let mut top = lines.cut_top(STEP);
        ui.icon(top.cut_left(SIGN), if is_open { Icon::Below } else { Icon::After }, 14.0, theme::QUIET);
        lines.cut_left(SIGN);
        let used = ui.text(top, Side::Right, &format!("±{}", size(own.own.likely(When::Always))), text(theme::BODY, theme::TEXT));
        top.cut_right(used + GAP);
        ui.text(top, Side::Left, &crate::ages::capital(&own.what), text(theme::BODY, theme::TEXT).medium());
        let used = ui.text(lines, Side::Left, &own.reads, text(theme::SMALL, theme::QUIET));
        lines.cut_left(used + GAP);
        ui.text(lines, Side::Right, &own.first, text(theme::SMALL, theme::QUIET));
        if is_open {
            let inner = Area { x: at.x + 14.0 + SIGN, w: at.w - 28.0 - SIGN, ..at };
            self.whole_one(ui, inner, y, doc, own, pressed);
            *y += GAP;
        }
    }

    fn whole_one(&mut self, ui: &mut Ui, at: Area, y: &mut f32, doc: &Document, own: &Reading, pressed: &mut Option<Pressed>) {
        let it = &own.own;
        let size = |v: f64| it.unit.text(v);
        let off = |when: When| format!("±{}", size(it.likely(when)));
        let title = |ui: &mut Ui, y: &mut f32, words: Said| {
            *y += GAP;
            ui.text(Area::new(at.x, *y, at.w, theme::ROW), Side::Left, words, text(theme::SMALL, theme::QUIET).medium());
            *y += theme::ROW;
        };
        *y += 4.0;
        if let Some(plug) = &own.plug {
            let now = doc.board.footprints.iter().find(|f| f.reference() == plug).and_then(|f| f.field(SENSOR)).unwrap_or_default().to_owned();
            self.field(ui, at, y, (say!("Sensor at {plug}"), "ntc 10k 3950 1%"), Spot::Sensor(plug.clone()), &now, pressed);
        }
        pair(ui, at, y, say!("Looked at"), &size(it.at), theme::TEXT);
        pair(ui, at, y, say!("Measures"), say!("{} to {}", size(it.range.0), size(it.range.1)), theme::TEXT);
        pair(ui, at, y, say!("New, at 25 °C"), &off(When::New), theme::TEXT);
        pair(ui, at, y, say!("Set right at two points"), &off(When::Set), theme::TEXT);
        if it.noise() > 0.0 {
            pair(ui, at, y, say!("Noise, rms"), &size(it.noise()), theme::TEXT);
        }
        if let Some(step) = it.step {
            pair(ui, at, y, say!("One step"), &size(step), theme::TEXT);
        }
        title(ui, y, say!("What it is off by"));
        let mut all: Vec<usize> = (0..it.causes.len()).collect();
        all.sort_by(|a, b| it.causes[*b].size(When::Always).total_cmp(&it.causes[*a].size(When::Always)));
        let most = all.first().map_or(1.0, |k| it.causes[*k].size(When::Always)).max(f64::MIN_POSITIVE);
        for &k in all.iter().take(FEW).filter(|k| it.causes[**k].size(When::Always) > LEAST * most) {
            let cause = &it.causes[k];
            let now = cause.size(When::Always);
            let (line, clicked) = row(ui, at, y, 2.0 * STEP + 6.0, ("cause", own.reads.as_str(), k));
            if let Some(part) = cause.part.filter(|_| clicked) {
                *pressed = Some(Pressed::Part(part));
            }
            let mut line = Area { x: at.x, w: at.w, ..line };
            let mut top = line.cut_top(STEP);
            let used = ui.text(top, Side::Right, &size(now), text(theme::BODY, theme::TEXT));
            top.cut_right(used + GAP);
            ui.text(top, Side::Left, &crate::ages::capital(&own.blames[k]), text(theme::BODY, theme::TEXT));
            ui.text(line.cut_top(STEP), Side::Left, &cause.told, text(theme::SMALL, theme::QUIET));
            let full = Area::new(at.x, *y - 5.0, at.w, 2.0);
            ui.fill(full, 1.0, theme::PRESSED);
            ui.fill(Area { w: full.w * (now / most) as f32, ..full }, 1.0, theme::QUIET);
        }
        if !own.better.is_empty() {
            title(ui, y, say!("What a better part brings"));
            for (words, after) in &own.better {
                let mut line = Area::new(at.x, *y, at.w, 1e4);
                let used = ui.text(Area { h: STEP, ..line }, Side::Right, &format!("±{}", size(*after)), text(theme::BODY, theme::TEXT));
                line.cut_right(used + GAP);
                *y += ui.paragraph(line, words, STEP, text(theme::BODY, theme::QUIET)) + 4.0;
            }
        }
        if let Some(formula) = &own.formula {
            title(ui, y, say!("In the program"));
            says(ui, at, y, formula, theme::TEXT);
        }
        for (part, what, key) in &own.lacks {
            let words = if key.is_empty() { say!("Not known of {part}, so not counted: {what}.") } else { say!("Not known of {part}, so not counted: {what}. Write it into its field Figures, as {key}.") };
            says(ui, at, y, words, theme::WARNING);
        }
        if !own.unread.is_empty() {
            says(ui, at, y, say!("What these do to it isn’t followed: {}.", own.unread.join(", ")), theme::QUIET);
        }
        if !own.remembered.is_empty() {
            says(ui, at, y, say!("The figures of {} are not compared with a data sheet yet. Look them up before you rely on this.", own.remembered.join(", ")), theme::QUIET);
        }
    }

    /// A line with a name and something that can be typed over. An example stands in it while it is empty.
    #[allow(clippy::too_many_arguments)]
    fn field(&mut self, ui: &mut Ui, at: Area, y: &mut f32, (label, example): (Said, &str), spot: Spot, value: &str, pressed: &mut Option<Pressed>) {
        let mut line = Area::new(at.x, *y, at.w, theme::BUTTON);
        *y += theme::BUTTON + 4.0;
        ui.text(line.cut_left(LABEL), Side::Left, label, text(theme::BODY, theme::TEXT));
        let name = match &spot {
            Spot::Warm => "warm",
            Spot::Years => "years",
            Spot::Mean => "mean",
            Spot::Sensor(part) => part.as_str(),
        };
        let r = ui.sense(id(("exact field", name)), line);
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
        let shown = wrong.as_deref().unwrap_or(value).to_owned();
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            if line.text().is_empty() {
                ui.text(inner, Side::Left, say!("such as {example}"), text(theme::BODY, theme::FAINT));
            }
            ui.typed(id(("exact typed", name)), inner, line, 20.0, style);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                *pressed = self.settle(false).or(pressed.take());
            }
        } else {
            match shown.is_empty() {
                true => ui.text(inner, Side::Left, say!("such as {example}"), text(theme::BODY, theme::FAINT)),
                false => ui.text(inner, Side::Left, &shown, style),
            };
            if r.clicked {
                *pressed = self.settle(false).or(pressed.take());
                self.typing = Some((spot, Line::new(shown)));
            }
        }
        if wrong.is_some() {
            says(ui, Area { x: line.x, w: line.w, ..at }, y, say!("This can’t be read. Write it like {example}."), theme::WARNING);
        }
    }
}
