//! "Rules of this board": sizes of tracks, gaps and vias, net classes, and the limits of the check. Good values are
//! filled in, each says why it is so, and the page says at once which board house can make them.

use ecad_say::{Said, say, word};
use crate::app::{App, Command};
use crate::document::Document;
use crate::facts::Unit;
use crate::icons::Icon;
use crate::input::Key;
use crate::line::Line;
use crate::measure;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use crate::wanted::{Picked, said};
use ecad_board::{Board, NetId};
use ecad_finish::{
    ALL_NETS, FACTORIES, Limit, NetClass, Size, Sizes, Sort, Verdict, too_large, why, why_limit,
};
use ecad_roles::Roles;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::HashMap;
use std::sync::{Arc, Weak};

const STEP: f32 = 16.0;
const GAP: f32 = 7.0;
/// The room for a length, and for a name.
const FIELD: f32 = 84.0;
const NAME: f32 = 150.0;
/// To choose from for a class. Any other can be given by the command.
const COLORS: [[u8; 3]; 7] =
    [[229, 72, 77], [240, 140, 40], [214, 194, 60], [47, 191, 143], [79, 157, 245], [156, 134, 245], [232, 112, 184]];
/// The name of the change in the list of what can be undone.
const CHANGE: &str = word!("Change the rules");

/// The parts of the page, so that each fits on a screen.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Tab {
    #[default]
    Sizes,
    Classes,
    Limits,
}

const TABS: [(Tab, Said); 3] =
    [(Tab::Sizes, say!("Sizes")), (Tab::Classes, say!("Net classes")), (Tab::Limits, say!("Limits"))];

/// What can be typed over.
#[derive(Clone, PartialEq, Debug)]
enum What {
    Size(String, Size),
    Limit(Limit),
    /// The name of a class.
    Name(String),
    /// Nets to put into a class.
    Nets(String),
}

#[derive(Default)]
pub(crate) struct Ruled {
    pub open: bool,
    tab: Tab,
    board: Weak<Board>,
    known: Option<Known>,
    typing: Option<(What, Line)>,
    /// The class whose sizes are shown.
    class: Option<String>,
}

/// What is known about the board that is open.
struct Known {
    sizes: Sizes,
    /// Where the sizes don't fit its parts.
    tight: Vec<String>,
    /// How many nets each class has.
    nets: HashMap<String, usize>,
}

impl Known {
    fn of(board: &Board) -> Known {
        let sizes = Sizes::of(board);
        let tight = too_large(board, &Roles::of(board), &sizes);
        let rules = Rules::load(board, &Places::new(board));
        let mut nets: HashMap<String, usize> = HashMap::new();
        for n in (1..board.nets.len() as u32).map(NetId) {
            for part in &rules.net_class(n).parts {
                *nets.entry(part.to_string()).or_default() += 1;
            }
        }
        Known { sizes, tight, nets }
    }
}

/// What was pressed or typed in the panel.
enum Pressed {
    Close,
    /// With words that say what else changed.
    Set(Sizes, Option<Said>),
    Wrong(Said),
    Route {
        again: bool,
    },
    Wishes,
}

impl App {
    pub(crate) fn ruled_or_not(&mut self) {
        let was_whole = self.sees_all();
        self.ruled.open = !self.ruled.open;
        self.ruled.typing = None;
        if self.ruled.open {
            self.close_beside(Command::Rules);
            // KiCad may have changed the project since.
            self.ruled.known = None;
        }
        if was_whole && !self.sees_all() {
            self.run(Command::Fit);
        }
    }

    pub(crate) fn shows_ruled(&self) -> bool {
        self.ruled.open && !self.is_at_start() && self.doc.is_some() && !self.on_schematic()
    }

    pub(crate) fn forget_ruled(&mut self) {
        self.ruled = Ruled { open: self.ruled.open, tab: self.ruled.tab, ..Ruled::default() };
    }

    /// Lets the board go by other rules, as a change that can be undone.
    fn go_by(&mut self, sizes: &Sizes, note: Option<Said>) {
        if self.refuses() {
            return;
        }
        let Some(doc) = &mut self.doc else { return };
        doc.set_sizes(sizes, CHANGE);
        self.after_change();
        if let Some(note) = note {
            self.tell(note, false);
        }
    }

