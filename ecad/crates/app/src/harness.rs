//! Harnesses: many lines under one name. Made here, then written on a bus like any other name.

use crate::app::{App, Command};
use crate::drawing::Tool;
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_project::BusAlias;
use ecad_say::{Said, say};
use ecad_schematic::{Design, members_shown};

const ROW: f32 = 40.0;
const NAME: f32 = 130.0;

/// The name and the lines of each, as they stand in the fields. The last one is empty and waits for a new one.
pub(crate) struct Harnesses {
    rows: Vec<[String; 2]>,
    typing: Option<(usize, usize, Line)>,
    why: Option<Said>,
}

impl Harnesses {
    pub(crate) fn line(&mut self) -> Option<&mut Line> {
        self.typing.as_mut().map(|t| &mut t.2)
    }

    pub(crate) fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    fn settle(&mut self) {
        if let Some((row, field, line)) = self.typing.take() {
            line.text().trim().clone_into(&mut self.rows[row][field]);
            self.why = None;
        }
        if self.rows.last().is_none_or(|r| r.iter().any(|t| !t.is_empty())) {
            self.rows.push(Default::default());
        }
    }

    fn begin(&mut self, row: usize, field: usize) {
        self.settle();
        let row = row.min(self.rows.len() - 1);
        self.typing = Some((row, field, Line::new(self.rows[row][field].clone())));
    }

    fn read(&self, design: &Design) -> Result<Vec<BusAlias>, String> {
        let rows: Vec<&[String; 2]> = self.rows.iter().filter(|r| r.iter().any(|t| !t.is_empty())).collect();
        let named = |r: &&[String; 2]| BusAlias { name: r[0].clone(), members: r[1].split(' ').map(str::to_owned).collect() };
        // Each may have one in it that stands further down.
        let mut all: Vec<BusAlias> = rows.iter().map(named).collect();
        for (i, r) in rows.iter().enumerate() {
            if rows[..i].iter().any(|o| o[0] == r[0]) {
                return Err(format!("There are two harnesses called {}", r[0]));
            }
            all[i] = design.read_harness(&r[0], &r[1], &all)?;
        }
        for (i, r) in rows.iter().enumerate() {
            all[i] = design.read_harness(&r[0], &r[1], &all)?;
        }
        Ok(all)
    }

    /// Gives whether the window closes, and whether what is there is taken.
    fn hear(&mut self, ui: &mut Ui) -> (bool, bool) {
        let typed = std::mem::take(&mut ui.input.text);
        if let Some(line) = self.line().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let (mut close, mut go) = (false, false);
        for key in std::mem::take(&mut ui.input.keys) {
            let at = self.typing.as_ref().map(|t| (t.0, t.1));
            match (key, at) {
                (Key::Escape, Some(_)) => self.typing = None,
                (Key::Escape, None) => close = true,
                (Key::Enter, None) => go = true,
                (Key::Enter | Key::Tab, Some((row, 0))) => self.begin(row, 1),
                (Key::Tab, Some((row, _))) => self.begin(row + 1, 0),
                (Key::Enter, Some(_)) => self.settle(),
                (key, Some(_)) => {
                    let mods = ui.input.mods;
                    self.line().map(|l| l.key(key, mods));
                }
                _ => {}
            }
        }
        (close, go)
    }

    fn field(&mut self, ui: &mut Ui, area: Area, row: usize, field: usize) {
        let name = format!("harness {} {row}", ["name", "lines"][field]);
        let r = ui.sense(id(&name), area);
        let is_now = self.typing.as_ref().is_some_and(|t| (t.0, t.1) == (row, field));
        ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, if is_now { ui.light } else { theme::CONTROL });
        let inner = area.inset(10.0, 0.0);
        if let Some((.., line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("harness typed", row, field)), inner, line, 20.0, text(theme::BODY, theme::TEXT));
            if ui.input.pressed.is_some() && !r.hovered {
                self.settle();
            }
            return;
        }
        let hints = [say!("Name"), say!("What is in it: SCL SDA D[7..0]")];
        match self.rows[row][field].as_str() {
            "" => ui.text(inner, Side::Left, &hints[field], text(theme::BODY, theme::QUIET)),
            words => ui.text(inner, Side::Left, words, text(theme::BODY, theme::TEXT)),
        };
        if r.clicked {
            self.begin(row, field);
        }
    }
}

