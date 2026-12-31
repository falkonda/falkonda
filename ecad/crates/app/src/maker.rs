//! Gives the selected part the model that its maker offers as a file, at the left of the plots: which model of the
//! file it is, and which of its pins is which pin of the part.

use ecad_say::{Said, Word, code, say};
use crate::app::{App, Request};
use crate::input::Key;
use crate::line::Line;
use crate::plots::Plots;
use crate::power::row;
use crate::theme;
use crate::ui::{Area, Side, Ui, id, text};
use ecad_simulate::{Offer, bring, give, library_of, no_model, offers};
use std::path::{Path, PathBuf};

/// Models that are listed at once. A library can have hundreds.
const LISTED: usize = 7;
/// Endings of files with models. The makers use them all.
const ENDINGS: [&str; 14] =
    ["lib", "mod", "model", "cir", "ckt", "sub", "subckt", "spi", "spice", "sp", "mdl", "inc", "txt", "ibs"];

/// A file that was chosen for a part.
pub(crate) struct Maker {
    part: String,
    file: PathBuf,
    all: Vec<Offer>,
    /// The one that is looked at.
    now: usize,
    /// The pin of the model that gets another one of the part.
    open: Option<usize>,
    /// What narrows a long list.
    search: Line,
    is_searching: bool,
}

/// What a click asks for.
pub(crate) enum Wants {
    Choose(String),
    Use,
    Usual(String),
}

