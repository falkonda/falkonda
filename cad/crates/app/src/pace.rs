//! How long pictures take. Only the page about speed shows it, and only while it is open the part turns for it.
use crate::app::{App, Sheet};
use std::collections::VecDeque;

/// So many pictures are shown.
pub const SHOWN: usize = 60;

pub struct Pace {
    /// Milliseconds from one picture of the screen to the next.
    pub every: f64,
    /// When each picture was made, and how many milliseconds of work it was.
    list: VecDeque<(f64, f64)>,
    /// How the part stood before it was turned.
    stood: Option<(u32, f64)>,
}
impl Default for Pace { fn default() -> Self { Self { every: 1e3 / 60.0, list: VecDeque::new(), stood: None } } }
impl Pace {
    pub fn took(&self) -> impl Iterator<Item = f64> + '_ { self.list.iter().map(|l| l.1) }
    /// Pictures per second, once there are enough to say.
    pub fn rate(&self) -> Option<f64> {
        let (a, b) = (self.list.front()?.0, self.list.back()?.0);
        (self.list.len() > 10 && b > a).then(|| (self.list.len() - 1) as f64 * 1e3 / (b - a))
    }
}

impl App {
    /// Whether pictures are timed now.
    pub fn paced(&self) -> bool { self.pace.is_some() && matches!(self.sheet, Some(Sheet::Settings("speed"))) }
    pub fn picture_took(&mut self, ms: f64, every: Option<f64>) {
        let now = self.clock;
        let Some(p) = &mut self.pace else { return };
        p.every = every.unwrap_or(p.every);
        p.list.push_back((now, ms));
        while p.list.len() > SHOWN { p.list.pop_front(); }
    }
    /// Turns the part while the page is open, and puts it back as it stood.
    pub fn pace_tick(&mut self, ms: f64) -> bool {
        let (open, calm, here) = (self.paced(), self.calm(), self.here);
        let Some(p) = &mut self.pace else { return false };
        if !open {
            p.list.clear();
            let Some((id, yaw)) = p.stood.take() else { return false };
            if let Some(w) = self.works.iter_mut().find(|w| w.id == id) { (w.scene.cam.yaw, w.moved) = (yaw, true); }
            self.dirty = true;
            return false;
        }
        if let Some(w) = self.works.iter_mut().find(|w| Some(w.id) == here) {
            p.stood.get_or_insert((w.id, w.scene.cam.yaw));
            if !calm { w.scene.cam.yaw += ms * 0.00024; }
            w.moved = true;
        }
        self.dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_per_second_come_from_when_they_were_made() {
        let mut p = Pace::default();
        assert!(p.rate().is_none());
        for i in 0..30 { p.list.push_back((1000.0 + i as f64 * 8.0, 2.5)); }
        assert!((p.rate().unwrap() - 125.0).abs() < 1e-9);
        assert_eq!(p.took().count(), 30);
    }
}
