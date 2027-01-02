//! Swaps gates, lines of a buffer, resistors in one case and pins of an FPGA that do the same: shows what would
//! make the tracks short, changes the schematic and the board, and writes the pins of an FPGA down.

use ecad_say::{Said, say, word};
use crate::app::{App, Command};
use crate::document::Target;
use crate::input::Key;
use crate::mini::Mini;
use crate::pins::{STROKES, draw};
use crate::project::LoadingHalf;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, Ui, text};
use ecad_geom::Rect;
use ecad_schematic::Nets;
use ecad_scene::Source;
use ecad_swap::{KEPT, Plan, ROUTED, Reach, Wish, by_hand, plan};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The folder for the program, next to the board.
const FOLDER: &str = "program-pins";
const LIST: f32 = 430.0;

struct Found {
    plan: Plan,
    mini: Option<Mini>,
}

type Answer = Result<Box<Found>, String>;

/// The page.
pub struct Swaps {
    wish: Wish,
    /// Two pads that were selected on the board, and whether only they change places.
    two: Option<([String; 2], bool)>,
    /// Pads of one part that were selected, and whether somebody says that they do the same.
    several: Option<(String, BTreeSet<String>, bool)>,
    found: Option<Answer>,
    looking: Option<Receiver<Answer>>,
    then: bool,
    changed: bool,
    /// Files for the program that were written.
    written: Vec<String>,
}

enum Press {
    /// This part may change, or stays.
    Part(String, bool),
    RoutedToo,
    Two,
    Several,
}

impl App {
    pub(crate) fn open_swaps(&mut self) {
        if let Some(LoadingHalf { then, .. }) = &mut self.loading_other {
            *then = Some(Command::SwapGates);
            return;
        }
        let has = |pages: bool| self.halves().any(|d| d.is_schematic() == pages);
        if !has(true) || !has(false) {
            return self.tell(say!("This needs the board and its schematic side by side"), false);
        }
        if self.halves().any(|d| !d.is_schematic() && ecad_update::wait(&d.board)) {
            let words = say!("Place the parts first. Where they are decides which swaps help");
            return self.tell(words.to_owned(), false);
        }
        self.palette = None;
        // What is selected on the board is what somebody has in mind.
        let mut pads: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for doc in self.halves().filter(|d| !d.is_schematic()) {
            for t in &doc.selection {
                if let Target::Item(i) = *t
                    && let Source::Pad { footprint, pad } = doc.item(i).source
                {
                    let f = &doc.board.footprints[footprint as usize];
                    pads.entry(f.reference().to_owned()).or_default().insert(f.pads[pad as usize].number.clone());
                }
            }
        }
        let all: Vec<String> = pads.iter().flat_map(|(f, p)| p.iter().map(move |p| format!("{f}.{p}"))).collect();
        let two = <[String; 2]>::try_from(all).ok().map(|two| (two, true));
        let several = pads.into_iter().next().filter(|p| p.1.len() > 1).map(|(f, p)| (f, p, false));
        let mut swaps = Swaps {
            wish: Wish::default(),
            two,
            several,
            found: None,
            looking: None,
            then: true,
            changed: false,
            written: Vec::new(),
        };
        self.look_for_swaps(&mut swaps);
        self.swaps = Some(swaps);
    }

    /// What the page shows, or why it can't.
    pub fn swaps(&self) -> Option<Result<&Plan, &str>> {
        let swaps = self.swaps.as_ref().filter(|p| p.looking.is_none())?;
        swaps.found.as_ref().map(|f| f.as_ref().map(|f| &f.plan).map_err(String::as_str))
    }

    fn look_for_swaps(&self, swaps: &mut Swaps) {
        let design = self.halves().find_map(|d| d.pages.as_ref()).map(|p| p.design.clone());
        let board = self.halves().find(|d| !d.is_schematic()).map(|d| d.board.clone());
        let (Some(design), Some(board)) = (design, board) else { return };
        let (send, looking) = channel();
        let (wake, mut wish) = (self.wake.clone(), swaps.wish.clone());
        if let Some((part, pads, true)) = &swaps.several {
            wish.told.push((part.clone(), pads.clone()));
        }
        let two = swaps.two.clone().filter(|t| t.1).map(|t| t.0);
        self.compute.pool.spawn(move || {
            let look = || {
                let plan = match two {
                    Some([a, b]) => by_hand(&design, &board, &a, &b, &wish)
                        .map_err(|e| e.replacen("nothing says", "Nothing says", 1))?,
                    None => plan(&design, &board, &wish),
                };
                Ok(Box::new(Found { plan, mini: Mini::detailed(&board, STROKES) }))
            };
            if send.send(look()).is_ok() {
                wake();
            }
        });
        swaps.looking = Some(looking);
    }

