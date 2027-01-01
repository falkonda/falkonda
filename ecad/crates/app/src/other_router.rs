//! Another autorouter does the tracks: the board goes out as Specctra DSN (`case_file.rs`), and its session comes back here.

use crate::app::{App, Request};
use crate::tools::Command;
use crate::unread::on_disk;
use ecad_rules::Rules;
use ecad_say::say;
use ecad_shape::Places;
use std::path::Path;

pub(crate) fn is_session(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ses"))
}

impl App {
    pub(crate) fn choose_session(&mut self) {
        if self.refuses() {
            return;
        }
        let folder = self.doc.as_ref().and_then(|d| d.path.parent()).map(Path::to_owned);
        self.requests.push(Request::ChooseSession(folder));
    }

    /// The tracks of a session, in the place of those that are not locked.
    pub(crate) fn take_session(&mut self, path: &Path) {
        if self.doc.as_ref().is_none_or(|d| d.is_schematic()) || self.at_start {
            return self.tell(say!("Open the board first that this router worked on"), true);
        }
        if self.refuses() {
            return;
        }
        self.settle();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => return self.tell(say!("{name} can't be read: {}", on_disk(&e)), true),
        };
        let Some(doc) = self.doc.as_mut() else { return };
        let before = doc.board.clone();
        let read = match ecad_specctra::session(&before, &Rules::load(&before, &Places::new(&before)), &text) {
            Ok(read) => read,
            Err(why) => return self.tell(say!("{name}: {why}"), true),
        };
        if let Err(e) = doc.change("Tracks of another router", |e| read.put(e, &before).map(|()| None)) {
            return self.tell(e.to_string(), true);
        }
        let (tracks, vias) = (read.copper.tracks.len(), read.copper.vias.len());
        let left = if read.says.is_empty() { String::new() } else { format!(". {}", read.says.join(". ")) };
        if crate::filling::has_areas(&before) {
            self.run(Command::Fill);
        }
        self.tell(say!("{tracks} tracks and {vias} vias of {name} are on the board{left}"), false);
    }
}
