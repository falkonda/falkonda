//! What makes the board dearer than it has to be: a list with what each thing costs, where it is, and one click for
//! what does no harm.

use crate::app::App;
use crate::input::Key;
use crate::line::Line;
use crate::mini::Mini;
use crate::pins::{STROKES, over};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_finish::{FACTORIES, Factory};
use ecad_geom::{Pt, Rect};
use ecad_schematic::Design;
use ecad_say::{Said, say};
use ecad_sexpr::NodeId;
use ecad_thrift::{Done, Hint, No, Prices, What, look, prove};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const LIST: f32 = 470.0;
const STEP: f32 = 18.0;
/// More places of one hint than this show nothing any more.
const MOST: usize = 2_000;

struct Seen {
    found: Result<ecad_thrift::Found, String>,
    /// Where the things of each hint are.
    places: Vec<Vec<Pt>>,
    mini: Option<Mini>,
    /// The part of the board that is shown.
    area: Rect,
}

/// A change that is being tried.
struct Trial {
    work: Receiver<Result<Box<Done>, No>>,
    title: String,
}

/// The page.
pub struct Cost {
    factory: Factory,
    prices: Prices,
    /// The board it is about. A changed one is looked at again.
    of: Weak<Board>,
    seen: Option<Box<Seen>>,
    looking: Option<Receiver<Box<Seen>>>,
    trial: Option<Trial>,
    /// The title of the hint that is open.
    open: Option<String>,
    /// Parts whose value stays.
    keep: HashSet<String>,
    /// What stood in the way of the last change.
    stuck: Vec<Pt>,
    /// The fields for prices are shown.
    own: bool,
    /// What is typed now. `None` stands for the currency.
    typing: Option<(Option<What>, Line)>,
    said: Option<(Said, Vec<String>, bool)>,
}

impl Cost {
    /// Keeps what was typed in, for all boards.
    fn settle(&mut self) {
        let Some((what, line)) = self.typing.take() else { return };
        let words = line.text().trim();
        let now = match what {
            Some(what) => self.prices.get(what).map_or(String::new(), |v| v.to_string()),
            None => self.prices.currency.clone(),
        };
        if words == now {
            return;
        }
        let mut new = self.prices.clone();
        let done = match (what, words) {
            (Some(what), "") => {
                // Without a price of one's own, that of the page counts again.
                let text: Vec<String> = new.write().lines().filter(|l| !l.starts_with(&format!("{} =", what.word()))).map(str::to_owned).collect();
                new = Prices::of(&self.factory);
                new.read(&text.join("\n"))
            }
            (what, words) => new.put(what.map_or("currency", What::word), words),
        };
        let kept = done.and_then(|()| {
            let file = Prices::file().ok_or("There is no folder for settings")?;
            new.save(&file).map_err(|e| format!("The prices could not be kept: {e}"))
        });
        match kept {
            Ok(()) => (self.prices, self.of, self.said) = (new, Weak::new(), None),
            Err(why) => self.said = Some((why.into(), Vec::new(), true)),
        }
    }
}

fn prices_of(factory: &Factory) -> (Prices, Option<String>) {
    match Prices::file().map(|f| Prices::with_own(factory, &f)) {
        Some(Ok(prices)) => (prices, None),
        Some(Err(why)) => (Prices::of(factory), Some(why)),
        None => (Prices::of(factory), None),
    }
}

/// Where things are on the board.
fn places(board: &Board) -> HashMap<NodeId, Pt> {
    let mut all: HashMap<NodeId, Pt> = HashMap::new();
    all.extend(board.vias.iter().map(|v| (v.node, v.position)));
    all.extend(board.tracks.iter().map(|t| (t.node, ecad_geom::pt(t.start.x / 2 + t.end.x / 2, t.start.y / 2 + t.end.y / 2))));
    for f in &board.footprints {
        let pads = Rect::of(f.pads.iter().map(|p| p.position));
        let middle = ecad_geom::pt(pads.min.x / 2 + pads.max.x / 2, pads.min.y / 2 + pads.max.y / 2);
        all.insert(f.node, if f.pads.is_empty() { f.transform.translate } else { middle });
        all.extend(f.pads.iter().map(|p| (p.node, p.position)));
    }
    all
}

