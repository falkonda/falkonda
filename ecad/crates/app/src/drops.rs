//! Teardrops: tracks that get wider towards pads and vias. Switched on and off for the whole board or for what
//! is selected, on a page of its own, and with a tick at one pad or via.

use ecad_say::{Said, say, word};
use crate::app::App;
use crate::document::{Document, Target};
use crate::input::Key;
use crate::theme::{self, Color};
use crate::ui::{Area, Side, text};
use ecad_board::Board;
use ecad_rules::Settings;
use ecad_scene::Source;
use ecad_sexpr::NodeId;
use ecad_teardrop::switch::{self, Counts, Kinds, Shape, Switch, counts, switch};
use ecad_teardrop::{are_made, are_used};
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const LABEL: &str = word!("Teardrops");

/// The row at a pad or via.
pub(crate) const ROW: &str = word!("Teardrops");

#[derive(Clone, Copy, PartialEq, Debug)]
enum Size {
    Small,
    Usual,
    Large,
}

impl Size {
    /// Length and width as parts of the size of the pad.
    fn ratios(self) -> (f64, f64) {
        match self {
            Size::Small => (0.3, 0.7),
            Size::Usual => (0.5, 1.0),
            Size::Large => (1.0, 1.0),
        }
    }

    fn of(ratios: (f64, f64)) -> Size {
        let all = [Size::Small, Size::Usual, Size::Large];
        all.into_iter().find(|s| s.ratios() == ratios).unwrap_or(Size::Usual)
    }
}

type Outcome = Result<(Board, usize), String>;

/// The page to switch them on and off.
pub struct Dropping {
    /// Pads, vias and parts that were selected.
    chosen: HashSet<NodeId>,
    whole: bool,
    kinds: Kinds,
    curved: bool,
    size: Size,
    counts: Counts,
    /// The board with them. It is made once somebody has pressed a button.
    from: Option<Receiver<Outcome>>,
    trouble: Option<Said>,
    version: usize,
}

/// Whether the copper of a board has teardrops, or will have some with the next change.
pub(crate) fn are_wanted(board: &Board) -> bool {
    if !are_made(board) {
        return false;
    }
    let all = Settings::of(board).teardrops;
    all.round.enabled || all.rect.enabled || are_used(board, &all.track_ends)
}

fn made(mut board: Board, wish: &Switch) -> Outcome {
    switch(&mut board, wish, LABEL).map_err(|e| e.to_string())?;
    let new = ecad_fill::refill(board.clone());
    board.edit_along(LABEL, |e| new.store(e)).map_err(|e| e.to_string())?;
    let count = board.zones.iter().filter(|z| z.teardrop.is_some() && z.layers.iter().any(|l| l.is_copper())).count();
    Ok((board, count))
}

impl Document {
    /// Whether a pad or via can say for itself that it wants teardrops.
    pub(crate) fn has_drops(&self, source: Source) -> bool {
        let can = match source {
            Source::Via(_) => true,
            Source::Pad { footprint, pad } => {
                switch::can_have(&self.board.footprints[footprint as usize].pads[pad as usize])
            }
            _ => false,
        };
        can && are_made(&self.board)
    }

    /// The pads, vias and parts that are selected.
    fn droppable(&self) -> HashSet<NodeId> {
        let can = |t: &Target| match *t {
            Target::Part(_) => true,
            Target::Item(i) => matches!(self.item(i).source, Source::Via(_) | Source::Pad { .. }),
            Target::Net(_) => false,
        };
        self.selection.iter().filter(|t| can(t)).map(|t| self.node(*t)).collect()
    }
}

impl App {
    pub(crate) fn choose_drops(&mut self) {
        if self.refuses() {
            return;
        }
        self.settle();
        self.palette = None;
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let chosen = doc.droppable();
        let usual = Settings::of(&doc.board).teardrops.round;
        self.dropping = Some(Dropping {
            whole: chosen.is_empty(),
            chosen,
            kinds: Kinds::ALL,
            curved: usual.curved,
            size: Size::of((usual.length_ratio, usual.width_ratio)),
            counts: counts(&doc.board),
            from: None,
            trouble: None,
            version: doc.versions.now(),
        });
    }

    /// Whether teardrops are being made.
    pub fn is_making_drops(&self) -> bool {
        self.dropping.as_ref().is_some_and(|p| p.from.is_some())
    }

    fn make_drops(&self, page: &mut Dropping, on: bool) {
        let Some(doc) = &self.doc else { return };
        let (length, width) = page.size.ratios();
        let shape = Shape { curved: Some(page.curved), length: Some(length), width: Some(width), ..Shape::default() };
        let wish = Switch {
            on,
            kinds: page.kinds,
            // What goes away keeps its shape for the next time.
            shape: if on { shape } else { Shape::default() },
            only: (!page.whole).then(|| page.chosen.clone()),
        };
        let (send, from) = channel();
        let (board, wake) = (doc.board.clone(), self.wake.clone());
        self.compute.pool.spawn(move || {
            let own = Board::clone(&board);
            drop(board);
            if send.send(made(own, &wish)).is_ok() {
                wake();
            }
        });
        (page.from, page.trouble) = (Some(from), None);
    }

    fn take_drops(&mut self, new: Board, count: usize) {
        let Some(doc) = &mut self.doc else { return };
        doc.take_board(new);
        self.after_change();
        let words = match count {
            0 => say!("There are no teardrops now"),
            n => say!("The board has {n} teardrop|The board has {n} teardrops"),
        };
        self.tell(say!("{words}. Ctrl Z takes it back"), false);
    }

