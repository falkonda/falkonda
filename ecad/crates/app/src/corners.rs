//! Round corners of tracks: for those that are laid from now on, and for those that are there already.

use ecad_say::{Said, say, word};
use crate::app::{App, Request};
use crate::document::{Document, Target};
use crate::prefs::Prefs;
use crate::theme;
use crate::ui::{Area, Side, text};
use ecad_board::Board;
use ecad_geom::Nm;
use ecad_route::{Changes, Curved, Curves, Place, Router, Settings};
use ecad_rules::Rules;
use ecad_scene::Source;
use ecad_shape::Places;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};

/// Radii to choose from.
const RADII: [Nm; 11] = [
    250_000, 500_000, 750_000, 1_000_000, 1_500_000, 2_000_000, 3_000_000, 4_000_000, 5_000_000, 7_500_000,
    10_000_000,
];

/// Corners that are being changed on the board, on a thread of their own.
pub(crate) struct Turning {
    /// Of this state of the board. Weak, so that a change need not copy it.
    board: Weak<Board>,
    is_round: bool,
    result: Receiver<(Changes, Curved)>,
}

/// Makes the corners round, or sharp without a radius.
fn turn(board: &Board, tracks: Option<&[Place]>, curves: Option<Curves>) -> (Changes, Curved) {
    let rules = Rules::load(board, &Places::new(board));
    let places = Places::with_rules(board, &rules);
    let mut router = Router::new(rules.on(board, &places), Settings::default());
    let done = match curves {
        Some(curves) => router.round_off(tracks, curves),
        None => router.square_off(tracks),
    };
    (router.changes(), done)
}

/// What to say about it.
fn words(is_round: bool, some: bool, out: Curved) -> Said {
        match (out.done, out.left, is_round) {
        (0, 0, true) if some => say!("The selected tracks have no sharp corners"),
        (0, 0, true) => say!("The tracks have no sharp corners"),
        (0, 0, false) if some => say!("The selected tracks have no round corners"),
        (0, 0, false) => say!("The tracks have no round corners"),
        (0, n, true) => say!("There is no room to make {n} corner round|There is no room to make {n} corners round"),
        (0, n, false) => say!("There is no room to make {n} corner sharp|There is no room to make {n} corners sharp"),
        (n, left, true) => with_left(say!("Made {n} corner round|Made {n} corners round"), left),
        (n, left, false) => with_left(say!("Made {n} corner sharp|Made {n} corners sharp"), left),
    }
}

fn with_left(words: Said, left: usize) -> Said {
    if left == 0 { words } else { words.then(say!("{left} has no room for that|{left} have no room for that"), ". ") }
}

impl Document {
    /// The selected tracks.
    fn chosen_tracks(&self) -> Vec<Place> {
        let track = |t: &Target| match *t {
            Target::Item(i) => match self.item(i).source {
                Source::Track(i) => Some(Place::Track(i)),
                _ => None,
            },
            _ => None,
        };
        self.selection.iter().filter_map(track).collect()
    }

    /// Whether tracks are selected and nothing but copper that belongs to them.
    pub(crate) fn has_only_tracks(&self) -> bool {
        let is_copper = |t: &Target| match *t {
            Target::Item(i) => matches!(self.item(i).source, Source::Track(_) | Source::Via(_)),
            _ => false,
        };
        !self.is_schematic() && self.selection.iter().all(is_copper) && !self.chosen_tracks().is_empty()
    }
}

