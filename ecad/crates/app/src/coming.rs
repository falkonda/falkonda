//! What follows from a change of a large board takes longer than one picture may take: a copy of the board, the
//! change itself, and everything that is drawn. So it is worked out in the background, and the window takes it
//! over in one go. Whatever somebody does in the meantime waits for it, so that it meets the changed board.

use crate::app::{App, Wake};
use crate::change::Kept;
use crate::clashes::Stand;
use crate::document::{Document, Drawn, Nameable, nameable};
use ecad_board::{Board, Edit, EditError};

use ecad_draft::Follow;
use ecad_scene::{Memory, Scene};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Boards with fewer items than this are changed at once, which is faster.
const LARGE: usize = 20_000;
/// How long a picture waits for it, so that it is seen without a step in between.
const WAIT: Duration = Duration::from_millis(4);

/// A board with one more change, or one less, and how it looks.
pub(crate) struct Ready {
    board: Board,
    drawn: Drawn,
    memory: Memory,
    wide: (Vec<Nameable>, Vec<Nameable>),
}

/// The board as it is now, for another thread.
pub(crate) struct Start {
    scene: Arc<Scene>,
    index: Arc<crate::index::Index>,
    memory: Memory,
}

impl Start {
    pub fn of(doc: &Document) -> Start {
        Start { scene: doc.scene.clone(), index: doc.index.clone(), memory: doc.memory.clone() }
    }

    /// Goes on from `board`. The answer for the window is `None` if the change failed.
    pub fn go(
        mut self,
        board: &Board,
        change: impl FnOnce(&mut Board) -> Result<(), EditError>,
    ) -> Result<Box<Ready>, EditError> {
        let mut board = board.clone();
        change(&mut board)?;
        let before = Some((&*self.scene, &*self.index));
        let drawn = Drawn::new(&board, None, &mut self.memory, before);
        let wide = nameable(&board);
        Ok(Box::new(Ready { board, drawn, memory: self.memory, wide }))
    }
}

/// A change like [`Document::change`] makes it: what measures things goes along.
pub(crate) fn changed(
    board: &mut Board,
    label: &str,
    f: impl FnOnce(&mut Edit) -> Result<(), EditError>,
) -> Result<(), EditError> {
    let sizes = Follow::new(board);
    board.edit(label, f)?;
    crate::change::take_along(&sizes, board, label);
    Ok(())
}

/// What the window does once it is there.
#[derive(Clone, PartialEq)]
pub(crate) enum Then {
    /// What moves is put down at this place.
    Put(Stand),
    /// The last change was taken back, or made again.
    Step { back: bool, label: String },
}

/// On its way from the background.
pub(crate) struct Coming {
    /// It counts only for this state of the board.
    from: Weak<Board>,
    then: Then,
    result: Receiver<Result<Box<Ready>, EditError>>,
}

impl Coming {
    pub fn new(
        doc: &Document,
        then: Then,
        change: impl FnOnce(&mut Board) -> Result<(), EditError> + Send + 'static,
        wake: &Wake,
    ) -> Coming {
        let (start, board, wake) = (Start::of(doc), doc.board.clone(), wake.clone());
        let from = Arc::downgrade(&board);
        let (send, result) = channel();
        // Not among the heavy work, which may keep all of its threads busy for a while.
        std::thread::spawn(move || {
            if send.send(start.go(&board, change)).is_ok() {
                wake();
            }
        });
        Coming { from, then, result }
    }
}

impl Document {
    /// Whether changes are worked out in the background.
    pub(crate) fn is_large(&self) -> bool {
        !self.is_schematic() && self.scene.items.len() >= LARGE
    }

    /// Goes on with it, and keeps the selection. The caller says what it is for `versions`.
    pub(crate) fn take_ready(&mut self, ready: Box<Ready>) {
        let kept: Vec<Kept> = self.kept();
        let Ready { board, drawn, memory, wide } = *ready;
        let before = std::mem::replace(&mut self.board, Arc::new(board));
        let looked = (self.scene.clone(), self.index.clone(), std::mem::replace(&mut self.memory, memory));
        self.show_drawn(drawn, wide);
        self.selection = self.found(&kept);
        let_go((before, looked));
    }
}

impl App {
    /// Takes over what was worked out in the background, once it is there.
    pub(crate) fn look_at_coming(&mut self) {
        self.finish_coming(Instant::now() + WAIT);
    }

    /// Waits for it, before something else is done with the board.
    pub(crate) fn settle_change(&mut self) {
        while self.coming.is_some() {
            self.finish_coming(Instant::now() + Duration::from_secs(60));
        }
    }

    fn finish_coming(&mut self, until: Instant) {
        let Some(coming) = &self.coming else { return };
        let is_same = self.doc.as_ref().is_some_and(|d| std::ptr::eq(coming.from.as_ptr(), Arc::as_ptr(&d.board)));
        let is_wanted = is_same && match &coming.then {
            Then::Put(stand) => self.moving.as_ref().is_some_and(|m| m.lands && m.stand() == *stand),
            Then::Step { .. } => true,
        };
        if !is_wanted {
            self.coming = None;
            return;
        }
        let ready = match coming.result.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Err(RecvTimeoutError::Timeout) => return,
            Err(RecvTimeoutError::Disconnected) => None,
            Ok(ready) => Some(ready),
        };
        let Some(Coming { then, .. }) = self.coming.take() else { return };
        match then {
            Then::Put(_) => self.land_with(ready),
            Then::Step { back, label } => self.step_with(back, label, ready.and_then(Result::ok)),
        }
    }
}

/// Giving back much memory takes a while too, which is not for the window to wait for.
pub(crate) fn let_go<T: Send + 'static>(old: T) {
    std::thread::spawn(move || {
        drop(old);
        crate::spare::freed();
    });
}