impl App {
    pub(crate) fn open_cost(&mut self) {
        if self.halves().all(|d| d.is_schematic()) {
            return self.tell(say!("This needs a board"), false);
        }
        self.palette = None;
        let factory = FACTORIES[0];
        let (prices, wrong) = prices_of(&factory);
        self.cost = Some(Cost {
            factory,
            prices,
            of: Weak::new(),
            seen: None,
            looking: None,
            trial: None,
            open: None,
            keep: HashSet::new(),
            stuck: Vec::new(),
            own: false,
            typing: None,
            said: wrong.map(|w| (w.into(), Vec::new(), true)),
        });
    }

    /// What the page shows, once it is there and nothing is being tried.
    pub fn cost(&self) -> Option<&[Hint]> {
        let page = self.cost.as_ref().filter(|p| p.looking.is_none() && p.trial.is_none() && p.of.strong_count() > 0)?;
        page.seen.as_ref()?.found.as_ref().ok().map(|f| f.hints.as_slice())
    }

    /// The last words of the page.
    pub fn cost_said(&self) -> Option<String> {
        self.cost.as_ref()?.said.as_ref().map(|s| s.0.english().to_owned())
    }

    fn look_for_costs(&self, page: &mut Cost, board: Arc<Board>, design: Option<Design>) {
        page.of = Arc::downgrade(&board);
        let (send, looking) = channel();
        let (wake, factory, prices) = (self.wake.clone(), page.factory, page.prices.clone());
        self.compute.pool.spawn(move || {
            let found = look(&board, design.as_ref(), &factory, &prices);
            let at = places(&board);
            let of = |h: &Hint| h.nodes.iter().filter_map(|n| at.get(n).copied()).take(MOST).collect();
            let seen = Seen {
                places: found.as_ref().map_or(Vec::new(), |f| f.hints.iter().map(of).collect()),
                mini: Mini::detailed(&board, STROKES),
                area: Rect::of(board.footprints.iter().flat_map(|f| &f.pads).map(|p| p.position)),
                found,
            };
            if send.send(Box::new(seen)).is_ok() {
                wake();
            }
        });
        page.looking = Some(looking);
    }

    fn try_cheaper(&self, page: &mut Cost, mut hint: Hint, board: Arc<Board>, design: Option<Design>) {
        hint.joins.retain(|j| !j.names.iter().any(|n| page.keep.contains(n)));
        let doc = self.halves().find(|d| !d.is_schematic());
        let know = doc.map_or_else(Settings::default, |d| Settings { case: None, ..self.power.settings(d) });
        let (send, work) = channel();
        let wake = self.wake.clone();
        page.trial = Some(Trial { work, title: hint.title.clone() });
        (page.said, page.stuck) = (None, Vec::new());
        self.compute.for_long().pool.spawn(move || {
            let done = prove(&board, design.as_ref(), &hint, &know).map(Box::new);
            if send.send(done).is_ok() {
                wake();
            }
        });
    }

