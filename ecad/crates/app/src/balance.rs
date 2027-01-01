//! Copper spread evenly: how much of each layer it covers and where it is missing, and dots that fill it.

use ecad_say::{Said, say};
use crate::app::App;
use crate::document::layer_title;
use crate::input::Key;
use crate::pins::over;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, id, text};
use ecad_balance::{LOTS, Look, Plan, Sheet, Way, Wish, plan, put, title};
use ecad_board::{Board, Layer};
use ecad_geom::{Nm, Rect, format_mm};
use ecad_scene::Surface;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const LIST: f32 = 400.0;
/// Steps of the colour from bare to full. Tiles beside each other with the same one are drawn as one.
const STEPS: f32 = 20.0;

struct Found {
    /// Nothing if the board has no closed edge.
    plan: Option<Plan>,
    /// How this board gets its dots if nobody chooses.
    usual: Way,
    /// What each layer is called.
    names: Vec<(Layer, String)>,
}

impl Found {
    fn name(&self, layer: Layer) -> String {
        self.names.iter().find(|n| n.0 == layer).map_or_else(|| layer.name(), |n| n.1.clone())
    }
}

/// The page.
pub struct Balance {
    wish: Wish,
    /// What the dots on the board were made with, if it was here.
    done: Option<Wish>,
    /// The board it is about. A changed one is looked at again.
    of: Weak<Board>,
    found: Option<Box<Found>>,
    looking: Option<Receiver<Box<Found>>>,
    /// The layer in the picture. Until somebody chooses, the first that gets dots.
    shown: Option<Layer>,
    /// The numbers are shown.
    exact: bool,
    /// What was done, or what went wrong with it.
    said: Option<(Said, bool)>,
}

impl App {
    pub(crate) fn open_balance(&mut self) {
        let Some(doc) = self.halves().find(|d| !d.is_schematic()) else {
            return self.tell(say!("This needs a board"), false);
        };
        if doc.board.tracks.is_empty() {
            let words = say!("Finish the tracks first. The dots fill the room that they leave");
            return self.tell(words.to_owned(), false);
        }
        self.palette = None;
        self.balance = Some(Balance {
            wish: Wish::default(),
            done: None,
            of: Weak::new(),
            found: None,
            looking: None,
            shown: None,
            exact: false,
            said: None,
        });
    }

    /// What the page shows, once it is there.
    pub fn balance(&self) -> Option<&Plan> {
        let page = self.balance.as_ref().filter(|p| p.looking.is_none())?;
        page.found.as_ref()?.plan.as_ref()
    }

