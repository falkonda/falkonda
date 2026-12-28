//! New versions of the program itself. This one only shows them and restarts. Finding and installing them is the work of
//! whoever built it in, a `Renewal` from the `Maker`. Without one, nothing about new versions shows.
use crate::app::{App, Sheet, Want};
use crate::kit::act;
use std::path::{Path, PathBuf};

/// How far a new version is.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Step {
    /** Nobody has looked yet. */ #[default] Quiet, Looking, /** There is nothing newer. */ Newest,
    /** It is fetched when a person wants it. */ Found(String), /** How much of it is here, from 0 to 1. */ Coming(String, f32),
    /** It opens with a restart. */ Ready(String), /** And why. */ Failed(String),
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tidings {
    pub step: Step,
    /// How large the new one is, in MB.
    pub size: u64,
    /// How long ago it was looked, in seconds.
    pub looked: Option<u64>,
    /// The version that can be gone back to.
    pub before: Option<String>,
    /// The version that did not work or was left again. It only comes back when a person looks for it.
    pub left: Option<String>,
    /// What is new: in which version, and line by line.
    pub notes: Option<(String, Vec<String>)>,
}
pub trait Renewal {
    fn tidings(&mut self) -> Tidings;
    /// Looks now.
    fn look(&mut self);
    /// Gets what was found.
    fn fetch(&mut self);
    /// Whether it looks and gets things by itself.
    fn alone(&mut self, on: bool);
    /// Puts the version that is ready in place, or the one before. It opens with this file when `end` is called.
    fn install(&mut self, back: bool, open: Option<&Path>) -> Result<(), String>;
    /// The window is about to go.
    fn end(&mut self);
    /// The first picture is on the screen.
    fn shown(&mut self);
    /// What is to be said once after a start.
    fn greeting(&mut self) -> Option<String>;
    /// Where one gets it by hand.
    fn page(&self) -> &'static str;
}

#[derive(Default)]
pub struct Renews {
    pub from: Option<Box<dyn Renewal>>, pub now: Tidings,
    /// The window closes to restart: back into the version before, or else into the new one. And what was in front.
    restart: Option<(bool, Option<PathBuf>)>,
}

impl App {
    /// Begins to look for new versions, if whoever made this program can do that.
    pub fn renews(&mut self) {
        let ring = self.ring_of_guests();
        let alone = self.set.renew;
        self.renews.from = self.guests.maker.as_mut().and_then(|m| m.renewal(alone, ring));
        let Some(r) = &mut self.renews.from else { return };
        self.renews.now = r.tidings();
        if let Some(s) = r.greeting() { self.tell(&s, Some(("What is new", act(|a| a.show_new())))); }
    }
    /// The page about new versions.
    pub fn show_new(&mut self) { if self.renews.from.is_some() { self.sheet = Some(Sheet::Settings("new")); self.dirty = true; } }
    /// The version that waits for a restart.
    pub fn waits(&self) -> Option<&str> { match &self.renews.now.step { Step::Ready(v) => Some(v), _ => None } }
    /// Looks whether there is something new to show.
    pub fn renews_tick(&mut self) {
        let Some(r) = &mut self.renews.from else { return };
        let now = r.tidings();
        if now != self.renews.now { self.renews.now = now; self.dirty = true; }
    }
    pub fn renew(&mut self, f: impl FnOnce(&mut dyn Renewal)) { if let Some(r) = &mut self.renews.from { f(&mut **r); } self.renews_tick(); self.dirty = true; }
    /// Closes everything as usual, and opens the other version then.
    pub fn restart(&mut self, back: bool) { self.sheet = None; let open = self.guests.here().and_then(|s| s.guest.path()).or_else(|| self.file.path.clone()); self.renews.restart = Some((back, open)); self.go_close(); }
    pub fn stay(&mut self) { self.renews.restart = None; }
    /// Nothing would be lost any more.
    pub fn closes(&mut self) {
        if let Some((back, open)) = self.renews.restart.take() && let Some(r) = &mut self.renews.from && let Err(e) = r.install(back, open.as_deref()) {
            self.tell(&e, None);
            return;
        }
        self.wants.push(Want::Close);
    }
}
/// A time as people say it.
pub fn ago(s: u64) -> String { let (n, u) = match s / 60 { 0 => return "just now".into(), m if m < 60 => (m, "minute"), m if m < 48 * 60 => (m / 60, "hour"), m => (m / 1440, "day") }; format!("{n} {u}{} ago", if n == 1 { "" } else { "s" }) }