    /// Puts what was proven on the board and into the schematic.
    fn take_cheaper(&mut self, done: Done) -> Result<(Said, Vec<String>), Said> {
        let Done { board, design: changes, words, notes } = done;
        let on_board = self.doc.as_ref().is_some_and(|d| !d.is_schematic());
        let (own, other) = (self.doc.as_mut(), self.other.as_mut().map(|o| &mut o.doc));
        let (half, page) = if on_board { (own, other) } else { (other, own) };
        let half = half.ok_or(say!("The board was closed meanwhile"))?;
        let drawn = match page.filter(|d| d.is_schematic() && !changes.is_empty()) {
            Some(page) => {
                let mut design = page.pages.as_ref().ok_or(say!("The board was closed meanwhile"))?.design.clone();
                let pages = ecad_table::apply(&mut design, &changes).map_err(|e| say!("This did not work: {e}"))?;
                page.take_design(design, &pages);
                true
            }
            None => changes.is_empty(),
        };
        half.take_board(board);
        self.after_change();
        self.copper_is_due();
        let words = match (drawn, changes.is_empty()) {
            (_, true) => say!("{words}. Undo takes it back"),
            (true, _) => say!("{words}. In the schematic too. Undo takes it back, on each of the two"),
            (false, _) => say!("{words}. The schematic is not open here, so change it there too"),
        };
        Ok((words, notes))
    }

    pub(crate) fn show_cost(&mut self, window: Area) {
        let Some(mut page) = self.cost.take() else { return };
        // It was closed meanwhile.
        let Some(board) = self.halves().find(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        match page.looking.as_ref().map(Receiver::try_recv) {
            Some(Ok(seen)) => (page.seen, page.looking) = (Some(seen), None),
            Some(Err(TryRecvError::Disconnected)) => return self.tell(say!("The board could not be looked at"), true),
            _ => {}
        }
        match page.trial.as_ref().map(|t| t.work.try_recv()) {
            Some(Ok(answer)) => {
                page.trial = None;
                let is_old = !std::ptr::eq(page.of.as_ptr(), Arc::as_ptr(&board));
                page.said = Some(match answer {
                    Ok(_) if is_old => (say!("The board was changed meanwhile, so try it again"), Vec::new(), true),
                    Ok(done) => match self.take_cheaper(*done) {
                        Ok((words, notes)) => (words, notes, false),
                        Err(why) => (why, Vec::new(), true),
                    },
                    Err(no) => {
                        let at = places(&board);
                        page.stuck = no.nodes.iter().filter_map(|n| at.get(n).copied()).collect();
                        (say!("Nothing was changed. {}", no.words), Vec::new(), true)
                    }
                });
            }
            Some(Err(TryRecvError::Disconnected)) => {
                page.trial = None;
                page.said = Some((say!("This could not be tried"), Vec::new(), true));
            }
            _ => {}
        }
        // It may be another one now.
        let Some(board) = self.halves().find(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        if page.looking.is_none() && page.trial.is_none() && !std::ptr::eq(page.of.as_ptr(), Arc::as_ptr(&board)) {
            let design = self.drawing();
            self.look_for_costs(&mut page, board.clone(), design);
        }

        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let mut close = false;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match (key, &mut page.typing) {
                (Key::Escape, Some(_)) => page.typing = None,
                (Key::Enter | Key::Tab, Some(_)) => page.settle(),
                (key, Some((_, line))) => {
                    line.key(key, self.ui.input.mods);
                }
                (Key::Enter | Key::Escape, None) => close = true,
                _ => {}
            }
        }
        let (w, h) = (1160.0f32.min(window.w - 24.0), 720.0f32.min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let quiet = text(theme::BODY, theme::QUIET);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        self.ui.text(rest.cut_top(22.0), Side::Left, crate::app::Command::Cost.name(), head);
        let words = say!("What makes this board and putting its parts on dearer than they have to be. What is changed here is \
                     checked and simulated first");
        let used = self.ui.paragraph(Area::new(rest.x, rest.y + 2.0, rest.w, 40.0), words, 18.0, quiet);
        rest.cut_top(used + 16.0);
        let mut foot = rest.cut_bottom(52.0);
        rest.cut_bottom(12.0);
        let side = rest.cut_right(LIST.min(rest.w * 0.62));
        rest.cut_right(20.0);
        self.ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);

        let seen = page.seen.take();
        let mut wanted = None;
        match &seen {
            Some(seen) => {
                picture(&mut self.ui, rest.inset(12.0, 12.0), &page, seen);
                wanted = list(&mut self.ui, side, &mut page, seen);
            }
            None => _ = self.ui.text(rest, Side::Center, say!("Looking for what costs extra…"), quiet),
        }
        if let Some(hint) = wanted
            && !self.refuses()
        {
            let design = self.drawing();
            self.try_cheaper(&mut page, hint, board, design);
        }

        close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0).inset(0.0, 9.0));
        foot.cut_right(12.0);
        told(&mut self.ui, foot, &page);
        // A look that went on is newer.
        page.seen = page.seen.or(seen);
        if !close {
            self.cost = Some(page);
        }
    }
}