    fn look_for_bare(&self, page: &mut Balance, board: Arc<Board>) {
        page.of = Arc::downgrade(&board);
        let (send, looking) = channel();
        let (wake, wish) = (self.wake.clone(), page.wish.clone());
        self.compute.pool.spawn(move || {
            let copper = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper());
            let found = Found {
                names: copper.map(|l| (l, layer_title(l, Some(&title(&board, l))))).collect(),
                usual: Way::of(&board),
                plan: plan(&board, &wish),
            };
            if send.send(Box::new(found)).is_ok() {
                wake();
            }
        });
        page.looking = Some(looking);
    }

    pub(crate) fn show_balance(&mut self, window: Area) {
        let Some(mut page) = self.balance.take() else { return };
        // It was closed meanwhile.
        let Some(board) = self.halves().find(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        match page.looking.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => (page.found, page.looking) = (Some(found), None),
            Some(Err(TryRecvError::Disconnected)) => {
                return self.tell(say!("The copper could not be looked at"), true);
            }
            _ => {}
        }
        // The areas with dots are filled by themselves soon after they came.
        if !std::ptr::eq(page.of.as_ptr(), Arc::as_ptr(&board)) {
            self.look_for_bare(&mut page, board);
        }
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut go, mut close) = (false, false);
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter => go = true,
                Key::Escape => close = true,
                _ => {}
            }
        }
        let (w, h) = (1080.0f32.min(window.w - 24.0), 680.0f32.min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        let quiet = text(theme::BODY, theme::QUIET);
        self.ui.text(rest.cut_top(22.0), Side::Left, ecad_say::Word(crate::app::Command::Balance.name()), head);
        let words = say!("Where a layer is bare, tracks get too thick in the bath, and the board bends in the oven. Dots of \
                     copper that touch nothing help");
        self.ui.text(rest.cut_top(22.0), Side::Left, words, quiet);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(14.0);
        let side = rest.cut_right(LIST.min(rest.w * 0.6));
        rest.cut_right(24.0);
        self.ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);

        let old = page.wish.clone();
        let is_busy = page.looking.is_some();
        let found = page.found.take();
        match found.as_ref().map(|f| (f, &f.plan)) {
            Some((found, Some(plan))) => {
                let first = plan.added.first().map(|a| a.layer).or(plan.look.sheets.first().map(|s| s.layer));
                let shown = page.shown.or(first).unwrap_or(Layer::F_CU);
                picture(&mut self.ui, rest.inset(12.0, 12.0), plan, shown);
                list(&mut self.ui, side, &mut page, found, plan, shown);
            }
            Some(_) => {
                let words = say!("The edge of the board is not closed. Close it first");
                self.ui.text(rest, Side::Center, words, quiet);
            }
            None => _ = self.ui.text(rest, Side::Center, say!("Looking at the copper of each layer…"), quiet),
        }
        let again = old != page.wish;
        if again {
            // The next look is about these.
            (page.of, page.said) = (Weak::new(), None);
        }

        let is_ready = !is_busy && !again;
        let plan = found.as_ref().and_then(|f| f.plan.as_ref());
        let count = plan.map_or(0, Plan::dots);
        let has_dots = plan.is_some_and(|p| p.now.is_some());
        let is_open = count > 0 && !(has_dots && page.done.as_ref() == Some(&page.wish));
        if let Some(plan) = plan.filter(|_| is_ready) {
            let mut done = false;
            if is_open {
                let label = match count {
                    _ if has_dots => say!("Renew the dots"),
                    1 => say!("Add 1 dot"),
                    _ => say!("Add {count} dots"),
                };
                if self.ui.main_button(&label, foot.cut_right(170.0)) || go {
                    done = true;
                    let words = match plan.way {
                        Way::Areas => say!("Added. They go around whatever you change later. Undo takes them back"),
                        Way::Drawn => say!("Added. Undo takes them back"),
                    };
                    page.said = Some(match self.change_dots(|e| put(e, plan)) {
                        Ok(()) => (words, false),
                        Err(e) => (e.into(), true),
                    });
                    page.done = Some(page.wish.clone());
                }
            } else {
                close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0)) || go;
            }
            foot.cut_right(8.0);
            if has_dots && !done {
                if self.ui.side_button("no dots", foot.cut_right(140.0), say!("Take them away")) {
                    page.said = Some(match self.change_dots(|e| ecad_balance::clear(e).map(|_| ())) {
                        Ok(()) => (say!("The dots are gone. Undo brings them back"), false),
                        Err(e) => (e.into(), true),
                    });
                    page.done = None;
                }
                foot.cut_right(8.0);
            }
        }
        if is_open || !is_ready || plan.is_none() {
            close |= self.ui.side_button("Cancel", foot.cut_right(90.0), say!("Close"));
        }
        let small = text(theme::SMALL, theme::QUIET);
        match &page.said {
            _ if !is_ready && found.is_some() => _ = self.ui.text(foot, Side::Left, say!("Looking again…"), small),
            Some((words, is_bad)) => {
                let color = if *is_bad { theme::ERROR } else { theme::TEXT };
                self.ui.text(foot, Side::Left, words, text(theme::SMALL, color));
            }
            None if is_open && plan.is_some_and(|p| p.way == Way::Drawn) => {
                let words = say!("These dots stay where they are. Add them when the tracks are finished");
                self.ui.text(foot, Side::Left, words, small);
            }
            None => {}
        }
        // A look that went on is newer.
        page.found = page.found.or(found);
        if !close {
            self.balance = Some(page);
        }
    }

    fn change_dots(
        &mut self,
        change: impl FnOnce(&mut ecad_board::Edit) -> Result<(), ecad_board::EditError>,
    ) -> Result<(), String> {
        let shown = self.doc.as_ref().is_some_and(|d| !d.is_schematic());
        let doc = if shown { self.doc.as_mut() } else { self.other.as_mut().map(|o| &mut o.doc) };
        let doc = doc.ok_or(say!("The board was closed meanwhile"))?;
        let done = doc.change(ecad_balance::LABEL, |e| change(e).map(|_| None));
        done.map_err(|e| say!("The dots could not be changed: {e}"))?;
        self.after_change();
        self.copper_is_due();
        Ok(())
    }
}

