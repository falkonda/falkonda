//! The power supply designer: one says what goes in and what shall come out, and sees two or three finished supplies side by
//! side. One click puts one of them on the page, as a block with a page of its own.

use ecad_say::{Said, Word, say, word};
use crate::app::App;
use crate::blocks::Deed;
use crate::input::Key;
use crate::line::Line;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, id, text};
use ecad_blocks::ready::{self, HINT, Offer};
use ecad_geom::Pt;

const WIDE: f32 = 680.0;
const FIELD: f32 = 34.0;
const ROW: f32 = 22.0;
/// For what the lines are called.
const NAMES: f32 = 136.0;
const HEAD: f32 = 40.0;
/// How wide the curves are.
const PLOTS: f32 = 480.0;
const LINE: f32 = 18.0;
/// What stands there at first, so that one sees at once how to ask.
const EXAMPLE: &str = word!("12 V battery, 5 V at 3 A, quiet");

pub(crate) struct Supplies {
    asked: Line,
    near: Option<Pt>,
    found: Result<Vec<Offer>, Said>,
    chosen: usize,
}

impl Supplies {
    fn new(asked: &str, near: Option<Pt>) -> Supplies {
        let mut line = Line::default();
        line.insert(asked);
        let mut new = Supplies { asked: line, near, found: Ok(Vec::new()), chosen: 0 };
        new.look();
        new
    }

    pub fn line(&mut self) -> &mut Line {
        &mut self.asked
    }

    fn look(&mut self) {
        let hint = || Err(Said::known(HINT));
        self.found = ready::read(self.asked.text()).unwrap_or_else(hint).and_then(|(ask, wish)| ready::offers(ask, wish));
        self.chosen = 0;
    }
}

impl App {
    /// Opens the designer with what was typed already, or with an example.
    pub(crate) fn open_supplies(&mut self, asked: &str, near: Option<Pt>) {
        if self.refuses() {
            return;
        }
        if self.doc.as_ref().is_none_or(|d| d.pages.is_none()) {
            return;
        }
        self.palette = None;
        let is_new = asked.trim().is_empty();
        let mut new = Supplies::new(if is_new { EXAMPLE } else { asked }, near);
        if is_new {
            // The first letter takes the place of the example.
            new.asked.put(0, false);
            new.asked.put(EXAMPLE.len(), true);
        }
        self.supplies = Some(new);
        self.hover(None);
    }

    /// The chips that are offered, with what each is best at. Empty if nothing fits or the designer is closed.
    pub fn offered_supplies(&self) -> Vec<String> {
        let all = self.supplies.as_ref().and_then(|s| s.found.as_ref().ok());
        all.map_or(Vec::new(), |all| all.iter().map(|o| format!("{}: {}", o.chip, o.best.join(", "))).collect())
    }

    /// Why there is none.
    pub fn no_supply(&self) -> Option<&str> {
        self.supplies.as_ref()?.found.as_ref().err().map(Said::english)
    }

