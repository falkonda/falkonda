//! Holes drilled back: which plated holes go on beyond the last layer of a fast signal, which of them are worth a
//! second drill from outside, and how fast the signals are.

use ecad_say::{Said, say};
use crate::app::App;
use crate::document::layer_title;
use crate::input::Key;
use crate::mini::Mini;
use crate::pins::{STROKES, over};
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_backdrill::{Kind, LABEL, Plan, Verdict, Wish, clear, plan, put, stands};
use ecad_balance::title;
use ecad_board::{Board, Edit, EditError, Layer, NetId};
use ecad_geom::{Nm, Rect, format_mm};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

const LIST: f32 = 400.0;
/// What signals usually run at, in bits per second.
const SPEEDS: [f64; 13] =
    [1e9, 1.6e9, 2.5e9, 3.2e9, 5e9, 6.4e9, 8e9, 10e9, 16e9, 20e9, 25e9, 32e9, 56e9];

/// Slower ones stand holes that are longer than any board is thick.
const FAST: f64 = 1e9;

struct Found {
    plan: Plan,
    mini: Option<Mini>,
    /// The part of the board that has pads.
    seen: Rect,
    /// What each layer is called.
    layers: Vec<(Layer, Said)>,
    nets: Vec<String>,
}

impl Found {
    fn layer(&self, layer: Layer) -> Said {
        self.layers.iter().find(|n| n.0 == layer).map_or_else(|| Said::name(layer.name()), |n| n.1.clone())
    }

    fn net(&self, net: NetId) -> String {
        crate::facts::connected(&self.nets[net.0 as usize]).into_owned()
    }
}

/// The page.
pub struct Backdrill {
    wish: Wish,
    /// What the holes on the board were drilled with, if it was here.
    done: Option<Wish>,
    /// The board it is about. A changed one is looked at again.
    of: Weak<Board>,
    /// Nets that were selected on the board.
    selected: HashSet<String>,
    found: Option<Box<Found>>,
    looking: Option<Receiver<Box<Found>>>,
    /// The numbers are shown.
    exact: bool,
    /// What was done, or what went wrong with it.
    said: Option<(Said, bool)>,
}

/// A distance that a person can change, and how it is called.
type Exact = (Said, fn(&mut Wish) -> &mut Nm);

const EXACT: [Exact; 3] = [
    (say!("Wider than the hole by"), |w| &mut w.wider),
    (say!("From this drill to other copper"), |w| &mut w.apart),
    (say!("Left before the layer that stays"), |w| &mut w.spare),
];

impl App {
    pub(crate) fn open_backdrill(&mut self) {
        let Some(doc) = self.halves().find(|d| !d.is_schematic()) else {
            return self.tell(say!("This needs a board"), false);
        };
        if doc.board.tracks.is_empty() {
            let words = say!("Finish the tracks first. Which part of a hole is needed depends on them");
            return self.tell(words.to_owned(), false);
        }
        if doc.board.layers.iter().filter(|l| l.layer.is_copper()).count() < 3 {
            let words = say!("This board has two layers, so its signals use the whole length of each hole");
            return self.tell(words.to_owned(), false);
        }
        let nets = doc.selection.iter().map(|t| doc.net_of(*t)).filter(|n| *n != NetId::NONE);
        let selected = nets.map(|n| doc.board.nets[n.0 as usize].clone()).collect();
        self.palette = None;
        self.backdrill = Some(Backdrill {
            wish: Wish::default(),
            done: None,
            of: Weak::new(),
            selected,
            found: None,
            looking: None,
            exact: false,
            said: None,
        });
    }

    /// What the page shows, once it is there.
    pub fn backdrill(&self) -> Option<&Plan> {
        let page = self.backdrill.as_ref().filter(|p| p.looking.is_none())?;
        page.found.as_ref().map(|f| &f.plan)
    }

