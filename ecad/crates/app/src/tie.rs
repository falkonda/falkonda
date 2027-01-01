//! Net ties: chosen nets meet at one place of the board, in a part of its own.

use crate::app::App;
use crate::around::Outcome;
use crate::facts::connected;
use crate::input::Key;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, text};
use ecad_say::{Said, say, word};
use ecad_helper::star::{Bridge, Joinable, joinable, tie};
use ecad_schematic::unescape;

const TITLE: &str = word!("Net tie");
const ROW: f32 = 28.0;

/// The page where one picks the nets.
pub struct Tying {
    nets: Vec<Joinable>,
    /// Ticked ones, in the order they were ticked. The first is where the others meet.
    chosen: Vec<usize>,
    bridge: Bridge,
    version: usize,
}

impl App {
    pub(crate) fn choose_tie(&mut self) {
        if self.refuses() {
            return;
        }
        self.settle();
        self.palette = None;
        let Some(doc) = &self.doc else { return };
        let Some(pages) = &doc.pages else { return };
        let nets = joinable(&pages.design, &pages.nets, pages.sheet);
        // Several grounds are what one most often wants to join.
        let grounds: Vec<usize> = (0..nets.len()).filter(|&i| nets[i].is_ground).collect();
        let chosen = if grounds.len() > 1 { grounds } else { Vec::new() };
        self.tying = Some(Tying { nets, chosen, bridge: Bridge::default(), version: doc.versions.now() });
    }

    /// The names of the nets that would meet now.
    pub fn tied(&self) -> Option<Vec<&str>> {
        let page = self.tying.as_ref()?;
        Some(page.chosen.iter().map(|&i| page.nets[i].name.as_str()).collect())
    }

    pub(crate) fn show_tie(&mut self, window: Area) {
        let Some(mut page) = self.tying.take() else { return };
        let Some(doc) = self.doc.as_ref().filter(|d| d.is_schematic() && d.versions.now() == page.version) else { return };
        let sheet = doc.pages.as_ref().map_or(0, |p| p.sheet);
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut draw, mut close) = (false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter if self.ui.focus().is_some() => self.ui.press_focus(),
                Key::Enter => draw = true,
                Key::Escape => close = true,
                Key::Tab => self.ui.focus_next(mods.shift),
                _ => {}
            }
        }
        let list = (page.nets.len().clamp(3, 9) as f32 * ROW).min((window.h - 330.0).max(3.0 * ROW));
        let w = 520.0f32.min(window.w - 24.0);
        let h = 40.0 + 22.0 + 10.0 + 54.0 + 12.0 + list + 14.0 + 20.0 + 6.0 + 32.0 + 8.0 + 18.0 + 12.0 + 34.0;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        self.ui.text(rest.cut_top(22.0), Side::Left, Said::known(TITLE), text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(10.0);
        let about = say!("Grounds of power, signals and the case often have to meet, but only at one place. A net tie is that place: \
                     a small part made of copper. Everywhere else the nets stay apart, and the check watches over it.");
        self.ui.paragraph(rest.cut_top(54.0), about, 18.0, quiet);
        rest.cut_top(12.0);
        let place = rest.cut_top(list);
        let (nets, chosen) = (&page.nets, &mut page.chosen);
        if nets.is_empty() {
            self.ui.paragraph(place, say!("No net of this page has a name yet. Put labels on those that should meet."), 18.0, body);
        }
        self.ui.scrolled("nets to tie", place, |ui, at| {
            for (i, net) in nets.iter().enumerate() {
                let row = Area::new(at.x, at.y + i as f32 * ROW, at.w, ROW);
                let is_on = chosen.contains(&i);
                let name = unescape(&net.name);
                if ui.check(&format!("tie {name}"), Area { w: row.w - 130.0, ..row }, &connected(&name), is_on) {
                    match is_on {
                        true => chosen.retain(|c| *c != i),
                        false => chosen.push(i),
                    }
                }
                let note = match (chosen.first() == Some(&i), net.pins) {
                    (true, _) if chosen.len() > 1 => say!("all meet here"),
                    (_, 1) => say!("1 pin"),
                    (_, n) => say!("{n} pins"),
                };
                ui.text(Area { w: row.w - 12.0, ..row }, Side::Right, &note, text(theme::SMALL, theme::QUIET));
            }
            nets.len() as f32 * ROW
        });
        rest.cut_top(14.0);
        self.ui.text(rest.cut_top(20.0), Side::Left, say!("Its copper"), body);
        rest.cut_top(6.0);
        let name = |b: Bridge| match b {
            Bridge::Small => say!("Small"),
            Bridge::Wide => say!("For amperes"),
            Bridge::Through => say!("Through the board"),
        };
        let choices = Bridge::ALL.map(|b| (name(b).to_owned(), b));
        page.bridge = self.one_of("tie copper", rest.cut_top(32.0), &choices, page.bridge).unwrap_or(page.bridge);
        rest.cut_top(8.0);
        let says = match page.bridge {
            Bridge::Small => say!("Pads of 0.5 mm in one piece. Enough for signals and quiet grounds"),
            Bridge::Wide => say!("Pads of 2 mm in one piece, for currents of several amperes"),
            Bridge::Through => say!("Small holes, which join the nets on both sides of the board"),
        };
        self.ui.text(rest.cut_top(18.0), Side::Left, says, text(theme::SMALL, theme::QUIET));
        rest.cut_top(12.0);
        let mut row = rest.cut_top(34.0);
        if page.chosen.len() > 1 {
            draw |= self.ui.main_button(say!("Draw it"), row.cut_right(110.0));
            row.cut_right(8.0);
        } else {
            draw = false;
        }
        close |= self.ui.side_button("Cancel net tie", row.cut_right(90.0), say!("Cancel"));
        if draw {
            let names: Vec<String> = page.chosen.iter().map(|&i| page.nets[i].name.clone()).collect();
            let bridge = page.bridge;
            return self.draw_with(move |design| {
                let of = design.sheets[sheet].page;
                Ok(match tie(design, sheet, &names, bridge)? {
                    Ok(parts) => {
                        let words = say!("Drew {}. The nets meet there and nowhere else. Ctrl Z takes it back", Said::names(&parts, " and "));
                        Outcome { pages: vec![of], words, parts }
                    }
                    Err(why) => Outcome { pages: Vec::new(), words: why.into(), parts: Vec::new() },
                })
            });
        }
        if !close {
            self.tying = Some(page);
        }
    }
}