    pub(crate) fn show_ruled(&mut self, area: Area) {
        if area.w <= 0.0 || !self.shows_ruled() {
            return;
        }
        self.dock(area);
        let (busy, unit) = (self.auto.is_busy(), self.unit);
        let Some(doc) = &self.doc else { return };
        match self.ruled.show(&mut self.ui, area, doc, busy, unit) {
            None => {}
            Some(Pressed::Close) => self.ruled_or_not(),
            Some(Pressed::Set(sizes, note)) => self.go_by(&sizes, note),
            Some(Pressed::Wrong(words)) => self.tell(words, true),
            Some(Pressed::Route { again: true }) => self.begin_routing(true, None),
            Some(Pressed::Route { again: false }) => self.route_all(),
            Some(Pressed::Wishes) => self.wanted_or_not(),
        }
    }
}

impl Document {
    /// Lets the board go by these rules, as one change that can be undone.
    pub fn set_sizes(&mut self, sizes: &Sizes, label: &str) {
        let kept = self.kept();
        sizes.put(Arc::make_mut(&mut self.board), label);
        self.versions.went_on();
        self.redraw();
        self.selection = self.found(&kept);
    }
}

/// Who can make a board with these sizes, in one line, and whether that is bad news.
fn makers(sizes: &Sizes, sort: Sort) -> (Said, bool) {
    let mut names: [Vec<&str>; 3] = Default::default();
    for f in FACTORIES {
        let i = match f.judge(sizes, sort) {
            Verdict::Fine | Verdict::Limits(_) => 0,
            Verdict::Dearer(_) => 1,
            Verdict::No(_) => 2,
            Verdict::Unknown => continue,
        };
        names[i].push(f.name);
    }
    let [can, dearer, not] = &names;
    let words = [(say!("Can be made by"), can), (say!("Costs more at"), dearer), (say!("Too fine for"), not)];
    let words = words.iter().filter(|w| !w.1.is_empty());
    let line = Said::join(words.map(|(w, all)| say!("{w} {}.", all.join(", "))), " ");
    (line, can.is_empty())
}

impl Ruled {
    pub(crate) fn is_typing(&self) -> bool {
        self.open && self.typing.is_some()
    }

    /// Changes what was typed over.
    fn settle(&mut self, sizes: &Sizes, unit: Unit) -> Option<Pressed> {
        let (what, line) = self.typing.take()?;
        let words = line.text().trim().to_owned();
        let mut new = sizes.clone();
        let length = || {
            let nm = measure::length(&words, unit).ok_or(say!("{words} is no length"));
            nm.map(|nm| f64::from(nm) / 1e6)
        };
        let done = match &what {
            What::Size(class, size) => {
                let value = if words.is_empty() { Ok(None) } else { length().map(Some) };
                value.and_then(|v| new.set(class, *size, v).map_err(Said::from))
            }
            What::Limit(of) => {
                let value = if words.is_empty() { Ok(of.usual()) } else { length() };
                value.and_then(|v| new.set_limit(*of, v).map_err(Said::from)).map(|()| None)
            }
            What::Name(old) => new.rename_class(old, &words).map_err(Said::from).map(|()| {
                if self.class.as_ref() == Some(old) {
                    self.class = Some(words.clone());
                }
                None
            }),
            What::Nets(class) => {
                let nets: Vec<String> = words
                    .split(',')
                    .map(|n| n.trim().to_owned())
                    .filter(|n| !n.is_empty())
                    .collect();
                new.add_nets(class, &nets).map(|()| None).map_err(Said::from)
            }
        };
        match done {
            Err(words) => Some(Pressed::Wrong(words)),
            Ok(_) if new == *sizes => None,
            Ok(note) => Some(Pressed::Set(new, note.map(Said::from))),
        }
    }