    pub(crate) fn show_supplies(&mut self, window: Area) {
        let Some(mut s) = self.supplies.take() else { return };
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.35));
        let before = s.asked.text().to_owned();
        let typed = std::mem::take(&mut self.ui.input.text);
        // Nothing typed would still take away what is marked.
        if !typed.is_empty() {
            s.asked.insert(&typed);
        }
        let (mut go, mut close) = (false, false);
        let count = s.found.as_ref().map_or(0, Vec::len);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Escape => close = true,
                Key::Enter => go = true,
                Key::Down | Key::Tab if count > 0 => s.chosen = (s.chosen + 1) % count,
                Key::Up if count > 0 => s.chosen = (s.chosen + count - 1) % count,
                key => drop(s.asked.key(key, mods)),
            }
        }
        if s.asked.text() != before {
            s.look();
        }
        let table = s.found.as_ref().map_or(Vec::new(), |all| ready::table(all));
        let w = WIDE.min(window.w - 24.0);
        let fixed = 20.0 + 22.0 + 10.0 + FIELD + 12.0 + 12.0 + 30.0 + 18.0;
        let of_table = if table.is_empty() { 60.0 } else { HEAD + table.len() as f32 * ROW + 10.0 };
        let below = if table.is_empty() { 0.0 } else { (window.h - 24.0 - fixed - of_table).clamp(0.0, 11.0 * LINE) };
        let h = fixed + of_table + below;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = Area { y: area.y + 20.0, h: h - 38.0, ..area }.inset(22.0, 0.0);
        let title = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(22.0), Side::Left, say!("Power supply designer"), title);
        rest.cut_top(10.0);
        let field = rest.cut_top(FIELD);
        self.ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, theme::CONTROL);
        self.ui.typed(id("supply asked"), field.inset(10.0, 0.0), &mut s.asked, FIELD, text(theme::BODY, theme::TEXT));
        rest.cut_top(12.0);

        let mut foot = rest.cut_bottom(30.0);
        rest.cut_bottom(12.0);
        match &s.found {
            Err(why) => {
                let is_empty = s.asked.text().trim().is_empty();
                let style = text(theme::BODY, if is_empty { theme::QUIET } else { theme::WARNING });
                for line in self.ui.wrapped(why, rest.w, 3, style) {
                    self.ui.text(rest.cut_top(20.0), Side::Left, &line, style);
                }
            }
            Ok(all) => {
                let mut top = rest.cut_top(HEAD + table.len() as f32 * ROW);
                let wide = (top.w - NAMES) / all.len() as f32;
                let names = top.cut_left(NAMES);
                for (i, (name, _)) in table.iter().enumerate() {
                    let row = Area::new(names.x, names.y + HEAD + i as f32 * ROW, NAMES, ROW);
                    self.ui.text(row, Side::Left, Word(name), text(theme::SMALL, theme::QUIET));
                }
                for (k, offer) in all.iter().enumerate() {
                    let column = top.cut_left(wide);
                    let r = self.ui.sense(id(("supply", k)), column);
                    if k == s.chosen {
                        self.ui.fill(column, theme::SMALL_RADIUS, theme::PRESSED);
                    } else if r.hovered {
                        self.ui.fill(column, theme::SMALL_RADIUS, theme::HOVER);
                    }
                    if r.clicked {
                        s.chosen = k;
                    }
                    let mut inner = column.inset(10.0, 0.0);
                    let mut head = inner.cut_top(HEAD).inset(0.0, 3.0);
                    let best = match (&offer.best[..], k) {
                        ([], 0) => say!("Best all round"),
                        ([], _) => say!("Another way"),
                        (best, _) => Said::join(best.iter().map(|b| Said::known(*b)), ", ").large(),
                    };
                    self.ui.text(head.cut_top(18.0), Side::Left, &best, text(theme::BODY, theme::TEXT).semibold());
                    self.ui.text(head, Side::Left, &offer.chip, text(theme::SMALL, theme::QUIET));
                    for (_, cells) in &table {
                        let style = text(theme::BODY, theme::TEXT);
                        self.ui.text(inner.cut_top(ROW), Side::Left, &cells[k], if k == s.chosen { style.medium() } else { style });
                    }
                }
                rest.cut_top(10.0);
            }
        }
        let offer = s.found.as_ref().ok().and_then(|all| all.get(s.chosen)).cloned();
        if let Some(offer) = offer.as_ref().filter(|_| below > 2.0 * LINE) {
            // What it is made of, and what to look after.
            let lines = self.block_details(Some(&Deed::Ready(Box::new(offer.ready.clone()))), rest.w - 24.0);
            self.ui.fill(Area { h: 1.0, ..rest }, 0.0, theme::PANEL_EDGE);
            rest.cut_top(8.0);
            self.ui.scrolled("supply parts", rest, |ui, at| {
                for (i, (name, words)) in lines.iter().enumerate() {
                    let mut row = Area::new(at.x, at.y + i as f32 * LINE, at.w - 8.0, LINE);
                    if row.bottom() < rest.y || row.y > rest.bottom() {
                        continue;
                    }
                    ui.text(row.cut_left(NAMES), Side::Left, name, text(theme::SMALL, theme::QUIET));
                    ui.text(row, Side::Left, words, text(theme::SMALL, theme::TEXT));
                }
                let listed = lines.len() as f32 * LINE;
                let Some(curves) = &offer.ready.curves else { return listed };
                let mut y = at.y + listed + 10.0;
                let head = Area::new(at.x, y, at.w - 8.0, LINE);
                ui.text(head, Side::Left, say!("Its control loop, and what a jump of the load does"), text(theme::SMALL, theme::TEXT).medium());
                y += LINE + 6.0;
                crate::steady::draw(ui, Area { w: (at.w - 8.0).min(PLOTS), ..at }, &mut y, curves, None);
                y - at.y
            });
        }
        if let Some(offer) = &offer {
            let label = say!("Put it on the page");
            go |= self.ui.main_button(label, foot.cut_right(150.0));
            foot.cut_right(8.0);
            close |= self.ui.side_button("Close supplies", foot.cut_right(80.0), say!("Close"));
            foot.cut_right(12.0);
            let words = say!("Worked out from the makers’ data sheets, not measured");
            self.ui.text(foot, Side::Left, words, text(theme::SMALL, theme::QUIET));
            if go {
                let (words, near) = (s.asked.text().to_owned(), s.near);
                return self.use_block(&Deed::Ready(Box::new(offer.ready.clone())), &words, near);
            }
        } else {
            close |= self.ui.side_button("Close supplies", foot.cut_right(80.0), say!("Close"));
        }
        let outside = self.ui.input.pressed.is_some() && self.ui.input.pointer.is_some_and(|p| !area.has(p));
        if !close && !outside {
            self.supplies = Some(s);
        }
    }
}