    fn look_for_ends(&self, page: &mut Backdrill, board: Arc<Board>) {
        page.of = Arc::downgrade(&board);
        let (send, looking) = channel();
        let (wake, wish) = (self.wake.clone(), page.wish.clone());
        self.compute.pool.spawn(move || {
            let copper = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper());
            let found = Found {
                mini: Mini::detailed(&board, STROKES),
                seen: Rect::of(board.footprints.iter().flat_map(|f| &f.pads).map(|p| p.position)),
                layers: copper.map(|l| (l, layer_title(l, Some(&title(&board, l))))).collect(),
                nets: board.nets.clone(),
                plan: plan(&board, &wish),
            };
            if send.send(Box::new(found)).is_ok() {
                wake();
            }
        });
        page.looking = Some(looking);
    }

    pub(crate) fn show_backdrill(&mut self, window: Area) {
        let Some(mut page) = self.backdrill.take() else { return };
        // It was closed meanwhile.
        let Some(board) = self.halves().find(|d| !d.is_schematic()).map(|d| d.board.clone()) else { return };
        match page.looking.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => (page.found, page.looking) = (Some(found), None),
            Some(Err(TryRecvError::Disconnected)) => {
                return self.tell(say!("The holes could not be looked at"), true);
            }
            _ => {}
        }
        if page.looking.is_none() && !std::ptr::eq(page.of.as_ptr(), Arc::as_ptr(&board)) {
            self.look_for_ends(&mut page, board);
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
        self.ui.text(rest.cut_top(22.0), Side::Left, ecad_say::Word(crate::app::Command::Backdrill.name()), head);
        let words = say!("A signal that leaves a hole halfway runs on to its end and comes back as an echo. A wider drill \
                     from outside takes that end away");
        self.ui.text(rest.cut_top(22.0), Side::Left, words, quiet);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(14.0);
        let side = rest.cut_right(LIST.min(rest.w * 0.6));
        rest.cut_right(24.0);
        self.ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);

        let old = page.wish.clone();
        let found = page.found.take();
        match &found {
            Some(found) => {
                picture(&mut self.ui, rest.inset(12.0, 12.0), found);
                list(&mut self.ui, side, &mut page, found);
            }
            None => _ = self.ui.text(rest, Side::Center, say!("Working out what the ends of the holes do…"), quiet),
        }
        let again = old != page.wish;
        if again {
            // The next look is about these.
            (page.of, page.said) = (Weak::new(), None);
        }

        let is_ready = page.looking.is_none() && !again;
        let plan = found.as_ref().map(|f| &f.plan);
        let count = plan.map_or(0, |p| p.drilled().count());
        let has_some = plan.is_some_and(|p| p.now > 0);
        let is_open = count > 0 && !(has_some && page.done.as_ref() == Some(&page.wish));
        if let Some(plan) = plan.filter(|_| is_ready) {
            let mut done = false;
            if is_open {
                let label = match count {
                    1 => say!("Drill 1 hole back"),
                    _ => say!("Drill {count} holes back"),
                };
                if self.ui.main_button(&label, foot.cut_right(170.0)) || go {
                    done = true;
                    let words = say!("Done. The files for the board house have a drill file for each depth. Undo takes it back");
                    page.said = Some(match self.change_ends(|e| put(e, plan)) {
                        Ok(()) => (words, false),
                        Err(e) => (e.into(), true),
                    });
                    page.done = Some(page.wish.clone());
                }
            } else {
                close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0)) || go;
            }
            foot.cut_right(8.0);
            if has_some && !done {
                if self.ui.side_button("no drilling", foot.cut_right(170.0), say!("Leave all holes whole")) {
                    page.said = Some(match self.change_ends(|e| clear(e).map(|_| ())) {
                        Ok(()) => (say!("No hole is drilled back any more. Undo brings it back"), false),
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
            None if is_open && plan.is_some_and(|p| p.raises) => {
                let words = say!("The file becomes one of KiCad 10. Older ones don't know such holes");
                self.ui.text(foot, Side::Left, words, small);
            }
            None => {}
        }
        // A look that went on is newer.
        page.found = page.found.or(found);
        if !close {
            self.backdrill = Some(page);
        }
    }

    fn change_ends(&mut self, change: impl FnOnce(&mut Edit) -> Result<(), EditError>) -> Result<(), String> {
        let shown = self.doc.as_ref().is_some_and(|d| !d.is_schematic());
        let doc = if shown { self.doc.as_mut() } else { self.other.as_mut().map(|o| &mut o.doc) };
        let doc = doc.ok_or(say!("The board was closed meanwhile"))?;
        let done = doc.change(LABEL, |e| change(e).map(|_| None));
        done.map_err(|e| say!("The holes could not be changed: {e}"))?;
        self.after_change();
        // Poured areas keep away from the wider drill.
        self.copper_is_due();
        Ok(())
    }
}

/// The board with the holes that are drilled, and those where there is no room for it.
fn picture(ui: &mut Ui, mut area: Area, found: &Found) {
    let small = text(theme::SMALL, theme::QUIET);
    let mut key = area.cut_bottom(20.0);
    area.cut_bottom(6.0);
    for (is_drilled, words) in [(true, say!("drilled back")), (false, say!("too long, but it has to stay"))] {
        let at = key.cut_left(14.0);
        sign(ui, [at.x + 6.0, at.y + at.h / 2.0], 4.5, is_drilled);
        let wide = ui.width(&words, small);
        ui.text(key.cut_left(wide + 18.0), Side::Left, words, small);
    }
    over(ui, area, found.seen, found.mini.as_ref(), |ui, at, k| {
        ui.fill(area, 0.0, theme::GROUND.fade(0.55));
        // Those that are drilled on top.
        for is_drilled in [false, true] {
            for s in &found.plan.stubs {
                let is_shown = match s.verdict {
                    Verdict::Drill => is_drilled,
                    Verdict::Short | Verdict::NoGain(..) => false,
                    Verdict::Pair(_) | Verdict::NoRoom(..) | Verdict::NoDepth => !is_drilled,
                };
                if is_shown {
                    let size = (f64::from(s.size) * k) as f32 / 2.0;
                    sign(ui, at(s.at), size.clamp(2.5, 7.0), is_drilled);
                }
            }
        }
    });
}

/// A ring with a dot for a hole that is drilled, a cross for one that has to stay.
fn sign(ui: &mut Ui, [x, y]: [f32; 2], r: f32, is_drilled: bool) {
    let disc = |r: f32| Area::new(x - r, y - r, 2.0 * r, 2.0 * r);
    if is_drilled {
        ui.frame(disc(r), r, theme::GROUND, theme::TEXT);
        ui.fill(disc(r * 0.4), r * 0.4, theme::TEXT);
    } else {
        ui.line([x - r, y - r], [x + r, y + r], 1.5, theme::WARNING);
        ui.line([x - r, y + r], [x + r, y - r], 1.5, theme::WARNING);
    }
}

fn mm(l: Nm) -> Said {
    say!("{:.2} mm", f64::from(l) / 1e6)
}

/// What it comes to in one line, and one below.
fn says(plan: &Plan) -> (Said, Said) {
    let count = plan.drilled().count();
    let nets: usize = plan.kinds.iter().map(|k| k.nets).sum();
    let long = plan.stubs.iter().filter(|s| s.verdict != Verdict::Short).count();
    let head = match count {
        0 if long > 0 => say!("No hole can be made better by drilling"),
        0 => say!("No hole needs it"),
        1 => say!("1 hole is worth drilling back"),
        n => say!("{n} holes are worth drilling back"),
    };
    let below = match (nets, long) {
        (0, 0) => say!("There is no fast signal on this board"),
        (_, 0) => say!("The {nets} fast nets don't mind the ends of their holes at these speeds"),
        _ => {
            let longest = plan.drilled().map(|s| s.long).max();
            let rest = plan.drilled().map(|s| s.rest).max();
            match (longest, rest) {
                (Some(a), Some(b)) => say!("Ends of up to {} become {} at most", mm(a), mm(b)),
                _ => say!("Below is why they stay as they are"),
            }
        }
    };
    (head, below)
}

/// Those that are too long and stay, by the reason, with their nets.
fn left(found: &Found) -> Vec<(Said, Said)> {
    let mut all: BTreeMap<Said, (usize, BTreeSet<Said>)> = BTreeMap::new();
    for s in &found.plan.stubs {
        let (why, what) = match &s.verdict {
            Verdict::Drill | Verdict::Short => continue,
            Verdict::NoRoom(l, what) => {
                let words = say!("{}: {what} on {}", found.net(s.net), found.layer(*l));
                (say!("no room, as other copper is too close to the drill"), words)
            }
            Verdict::Pair(_) => (say!("the other line of the pair has no room, and both have to be alike"), Said::name(found.net(s.net))),
            Verdict::NoGain(..) => (say!("calculated, and the signal gets no better by it"), Said::name(found.net(s.net))),
            Verdict::NoDepth => (say!("the next layer is too close for a drill to stop in between"), Said::name(found.net(s.net))),
        };
        let own = all.entry(why).or_default();
        own.0 += 1;
        own.1.insert(what);
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.1.0));
    let words = |(why, (count, nets)): (Said, (usize, BTreeSet<Said>))| {
        (say!("{count} stay: {why}"), Said::join(nets, ", "))
    };
    all.into_iter().map(words).collect()
}