impl App {
    /// Makes the corners of the selected tracks round or sharp, or of all tracks if none are selected.
    pub(crate) fn turn_corners(&mut self, is_round: bool) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        if self.turning.is_some() {
            return self.tell(say!("Still at work on the corners"), false);
        }
        if doc.board.tracks.is_empty() {
            return self.tell(say!("There are no tracks yet"), false);
        }
        let tracks = doc.chosen_tracks();
        let curves = is_round.then(|| self.habits.ways.curves.unwrap_or_default());
        let (send, result) = channel();
        let (wake, board) = (self.wake.clone(), doc.board.clone());
        self.turning = Some(Turning { board: Arc::downgrade(&board), is_round, result });
        self.compute.pool.spawn(move || {
            let out = turn(&board, Some(&*tracks).filter(|t| !t.is_empty()), curves);
            // First, so that changing the board does not have to copy it.
            drop(board);
            if send.send(out).is_ok() {
                wake();
            }
        });
    }

    /// Puts the new corners on the board once they are found.
    pub(crate) fn hear_corners(&mut self) {
        let Some(turning) = &self.turning else { return };
        let (changes, out) = match turning.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.turning = None;
                return self.tell(say!("The work on the corners stopped unexpectedly"), true);
            }
            Ok(found) => found,
        };
        let (board, is_round) = (turning.board.clone(), turning.is_round);
        self.turning = None;
        let Some(doc) = &self.doc else { return };
        if !std::ptr::eq(board.as_ptr(), Arc::as_ptr(&doc.board)) {
            return self.tell(say!("The board has changed meanwhile, so its corners stay as they are"), true);
        }
        let some = !doc.chosen_tracks().is_empty();
        if !changes.is_empty() {
            let label = if is_round { word!("Make corners round") } else { word!("Make corners sharp") };
            self.change(label, |e| {
                changes.apply(e)?;
                Ok(None)
            });
            self.changed.all();
        }
        self.tell(words(is_round, some, out), out.done == 0 && out.left > 0);
    }

    /// Whether corners are being changed.
    pub fn is_turning_corners(&self) -> bool {
        self.turning.is_some()
    }

    /// The buttons at selected tracks.
    pub(crate) fn offer_corners(&mut self, mut row: Area) {
        let left = row.cut_left(row.w / 2.0);
        if self.ui.side_button("round corners", Area { w: left.w - 3.0, ..left }, say!("Round corners")) {
            self.turn_corners(true);
        }
        if self.ui.side_button("sharp corners", Area { x: row.x + 3.0, w: row.w - 3.0, ..row }, say!("Sharp corners")) {
            self.turn_corners(false);
        }
    }

    /// The choice of the corners of new tracks. Says whether there is a new one.
    pub(crate) fn choose_corners(&mut self, rest: &mut Area, width: Nm) -> bool {
        let now = self.habits.ways.curves;
        let mut new = now;
        if let Some(i) = self.two(rest, say!("Corners"), [word!("Sharp, 45°"), word!("Round")], now.is_some()) {
            new = (i == 1).then(Curves::default);
        }
        if let Some(curves) = now {
            let radius = curves.radius_for(width);
            let mut row = rest.cut_top(theme::BUTTON + 2.0).inset(theme::PADDING, 1.0);
            let more = row.cut_right(24.0);
            let shown = self.unit.length(f64::from(radius));
            let style = text(theme::BODY, theme::TEXT);
            let used = self.ui.text(row, Side::Left, say!("Radius, at most"), text(theme::BODY, theme::QUIET));
            let value = row.cut_right(self.ui.width(&shown, style) + 8.0);
            let less = row.cut_right(24.0);
            self.ui.text(value, Side::Center, &shown, style);
            row.cut_left(used + 6.0);
            if curves.radius.is_some() && row.w >= 40.0 && self.ui.button("radius auto", row.cut_left(40.0), say!("Auto"), false) {
                new = Some(Curves::default());
            }
            if self.ui.button("radius less", less, "−", false) {
                let next = RADII.iter().rev().find(|&&r| r < radius);
                new = next.map_or(new, |&r| Some(Curves { radius: Some(r) }));
            }
            if self.ui.button("radius more", more, "+", false) {
                let next = RADII.iter().find(|&&r| r > radius);
                new = next.map_or(new, |&r| Some(Curves { radius: Some(r) }));
            }
        }
        if new == now {
            return false;
        }
        self.set_prefs(Prefs { curves: new, ..self.prefs.clone() });
        self.requests.push(Request::Prefs);
        true
    }
}
