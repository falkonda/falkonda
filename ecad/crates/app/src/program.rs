//! The first program for a board: what each pin of the processor does, what can't work, and the files in the language
//! of one's choice. The engine is `ecad-starter`.

use crate::app::{App, Command, Request};
use crate::document::Target;
use crate::input::Key;
use crate::pages::Owner;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_say::{Said, say};
use ecad_schematic::Nets;
use ecad_starter::files::{Came, Language, folder, steps, write};
use ecad_starter::{Job, Plan, brains, plan};
use std::path::PathBuf;
use std::sync::{Arc, Weak};

/// The column with the languages.
const SIDE: f32 = 360.0;
const LINE: f32 = 18.0;
const NAME: f32 = 138.0;
const PIN: f32 = 62.0;

/// The processors of a schematic, kept until its nets change.
#[derive(Default)]
pub(crate) struct Brains(std::cell::RefCell<(Weak<Nets>, Vec<String>)>);

/// The page.
pub struct Program {
    all: Vec<String>,
    /// The name of the design and the file of its first sheet.
    name: String,
    top: PathBuf,
    plan: Result<Plan, String>,
    language: Language,
    /// What became of the files, in this language.
    written: Option<(Language, Vec<(PathBuf, Came)>)>,
    wrong: Option<Said>,
}

impl Program {
    fn folder(&self) -> PathBuf {
        let chip = self.plan.as_ref().map_or("", |p| p.brain.reference.as_str());
        folder(&self.top, &self.all, chip).join(self.language.folder())
    }

    fn write(&mut self) {
        let Ok(plan) = &self.plan else { return };
        let chip = plan.brain.reference.as_str();
        match write(&folder(&self.top, &self.all, chip), plan, &self.name, self.language) {
            Ok(done) => (self.written, self.wrong) = (Some((self.language, done)), None),
            Err(e) => self.wrong = Some(say!("The files could not be written: {e}")),
        }
    }
}

impl App {
    /// The processors in the schematic for which a program can be written.
    pub(crate) fn brains(&self) -> Vec<String> {
        let Some(pages) = self.halves().find_map(|d| d.pages.as_ref()) else { return Vec::new() };
        let mut kept = self.brains.0.borrow_mut();
        if !std::ptr::eq(kept.0.as_ptr(), Arc::as_ptr(&pages.nets)) {
            *kept = (Arc::downgrade(&pages.nets), brains(&pages.design, &pages.nets));
        }
        kept.1.clone()
    }

