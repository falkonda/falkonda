//! A clock that goes as fast as this computer works.
//!
//! The limits for steps are times, and a step that needs three seconds on a quiet computer needs nine on a busy or an old one. With a
//! plain clock the same file would come out with fewer steps there. So a small sum is done again and again, and while it takes twice as
//! long as it should, this clock goes half as fast.
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Time by this clock.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub struct Tick(Duration);
/// Never slower than this, so that an end comes in any case.
const MOST: f64 = 3.0;
/// How long the sum takes on the computer that the limits were made for.
const USUAL: f64 = 10.0e-3;
const ROUNDS: u32 = 1_000_000;
const REST: Duration = Duration::from_millis(190);

#[derive(Clone)]
pub struct Pace(Arc<Mutex<State>>);
struct State { at: Instant, sum: Duration, slow: f64 }

impl State {
    fn now(&self) -> Duration { self.sum + self.at.elapsed().div_f64(self.slow) }
    fn turn(&mut self, slow: f64) { (self.sum, self.at) = (self.now(), Instant::now()); self.slow = slow.clamp(1.0, MOST); }
}

/// Something that keeps one core busy and that no compiler can leave out.
fn sum() -> f64 {
    let begun = Instant::now();
    let mut x = std::hint::black_box(0x9e37_79b9_7f4a_7c15_u64);
    for i in 0..ROUNDS { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x = (x as f64).sqrt().to_bits() ^ x.wrapping_add(u64::from(i)); }
    std::hint::black_box(x);
    begun.elapsed().as_secs_f64()
}

impl Pace {
    /// It goes on for as long as somebody holds it.
    pub fn start() -> Self {
        let me = Self(Arc::new(Mutex::new(State { at: Instant::now(), sum: Duration::ZERO, slow: 1.0 })));
        let look: Weak<_> = Arc::downgrade(&me.0);
        // Without the thread it is a plain clock.
        let _ = std::thread::Builder::new().name("pace".into()).spawn(move || {
            // A build for finding mistakes is slow everywhere: there only the best time so far says what is usual.
            let mut usual = if cfg!(debug_assertions) { f64::MAX } else { USUAL };
            let mut last = [1.0; 3];
            for i in 0.. {
                let took = sum();
                if cfg!(debug_assertions) { usual = usual.min(took); }
                // One of them alone may have been held up by chance.
                last[i % 3] = took / usual;
                let Some(s) = look.upgrade() else { break };
                if let Ok(mut s) = s.lock() { s.turn(last.iter().sum::<f64>() / 3.0); }
                drop(s);
                std::thread::sleep(REST);
            }
        });
        me
    }
    pub fn now(&self) -> Tick { Tick(self.0.lock().map_or(Duration::ZERO, |s| s.now())) }
    pub fn since(&self, t: Tick) -> Duration { self.now().0.saturating_sub(t.0) }
    /// Waits for an answer, `most` by this clock.
    pub fn hear<T>(&self, from: &std::sync::mpsc::Receiver<T>, most: Duration) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
        let begun = self.now();
        loop {
            // Going by the plain clock it can only be too early, and then it is asked again.
            let left = most.saturating_sub(self.since(begun));
            match from.recv_timeout(left) { Err(std::sync::mpsc::RecvTimeoutError::Timeout) if self.since(begun) < most => {} r => return r }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_slow_computer_gets_more_time() {
        let mut s = State { at: Instant::now(), sum: Duration::ZERO, slow: 1.0 };
        let ago = |s: &mut State| s.at = Instant::now().checked_sub(Duration::from_secs(6)).unwrap();
        ago(&mut s);
        s.turn(2.0);
        assert!((s.now().as_secs_f64() - 6.0).abs() < 0.1, "{:?}", s.now());
        ago(&mut s);
        s.turn(50.0);
        assert!((s.now().as_secs_f64() - 9.0).abs() < 0.1, "half as fast: {:?}", s.now());
        ago(&mut s);
        s.turn(0.1);
        assert!((s.now().as_secs_f64() - 11.0).abs() < 0.1, "never slower than a third: {:?}", s.now());
        ago(&mut s);
        assert!((s.now().as_secs_f64() - 17.0).abs() < 0.1, "and never faster than the plain clock: {:?}", s.now());
    }
    #[test]
    fn an_answer_is_waited_for() {
        let p = Pace::start();
        let (say, hear) = std::sync::mpsc::channel();
        let begun = p.now();
        assert!(p.hear(&hear, Duration::from_millis(300)).is_err());
        assert!(p.since(begun) >= Duration::from_millis(300));
        say.send(7).unwrap();
        assert_eq!(p.hear(&hear, Duration::ZERO), Ok(7));
    }
}
