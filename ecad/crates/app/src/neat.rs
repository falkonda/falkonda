//! Tidies up a page of a schematic when asked to.

use ecad_say::{Said, say};
use crate::app::App;
use ecad_edit::EditError;
use ecad_neat::Tidied;
use ecad_schematic::{Design, Nets};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// A page that is tidied in the background.
pub(crate) struct Tidying {
    /// Each change of the design makes new ones.
    nets: Arc<Nets>,
    path: String,
    result: Receiver<Result<(Design, Tidied), EditError>>,
}

fn words(done: &Tidied) -> Said {
    let count = |n: usize, words: Said| (n > 0).then_some(words);
    let (moved, wires, texts) = (done.moved.len(), done.wires, done.texts);
    let parts = [
        count(moved, say!("{moved} thing moved|{moved} things moved")),
        count(wires, say!("{wires} net has new wires|{wires} nets have new wires")),
        count(texts, say!("{texts} text has a new place|{texts} texts have new places")),
    ];
    let parts = Said::join(parts.into_iter().flatten(), ", ");
    say!("{}. The connections are the same. Ctrl Z takes it back", parts)
}

impl App {
    pub(crate) fn tidy_page(&mut self) {
        let Some(pages) = self.doc.as_ref().and_then(|d| d.pages.as_ref()) else { return };
        if self.tidying.is_some() {
            return;
        }
        let (send, result) = channel();
        let (mut design, sheet, wake) = (pages.design.clone(), pages.sheet, self.wake.clone());
        self.compute.pool.spawn(move || {
            let done = ecad_neat::tidy(&mut design, sheet).map(|done| (design, done));
            if send.send(done).is_ok() {
                wake();
            }
        });
        let (nets, path) = (pages.nets.clone(), pages.path().to_owned());
        self.tidying = Some(Tidying { nets, path, result });
    }

    pub(crate) fn finish_tidying(&mut self) {
        let Some(tidying) = &self.tidying else { return };
        let pages = self.doc.as_ref().and_then(|d| d.pages.as_ref());
        let is_same = pages.is_some_and(|p| Arc::ptr_eq(&p.nets, &tidying.nets));
        if is_same && (self.moving.is_some() || self.typing.is_some() || self.review.is_some()) {
            return;
        }
        let done = match tidying.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(say!("this program has a fault there")),
            Ok(done) => done.map_err(|e| e.to_string()).map_err(Said::from),
        };
        let Some(Tidying { path, .. }) = self.tidying.take() else { return };
        let (design, done) = match done {
            Err(e) => return self.tell(say!("The page could not be tidied up: {e}"), true),
            Ok((_, done)) if done.is_nothing() => {
                return self.tell(say!("The page is tidy already"), false);
            }
            Ok(_) if !is_same => {
                let text = say!("The schematic changed meanwhile, so nothing was tidied up");
                return self.tell(text.to_owned(), false);
            }
            Ok(done) => done,
        };
        let page = design.sheets.iter().find(|s| s.path == path).map(|s| s.page);
        self.drop_tool();
        if let Some(doc) = &mut self.doc {
            doc.take_design(design, page.as_slice());
        }
        self.behind = true;
        self.after_change();
        self.tell(words(&done), false);
    }
}