impl Cost {
    pub(crate) fn is_typing(&self) -> bool {
        self.typing.is_some()
    }
}

/// What was done, or what goes on.
fn told(ui: &mut Ui, mut foot: Area, page: &Cost) {
    let small = text(theme::SMALL, theme::QUIET);
    if let Some(t) = &page.trial {
        let words = say!("Trying it on a copy: {}. All checks and the simulation run again…", t.title);
        ui.text(foot, Side::Left, &words, small);
        return;
    }
    match &page.said {
        Some((words, notes, is_bad)) => {
            let color = if *is_bad { theme::WARNING } else { theme::TEXT };
            let most = if notes.is_empty() { 3 } else { 2 };
            for line in ui.wrapped(words, foot.w, most, text(theme::SMALL, color)) {
                ui.text(foot.cut_top(16.0), Side::Left, &line, text(theme::SMALL, color));
            }
            let notes: Vec<&str> = notes.iter().map(String::as_str).collect();
            for line in ui.wrapped(notes.join(". "), foot.w, 2, small) {
                ui.text(foot.cut_top(16.0), Side::Left, &line, small);
            }
        }
        None if page.looking.is_some() && page.seen.is_none() => {}
        None => {
            let words = match page.prices.told() {
                Some((page, day)) => say!("Amounts are from {page}, read on {day}. They change, so yours count more"),
                None => say!("This factory tells no amounts on its pages. Type in what yours wants"),
            };
            let lines = ui.wrapped(words, foot.w, 2, small);
            foot.cut_top((foot.h - 16.0 * lines.len() as f32) / 2.0);
            for line in lines {
                ui.text(foot.cut_top(16.0), Side::Left, &line, small);
            }
        }
    }
}

/// The board with what the open hint is about, and with what stood in the way.
fn picture(ui: &mut Ui, area: Area, page: &Cost, seen: &Seen) {
    let hints = seen.found.as_ref().map_or(&[][..], |f| &f.hints);
    let open = page.open.as_ref().and_then(|o| hints.iter().position(|h| h.title == *o));
    over(ui, area, seen.area, seen.mini.as_ref(), |ui, at, _| {
        let places = open.and_then(|i| seen.places.get(i)).filter(|p| !p.is_empty());
        if places.is_none() && page.stuck.is_empty() {
            return;
        }
        ui.fill(area, 0.0, theme::GROUND.fade(0.55));
        // Small ones where there are many.
        let r = if places.is_some_and(|p| p.len() > 150) { 2.5 } else { 5.0 };
        for p in places.into_iter().flatten() {
            let [x, y] = at(*p);
            ui.frame(Area::new(x - r, y - r, 2.0 * r, 2.0 * r), r, ui.light, theme::GROUND);
        }
        for p in &page.stuck {
            let [x, y] = at(*p);
            ui.line([x - 5.0, y - 5.0], [x + 5.0, y + 5.0], 2.0, theme::WARNING);
            ui.line([x - 5.0, y + 5.0], [x + 5.0, y - 5.0], 2.0, theme::WARNING);
        }
    });
}

