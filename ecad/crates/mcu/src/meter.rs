//! The current that a processor takes, by what it does.

/// What a processor is at, as far as its supply sees it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Phase {
    /// It computes.
    #[default]
    Works,
    /// It has nothing to do, but its clocks run on.
    Waits,
    /// Its clocks stand still and it goes on where it was, which makers call light sleep or stop.
    Naps,
    /// Nearly all of it has no power or no clock: deep sleep, standby or power-down.
    Sleeps,
    /// Its radio listens.
    Hears,
    /// Its radio sends.
    Sends,
}

impl Phase {
    pub const ALL: [Phase; 6] = [Phase::Works, Phase::Waits, Phase::Naps, Phase::Sleeps, Phase::Hears, Phase::Sends];

    /// Whether nothing of it runs but what wakes it.
    pub fn is_asleep(self) -> bool {
        matches!(self, Phase::Naps | Phase::Sleeps)
    }
}

/// The seconds and the ampere seconds of each phase, in the order of [`Phase::ALL`].
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Spent {
    pub seconds: [f64; 6],
    pub charge: [f64; 6],
}

impl Spent {
    fn add(&mut self, phase: Phase, seconds: f64, amps: f64) {
        self.seconds[phase as usize] += seconds;
        self.charge[phase as usize] += seconds * amps;
    }

    /// What came since an earlier moment.
    pub fn since(&self, before: &Spent) -> Spent {
        let of = |now: [f64; 6], old: [f64; 6]| std::array::from_fn(|i| (now[i] - old[i]).max(0.0));
        Spent { seconds: of(self.seconds, before.seconds), charge: of(self.charge, before.charge) }
    }

    /// The mean current in a phase.
    pub fn amps(&self, phase: Phase) -> f64 {
        let seconds = self.seconds[phase as usize];
        if seconds > 0.0 { self.charge[phase as usize] / seconds } else { 0.0 }
    }
}

/// Amperes while it computes and while it only waits for an interrupt.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(crate) struct Need {
    pub works: f64,
    pub waits: f64,
    /// What it is at. [`Phase::Works`] stands for working and waiting by turns.
    pub phase: Phase,
}

impl Need {
    pub fn awake(works: f64, waits: f64) -> Need {
        Need { works, waits, phase: Phase::Works }
    }

    /// The same whether it computes or not.
    pub fn flat(amps: f64, phase: Phase) -> Need {
        Need { works: amps, waits: amps, phase }
    }

    /// Whether the supply of a board would notice the step from one to the other: a milliampere, or into
    /// sleep and out of it.
    pub fn is_far(self, from: Need) -> bool {
        let (a, b) = (self.waits, from.waits);
        (a - b).abs() > 1e-3 || a.max(b) > 5.0 * a.min(b).max(1e-7)
    }

    /// What it is at while it only waits. Some take next to nothing then, without any other sleep.
    fn waits_as(self) -> Phase {
        let is_little = self.waits < 2e-4 && self.waits < 0.1 * self.works;
        if is_little { Phase::Naps } else { Phase::Waits }
    }
}

/// Adds up the charge.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Meter {
    pub need: Need,
    /// Seconds until which it is counted, and how many of them it had only waited by then.
    at: f64,
    waited: f64,
    /// Ampere seconds.
    charge: f64,
    spent: Spent,
}

impl Meter {
    /// Seconds of work and of waiting since the last change.
    fn spans(&self, now: f64, waited: f64) -> (f64, f64) {
        let span = (now - self.at).max(0.0);
        let waited = (waited - self.waited).clamp(0.0, span);
        (span - waited, waited)
    }

    /// The charge until a moment, if nothing but its waiting has changed since the last one.
    pub fn charge(&self, now: f64, waited: f64) -> f64 {
        let (works, waits) = self.spans(now, waited);
        self.charge + works * self.need.works + waits * self.need.waits
    }

    /// The same by what it was at.
    pub fn spent(&self, now: f64, waited: f64) -> Spent {
        let (works, waits) = self.spans(now, waited);
        let mut spent = self.spent;
        let need = self.need;
        spent.add(need.phase, works, need.works);
        spent.add(if need.phase == Phase::Works { need.waits_as() } else { need.phase }, waits, need.waits);
        spent
    }

    /// What it is at now.
    pub fn phase(&self, only_waits: bool) -> Phase {
        if only_waits && self.need.phase == Phase::Works { self.need.waits_as() } else { self.need.phase }
    }

    /// From this moment on it needs something else. Whether that is much more or less.
    pub fn change(&mut self, now: f64, waited: f64, need: Need) -> bool {
        self.charge = self.charge(now, waited);
        self.spent = self.spent(now, waited);
        (self.at, self.waited) = (now, waited);
        let old = std::mem::replace(&mut self.need, need);
        need.is_far(old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_and_waiting_count_as_long_as_they_last() {
        let mut meter = Meter::default();
        assert!(meter.change(1.0, 0.0, Need::awake(0.03, 0.01)));
        // Two seconds, half a second of them without anything to do.
        assert!((meter.charge(3.0, 0.5) - (1.5 * 0.03 + 0.5 * 0.01)).abs() < 1e-12);
        assert!(!meter.change(3.0, 0.5, Need::awake(0.03, 0.0101)));
        assert!(meter.change(3.0, 0.5, Need::flat(7e-6, Phase::Sleeps)));
        assert!((meter.charge(1003.0, 0.5) - 0.05 - 7e-3).abs() < 1e-12);
        // The same by what it was at: 1 s before the start, 1.5 s of work, half a second of waiting, and sleep.
        let spent = meter.spent(1003.0, 0.5);
        assert_eq!(spent.seconds, [2.5, 0.5, 0.0, 1000.0, 0.0, 0.0]);
        assert!((spent.amps(Phase::Sleeps) - 7e-6).abs() < 1e-15);
        assert!((spent.charge.iter().sum::<f64>() - meter.charge(1003.0, 0.5)).abs() < 1e-12);
    }

    /// An nRF52 that waits with its quick clock off takes 2 µA, which is sleep to its battery.
    #[test]
    fn who_waits_with_next_to_nothing_sleeps() {
        let mut meter = Meter::default();
        meter.change(0.0, 0.0, Need::awake(3e-3, 2e-6));
        let spent = meter.spent(1.0, 0.9).seconds;
        assert!((spent[Phase::Works as usize] - 0.1).abs() < 1e-12 && (spent[Phase::Naps as usize] - 0.9).abs() < 1e-12, "{spent:?}");
    }
}