impl App {
    pub(crate) fn open_harnesses(&mut self) {
        if self.refuses() {
            return;
        }
        self.settle();
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        let rows = pages.design.harnesses().iter().map(|a| [a.name.clone(), members_shown(a)]).collect();
        let mut all = Harnesses { rows, typing: None, why: None };
        all.settle();
        if all.rows.len() == 1 {
            all.begin(0, 0);
        }
        self.palette = None;
        self.harnesses = Some(all);
    }

    /// Says whether all of them could be kept.
    fn take_harnesses(&mut self, page: &mut Harnesses) -> bool {
        page.settle();
        let Some(doc) = &mut self.doc else { return true };
        let Some(pages) = &doc.pages else { return true };
        let all = match page.read(&pages.design) {
            Ok(all) => all,
            Err(why) => {
                page.why = Some(why.into());
                return false;
            }
        };
        let mut design = pages.design.clone();
        design.set_harnesses(all);
        if design.harnesses() == pages.design.harnesses() {
            return true;
        }
        if let Err(e) = design.save_harnesses() {
            page.why = Some(say!("The project file could not be written: {}", crate::unread::unwritten(&e)));
            return false;
        }
        doc.take_design(design, &[]);
        self.behind = true;
        self.changed.all();
        true
    }

    pub(crate) fn show_harnesses(&mut self, window: Area) {
        let Some(mut page) = self.harnesses.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut close, mut go) = page.hear(&mut self.ui);
        let w = 640.0f32.min(window.w - 24.0);
        let list = (page.rows.len() as f32 * ROW).min((window.h - 260.0).max(ROW));
        let h = 36.0 + 28.0 + 46.0 + list + 14.0 + 20.0 + 14.0 + 34.0;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(28.0), Side::Left, ecad_say::Word(Command::Harnesses.name()), head);
        let words = say!("Many lines under one name. One bus then carries them from sheet to sheet, also other harnesses in it. LEFT{{MOTOR}} and RIGHT{{MOTOR}} are two of the same.");
        self.ui.paragraph(rest.cut_top(46.0), &words, 18.0, text(theme::SMALL, theme::QUIET));
        let (mut gone, mut put) = (None, None);
        let place = rest.cut_top(list);
        self.ui.scrolled("harnesses", place, |ui, at| {
            let mut all = Area { w: at.w - 8.0, ..at };
            for i in 0..page.rows.len() {
                let mut row = all.cut_top(ROW).inset(0.0, 4.0);
                let is_last = i + 1 == page.rows.len();
                let bin = row.cut_right(30.0);
                if !is_last && ui.icon_button(&format!("remove harness {i}"), bin, Icon::Delete, false) {
                    gone = Some(i);
                }
                row.cut_right(6.0);
                let button = row.cut_right(104.0);
                if !is_last && ui.side_button(&format!("put harness {i}"), button, say!("Put on a bus")) {
                    put = Some(i);
                }
                row.cut_right(8.0);
                page.field(ui, row.cut_left(NAME), i, 0);
                row.cut_left(8.0);
                page.field(ui, row, i, 1);
            }
            ROW * page.rows.len() as f32
        });
        rest.cut_top(14.0);
        let line = rest.cut_top(20.0);
        if let Some(why) = &page.why {
            self.ui.text(line, Side::Left, why, text(theme::BODY, theme::WARNING));
        }
        rest.cut_top(14.0);
        let mut row = rest.cut_top(34.0);
        go |= self.ui.main_button(say!("Done"), row.cut_right(90.0));
        row.cut_right(8.0);
        let place = row.cut_right(90.0);
        self.ui.frame(place, theme::SMALL_RADIUS, Color::CLEAR, theme::PANEL_EDGE);
        close |= self.ui.button("Cancel", place, say!("Cancel"), false);
        if let Some(i) = gone {
            page.settle();
            page.rows.remove(i);
        }
        let name = put.map(|i| format!("{{{}}}", page.rows[i][0]));
        if (go || name.is_some()) && self.take_harnesses(&mut page) {
            if let Some(name) = name {
                self.take_tool(Tool::Label);
                self.habits.exactly = Some(name);
                self.tell(say!("Click on a bus to write the name there. Draw one first with B if there is none"), false);
            }
            return;
        }
        if !close {
            self.harnesses = Some(page);
        }
    }
}
