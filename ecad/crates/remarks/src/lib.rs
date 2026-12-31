//! What people say to each other about a design: remarks at a place of the board or of a page, with answers and "done",
//! and the points somebody goes through before the board is made.
//!
//! All of it is in one file beside the project, `NAME.remarks`. KiCad doesn't know it and leaves it alone. The file is
//! a list of what happened, a line for each thing, and no line ever changes. So what two people wrote apart
//! only has to be put together, which git does by itself.

mod file;
mod place;
mod review;
mod seen;

pub use file::{Trouble, teach_git};
pub use place::{Half, On, Place, Stands, Where, on_board, on_page, stands};
pub use review::{How, Point, Review, Tick};
pub use seen::Seen;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A thing that somebody did.
#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    /// Nothing else has it.
    pub id: String,
    pub by: String,
    /// `2026-12-31T10:30:00Z`
    pub time: String,
    pub what: What,
}

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    /// Without a place it is about the whole design.
    Remark { place: Option<Place>, text: String },
    Answer { to: String, text: String },
    Done { to: String, is_done: bool },
    /// Taken away. It stays in the file.
    Away { to: String, is_away: bool },
    /// Somebody's own point for reviews.
    Point { half: Half, text: String },
    /// A point was looked at. `seen` tells what the design was like then.
    Tick { to: String, how: How, seen: String, text: String },
}

/// A remark with all that belongs to it.
#[derive(Clone, PartialEq, Debug)]
pub struct Remark {
    pub id: String,
    /// In the order in which they were made, from 1.
    pub number: usize,
    pub place: Option<Place>,
    pub text: String,
    pub by: String,
    pub time: String,
    pub answers: Vec<Answer>,
    /// By whom, and when.
    pub done: Option<(String, String)>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Answer {
    pub text: String,
    pub by: String,
    pub time: String,
}

/// Everything in the file.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Remarks {
    events: Vec<Event>,
    /// Lines of a newer version, kept as they are.
    others: Vec<String>,
}

/// The file for a board, a schematic or a project.
pub fn path_for(design: &Path) -> PathBuf {
    design.with_extension("remarks")
}

/// The name that goes to what somebody writes here: that for git, or that of the computer's user.
pub fn author(folder: &Path) -> String {
    let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
    let git = Command::new("git").arg("-C").arg(folder).args(["config", "user.name"]).output();
    let git = git.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    let named = |n: &String| !n.is_empty();
    let user = || ["USER", "USERNAME"].iter().find_map(|v| std::env::var(v).ok().filter(named));
    git.filter(named).or_else(user).unwrap_or_else(|| "Somebody".to_owned())
}

/// To the microsecond, always with as many digits, so that the texts sort as the times do.
fn now() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format!("{}.{:06}Z", ecad_fab::Stamp::at(since.as_secs()).time, since.subsec_micros())
}

/// The next microsecond, or nothing at the end of a second.
fn next(time: &str) -> Option<String> {
    let (second, part) = time.strip_suffix('Z')?.split_once('.')?;
    let part = part.parse::<u32>().ok().filter(|p| *p < 999_999)? + 1;
    Some(format!("{second}.{part:06}Z"))
}

impl Event {
    pub fn new(by: &str, what: What) -> Event {
        let by = by.trim();
        Event {
            id: ecad_edit::new_id(),
            by: if by.is_empty() { "Somebody".to_owned() } else { by.to_owned() },
            time: now(),
            what,
        }
    }

    /// What it belongs to, or itself.
    fn about(&self) -> &str {
        match &self.what {
            What::Remark { .. } | What::Point { .. } => &self.id,
            What::Answer { to, .. } | What::Done { to, .. } | What::Away { to, .. } | What::Tick { to, .. } => to,
        }
    }
}

impl Remarks {
    pub fn is_empty(&self) -> bool {
        self.events.is_empty() && self.others.is_empty()
    }

    /// In the order in which they happened.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    fn put(&mut self, event: Event) {
        if self.events.iter().any(|e| e.id == event.id) {
            return;
        }
        let key = |e: &Event| (e.time.clone(), e.id.clone());
        let at = self.events.partition_point(|e| key(e) < key(&event));
        self.events.insert(at, event);
    }

    /// What is said last counts last, also when a clock is behind or two things happen at once: their order would be that
    /// of their ids, which is chance.
    fn put_last(&mut self, mut event: Event) {
        let before = self.events.iter().filter(|e| e.about() == event.about()).map(|e| &e.time).max();
        if let Some(later) = before.filter(|b| **b >= event.time).and_then(|b| next(b)) {
            event.time = later;
        }
        while self.events.iter().any(|e| e.time == event.time) {
            let Some(later) = next(&event.time) else { break };
            event.time = later;
        }
        self.put(event);
    }

    /// Without those that were taken away. The oldest first.
    pub fn all(&self) -> Vec<Remark> {
        let mut out: Vec<Remark> = Vec::new();
        let made = self.events.iter().filter_map(|e| match &e.what {
            What::Remark { place, text } => Some((e, place, text)),
            _ => None,
        });
        for (i, (e, place, text)) in made.enumerate() {
            let mut one = Remark {
                id: e.id.clone(),
                number: i + 1,
                place: place.clone(),
                text: text.clone(),
                by: e.by.clone(),
                time: e.time.clone(),
                answers: Vec::new(),
                done: None,
            };
            let mut away = false;
            // Clocks may differ, so what belongs to it can seem to be older than it.
            for e in self.events.iter().filter(|o| o.about() == one.id) {
                match &e.what {
                    What::Answer { text, .. } => {
                        one.answers.push(Answer { text: text.clone(), by: e.by.clone(), time: e.time.clone() });
                    }
                    What::Done { is_done, .. } => one.done = is_done.then(|| (e.by.clone(), e.time.clone())),
                    What::Away { is_away, .. } => away = *is_away,
                    _ => {}
                }
            }
            if !away {
                out.push(one);
            }
        }
        out
    }

    /// How many remarks nobody has called done.
    pub fn open(&self) -> usize {
        self.all().iter().filter(|r| r.done.is_none()).count()
    }
}
