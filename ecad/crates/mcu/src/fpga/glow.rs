//! Pins with nothing but a lamp. Designs dim them millions of times a second, which no eye sees and no circuit has to
//! work out: from ten thousand times a second on, only the part of the time counts in which the lamp is lit.

use crate::Pin;

/// It is counted anew after this time, in seconds.
const WINDOW: f64 = 2e-4;
/// From so many times in it on it is taken as dimmed, and below so many as switched again.
const MANY: u32 = 4;
const FEW: u32 = 2;
/// A change that is worth to be told.
const STEP: f64 = 0.01;

#[derive(Clone, Debug)]
pub struct Glow {
    pub pin: usize,
    /// What the pin does while its lamp is lit.
    pub lit: Pin,
    is_lit: bool,
    begun: f64,
    /// How often it was switched on, the time since which it is how it is, and for how long it was lit.
    times: u32,
    last: f64,
    sum: f64,
    /// The first and the last time it was switched on, and the sum then.
    first: (f64, f64),
    latest: (f64, f64),
    /// The part of the time in which it is lit, if that is all that counts.
    share: Option<f64>,
    told: f64,
}

impl Glow {
    pub fn new(pin: usize, lit: Pin) -> Glow {
        Glow { pin, lit, is_lit: false, begun: 0.0, times: 0, last: 0.0, sum: 0.0, first: (0.0, 0.0), latest: (0.0, 0.0), share: None, told: 0.0 }
    }

    /// The chip begins anew.
    pub fn rest(&mut self) {
        *self = Glow::new(self.pin, self.lit);
    }

    pub fn share(&self) -> Option<f64> {
        self.share.map(|_| self.told)
    }

    fn begin(&mut self, now: f64) {
        (self.begun, self.times, self.last, self.sum) = (now, 0, now, 0.0);
    }

    /// Over whole turns, so that it doesn't matter when it was begun.
    fn mean(&self) -> f64 {
        ((self.latest.1 - self.first.1) / (self.latest.0 - self.first.0)).clamp(0.0, 1.0)
    }

    /// The pin has changed. Whether somebody has to know.
    pub fn change(&mut self, now: f64, is_lit: bool) -> bool {
        if is_lit == self.is_lit {
            return self.share.is_none();
        }
        if self.share.is_none() && now - self.begun > WINDOW {
            self.begin(now);
        }
        if self.is_lit {
            self.sum += now - self.last;
        }
        (self.is_lit, self.last) = (is_lit, now);
        if is_lit {
            self.times += 1;
            self.latest = (now, self.sum);
            if self.times == 1 {
                self.first = self.latest;
            }
        }
        if self.share.is_none() && self.times >= MANY {
            self.share = Some(self.mean());
            self.told = self.mean();
        }
        self.share.is_none() || self.times == MANY && is_lit
    }

    /// When it is to be looked at again.
    pub fn due(&self) -> f64 {
        self.share.map_or(f64::INFINITY, |_| self.begun + WINDOW)
    }

    /// Counts what there was since the last time. Whether somebody has to know.
    pub fn look(&mut self, now: f64) -> bool {
        if self.times < FEW {
            self.share = None;
            self.begin(now);
            return true;
        }
        let mean = self.mean();
        self.share = Some(mean);
        let is_news = (mean - self.told).abs() > STEP * self.told.max(mean).max(0.05);
        if is_news {
            self.told = mean;
        }
        self.begin(now);
        is_news
    }

    /// What the pin does, as the circuit around it is to see it.
    pub fn shows(&self, does: Pin) -> Pin {
        if self.share.is_some() { self.lit } else { does }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a pin for some time and gives how often somebody was told.
    fn dims(glow: &mut Glow, from: f64, period: f64, part: f64, until: f64) -> usize {
        let (mut now, mut told) = (from, 0);
        while now < until {
            for (at, is_lit) in [(now, true), (now + part * period, false)] {
                while glow.due() <= at {
                    told += usize::from(glow.look(glow.due()));
                }
                told += usize::from(glow.change(at, is_lit));
            }
            now += period;
        }
        told
    }

    #[test]
    fn quick_ones_are_a_part_of_the_time() {
        for (hertz, part) in [(6e6, 0.125), (25e3, 0.3), (1e6, 0.99)] {
            let mut glow = Glow::new(0, Pin::Low);
            let told = dims(&mut glow, 0.0, 1.0 / hertz, part, 0.01);
            assert!(glow.share().is_some_and(|s| (s / part - 1.0).abs() < 0.03), "{hertz}: {:?}", glow.share());
            assert!(told < 16, "{hertz}: {told}");
        }
    }

    #[test]
    fn slow_ones_are_switched() {
        let mut glow = Glow::new(0, Pin::Low);
        assert_eq!(dims(&mut glow, 0.0, 1e-3, 0.5, 0.01), 20);
        assert_eq!(glow.share(), None);
    }

    #[test]
    fn one_that_stops_is_switched_again() {
        let mut glow = Glow::new(0, Pin::Low);
        dims(&mut glow, 0.0, 1e-6, 0.5, 0.001);
        assert!(glow.share().is_some());
        while glow.due().is_finite() {
            glow.look(glow.due());
        }
        assert_eq!(glow.shows(Pin::High), Pin::High);
    }
}