fn list(ui: &mut Ui, area: Area, page: &mut Backdrill, found: &Found) {
    let plan = &found.plan;
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    ui.scrolled("backdrill", area, |ui, mut inside| {
        let top = inside.y;
        inside.w -= 10.0;
        let (head, below) = says(plan);
        ui.text(inside.cut_top(24.0), Side::Left, &head, body.semibold());
        for line in ui.wrapped(&below, inside.w, 2, body) {
            ui.text(inside.cut_top(18.0), Side::Left, &line, body);
        }
        for (from, to, size, count) in plan.runs() {
            let holes = if count == 1 { say!("1 hole") } else { say!("{count} holes") };
            let words = say!("{holes} from {} to {}, {} mm wide", found.layer(from), found.layer(to), format_mm(size));
            ui.text(inside.cut_top(18.0), Side::Left, &words, small);
        }
        inside.cut_top(12.0);
        let fast: Vec<&Kind> = plan.kinds.iter().filter(|k| k.speed >= FAST).collect();
        if !fast.is_empty() {
            ui.text(inside.cut_top(20.0), Side::Left, "HOW FAST THE SIGNALS ARE", small.semibold());
            let words = say!("A board does not say it. Set the speed that yours have");
            ui.text(inside.cut_top(22.0), Side::Left, words, small);
            for kind in fast {
                speed(ui, &mut inside, page, kind);
            }
            inside.cut_top(10.0);
        }
        for (head, below) in left(found) {
            for line in ui.wrapped(&head, inside.w, 2, body) {
                ui.text(inside.cut_top(19.0), Side::Left, &line, body);
            }
            for line in ui.wrapped(&below, inside.w, 5, small) {
                ui.text(inside.cut_top(16.0), Side::Left, &line, small);
            }
            inside.cut_top(8.0);
        }
        if !page.selected.is_empty() {
            let on = page.wish.nets.is_some();
            if ui.check("selected", inside.cut_top(24.0), say!("Only the selected nets, however fast they are"), on) {
                page.wish.nets = (!on).then(|| page.selected.clone());
            }
        }
        if page.wish.nets.is_none() {
            let on = !page.wish.only_gains;
            if ui.check("all", inside.cut_top(24.0), say!("Also where the signal gets no better by it"), on) {
                page.wish.only_gains = on;
            }
        }
        if ui.check("numbers", inside.cut_top(24.0), say!("Numbers as my board house wants them"), page.exact) {
            page.exact = !page.exact;
        }
        if page.exact {
            for (words, of) in EXACT {
                let value = of(&mut page.wish);
                let by = row(ui, inside.cut_top(26.0), words.english(), &words, &say!("{} mm", format_mm(*value)));
                *value = (*value + 25_000 * by).clamp(50_000, 1_000_000);
            }
        }
        inside.y - top
    });
}

