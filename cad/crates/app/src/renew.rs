//! New versions of the program itself. This one only shows them and restarts. Finding and installing them is the work of
//! whoever built it in, a `Renewal` from the `Maker`. Without one, nothing about new versions shows.
use ecad_say::{Said, say};
use crate::app::{App, BAR, Sheet, Want};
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
    fn install(&mut self, back: bool, open: Option<&Path>) -> Result<(), Said>;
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
    /// The version that the sign in the bar stands for. It comes and goes only while nobody is busy up there.
    sign: Option<String>,
    /// Somebody wants it later. Then only the icon stays, until the next start.
    later: Option<String>,
    /// The window closes to restart: back into the version before, or else into the new one. And what was in front.
    restart: Option<(bool, Option<PathBuf>)>,
    /// The window closes to open the same version again, with this.
    pub anew: Option<Option<PathBuf>>,
}

impl App {
    /// Begins to look for new versions, if whoever made this program can do that.
    pub fn renews(&mut self) {
        let ring = self.ring_of_guests();
        let alone = self.set.renew;
        self.renews.from = self.guests.maker.as_mut().and_then(|m| m.renewal(alone, ring));
        let Some(r) = &mut self.renews.from else { return };
        self.renews.now = r.tidings();
        if let Some(s) = r.greeting() { self.tell(&s, Some((say!("What is new"), act(|a| a.show_new())))); }
    }
    /// The page about new versions.
    pub fn show_new(&mut self) { if self.renews.from.is_some() { self.sheet = Some(Sheet::Settings("new")); self.dirty = true; } }
    /// The version that waits for a restart.
    pub fn waits(&self) -> Option<&str> { match &self.renews.now.step { Step::Ready(v) => Some(v), _ => None } }
    /// The version that the sign in the bar stands for, and whether only its icon shows.
    pub fn sign_of_new(&self) -> Option<(&str, bool)> { self.renews.sign.as_deref().map(|v| (v, self.renews.later.as_deref() == Some(v))) }
    /// Opens what hangs from the sign.
    pub fn show_ready(&mut self) { if self.renews.sign.is_some() { (self.menu, self.ring, self.sheet) = (None, None, Some(Sheet::Ready)); self.dirty = true; } }
    pub fn restart_later(&mut self) { self.renews.later = self.renews.sign.clone(); self.sheet = None; self.dirty = true; }
    /// What a restart would end, in a sentence.
    pub fn at_work(&self) -> Option<Said> {
        if self.saving.is_some() || self.longest().is_some() { return Some(say!("Something is still being made. A restart ends that.")); }
        self.guests.seats.iter().find_map(|s| s.guest.at_work().map(Said::from))
    }
    /// Looks whether there is something new to show.
    pub fn renews_tick(&mut self) {
        let Some(r) = &mut self.renews.from else { return };
        let now = r.tidings();
        if now != self.renews.now { self.renews.now = now; self.dirty = true; }
        let calm = self.menu.is_none() && self.sheet.is_none() && self.find.is_none() && self.naming.is_none() && !(0.0..BAR).contains(&self.pointer.y);
        if calm && self.waits() != self.renews.sign.as_deref() { self.renews.sign = self.waits().map(String::from); self.dirty = true; }
    }
    pub fn renew(&mut self, f: impl FnOnce(&mut dyn Renewal)) { if let Some(r) = &mut self.renews.from { f(&mut **r); } self.renews_tick(); self.dirty = true; }
    /// Closes everything as usual, and opens the other version then.
    pub fn restart(&mut self, back: bool) { self.stay(); self.renews.restart = Some((back, self.in_front())); self.leave(); }
    /// Closes everything as usual, and opens this version again.
    pub fn restart_same(&mut self) { self.stay(); self.renews.anew = Some(self.in_front()); self.leave(); }
    fn in_front(&self) -> Option<PathBuf> { self.guests.here().and_then(|s| s.guest.path()).or_else(|| self.file.path.clone()) }
    fn leave(&mut self) { self.sheet = None; self.go_close(); }
    pub fn stay(&mut self) { (self.renews.restart, self.renews.anew) = (None, None); }
    /// Nothing would be lost any more.
    pub fn closes(&mut self) {
        if let Some((back, open)) = self.renews.restart.take() && let Some(r) = &mut self.renews.from && let Err(e) = r.install(back, open.as_deref()) {
            self.tell(&e, None);
            return;
        }
        self.wants.push(Want::Close);
    }
}
/// Opens this program once more, for when its window is about to go. What only the process of now was told, or was tried with, does not count for it.
pub fn open_anew(p: Option<&Path>) -> std::io::Result<()> {
    let own = std::env::current_exe()?;
    // a new version was put in its place meanwhile
    let own = own.to_str().and_then(|s| s.strip_suffix(" (deleted)")).filter(|_| !own.exists()).map_or(own.clone(), PathBuf::from);
    let mut c = std::process::Command::new(own);
    for n in [crate::sleeper::HIDE, "ECAD_SHOWN", "ECAD_SMALL_CARD"] { c.env_remove(n); }
    #[cfg(unix)] std::os::unix::process::CommandExt::process_group(&mut c, 0);
    c.args(p).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(drop)
}
/// A few points of what is new, out of all lines of the notes. Those also say how to install and what does not work yet,
/// which is not what somebody asks who has the program already.
pub fn points(all: &[String]) -> Vec<&str> {
    let point = |l: &str| l.starts_with('•');
    let head = |l: &str| { let l = l.to_lowercase(); l.starts_with("new") || l.starts_with("what") };
    let from = match all.iter().position(|l| head(l)) { Some(i) => i + 1, None if all.first().is_some_and(|l| point(l)) => 0, None => return vec![] };
    all[from..].iter().map(|l| l.as_str()).filter(|l| !l.is_empty()).skip_while(|l| !point(l)).take_while(|l| point(l)).take(4).map(|l| l.trim_start_matches('•').trim()).collect()
}
/// A time as people say it.
pub fn ago(s: u64) -> Said { match s / 60 { 0 => say!("just now"), n if n < 60 => say!("{n} minute ago|{n} minutes ago"), n if n < 48 * 60 => say!("{n} hour ago|{n} hours ago", n = n / 60), n => say!("{n} day ago|{n} days ago", n = n / 1440) } }