/// All hints, the factory and its prices. Gives the one that is to be tried.
fn list(ui: &mut Ui, mut area: Area, page: &mut Cost, seen: &Seen) -> Option<Hint> {
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    let choices: Vec<(Said, usize)> = FACTORIES.iter().enumerate().map(|(i, f)| (Said::name(f.name), i)).collect();
    let now = FACTORIES.iter().position(|f| f.name == page.factory.name).unwrap_or(0);
    if let Some(i) = ui.one_of("factory", area.cut_top(32.0), &choices, now).filter(|i| *i != now) {
        page.settle();
        page.factory = FACTORIES[i];
        let (prices, wrong) = prices_of(&page.factory);
        (page.prices, page.of, page.stuck) = (prices, Weak::new(), Vec::new());
        page.said = wrong.map(|w| (w.into(), Vec::new(), true));
    }
    area.cut_top(8.0);
    let mut wanted = None;
    let is_busy = page.trial.is_some() || page.looking.is_some();
    ui.scrolled("cost", area, |ui, mut inside| {
        let top = inside.y;
        inside.w -= 10.0;
        let found = match &seen.found {
            Ok(found) => found,
            Err(why) => {
                for line in ui.wrapped(Said::from(why.clone()), inside.w, 6, body) {
                    ui.text(inside.cut_top(STEP), Side::Left, &line, body);
                }
                return inside.y - top;
            }
        };
        for why in &found.cannot {
            let words = say!("It can't make this: {why}");
            for line in ui.wrapped(&words, inside.w, 3, text(theme::SMALL, theme::WARNING)) {
                ui.text(inside.cut_top(16.0), Side::Left, &line, text(theme::SMALL, theme::WARNING));
            }
            inside.cut_top(6.0);
        }
        if found.hints.is_empty() {
            let words = say!("Nothing makes this board dearer than it has to be, as far as this can tell");
            for line in ui.wrapped(words, inside.w, 3, body) {
                ui.text(inside.cut_top(STEP + 2.0), Side::Left, &line, body);
            }
        }
        for h in &found.hints {
            let is_open = page.open.as_deref() == Some(&h.title);
            if hint(ui, &mut inside, page, h, is_open, is_busy) {
                wanted = Some(h.clone());
            }
        }
        inside.cut_top(6.0);
        let words = say!("{} kinds of parts to buy. Limits of {} as read on {}", found.kinds, page.factory.name, page.factory.read);
        ui.text(inside.cut_top(20.0), Side::Left, &words, small);
        if ui.check("own prices", inside.cut_top(26.0), say!("Prices of my own factory"), page.own) {
            page.own = !page.own;
        }
        if page.own {
            prices(ui, &mut inside, page);
        }
        inside.y - top
    });
    wanted
}

