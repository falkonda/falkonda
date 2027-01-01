//! A new board from a list: one ticks what it shall have, or types it, and gets a project whose schematic is finished. The
//! same window goes on to the finished board, if one wants that.

use ecad_say::{Said, say};
use crate::app::{App, Command};
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, id, text};
use ecad_blocks::list::{CHOICES, Choice, Group, List, Plan, Planner, read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const WIDE: f32 = 900.0;
/// What comes of it, on the right.
const RESULT: f32 = 252.0;
const FIELD: f32 = 32.0;
const ROW: f32 = 24.0;
const HEAD: f32 = 28.0;
const LINE: f32 = 18.0;
/// What stands there at first, so that one sees at once how it works.
const EXAMPLE: &str = "ESP32, USB-C, battery with charger, temperature, small display, two buttons";
/// What batteries of such boards usually hold, in mAh.
const CELLS: [f64; 9] = [100.0, 250.0, 400.0, 500.0, 1000.0, 1500.0, 2000.0, 3000.0, 5000.0];

/// Designs that open in a tab of their own, where another app goes on to the finished board.
static ELSEWHERE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(crate) struct Listed {
    asked: Line,
    name: Line,
    /// Letters go to the name.
    names: bool,
    /// Whether the name is one that a person typed.
    is_named: bool,
    list: List,
    planner: Planner,
    /// With what comes along by itself, and what was said about that.
    full: Result<(List, Vec<String>, Plan), String>,
}

impl Listed {
    fn new() -> Listed {
        let mut asked = Line::default();
        asked.insert(EXAMPLE);
        // The first letter takes the place of the example.
        asked.put(0, false);
        asked.put(EXAMPLE.len(), true);
        let mut new = Listed {
            asked,
            name: Line::default(),
            names: false,
            is_named: false,
            list: List::default(),
            planner: Planner::default(),
            full: Err(String::new()),
        };
        new.typed();
        new
    }

    pub fn line(&mut self) -> &mut Line {
        if self.names { &mut self.name } else { &mut self.asked }
    }

    fn typed(&mut self) {
        match read(self.asked.text()) {
            Ok(list) => {
                self.list = list;
                self.work_out();
            }
            Err(why) => self.full = Err(why),
        }
    }

    fn ticked(&mut self) {
        self.asked = Line::new(self.list.text());
        self.work_out();
    }

    fn work_out(&mut self) {
        let mut list = self.list.clone();
        let full = list.complete().and_then(|said| {
            let plan = self.planner.plan(&list).map_err(|e| e.to_string().trim_start_matches("list: ").to_owned())?;
            Ok((said, plan))
        });
        self.full = full.map(|(said, plan)| (list, said, plan));
        if let (Ok((_, _, plan)), false) = (&self.full, self.is_named) {
            self.name = Line::new(format!("{} board", plan.processor));
        }
    }

    /// Where it goes: a folder of this name, or the next free one like it.
    fn place(&self, home: &Path) -> Option<PathBuf> {
        let name: String = self.name.text().trim().chars().filter(|c| !r#"/\:*?"<>|"#.contains(*c)).collect();
        let name = name.trim_matches('.').trim();
        if name.is_empty() {
            return None;
        }
        let mut all = std::iter::once(name.to_owned()).chain((2..1000).map(|n| format!("{name} {n}")));
        all.find(|n| !home.join(n).exists()).map(|n| home.join(n))
    }
}

impl App {
    pub(crate) fn open_listed(&mut self) {
        self.palette = None;
        self.listed = Some(Listed::new());
        self.hover(None);
    }

    /// The blocks that the open list becomes, by their titles. Empty if it can not be, or if none is open.
    pub fn listed_blocks(&self) -> Vec<String> {
        let full = self.listed.as_ref().and_then(|l| l.full.as_ref().ok());
        full.map_or(Vec::new(), |(_, _, plan)| plan.blocks.iter().map(|b| b.0.clone()).collect())
    }

    /// Why it can not be.
    pub fn no_list(&self) -> Option<&str> {
        self.listed.as_ref()?.full.as_ref().err().map(String::as_str)
    }

    /// Goes on to the finished board as soon as the new project is open.
    pub(crate) fn follow_listed(&mut self) {
        let is_open = |p: &PathBuf| self.doc.as_ref().is_some_and(|d| d.path.with_extension("") == p.with_extension(""));
        if let (Ok(mut all), None) = (ELSEWHERE.lock(), &self.goes_on)
            && let Some(i) = all.iter().position(is_open)
        {
            self.goes_on = Some(all.swap_remove(i));
        }
        if self.goes_on.as_ref().is_some_and(is_open) && !self.is_loading() && !self.is_loading_other() && !self.is_at_start() {
            self.goes_on = None;
            self.run(Command::Whole);
        }
    }

    pub(crate) fn show_listed(&mut self, window: Area) {
        self.follow_listed();
        let Some(mut l) = self.listed.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.35));
        let before = (l.asked.text().to_owned(), l.name.text().to_owned());
        let typed = std::mem::take(&mut self.ui.input.text);
        // Nothing typed would still take away what is marked.
        if !typed.is_empty() {
            l.line().insert(&typed);
        }
        let (mut go, mut whole, mut close) = (false, false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Escape => close = true,
                // As the main button does.
                Key::Enter => whole = true,
                Key::Tab => l.names = !l.names,
                key => drop(l.line().key(key, mods)),
            }
        }
        if l.asked.text() != before.0 {
            l.typed();
        }
        if l.name.text() != before.1 && l.names {
            l.is_named = true;
        }

        let w = WIDE.min(window.w - 24.0);
        let has_result = w > 760.0;
        let columns = [&Group::ALL[..3], &Group::ALL[3..]];
        let tall = |groups: &[Group]| groups.iter().map(|g| HEAD + 8.0 + ROW * of(*g).count() as f32).sum::<f32>() + ROW;
        let list_height = tall(columns[0]).max(tall(columns[1]));
        let fixed = 18.0 + 24.0 + 20.0 + 10.0 + FIELD + 12.0 + 44.0 + 12.0 + FIELD + 18.0;
        let h = (fixed + list_height).min(window.h - 16.0);
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = Area { y: area.y + 18.0, h: h - 36.0, ..area }.inset(22.0, 0.0);
        self.ui.text(rest.cut_top(24.0), Side::Left, say!("New board from a list"), text(theme::TITLE, theme::TEXT).semibold());
        let quiet = text(theme::SMALL, theme::QUIET);
        let says = say!("Tick what it shall have, or write it down. The circuit is drawn for you, from blocks that were checked.");
        self.ui.text(rest.cut_top(20.0), Side::Left, says, quiet);
        rest.cut_top(10.0);
        let place = rest.cut_top(FIELD);
        if self.typed_line("list asked", place, &mut l.asked, !l.names) {
            l.names = false;
        }
        rest.cut_top(12.0);

        let foot = rest.cut_bottom(FIELD);
        rest.cut_bottom(12.0);
        let words = rest.cut_bottom(44.0);
        if has_result {
            let mut side = rest.cut_right(RESULT);
            side.cut_left(18.0);
            self.listed_result(&l, side);
        }
        let mut hint = None;
        let mut changed = false;
        let wide = (rest.w - 24.0) / 2.0;
        self.ui.begin_list("list choices", rest, rest.y);
        let mut offset = 0.0;
        self.ui.scrolled("list choices scroll", rest, |_, at| {
            offset = at.y - rest.y;
            list_height
        });
        for (i, groups) in columns.iter().enumerate() {
            let mut column = Area::new(rest.x + i as f32 * (wide + 24.0), rest.y + offset, wide - 6.0, 1e4);
            for g in *groups {
                self.ui.text(column.cut_top(HEAD), Side::Left, g.title(), text(theme::SMALL, theme::QUIET).semibold());
                for c in of(*g) {
                    let row = column.cut_top(ROW);
                    changed |= self.choice(&mut l.list, c, row);
                    if self.ui.hovers(row) {
                        hint = Some(c);
                    }
                    if c.key == "battery" && l.list.has("battery") {
                        let mut row = column.cut_top(ROW);
                        row.cut_left(26.0);
                        let now = CELLS.iter().position(|v| *v >= l.list.cell).unwrap_or(CELLS.len() - 1);
                        let label = say!("{} mAh", l.list.cell);
                        self.ui.text(row, Side::Left, say!("It holds"), quiet);
                        if let Some(up) = self.how_many("battery holds", row, label, now > 0, now + 1 < CELLS.len()) {
                            l.list.cell = CELLS[if up { now + 1 } else { now - 1 }];
                            changed = true;
                        }
                    }
                }
                column.cut_top(8.0);
            }
        }
        self.ui.end_list();
        if changed {
            l.names = false;
            l.ticked();
        }
        if let Some(name) = self.listed_words(&l, hint, words) {
            // It has enough pins, so this can't fail.
            let _ = l.list.set(name, 1);
            l.ticked();
        }

        let mut foot = foot;
        let home = self.home.clone();
        let place = home.as_ref().and_then(|h| l.place(h));
        let can = l.full.is_ok() && place.is_some();
        if can {
            whole |= self.ui.main_button(say!("Make the board"), foot.cut_right(132.0));
            foot.cut_right(8.0);
            go |= self.ui.side_button("only the schematic", foot.cut_right(148.0), say!("Only the schematic"));
            foot.cut_right(8.0);
        }
        close |= self.ui.side_button("Close list", foot.cut_right(72.0), say!("Close"));
        foot.cut_right(16.0);
        self.ui.text(foot.cut_left(44.0), Side::Left, say!("Name"), quiet);
        if self.typed_line("list name", foot.cut_left(foot.w.min(230.0)), &mut l.name, l.names) {
            l.names = true;
        }
        if home.is_none() {
            foot.cut_left(10.0);
            self.ui.text(foot, Side::Left, say!("There is no folder for new projects"), quiet);
        }
        if let (true, Some(home)) = (foot.w > 90.0, &home) {
            foot.cut_left(10.0);
            let last = home.file_name().unwrap_or_default().to_string_lossy();
            self.ui.text(foot, Side::Left, say!("in {last}"), quiet);
        }
        if let (true, true, Some(place), Ok((list, _, _))) = (can, go || whole, &place, &l.full) {
            return self.make_listed(place, list, whole);
        }
        let outside = self.ui.input.pressed.is_some() && self.ui.input.pointer.is_some_and(|p| !area.has(p));
        if !close && !outside {
            self.listed = Some(l);
        }
    }

    fn make_listed(&mut self, place: &Path, list: &List, whole: bool) {
        match ecad_finish::create_from(place, list, true) {
            Ok(made) => {
                self.at_start = false;
                let beside = self.goes_beside(&made.schematic);
                match (whole, beside, ELSEWHERE.lock()) {
                    (true, true, Ok(mut all)) => all.push(made.schematic.clone()),
                    (true, ..) => self.goes_on = Some(made.schematic.clone()),
                    _ => {}
                }
                if beside {
                    let design = crate::desk::Beside { path: made.schematic, is_new: true };
                    self.requests.push(crate::app::Request::Beside(design));
                } else {
                    self.open_new(made.schematic);
                }
            }
            Err(e) => self.tell(say!("Could not make the project: {e}"), true),
        }
    }

    /// A field to type in. Gives `true` if it was clicked while the letters go elsewhere.
    fn typed_line(&mut self, name: &str, area: Area, line: &mut Line, is_on: bool) -> bool {
        let r = self.ui.sense(id(("field", name)), area);
        self.ui.frame(area, theme::SMALL_RADIUS, theme::FIELD, if is_on { theme::QUIET } else { theme::CONTROL });
        let inner = area.inset(10.0, 0.0);
        let style = text(theme::BODY, theme::TEXT);
        if is_on {
            self.ui.typed(id(name), inner, line, area.h, style);
        } else {
            self.ui.text(inner, Side::Left, line.text(), style);
        }
        r.clicked && !is_on
    }

    /// A line to tick, with how many there shall be. Gives `true` if it was changed.
    fn choice(&mut self, list: &mut List, c: &'static Choice, mut row: Area) -> bool {
        let count = list.count(c.key);
        let mut to = None;
        if c.most > 1 && count > 0 {
            let place = row.cut_right(76.0);
            if let Some(up) = self.how_many(c.key, place, count.to_string().into(), true, count < c.most) {
                to = Some(if up { count + 1 } else { count - 1 });
            }
        }
        if self.ui.check(c.key, row, c.title, count > 0) {
            to = Some(usize::from(count == 0));
        }
        to.is_some_and(|n| list.set(c.key, n).is_ok() && list.count(c.key) != count)
    }

    /// A number with a button to each side, at the right end of a row. Gives whether it shall be more.
    fn how_many(&mut self, name: &str, mut row: Area, label: Said, less: bool, more: bool) -> Option<bool> {
        let mut out = None;
        let mut step = |app: &mut App, place: Area, sign: &str, can: bool, up: bool| {
            if !can {
                app.ui.text(place, Side::Center, sign, text(theme::BODY, theme::FAINT));
            } else if app.ui.button(&format!("{name} {}", if up { "more" } else { "less" }), place.inset(0.0, 1.0), sign, false) {
                out = Some(up);
            }
        };
        step(self, row.cut_right(22.0), "+", more, true);
        let w = self.ui.width(&label, text(theme::BODY, theme::TEXT)).max(20.0) + 6.0;
        self.ui.text(row.cut_right(w), Side::Center, label, text(theme::BODY, theme::TEXT));
        step(self, row.cut_right(22.0), "\u{2212}", less, false);
        out
    }

    /// Below the choices: why it can not be, what the pointer is on, or what came along. Gives the processor to take instead.
    fn listed_words(&mut self, l: &Listed, hint: Option<&Choice>, mut area: Area) -> Option<&'static str> {
        self.ui.fill(Area { h: 1.0, ..area }, 0.0, theme::PANEL_EDGE);
        area.cut_top(8.0);
        let quiet = text(theme::SMALL, theme::QUIET);
        match (&l.full, hint) {
            (Err(why), _) => {
                let mut instead = None;
                if l.list.processor().is_some_and(|p| why.contains(p)) {
                    if let Some(name) = l.list.enough().next() {
                        let place = area.cut_right(150.0);
                        area.cut_right(12.0);
                        if self.ui.side_button("enough pins", Area { h: 28.0, ..place }, say!("Take the {name}")) {
                            instead = Some(name);
                        }
                    }
                }
                let style = text(theme::BODY, if l.asked.text().trim().is_empty() { theme::QUIET } else { theme::WARNING });
                for line in self.ui.wrapped(&crate::around::first_large(why), area.w, 2, style) {
                    self.ui.text(area.cut_top(LINE), Side::Left, &line, style);
                }
                return instead;
            }
            (_, Some(c)) => {
                self.ui.text(area.cut_top(LINE), Side::Left, &format!("{}.", c.help), text(theme::SMALL, theme::TEXT));
                self.ui.text(area.cut_top(LINE), Side::Left, say!("From: {}", c.source), quiet);
            }
            (Ok((_, said, _)), None) => {
                let first = said.first().map_or(say!("Everything can be changed afterwards, as in any other project."), |s| Said::known(s.clone()));
                self.ui.text(area.cut_top(LINE), Side::Left, first, quiet);
                if let Some(more) = said.get(1) {
                    self.ui.text(area.cut_top(LINE), Side::Left, more, quiet);
                }
            }
        }
        None
    }

    /// What the list becomes.
    fn listed_result(&mut self, l: &Listed, area: Area) {
        self.ui.fill(Area { w: 1.0, ..area }, 0.0, theme::PANEL_EDGE);
        let mut rest = area;
        rest.cut_left(18.0);
        self.ui.text(rest.cut_top(HEAD), Side::Left, say!("What comes of it"), text(theme::SMALL, theme::QUIET).semibold());
        let Ok((_, _, plan)) = &l.full else { return };
        let (taken, all) = plan.pins;
        let facts = [(say!("Parts"), Said::from(plan.parts().to_string())), (say!("Pins of the processor"), say!("{taken} of {all}"))];
        for (name, value) in facts {
            let row = rest.cut_top(ROW);
            self.ui.text(row, Side::Left, name, text(theme::BODY, theme::QUIET));
            self.ui.text(row, Side::Right, &value, text(theme::BODY, theme::TEXT));
        }
        rest.cut_top(8.0);
        self.ui.text(rest.cut_top(HEAD), Side::Left, say!("Pages of its schematic"), text(theme::SMALL, theme::QUIET).semibold());
        for (i, (title, _, parts)) in plan.blocks.iter().enumerate() {
            if rest.h < LINE * 2.0 && i + 1 < plan.blocks.len() {
                let more = say!("and {} more", plan.blocks.len() - i);
                self.ui.text(rest.cut_top(LINE), Side::Left, &more, text(theme::SMALL, theme::QUIET));
                break;
            }
            let mut row = rest.cut_top(LINE + 2.0);
            let count = say!("{parts} part|{parts} parts");
            self.ui.text(row.cut_right(52.0), Side::Right, &count, text(theme::SMALL, theme::FAINT));
            self.ui.text(row, Side::Left, title, text(theme::BODY, theme::TEXT));
        }
    }
}

fn of(group: Group) -> impl Iterator<Item = &'static Choice> {
    CHOICES.iter().filter(move |c| c.group == group)
}