    pub(crate) fn show_drops(&mut self, window: Area) {
        let Some(mut page) = self.dropping.take() else { return };
        // Something else may have changed the board meanwhile, such as an AI.
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        if doc.versions.now() != page.version {
            (page.from, page.version, page.counts) = (None, doc.versions.now(), counts(&doc.board));
        }
        match page.from.as_ref().map(|f| f.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(Ok(Ok((new, count)))) => return self.take_drops(new, count),
            Some(Ok(Err(e))) => (page.from, page.trouble) = (None, Some(Said::from(sentence(&e)))),
            Some(Err(TryRecvError::Disconnected)) => {
                (page.from, page.trouble) = (None, Some(say!("This did not work")));
            }
        }
        self.ui.covered = true;
        self.ui.fill(window, 0.0, Color::hex(0).fade(0.45));
        let (mut on, mut off, mut close) = (false, false, false);
        let mods = self.ui.input.mods;
        for key in std::mem::take(&mut self.ui.input.keys) {
            match key {
                Key::Enter if self.ui.focus().is_some() => self.ui.press_focus(),
                Key::Enter => on = true,
                Key::Escape => close = true,
                Key::Tab => self.ui.focus_next(mods.shift),
                _ => {}
            }
        }
        let w = 520.0f32.min(window.w - 24.0);
        let h = 40.0 + 22.0 + 10.0 + 36.0 + 12.0 + 32.0 + 10.0 + 3.0 * 26.0 + 10.0 + 32.0 + 8.0 + 32.0 + 12.0 + 40.0 + 14.0 + 34.0;
        let area = Area::new((window.w - w) / 2.0, ((window.h - h) * 0.4).max(8.0), w, h);
        self.ui.panel(area);
        let mut rest = area.inset(24.0, 20.0);
        let (body, quiet) = (text(theme::BODY, theme::TEXT), text(theme::BODY, theme::QUIET));
        self.ui.text(rest.cut_top(22.0), Side::Left, LABEL, text(theme::TITLE, theme::TEXT).semibold());
        rest.cut_top(10.0);
        let about = say!("Tracks get wider towards pads and vias. So they don’t tear off there, and a hole that is drilled \
                     a little beside its place still meets them.");
        self.ui.paragraph(rest.cut_top(36.0), about, 18.0, quiet);
        rest.cut_top(12.0);
        let n = page.chosen.len();
        let chosen = if n == 0 { say!("Nothing is selected") } else { say!("Only the selected ({n})") };
        let choices = [(say!("Whole board"), true), (chosen, false)];
        if let Some(whole) = self.one_of("teardrops for", rest.cut_top(32.0), &choices, page.whole) {
            page.whole = whole || n == 0;
        }
        rest.cut_top(10.0);
        let [[pads, of_pads], [vias, of_vias]] = [page.counts.pads, page.counts.vias];
        let mut tick = |name: &Said, words: Said, now: &mut bool| {
            let row = rest.cut_top(26.0);
            *now ^= self.ui.check(name, row, words, *now);
        };
        tick(&say!("teardrops at pads"), say!("At pads: {pads} of {of_pads} have them switched on"), &mut page.kinds.pads);
        tick(&say!("teardrops at vias"), say!("At vias: {vias} of {of_vias} have them switched on"), &mut page.kinds.vias);
        if page.whole {
            tick(&say!("teardrops at tracks"), say!("Where a track goes on as a wider one"), &mut page.kinds.track_ends);
        } else {
            rest.cut_top(26.0);
        }
        rest.cut_top(10.0);
        let choices = [(say!("Straight sides"), false), (say!("Curved sides"), true)];
        page.curved = self.one_of("teardrop sides", rest.cut_top(32.0), &choices, page.curved).unwrap_or(page.curved);
        rest.cut_top(8.0);
        let choices = [Size::Small, Size::Usual, Size::Large].map(|s| (match s { Size::Small => say!("Small"), Size::Usual => say!("Usual"), Size::Large => say!("Large") }, s));
        page.size = self.one_of("teardrop size", rest.cut_top(32.0), &choices, page.size).unwrap_or(page.size);
        let line = rest.cut_top(12.0);
        if page.from.is_some() {
            self.ui.moving_line(Area { y: line.y + 5.0, h: 2.0, ..line }, self.now);
        }
        let is_all = page.whole;
        let says = match (&page.trouble, page.from.is_some()) {
            (Some(e), _) => (e.clone(), text(theme::BODY, theme::ERROR)),
            (_, true) => (say!("Making them, and filling the copper around them…"), body),
            _ if is_all => (say!("New pads and vias get them too, until you switch them off here."), quiet),
            _ => (say!("The others stay as they are. One pad or via also has a tick for it at the side."), quiet),
        };
        self.ui.paragraph(rest.cut_top(40.0), says.0, 18.0, says.1);
        rest.cut_top(14.0);
        let mut row = rest.cut_top(34.0);
        let kinds = page.kinds;
        if page.from.is_none() && (kinds.pads || kinds.vias || kinds.track_ends && page.whole) {
            on |= self.ui.main_button(say!("Switch on"), row.cut_right(120.0));
            row.cut_right(8.0);
            off |= self.ui.side_button("Switch off teardrops", row.cut_right(110.0), say!("Switch off"));
            row.cut_right(8.0);
            if on || off {
                self.make_drops(&mut page, on);
            }
        }
        close |= self.ui.side_button("Cancel teardrops", row.cut_right(90.0), say!("Cancel"));
        if !close {
            self.dropping = Some(page);
        }
    }
}

/// The first letter as a sentence begins.
fn sentence(words: &str) -> String {
    let mut all = words.chars();
    all.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + all.as_str())
}