    fn hear(&mut self, ui: &mut Ui, sizes: &Sizes, unit: Unit) -> Option<Pressed> {
        if self.typing.is_none() || ui.blocked {
            return None;
        }
        let typed = std::mem::take(&mut ui.input.text);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| !typed.is_empty()) {
            line.insert(&typed);
        }
        let mut out = None;
        for key in std::mem::take(&mut ui.input.keys) {
            match (key, &mut self.typing) {
                (Key::Escape, _) => self.typing = None,
                (Key::Enter | Key::Tab, _) => out = self.settle(sizes, unit).or(out),
                (key, Some((_, line))) => {
                    line.key(key, ui.input.mods);
                }
                _ => {}
            }
        }
        out
    }

    /// Something that can be typed over. `is_own` if somebody or something chose it for just this place.
    #[allow(clippy::too_many_arguments)]
    fn field(
        &mut self,
        ui: &mut Ui,
        field: Area,
        what: What,
        shown: &Said,
        is_own: bool,
        sizes: &Sizes,
        unit: Unit,
    ) -> Option<Pressed> {
        let name = match &what {
            What::Size(class, size) if class == ALL_NETS => format!("rule {}", size.word()),
            What::Size(_, size) => format!("class {}", size.word()),
            What::Limit(of) => format!("rule {}", of.word()),
            What::Name(_) => "class name".to_owned(),
            What::Nets(_) => "class nets".to_owned(),
        };
        let is_length = matches!(what, What::Size(..) | What::Limit(_));
        let r = ui.sense(id(&*name), field);
        let is_now = self.typing.as_ref().is_some_and(|t| t.0 == what);
        let edge = if is_now { ui.light } else { theme::CONTROL };
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, edge);
        let inner = field.inset(8.0, 0.0);
        let body = text(theme::BODY, theme::TEXT);
        if let Some((_, line)) = self.typing.as_mut().filter(|_| is_now) {
            ui.typed(id("rule typed"), inner, line, 20.0, body);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                return self.settle(sizes, unit);
            }
            return None;
        }
        let color = if is_own { theme::TEXT } else { theme::QUIET };
        ui.text(
            inner,
            if is_length { Side::Right } else { Side::Left },
            shown,
            text(theme::BODY, color),
        );
        if r.clicked {
            let out = self.settle(sizes, unit);
            let bare = match (&what, is_length) {
                (What::Nets(_), _) => "",
                (_, true) => shown.english().trim_end_matches(unit.name()).trim_end(),
                _ => shown.english(),
            };
            self.typing = Some((what, Line::new(bare.to_owned())));
            return out;
        }
        None
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        area: Area,
        doc: &Document,
        busy: bool,
        unit: Unit,
    ) -> Option<Pressed> {
        let board = &doc.board;
        if !std::ptr::eq(self.board.as_ptr(), Arc::as_ptr(board)) {
            self.board = Arc::downgrade(board);
            self.known = None;
        }
        let known = self.known.take().unwrap_or_else(|| Known::of(board));
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let warning = text(theme::SMALL, theme::WARNING);
        let mut rest = area;
        let mut pressed = None;
        if ui.closable(rest.cut_top(theme::HEAD_ROW), ecad_say::Word(crate::app::Command::Rules.name()), "", "close rules") {
            pressed = Some(Pressed::Close);
        }
        rest.cut_top(8.0);
        let sizes = known.sizes.clone();
        pressed = self.hear(ui, &sizes, unit).or(pressed);
        let mut foot = rest.cut_bottom(2.0 * theme::BUTTON + 3.0 * GAP).inset(14.0, GAP);
        let main = foot.cut_top(theme::BUTTON);
        foot.cut_top(GAP);
        let half = Area { w: (foot.w - GAP) / 2.0, h: theme::BUTTON, ..foot };
        if ui.side_button("rules to wishes", half, say!("What I want")) {
            pressed = Some(Pressed::Wishes);
        }
        if busy {
            ui.text(main, Side::Left, say!("Laying the tracks"), small);
        } else {
            if ui.main_button(say!("Route all"), main) {
                pressed = Some(Pressed::Route { again: false });
            }
            let other = Area { x: half.right() + GAP, ..half };
            if ui.side_button("rules again", other, say!("Start over")) {
                pressed = Some(Pressed::Route { again: true });
            }
        }
        let mut tabs = rest.cut_top(theme::BUTTON).inset(14.0, 0.0);
        ui.frame(tabs, theme::SMALL_RADIUS, theme::FIELD, theme::PANEL_EDGE);
        tabs = tabs.inset(2.0, 2.0);
        let wide = tabs.w / TABS.len() as f32;
        for (tab, label) in TABS {
            if ui.button(&format!("rules {}", label.english()), tabs.cut_left(wide), label, self.tab == tab) {
                pressed = self.settle(&sizes, unit).or(pressed);
                self.tab = tab;
            }
        }
        rest.cut_top(8.0);
        let tab = self.tab;
        let layers = board.layers.iter().filter(|l| l.layer.is_copper()).count();
        let sort = Sort::of(board);
        let (line, is_bad) = makers(&sizes, sort);
        let style = if is_bad { warning } else { small };
        let h = ui.paragraph(rest.inset(14.0, 0.0), &line, STEP, style);
        rest.cut_top(h + 8.0);
        let shows = |is_laser: bool| layers > 2 || !is_laser;
        let length = |mm: f64| unit.length(mm * 1e6);
        let picked: Vec<String> =
            Picked::of(doc).nets.iter().map(|n| board.nets[n.0 as usize].clone()).collect();

        ui.scrolled(&format!("rules {tab:?}"), rest, |ui, at| {
            let mut y = at.y;
            let inner = |y: f32| Area::new(at.x + 14.0, y, at.w - 28.0, 1e4);
            let says = |ui: &mut Ui, y: &mut f32, words: Said, style| {
                *y += ui.paragraph(inner(*y), words, STEP, style) + GAP;
            };
            let head = |ui: &mut Ui, y: &mut f32, words: Said| {
                *y += GAP;
                ui.text(Area { h: 22.0, ..inner(*y) }, Side::Left, words, body.semibold());
                *y += 26.0;
            };
            for words in &known.tight {
                says(ui, &mut y, words.clone().into(), warning);
            }

            if tab == Tab::Sizes {
            says(ui, &mut y, say!("Good values are filled in. The router, your own tracks, the check and KiCad go by them."), small);
            if !board.tracks.is_empty() {
                says(ui, &mut y, say!("Tracks that lie already stay as they are. Start over lays them anew."), small);
            }
            for size in Size::ALL.into_iter().filter(|s| shows(s.is_laser())) {
                let mut row = Area { h: theme::BUTTON, ..inner(y) };
                y += theme::BUTTON + 2.0;
                let field = row.cut_right(FIELD);
                ui.text(row, Side::Left, size.name(), body);
                let what = What::Size(ALL_NETS.to_owned(), size);
                let shown = length(sizes.get(ALL_NETS, size));
                pressed = self.field(ui, field, what, &Said::name(shown), true, &sizes, unit).or(pressed.take());
                says(ui, &mut y, why(&sizes, ALL_NETS, size).clone().into(), small);
            }

            head(ui, &mut y, say!("Who can make it"));
            for f in FACTORIES {
                let is_chosen = f.is_chosen(&sizes, sort);
                let verdict = f.judge(&sizes, sort);
                let (word, more, style) = match &verdict {
                    Verdict::Fine => (say!("yes"), Said::default(), small),
                    Verdict::Limits(w) => (say!("yes, with its limits"), Said::known(w.clone()), small),
                    Verdict::Dearer(w) => (say!("costs more"), Said::known(w.clone()), warning),
                    Verdict::No(w) => (say!("no"), Said::known(w.clone()), warning),
                    Verdict::Unknown => (say!("not known"), say!("Its page says nothing about such boards."), small),
                };
                let mut row = Area { h: theme::BUTTON, ..inner(y) };
                y += theme::BUTTON + 2.0;
                let button = row.cut_right(FIELD);
                if is_chosen {
                    ui.text(button, Side::Right, "chosen", body.semibold());
                } else if verdict != Verdict::Unknown && ui.side_button(&format!("factory {}", f.name), button, say!("Take limits")) {
                    let mut new = sizes.clone();
                    if f.apply(&mut new, sort).is_some() {
                        let note = say!("The limits are those of {} now. What it can't make has grown", f.name);
                        pressed = Some(Pressed::Set(new, Some(note)));
                    }
                }
                let name = row.cut_left(ui.width(f.name, body) + 10.0);
                ui.text(name, Side::Left, f.name, body);
                ui.text(row, Side::Left, word, style);
                if !more.is_empty() {
                    says(ui, &mut y, more, style);
                }
            }
            let read = FACTORIES[0].read;
            says(ui, &mut y, say!("From their own pages, read on {read}. Prices and limits change, so look there before you order."), small);

            }
            if tab == Tab::Classes {
            says(ui, &mut y, say!("Other sizes for some nets, such as wide tracks for a motor. The upper class goes before the lower one."), small);
            for class in sizes.classes() {
                let done = self.class(ui, at, &mut y, &class, &known, &sizes, &picked, unit, shows(true));
                pressed = done.or(pressed.take());
            }
            y += GAP;
            let row = Area { h: theme::BUTTON, ..inner(y) };
            y += theme::BUTTON + GAP;
            let label = if picked.is_empty() { say!("New net class") } else { say!("New class for {}", said(&picked)) };
            if ui.side_button("new class", row, &label) {
                let mut new = sizes.clone();
                if let Ok(name) = new.add_class(&sizes.free_name())
                    && new.add_nets(&name, &picked).is_ok()
                {
                    self.class = Some(name.clone());
                    self.typing = Some((What::Name(name.clone()), Line::new(name)));
                    pressed = Some(Pressed::Set(new, None));
                }
            }
            if picked.is_empty() {
                says(ui, &mut y, say!("Select tracks or pads first, and it is for their nets."), small);
            }

            }
            if tab == Tab::Limits {
            says(ui, &mut y, say!("The check calls anything beyond these a mistake, and the router keeps to them."), small);
            for of in Limit::ALL.into_iter().filter(|l| shows(l.is_laser())) {
                let mut row = Area { h: theme::BUTTON, ..inner(y) };
                y += theme::BUTTON + 2.0;
                let field = row.cut_right(FIELD);
                ui.text(row, Side::Left, of.name(), body);
                let shown = length(sizes.limit(of).max(0.0));
                pressed = self.field(ui, field, What::Limit(of), &Said::name(shown), true, &sizes, unit).or(pressed.take());
                says(ui, &mut y, why_limit(of).to_owned().into(), small);
            }
            }
            y - at.y
        });
        self.known = Some(known);
        pressed
    }

    /// One net class: its name and how many nets it has, and all else once it is open.
    #[allow(clippy::too_many_arguments)]
    fn class(
        &mut self,
        ui: &mut Ui,
        at: Area,
        y: &mut f32,
        class: &NetClass,
        known: &Known,
        sizes: &Sizes,
        picked: &[String],
        unit: Unit,
        has_lasers: bool,
    ) -> Option<Pressed> {
        let (body, small) = (text(theme::BODY, theme::TEXT), text(theme::SMALL, theme::QUIET));
        let inner = |y: f32| Area::new(at.x + 14.0, y, at.w - 28.0, 1e4);
        let mut pressed = None;
        let is_open = self.class.as_ref() == Some(&class.name);
        let mut row = Area::new(at.x, *y, at.w, theme::ROW);
        *y += theme::ROW;
        let r = ui.sense(id(("net class", &class.name)), row);
        if is_open || r.hovered {
            ui.fill(row, 0.0, if is_open { theme::PRESSED } else { theme::HOVER });
        }
        if r.clicked {
            self.class = (!is_open).then(|| class.name.clone());
        }
        row = row.inset(14.0, 0.0);
        let count = known.nets.get(&class.name).copied().unwrap_or(0);
        let note = if count == 1 { say!("1 net") } else { say!("{count} nets") };
        let note_room = row.cut_right(ui.width(&note, small) + 8.0);
        ui.text(note_room, Side::Right, &note, small);
        ui.text(row, Side::Left, &class.name, if is_open { body.semibold() } else { body });
        if !is_open {
            return None;
        }
        *y += GAP;
        if class.is_made {
            let own = Size::ALL
                .into_iter()
                .zip(class.sizes)
                .filter_map(|(s, v)| Some(format!("{} {}", s.name(), unit.length(v? * 1e6))));
            let own = own.collect::<Vec<_>>().join(", ");
            let words = say!("The app worked this out by itself, from the layers and the parts. A class of your own goes before it.");
            let words = if own.is_empty() { words } else { say!("{own}. {words}") };
            *y += ui.paragraph(inner(*y), &words, STEP, small) + GAP;
            return None;
        }
        let mut row = Area { h: theme::BUTTON, ..inner(*y) };
        *y += theme::BUTTON + GAP;
        let field = row.cut_right(NAME);
        ui.text(row, Side::Left, say!("Name"), body);
        pressed = self
            .field(ui, field, What::Name(class.name.clone()), &Said::name(class.name.clone()), true, sizes, unit)
            .or(pressed);
        for (size, own) in
            Size::ALL.into_iter().zip(class.sizes).filter(|(s, _)| has_lasers || !s.is_laser())
        {
            let mut row = Area { h: theme::BUTTON, ..inner(*y) };
            *y += theme::BUTTON + 2.0;
            let field = row.cut_right(FIELD);
            ui.text(row, Side::Left, size.name(), body);
            let shown = unit.length(sizes.get(&class.name, size) * 1e6);
            let what = What::Size(class.name.clone(), size);
            pressed = self.field(ui, field, what, &Said::name(shown), own.is_some(), sizes, unit).or(pressed);
        }
        // Of the wires in the schematic, and of what is not connected yet on the board.
        let mut row = Area { h: theme::BUTTON, ..inner(*y) };
        *y += theme::BUTTON + GAP;
        let none = row.cut_right(24.0);
        if class.color.is_some() && ui.icon_button("class color none", none, Icon::Close, false) {
            let mut new = sizes.clone();
            if new.set_color(&class.name, None).is_ok() {
                pressed = Some(Pressed::Set(new, None));
            }
        }
        for (i, color) in COLORS.into_iter().enumerate().rev() {
            let place = row.cut_right(22.0);
            let r = ui.sense(id(format!("class color {i}")), place);
            let is_it = class.color == Some(color);
            let far = if is_it { 9.0 } else if r.hovered { 8.0 } else { 6.5 };
            let [x, y] = [place.x + place.w / 2.0, place.y + place.h / 2.0];
            let dot = |far: f32| Area::new(x - far, y - far, 2.0 * far, 2.0 * far);
            let paint = Color::hex(u32::from_be_bytes([0, color[0], color[1], color[2]]));
            if is_it {
                ui.fill(dot(far + 2.0), far + 2.0, theme::TEXT);
            }
            ui.fill(dot(far), far, paint);
            if r.clicked {
                let mut new = sizes.clone();
                if new.set_color(&class.name, Some(color)).is_ok() {
                    pressed = Some(Pressed::Set(new, None));
                }
            }
        }
        ui.text(row, Side::Left, say!("Colour"), body);
        let words = say!("What is grey is as for all nets. Empty a field to go back to that.");
        *y += ui.paragraph(inner(*y), words, STEP, small) + GAP;
        for (i, pattern) in class.nets.iter().enumerate() {
            let mut row = Area { h: theme::ROW, ..inner(*y) };
            *y += theme::ROW;
            let cross = row.cut_right(26.0);
            ui.text(row, Side::Left, pattern, body);
            if ui.icon_button(&format!("net away {i}"), cross, Icon::Close, false) {
                let mut new = sizes.clone();
                new.remove_nets(&class.name, pattern);
                pressed = Some(Pressed::Set(new, None));
            }
        }
        let mut row = Area { h: theme::BUTTON, ..inner(*y) };
        *y += theme::BUTTON + GAP;
        let field = row.cut_right(NAME);
        ui.text(row, Side::Left, say!("Add nets"), body);
        pressed = self
            .field(ui, field, What::Nets(class.name.clone()), &say!("names, or USB_*"), false, sizes, unit)
            .or(pressed);
        let new: Vec<String> = picked.iter().filter(|n| !class.nets.contains(n)).cloned().collect();
        if !new.is_empty() {
            let row = Area { h: theme::BUTTON, ..inner(*y) };
            *y += theme::BUTTON + GAP;
            if ui.side_button("picked into class", row, &say!("Add {}", said(&new))) {
                let mut all = sizes.clone();
                pressed = match all.add_nets(&class.name, &new) {
                    Ok(()) => Some(Pressed::Set(all, None)),
                    Err(words) => Some(Pressed::Wrong(words.into())),
                };
            }
        }
        let row = Area { h: theme::BUTTON, ..inner(*y) };
        *y += theme::BUTTON + 2.0 * GAP;
        if ui.side_button("remove class", row, say!("Remove this class")) {
            let mut new = sizes.clone();
            new.remove_class(&class.name);
            self.class = None;
            pressed = Some(Pressed::Set(new, None));
        }
        pressed
    }
}