    /// The processor that is selected, in the schematic or on the board.
    pub(crate) fn picked_brain(&self) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let [Target::Part(p)] = doc.selection[..] else { return None };
        let name = match &doc.pages {
            None => doc.board.footprints.get(p as usize)?.reference().to_owned(),
            Some(pages) => match pages.owner(p) {
                Owner::Symbol(k) => pages.design.parts.get(k as usize)?.reference.clone(),
                _ => return None,
            },
        };
        self.brains().contains(&name).then_some(name)
    }

    pub(crate) fn open_program(&mut self) {
        let all = self.brains();
        let Some(chip) = self.picked_brain().or(all.first().cloned()) else {
            return self.tell(say!("There is no processor in the schematic that the app can write a program for. It knows STM32, RP2040, RP2350, ESP32, nRF52 and ATmega328"), false);
        };
        let Some(doc) = self.halves().find(|d| d.is_schematic()) else { return };
        let Some(pages) = &doc.pages else { return };
        let top = pages.design.pages[pages.design.sheets[0].page].0.clone();
        let name = top.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let plan = plan(&pages.design, &pages.nets, &chip);
        // What was chosen before is most likely wanted again.
        let whole = folder(&top, &all, &chip);
        let language = Language::ALL.into_iter().find(|l| whole.join(l.folder()).is_dir());
        let can = |l: &Language| plan.as_ref().is_ok_and(|p| l.refuses(p).is_none());
        let language = language.filter(can).unwrap_or(Language::Arduino);
        self.palette = None;
        self.program = Some(Program { all, name, top, plan, language, written: None, wrong: None });
    }

    /// What the page shows, for tests.
    pub fn program(&self) -> Option<&Plan> {
        self.program.as_ref()?.plan.as_ref().ok()
    }

    pub(crate) fn show_program(&mut self, window: Area) {
        let Some(mut page) = self.program.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut go, mut close, mut turn) = (false, false, 0);
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter => go = true,
                Key::Escape => close = true,
                Key::Down => turn = 1,
                Key::Up => turn = Language::ALL.len() - 1,
                _ => {}
            }
        }
        let (w, h) = (980.0f32.min(window.w - 24.0), 640.0f32.min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let quiet = text(theme::BODY, theme::QUIET);
        let mut top = rest.cut_top(26.0);
        if page.all.len() > 1 {
            let chips: Vec<(Said, usize)> = page.all.iter().enumerate().map(|(k, n)| (Said::name(n.clone()), k)).collect();
            let now = page.plan.as_ref().ok().and_then(|p| page.all.iter().position(|n| *n == p.brain.reference));
            let place = top.cut_right((64.0 * chips.len() as f32).min(top.w * 0.5));
            if let Some(k) = self.ui.one_of("program for", place, &chips, now.unwrap_or(usize::MAX))
                && let Some(pages) = self.halves().find_map(|d| d.pages.as_ref())
            {
                page.plan = plan(&pages.design, &pages.nets, &page.all[k]);
                page.written = None;
            }
        }
        self.ui.text(top, Side::Left, Command::Program.name(), text(theme::TITLE, theme::TEXT).semibold());
        let words = match &page.plan {
            Ok(p) => say!("The first program for {} ({}): its pins by their names in the schematic, and a loop that tries each part once", p.brain.reference, p.brain.name),
            Err(why) => Said::known(why.clone()),
        };
        self.ui.text(rest.cut_top(22.0), Side::Left, words, quiet);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(30.0);
        rest.cut_bottom(14.0);

        let mut is_ready = false;
        if let Ok(plan) = &page.plan {
            if turn > 0 {
                let can: Vec<Language> = Language::ALL.into_iter().filter(|l| l.refuses(plan).is_none()).collect();
                let now = can.iter().position(|l| *l == page.language).unwrap_or(0);
                // Up is a whole round less one.
                let turn = if turn == 1 { 1 } else { can.len().saturating_sub(1) };
                page.language = can.get((now + turn) % can.len().max(1)).copied().unwrap_or(page.language);
            }
            let mut side = rest.cut_right(SIDE.min(rest.w * 0.55));
            rest.cut_right(24.0);
            pins(&mut self.ui, rest, plan);
            if let Some(l) = languages(&mut self.ui, &mut side, plan, page.language) {
                page.language = l;
            }
            side.cut_top(12.0);
            let done = page.written.as_ref().filter(|w| w.0 == page.language).map(|w| &w.1[..]);
            what_next(&mut self.ui, side, plan, &page.name, page.language, done);
            is_ready = page.language.refuses(plan).is_none();
        }

        let is_done = page.written.as_ref().is_some_and(|w| w.0 == page.language);
        let has_board = self.halves().any(|d| !d.is_schematic() && !d.board.footprints.is_empty());
        let mut run = false;
        if is_done {
            close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0)) || go;
            foot.cut_right(8.0);
            if self.ui.side_button("Show the folder", foot.cut_right(120.0), say!("Show the folder")) {
                self.requests.push(Request::Show(page.folder()));
            }
            foot.cut_right(8.0);
            // The others have to be built first.
            if has_board && page.language == Language::MicroPython {
                run = self.ui.side_button("try the program", foot.cut_right(190.0), say!("Try it on the simulated board"));
                foot.cut_right(8.0);
            }
        } else {
            if is_ready {
                let is_there = page.folder().is_dir();
                let label = if is_there { say!("Bring the pins up to date") } else { say!("Write the program") };
                if self.ui.main_button(label, foot.cut_right(190.0)) || go {
                    page.write();
                }
                foot.cut_right(8.0);
            }
            close |= self.ui.side_button("Cancel", foot.cut_right(90.0), say!("Close"));
        }
        foot.cut_right(12.0);
        let small = text(theme::SMALL, theme::QUIET);
        match &page.wrong {
            Some(words) => _ = self.ui.text(foot, Side::Left, words, text(theme::SMALL, theme::ERROR)),
            None if is_ready => {
                let place = page.folder();
                let near = page.top.parent().and_then(|p| place.strip_prefix(p).ok()).unwrap_or(&place).display().to_string();
                let words = if is_done { say!("It is in {near}, beside the schematic") } else { say!("It goes to {near}, beside the schematic") };
                self.ui.text(foot, Side::Left, words, small);
            }
            None => {}
        }
        if run {
            return self.run(Command::Live);
        }
        if !close {
            self.program = Some(page);
        }
    }
}

/// What a pin does.
fn does(job: &Job) -> Said {
    match job {
        Job::Light { .. } => say!("lamp"),
        Job::Button { .. } => say!("button"),
        Job::Output { .. } => say!("output"),
        Job::Input { .. } => say!("input"),
        Job::Voltage { .. } => say!("voltage"),
        Job::Pixels { count, .. } => say!("{count} colour lamp|{count} colour lamps"),
        Job::Line => say!("bus"),
        Job::Free => say!("free"),
    }
}

