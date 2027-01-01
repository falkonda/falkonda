//! The serial line between a design and a computer. Nobody says how fast it is, so that shows in its edges.

use std::collections::VecDeque;

/// The usual speeds, in bits a second.
const USUAL: [f64; 21] = [
    300.0, 1200.0, 2400.0, 4800.0, 9600.0, 14400.0, 19200.0, 28800.0, 38400.0, 57600.0, 74880.0, 115_200.0, 230_400.0, 250_000.0, 460_800.0, 500_000.0,
    921_600.0, 1e6, 1.5e6, 2e6, 3e6,
];
/// What a computer uses as long as the design has said nothing.
const FIRST: f64 = 115_200.0;
/// So far a speed may be off a usual one.
const NEAR: f64 = 0.06;
/// So many edges tell how long a bit is, or so many bits without one.
const MANY: usize = 24;
const QUIET: f64 = 20.0;
/// The line has been high for the longest time at the start.
const LONG_AGO: f64 = -1e9;

#[derive(Clone, Debug)]
pub struct Line {
    /// The pins of the design.
    pub out: usize,
    pub into: usize,
    /// When the line changed, and to what. The first ones belong to a letter that isn't read yet.
    edges: VecDeque<(f64, bool)>,
    /// The shortest time between two of them.
    shortest: f64,
    last: f64,
    text: Vec<u8>,
    /// What goes to the design, and when.
    going: VecDeque<(f64, bool)>,
}

impl Line {
    pub fn new(out: usize, into: usize) -> Line {
        Line { out, into, edges: VecDeque::new(), shortest: f64::INFINITY, last: LONG_AGO, text: Vec::new(), going: VecDeque::new() }
    }

    /// The chip begins anew.
    pub fn rest(&mut self) {
        self.edges.clear();
        self.going.clear();
        self.last = LONG_AGO;
    }

    /// Bits a second.
    pub fn baud(&self) -> Option<f64> {
        let own = 1.0 / self.shortest;
        let near = USUAL.iter().copied().min_by(|a, b| (a / own).ln().abs().total_cmp(&(b / own).ln().abs()))?;
        self.shortest.is_finite().then_some(if (near / own - 1.0).abs() < NEAR { near } else { own })
    }

    /// The design has changed its pin.
    pub fn see(&mut self, now: f64, is_high: bool) {
        if self.edges.back().map_or(is_high, |e| e.1 == is_high) {
            return;
        }
        // The first low one only says that the line is there, as a pin is low until a design drives it.
        let long = now - self.last;
        if self.last > LONG_AGO {
            self.shortest = self.shortest.min(long);
        }
        self.last = now;
        self.edges.push_back((now, is_high));
        if self.edges.len() > 4 * MANY {
            self.read(now);
        }
    }

    /// Reads the letters that are through.
    fn read(&mut self, now: f64) {
        let Some(baud) = self.baud() else { return };
        let bit = 1.0 / baud;
        if self.edges.len() < MANY && now - self.last < QUIET * bit {
            return;
        }
        while let Some(&(begin, _)) = self.edges.front() {
            if begin + 9.8 * bit > now {
                return;
            }
            let at = |t: f64| self.edges.iter().take_while(|e| e.0 <= t).last().is_none_or(|e| e.1);
            let level = |k: usize| at(begin + (k as f64 + 0.5) * bit);
            let byte = (0..8).fold(0, |b, k| b | u8::from(level(k + 1)) << k);
            if !level(0) && level(9) {
                self.text.push(byte);
            }
            // The next one begins when the line falls behind the last bit.
            let end = begin + 9.5 * bit;
            while self.edges.front().is_some_and(|e| e.0 <= end || e.1) {
                self.edges.pop_front();
            }
        }
    }

    pub fn said(&mut self, now: f64) -> Vec<u8> {
        self.read(now);
        std::mem::take(&mut self.text)
    }

    /// Sends letters to the design.
    pub fn hear(&mut self, now: f64, bytes: &[u8]) {
        let bit = 1.0 / self.baud().unwrap_or(FIRST);
        let mut at = self.going.back().map_or(now, |g| g.0.max(now));
        for byte in bytes {
            let bits = u16::from(*byte) << 1 | 1 << 9;
            for k in 0..10 {
                self.going.push_back((at, bits >> k & 1 != 0));
                at += bit;
            }
        }
        if !bytes.is_empty() {
            self.going.push_back((at, true));
        }
    }

    pub fn due(&self) -> f64 {
        self.going.front().map_or(f64::INFINITY, |g| g.0)
    }

    pub fn next(&mut self) -> Option<(usize, bool)> {
        self.going.pop_front().map(|g| (self.into, g.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a design would do that sends letters.
    fn sends(line: &mut Line, text: &[u8], baud: f64, mut now: f64) -> f64 {
        for byte in text {
            let bits = u16::from(*byte) << 1 | 1 << 9;
            for k in 0..10 {
                line.see(now + f64::from(k) / baud, bits >> k & 1 != 0);
            }
            now += 10.0 / baud;
        }
        now
    }

    #[test]
    fn finds_the_speed_by_itself() {
        for (baud, usual) in [(115_384.6, 115_200.0), (9600.0, 9600.0), (1_000_000.0, 1e6), (640_000.0, 640_000.0)] {
            let mut line = Line::new(0, 1);
            let end = sends(&mut line, b"Hello, FPGA! \x00\xFF", baud, 0.01);
            assert_eq!(line.said(end + 1.0), b"Hello, FPGA! \x00\xFF", "{baud}");
            assert!((line.baud().expect("a speed") / usual - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn nothing_is_lost_between_two_looks() {
        let mut line = Line::new(0, 1);
        let text: Vec<u8> = (0..=255).chain(0..=255).collect();
        let (mut now, mut said) = (0.0, Vec::new());
        for piece in text.chunks(3) {
            now = sends(&mut line, piece, 9600.0, now);
            said.extend(line.said(now - 5e-4));
        }
        said.extend(line.said(now + 1.0));
        assert_eq!(said, text);
    }

    #[test]
    fn what_a_computer_sends_comes_back_the_same() {
        let mut line = Line::new(0, 1);
        line.hear(0.5, b"ok\n");
        let mut other = Line::new(1, 0);
        let mut end = 0.0;
        while line.due().is_finite() {
            end = line.due();
            let level = line.next().is_some_and(|n| n.1);
            other.see(end, level);
        }
        assert_eq!(other.said(end + 1.0), b"ok\n");
    }
}