fn color_of(layer: Layer, share: f32) -> Color {
    theme::PANEL.mix(theme::surface(Surface::Layer(layer)), share.clamp(0.0, 1.0))
}

/// One layer: the more copper around a place, the stronger its colour. With the dots that would come.
fn picture(ui: &mut Ui, mut area: Area, plan: &Plan, layer: Layer) {
    let look = &plan.look;
    let Some(sheet) = look.sheet(layer) else { return };
    let small = text(theme::SMALL, theme::QUIET);
    let mut key = area.cut_bottom(20.0);
    area.cut_bottom(6.0);
    for (share, words) in [(0.0, say!("bare")), (0.4, say!("40 %, good")), (1.0, say!("all copper"))] {
        let at = key.cut_left(20.0);
        let box_ = Area::new(at.x, at.y + at.h / 2.0 - 6.0, 12.0, 12.0);
        ui.frame(box_, 2.0, color_of(layer, share), theme::CONTROL);
        let wide = ui.width(&words, small);
        ui.text(key.cut_left(wide + 18.0), Side::Left, words, small);
    }
    if look.across == 0 {
        return;
    }
    let step = |t: f32| if t < 0.0 { -1.0 } else { (t * STEPS).round() };
    let mut seen = Rect::EMPTY;
    let (first, last) = (look.place(0), look.place(sheet.tiles.len() - 1));
    seen.add(first.min);
    seen.add(last.max);
    let added = plan.added.iter().find(|a| a.layer == layer);
    over(ui, area, seen, None, |ui, at, k| {
        for (y, row) in sheet.tiles.chunks(look.across).enumerate() {
            let mut x = 0;
            while x < row.len() {
                let (from, now) = (x, step(row[x]));
                while x < row.len() && step(row[x]) == now {
                    x += 1;
                }
                if now >= 0.0 {
                    let [a, b] = [look.place(y * look.across + from).min, look.place(y * look.across + x - 1).max];
                    let ([ax, ay], [bx, by]) = (at(a), at(b));
                    ui.fill(Area::new(ax, ay, bx - ax, by - ay), 0.0, color_of(layer, now / STEPS));
                }
            }
        }
        if let Some(a) = added {
            let size = ((f64::from(a.size) * k) as f32).max(1.0);
            let round = if a.is_square { 0.0 } else { size / 2.0 };
            for d in &a.dots {
                let [x, y] = at(*d);
                ui.fill(Area::new(x - size / 2.0, y - size / 2.0, size, size), round, theme::TEXT);
            }
        }
    });
}

fn percent(share: f64) -> String {
    format!("{:.0} %", 100.0 * share)
}

/// What a layer has now, and what the dots make of it.
fn told(plan: &Plan, sheet: &Sheet, name: impl Fn(Layer) -> String) -> (Said, Said) {
    let layer = sheet.layer;
    let dots = plan.added.iter().find(|a| a.layer == layer);
    let now = plan.now.as_ref().and_then(|n: &Look| n.sheet(layer)).filter(|s| s.share > sheet.share + 0.005);
    let share = match (now, dots) {
        (Some(now), _) => say!("{} with its dots", percent(now.share)),
        (None, Some(a)) => say!("{} to about {}", percent(a.before), percent(a.after)),
        _ => percent(sheet.share).into(),
    };
    let below = match (dots, sheet.says(name)) {
        (Some(a), _) => {
            let kind = if a.is_square { say!("squares") } else { say!("dots") };
            say!("{} {kind} of {} mm, {} mm apart", a.dots.len(), format_mm(a.size), format_mm(a.gap))
        }
        _ if plan.full.contains(&layer) => say!("No room for dots: tracks, or lines that need room around them"),
        (None, Some(why)) if sheet.need.is_some() => (why[..1].to_uppercase() + &why[1..]).into(),
        _ if sheet.share < LOTS => say!("Fine as it is"),
        _ => say!("A lot, as a ground should have"),
    };
    (share, below)
}