/// What was read from the schematic. What can't work stands first.
fn pins(ui: &mut Ui, area: Area, plan: &Plan) {
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    ui.scrolled("program pins", area, |ui, at| {
        let mut rest = Area { h: 1e6, w: at.w - 10.0, ..at };
        if !plan.troubles.is_empty() {
            ui.text(rest.cut_top(22.0), Side::Left, say!("Left out, as it can\u{2019}t work so"), text(theme::BODY, theme::WARNING).semibold());
            for t in &plan.troubles {
                let words = say!("{}: {}", t.at, t.text);
                let used = ui.paragraph(Area { h: 6.0 * LINE, ..rest }, words, LINE, body);
                rest.cut_top(used + 6.0);
            }
            rest.cut_top(10.0);
        }
        for u in &plan.uses {
            let mut row = rest.cut_top(LINE);
            ui.text(row.cut_left(NAME), Side::Left, Said::name(u.name.clone()), body.medium());
            ui.text(row.cut_left(PIN), Side::Left, Said::name(plan.brain.call(u.pin)), body);
            ui.text(row, Side::Left, does(&u.job), body);
            let mut row = rest.cut_top(LINE + 4.0);
            row.cut_left(NAME);
            ui.text(row, Side::Left, Said::known(u.to.clone()), small);
        }
        if !plan.devices.is_empty() {
            rest.cut_top(8.0);
            ui.text(rest.cut_top(22.0), Side::Left, say!("Chips on its buses"), body.semibold());
            for d in &plan.devices {
                let mut row = rest.cut_top(LINE + 2.0);
                let address = match d.address {
                    Some(a) => say!("address {}", format!("0x{a:02X}")),
                    None => say!("chosen by its own pin"),
                };
                let used = ui.text(row, Side::Right, address, small);
                row.cut_right(used + 10.0);
                ui.text(row, Side::Left, Said::name(format!("{}  {}", d.reference, d.value)), body);
            }
        }
        rest.y - at.y
    });
}

/// The languages, each with whom it is for or why it can't be had. Gives the one that was clicked.
fn languages(ui: &mut Ui, side: &mut Area, plan: &Plan, now: Language) -> Option<Language> {
    let mut chosen = None;
    for l in Language::ALL {
        let why_not = l.refuses(plan);
        let row = side.cut_top(44.0);
        let is_on = l == now && why_not.is_none();
        if why_not.is_none() {
            let r = ui.sense(id(("language", l.name())), row);
            if is_on || r.hovered {
                ui.fill(row, theme::SMALL_RADIUS, if is_on { theme::PRESSED } else { theme::HOVER });
            }
            if r.clicked {
                chosen = Some(l);
            }
        }
        let mut inner = row.inset(10.0, 4.0);
        let style = text(theme::BODY, if why_not.is_none() { theme::TEXT } else { theme::FAINT });
        ui.text(inner.cut_top(18.0), Side::Left, Said::name(l.name()), if is_on { style.semibold() } else { style.medium() });
        let about = match l {
            _ if why_not.is_some() => Said::known(why_not.unwrap_or_default()),
            Language::Arduino => say!("The easiest to begin with. Most parts have a library"),
            Language::MicroPython => say!("Python on the board, without building anything"),
            Language::Rust => say!("Fast, and the compiler finds many mistakes"),
            Language::Zephyr => say!("The pins and parts, for a program of your own"),
        };
        ui.text(inner, Side::Left, about, text(theme::SMALL, theme::QUIET));
    }
    chosen
}

/// The files with what became of them, and how to get the program onto the board.
fn what_next(ui: &mut Ui, area: Area, plan: &Plan, name: &str, language: Language, done: Option<&[(PathBuf, Came)]>) {
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    ui.fill(Area { h: 1.0, ..area }, 0.0, theme::PANEL_EDGE);
    let mut area = area;
    area.cut_top(12.0);
    ui.scrolled("program steps", area, |ui, at| {
        let mut rest = Area { h: 1e6, w: at.w - 10.0, ..at };
        let Some(done) = done else {
            let words = say!("What you write into the program stays. When the schematic changes, only the file with the pins is made anew.");
            return ui.paragraph(Area { h: 4.0 * LINE, ..rest }, words, LINE, text(theme::BODY, theme::QUIET));
        };
        for (path, came) in done {
            let mut row = rest.cut_top(LINE);
            let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (words, style) = match came {
                Came::New => (say!("new"), small),
                Came::Renewed => (say!("made anew"), small),
                Came::Same => (say!("as it was"), small),
                Came::Kept => (say!("yours, left alone"), small),
                Came::Old => (say!("yours, may no longer fit"), text(theme::SMALL, theme::WARNING)),
                Came::Aside(old) => {
                    let old = old.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    (say!("made anew, yours is now {old}"), text(theme::SMALL, theme::WARNING))
                }
            };
            let used = ui.text(row, Side::Right, words, style);
            row.cut_right(used + 10.0);
            ui.text(row, Side::Left, Said::name(file), body);
        }
        rest.cut_top(10.0);
        let mut all: Vec<Said> = steps(plan, name, language).into_iter().map(|s| Said::known(s.replace('`', ""))).collect();
        if matches!(language, Language::Arduino | Language::Rust) {
            all.push(say!("Once it is built, the running board (F11) takes it by itself."));
        }
        for (k, step) in all.into_iter().enumerate() {
            let mut row = rest;
            ui.text(Area { h: LINE, ..row.cut_left(18.0) }, Side::Left, Said::name(format!("{}.", k + 1)), small);
            let used = ui.paragraph(Area { h: 8.0 * LINE, ..row }, step, LINE, body);
            rest.cut_top(used + 5.0);
        }
        rest.y - at.y
    });
}