    /// Changes the schematic, and the board after it. Gives the names of the files for the program.
    fn swap(&mut self, plan: &Plan) -> Result<Vec<String>, String> {
        let docs = || say!("The project was closed meanwhile");
        let gone = self.halves().find(|d| !d.is_schematic()).map_or(Vec::new(), |d| plan.old_tracks(&d.board));
        let old = self.halves().find_map(|d| d.pages.as_ref()).ok_or_else(docs)?;
        let mut design = old.design.clone();
        let code = plan.code(&Nets::new(&design));
        plan.apply(&mut design).map_err(|e| say!("The schematic was not changed: {e}"))?;
        let pages: Vec<usize> = (0..design.pages.len()).collect();
        let (board, schematic) = self.board_and_schematic().ok_or_else(docs)?;
        schematic.take_design(design, &pages);
        let folder = board.path.parent().map(|p| p.join(FOLDER));
        if !gone.is_empty() {
            let done = board.change(word!("Remove tracks to old pins"), |e| e.delete(&gone).map(|()| None));
            done.map_err(|e| say!("The old tracks could not be removed: {e}"))?;
        }
        self.behind = true;
        self.after_change();
        self.review_update();
        // Whoever swaps was asked already. What else differs can wait for the next update.
        if let Some(review) = &mut self.review {
            review.only_nets();
            self.update_board();
        }
        if let (Some(folder), false) = (folder, code.is_empty()) {
            let write = || {
                std::fs::create_dir_all(&folder)?;
                ecad_save::write_all(&code.iter().map(|f| (folder.join(&f.name), &f.text)).collect::<Vec<_>>())
            };
            write().map_err(|e: std::io::Error| crate::unread::unwritten(&e))?;
        }
        Ok(code.into_iter().map(|c| c.name).collect())
    }