pub(crate) fn is_model(path: &Path) -> bool {
    path.extension().is_some_and(|e| ENDINGS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// The endings, for a dialog. Some systems tell large letters from small ones.
pub(crate) fn endings() -> Vec<String> {
    ENDINGS.iter().flat_map(|e| [(*e).to_owned(), e.to_uppercase()]).collect()
}

impl App {
    /// Takes a file with models for the part that asked for it, or for the selected one if it was dropped.
    pub(crate) fn take_model(&mut self, path: &Path) -> bool {
        if !self.shows_plots() || !is_model(path) {
            return false;
        }
        let Some(part) = self.plots.wants_model.take().or(self.plots.picked_part.clone()) else { return false };
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return false };
        let Some(at) = pages.design.parts.iter().position(|p| p.reference == part) else { return false };
        match offers(path, &pages.design, at) {
            Ok(all) => {
                let (search, file) = (Line::new(String::new()), path.to_owned());
                self.plots.maker = Some(Maker { part, file, all, now: 0, open: None, search, is_searching: false });
            }
            Err(why) => self.tell(why, true),
        }
        true
    }

    /// Opens the plots, where the pins are shown, and asks for the file.
    pub(crate) fn choose_model(&mut self) {
        self.look_at_selected();
        let Some(part) = self.plots.picked_part.clone() else {
            return self.tell(say!("Select a part of the schematic first"), true);
        };
        if !self.plots.open {
            self.plots_or_not();
        }
        self.want_model(Wants::Choose(part));
    }

    pub(crate) fn want_model(&mut self, wants: Wants) {
        match wants {
            Wants::Choose(part) => {
                self.plots.wants_model = Some(part);
                let folder = self.doc.as_ref().and_then(|d| d.path.parent()).map(ToOwned::to_owned);
                self.requests.push(Request::ChooseModel(folder));
            }
            Wants::Usual(part) => {
                self.give_fields(&part, |_| no_model());
                self.tell(say!("{part} has the usual model for its kind again. Ctrl Z takes it back"), false);
            }
            Wants::Use => {
                let Some(maker) = self.plots.maker.take() else { return };
                let Some(folder) = self.doc.as_ref().and_then(|d| d.path.parent()).map(ToOwned::to_owned) else { return };
                let library = match bring(&maker.file, &folder) {
                    Ok(library) => library,
                    Err(e) => return self.tell(say!("The file can't be copied into the project: {e}"), true),
                };
                let offer = &maker.all[maker.now];
                self.give_fields(&maker.part, |unit| offer.fields(&library, unit));
                self.tell(say!("{} has the model {}. Ctrl Z takes it back", maker.part, offer.name), false);
            }
        }
    }

    fn give_fields(&mut self, part: &str, with: impl Fn(u32) -> Vec<(&'static str, String)>) {
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        let Some(at) = pages.design.parts.iter().position(|p| p.reference == part) else { return };
        let all = give::fields(&pages.design, at, with);
        self.change_design(give::LABEL, |edit, _| give::write(edit, all).map(|()| None));
        self.plots.models = None;
    }

    /// Knows for the selected part whether it has a model of its own.
    pub(crate) fn look_at_model(&mut self) {
        let part = self.plots.picked_part.clone();
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        let nets = std::sync::Arc::as_ptr(&pages.nets) as usize;
        if self.plots.models.as_ref().is_some_and(|m| (&m.0, m.1) == (&part, nets)) {
            return;
        }
        let at = part.as_ref().and_then(|name| pages.design.parts.iter().position(|p| p.reference == *name));
        let own = at.and_then(|at| library_of(&pages.design, at));
        self.plots.models = Some((part, nets, own));
    }
}

impl Plots {
    /// The way to a maker's file for the selected part.
    pub(crate) fn model_or_not(&self, ui: &mut Ui, at: Area, y: &mut f32) -> Option<Wants> {
        let Some(part) = &self.picked_part else {
            let row = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            ui.text(row, Side::Left, say!("A maker's model: click a part first"), text(theme::BODY, theme::FAINT));
            *y += theme::BUTTON + 4.0;
            return None;
        };
        let own = self.models.as_ref().and_then(|m| m.2.as_deref());
        let mut wants = None;
        if let Some(own) = own {
            let mut row = Area::new(at.x, *y, at.w, theme::ROW).inset(14.0, 0.0);
            *y += theme::ROW;
            let button = row.cut_right(22.0);
            ui.text(row, Side::Left, &say!("{part} is {own}"), text(theme::SMALL, theme::QUIET));
            if ui.icon_button("usual model", button, crate::icons::Icon::Close, false) {
                wants = Some(Wants::Usual(part.clone()));
            }
        }
        let button = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
        *y += theme::BUTTON + 4.0;
        let words = match own {
            Some(_) => say!("Give {part} another model…"),
            None => say!("Give {part} its maker's model…"),
        };
        if ui.side_button("give model", button, &words) {
            wants = Some(Wants::Choose(part.clone()));
        }
        wants
    }
}

impl Maker {
    pub(crate) fn is_typing(&self) -> bool {
        self.is_searching
    }

    /// Takes what is typed to narrow the list.
    pub(crate) fn hear(&mut self, ui: &mut Ui) {
        if !self.is_searching || ui.blocked {
            return;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if !typed.is_empty() {
            self.search.insert(&typed);
        }
        for key in std::mem::take(&mut ui.input.keys) {
            match key {
                Key::Escape | Key::Enter | Key::Tab => self.is_searching = false,
                key => _ = self.search.key(key, ui.input.mods),
            }
        }
    }

    /// Shows it. `None` if it goes on, `Some(false)` to leave it, `Some(true)` to use it.
    pub(crate) fn show(&mut self, ui: &mut Ui, at: Area, y: &mut f32) -> Option<bool> {
        let small = text(theme::SMALL, theme::QUIET);
        let line = |y: &mut f32, h: f32| {
            let area = Area::new(at.x, *y, at.w, h).inset(14.0, 0.0);
            *y += h;
            area
        };
        let title = say!("A model for {}", self.part);
        ui.text(line(y, theme::ROW), Side::Left, &title, text(theme::BODY, theme::TEXT).medium());
        let file = self.file.file_name().unwrap_or_default().to_string_lossy();
        let models = say!("{file}, {} model|{file}, {} models", self.all.len());
        ui.text(line(y, 18.0), Side::Left, models, small);
        *y += 6.0;
        if self.all.len() > 1 {
            self.list(ui, at, y);
        }
        let offer = &self.all[self.now];
        ui.text(line(y, theme::ROW), Side::Left, say!("Which pin is which"), small.medium());
        let mut put = None;
        for (i, joint) in offer.joints.iter().enumerate() {
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("model pin", i));
            if clicked {
                self.open = if self.open == Some(i) { None } else { Some(i) };
            }
            let (to, color) = match joint.socket {
                Some(s) => (Said::known(offer.sockets[s].words()), theme::TEXT),
                None if joint.is_open => (say!("stays open"), theme::QUIET),
                None => (say!("choose"), theme::WARNING),
            };
            let used = ui.text(inner, Side::Right, &to, text(theme::BODY, color));
            inner.cut_right(used + 10.0);
            let own = match joint.says.is_empty() {
                true => Said::name(joint.name.clone()),
                false => say!("{} ({})", Word(&joint.says), joint.name),
            };
            ui.text(inner, Side::Left, &own, text(theme::BODY, theme::TEXT));
            if self.open != Some(i) {
                continue;
            }
            for (s, socket) in offer.sockets.iter().enumerate() {
                let (mut inner, clicked) = row(ui, at, y, theme::ROW, ("part pin", s));
                inner.cut_left(16.0);
                let taken = offer.joints.iter().find(|j| j.socket == Some(s));
                ui.text(inner, Side::Left, Word(&socket.words()), text(theme::BODY, if taken.is_some() { theme::QUIET } else { theme::TEXT }));
                if let Some(t) = taken {
                    ui.text(inner, Side::Right, Word(if t.says.is_empty() { &t.name } else { &t.says }), small);
                }
                if clicked {
                    put = Some((i, Some(s)));
                }
            }
            let (mut inner, clicked) = row(ui, at, y, theme::ROW, code("no part pin"));
            inner.cut_left(16.0);
            ui.text(inner, Side::Left, say!("The part has no such pin"), text(theme::BODY, theme::QUIET));
            if clicked {
                put = Some((i, None));
            }
        }
        if let Some((i, s)) = put {
            match s {
                Some(s) => self.all[self.now].put(i, s),
                None => self.all[self.now].leave_open(i),
            }
            self.open = None;
        }
        let offer = &self.all[self.now];
        let words = match (offer.is_whole(), offer.repeats) {
            (false, _) => say!("Click a pin that is still open and choose the one of the part."),
            (true, true) => say!("Each unit of the package gets this model. The file is copied into the project."),
            (true, false) => say!("Compare them with the data sheet. The file is copied into the project."),
        };
        *y += 4.0;
        let place = Area::new(at.x + 14.0, *y, at.w - 28.0, 1e4);
        *y += ui.paragraph(place, words, 17.0, small) + 8.0;
        let mut buttons = line(y, theme::BUTTON);
        *y += 8.0;
        let cancel = buttons.cut_right(76.0);
        buttons.cut_right(8.0);
        let mut goes = None;
        if ui.side_button("no model", cancel, say!("Cancel")) {
            goes = Some(false);
        }
        if offer.is_whole() && ui.main_button(say!("Use this model"), buttons) {
            goes = Some(true);
        }
        goes
    }

    /// The models of the file, the likely ones first.
    fn list(&mut self, ui: &mut Ui, at: Area, y: &mut f32) {
        let wanted = self.search.text().trim().to_uppercase();
        let fits: Vec<usize> = (0..self.all.len()).filter(|&i| self.all[i].name.to_uppercase().contains(&wanted)).collect();
        if self.all.len() > LISTED {
            let field = Area::new(at.x, *y, at.w, theme::BUTTON).inset(14.0, 0.0);
            *y += theme::BUTTON + 4.0;
            let r = ui.sense(id("find model"), field);
            ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, if self.is_searching { ui.light } else { theme::CONTROL });
            let inner = field.inset(8.0, 0.0);
            let body = text(theme::BODY, theme::TEXT);
            if self.is_searching {
                ui.typed(id("find model line"), inner, &mut self.search, 20.0, body);
                self.is_searching = ui.input.pressed.is_none() || r.hovered;
            } else if self.search.text().is_empty() {
                ui.text(inner, Side::Left, say!("Find a model by its name"), text(theme::BODY, theme::FAINT));
            } else {
                ui.text(inner, Side::Left, self.search.text(), body);
            }
            self.is_searching |= r.clicked;
        }
        for &i in fits.iter().take(LISTED) {
            let (inner, clicked) = row(ui, at, y, theme::ROW, ("model", i));
            let style = text(theme::BODY, if i == self.now { theme::TEXT } else { theme::QUIET });
            ui.text(inner, Side::Left, &self.all[i].name, if i == self.now { style.medium() } else { style });
            if i == self.now {
                ui.text(inner, Side::Right, say!("this one"), text(theme::SMALL, theme::QUIET));
            }
            if clicked {
                (self.now, self.open) = (i, None);
            }
        }
        if fits.len() > LISTED {
            let more = Area::new(at.x, *y, at.w, 18.0).inset(14.0, 0.0);
            ui.text(more, Side::Left, &say!("and {} more", fits.len() - LISTED), text(theme::SMALL, theme::QUIET));
            *y += 18.0;
        }
        *y += 6.0;
    }
}
