//! Several ways to do the same thing, built side by side, of which the first one that fits counts.
//!
//! The first way is right most of the time and begins alone. When it is done, or still thinks after a while, the others begin too:
//! one for each core. They are looked at in their order, and one that is ready before those in front of it waits for them a little.
//! What takes too long is left alone: some rounds keep the kernel busy for minutes and cannot be stopped from outside. Its thread
//! ends with the program.
use crate::pace::{Pace, Tick};
use kern_script::kernel::Cancel;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// How long the first one runs alone, as a part of the whole time.
const ALONE: u32 = 4;
/// How long one that is ready waits for those in front of it.
const WAITS: u32 = 8;

enum Lane<T> { New, Runs(Tick, Cancel), Ready(Option<T>, Tick), Over }

pub struct Race<'a, T> {
    pace: &'a Pace,
    begun: Tick,
    /// So long for all of them together.
    pub most: Duration,
    lanes: Vec<Lane<T>>,
    /// Begins the way with this number. The answer is sent back with the number.
    start: Box<dyn Fn(usize, Sender<(usize, Option<T>)>, Cancel) + 'a>,
    say: Sender<(usize, Option<T>)>,
    hear: Receiver<(usize, Option<T>)>,
    /// Something took longer than it may, or could not even begin.
    pub slow: bool,
}

impl<'a, T> Race<'a, T> {
    pub fn new(pace: &'a Pace, ways: usize, most: Duration, start: impl Fn(usize, Sender<(usize, Option<T>)>, Cancel) + 'a) -> Self {
        let (say, hear) = channel();
        Self { pace, begun: pace.now(), most, lanes: (0..ways).map(|_| Lane::New).collect(), start: Box::new(start), say, hear, slow: false }
    }
    fn go(&mut self) {
        let gone = self.pace.since(self.begun);
        for l in &mut self.lanes {
            match l {
                Lane::New if gone > self.most => (*l, self.slow) = (Lane::Over, true),
                // one that began late still gets a while
                Lane::Runs(at, stop) if gone > self.most && self.pace.since(*at) > self.most / ALONE => { stop.cancel(); (*l, self.slow) = (Lane::Over, true); }
                _ => {}
            }
        }
        let alone = matches!(self.lanes.first(), Some(Lane::New | Lane::Runs(..))) && gone < self.most / ALONE;
        let room = if alone { 1 } else { rayon::current_num_threads().max(2) };
        for i in 0..self.lanes.len() {
            if self.lanes.iter().filter(|l| matches!(l, Lane::Runs(..))).count() >= room { break; }
            if !matches!(self.lanes[i], Lane::New) { continue; }
            let stop = Cancel::default();
            self.lanes[i] = Lane::Runs(self.pace.now(), stop.clone());
            (self.start)(i, self.say.clone(), stop);
        }
    }
    /// The next one to look at. None once all are through.
    pub fn next(&mut self) -> Option<T> {
        loop {
            self.go();
            let ready = self.lanes.iter().position(|l| matches!(l, Lane::Ready(..)));
            let before = self.lanes.iter().position(|l| matches!(l, Lane::Runs(..)));
            if let Some(i) = ready && let Lane::Ready(got, at) = &mut self.lanes[i] && (before.is_none_or(|b| b > i) || self.pace.since(*at) > self.most / WAITS) {
                let got = got.take();
                self.lanes[i] = Lane::Over;
                if got.is_some() { return got; }
                continue;
            }
            if self.lanes.iter().all(|l| matches!(l, Lane::Over)) { return None; }
            if let Ok((i, got)) = self.hear.recv_timeout(Duration::from_millis(50)) && matches!(self.lanes[i], Lane::Runs(..)) { self.lanes[i] = Lane::Ready(got, self.pace.now()); }
        }
    }
}

impl<T> Drop for Race<'_, T> { fn drop(&mut self) { for l in &self.lanes { if let Lane::Runs(_, stop) = l { stop.cancel(); } } } }

#[cfg(test)]
mod tests {
    use super::*;
    /// Ways that take so many milliseconds. Those with an end give their number.
    fn run(ways: &'static [(u64, bool)], most: u64) -> (Vec<usize>, bool) {
        let pace = Pace::start();
        let mut r = Race::new(&pace, ways.len(), Duration::from_millis(most), |i, say, _| { std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(ways[i].0)); let _ = say.send((i, ways[i].1.then_some(i))); }); });
        let mut v = vec![];
        while let Some(i) = r.next() { v.push(i); }
        (v, r.slow)
    }
    #[test]
    fn they_come_in_their_order() { assert_eq!(run(&[(10, true), (300, true), (10, true), (100, false), (10, true)], 8000), (vec![0, 1, 2, 4], false)); }
    #[test]
    fn one_that_hangs_does_not_hold_up_the_others() {
        let begun = std::time::Instant::now();
        assert_eq!(run(&[(60_000, true), (10, true), (10, true)], 1600), (vec![1, 2], true));
        assert!(begun.elapsed() < Duration::from_secs(20));
    }
}