    pub(crate) fn show_swaps(&mut self, window: Area) {
        let Some(mut swaps) = self.swaps.take() else { return };
        match swaps.looking.as_ref().map(Receiver::try_recv) {
            Some(Ok(found)) => (swaps.found, swaps.looking) = (Some(found), None),
            Some(Err(TryRecvError::Disconnected)) => {
                return self.tell(say!("The swaps could not be compared"), true);
            }
            _ => {}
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
        let (w, h) = (1040.0f32.min(window.w - 24.0), 640.0f32.min(window.h - 16.0));
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 18.0);
        let head = text(theme::TITLE, theme::TEXT).semibold();
        let quiet = text(theme::BODY, theme::QUIET);
        self.ui.text(rest.cut_top(22.0), Side::Left, ecad_say::Word(crate::app::Command::SwapGates.name()), head);
        let words = say!("It makes no difference to the circuit, but tracks get short and cross less");
        self.ui.text(rest.cut_top(22.0), Side::Left, words, quiet);
        rest.cut_top(12.0);
        let mut foot = rest.cut_bottom(34.0);
        rest.cut_bottom(14.0);
        let mut side = rest.cut_right(LIST.min(rest.w * 0.6));
        rest.cut_right(24.0);
        self.ui.frame(rest, theme::SMALL_RADIUS, theme::GROUND, theme::PANEL_EDGE);

        let is_busy = swaps.looking.is_some();
        let mut press = None;
        match &swaps.found {
            Some(Ok(found)) => {
                let mut place = rest.inset(12.0, 12.0);
                if !found.plan.swaps.is_empty() {
                    let ways = [(say!("Now"), false), (say!("Swapped"), true)];
                    let mut row = place.cut_top(32.0);
                    if let Some(then) = self.ui.one_of("when", row.cut_left(200.0), &ways, swaps.then) {
                        swaps.then = then;
                    }
                    place.cut_top(8.0);
                }
                let mut seen = Rect::EMPTY;
                let mut lines = Vec::new();
                for l in &found.plan.lines {
                    l.now.iter().chain(&l.then).flatten().for_each(|p| seen.add(*p));
                    lines.extend(if swaps.then { &l.then } else { &l.now }.iter().map(|x| (*x, l.is_moved)));
                }
                draw(&mut self.ui, place, seen, found.mini.as_ref(), &lines);
                for line in sums(&found.plan) {
                    self.ui.text(side.cut_top(20.0), Side::Left, &line, text(theme::BODY, theme::TEXT));
                }
                side.cut_top(8.0);
                press = chosen(&mut self.ui, &mut side, &swaps);
                press = list(&mut self.ui, side, &found.plan, &swaps.wish).or(press);
            }
            Some(Err(why)) => {
                press = chosen(&mut self.ui, &mut side, &swaps);
                self.ui.paragraph(side, why, 18.0, text(theme::BODY, theme::TEXT));
            }
            None => {
                self.ui.text(rest, Side::Center, say!("Looking for swaps that help…"), quiet);
            }
        }
        let mut again = press.is_some();
        match press {
            Some(Press::Part(part, true)) => _ = swaps.wish.keep.remove(&part),
            Some(Press::Part(part, false)) => _ = swaps.wish.keep.insert(part),
            Some(Press::RoutedToo) => swaps.wish.routed_too = !swaps.wish.routed_too,
            Some(Press::Two) => swaps.two.iter_mut().for_each(|t| t.1 = !t.1),
            Some(Press::Several) => swaps.several.iter_mut().for_each(|s| s.2 = !s.2),
            None => {}
        }

        let ready = swaps.found.take_if(|_| !is_busy && !again);
        let count = match &ready {
            Some(Ok(found)) => found.plan.swaps.len(),
            _ => 0,
        };
        if let Some(Ok(found)) = ready.as_ref().filter(|_| count > 0) {
            let label = if count == 1 { say!("Swap") } else { say!("Make these {count} swaps") };
            if self.ui.main_button(&label, foot.cut_right(190.0)) || go {
                match self.swap(&found.plan) {
                    Ok(written) => {
                        (swaps.written, swaps.changed, again) = (written, true, true);
                        // From here on they are what they are.
                        (swaps.two, swaps.wish) = (None, Wish { keep: swaps.wish.keep, ..Wish::default() });
                    }
                    Err(e) => return self.tell(e, true),
                }
            }
            foot.cut_right(8.0);
            close |= self.ui.side_button("Cancel", foot.cut_right(90.0), say!("Cancel"));
            let words = say!("Changes the schematic and the board. Undo takes it back, in each of them");
            self.ui.text(foot, Side::Left, words, text(theme::SMALL, theme::QUIET));
        } else if swaps.changed && ready.is_some() {
            close |= self.ui.main_button(say!("Done"), foot.cut_right(90.0)) || go;
            let words = match &swaps.written[..] {
                [] => say!("Changed in the schematic and on the board. Lay the tracks next"),
                files => say!("Changed. The new pins are in {} in the folder “{FOLDER}”, for the program", files.join(", ")),
            };
            self.ui.text(foot, Side::Left, &words, text(theme::SMALL, theme::QUIET));
        } else {
            close |= self.ui.side_button("Cancel", foot.cut_right(90.0), say!("Close"));
            if is_busy && swaps.found.is_some() {
                self.ui.text(foot, Side::Left, say!("Looking again…"), text(theme::SMALL, theme::QUIET));
            }
        }
        if ready.is_some() {
            swaps.found = ready;
        }
        if again {
            self.look_for_swaps(&mut swaps);
        }
        if !close {
            self.swaps = Some(swaps);
        }
    }
}