/// One hint. A click opens it. Says whether it is to be tried.
fn hint(ui: &mut Ui, inside: &mut Area, page: &mut Cost, h: &Hint, is_open: bool, is_busy: bool) -> bool {
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    let row = inside.cut_top(32.0);
    let r = ui.sense(id(h.title.as_str()), row);
    let back = if is_open { theme::PRESSED } else { theme::HOVER.fade(if r.hovered { 1.0 } else { 0.0 }) };
    ui.fill(row, theme::SMALL_RADIUS, back);
    let mut line = row.inset(8.0, 0.0);
    match h.saves {
        Some(s) => _ = ui.text(line.cut_right(130.0), Side::Right, say!("about {}", page.prices.words(s)), body),
        None => _ = ui.text(line.cut_right(130.0), Side::Right, say!("costs extra"), text(theme::BODY, theme::QUIET)),
    }
    ui.text(line, Side::Left, Said::from(h.title.clone()), if is_open { body.semibold() } else { body });
    if r.clicked {
        page.open = (!is_open).then(|| h.title.clone());
        page.stuck.clear();
    }
    inside.cut_top(2.0);
    if !is_open {
        return false;
    }
    let mut own = inside.inset(8.0, 0.0);
    let from = own.y;
    own.cut_top(4.0);
    for line in ui.wrapped(Said::from(h.text.clone()), own.w, 12, small) {
        ui.text(own.cut_top(16.0), Side::Left, &line, small);
    }
    if let Some(s) = &h.step {
        let words = say!("This is {}: {}", s.stage().words(), s.scale());
        for line in ui.wrapped(&words, own.w, 2, text(theme::SMALL, theme::TEXT)) {
            ui.text(own.cut_top(17.0), Side::Left, &line, text(theme::SMALL, theme::TEXT));
        }
    }
    for row in &h.rows {
        for line in ui.wrapped(Said::from(row.clone()), own.w, 4, small) {
            ui.text(own.cut_top(16.0), Side::Left, &line, small);
        }
        own.cut_top(3.0);
    }
    for j in &h.joins {
        let on = !j.names.iter().any(|n| page.keep.contains(n));
        let names = ecad_table::short(&j.names);
        let words = Said::from(j.words());
        if ui.check(format!("join {names}"), own.cut_top(24.0), &words, on) {
            match on {
                true => page.keep.extend(j.names.iter().cloned()),
                false => page.keep.retain(|n| !j.names.contains(n)),
            }
        }
    }
    let is_any = h.joins.is_empty() || h.joins.iter().any(|j| !j.names.iter().any(|n| page.keep.contains(n)));
    let mut go = false;
    if h.can_change() && is_any {
        own.cut_top(6.0);
        let mut button = own.cut_top(30.0);
        if is_busy {
            ui.text(button, Side::Left, say!("One moment…"), small);
        } else {
            go = ui.main_button(say!("Change it if it does no harm"), button.cut_left(230.0));
        }
    }
    own.cut_top(10.0);
    inside.cut_top(own.y - from);
    go
}

/// What one's own factory wants. What is not typed in is from a page or open.
fn prices(ui: &mut Ui, inside: &mut Area, page: &mut Cost) {
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    ui.text(inside.cut_top(20.0), Side::Left, say!("For one order. They are kept for all boards"), small);
    let all = [None].into_iter().chain(What::ALL.into_iter().map(Some));
    for what in all {
        let mut row = inside.cut_top(30.0).inset(0.0, 2.0);
        let name = what.map_or("Currency", What::name);
        ui.text(row.cut_left(210.0), Side::Left, Said::known(name), body);
        let field = row.cut_left(120.0);
        let r = ui.sense(id(("price field", name)), field);
        let is_now = page.typing.as_ref().is_some_and(|t| t.0 == what);
        ui.frame(field, theme::SMALL_RADIUS, theme::FIELD, if is_now { ui.light } else { theme::CONTROL });
        let shown = match what {
            Some(w) => page.prices.get(w).map_or(String::new(), |v| ((v * 1e4).round() / 1e4).to_string()),
            None => page.prices.currency.clone(),
        };
        let inner = field.inset(8.0, 0.0);
        if let Some((_, line)) = page.typing.as_mut().filter(|_| is_now) {
            ui.typed(id(("price typed", name)), inner, line, 20.0, body);
            // A click elsewhere is an answer, too.
            if ui.input.pressed.is_some() && !r.hovered {
                page.settle();
            }
        } else {
            let is_own = what.is_none_or(|w| page.prices.is_own(w));
            ui.text(inner, Side::Left, Said::name(shown.clone()), if is_own { body } else { text(theme::BODY, theme::QUIET) });
            if r.clicked {
                page.settle();
                page.typing = Some((what, Line::new(shown)));
            }
        }
        let note = match what {
            Some(w) if page.prices.is_own(w) => say!("yours"),
            Some(w) if page.prices.get(w).is_some() => say!("from its page"),
            Some(_) => say!("not known"),
            None => Said::default(),
        };
        row.cut_left(12.0);
        ui.text(row, Side::Left, &note, small);
    }
}
