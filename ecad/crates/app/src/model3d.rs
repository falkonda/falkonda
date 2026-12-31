//! 3D models on the board that belong to no part: a screw, a cable, a display.

use ecad_say::{say, word};
use crate::app::{App, Request};
use crate::document::{Document, Target};
use crate::settings::Setting;
use ecad_board::{EditError, Layer};
use ecad_geom::pt;
use ecad_space::Loose;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// A model on its way to the board.
struct Read {
    name: String,
    bytes: Vec<u8>,
    loose: Loose,
}

#[derive(Default)]
pub(crate) struct Loosely {
    /// The next file is for this and not a part or a case.
    asked: bool,
    coming: Option<(PathBuf, Receiver<Result<Read, String>>)>,
}

impl Document {
    /// The model without a part that this footprint is.
    pub(crate) fn model3d(&self, part: u32) -> Option<Loose> {
        Loose::of(&self.board, &self.board.footprints[part as usize])
    }

    /// Lifts or turns models. They stay selected.
    pub(crate) fn set_loose(&mut self, targets: &[Target], s: &Setting, value: f64, label: &str) -> Result<(), EditError> {
        let mut all = Vec::new();
        for t in targets {
            let Target::Part(f) = *t else { continue };
            let Some(mut loose) = self.model3d(f) else { continue };
            match s {
                Setting::Rise => loose.rise = value,
                Setting::TurnX => loose.turn[0] = value,
                _ => loose.turn[1] = value,
            }
            all.push((self.board.footprints[f as usize].node, loose));
        }
        self.change(label, |e| all.iter().try_for_each(|(node, l)| l.apply(e, *node)).map(|()| None))
    }
}

impl App {
    pub(crate) fn ask_for_model(&mut self) {
        let Some(doc) = self.doc.as_ref().filter(|d| !d.is_schematic()) else { return };
        let folder = doc.path.parent().map(Into::into);
        self.loosely.asked = true;
        self.requests.push(Request::ChooseBody(folder));
    }

    /// Whether this file was asked for as a model without a part.
    pub(crate) fn takes_model(&mut self, path: &Path) -> bool {
        std::mem::take(&mut self.loosely.asked) && ecad_space::is_model(path) && self.doc.as_ref().is_some_and(|d| !d.is_schematic())
    }

    /// Reads the file in the background and puts it where one looks.
    pub fn bring_model(&mut self, path: PathBuf) {
        let (send, result) = channel();
        let (file, wake) = (path.clone(), self.wake.clone());
        self.compute.pool.spawn(move || {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let read = std::fs::read(&file).map_err(|e| e.to_string());
            let read = read.and_then(|bytes| Ok(Read { loose: Loose::read(&name, &bytes)?, name, bytes }));
            if send.send(read).is_ok() {
                wake();
            }
        });
        self.loosely.coming = Some((path, result));
    }

    pub(crate) fn take_loose_model(&mut self) {
        let Some((path, result)) = &self.loosely.coming else { return };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let read = match result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it could not be read".to_owned()),
            Ok(read) => read,
        };
        self.loosely.coming = None;
        let Read { name, bytes, loose } = match read {
            Ok(read) => read,
            Err(why) => return self.tell(format!("{name}: {why}"), true),
        };
        if self.doc.as_ref().is_none_or(|d| d.is_schematic()) {
            return;
        }
        let [w, h] = self.camera.size();
        let [x, y] = self.camera.to_board([w / 2.0, h / 2.0]);
        let grid = 100_000.0;
        let near = |v: f64| ((v / grid).round() * grid) as i32;
        let side = if self.camera.flipped() { Layer::B_CU } else { Layer::F_CU };
        self.change(word!("Place a 3D model"), |e| Ok(Some(vec![loose.add(e, &name, &bytes, pt(near(x), near(y)), side)?])));
        self.tell(say!("{name} is on the board. Drag it to its place; height and turns are at the right"), false);
    }
}