/// All layers with what they have, those that get dots ticked, and the numbers.
fn list(ui: &mut Ui, area: Area, page: &mut Balance, found: &Found, plan: &Plan, shown: Layer) {
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    let ticked: Vec<Layer> = plan.added.iter().map(|a| a.layer).chain(plan.full.iter().copied()).collect();
    ui.scrolled("balance", area, |ui, mut inside| {
        let top = inside.y;
        inside.w -= 10.0;
        ui.text(inside.cut_top(22.0), Side::Left, "LAYERS THAT GET DOTS", small.semibold());
        for s in &plan.look.sheets {
            let mut row = inside.cut_top(42.0);
            let name = found.name(s.layer);
            let on = page.wish.layers.as_ref().unwrap_or(&ticked).contains(&s.layer);
            let mut tick = row.cut_left(26.0);
            if ui.check(&format!("dots {name}"), tick.cut_top(24.0), "", on) {
                let mut all = page.wish.layers.clone().unwrap_or_else(|| ticked.clone());
                if on { all.retain(|l| *l != s.layer) } else { all.push(s.layer) }
                page.wish.layers = Some(all);
                page.shown = Some(s.layer);
            }
            let r = ui.sense(id(("balance layer", &name)), row);
            if r.clicked {
                page.shown = Some(s.layer);
            }
            let is_shown = shown == s.layer;
            let back = if is_shown { theme::PRESSED } else { theme::HOVER.fade(if r.hovered { 1.0 } else { 0.0 }) };
            ui.fill(row, theme::SMALL_RADIUS, back);
            let mut row = row.inset(8.0, 3.0);
            let (share, below) = told(plan, s, |l| found.name(l));
            let mut line = row.cut_top(20.0);
            ui.text(line.cut_right(170.0), Side::Right, &share, body);
            ui.text(line, Side::Left, &name, if is_shown { body.semibold() } else { body });
            ui.text(row, Side::Left, &below, small);
            inside.cut_top(2.0);
        }
        inside.cut_top(10.0);
        if ui.check("numbers", inside.cut_top(24.0), say!("Numbers as my board house wants them"), page.exact) {
            page.exact = !page.exact;
        }
        if page.exact {
            numbers(ui, &mut inside, page, found.usual);
        }
        inside.y - top
    });
}

fn numbers(ui: &mut Ui, inside: &mut Area, page: &mut Balance, usual: Way) {
    let wish = &mut page.wish;
    let goal = wish.goal.map_or(say!("by itself"), |g| percent(g).into());
    match row(ui, inside, "goal", say!("How much of a layer to cover"), &goal) {
        0 => {}
        by => {
            let to = (wish.goal.unwrap_or(0.4) + f64::from(by) * 0.05).clamp(0.1, LOTS);
            wish.goal = Some((to * 100.0).round() / 100.0);
        }
    }
    let step: Nm = 100_000;
    let size = say!("{} mm", format_mm(wish.size));
    wish.size = (wish.size + step * row(ui, inside, "size", say!("How wide a dot is"), &size)).clamp(3 * step, 50 * step);
    let apart = say!("{} mm", format_mm(wish.apart));
    let by = row(ui, inside, "apart", say!("From a dot to everything else"), &apart);
    wish.apart = (wish.apart + step * by).clamp(2 * step, 50 * step);
    if usual == Way::Areas {
        let is_drawn = wish.way == Some(Way::Drawn);
        if ui.check("drawn", inside.cut_top(24.0), say!("Draw each dot, so that KiCad 10 can read them"), is_drawn) {
            wish.way = if is_drawn { None } else { Some(Way::Drawn) };
        }
    }
}

/// A number with a button at each side. Says how it should change.
fn row(ui: &mut Ui, inside: &mut Area, name: &str, words: impl ecad_say::Say, value: impl ecad_say::Say) -> i32 {
    let mut row = inside.cut_top(26.0);
    row.cut_left(26.0);
    let more = ui.side_button(&format!("more {name}"), row.cut_right(26.0).inset(0.0, 1.0), "+");
    ui.text(row.cut_right(74.0), Side::Center, value, text(theme::BODY, theme::TEXT));
    let less = ui.side_button(&format!("less {name}"), row.cut_right(26.0).inset(0.0, 1.0), "–");
    ui.text(row, Side::Left, words, text(theme::BODY, theme::QUIET));
    i32::from(more) - i32::from(less)
}
