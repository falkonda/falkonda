//! What takes time, shown as it is. A bar is full only when the work is finished. If nobody knows how much is left, a line
//! moves, with what is done now and for how long. What is told about it stays until it is over.
use ecad_say::{Said, say};
use crate::app::{App, Sheet};
use crate::kit::El;
use crate::theme::T;
use crate::picture::lasts;
use crate::renew::Step;
use app_picture::{Activity, Progress};
use app_ui::el::draw;
use app_ui::geom::{Color, rect};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// Shorter work than this is not worth a word, in milliseconds.
const PATIENCE: f64 = 250.0;
/// From one place of a moving line to the next.
const BEAT: f64 = 40.0;
/// Where a bar ends for as long as something is still to be done.
const ALMOST: f32 = 0.97;

/// Work beside the window that has a name. It is over when the other end is gone, also after a crash.
struct Long { text: Said, since: f64, holds: Weak<()> }
#[derive(Default)]
pub struct Going { long: Vec<Long>, /** What each display shows now, and since when. */ spans: Vec<(&'static str, u64, f64)>, drawn: f64 }

/// What saving a picture or a film is at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase { Ready, Light, Noise, Film, Write }

impl App {
    /// Says what is done now, for as long as somebody holds what this gives back.
    pub fn long(&mut self, text: Said) -> Arc<()> {
        let mine = Arc::new(());
        self.going.long.push(Long { text: Said::from(text), since: self.clock, holds: Arc::downgrade(&mine) });
        mine
    }
    /// The longest work beside the window, and how long it has taken.
    pub fn longest(&self) -> Option<(&Said, f64)> { self.going.long.iter().map(|l| (&l.text, self.clock - l.since)).find(|l| l.1 >= PATIENCE) }
    /// How long a display has shown what it shows now.
    pub fn been(&self, what: &str) -> f64 { self.going.spans.iter().find(|s| s.0 == what).map_or(0.0, |s| self.clock - s.2) }
    /// The displays with a moving line, and what each is at.
    fn moving(&self) -> Vec<(&'static str, u64)> {
        let mut l = vec![];
        if let Some(w) = self.work() && self.worker.building() && !w.quick && self.clock - w.touched > 400.0 { l.push(("build", u64::from(self.worker.at()))); }
        if let Some(s) = &self.saving { let p = s.phase(); if p != Phase::Light { l.push(("save", p as u64)); } }
        else if let Some(p) = self.page() && !p.paused && p.why.is_none() { if let Some(n) = open_end(p.progress.as_ref()) { l.push(("page", n)); } }
        if let Some(c) = &self.coming && matches!(self.sheet, Some(Sheet::Coming)) { l.push(("coming", c.at as u64)); }
        if matches!(self.sheet, Some(Sheet::Settings(_))) { match &self.renews.now.step { Step::Looking => l.push(("renew", 0)), Step::Coming(_, s) if here(*s) => l.push(("renew", 1)), _ => {} } }
        if self.longest().is_some() { l.push(("long", 0)); }
        l
    }
    pub fn going_tick(&mut self) {
        let was = self.going.long.len();
        self.going.long.retain(|l| l.holds.strong_count() > 0);
        let (now, clock) = (self.moving(), self.clock);
        let g = &mut self.going;
        if g.long.len() != was { self.dirty = true; }
        g.spans.retain(|s| now.iter().any(|n| (n.0, n.1) == (s.0, s.1)));
        for (what, at) in &now { if !g.spans.iter().any(|s| s.0 == *what) { g.spans.push((what, *at, clock)); } }
        if !now.is_empty() && clock - g.drawn >= self.beat() { (self.going.drawn, self.dirty) = (clock, true); }
    }
    /// Without movement only the seconds go on.
    fn beat(&self) -> f64 { if self.calm() { 1000.0 } else { BEAT } }
    pub fn going_wake(&self) -> Option<f64> {
        if !self.moving().is_empty() { return Some(self.going.drawn.max(self.clock - self.beat()) + self.beat()); }
        self.going.long.iter().map(|l| l.since + PATIENCE).reduce(f64::min)
    }
}

/// The picture on the page is at something that cannot be measured: 0 before the first light, 1 while the noise goes.
pub fn open_end(g: Option<&Progress>) -> Option<u64> {
    match g.map(|g| (g.activity, g.samples)) { None | Some((Activity::Preparing | Activity::Rendering, 0)) => Some(0), Some((Activity::Cleaning, _)) => Some(1), _ => None }
}
/// All of a new version is here; what comes now cannot be measured.
pub fn here(share: f32) -> bool { share >= 0.995 }
/// "12 s so far" once it has taken long enough to wonder.
pub fn took(ms: f64) -> Option<Said> { (ms >= 2000.0).then(|| say!("{} so far", lasts(Duration::from_secs_f64((ms / 1000.0).floor())))) }
/// The same behind other words.
pub fn so_far(what: &Said, ms: f64) -> Said { took(ms).map_or_else(|| what.clone(), |s| say!("{what}, {s}")) }

/// How far something is: `share` is done, and in the rest a light moves if it is not known when that comes.
pub fn bar(a: &App, share: Option<f32>, moves: bool, back: Color, front: Color) -> El {
    let (done, at) = (share.unwrap_or(0.0).clamp(0.0, ALMOST), if a.calm() { None } else { Some((a.clock / 1500.0).fract() as f32) });
    draw(move |b, k| {
        let r = k.r;
        b.fill(r, 2.0, back);
        let x = r.w * done;
        if moves {
            let rest = rect(r.x + x, r.y, r.w - x, r.h);
            let c = if share.is_some() { front.fade(0.45) } else { front };
            match at { Some(p) => { let w = (rest.w * 0.3).max(16.0); let q = rect(rest.x - w + (rest.w + w) * p, r.y, w, r.h).meet(rest); if q.w > 0.0 { b.fill(q, 2.0, c); } } None => b.fill(rest, 2.0, front.fade(0.35)) }
        }
        if share.is_some() { b.fill(rect(r.x, r.y, x.max(4.0), r.h), 2.0, front); }
    }).h(4.0)
}
/// The same in the colours of a page.
pub fn line_of(a: &App, t: T, share: Option<f32>, moves: bool) -> El { bar(a, share, moves, t.well, t.blue) }