/// One kind of signal, how fast it is and how long an end it stands.
fn speed(ui: &mut Ui, inside: &mut Area, page: &mut Backdrill, kind: &Kind) {
    let small = text(theme::SMALL, theme::QUIET);
    let nets = if kind.nets == 1 { say!("1 net") } else { say!("{} nets", kind.nets) };
    // The next look may not be there yet.
    let now = page.wish.speeds.iter().find(|s| s.0 == kind.name).map_or(kind.speed, |s| s.1);
    let value = say!("{} Gbit/s", (now / 1e8).round() / 10.0);
    let title = kind.name[..1].to_uppercase() + &kind.name[1..];
    let by = row(ui, inside.cut_top(24.0), kind.name, &title, &value);
    let words = say!("{nets}. Ends of holes up to {} do no harm", mm(stands(now)));
    ui.text(inside.cut_top(18.0), Side::Left, &words, small);
    let next = match by {
        1 => SPEEDS.iter().find(|s| **s > now * 1.01),
        -1 => SPEEDS.iter().rev().find(|s| **s < now * 0.99),
        _ => None,
    };
    if let Some(&next) = next {
        page.wish.speeds.retain(|s| s.0 != kind.name);
        page.wish.speeds.push((kind.name, next));
    }
}

/// A number with a button at each side. Says how it should change.
fn row(ui: &mut Ui, mut row: Area, name: &str, words: impl ecad_say::Say, value: impl ecad_say::Say) -> i32 {
    let more = ui.side_button(&format!("more {name}"), row.cut_right(26.0).inset(0.0, 1.0), "+");
    ui.text(row.cut_right(84.0), Side::Center, value, text(theme::BODY, theme::TEXT));
    let less = ui.side_button(&format!("less {name}"), row.cut_right(26.0).inset(0.0, 1.0), "–");
    ui.text(row, Side::Left, words, text(theme::BODY, theme::TEXT));
    i32::from(more) - i32::from(less)
}