/// What it brings.
fn sums(plan: &Plan) -> Vec<Said> {
    let say = |r: Reach| {
        let crossings = if r.crossings == 1 { say!("1 crossing") } else { say!("{} crossings", r.crossings) };
        say!("{:.0} mm and {crossings}", r.length as f64 / 1e6)
    };
    let is_routed = plan.stays.iter().any(|s| s.1 == ROUTED);
    match (plan.swaps.len(), plan.groups.is_empty()) {
        (0, _) if is_routed => vec![say!("Nothing to gain, as nets that have"), say!("tracks stay where they are")],
        (0, true) => vec![say!("No two things here surely do the same")],
        (0, false) => vec![say!("Nothing to gain: all are in good places")],
        _ => vec![say!("In straight lines:"), say!("{} instead of {}", say(plan.after), say(plan.before))],
    }
}

/// What is about the pads that were selected.
fn chosen(ui: &mut Ui, side: &mut Area, swaps: &Swaps) -> Option<Press> {
    let mut press = None;
    if let Some(([a, b], on)) = &swaps.two
        && ui.check("only two", side.cut_top(24.0), &say!("Only {a} with {b}, which you selected"), *on)
    {
        press = Some(Press::Two);
    }
    if let Some((part, pads, on)) = &swaps.several {
        let label = say!("The {} pads you selected on {part} do the same", pads.len());
        if ui.check("do the same", side.cut_top(24.0), &label, *on) {
            press = Some(Press::Several);
        }
    }
    if swaps.two.is_some() || swaps.several.is_some() {
        side.cut_top(8.0);
    }
    press
}

/// What could change and does, and what stays.
fn list(ui: &mut Ui, area: Area, plan: &Plan, wish: &Wish) -> Option<Press> {
    let mut press = None;
    let body = text(theme::BODY, theme::TEXT);
    let small = text(theme::SMALL, theme::QUIET);
    ui.scrolled("swaps", area, |ui, mut inside| {
        let top = inside.y;
        inside.w -= 10.0;
        let head = |ui: &mut Ui, inside: &mut Area, words: &str| {
            if inside.y > top {
                inside.cut_top(10.0);
            }
            ui.text(inside.cut_top(22.0), Side::Left, words, text(theme::SMALL, theme::QUIET).semibold());
        };
        // Each part once, with all that is alike in it, and what of it changes.
        let mut parts = plan.alike();
        // One that is kept stays in its row.
        wish.keep.iter().for_each(|k| _ = parts.entry(k).or_insert_with(|| KEPT.to_owned()));
        if !parts.is_empty() {
            head(ui, &mut inside, "THESE MAY CHANGE");
        }
        for (part, what) in parts {
            let may = !wish.keep.contains(part);
            if ui.check(&format!("part {part}"), inside.cut_top(22.0), part, may) {
                press = Some(Press::Part(part.to_owned(), !may));
            }
            let mut below = |words: &str, most: usize, high: f32, style| {
                for line in ui.wrapped(words, inside.w - 26.0, most, style) {
                    let mut row = inside.cut_top(high);
                    row.cut_left(26.0);
                    ui.text(row, Side::Left, &line, style);
                }
            };
            below(&what, 2, 16.0, small);
            for s in plan.swaps.iter().filter(|s| s.part.split(", ").next() == Some(part)) {
                below(&s.words(), 3, 20.0, body);
                below(&s.nets.join(", "), 2, 16.0, small);
            }
            inside.cut_top(6.0);
        }
        if wish.routed_too || plan.stays.iter().any(|s| s.1 == ROUTED) {
            inside.cut_top(10.0);
            let label = say!("Also nets with tracks, which are then laid again");
            if ui.check("routed too", inside.cut_top(24.0), label, wish.routed_too) {
                press = Some(Press::RoutedToo);
            }
        }
        // About tracks and what is kept, the ticks say it already.
        let is_new = |s: &&(String, &str)| s.1 != ROUTED && s.1 != KEPT;
        let mut stays: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        plan.stays.iter().filter(is_new).for_each(|(what, why)| stays.entry(why).or_default().push(what));
        if !stays.is_empty() {
            head(ui, &mut inside, "THESE STAY");
        }
        for (why, what) in stays {
            for line in ui.wrapped(&what.join(", "), inside.w, 4, body) {
                ui.text(inside.cut_top(18.0), Side::Left, &line, body);
            }
            ui.text(inside.cut_top(16.0), Side::Left, why, small);
            inside.cut_top(4.0);
        }
        inside.y - top
    });
    press
}